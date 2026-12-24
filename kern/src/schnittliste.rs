//! Das Projekt des Nutzers: welche Videos es benutzt, welche Teile davon in welcher Reihenfolge laufen und wie das
//! Ergebnis aussehen soll. Die Quellen werden nur gelesen, nie verändert und nie kopiert.

use crate::fehler::{Ergebnis, Fehler};
use crate::zeit::Zeit;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

/// Format der Projektdatei. Steigt, wenn eine ältere Fassung der App die Datei nicht mehr richtig verstünde.
pub const FORMAT: u32 = 1;

/// Lautstärke eines Clips in Prozent des Originals
pub const LAUT_WIE_ORIGINAL: u16 = 100;
pub const LAUT_HOECHSTENS: u16 = 200;

fn wie_original() -> u16 {
    LAUT_WIE_ORIGINAL
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Quelle {
    pub id: Uuid,
    pub pfad: PathBuf,
}

/// Ein Stück einer Quelle: alle Bilder, die ab `von` und vor `bis` beginnen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: Uuid,
    pub quelle: Uuid,
    pub von: Zeit,
    pub bis: Zeit,
    /// In Prozent des Originals, 0 ist stumm
    #[serde(default = "wie_original")]
    pub lautstaerke: u16,
}

impl Clip {
    pub fn dauer(&self) -> Zeit {
        self.bis - self.von
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub enum Videoformat {
    /// So nah wie möglich an der Quelle: kopieren, was geht, und nur die Ränder neu rechnen
    WieQuelle,
    H264,
    Hevc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub enum Qualitaet {
    Hoch,
    Mittel,
    Klein,
    /// Feste Datenrate in Kilobit je Sekunde
    Datenrate(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub enum Behaelter {
    Mp4,
    Mov,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub struct Ausgabe {
    pub video: Videoformat,
    pub behaelter: Behaelter,
    /// Bildhöhe in Punkten; die Breite folgt dem Seitenverhältnis. Ohne Angabe wie die Quelle.
    pub hoehe: Option<u32>,
    pub qualitaet: Qualitaet,
    pub ton: bool,
    /// Datenrate des Tons in Kilobit je Sekunde
    pub ton_datenrate: u32,
}

impl Default for Ausgabe {
    fn default() -> Self {
        Ausgabe {
            video: Videoformat::WieQuelle,
            behaelter: Behaelter::Mp4,
            hoehe: None,
            qualitaet: Qualitaet::Hoch,
            ton: true,
            ton_datenrate: 192,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Projekt {
    pub format: u32,
    #[serde(default)]
    pub name: String,
    pub quellen: Vec<Quelle>,
    pub clips: Vec<Clip>,
    #[serde(default)]
    pub ausgabe: Ausgabe,
}

impl Default for Projekt {
    fn default() -> Self {
        Projekt {
            format: FORMAT,
            name: String::new(),
            quellen: Vec::new(),
            clips: Vec::new(),
            ausgabe: Ausgabe::default(),
        }
    }
}

impl Projekt {
    pub fn aus_json(text: &str) -> Ergebnis<Projekt> {
        #[derive(Deserialize)]
        struct NurFormat {
            format: u32,
        }
        // Erst das Format: eine neuere Datei soll das sagen und nicht an einem unbekannten Feld scheitern.
        let NurFormat { format } = serde_json::from_str(text)?;
        if format > FORMAT {
            return Err(Fehler::ProjektZuNeu(format));
        }
        let projekt: Projekt = serde_json::from_str(text)?;
        projekt.clips.iter().try_for_each(|clip| projekt.pruefen(clip))?;
        Ok(projekt)
    }

    pub fn als_json(&self) -> Ergebnis<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Nimmt ein Video auf. Ist es schon dabei, bleibt es bei der vorhandenen Quelle.
    pub fn quelle_aufnehmen(&mut self, pfad: impl Into<PathBuf>) -> Uuid {
        let pfad = pfad.into();
        if let Some(vorhanden) = self.quellen.iter().find(|q| q.pfad == pfad) {
            return vorhanden.id;
        }
        let id = Uuid::new_v4();
        self.quellen.push(Quelle { id, pfad });
        id
    }

    pub fn quelle(&self, id: Uuid) -> Option<&Quelle> {
        self.quellen.iter().find(|q| q.id == id)
    }

    /// Die Datei liegt jetzt woanders. Alle Clips bleiben, wie sie sind.
    pub fn quelle_umziehen(&mut self, id: Uuid, pfad: impl Into<PathBuf>) {
        if let Some(quelle) = self.quellen.iter_mut().find(|q| q.id == id) {
            quelle.pfad = pfad.into();
        }
    }

    /// Nimmt ein Video samt all seinen Clips aus dem Projekt. Die Datei selbst bleibt unberührt.
    pub fn quelle_entfernen(&mut self, id: Uuid) {
        self.quellen.retain(|q| q.id != id);
        self.clips.retain(|c| c.quelle != id);
    }

    /// Setzt einen neuen Clip an die Stelle `platz`, höchstens ans Ende.
    pub fn einfuegen(&mut self, platz: usize, quelle: Uuid, von: Zeit, bis: Zeit) -> Ergebnis<Uuid> {
        let clip = Clip { id: Uuid::new_v4(), quelle, von, bis, lautstaerke: LAUT_WIE_ORIGINAL };
        self.pruefen(&clip)?;
        let id = clip.id;
        self.clips.insert(platz.min(self.clips.len()), clip);
        Ok(id)
    }

    pub fn anhaengen(&mut self, quelle: Uuid, von: Zeit, bis: Zeit) -> Ergebnis<Uuid> {
        self.einfuegen(self.clips.len(), quelle, von, bis)
    }

    /// Teilt einen Clip an einer Stelle seiner Quelle; der hintere Teil bekommt eine eigene Kennung.
    pub fn teilen(&mut self, id: Uuid, bei: Zeit) -> Ergebnis<Uuid> {
        let platz = self.platz(id)?;
        let clip = &mut self.clips[platz];
        if bei <= clip.von || bei >= clip.bis {
            return Err(Fehler::Schnitt(
                "Hier lässt sich der Clip nicht teilen, die Stelle liegt an seinem Rand.".into(),
            ));
        }
        let hinten = Clip { id: Uuid::new_v4(), von: bei, ..clip.clone() };
        clip.bis = bei;
        let neu = hinten.id;
        self.clips.insert(platz + 1, hinten);
        Ok(neu)
    }

    pub fn trimmen(&mut self, id: Uuid, von: Zeit, bis: Zeit) -> Ergebnis<()> {
        let platz = self.platz(id)?;
        let neu = Clip { von, bis, ..self.clips[platz].clone() };
        self.pruefen(&neu)?;
        self.clips[platz] = neu;
        Ok(())
    }

    pub fn lautstaerke(&mut self, id: Uuid, prozent: u16) -> Ergebnis<()> {
        let platz = self.platz(id)?;
        self.clips[platz].lautstaerke = prozent.min(LAUT_HOECHSTENS);
        Ok(())
    }

    /// Verschiebt einen Clip so, dass er danach an der Stelle `platz` steht.
    pub fn verschieben(&mut self, id: Uuid, platz: usize) -> Ergebnis<()> {
        let clip = self.clips.remove(self.platz(id)?);
        self.clips.insert(platz.min(self.clips.len()), clip);
        Ok(())
    }

    pub fn entfernen(&mut self, id: Uuid) -> Ergebnis<Clip> {
        let platz = self.platz(id)?;
        Ok(self.clips.remove(platz))
    }

    fn platz(&self, id: Uuid) -> Ergebnis<usize> {
        self.clips
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| Fehler::Schnitt("Diesen Clip gibt es in der Schnittliste nicht mehr.".into()))
    }

    fn pruefen(&self, clip: &Clip) -> Ergebnis<()> {
        if self.quelle(clip.quelle).is_none() {
            return Err(Fehler::Schnitt("Das Video zu diesem Clip gehört nicht zum Projekt.".into()));
        }
        if clip.von < Zeit::NULL || clip.bis <= clip.von {
            return Err(Fehler::Schnitt("Das Ende eines Clips muss nach seinem Anfang liegen.".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sek(s: i64) -> Zeit {
        Zeit(s * 1_000_000)
    }

    fn mit_clip() -> (Projekt, Uuid) {
        let mut p = Projekt::default();
        let q = p.quelle_aufnehmen("a.mp4");
        let c = p.anhaengen(q, sek(2), sek(8)).unwrap();
        (p, c)
    }

    fn grenzen(p: &Projekt) -> Vec<(i64, i64)> {
        p.clips.iter().map(|c| (c.von.0 / 1_000_000, c.bis.0 / 1_000_000)).collect()
    }

    #[test]
    fn dieselbe_datei_ist_eine_quelle() {
        let mut p = Projekt::default();
        assert_eq!(p.quelle_aufnehmen("a.mp4"), p.quelle_aufnehmen("a.mp4"));
        assert_eq!(p.quellen.len(), 1);
    }

    #[test]
    fn teilen_verschieben_entfernen() {
        let (mut p, vorn) = mit_clip();
        let hinten = p.teilen(vorn, sek(5)).unwrap();
        assert_eq!(grenzen(&p), [(2, 5), (5, 8)]);
        p.verschieben(hinten, 0).unwrap();
        assert_eq!(grenzen(&p), [(5, 8), (2, 5)]);
        p.verschieben(hinten, 99).unwrap();
        assert_eq!(grenzen(&p), [(2, 5), (5, 8)]);
        p.entfernen(vorn).unwrap();
        assert_eq!(grenzen(&p), [(5, 8)]);
        assert!(p.entfernen(vorn).is_err());
    }

    #[test]
    fn unsinnige_schnitte_aendern_nichts() {
        let (mut p, c) = mit_clip();
        let vorher = p.clone();
        assert!(p.teilen(c, sek(2)).is_err());
        assert!(p.teilen(c, sek(8)).is_err());
        assert!(p.trimmen(c, sek(4), sek(4)).is_err());
        assert!(p.trimmen(c, sek(-1), sek(4)).is_err());
        assert!(p.anhaengen(Uuid::new_v4(), sek(0), sek(1)).is_err());
        assert_eq!(p, vorher);
    }

    #[test]
    fn lautstaerke_bleibt_im_rahmen_und_beim_teilen() {
        let (mut p, c) = mit_clip();
        p.lautstaerke(c, 999).unwrap();
        let hinten = p.teilen(c, sek(5)).unwrap();
        assert!(p.clips.iter().all(|c| c.lautstaerke == LAUT_HOECHSTENS));
        assert_eq!(p.clips[1].id, hinten);
    }

    #[test]
    fn video_entfernen_nimmt_seine_clips_mit() {
        let (mut p, _) = mit_clip();
        let zweite = p.quelle_aufnehmen("b.mp4");
        let bleibt = p.anhaengen(zweite, sek(0), sek(1)).unwrap();
        p.quelle_entfernen(p.quellen[0].id);
        assert_eq!((p.quellen.len(), p.clips.len(), p.clips[0].id), (1, 1, bleibt));
    }

    #[test]
    fn datei_ohne_name_und_lautstaerke_laesst_sich_laden() {
        let (p, _) = mit_clip();
        let mut alt: serde_json::Value = serde_json::from_str(&p.als_json().unwrap()).unwrap();
        alt.as_object_mut().unwrap().remove("name");
        alt["clips"][0].as_object_mut().unwrap().remove("lautstaerke");
        assert_eq!(Projekt::aus_json(&alt.to_string()).unwrap(), p);
    }

    #[test]
    fn speichern_und_laden() {
        let (mut p, _) = mit_clip();
        p.ausgabe.qualitaet = Qualitaet::Datenrate(8000);
        assert_eq!(Projekt::aus_json(&p.als_json().unwrap()).unwrap(), p);
    }

    #[test]
    fn neueres_format_und_kaputte_clips_werden_abgelehnt() {
        assert!(matches!(Projekt::aus_json(r#"{"format": 99, "neu": 1}"#), Err(Fehler::ProjektZuNeu(99))));
        let (mut p, _) = mit_clip();
        p.clips[0].bis = p.clips[0].von;
        assert!(Projekt::aus_json(&p.als_json().unwrap()).is_err());
    }
}
