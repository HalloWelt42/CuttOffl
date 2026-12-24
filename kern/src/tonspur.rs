//! Die Tonspur unter dem Film: Musik, Sprache oder Geräusche aus eigenen Dateien, jedes Stück an seinem festen Platz.
//! Stücke dürfen sich überlappen, dann sind beide zu hören.

use crate::fehler::{Ergebnis, Fehler};
use crate::programm::{als_datei, Laufend, Werkzeuge};
use crate::quelle;
use crate::schnittliste::{anzeigename, LAUT_HOECHSTENS, LAUT_WIE_ORIGINAL};
use crate::steuerung::Steuerung;
use crate::zeit::Zeit;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tonstueck {
    pub id: Uuid,
    pub pfad: PathBuf,
    /// Wie das Stück heißt, wenn die Datei selbst keinen brauchbaren Namen hat
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Welcher Teil der Datei zu hören ist
    pub von: Zeit,
    pub bis: Zeit,
    /// Wo im Film er beginnt
    pub ab: Zeit,
    /// In Prozent des Originals, 0 ist stumm
    pub lautstaerke: u16,
    #[serde(default)]
    pub einblenden: Zeit,
    #[serde(default)]
    pub ausblenden: Zeit,
}

impl Tonstueck {
    pub fn neu(pfad: PathBuf, dauer: Zeit, ab: Zeit) -> Tonstueck {
        Tonstueck {
            id: Uuid::new_v4(),
            pfad,
            name: None,
            von: Zeit::NULL,
            bis: dauer,
            ab,
            lautstaerke: LAUT_WIE_ORIGINAL,
            einblenden: Zeit::NULL,
            ausblenden: Zeit::NULL,
        }
    }

    pub fn anzeigename(&self) -> String {
        anzeigename(&self.name, &self.pfad)
    }

    pub fn dauer(&self) -> Zeit {
        self.bis - self.von
    }

    /// Wo im Film das Stück endet
    pub fn ende(&self) -> Zeit {
        self.ab + self.dauer()
    }

    /// Hält Lautstärke und Blenden im Rahmen; beide Blenden zusammen sind nie länger als das Stück.
    pub(crate) fn einpassen(&mut self) {
        self.lautstaerke = self.lautstaerke.min(LAUT_HOECHSTENS);
        let dauer = self.dauer().max(Zeit::NULL);
        self.einblenden = self.einblenden.clamp(Zeit::NULL, dauer);
        self.ausblenden = self.ausblenden.clamp(Zeit::NULL, dauer - self.einblenden);
    }

    pub(crate) fn pruefen(&self) -> Ergebnis<()> {
        if self.von < Zeit::NULL || self.bis <= self.von || self.ab < Zeit::NULL {
            return Err(Fehler::Schnitt("Ein Stück der Tonspur hat keine gültigen Zeiten.".into()));
        }
        Ok(())
    }

    /// Zwei Teile, die zusammen klingen wie vorher: Eingeblendet wird nur vorn, ausgeblendet nur hinten.
    pub(crate) fn teilen(&self, bei: Zeit) -> Ergebnis<(Tonstueck, Tonstueck)> {
        if bei <= self.ab || bei >= self.ende() {
            return Err(Fehler::Schnitt(
                "Hier lässt sich das Stück nicht teilen, die Stelle liegt an seinem Rand.".into(),
            ));
        }
        let mitte = self.von + (bei - self.ab);
        let mut vorn = Tonstueck { bis: mitte, ausblenden: Zeit::NULL, ..self.clone() };
        let mut hinten = Tonstueck { id: Uuid::new_v4(), von: mitte, ab: bei, einblenden: Zeit::NULL, ..self.clone() };
        vorn.einpassen();
        hinten.einpassen();
        Ok((vorn, hinten))
    }

    /// Was davon in einem Film dieser Länge zu hören ist. Endet der Film früher, wird zu seinem Ende hin ausgeblendet.
    pub fn im_film(&self, filmdauer: Zeit) -> Option<Tonstueck> {
        let mut stueck = self.clone();
        stueck.bis = stueck.bis.min(stueck.von + (filmdauer - stueck.ab));
        stueck.einpassen();
        (stueck.bis > stueck.von).then_some(stueck)
    }
}

/// Was die Tonspur von einer Datei wissen muss. Es darf auch ein Video sein, dann zählt nur sein Ton.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tondatei {
    pub pfad: PathBuf,
    /// Nummer des Datenstroms in der Datei
    pub strom: u32,
    pub codec: String,
    pub kanaele: u32,
    pub dauer: Zeit,
    /// Zeit der Datei, die beim Abspielen als 0 gilt
    pub nullpunkt: Zeit,
}

impl Tondatei {
    pub fn lesen(werkzeuge: &Werkzeuge, pfad: &Path, steuerung: &Steuerung) -> Ergebnis<Tondatei> {
        quelle::tondatei_lesen(werkzeuge, pfad, steuerung)
    }

    pub fn tonort(&self) -> Tonort<'_> {
        Tonort { pfad: &self.pfad, strom: self.strom, nullpunkt: self.nullpunkt }
    }
}

/// Ein Tonstrom in einer Datei, ob Video oder Musik
#[derive(Debug, Clone, Copy)]
pub struct Tonort<'a> {
    pub pfad: &'a Path,
    pub strom: u32,
    pub nullpunkt: Zeit,
}

impl Tonort<'_> {
    /// Liest den Ton als einen Kanal mit 16 Bit; das erste Muster gehört zur Zeit 0.
    pub(crate) fn proben(&self, werkzeuge: &Werkzeuge, rate: usize) -> Ergebnis<Laufend> {
        let mut befehl = werkzeuge.ffmpeg();
        befehl.arg("-copyts").arg("-i").arg(als_datei(self.pfad)).args(["-map", &format!("0:{}", self.strom)]);
        befehl.args(["-af", &self.ab_null(rate), "-ac", "1", "-f", "s16le", "pipe:1"]);
        Laufend::starten(befehl, false)
    }

    /// Der Filter, der den Ton ab dem Nullpunkt lückenlos macht
    pub(crate) fn ab_null(&self, rate: usize) -> String {
        format!("asetpts=PTS-{:.6}/TB,aresample={rate}:async=1:first_pts=0", self.nullpunkt.sekunden())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schnittliste::Projekt;

    fn sek(s: i64) -> Zeit {
        Zeit(s * 1_000_000)
    }

    fn stueck() -> Tonstueck {
        Tonstueck { einblenden: sek(2), ausblenden: sek(3), ..Tonstueck::neu("a.mp3".into(), sek(60), sek(10)) }
    }

    #[test]
    fn teilen_behaelt_die_blenden_aussen() {
        let (vorn, hinten) = stueck().teilen(sek(30)).unwrap();
        assert_eq!(
            (vorn.von, vorn.bis, vorn.ab, vorn.einblenden, vorn.ausblenden),
            (sek(0), sek(20), sek(10), sek(2), sek(0))
        );
        assert_eq!(
            (hinten.von, hinten.bis, hinten.ab, hinten.einblenden, hinten.ausblenden),
            (sek(20), sek(60), sek(30), sek(0), sek(3))
        );
        assert!(stueck().teilen(sek(10)).is_err() && stueck().teilen(sek(70)).is_err());
    }

    #[test]
    fn der_film_schneidet_ab_was_ueberhaengt() {
        let s = stueck();
        let gehoert = s.im_film(sek(40)).unwrap();
        assert_eq!((gehoert.dauer(), gehoert.ausblenden), (sek(30), sek(3)));
        assert_eq!(s.im_film(sek(100)), Some(s.clone()));
        assert_eq!(s.im_film(sek(10)), None);
    }

    #[test]
    fn aendern_haelt_den_rahmen() {
        let mut p = Projekt::default();
        let id = p.ton_einfuegen(stueck()).unwrap();
        p.ton_aendern(id, |t| {
            t.lautstaerke = 999;
            t.bis = sek(4);
        })
        .unwrap();
        let t = &p.tonspur[0];
        assert_eq!((t.lautstaerke, t.einblenden, t.ausblenden), (LAUT_HOECHSTENS, sek(2), sek(2)));
        let vorher = p.clone();
        assert!(p.ton_aendern(id, |t| t.bis = t.von).is_err());
        assert!(p.ton_aendern(id, |t| t.ab = Zeit(-1)).is_err());
        assert_eq!(p, vorher);
        let hinten = p.ton_teilen(id, sek(12)).unwrap();
        p.ton_entfernen(id).unwrap();
        assert_eq!((p.tonspur.len(), p.tonspur[0].id), (1, hinten));
    }
}
