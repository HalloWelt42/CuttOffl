//! Vor dem Export: wie groß er wird, welche Einstellungen zu einer Größe passen und wie er aussieht. Jede Änderung wird
//! nur überschlagen; gerechnet wird, wenn der Nutzer es bestätigt. Eine neue Anfrage bricht die vorige desselben Fadens
//! ab.

use crate::schrift;
use crate::vertrag::Probe;
use crate::werkstatt::{sperren, Werkstatt};
use cuttoffl_kern::fehler::{Ergebnis, Fehler};
use cuttoffl_kern::plan::Quellen;
use cuttoffl_kern::probe::{empfehlen, schaetzen, ueberschlagen, vorschau, Gedaechtnis, Schaetzung, Umfeld, Vorschau};
use cuttoffl_kern::schnittliste::{Ausgabe, Projekt, Qualitaet};
use cuttoffl_kern::steuerung::Steuerung;
use cuttoffl_kern::zeit::Zeit;
use std::collections::HashMap;
use std::sync::Mutex;
use tempfile::TempDir;
use uuid::Uuid;

/// Was nebeneinander laufen darf
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Faden {
    Ueberschlag,
    Probe,
}

#[derive(Default)]
pub struct Vorab {
    gedaechtnis: Gedaechtnis,
    laufend: Mutex<HashMap<Faden, Steuerung>>,
    fertig: Mutex<Option<Fertig>>,
}

/// Die letzte Probe. Mit ihr verschwindet auch ihr Film.
struct Fertig {
    id: Uuid,
    bilder: Vorschau,
    ordner: TempDir,
}

const FILM: &str = "probe.mp4";

impl Vorab {
    fn beginnen(&self, faden: Faden) -> Steuerung {
        let steuerung = Steuerung::default();
        if let Some(vorige) = sperren(&self.laufend).insert(faden, steuerung.clone()) {
            vorige.abbrechen();
        }
        steuerung
    }

    /// Bricht alles ab und räumt die Probe weg.
    pub fn enden(&self) {
        sperren(&self.laufend).drain().for_each(|(_, s)| s.abbrechen());
        sperren(&self.fertig).take();
    }
}

impl Werkstatt {
    fn mit_umfeld<T>(&self, faden: Faden, tun: impl FnOnce(Umfeld, Projekt, &Quellen) -> Ergebnis<T>) -> Ergebnis<T> {
        let steuerung = self.0.vorab.beginnen(faden);
        let (projekt, quellen) = self.exportgrundlage()?;
        let umfeld = Umfeld {
            werkzeuge: &self.0.werkzeuge,
            quellen: &quellen,
            gedaechtnis: &self.0.vorab.gedaechtnis,
            steuerung: &steuerung,
        };
        let ergebnis = tun(umfeld, projekt, &quellen);
        // Ein beendetes FFmpeg meldet sich manchmal noch mit einem eigenen Fehler.
        steuerung.weiter()?;
        ergebnis
    }

    /// Je Ausgabe die ungefähre Größe
    pub fn export_ueberschlagen(&self, ausgaben: Vec<Ausgabe>) -> Ergebnis<Vec<Schaetzung>> {
        self.mit_umfeld(Faden::Ueberschlag, |umfeld, projekt, _| {
            let einzeln = |ausgabe| ueberschlagen(umfeld, &Projekt { ausgabe, ..projekt.clone() });
            ausgaben.into_iter().map(einzeln).collect()
        })
    }

    pub fn export_empfehlen(&self, groesse: u64) -> Ergebnis<Ausgabe> {
        self.mit_umfeld(Faden::Ueberschlag, |umfeld, projekt, _| empfehlen(umfeld, &projekt, groesse))
    }

    /// Rechnet Größe und Bild mit den Einstellungen des Projekts.
    pub fn export_probe(&self, stelle: Zeit) -> Ergebnis<Probe> {
        self.mit_umfeld(Faden::Probe, |umfeld, mut projekt, quellen| {
            let schaetzung = schaetzen(umfeld, &projekt)?;
            if let Qualitaet::Groesse(_) = projekt.ausgabe.qualitaet {
                projekt.ausgabe.qualitaet = schaetzung.guete.map_or(Qualitaet::KLEIN, Qualitaet::Guete);
            }
            let ordner = tempfile::tempdir().map_err(Fehler::datei(&std::env::temp_dir()))?;
            let film = ordner.path().join(FILM);
            let bilder =
                vorschau(umfeld.werkzeuge, &projekt, quellen, stelle, &film, &schrift::malen, umfeld.steuerung)?;
            let probe = Probe { id: Uuid::new_v4(), original: bilder.original, export: bilder.export, schaetzung };
            *sperren(&self.0.vorab.fertig) = Some(Fertig { id: probe.id, bilder, ordner });
            Ok(probe)
        })
    }

    pub fn probe_lesen(&self, id: Uuid, was: &str) -> Option<Vec<u8>> {
        let fertig = sperren(&self.0.vorab.fertig);
        let probe = fertig.as_ref().filter(|f| f.id == id)?;
        match was {
            "vorher" => Some(probe.bilder.vorher.clone()),
            "nachher" => Some(probe.bilder.nachher.clone()),
            "film" => std::fs::read(probe.ordner.path().join(FILM)).ok(),
            _ => None,
        }
    }

    /// Die Einstellungen haben sich geändert; was noch rechnet, passt nicht mehr dazu.
    pub fn export_probe_abbrechen(&self) {
        if let Some(laeuft) = sperren(&self.0.vorab.laufend).remove(&Faden::Probe) {
            laeuft.abbrechen();
        }
    }

    pub fn export_vorab_ende(&self) {
        self.0.vorab.enden();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neue_anfrage_bricht_nur_ihren_faden_ab() {
        let vorab = Vorab::default();
        let (ueberschlag, probe) = (vorab.beginnen(Faden::Ueberschlag), vorab.beginnen(Faden::Probe));
        let neuer = vorab.beginnen(Faden::Ueberschlag);
        assert!(ueberschlag.abgebrochen() && !probe.abgebrochen() && !neuer.abgebrochen());
        vorab.enden();
        assert!(probe.abgebrochen() && neuer.abgebrochen());
    }
}
