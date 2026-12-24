//! Vor dem Export wissen, was herauskommt: Kurze Proben aus dem ganzen Film, mit denselben Einstellungen gerechnet,
//! verraten die Größe. Daraus folgt auch, mit welcher Güte eine Zielgröße zu treffen ist, und eine Probe an einer Stelle
//! zeigt, wie der Film dann aussieht.

use crate::ansicht::einzelbild;
use crate::einbrennen::Maler;
use crate::fehler::{Ergebnis, Fehler};
use crate::kodierer::{Bildguete, Kodierer, SCHLUESSELBILD_SPARSAM};
use crate::mp4::Spur;
use crate::plan::{planen, Art, Codec, Farbtiefe, Plan, Quellen, Stueck, Ziel};
use crate::programm::Werkzeuge;
use crate::quelle::Quelldatei;
use crate::rendern::{rendern, stueck_rechnen, Lauf};
use crate::schnittliste::{Ausgabe, Behaelter, Projekt, Qualitaet, Untertitelwahl, Videoformat};
use crate::steuerung::Steuerung;
use crate::stufen::Angebot;
use crate::zeit::Zeit;
use serde::Serialize;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use uuid::Uuid;

/// So viele Proben, gleichmäßig über den Film verteilt
const PROBEN: usize = 8;
/// So lang ist eine, in Sekunden
const PROBENLAENGE: f64 = 3.5;
/// So lange läuft der Kodierer an, bis seine Bilder so groß sind wie mitten im Film; so weit zählen sie nicht (gemessen
/// in CUT-5).
const EINSCHWINGEN: f64 = 1.5;
/// So viele Proben entstehen zugleich: Die meiste Zeit vergeht mit dem Anspringen.
const GLEICHZEITIG: usize = 4;
/// Darunter wird das Bild nur noch schlechter, die Datei aber nicht mehr verlässlich kleiner (gemessen in CUT-5).
pub const GUETE_MINDESTENS: f64 = 15.0;
/// Genauer als so sind die Proben selbst nicht.
const PROBEN_VOLL: f64 = 0.88;
/// Mehr macht das Bild nicht mehr sichtbar besser, nur die Datei größer.
const GUETE_GENUG: f64 = 80.0;
/// Bytes je Bild und je Sekunde Ton für das Verzeichnis der Datei
const VERZEICHNIS_JE_BILD: f64 = 14.0;
const VERZEICHNIS_JE_TONSEKUNDE: f64 = 240.0;
/// Ab dieser Güte ist ein kleiner Film gut anzusehen; darunter wählt die Automatik lieber eine kleinere Auflösung.
const GUETE_GUT: f64 = 34.0;
/// So viel länger als bis zur gezeigten Stelle läuft eine Probe
const VORLAUF: Zeit = Zeit(1_000_000);
const NACHLAUF: Zeit = Zeit(3_000_000);

/// So wächst die Datei ungefähr mit Bildhöhe, Zahl der Bilder und Güte; H.264 braucht etwas mehr als HEVC (gemessen in
/// CUT-5 an vier Videos).
const JE_HOEHE: f64 = 1.3;
const JE_BILDERZAHL: f64 = 0.6;
const JE_GUETE: f64 = 0.042;
const H264_MEHR: f64 = 0.14;
/// So fern sind sich die beiden Codecs, wenn vom einen auf den anderen geschlossen wird.
const CODEC_ABSTAND: f64 = 0.5;

/// Wovon die Größe der Bilder eines Films abhängt
#[derive(Debug, Clone, Copy, PartialEq)]
struct Punkt {
    codec: Codec,
    farbtiefe: Farbtiefe,
    groesse: (u32, u32),
    bilder: usize,
    guete: f64,
}

impl Punkt {
    fn neu(plan: &Plan, guete: f64) -> Punkt {
        let groesse = match &plan.ziel {
            Ziel::Neu { breite, hoehe } => (*breite, *hoehe),
            Ziel::WieQuelle(bild) => (bild.breite, bild.hoehe),
        };
        Punkt { codec: plan.codec, farbtiefe: plan.farbtiefe, groesse, bilder: bilder(plan), guete }
    }

    /// Übliche Größe als Logarithmus, bis auf einen Rest, der am Film liegt
    fn ueblich(&self) -> f64 {
        self.anteile().iter().sum::<f64>() + if self.codec == Codec::H264 { H264_MEHR } else { 0.0 }
    }

    fn anteile(&self) -> [f64; 3] {
        let punkte = self.groesse.0 as f64 * self.groesse.1 as f64;
        [JE_HOEHE / 2.0 * punkte.max(1.0).ln(), JE_BILDERZAHL * (self.bilder.max(1) as f64).ln(), JE_GUETE * self.guete]
    }

    fn abstand_quadrat(&self, anderer: &Punkt) -> f64 {
        let codec = if self.codec == anderer.codec { 0.0 } else { CODEC_ABSTAND };
        let paare = self.anteile().into_iter().zip(anderer.anteile());
        paare.map(|(a, b)| (a - b).powi(2)).sum::<f64>() + codec * codec
    }
}

#[derive(Debug, Clone, Copy)]
struct Messung {
    /// Welche Stellen welcher Dateien der Film zeigt
    film: u64,
    punkt: Punkt,
    /// Bytes aller Bilder des Films
    bytes: f64,
}

/// Merkt sich, was Proben ergeben haben. Dasselbe braucht dann keine neuen, und Ähnliches lässt sich überschlagen.
#[derive(Default)]
pub struct Gedaechtnis(Mutex<Vec<Messung>>);

impl Gedaechtnis {
    /// Irgendwann ist gut; dann fängt es von vorn an.
    const HOECHSTENS: usize = 2_000;

    fn von(&self, film: u64) -> Vec<Messung> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).iter().filter(|m| m.film == film).copied().collect()
    }

    fn merken(&self, messung: Messung) {
        let mut gemerkt = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if gemerkt.len() >= Self::HOECHSTENS {
            gemerkt.clear();
        }
        gemerkt.push(messung);
    }
}

/// Bytes aller Bilder an einem Punkt, aus dem, was schon gemessen ist: Nahe Messungen zählen viel, ferne wenig.
fn ueberschlag(messungen: &[Messung], punkt: Punkt) -> f64 {
    if let Some(genau) = messungen.iter().find(|m| m.punkt == punkt) {
        return genau.bytes;
    }
    let (mut summe, mut gewichte) = (0.0, 0.0);
    for m in messungen {
        let gewicht = 1.0 / (punkt.abstand_quadrat(&m.punkt) + 1e-6);
        summe += gewicht * (m.bytes.max(1.0).ln() - m.punkt.ueblich());
        gewichte += gewicht;
    }
    (punkt.ueblich() + summe / f64::max(gewichte, f64::MIN_POSITIVE)).exp()
}

fn film(projekt: &Projekt, quellen: &Quellen) -> u64 {
    let mut was = DefaultHasher::new();
    for c in &projekt.clips {
        (quellen.get(&c.quelle).map(|q| &q.pfad), c.von.0, c.bis.0).hash(&mut was);
    }
    was.finish()
}

/// Womit Proben entstehen
#[derive(Clone, Copy)]
pub struct Umfeld<'a> {
    pub werkzeuge: &'a Werkzeuge,
    pub quellen: &'a Quellen,
    pub gedaechtnis: &'a Gedaechtnis,
    pub steuerung: &'a Steuerung,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub struct Schaetzung {
    /// Größe der Datei in Bytes
    #[cfg_attr(feature = "vertrag", ts(type = "number"))]
    pub groesse: u64,
    /// Mit welcher Güte gerechnet wird; nichts bei fester Datenrate oder wenn kopiert wird
    pub guete: Option<f64>,
    /// Selbst mit der kleinsten Güte wird die Datei größer als gewünscht
    pub zu_klein: bool,
    /// Aus Proben mit genau diesen Einstellungen; sonst nur überschlagen
    pub gerechnet: bool,
}

/// Was ohne Proben feststeht: Kopiertes und feste Datenraten
fn feststehend(plan: &Plan, quellen: &Quellen, ausgabe: &Ausgabe) -> Option<Schaetzung> {
    let genau = |groesse| Schaetzung { groesse, guete: None, zu_klein: false, gerechnet: true };
    if let Some(groesse) = plan.groesse_beim_kopieren(quellen, ausgabe.tonrate()) {
        return Some(genau(groesse));
    }
    let Qualitaet::Datenrate(kilobit) = ausgabe.qualitaet else { return None };
    let bild = plan.sekunden(quellen) * kilobit as f64 * 125.0;
    Some(genau((bild + nebenbei(plan, quellen, ausgabe)) as u64))
}

/// Größe des Films mit der Ausgabe des Projekts, aus Proben mit genau diesen Einstellungen.
pub fn schaetzen(umfeld: Umfeld, projekt: &Projekt) -> Ergebnis<Schaetzung> {
    let plan = planen(projekt, umfeld.quellen)?;
    if let Some(fest) = feststehend(&plan, umfeld.quellen, &projekt.ausgabe) {
        return Ok(fest);
    }
    let neben = nebenbei(&plan, umfeld.quellen, &projekt.ausgabe);
    let kodierer = Kodierer::suchen(umfeld.werkzeuge, umfeld.steuerung)?;
    let proben = Proben::nehmen(umfeld, &kodierer, projekt, &plan)?;
    match projekt.ausgabe.qualitaet {
        Qualitaet::Guete(guete) => {
            let groesse = (proben.bytes(guete)? + neben) as u64;
            Ok(Schaetzung { groesse, guete: Some(guete), zu_klein: false, gerechnet: true })
        }
        Qualitaet::Groesse(ziel) => proben.guete_fuer(ziel, neben),
        Qualitaet::Datenrate(_) => unreachable!("steht fest"),
    }
}

/// Größe des Films mit der Ausgabe des Projekts, sofort und nur ungefähr. Was schon gerechnet ist, stimmt genau. Einmal
/// je Film braucht es dafür eine Probe.
pub fn ueberschlagen(umfeld: Umfeld, projekt: &Projekt) -> Ergebnis<Schaetzung> {
    let plan = planen(projekt, umfeld.quellen)?;
    if let Some(fest) = feststehend(&plan, umfeld.quellen, &projekt.ausgabe) {
        return Ok(fest);
    }
    let neben = nebenbei(&plan, umfeld.quellen, &projekt.ausgabe);
    let messungen = grundlage(umfeld, projekt)?;
    let bytes = |guete| ueberschlag(&messungen, Punkt::neu(&plan, guete)) + neben;
    let ziel = match projekt.ausgabe.qualitaet {
        Qualitaet::Guete(guete) => {
            let gerechnet = messungen.iter().any(|m| m.punkt == Punkt::neu(&plan, guete));
            return Ok(Schaetzung { groesse: bytes(guete) as u64, guete: Some(guete), zu_klein: false, gerechnet });
        }
        Qualitaet::Groesse(ziel) => ziel as f64,
        Qualitaet::Datenrate(_) => unreachable!("steht fest"),
    };
    if let Some(gemessen) = gemessen_fuer(&messungen, &plan, ziel, neben) {
        return Ok(gemessen);
    }
    let guete = guete_ungefaehr(bytes, ziel);
    let groesse = bytes(guete);
    Ok(Schaetzung { groesse: groesse as u64, guete: Some(guete), zu_klein: groesse > ziel, gerechnet: false })
}

/// Hat eine frühere Suche dieses Ziel schon getroffen oder gezeigt, dass es nicht geht?
fn gemessen_fuer(messungen: &[Messung], plan: &Plan, ziel: f64, neben: f64) -> Option<Schaetzung> {
    let hier = messungen.iter().filter(|m| Punkt::neu(plan, m.punkt.guete) == m.punkt);
    let hier: Vec<_> = hier.map(|m| (m.punkt.guete, m.bytes + neben)).collect();
    let fertig = |(guete, bytes): (f64, f64), zu_klein| Schaetzung {
        groesse: bytes as u64,
        guete: Some(guete),
        zu_klein,
        gerechnet: true,
    };
    let passend = hier.iter().filter(|m| m.1 <= ziel).max_by(|a, b| a.1.total_cmp(&b.1));
    match passend {
        Some(m) if m.1 >= Zielsuche::GENUEGT * ziel || m.0 >= GUETE_GENUG => Some(fertig(*m, false)),
        Some(_) => None,
        None => hier.iter().find(|m| m.0 <= GUETE_MINDESTENS).map(|m| fertig(*m, true)),
    }
}

/// Die größte Güte, mit der `bytes` unter dem Ziel bleibt; die kleinste, wenn es keine gibt.
fn guete_ungefaehr(bytes: impl Fn(f64) -> f64, ziel: f64) -> f64 {
    if bytes(GUETE_GENUG) <= ziel {
        return GUETE_GENUG;
    }
    let (mut passt, mut zu_gross) = (GUETE_MINDESTENS, GUETE_GENUG);
    for _ in 0..12 {
        let mitte = (passt + zu_gross) / 2.0;
        if bytes(mitte) <= ziel {
            passt = mitte;
        } else {
            zu_gross = mitte;
        }
    }
    passt
}

/// Alles, was über diesen Film gemessen ist. Ist es noch nichts, dann jetzt eine Probe mit mittleren Werten.
fn grundlage(umfeld: Umfeld, projekt: &Projekt) -> Ergebnis<Vec<Messung>> {
    let film = film(projekt, umfeld.quellen);
    let messungen = umfeld.gedaechtnis.von(film);
    if !messungen.is_empty() {
        return Ok(messungen);
    }
    let stufen = angebot(umfeld, projekt)?.stufen;
    let mitte = &stufen[stufen.len() / 2];
    schaetzen(umfeld, &Projekt { ausgabe: mitte.anwenden(&projekt.ausgabe), ..projekt.clone() })?;
    Ok(umfeld.gedaechtnis.von(film))
}

fn angebot(umfeld: Umfeld, projekt: &Projekt) -> Ergebnis<Angebot> {
    let erster = projekt.clips.first().and_then(|c| umfeld.quellen.get(&c.quelle)).ok_or(Fehler::SchnittlisteLeer)?;
    Ok(Angebot::fuer(erster))
}

/// Was außer den Bildern in der Datei steht, in Bytes
fn nebenbei(plan: &Plan, quellen: &Quellen, ausgabe: &Ausgabe) -> f64 {
    let sekunden = plan.sekunden(quellen);
    let ton = if ausgabe.tonrate() == 0 { 0.0 } else { ausgabe.tonrate() as f64 * 125.0 + VERZEICHNIS_JE_TONSEKUNDE };
    sekunden * ton + bilder(plan) as f64 * VERZEICHNIS_JE_BILD
}

fn bilder(plan: &Plan) -> usize {
    plan.stuecke.iter().map(Stueck::anzahl).sum()
}

/// Sucht Auflösung, Bildrate und Ton, mit denen der Film in dieser Größe am besten aussieht: das größte Bild, das dabei
/// noch gut aussieht. Überschlagen genügt dafür.
pub fn empfehlen(umfeld: Umfeld, projekt: &Projekt, groesse: u64) -> Ergebnis<Ausgabe> {
    let sprossen = angebot(umfeld, projekt)?.leiter();
    let mut versuch = projekt.clone();
    if versuch.ausgabe.video == Videoformat::WieQuelle {
        versuch.ausgabe.video = Videoformat::Hevc;
    }
    let kilobit = groesse as f64 / 125.0 / projekt.dauer().sekunden().max(0.1);
    (versuch.ausgabe.ton_datenrate, versuch.ausgabe.mono) = tonrate_fuer(kilobit);
    versuch.ausgabe.qualitaet = Qualitaet::Guete(GUETE_GUT);
    for (aufloesung, bildrate) in sprossen {
        (versuch.ausgabe.hoehe, versuch.ausgabe.bildrate) = (aufloesung.hoehe, bildrate.wahl);
        if ueberschlagen(umfeld, &versuch)?.groesse <= groesse {
            break;
        }
    }
    versuch.ausgabe.qualitaet = Qualitaet::Groesse(groesse);
    Ok(versuch.ausgabe)
}

/// Ton und Mono passend zur ganzen Datenrate in Kilobit je Sekunde: Der Ton bekommt nie mehr als einen kleinen Teil.
fn tonrate_fuer(kilobit: f64) -> (u32, bool) {
    match kilobit {
        k if k > 3000.0 => (192, false),
        k if k > 1500.0 => (128, false),
        k if k > 800.0 => (96, false),
        k if k > 400.0 => (64, false),
        k if k > 220.0 => (48, true),
        _ => (32, true),
    }
}

/// Kurze Stücke des Films, die für den ganzen stehen
struct Proben<'a> {
    umfeld: Umfeld<'a>,
    kodierer: &'a Kodierer,
    plan: &'a Plan,
    stuecke: Vec<Stueck>,
    /// Der Film ist so kurz, dass die Proben ihn ganz abdecken.
    ganz: bool,
    /// Bilder und Schlüsselbilder im ganzen Film
    bilder: f64,
    schluesselbilder: f64,
    ordner: tempfile::TempDir,
    film: u64,
}

impl<'a> Proben<'a> {
    fn nehmen(umfeld: Umfeld<'a>, kodierer: &'a Kodierer, projekt: &Projekt, plan: &'a Plan) -> Ergebnis<Proben<'a>> {
        let quellen = umfeld.quellen;
        let alle = bilder(plan);
        let je_probe = (alle as f64 / plan.sekunden(quellen) * PROBENLAENGE).ceil().max(2.0) as usize;
        let ganz = je_probe * PROBEN >= alle;
        let stuecke = if ganz { plan.stuecke.clone() } else { verteilt(plan, alle, je_probe) };
        let schluesselbilder =
            plan.stuecke.iter().map(|s| s.anzahl().div_ceil(SCHLUESSELBILD_SPARSAM as usize)).sum::<usize>();
        let ordner = tempfile::tempdir().map_err(Fehler::datei(&std::env::temp_dir()))?;
        Ok(Proben {
            umfeld,
            kodierer,
            plan,
            stuecke,
            ganz,
            bilder: alle as f64,
            schluesselbilder: schluesselbilder as f64,
            ordner,
            film: film(projekt, quellen),
        })
    }

    /// Bytes aller Bilder des Films bei dieser Güte
    fn bytes(&self, guete: f64) -> Ergebnis<f64> {
        let punkt = Punkt::neu(self.plan, guete);
        let gemerkt = self.umfeld.gedaechtnis.von(self.film);
        if let Some(m) = gemerkt.iter().find(|m| m.punkt == punkt) {
            return Ok(m.bytes);
        }
        let bytes = self.messen(guete)?;
        self.umfeld.gedaechtnis.merken(Messung { film: self.film, punkt, bytes });
        Ok(bytes)
    }

    fn messen(&self, guete: f64) -> Ergebnis<f64> {
        let angaben = self.kodierer.bild(self.plan.codec, self.plan.farbtiefe, Bildguete::Wert(guete), true)?;
        let lauf = Lauf {
            werkzeuge: self.umfeld.werkzeuge,
            plan: self.plan,
            quellen: self.umfeld.quellen,
            tonspur: &[],
            steuerung: self.umfeld.steuerung,
        };
        let rechnen = |(nummer, stueck): (usize, &Stueck)| {
            let datei = self.ordner.path().join(format!("probe-{nummer}.mp4"));
            let spur = stueck_rechnen(&lauf, stueck, &angaben, None, &datei, |_| {})?;
            let _ = std::fs::remove_file(&datei);
            Ok(spur)
        };
        let gruppen: Vec<Ergebnis<Vec<_>>> = std::thread::scope(|bereich| {
            let faeden: Vec<_> = (0..GLEICHZEITIG)
                .map(|faden| {
                    let eigene = self.stuecke.iter().enumerate().skip(faden).step_by(GLEICHZEITIG);
                    bereich.spawn(move || eigene.map(rechnen).collect())
                })
                .collect();
            faeden.into_iter().map(|f| f.join().expect("eine Probe ist abgestürzt")).collect()
        });
        let spuren: Vec<Spur> = gruppen.into_iter().collect::<Ergebnis<Vec<_>>>()?.into_iter().flatten().collect();
        if self.ganz {
            return Ok(spuren.iter().flat_map(|s| &s.proben).map(|p| p.groesse as f64).sum());
        }
        let mut summe = [(0.0, 0.0); 2];
        for spur in &spuren {
            let beginn = spur.proben.iter().map(|p| p.zeigen).min().unwrap_or(0);
            for probe in &spur.proben {
                let seit = (probe.zeigen - beginn) as f64 / spur.takt as f64;
                if probe.schluessel || seit >= EINSCHWINGEN {
                    let (bytes, zahl) = &mut summe[usize::from(probe.schluessel)];
                    *bytes += probe.groesse as f64;
                    *zahl += 1.0;
                }
            }
        }
        let mittel = |(bytes, zahl): (f64, f64)| if zahl > 0.0 { bytes / zahl } else { 0.0 };
        let schluessel = self.schluesselbilder.min(self.bilder);
        Ok(mittel(summe[1]) * schluessel + mittel(summe[0]) * (self.bilder - schluessel))
    }

    /// Die Güte, mit der die Datei knapp unter `ziel` bleibt.
    fn guete_fuer(&self, ziel: u64, neben: f64) -> Ergebnis<Schaetzung> {
        let gemerkt = self.umfeld.gedaechtnis.von(self.film);
        if let Some(fertig) = gemessen_fuer(&gemerkt, self.plan, ziel as f64, neben) {
            return Ok(fertig);
        }
        let start = match gemerkt.is_empty() {
            true => Zielsuche::START,
            false => guete_ungefaehr(|g| ueberschlag(&gemerkt, Punkt::neu(self.plan, g)) + neben, ziel as f64),
        };
        let mut suche = Zielsuche::neu(ziel, start, PROBEN_VOLL);
        loop {
            let bytes = self.bytes(suche.guete())? + neben;
            let gerechnet = suche.guete();
            let stand = suche.gemessen(bytes as u64);
            if stand != Stand::Weiter {
                let (guete, groesse) = suche.beste().unwrap_or((gerechnet, bytes as u64));
                return Ok(Schaetzung {
                    groesse,
                    guete: Some(guete),
                    zu_klein: stand == Stand::Unmoeglich,
                    gerechnet: true,
                });
            }
        }
    }
}

fn verteilt(plan: &Plan, alle: usize, je_probe: usize) -> Vec<Stueck> {
    let mut proben = Vec::with_capacity(PROBEN);
    for n in 0..PROBEN {
        let mut platz = (2 * n + 1) * alle / (2 * PROBEN) - je_probe / 2;
        for s in &plan.stuecke {
            let anzahl = s.anzahl();
            if platz >= anzahl {
                platz -= anzahl;
                continue;
            }
            let ende = (platz + je_probe).min(anzahl);
            let platz = ende.saturating_sub(je_probe);
            let hinter = if ende == anzahl { s.bilder.end } else { s.nummer(ende) };
            let auswahl = s.auswahl.as_ref().map(|a| a[platz..ende].to_vec());
            proben.push(Stueck { quelle: s.quelle, bilder: s.nummer(platz)..hinter, art: Art::Rechnen, auswahl });
            break;
        }
    }
    proben
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stand {
    /// Mit [`Zielsuche::guete`] noch einmal rechnen
    Weiter,
    /// [`Zielsuche::beste`] gilt.
    Getroffen,
    /// Kleiner geht es mit dieser Auflösung und Bildrate nicht.
    Unmoeglich,
}

/// Tastet sich an die Güte heran, bei der die Datei knapp unter der gewünschten Größe bleibt. Je Schritt auf der Skala
/// wächst die Datei um fast denselben Anteil, deshalb rechnet die Suche mit dem Logarithmus.
#[derive(Debug, Clone)]
pub(crate) struct Zielsuche {
    ziel: f64,
    voll: f64,
    guete: f64,
    gemessen: Vec<(f64, f64)>,
}

impl Zielsuche {
    pub const START: f64 = GUETE_GUT;
    /// Darauf zielt die Suche, damit kleine Abweichungen nicht über das Ziel führen.
    const ANPEILEN: f64 = 0.97;
    /// Nach so vielen Durchgängen genügt auch weniger, nämlich dieser Anteil des Ziels.
    const GEDULD: usize = 3;
    const GENUEGT: f64 = 0.8;
    /// Nach so vielen zählt nur noch, unter dem Ziel zu sein.
    const HOECHSTENS: usize = 5;
    /// Üblicher Zuwachs je Schritt, solange nur ein Wert bekannt ist
    const STEIGUNG: f64 = 0.035;
    /// So weit rückt die Güte mindestens von einer zu großen Datei ab.
    const SCHRITT: f64 = 0.3;

    /// `voll` sagt, welcher Anteil des Ziels genügt; darunter lohnt ein weiterer Durchgang.
    pub fn neu(ziel: u64, guete: f64, voll: f64) -> Zielsuche {
        Zielsuche { ziel: ziel.max(1) as f64, voll, guete, gemessen: Vec::new() }
    }

    pub fn guete(&self) -> f64 {
        self.guete
    }

    /// Güte und Größe des größten Durchgangs unter dem Ziel. Das muss nicht der letzte sein: Unter Last schwankt die
    /// Videoeinheit bei gleicher Güte um 10 bis 20 % (gemessen in CUT-5).
    pub fn beste(&self) -> Option<(f64, u64)> {
        let passend = self.gemessen.iter().filter(|m| m.1 <= self.ziel);
        passend.max_by(|a, b| a.1.total_cmp(&b.1)).map(|m| (m.0, m.1 as u64))
    }

    pub fn gemessen(&mut self, bytes: u64) -> Stand {
        let bytes = bytes.max(1) as f64;
        self.gemessen.push((self.guete, bytes));
        let durchgaenge = self.gemessen.len();
        if let Some((guete, beste)) = self.beste() {
            let anteil = beste as f64 / self.ziel;
            let genug = if durchgaenge >= Self::GEDULD { Self::GENUEGT.min(self.voll) } else { self.voll };
            if anteil >= genug || guete >= GUETE_GENUG || durchgaenge >= Self::HOECHSTENS {
                return Stand::Getroffen;
            }
        } else if self.guete <= GUETE_MINDESTENS {
            return Stand::Unmoeglich;
        }
        self.guete = self.naechste(self.guete, bytes);
        Stand::Weiter
    }

    /// Verbindet den letzten Wert mit dem nächsten auf der anderen Seite des Ziels und liest dort ab.
    fn naechste(&self, guete: f64, bytes: f64) -> f64 {
        // Jeder Fehlversuch peilt etwas tiefer, damit die Suche sicher endet.
        let zu_oft = self.gemessen.len().saturating_sub(Self::GEDULD - 1) as i32;
        let ziel = (self.ziel * Self::ANPEILEN.powi(1 + 2 * zu_oft)).ln();
        let (andere, gleiche): (Vec<_>, Vec<_>) =
            self.gemessen.iter().filter(|m| m.0 != guete).partition(|m| (m.1 <= self.ziel) != (bytes <= self.ziel));
        let naechster = |von: &[&(f64, f64)]| {
            von.iter().min_by(|a, b| (a.1.ln() - ziel).abs().total_cmp(&(b.1.ln() - ziel).abs())).map(|m| **m)
        };
        let steigung = naechster(&andere)
            .or(naechster(&gleiche))
            .map_or(Self::STEIGUNG, |(g, b)| ((bytes.ln() - b.ln()) / (guete - g)).clamp(0.01, 0.12));
        let zu_gross = self.gemessen.iter().filter(|m| m.1 > self.ziel).map(|m| m.0 - Self::SCHRITT);
        let grenze = zu_gross.fold(GUETE_GENUG, f64::min).max(GUETE_MINDESTENS);
        (guete + (ziel - bytes.ln()) / steigung).clamp(GUETE_MINDESTENS, grenze)
    }
}

/// Eine Probe des fertigen Films an einer Stelle, dazu dasselbe Bild vorher und nachher als JPEG
#[derive(Debug, Clone, PartialEq)]
pub struct Vorschau {
    pub vorher: Vec<u8>,
    pub nachher: Vec<u8>,
    /// Bildpunkte in Breite und Höhe
    pub original: (u32, u32),
    pub export: (u32, u32),
}

/// Rechnet einige Sekunden um `stelle` genau so, wie es der Export täte, und legt sie als Film mit Ton nach `ziel`.
/// Eine Zielgröße meint den ganzen Film; die Güte dafür ist mit [`schaetzen`] vorher zu bestimmen.
pub fn vorschau(
    werkzeuge: &Werkzeuge,
    projekt: &Projekt,
    quellen: &Quellen,
    stelle: Zeit,
    ziel: &Path,
    maler: &Maler,
    steuerung: &Steuerung,
) -> Ergebnis<Vorschau> {
    let von = (stelle - VORLAUF).max(Zeit::NULL);
    let mut teil = projekt.ausschnitt(von, stelle + NACHLAUF);
    teil.ausgabe.behaelter = Behaelter::Mp4;
    if teil.ausgabe.untertitel == Untertitelwahl::Datei {
        teil.ausgabe.untertitel = Untertitelwahl::Ohne;
    }
    rendern(werkzeuge, &teil, quellen, ziel, maler, steuerung)?;
    let gezeigt = zu_sehen(&planen(&teil, quellen)?, quellen, stelle - von).ok_or(Fehler::SchnittlisteLeer)?;
    let quelle = &quellen[&gezeigt.quelle];
    let hoehe = quelle.bild.angezeigt().1 / 2 * 2;
    let film = Quelldatei::lesen(werkzeuge, ziel, steuerung)?;
    let im_film = film.beginn(gezeigt.platz.min(film.verzeichnis.anzahl() - 1));
    Ok(Vorschau {
        vorher: einzelbild(werkzeuge, quelle, quelle.beginn(gezeigt.bild), hoehe, steuerung)?,
        nachher: einzelbild(werkzeuge, &film, im_film, film.bild.angezeigt().1, steuerung)?,
        original: quelle.bild.angezeigt(),
        export: film.bild.angezeigt(),
    })
}

struct Gezeigt {
    quelle: Uuid,
    /// Nummer in der Quelle
    bild: usize,
    /// Nummer im Film
    platz: usize,
}

/// Welches Bild zu dieser Zeit im Film steht
fn zu_sehen(plan: &Plan, quellen: &Quellen, zeit: Zeit) -> Option<Gezeigt> {
    let mut platz = 0;
    let mut stuecke = plan.stuecke.iter().peekable();
    let mut ab = Zeit::NULL;
    let mut gezeigt = None;
    for a in &plan.abschnitte {
        let v = &quellen[&a.quelle].verzeichnis;
        let mut bild = a.bilder.start;
        while let Some(s) = stuecke.next_if(|s| s.quelle == a.quelle && s.bilder.start == bild && bild < a.bilder.end) {
            for n in 0..s.anzahl() {
                let nummer = s.nummer(n);
                if ab + v.zeitbasis.zeit((v.beginn(nummer) - a.von).max(0)) > zeit {
                    return gezeigt;
                }
                gezeigt = Some(Gezeigt { quelle: a.quelle, bild: nummer, platz });
                platz += 1;
            }
            bild = s.bilder.end;
        }
        ab = ab + v.zeitbasis.zeit(a.bis - a.von);
    }
    gezeigt
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sucht mit einer erdachten Kurve; gibt die Zahl der Durchgänge und die gefundene Größe zurück.
    fn suchen(ziel: u64, start: f64, kurve: impl Fn(f64) -> f64) -> (usize, Option<u64>) {
        let mut suche = Zielsuche::neu(ziel, start, 0.92);
        for n in 1..20 {
            let bytes = kurve(suche.guete()) as u64;
            match suche.gemessen(bytes) {
                Stand::Weiter => {}
                Stand::Getroffen => return (n, suche.beste().map(|b| b.1)),
                Stand::Unmoeglich => return (n, None),
            }
        }
        panic!("die Suche endet nicht");
    }

    #[test]
    fn zielgroesse_wird_schnell_und_nie_ueberschritten() {
        for steigung in [0.02, 0.035, 0.06] {
            for ziel in [2_000_000u64, 10_000_000, 25_000_000] {
                let kurve = |g: f64| 700_000.0 * (steigung * g).exp() * (1.0 + 0.03 * (g * 7.0).sin());
                let (durchgaenge, groesse) = suchen(ziel, 45.0, kurve);
                let groesse = groesse.unwrap();
                assert!(groesse <= ziel && durchgaenge <= 5, "{steigung} {ziel}: {durchgaenge} {groesse}");
                let genug = kurve(GUETE_GENUG) as u64;
                assert!(groesse as f64 >= 0.8 * ziel.min(genug) as f64, "{steigung} {ziel}: {groesse}");
            }
        }
    }

    #[test]
    fn ueberschlag_trifft_gemessenes_und_liegt_dazwischen_vernuenftig() {
        let punkt = |hoehe: u32, guete| Punkt {
            codec: Codec::Hevc,
            farbtiefe: Farbtiefe::AchtBit,
            groesse: (hoehe * 16 / 9, hoehe),
            bilder: 1000,
            guete,
        };
        let messung = |punkt, bytes| Messung { film: 1, punkt, bytes };
        let eine = [messung(punkt(720, 45.0), 10e6)];
        assert_eq!(ueberschlag(&eine, punkt(720, 45.0)), 10e6);
        assert!(ueberschlag(&eine, punkt(720, 60.0)) > 15e6 && ueberschlag(&eine, punkt(360, 45.0)) < 5e6);
        let zwei = [eine[0], messung(punkt(720, 60.0), 30e6)];
        let mitte = ueberschlag(&zwei, punkt(720, 52.0));
        assert!(mitte > 12e6 && mitte < 25e6, "{mitte}");
    }

    #[test]
    fn der_beste_durchgang_gilt_auch_wenn_es_nicht_der_letzte_ist() {
        let mut suche = Zielsuche::neu(1000, 40.0, 0.92);
        assert_eq!(suche.gemessen(850), Stand::Weiter);
        assert_eq!(suche.gemessen(1300), Stand::Weiter);
        assert_eq!(suche.gemessen(1050), Stand::Getroffen);
        assert_eq!(suche.beste(), Some((40.0, 850)));
    }

    #[test]
    fn zu_kleine_ziele_enden_mit_klarer_ansage() {
        let (durchgaenge, groesse) = suchen(1000, 45.0, |g| 50_000.0 * (0.03 * g).exp());
        assert_eq!(groesse, None);
        assert!(durchgaenge <= 5);
    }

    #[test]
    fn auch_eine_flache_kurve_endet() {
        let (_, groesse) = suchen(1000, 60.0, |g| if g > 40.0 { 1100.0 } else { 900.0 });
        assert_eq!(groesse, Some(900));
    }
}
