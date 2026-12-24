//! Der Weg zur Spracherkennung. Er führt zu einer Leitstelle im eigenen Netz und nur dorthin; ist keine eingerichtet,
//! baut die App nirgends eine Verbindung auf. Wie man sie einrichtet, steht in docs/LEITSTELLE.md.

use crate::ablage::schreiben;
use crate::vertrag::{Erkennungsdienst, Modell};
use cuttoffl_kern::fehler::{Ergebnis, Fehler};
use cuttoffl_kern::untertitel::Wort;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig};
use ureq::unversioned::multipart::{Form, Part};
use ureq::{Agent, Body};

/// So lange darf der Aufbau einer Verbindung dauern. Für das Erkennen selbst gibt es keine Grenze: Die Leitstelle
/// startet das Modell erst, wenn es gebraucht wird.
const VERBINDEN: Duration = Duration::from_secs(10);
const HOEREN: &str = "hoeren";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Angaben {
    adresse: String,
    modell: String,
}

/// Wo die Angaben liegen: Adresse und Modell in der einen Datei, der Schlüssel für sich in der anderen.
#[derive(Debug, Clone)]
pub struct Leitstelle {
    datei: PathBuf,
    schluessel: PathBuf,
}

#[derive(Deserialize)]
struct Dienste {
    data: Vec<Dienst>,
}

#[derive(Deserialize)]
struct Dienst {
    kennung: String,
    name: String,
    #[serde(default)]
    faehigkeiten: Vec<String>,
    #[serde(default)]
    aufruf_erlaubt: bool,
}

#[derive(Deserialize)]
struct Gehoert {
    #[serde(default)]
    segments: Vec<Abschnitt>,
}

#[derive(Deserialize)]
struct Abschnitt {
    start: f64,
    end: f64,
    #[serde(default)]
    text: String,
    #[serde(default)]
    words: Vec<Wort>,
}

impl Leitstelle {
    pub fn neu(ordner: &std::path::Path) -> Leitstelle {
        Leitstelle { datei: ordner.join("leitstelle.json"), schluessel: ordner.join("leitstelle.schluessel") }
    }

    pub fn eingerichtet(&self) -> bool {
        self.angaben().is_some() && self.schluessel.is_file()
    }

    fn angaben(&self) -> Option<Angaben> {
        serde_json::from_slice(&std::fs::read(&self.datei).ok()?).ok()
    }

    fn zugang(&self) -> Ergebnis<(Angaben, String)> {
        let schluessel = std::fs::read_to_string(&self.schluessel).ok();
        let zugang = self.angaben().zip(schluessel);
        let (angaben, schluessel) = zugang.ok_or_else(|| meldung("Es ist keine Spracherkennung eingerichtet."))?;
        Ok((angaben, format!("Bearer {}", schluessel.trim())))
    }

    pub fn modell_setzen(&self, modell: String) -> Ergebnis<()> {
        let (angaben, _) = self.zugang()?;
        schreiben(&self.datei, serde_json::to_string_pretty(&Angaben { modell, ..angaben })?.as_bytes())
    }

    /// Fragt nach, ob der Dienst antwortet und was er kann.
    pub fn stand(&self) -> Option<Erkennungsdienst> {
        let (angaben, schluessel) = self.zugang().ok()?;
        let gefragt = self.modelle(&angaben, &schluessel);
        let (modelle, grund) = match gefragt {
            Ok(modelle) if modelle.is_empty() => (modelle, Some("Kein Modell für Spracherkennung freigegeben.".into())),
            Ok(modelle) => (modelle, None),
            Err(f) => (Vec::new(), Some(f.to_string())),
        };
        Some(Erkennungsdienst { adresse: angaben.adresse, modell: angaben.modell, modelle, grund })
    }

    fn modelle(&self, angaben: &Angaben, schluessel: &str) -> Ergebnis<Vec<Modell>> {
        let adresse = format!("{}/v1/dienste", angaben.adresse.trim_end_matches('/'));
        // Diese Auskunft kommt sofort oder gar nicht.
        let anfrage = verbindung().get(adresse).header("Authorization", schluessel);
        let antwort = anfrage.config().timeout_global(Some(VERBINDEN)).build().call();
        let dienste: Dienste = lesen(antwort)?;
        let hoeren =
            dienste.data.into_iter().filter(|d| d.aufruf_erlaubt && d.faehigkeiten.iter().any(|f| f == HOEREN));
        Ok(hoeren.map(|d| Modell { kennung: d.kennung, name: d.name }).collect())
    }

    /// Schickt einen Abschnitt Ton (WAV) hin und bekommt die Wörter mit ihren Zeiten.
    pub fn erkennen(&self, wav: &[u8], arbeit: &str) -> Ergebnis<Vec<Wort>> {
        let (angaben, schluessel) = self.zugang()?;
        let weg = format!("v1/dienste/{}/v1/audio/transcriptions", angaben.modell);
        let ton = Part::bytes(wav).file_name("ton.wav").mime_str("audio/wav").map_err(uebersetzt)?;
        let formular = Form::new().text("response_format", "verbose_json").part("file", ton);
        let anfrage = verbindung().post(format!("{}/{weg}", angaben.adresse.trim_end_matches('/')));
        let anfrage = anfrage.header("Authorization", schluessel).header("X-Leitstelle-Titel", "Untertitel");
        let antwort = anfrage.header("X-Leitstelle-Arbeit", arbeit).send(formular);
        lesen::<Gehoert>(antwort).map(worte)
    }
}

fn verbindung() -> Agent {
    // Dieselben Zertifikate wie das System, auch die der eigenen Hausstelle
    let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
    let wahl = Agent::config_builder().tls_config(tls).timeout_connect(Some(VERBINDEN)).http_status_as_error(false);
    wahl.build().into()
}

fn meldung(text: impl Into<String>) -> Fehler {
    Fehler::Schnitt(text.into())
}

fn uebersetzt(fehler: ureq::Error) -> Fehler {
    let was = match fehler {
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) => "Dieser Mac kennt das Zertifikat der Leitstelle nicht.",
        // So antwortet macOS, wenn der Nutzer der App das lokale Netzwerk nicht erlaubt hat.
        ureq::Error::Io(f) if f.kind() == std::io::ErrorKind::HostUnreachable => {
            "Die Leitstelle ist nicht erreichbar. Darf CuttOffl ins lokale Netzwerk? Das steht in den Systemeinstellungen \
             unter Datenschutz & Sicherheit."
        }
        _ => "Die Leitstelle antwortet nicht. Ist sie eingeschaltet und im selben Netz?",
    };
    meldung(was)
}

fn lesen<T: serde::de::DeserializeOwned>(antwort: Result<ureq::http::Response<Body>, ureq::Error>) -> Ergebnis<T> {
    let mut antwort = antwort.map_err(uebersetzt)?;
    let status = antwort.status();
    // Eine Stunde Gesprochenes sind mit allen Wortzeiten wenige Megabyte.
    let text = antwort.body_mut().with_config().limit(64 << 20).read_to_string().map_err(uebersetzt)?;
    if !status.is_success() {
        return Err(meldung(format!("Die Leitstelle lehnt ab: {}", grund(&text, status.as_u16()))));
    }
    serde_json::from_str(&text).map_err(|f| meldung(format!("Die Antwort der Leitstelle ist nicht zu lesen: {f}")))
}

/// Der Satz, mit dem sie ablehnt, sonst wenigstens die Nummer.
fn grund(text: &str, status: u16) -> String {
    let antwort: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let stellen = ["/error/message", "/meldung", "/detail"];
    let satz = stellen.iter().find_map(|s| antwort.pointer(s)?.as_str());
    satz.map_or_else(|| format!("Fehler {status}"), str::to_owned)
}

/// Manche Modelle nennen nur Sätze. Deren Wörter verteilen sich dann nach ihrer Länge.
fn worte(gehoert: Gehoert) -> Vec<Wort> {
    let je_abschnitt = |a: Abschnitt| {
        if !a.words.is_empty() {
            return a.words;
        }
        let laenge = a.text.split_whitespace().map(|w| w.chars().count() + 1).sum::<usize>().max(1) as f64;
        let je_zeichen = (a.end - a.start) / laenge;
        let mut ab = a.start;
        let verteilt = a.text.split_whitespace().map(|w| {
            let von = ab;
            ab += (w.chars().count() + 1) as f64 * je_zeichen;
            Wort { text: w.into(), von, bis: ab }
        });
        verteilt.collect()
    };
    gehoert.segments.into_iter().flat_map(je_abschnitt).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn woerter_kommen_mit_und_ohne_eigene_zeiten() {
        let mit = r#"{"segments":[{"start":0,"end":1,"text":" Ja","words":[{"word":" Ja","start":0.2,"end":0.6}]}]}"#;
        assert_eq!(worte(serde_json::from_str(mit).unwrap()), [Wort { text: " Ja".into(), von: 0.2, bis: 0.6 }]);
        let ohne = r#"{"segments":[{"start":2,"end":6,"text":"Tag Tag","words":[]}]}"#;
        let zeiten: Vec<_> = worte(serde_json::from_str(ohne).unwrap()).iter().map(|w| (w.von, w.bis)).collect();
        assert_eq!(zeiten, [(2.0, 4.0), (4.0, 6.0)]);
    }

    #[test]
    fn ohne_angaben_ist_nichts_eingerichtet() {
        let ordner = tempfile::tempdir().unwrap();
        let leitstelle = Leitstelle::neu(ordner.path());
        assert!(!leitstelle.eingerichtet() && leitstelle.stand().is_none() && leitstelle.erkennen(&[], "x").is_err());
    }

    #[test]
    fn ablehnung_nennt_ihren_grund() {
        assert_eq!(grund(r#"{"error":{"message":"Kein Recht"}}"#, 403), "Kein Recht");
        assert_eq!(grund("<html>", 502), "Fehler 502");
    }
}
