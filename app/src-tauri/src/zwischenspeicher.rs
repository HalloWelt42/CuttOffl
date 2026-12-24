//! Was sich jederzeit neu aus den Originalen gewinnen lässt: Bildverzeichnisse, Vorschaubilder, Pegel, Vorschaukopien.
//! Der Schlüssel enthält Pfad, Größe und Änderungszeit; eine geänderte Datei wird deshalb nie verwechselt.

use crate::ablage::{schreiben, sekunden};
use cuttoffl_kern::ansicht;
use cuttoffl_kern::fehler::{Ergebnis, Fehler};
use cuttoffl_kern::programm::Werkzeuge;
use cuttoffl_kern::quelle::Quelldatei;
use cuttoffl_kern::steuerung::Steuerung;
use cuttoffl_kern::tonspur::{Tondatei, Tonort};
use cuttoffl_kern::zeit::Zeit;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, PoisonError};
use uuid::Uuid;

/// Höhe der Vorschaubilder in Punkten: genug für die Leisten auf Bildschirmen mit doppelter Auflösung
const BILD_HOEHE: u32 = 180;
/// So viele Vorschaubilder entstehen gleichzeitig. Mehr nähme der Vorschau die Videoeinheit weg.
const GLEICHZEITIG: usize = 4;
/// Steigt, wenn sich der Inhalt der abgelegten Dateien ändert.
const FASSUNG: &str = "1";

pub struct Zwischenspeicher {
    ordner: PathBuf,
    werkzeuge: Werkzeuge,
    laufend: Mutex<usize>,
    frei: Condvar,
}

impl Zwischenspeicher {
    pub fn neu(ordner: PathBuf, werkzeuge: Werkzeuge) -> Ergebnis<Zwischenspeicher> {
        std::fs::create_dir_all(&ordner).map_err(Fehler::datei(&ordner))?;
        Ok(Zwischenspeicher { ordner, werkzeuge, laufend: Mutex::new(0), frei: Condvar::new() })
    }

    fn platz(&self, pfad: &Path, was: &str) -> Ergebnis<PathBuf> {
        let Ok(angaben) = pfad.metadata() else { return Err(Fehler::DateiFehlt(pfad.to_path_buf())) };
        let geaendert = angaben.modified().map_or(0, sekunden);
        let text = format!("{FASSUNG}|{}|{}|{geaendert}", pfad.display(), angaben.len());
        let schluessel = Uuid::new_v5(&Uuid::NAMESPACE_URL, text.as_bytes()).simple().to_string();
        let ordner = self.ordner.join(schluessel);
        std::fs::create_dir_all(&ordner).map_err(Fehler::datei(&ordner))?;
        Ok(ordner.join(was))
    }

    /// Liest eine Quelle; beim zweiten Mal kommt das Verzeichnis aus dem Zwischenspeicher.
    pub fn quelle(&self, pfad: &Path, steuerung: &Steuerung) -> Ergebnis<Quelldatei> {
        self.angaben(pfad, "verzeichnis.json", || Quelldatei::lesen(&self.werkzeuge, pfad, steuerung))
    }

    fn angaben<T: Serialize + DeserializeOwned>(
        &self,
        pfad: &Path,
        was: &str,
        lesen: impl FnOnce() -> Ergebnis<T>,
    ) -> Ergebnis<T> {
        let datei = self.platz(pfad, was)?;
        if let Some(bekannt) = std::fs::read(&datei).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
            return Ok(bekannt);
        }
        let neu = lesen()?;
        schreiben(&datei, &serde_json::to_vec(&neu)?)?;
        Ok(neu)
    }

    /// Liest eine Datei der Tonspur und sorgt dafür, dass der Mac sie genau abspielen kann.
    pub fn ton(&self, pfad: &Path) -> Ergebnis<(Tondatei, PathBuf)> {
        let steuerung = Steuerung::default();
        let ton = self.angaben(pfad, "ton.json", || Tondatei::lesen(&self.werkzeuge, pfad, &steuerung))?;
        if ansicht::spielt_der_mac_ton(&ton) {
            return Ok((ton, pfad.to_path_buf()));
        }
        let kopie = self.platz(pfad, "ton.m4a")?;
        if !kopie.exists() {
            ansicht::tonkopie(&self.werkzeuge, &ton, &kopie, &steuerung)?;
        }
        Ok((ton, kopie))
    }

    pub fn bild(&self, quelle: &Quelldatei, zeit: Zeit) -> Ergebnis<Vec<u8>> {
        let datei = self.platz(&quelle.pfad, &format!("bild-{}.jpg", quelle.bild_bei(zeit)))?;
        self.holen(datei, || ansicht::einzelbild(&self.werkzeuge, quelle, zeit, BILD_HOEHE, &Steuerung::default()))
    }

    pub fn pegel(&self, ton: &Tonort) -> Ergebnis<Vec<u8>> {
        let datei = self.platz(ton.pfad, &format!("pegel-{}", ton.strom))?;
        self.holen(datei, || ansicht::pegel(&self.werkzeuge, ton, &Steuerung::default()))
    }

    fn holen(&self, datei: PathBuf, rechnen: impl FnOnce() -> Ergebnis<Vec<u8>>) -> Ergebnis<Vec<u8>> {
        if let Ok(bekannt) = std::fs::read(&datei) {
            return Ok(bekannt);
        }
        let _platz = self.anstellen();
        let neu = rechnen()?;
        schreiben(&datei, &neu)?;
        Ok(neu)
    }

    fn anstellen(&self) -> Platz<'_> {
        let laufend = self.laufend.lock().unwrap_or_else(PoisonError::into_inner);
        let mut laufend = self.frei.wait_while(laufend, |n| *n >= GLEICHZEITIG).unwrap_or_else(PoisonError::into_inner);
        *laufend += 1;
        Platz(self)
    }

    /// Wo die Vorschaukopie liegt oder liegen wird.
    pub fn kopie(&self, quelle: &Quelldatei) -> Ergebnis<PathBuf> {
        self.platz(&quelle.pfad, "vorschau.mov")
    }

    pub fn kopie_rechnen(&self, quelle: &Quelldatei, steuerung: &Steuerung) -> Ergebnis<PathBuf> {
        let ziel = self.kopie(quelle)?;
        if !ziel.exists() {
            ansicht::vorschaukopie(&self.werkzeuge, quelle, &ziel, steuerung)?;
        }
        Ok(ziel)
    }

    /// Belegter Platz in Bytes.
    pub fn groesse(&self) -> u64 {
        fn summe(ordner: &Path) -> u64 {
            let Ok(eintraege) = std::fs::read_dir(ordner) else { return 0 };
            eintraege
                .flatten()
                .filter_map(|e| e.metadata().ok().map(|m| if m.is_dir() { summe(&e.path()) } else { m.len() }))
                .sum()
        }
        summe(&self.ordner)
    }

    /// Leert alles bis auf das, was zu den genannten Dateien gehört, denn deren Kopien spielt der Mac gerade ab.
    pub fn leeren(&self, benutzt: &[&Path]) -> Ergebnis<()> {
        let behalten: Vec<PathBuf> =
            benutzt.iter().filter_map(|p| self.platz(p, "").ok()?.parent().map(Path::to_path_buf)).collect();
        for eintrag in std::fs::read_dir(&self.ordner).map_err(Fehler::datei(&self.ordner))?.flatten() {
            let pfad = eintrag.path();
            if pfad.is_dir() && !behalten.contains(&pfad) {
                std::fs::remove_dir_all(&pfad).map_err(Fehler::datei(&pfad))?;
            }
        }
        Ok(())
    }
}

struct Platz<'a>(&'a Zwischenspeicher);

impl Drop for Platz<'_> {
    fn drop(&mut self) {
        *self.0.laufend.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        self.0.frei.notify_one();
    }
}
