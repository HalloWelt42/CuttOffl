//! Was sich beim Verkleinern anbieten lässt: Auflösungen, Bildraten und fertige Stufen, passend zum Video. Größer oder
//! flüssiger als das Original wird nichts angeboten.

use crate::quelle::Quelldatei;
use crate::schnittliste::{Ausgabe, Qualitaet, Videoformat};
use serde::Serialize;

const HOEHEN: [u32; 8] = [2160, 1440, 1080, 720, 540, 480, 360, 240];
/// Darunter ist es kein Film mehr.
const BILDRATE_MINDESTENS: f64 = 9.9;
/// Ab hier gilt ein Video als Zeitlupe; geteilt wird dann in größeren Schritten.
const ZEITLUPE: f64 = 72.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub struct Aufloesung {
    /// Die kürzere Seite, also 720 bei 720p, auch im Hochformat
    pub name: u32,
    /// Was in der Ausgabe als Höhe steht; ohne Angabe wie das Original
    pub hoehe: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub struct Bildrate {
    pub bilder: f64,
    /// Was in der Ausgabe steht; ohne Angabe wie das Original
    pub wahl: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub enum Stufenname {
    SehrHoch,
    Hoch,
    Mittel,
    Kompakt,
    Klein,
    SehrKlein,
    Winzig,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub struct Stufe {
    pub name: Stufenname,
    pub aufloesung: Aufloesung,
    pub bildrate: Bildrate,
    pub guete: f64,
    pub ton_datenrate: u32,
    pub mono: bool,
}

/// Vom Original abwärts, jede Sprosse etwas kleiner: Auflösung und Bildrate höchstens. Erst weniger Bildpunkte, denn
/// ruckelnde Bewegung stört mehr als ein weicheres Bild.
const LEITER: [(u32, f64); 10] = [
    (u32::MAX, f64::MAX),
    (1440, f64::MAX),
    (1080, f64::MAX),
    (1080, 30.0),
    (720, 30.0),
    (540, 30.0),
    (480, 30.0),
    (360, 30.0),
    (360, 15.0),
    (240, 15.0),
];

/// Name, Auflösung, Bildrate und Tonrate höchstens, Güte, Mono
type Vorgabe = (Stufenname, u32, f64, f64, u32, bool);
const STUFEN: [Vorgabe; 7] = [
    (Stufenname::SehrHoch, u32::MAX, f64::MAX, 65.0, 192, false),
    (Stufenname::Hoch, 1080, f64::MAX, 58.0, 160, false),
    (Stufenname::Mittel, 1080, 30.0, 50.0, 128, false),
    (Stufenname::Kompakt, 720, 30.0, 45.0, 96, false),
    (Stufenname::Klein, 540, 30.0, 40.0, 64, false),
    (Stufenname::SehrKlein, 480, 30.0, 32.0, 48, true),
    (Stufenname::Winzig, 360, 15.0, 25.0, 32, true),
];

/// Was sich für ein Video anbieten lässt
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub struct Angebot {
    pub aufloesungen: Vec<Aufloesung>,
    pub bildraten: Vec<Bildrate>,
    pub stufen: Vec<Stufe>,
}

impl Angebot {
    pub fn fuer(quelle: &Quelldatei) -> Angebot {
        let (breite, hoehe) = quelle.bild.angezeigt();
        Angebot::aus(breite, hoehe, bildrate(quelle))
    }

    fn aus(breite: u32, hoehe: u32, rate: f64) -> Angebot {
        let kurz = breite.min(hoehe).max(1);
        let gerade = |name: u32| (name as f64 * hoehe as f64 / kurz as f64 / 2.0).round() as u32 * 2;
        let kleinere = HOEHEN.into_iter().filter(|h| *h < kurz);
        let kleinere = kleinere.map(|name| Aufloesung { name, hoehe: Some(gerade(name)) });
        let aufloesungen: Vec<_> = std::iter::once(Aufloesung { name: kurz, hoehe: None }).chain(kleinere).collect();
        let teiler: [u32; 3] = if rate > ZEITLUPE { [2, 4, 8] } else { [2, 3, 4] };
        let geteilt = teiler.into_iter().map(|t| rate / t as f64).filter(|r| *r >= BILDRATE_MINDESTENS);
        let geteilt = geteilt.map(|bilder| Bildrate { bilder, wahl: Some(bilder) });
        let bildraten: Vec<_> = std::iter::once(Bildrate { bilder: rate, wahl: None }).chain(geteilt).collect();
        let mut angebot = Angebot { aufloesungen, bildraten, stufen: Vec::new() };
        angebot.stufen = STUFEN
            .into_iter()
            .map(|(name, kante, rate, guete, ton_datenrate, mono)| {
                let (aufloesung, bildrate) = angebot.hoechstens(kante, rate);
                Stufe { name, aufloesung, bildrate, guete, ton_datenrate, mono }
            })
            .collect();
        angebot
    }

    fn hoechstens(&self, kante: u32, rate: f64) -> (Aufloesung, Bildrate) {
        // 30,3 zählt noch als 30
        let bildrate = self.bildraten.iter().find(|r| r.bilder <= rate * 1.05).or(self.bildraten.last());
        let aufloesung = self.aufloesungen.iter().find(|a| a.name <= kante).or(self.aufloesungen.last());
        (*aufloesung.expect("das Original ist immer dabei"), *bildrate.expect("das Original ist immer dabei"))
    }

    /// Auflösungen und Bildraten, zwischen denen eine Zielgröße wählt, von groß nach klein und ohne Doppel
    pub(crate) fn leiter(&self) -> Vec<(Aufloesung, Bildrate)> {
        let mut sprossen: Vec<_> = LEITER.into_iter().map(|(kante, rate)| self.hoechstens(kante, rate)).collect();
        sprossen.dedup();
        sprossen
    }
}

impl Stufe {
    /// Dieselbe Ausgabe mit den Werten dieser Stufe. Ohne eigene Wahl wird HEVC daraus, damit spart man am meisten.
    pub fn anwenden(&self, ausgabe: &Ausgabe) -> Ausgabe {
        Ausgabe {
            video: if ausgabe.video == Videoformat::H264 { Videoformat::H264 } else { Videoformat::Hevc },
            hoehe: self.aufloesung.hoehe,
            bildrate: self.bildrate.wahl,
            qualitaet: Qualitaet::Guete(self.guete),
            ton_datenrate: self.ton_datenrate,
            mono: self.mono,
            ..ausgabe.clone()
        }
    }
}

/// Übliche Bilder je Sekunde: aus dem mittleren Abstand, denn Aufnahmen mit Pausen zögen den Durchschnitt nach unten.
pub fn bildrate(quelle: &Quelldatei) -> f64 {
    let v = &quelle.verzeichnis;
    let anzahl = v.anzahl();
    let mut abstaende: Vec<i64> = (0..anzahl).map(|b| v.beginn(b + 1) - v.beginn(b)).filter(|a| *a > 0).collect();
    if abstaende.is_empty() {
        return 25.0;
    }
    abstaende.sort_unstable();
    let mitte = abstaende[abstaende.len() / 2];
    // Der Durchschnitt derer, die üblich lang sind: So wird aus 33 und 34 ms wieder 29,97.
    let uebliche = abstaende.iter().filter(|a| (**a - mitte).abs() * 5 <= mitte);
    let (summe, zahl) = uebliche.fold((0, 0), |(s, n), a| (s + a, n + 1));
    let rate = zahl as f64 * v.zeitbasis.nenner as f64 / (summe as f64 * v.zeitbasis.zaehler as f64);
    let glatt = rate.round();
    if (rate - glatt).abs() < 0.0005 * glatt {
        glatt
    } else {
        rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nichts_groesser_als_das_original() {
        let a = Angebot::aus(1280, 720, 25.0);
        assert_eq!(a.aufloesungen.iter().map(|a| a.name).collect::<Vec<_>>(), [720, 540, 480, 360, 240]);
        assert_eq!(a.aufloesungen[0].hoehe, None);
        assert_eq!(a.bildraten.iter().map(|b| b.bilder).collect::<Vec<_>>(), [25.0, 12.5]);
        assert_eq!((a.stufen[0].aufloesung.hoehe, a.stufen[3].aufloesung.hoehe), (None, None));
        assert_eq!((a.stufen[2].bildrate.wahl, a.stufen[6].bildrate.wahl), (None, Some(12.5)));
        let winzig = Angebot::aus(160, 120, 10.0);
        assert_eq!((winzig.aufloesungen.len(), winzig.bildraten.len(), winzig.stufen.len()), (1, 1, 7));
    }

    #[test]
    fn hochformat_zaehlt_die_kurze_seite() {
        let a = Angebot::aus(2160, 3840, 59.94);
        let hd = a.aufloesungen.iter().find(|a| a.name == 720).unwrap();
        assert_eq!(hd.hoehe, Some(1280));
        assert_eq!(a.stufen[2].bildrate.wahl, Some(29.97));
        assert_eq!(Angebot::aus(1920, 1080, 240.0).bildraten.last().unwrap().bilder, 30.0);
    }

    #[test]
    fn stufe_behaelt_was_sie_nicht_betrifft() {
        let vorher = Ausgabe { video: Videoformat::H264, ..Ausgabe::default() };
        let nachher = Angebot::aus(1920, 1080, 30.0).stufen[6].anwenden(&vorher);
        assert_eq!((nachher.video, nachher.hoehe, nachher.mono), (Videoformat::H264, Some(360), true));
        assert_eq!(nachher.untertitel, vorher.untertitel);
        assert_eq!(Angebot::aus(1920, 1080, 30.0).stufen[0].anwenden(&Ausgabe::default()).video, Videoformat::Hevc);
    }
}
