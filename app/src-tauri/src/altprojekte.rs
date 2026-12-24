//! Werkstatt, Teil Übernahme: Projekte der früheren Fassung ansehen und als eigene ablegen.

use crate::vertrag::Altprojektstand;
use crate::werkstatt::Werkstatt;
use cuttoffl_kern::fehler::Ergebnis;
use cuttoffl_kern::uebernahme;
use std::path::Path;
use uuid::Uuid;

impl Werkstatt {
    pub fn altprojekte(&self, ordner: &Path) -> Ergebnis<Vec<Altprojektstand>> {
        let alte = uebernahme::lesen(ordner)?.into_iter().map(|a| Altprojektstand {
            id: a.id,
            dauer: a.projekt.dauer().0,
            clips: a.projekt.clips.len(),
            schon_da: self.0.ablage.projektdatei(a.id).exists(),
            name: a.projekt.name,
            hinweise: a.hinweise,
        });
        Ok(alte.collect())
    }

    /// Legt die gewählten an. Ein schon übernommenes bleibt, wie es inzwischen ist.
    pub fn altprojekte_uebernehmen(&self, ordner: &Path, auswahl: &[Uuid]) -> Ergebnis<()> {
        let neue = uebernahme::lesen(ordner)?.into_iter().filter(|a| auswahl.contains(&a.id));
        // Das zuletzt bearbeitete kommt als letztes dran und steht damit auch hier vorn.
        for alt in neue.collect::<Vec<_>>().into_iter().rev() {
            if !self.0.ablage.projektdatei(alt.id).exists() {
                self.0.ablage.projekt_sichern(alt.id, &alt.projekt)?;
            }
        }
        Ok(())
    }
}
