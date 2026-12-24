//! Was die App dauerhaft behält: Projekte, Einstellungen und die Liste der Exporte, jedes als lesbare JSON-Datei.
//! Geschrieben wird immer erst daneben und dann getauscht, damit ein Absturz nie eine halbe Datei hinterlässt.

use crate::vertrag::{Einstellungen, Exporteintrag, Projekteintrag};
use cuttoffl_kern::fehler::{Ergebnis, Fehler};
use cuttoffl_kern::schnittliste::Projekt;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct Ablage {
    ordner: PathBuf,
}

impl Ablage {
    pub fn neu(ordner: PathBuf) -> Ergebnis<Ablage> {
        let ablage = Ablage { ordner };
        let projekte = ablage.projekte_ordner();
        std::fs::create_dir_all(&projekte).map_err(Fehler::datei(&projekte))?;
        Ok(ablage)
    }

    fn projekte_ordner(&self) -> PathBuf {
        self.ordner.join("projekte")
    }

    pub fn projektdatei(&self, id: Uuid) -> PathBuf {
        self.projekte_ordner().join(format!("{id}.json"))
    }

    pub fn projekt_laden(&self, id: Uuid) -> Ergebnis<Projekt> {
        let datei = self.projektdatei(id);
        Projekt::aus_json(&std::fs::read_to_string(&datei).map_err(Fehler::datei(&datei))?)
    }

    pub fn projekt_sichern(&self, id: Uuid, projekt: &Projekt) -> Ergebnis<()> {
        schreiben(&self.projektdatei(id), projekt.als_json()?.as_bytes())
    }

    /// Alle Projekte, zuletzt bearbeitete zuerst.
    pub fn projekte(&self) -> Vec<Projekteintrag> {
        let Ok(dateien) = std::fs::read_dir(self.projekte_ordner()) else { return Vec::new() };
        let mut liste: Vec<Projekteintrag> = dateien.flatten().filter_map(|d| self.eintrag(d.path())).collect();
        liste.sort_by(|a, b| b.geaendert.cmp(&a.geaendert).then_with(|| a.name.cmp(&b.name)));
        liste
    }

    fn eintrag(&self, datei: PathBuf) -> Option<Projekteintrag> {
        let id = datei.file_name()?.to_str()?.strip_suffix(".json")?.parse().ok()?;
        let geaendert = sekunden(datei.metadata().ok()?.modified().ok()?);
        // Auch ein Projekt, das sich nicht lesen lässt, soll zu sehen sein: Beim Öffnen steht dann, warum.
        let projekt =
            self.projekt_laden(id).unwrap_or_else(|_| Projekt { name: "Nicht lesbar".into(), ..Projekt::default() });
        Some(Projekteintrag {
            id,
            dauer: projekt.clips.iter().map(|c| c.dauer().0).sum(),
            geaendert,
            fehlen: projekt.quellen.iter().filter(|q| !q.pfad.is_file()).count(),
            name: projekt.name,
            datei,
        })
    }

    pub fn einstellungen(&self) -> Einstellungen {
        laden(&self.ordner.join("einstellungen.json"))
    }

    pub fn einstellungen_sichern(&self, werte: &Einstellungen) -> Ergebnis<()> {
        sichern(&self.ordner.join("einstellungen.json"), werte)
    }

    pub fn exporte(&self) -> Vec<Exporteintrag> {
        laden(&self.ordner.join("exporte.json"))
    }

    pub fn exporte_sichern(&self, liste: &[Exporteintrag]) -> Ergebnis<()> {
        sichern(&self.ordner.join("exporte.json"), &liste)
    }
}

pub fn sekunden(zeit: SystemTime) -> u64 {
    zeit.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Fehlt die Datei oder ist sie kaputt, gelten die Vorgaben. Eine kaputte bleibt daneben liegen.
fn laden<T: DeserializeOwned + Default>(datei: &Path) -> T {
    let Ok(text) = std::fs::read_to_string(datei) else { return T::default() };
    serde_json::from_str(&text).unwrap_or_else(|_| {
        let _ = std::fs::rename(datei, datei.with_extension("kaputt.json"));
        T::default()
    })
}

fn sichern(datei: &Path, wert: &impl Serialize) -> Ergebnis<()> {
    schreiben(datei, serde_json::to_string_pretty(wert)?.as_bytes())
}

pub fn schreiben(datei: &Path, inhalt: &[u8]) -> Ergebnis<()> {
    let ordner = datei.parent().unwrap_or(Path::new("."));
    let mut daneben = tempfile::NamedTempFile::new_in(ordner).map_err(Fehler::datei(datei))?;
    daneben.write_all(inhalt).map_err(Fehler::datei(datei))?;
    daneben.persist(datei).map_err(|e| Fehler::datei(datei)(e.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cuttoffl_kern::zeit::Zeit;

    #[test]
    fn projekte_kommen_mit_laenge_und_fehlenden_videos_zurueck() {
        let ordner = tempfile::tempdir().unwrap();
        let ablage = Ablage::neu(ordner.path().into()).unwrap();
        let mut projekt = Projekt { name: "See".into(), ..Projekt::default() };
        let quelle = projekt.quelle_aufnehmen("/gibt/es/nicht.mov");
        projekt.anhaengen(quelle, Zeit(0), Zeit(5_000_000)).unwrap();
        let id = Uuid::new_v4();
        ablage.projekt_sichern(id, &projekt).unwrap();
        std::fs::write(ablage.projektdatei(Uuid::new_v4()), "kaputt").unwrap();
        std::fs::write(ordner.path().join("projekte/fremd.txt"), "").unwrap();
        let liste = ablage.projekte();
        assert_eq!(liste.len(), 2);
        let see = liste.iter().find(|p| p.id == id).unwrap();
        assert_eq!((see.name.as_str(), see.dauer, see.fehlen), ("See", 5_000_000, 1));
        assert_eq!(ablage.projekt_laden(id).unwrap(), projekt);
    }

    #[test]
    fn kaputte_einstellungen_verhindern_den_start_nicht() {
        let ordner = tempfile::tempdir().unwrap();
        let ablage = Ablage::neu(ordner.path().into()).unwrap();
        std::fs::write(ordner.path().join("einstellungen.json"), "{").unwrap();
        assert_eq!(ablage.einstellungen(), Einstellungen::default());
        assert!(ordner.path().join("einstellungen.kaputt.json").exists());
    }
}
