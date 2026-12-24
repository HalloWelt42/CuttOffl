//! Werkstatt, Teil Untertitel: SRT laden, Zeilen setzen und Gesprochenes erkennen lassen.

use crate::offen::Offen;
use crate::vertrag::Erkennung;
use crate::werkstatt::{sperren, Werkstatt};
use cuttoffl_kern::fehler::{Ergebnis, Fehler};
use cuttoffl_kern::quelle::Quelldatei;
use cuttoffl_kern::schnittliste::Projekt;
use cuttoffl_kern::sprache;
use cuttoffl_kern::steuerung::Steuerung;
use cuttoffl_kern::untertitel::{srt_lesen, Wort, Zeile};
use cuttoffl_kern::zeit::Zeit;
use std::path::Path;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::Duration;
use uuid::Uuid;

pub const ENDUNGEN: &[&str] = &["srt", "vtt"];
/// So lange steht eine neue Zeile, wenn Platz ist.
const NEU: Zeit = Zeit(2_000_000);
const MINDESTENS: Zeit = Zeit(200_000);
/// So oft wird beim Warten auf die Antwort nachgesehen, ob abgebrochen wurde.
const NACHSEHEN: Duration = Duration::from_millis(100);

/// Eine Erkennung, die wartet oder läuft
pub struct Hoeren {
    pub stand: Erkennung,
    projekt: Uuid,
    steuerung: Steuerung,
}

/// Zeilen aus einer Datei neben dem Video, die genauso heißt.
pub fn daneben(video: &Path) -> Option<Vec<Zeile>> {
    let dateien = ENDUNGEN.iter().map(|e| video.with_extension(e));
    dateien.filter_map(|d| std::fs::read(d).ok()).map(|t| srt_lesen(&t)).find(|z| !z.is_empty())
}

impl Werkstatt {
    /// Ersetzt die Zeilen eines Videos durch die einer Datei. Ohne Angabe ist das Video gemeint, das so heißt wie die
    /// Datei, sonst das, welches gerade zu sehen ist.
    pub fn untertitel_laden(&self, pfad: &Path, video: Option<Uuid>) -> Ergebnis<()> {
        let zeilen = srt_lesen(&std::fs::read(pfad).map_err(Fehler::datei(pfad))?);
        if zeilen.is_empty() {
            let name = pfad.file_name().unwrap_or_default().to_string_lossy();
            return Err(Fehler::Schnitt(format!("In \"{name}\" stehen keine Untertitel.")));
        }
        self.nebenbei(|o| {
            let video = video.or_else(|| gleichnamig(o.verlauf.projekt(), pfad)).or_else(|| o.zu_sehen());
            let video = video.ok_or_else(|| Fehler::Schnitt("Untertitel brauchen zuerst ein Video.".into()))?;
            o.verlauf.aendern(|p| {
                p.untertitel_ersetzen(video, zeilen);
                Ok(())
            })
        })
    }

    /// Eine neue leere Zeile am Abspielkopf
    pub fn untertitel_neu(&self) -> Ergebnis<Uuid> {
        self.nebenbei(|o| {
            let (video, von, ende) =
                o.stelle().ok_or_else(|| Fehler::Schnitt("Hier ist kein Video zu sehen.".into()))?;
            let zeilen = o.verlauf.projekt().untertitel.iter().filter(|u| u.quelle == video && u.von > von);
            let platz = zeilen.map(|u| u.von).min().unwrap_or(ende).min(ende);
            let bis = if platz - von < MINDESTENS { von + NEU } else { platz.min(von + NEU) };
            let zug = neuer_zug(video, von);
            o.verlauf.ziehen(zug, |p| p.untertitel_einfuegen(video, Zeile { von, bis, text: String::new() }))
        })
    }

    /// Setzt den Text einer Zeile. Bleibt er leer, verschwindet sie.
    pub fn untertitel_text(&self, id: Uuid, text: &str) -> Ergebnis<()> {
        let text = text.trim();
        self.nebenbei(|o| {
            let zeile = o.verlauf.projekt().untertitel.iter().find(|u| u.id == id && u.text.is_empty());
            let Some(zug) = zeile.map(|u| neuer_zug(u.quelle, u.von)) else {
                return o.verlauf.aendern(|p| {
                    if text.is_empty() {
                        p.untertitel_entfernen(id);
                        return Ok(());
                    }
                    p.untertitel_aendern(id, |u| u.text = text.into())
                });
            };
            if text.is_empty() {
                o.verlauf.zurueck();
                return Ok(());
            }
            o.verlauf.ziehen(zug, |p| p.untertitel_aendern(id, |u| u.text = text.into()))
        })
    }

    /// Verschiebt Anfang, Ende oder beide, in Zeiten des Videos.
    pub fn untertitel_zeiten(&self, id: Uuid, von: Option<i64>, bis: Option<i64>, zug: String) -> Ergebnis<()> {
        self.nebenbei(|o| {
            let video = o.verlauf.projekt().untertitel.iter().find(|u| u.id == id).map(|u| u.quelle);
            let dauer = video.and_then(|v| o.quellen.get(&v)).map_or(Zeit(i64::MAX / 2), Quelldatei::dauer);
            o.verlauf.ziehen(zug, |p| {
                p.untertitel_aendern(id, |u| (u.von, u.bis) = verschoben((u.von, u.bis), von, bis, dauer))
            })
        })
    }

    pub fn untertitel_entfernen(&self, id: Uuid) -> Ergebnis<()> {
        self.nebenbei(|o| {
            o.verlauf.aendern(|p| {
                p.untertitel_entfernen(id);
                Ok(())
            })
        })
    }

    // ---------- Erkennen ----------

    pub fn erkennungen(&self) -> Vec<Erkennung> {
        sperren(&self.0.hoeren).iter().map(|h| h.stand.clone()).collect()
    }

    /// Lässt das Gesprochene eines Videos erkennen. Mehrere laufen nacheinander.
    pub fn erkennen(&self, video: Uuid) -> Ergebnis<()> {
        let (projekt, name, quelle) = self.mit_offenem(|o| {
            let quelle = o.quellen.get(&video).filter(|q| q.ton.is_some());
            let quelle = quelle.ok_or_else(|| Fehler::Schnitt("Dieses Video hat keinen Ton.".into()))?;
            let name = o.verlauf.projekt().quelle(video).map(|q| q.anzeigename()).unwrap_or_default();
            Ok((o.id, name, quelle.clone()))
        })?;
        let id = Uuid::new_v4();
        let hier = self.clone();
        let steuerung = Steuerung::neu(move |f| hier.erkennung_setzen(id, f.anteil));
        {
            let mut hoeren = sperren(&self.0.hoeren);
            if hoeren.iter().any(|h| h.stand.video == video) {
                return Ok(());
            }
            let titel = format!("Untertitel für {name}");
            let stand = Erkennung { id, video, titel, anteil: None };
            hoeren.push(Hoeren { stand, projekt, steuerung: steuerung.clone() });
        }
        self.senden("erkennungen", self.erkennungen());
        let hier = self.clone();
        std::thread::spawn(move || {
            let ergebnis = hier.gehoert(id, &quelle, &steuerung);
            let ergebnis = ergebnis.and_then(|zeilen| hier.zeilen_eintragen(projekt, video, &name, zeilen));
            sperren(&hier.0.hoeren).retain(|h| h.stand.id != id);
            hier.senden("erkennungen", hier.erkennungen());
            if let Err(f) = ergebnis.or_else(|f| if matches!(f, Fehler::Abgebrochen) { Ok(()) } else { Err(f) }) {
                hier.fehler(f);
            }
        });
        Ok(())
    }

    fn erkennung_setzen(&self, id: Uuid, anteil: f32) {
        if let Some(h) = sperren(&self.0.hoeren).iter_mut().find(|h| h.stand.id == id) {
            h.stand.anteil = Some(anteil);
        }
        self.senden("erkennungen", self.erkennungen());
    }

    fn gehoert(&self, id: Uuid, quelle: &Quelldatei, steuerung: &Steuerung) -> Ergebnis<Vec<Zeile>> {
        let _einzeln = sperren(&self.0.einzeln_hoeren);
        steuerung.weiter()?;
        self.erkennung_setzen(id, 0.0);
        let ton = quelle.tonort().ok_or_else(|| Fehler::Schnitt("Dieses Video hat keinen Ton.".into()))?;
        let erkenner = |wav: &[u8]| self.fragen(wav, id, steuerung);
        sprache::erkennen(&self.0.werkzeuge, &ton, quelle.dauer(), &erkenner, steuerung)
    }

    /// Fragt die Leitstelle in einem eigenen Faden, damit ein Abbruch nicht auf ihre Antwort wartet.
    fn fragen(&self, wav: &[u8], arbeit: Uuid, steuerung: &Steuerung) -> Ergebnis<Vec<Wort>> {
        let (hin, her) = channel();
        let (leitstelle, wav) = (self.0.leitstelle.clone(), wav.to_vec());
        std::thread::spawn(move || {
            let _ = hin.send(leitstelle.erkennen(&wav, &arbeit.to_string()));
        });
        loop {
            match her.recv_timeout(NACHSEHEN) {
                Ok(antwort) => return antwort,
                Err(RecvTimeoutError::Timeout) => steuerung.weiter()?,
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(Fehler::Schnitt("Die Spracherkennung hat unerwartet aufgehört.".into()));
                }
            }
        }
    }

    /// Trägt Erkanntes ein, auch wenn inzwischen ein anderes Projekt offen ist.
    fn zeilen_eintragen(&self, projekt: Uuid, video: Uuid, name: &str, zeilen: Vec<Zeile>) -> Ergebnis<()> {
        if zeilen.is_empty() {
            return Err(Fehler::Schnitt(format!("In \"{name}\" ist nichts Gesprochenes zu hören.")));
        }
        self.projekt_aendern(projekt, |p| {
            if p.quelle(video).is_some() {
                p.untertitel_ersetzen(video, zeilen);
            }
        })
    }

    pub fn erkennung_abbrechen(&self, id: Uuid) {
        if let Some(h) = sperren(&self.0.hoeren).iter().find(|h| h.stand.id == id) {
            h.steuerung.abbrechen();
        }
    }

    /// Bricht ab, was zu einem Projekt gehört, das es gleich nicht mehr gibt; ohne Angabe alles.
    pub fn erkennungen_abbrechen(&self, projekt: Option<Uuid>) {
        let hoeren = sperren(&self.0.hoeren);
        hoeren.iter().filter(|h| projekt.is_none_or(|p| p == h.projekt)).for_each(|h| h.steuerung.abbrechen());
    }
}

/// Eine neue Zeile und ihr Text sind beim Widerrufen ein Schritt.
fn neuer_zug(video: Uuid, von: Zeit) -> String {
    format!("untertitel neu {video} {}", von.0)
}

fn gleichnamig(projekt: &Projekt, datei: &Path) -> Option<Uuid> {
    projekt.quellen.iter().find(|q| q.pfad.file_stem() == datei.file_stem()).map(|q| q.id)
}

fn verschoben((alt_von, alt_bis): (Zeit, Zeit), von: Option<i64>, bis: Option<i64>, dauer: Zeit) -> (Zeit, Zeit) {
    match (von.map(Zeit), bis.map(Zeit)) {
        (Some(von), Some(_)) => {
            // Als Ganzes verschoben, bleibt die Länge.
            let laenge = alt_bis - alt_von;
            let von = von.min(dauer - laenge).max(Zeit::NULL);
            (von, von + laenge)
        }
        (Some(von), None) => (von.min(alt_bis - MINDESTENS).max(Zeit::NULL), alt_bis),
        (None, Some(bis)) => (alt_von, bis.min(dauer).max(alt_von + MINDESTENS)),
        (None, None) => (alt_von, alt_bis),
    }
}

impl Offen {
    /// Das Video, das gerade zu sehen ist
    fn zu_sehen(&self) -> Option<Uuid> {
        self.stelle().map(|(video, ..)| video)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeilen_bleiben_im_video_und_behalten_eine_mindestlaenge() {
        let s = |n: i64| Zeit(n * 1_000_000);
        let zeile = (s(4), s(6));
        assert_eq!(verschoben(zeile, Some(s(9).0), Some(s(11).0), s(10)), (s(8), s(10)));
        assert_eq!(verschoben(zeile, Some(-1), Some(0), s(10)), (s(0), s(2)));
        assert_eq!(verschoben(zeile, Some(s(9).0), None, s(10)), (s(6) - MINDESTENS, s(6)));
        assert_eq!(verschoben(zeile, None, Some(0), s(10)), (s(4), s(4) + MINDESTENS));
    }

    #[test]
    fn datei_neben_dem_video_wird_gefunden() {
        let ordner = tempfile::tempdir().unwrap();
        let video = ordner.path().join("See.mp4");
        assert_eq!(daneben(&video), None);
        std::fs::write(ordner.path().join("See.srt"), "1\n00:00:01,000 --> 00:00:02,000\nHallo\n").unwrap();
        assert_eq!(daneben(&video).unwrap()[0].text, "Hallo");
    }
}
