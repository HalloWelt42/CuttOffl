//! Das Projekt des Nutzers: welche Videos es benutzt, welche Teile davon in welcher Reihenfolge laufen und wie das
//! Ergebnis aussehen soll. Die Quellen werden nur gelesen, nie verändert und nie kopiert.

use crate::fehler::{Ergebnis, Fehler};
use crate::quelle::Quelldatei;
use crate::tonspur::Tonstueck;
use crate::untertitel::{Untertitel, Zeile};
use crate::zeit::Zeit;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Format der Projektdatei. Steigt, wenn eine ältere Fassung der App die Datei nicht mehr richtig verstünde.
///
/// - 1: Videos, Clips, Ausgabe
/// - 2: dazu Untertitel und Tonspur; der Ton der Ausgabe ist eine Wahl aus dreien
/// - 3: Qualität als Zahl oder Zielgröße, dazu Bildrate und Mono
pub const FORMAT: u32 = 3;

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
    /// Wie das Video heißt, wenn die Datei selbst keinen brauchbaren Namen hat
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Quelle {
    pub fn anzeigename(&self) -> String {
        anzeigename(&self.name, &self.pfad)
    }
}

pub(crate) fn anzeigename(name: &Option<String>, pfad: &Path) -> String {
    name.clone().unwrap_or_else(|| pfad.file_name().unwrap_or_default().to_string_lossy().into_owned())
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

/// Wonach sich richtet, wie genau die Bilder gespeichert werden. Zählt nur, wo neu gerechnet wird.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub enum Qualitaet {
    /// Gleichbleibende Güte von 1 bis 100; wie groß die Datei wird, hängt vom Inhalt ab
    Guete(f64),
    /// So viele Bytes darf die Datei höchstens haben, Ton eingerechnet
    Groesse(#[cfg_attr(feature = "vertrag", ts(type = "number"))] u64),
    /// Feste Datenrate in Kilobit je Sekunde
    Datenrate(u32),
}

impl Qualitaet {
    /// Kaum vom Original zu unterscheiden
    pub const HOCH: Qualitaet = Qualitaet::Guete(75.0);
    pub const MITTEL: Qualitaet = Qualitaet::Guete(60.0);
    pub const KLEIN: Qualitaet = Qualitaet::Guete(45.0);
}

/// Bis Format 2 gab es drei Stufen mit Namen.
fn qualitaet<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Qualitaet, D::Error> {
    #[derive(Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum Stufe {
        Hoch,
        Mittel,
        Klein,
    }
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Angabe {
        Alt(Stufe),
        Neu(Qualitaet),
    }
    Ok(match Angabe::deserialize(d)? {
        Angabe::Alt(Stufe::Hoch) => Qualitaet::HOCH,
        Angabe::Alt(Stufe::Mittel) => Qualitaet::MITTEL,
        Angabe::Alt(Stufe::Klein) => Qualitaet::KLEIN,
        Angabe::Neu(wahl) => wahl,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub enum Behaelter {
    Mp4,
    Mov,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub enum Tonwahl {
    Original,
    /// Leise Stellen lauter, laute leiser, der ganze Film auf übliche Lautheit
    GleichLaut,
    Ohne,
}

/// Format 1 kannte nur mit und ohne Ton.
fn tonwahl<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Tonwahl, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Angabe {
        Alt(bool),
        Neu(Tonwahl),
    }
    Ok(match Angabe::deserialize(d)? {
        Angabe::Alt(true) => Tonwahl::Original,
        Angabe::Alt(false) => Tonwahl::Ohne,
        Angabe::Neu(wahl) => wahl,
    })
}

/// Was der Export mit den Untertiteln macht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub enum Untertitelwahl {
    Ohne,
    /// Als SRT neben dem Film
    Datei,
    /// Fest im Bild; dafür wird jedes Bild neu gerechnet
    Bild,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub struct Ausgabe {
    pub video: Videoformat,
    pub behaelter: Behaelter,
    /// Bildhöhe in Punkten; die Breite folgt dem Seitenverhältnis. Ohne Angabe wie die Quelle.
    pub hoehe: Option<u32>,
    /// So viele Bilder je Sekunde bleiben höchstens. Ohne Angabe alle; mehr als die Quelle hat, werden es nie.
    pub bildrate: Option<f64>,
    #[serde(deserialize_with = "qualitaet")]
    pub qualitaet: Qualitaet,
    #[serde(deserialize_with = "tonwahl")]
    pub ton: Tonwahl,
    /// Datenrate des Tons in Kilobit je Sekunde
    pub ton_datenrate: u32,
    /// Alle Kanäle auf einen gemischt
    pub mono: bool,
    pub untertitel: Untertitelwahl,
}

impl Default for Ausgabe {
    fn default() -> Self {
        Ausgabe {
            video: Videoformat::WieQuelle,
            behaelter: Behaelter::Mp4,
            hoehe: None,
            bildrate: None,
            qualitaet: Qualitaet::HOCH,
            ton: Tonwahl::Original,
            ton_datenrate: 192,
            mono: false,
            untertitel: Untertitelwahl::Datei,
        }
    }
}

impl Ausgabe {
    /// Bleibt das Bild, soweit es geht, unangetastet?
    pub fn wie_quelle(&self) -> bool {
        let frei = self.hoehe.is_none() && self.bildrate.is_none() && !matches!(self.qualitaet, Qualitaet::Groesse(_));
        self.video == Videoformat::WieQuelle && frei
    }

    /// Dieselbe Ausgabe, aber so, dass möglichst viel aus dem Original kopiert wird
    pub fn wie_original(&self) -> Ausgabe {
        let untertitel = match self.untertitel {
            Untertitelwahl::Bild => Untertitelwahl::Datei,
            andere => andere,
        };
        Ausgabe { behaelter: self.behaelter, ton: self.ton, untertitel, ..Ausgabe::default() }
    }

    /// Kilobit je Sekunde, die der Ton braucht
    pub fn tonrate(&self) -> u32 {
        if self.ton == Tonwahl::Ohne {
            0
        } else {
            self.ton_datenrate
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
    /// Zeilen aller Videos, nach ihrer Zeit geordnet
    #[serde(default)]
    pub untertitel: Vec<Untertitel>,
    /// Musik und anderer Ton unter dem Film
    #[serde(default)]
    pub tonspur: Vec<Tonstueck>,
    /// Der Ton der Videos schweigt, zu hören ist nur die Tonspur.
    #[serde(default)]
    pub videoton_aus: bool,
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
            untertitel: Vec::new(),
            tonspur: Vec::new(),
            videoton_aus: false,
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
        let mut projekt: Projekt = serde_json::from_str(text)?;
        projekt.format = FORMAT;
        projekt.clips.iter().try_for_each(|clip| projekt.pruefen(clip))?;
        projekt.tonspur.iter().try_for_each(Tonstueck::pruefen)?;
        Ok(projekt)
    }

    /// Dasselbe Projekt, aber nur der Teil des Films von `von` bis `bis`.
    pub fn ausschnitt(&self, von: Zeit, bis: Zeit) -> Projekt {
        let mut teil = self.clone();
        let mut ab = Zeit::NULL;
        teil.clips.retain_mut(|c| {
            let (beginn, ende) = (ab, ab + c.dauer());
            ab = ende;
            c.bis = c.bis - (ende - bis).max(Zeit::NULL);
            c.von = c.von + (von - beginn).max(Zeit::NULL);
            c.bis > c.von
        });
        teil.tonspur.retain_mut(|t| {
            let weg = (von - t.ab).max(Zeit::NULL);
            t.von = t.von + weg;
            t.einblenden = (t.einblenden - weg).max(Zeit::NULL);
            t.ab = (t.ab - von).max(Zeit::NULL);
            t.bis > t.von
        });
        teil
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
        self.quellen.push(Quelle { id, pfad, name: None });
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

    /// Nimmt ein Video samt all seinen Clips und Untertiteln aus dem Projekt. Die Datei selbst bleibt unberührt.
    pub fn quelle_entfernen(&mut self, id: Uuid) {
        self.quellen.retain(|q| q.id != id);
        self.clips.retain(|c| c.quelle != id);
        self.untertitel.retain(|u| u.quelle != id);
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

    /// Legt die Schnitte eines Videos auf seine Bilder. Projekte aus anderer Hand nennen auch Zeiten mitten im Bild.
    /// Sagt, ob sich etwas geändert hat.
    pub fn einrasten(&mut self, id: Uuid, quelle: &Quelldatei) -> bool {
        let mut geaendert = false;
        for clip in self.clips.iter_mut().filter(|c| c.quelle == id) {
            let (von, bis) = (quelle.einrasten(clip.von), quelle.einrasten(clip.bis));
            if von < bis && (von, bis) != (clip.von, clip.bis) {
                (clip.von, clip.bis) = (von, bis);
                geaendert = true;
            }
        }
        geaendert
    }

    /// Länge des Films
    pub fn dauer(&self) -> Zeit {
        self.clips.iter().fold(Zeit::NULL, |summe, c| summe + c.dauer())
    }

    // ---------- Untertitel ----------

    /// Setzt alle Zeilen eines Videos neu, etwa aus einer SRT-Datei.
    pub fn untertitel_ersetzen(&mut self, quelle: Uuid, zeilen: Vec<Zeile>) {
        self.untertitel.retain(|u| u.quelle != quelle);
        let neu =
            zeilen.into_iter().map(|z| Untertitel { id: Uuid::new_v4(), quelle, von: z.von, bis: z.bis, text: z.text });
        self.untertitel.extend(neu);
        self.untertitel_ordnen();
    }

    pub fn untertitel_einfuegen(&mut self, quelle: Uuid, zeile: Zeile) -> Ergebnis<Uuid> {
        let id = Uuid::new_v4();
        self.untertitel.push(Untertitel { id, quelle, von: zeile.von, bis: zeile.bis, text: zeile.text });
        self.untertitel_aendern(id, |_| {})?;
        Ok(id)
    }

    /// Ändert Text oder Zeiten einer Zeile.
    pub fn untertitel_aendern(&mut self, id: Uuid, aendern: impl FnOnce(&mut Untertitel)) -> Ergebnis<()> {
        let zeile = self
            .untertitel
            .iter_mut()
            .find(|u| u.id == id)
            .ok_or_else(|| Fehler::Schnitt("Diesen Untertitel gibt es nicht mehr.".into()))?;
        aendern(zeile);
        if zeile.von < Zeit::NULL || zeile.bis <= zeile.von {
            return Err(Fehler::Schnitt("Das Ende eines Untertitels muss nach seinem Anfang liegen.".into()));
        }
        self.untertitel_ordnen();
        Ok(())
    }

    pub fn untertitel_entfernen(&mut self, id: Uuid) {
        self.untertitel.retain(|u| u.id != id);
    }

    fn untertitel_ordnen(&mut self) {
        self.untertitel.sort_by_key(|u| (u.quelle, u.von, u.bis));
    }

    // ---------- Tonspur ----------

    pub fn ton_einfuegen(&mut self, stueck: Tonstueck) -> Ergebnis<Uuid> {
        stueck.pruefen()?;
        let id = stueck.id;
        self.tonspur.push(stueck);
        Ok(id)
    }

    /// Ändert ein Stück der Tonspur; Blenden und Lautstärke bleiben dabei von selbst im Rahmen.
    pub fn ton_aendern(&mut self, id: Uuid, aendern: impl FnOnce(&mut Tonstueck)) -> Ergebnis<()> {
        let platz = self.tonplatz(id)?;
        let mut neu = self.tonspur[platz].clone();
        aendern(&mut neu);
        neu.einpassen();
        neu.pruefen()?;
        self.tonspur[platz] = neu;
        Ok(())
    }

    /// Teilt ein Stück an einer Stelle des Films; der hintere Teil bekommt eine eigene Kennung.
    pub fn ton_teilen(&mut self, id: Uuid, bei: Zeit) -> Ergebnis<Uuid> {
        let platz = self.tonplatz(id)?;
        let (vorn, hinten) = self.tonspur[platz].teilen(bei)?;
        let neu = hinten.id;
        self.tonspur[platz] = vorn;
        self.tonspur.insert(platz + 1, hinten);
        Ok(neu)
    }

    /// Eine Datei der Tonspur liegt jetzt woanders. Alle Stücke daraus bleiben, wie sie sind.
    pub fn ton_umziehen(&mut self, alt: &Path, neu: &Path) {
        self.tonspur.iter_mut().filter(|t| t.pfad == alt).for_each(|t| t.pfad = neu.to_path_buf());
    }

    pub fn ton_entfernen(&mut self, id: Uuid) -> Ergebnis<()> {
        let platz = self.tonplatz(id)?;
        self.tonspur.remove(platz);
        Ok(())
    }

    fn tonplatz(&self, id: Uuid) -> Ergebnis<usize> {
        self.tonspur
            .iter()
            .position(|t| t.id == id)
            .ok_or_else(|| Fehler::Schnitt("Dieses Stück gibt es in der Tonspur nicht mehr.".into()))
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
    fn projekt_im_ersten_format_laesst_sich_laden() {
        for (alt, neu) in [(true, Tonwahl::Original), (false, Tonwahl::Ohne)] {
            let text = format!(r#"{{"format": 1, "quellen": [], "clips": [], "ausgabe": {{"ton": {alt}}}}}"#);
            let p = Projekt::aus_json(&text).unwrap();
            assert_eq!((p.format, p.ausgabe.ton, p.tonspur.len()), (FORMAT, neu, 0));
        }
    }

    #[test]
    fn stufen_mit_namen_werden_zahlen() {
        for (alt, neu) in [
            (r#""hoch""#, Qualitaet::HOCH),
            (r#""klein""#, Qualitaet::KLEIN),
            (r#"{"datenrate": 900}"#, Qualitaet::Datenrate(900)),
            (r#"{"groesse": 25000000}"#, Qualitaet::Groesse(25_000_000)),
        ] {
            let text = format!(r#"{{"format": 2, "quellen": [], "clips": [], "ausgabe": {{"qualitaet": {alt}}}}}"#);
            let ausgabe = Projekt::aus_json(&text).unwrap().ausgabe;
            assert_eq!((ausgabe.qualitaet, ausgabe.mono, ausgabe.bildrate), (neu, false, None));
        }
    }

    #[test]
    fn ausschnitt_nimmt_nur_was_dazwischen_liegt() {
        let mut p = Projekt::default();
        let q = p.quelle_aufnehmen("a.mp4");
        p.anhaengen(q, sek(10), sek(14)).unwrap();
        p.anhaengen(q, sek(30), sek(40)).unwrap();
        p.ton_einfuegen(Tonstueck::neu("m.wav".into(), sek(20), sek(1))).unwrap();
        let teil = p.ausschnitt(sek(3), sek(6));
        let clips: Vec<_> = teil.clips.iter().map(|c| (c.von, c.bis)).collect();
        assert_eq!(clips, [(sek(13), sek(14)), (sek(30), sek(32))]);
        assert_eq!((teil.tonspur[0].ab, teil.tonspur[0].von), (sek(0), sek(2)));
        assert_eq!(p.ausschnitt(sek(5), sek(99)).dauer(), sek(9));
    }

    #[test]
    fn untertitel_bleiben_geordnet_und_gehen_mit_dem_video() {
        let (mut p, _) = mit_clip();
        let q = p.quellen[0].id;
        let zeile = |von, bis| Zeile { von: sek(von), bis: sek(bis), text: "a".into() };
        p.untertitel_ersetzen(q, vec![zeile(1, 2), zeile(5, 6)]);
        let mitte = p.untertitel_einfuegen(q, zeile(3, 4)).unwrap();
        assert_eq!(p.untertitel[1].id, mitte);
        assert!(p.untertitel_aendern(mitte, |u| u.bis = u.von).is_err());
        p.quelle_entfernen(q);
        assert!(p.untertitel.is_empty());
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
