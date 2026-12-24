//! Abbruch und Fortschritt langer Arbeiten. Wer lange rechnet, bekommt eine [`Steuerung`] und fragt sie regelmäßig.

use crate::fehler::{Ergebnis, Fehler};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Woran eine Arbeit gerade sitzt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub enum Schritt {
    Vorbereiten,
    Bild,
    Ton,
    Verbinden,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub struct Fortschritt {
    pub schritt: Schritt,
    /// Anteil der ganzen Arbeit, 0 bis 1
    pub anteil: f32,
}

type Melder = dyn Fn(Fortschritt) + Send + Sync;

#[derive(Clone)]
pub struct Steuerung {
    abbruch: Arc<AtomicBool>,
    melder: Arc<Melder>,
}

impl Default for Steuerung {
    fn default() -> Self {
        Steuerung::neu(|_| {})
    }
}

impl Steuerung {
    pub fn neu(melder: impl Fn(Fortschritt) + Send + Sync + 'static) -> Steuerung {
        Steuerung { abbruch: Arc::default(), melder: Arc::new(melder) }
    }

    pub fn abbrechen(&self) {
        self.abbruch.store(true, Ordering::SeqCst);
    }

    pub fn abgebrochen(&self) -> bool {
        self.abbruch.load(Ordering::SeqCst)
    }

    /// Fehler, sobald jemand abgebrochen hat; so beendet ein `?` die Arbeit an der nächsten Stelle.
    pub fn weiter(&self) -> Ergebnis<()> {
        if self.abgebrochen() {
            return Err(Fehler::Abgebrochen);
        }
        Ok(())
    }

    pub fn melden(&self, schritt: Schritt, anteil: f64) {
        (self.melder)(Fortschritt { schritt, anteil: anteil.clamp(0.0, 1.0) as f32 });
    }
}
