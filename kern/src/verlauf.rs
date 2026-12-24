//! Rückgängig und Wiederholen: das Projekt mit allen Ständen, die es in dieser Sitzung hatte.

use crate::fehler::Ergebnis;
use crate::schnittliste::Projekt;

/// So viele Schritte lassen sich zurücknehmen. Ein Stand ist klein, die Videos stehen nur als Pfad darin.
const SCHRITTE: usize = 200;

#[derive(Debug, Clone, Default)]
pub struct Verlauf {
    projekt: Projekt,
    zurueck: Vec<Projekt>,
    vor: Vec<Projekt>,
    /// Woran die letzte Änderung zog. Folgt gleich noch eine daran, wird daraus ein einziger Schritt.
    zug: Option<String>,
}

impl Verlauf {
    pub fn neu(projekt: Projekt) -> Verlauf {
        Verlauf { projekt, ..Verlauf::default() }
    }

    pub fn projekt(&self) -> &Projekt {
        &self.projekt
    }

    /// Ändert das Projekt und merkt sich den Stand davor. Schlägt die Änderung fehl, bleibt alles, wie es war.
    pub fn aendern<T>(&mut self, aenderung: impl FnOnce(&mut Projekt) -> Ergebnis<T>) -> Ergebnis<T> {
        self.eintragen(None, aenderung)
    }

    /// Wie [`Verlauf::aendern`], für Regler: Aufeinanderfolgende Änderungen mit demselben `zug` zählen als eine.
    pub fn ziehen<T>(&mut self, zug: String, aenderung: impl FnOnce(&mut Projekt) -> Ergebnis<T>) -> Ergebnis<T> {
        self.eintragen(Some(zug), aenderung)
    }

    fn eintragen<T>(
        &mut self,
        zug: Option<String>,
        aenderung: impl FnOnce(&mut Projekt) -> Ergebnis<T>,
    ) -> Ergebnis<T> {
        let mut neu = self.projekt.clone();
        let ergebnis = aenderung(&mut neu)?;
        if neu == self.projekt {
            return Ok(ergebnis);
        }
        let davor = std::mem::replace(&mut self.projekt, neu);
        if zug.is_none() || zug != self.zug {
            self.zurueck.push(davor);
            if self.zurueck.len() > SCHRITTE {
                self.zurueck.remove(0);
            }
        }
        self.zug = zug;
        self.vor.clear();
        Ok(ergebnis)
    }

    /// Ändert, was kein Schritt im Schnitt ist und deshalb auch beim Zurücknehmen gilt: Name, neuer Ort eines Videos.
    pub fn ueberall(&mut self, aenderung: impl Fn(&mut Projekt)) {
        self.zurueck.iter_mut().chain(&mut self.vor).for_each(&aenderung);
        aenderung(&mut self.projekt);
    }

    pub fn kann_zurueck(&self) -> bool {
        !self.zurueck.is_empty()
    }

    pub fn kann_vor(&self) -> bool {
        !self.vor.is_empty()
    }

    /// Nimmt den letzten Schritt zurück. `false`, wenn es keinen gibt.
    pub fn zurueck(&mut self) -> bool {
        let Some(davor) = self.zurueck.pop() else { return false };
        self.vor.push(std::mem::replace(&mut self.projekt, davor));
        self.zug = None;
        true
    }

    pub fn vor(&mut self) -> bool {
        let Some(danach) = self.vor.pop() else { return false };
        self.zurueck.push(std::mem::replace(&mut self.projekt, danach));
        self.zug = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zeit::Zeit;
    use uuid::Uuid;

    fn mit_clip() -> (Verlauf, Uuid) {
        let mut verlauf = Verlauf::default();
        let clip = verlauf
            .aendern(|p| {
                let quelle = p.quelle_aufnehmen("a.mp4");
                p.anhaengen(quelle, Zeit(0), Zeit(8_000_000))
            })
            .unwrap();
        (verlauf, clip)
    }

    #[test]
    fn zurueck_und_vor_treffen_denselben_stand() {
        let (mut v, clip) = mit_clip();
        v.aendern(|p| p.teilen(clip, Zeit(3_000_000))).unwrap();
        let geteilt = v.projekt().clone();
        assert!(v.zurueck());
        assert_eq!(v.projekt().clips.len(), 1);
        assert!(v.vor());
        assert_eq!(*v.projekt(), geteilt);
        assert!(!v.vor());
    }

    #[test]
    fn ein_zug_am_regler_ist_ein_schritt() {
        let (mut v, clip) = mit_clip();
        for wert in [90, 80, 70] {
            v.ziehen(format!("ton {clip}"), |p| p.lautstaerke(clip, wert)).unwrap();
        }
        assert_eq!(v.projekt().clips[0].lautstaerke, 70);
        v.zurueck();
        assert_eq!(v.projekt().clips[0].lautstaerke, 100);
    }

    #[test]
    fn fehlschlag_und_leere_aenderung_sind_kein_schritt() {
        let (mut v, clip) = mit_clip();
        assert!(v.aendern(|p| p.teilen(clip, Zeit(0))).is_err());
        v.aendern(|p| p.lautstaerke(clip, 100)).unwrap();
        v.zurueck();
        assert!(v.projekt().clips.is_empty());
        assert!(!v.kann_zurueck());
    }

    #[test]
    fn neuer_name_bleibt_beim_zuruecknehmen() {
        let (mut v, _) = mit_clip();
        v.ueberall(|p| p.name = "See".into());
        v.zurueck();
        assert_eq!(v.projekt().name, "See");
    }
}
