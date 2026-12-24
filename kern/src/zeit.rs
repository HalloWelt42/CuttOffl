//! Zeitpunkte und Dauern in ganzen Mikrosekunden. Ganze Zahlen, damit ein gespeicherter Schnitt beim Laden auf dasselbe
//! Bild trifft und sich beim Rechnen nichts aufsummiert.

use serde::{Deserialize, Serialize};
use std::ops::{Add, Sub};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Zeit(pub i64);

impl Zeit {
    pub const NULL: Zeit = Zeit(0);

    pub fn aus_sekunden(sekunden: f64) -> Zeit {
        Zeit((sekunden * 1e6).round() as i64)
    }

    pub fn sekunden(self) -> f64 {
        self.0 as f64 / 1e6
    }
}

impl Add for Zeit {
    type Output = Zeit;
    fn add(self, andere: Zeit) -> Zeit {
        Zeit(self.0 + andere.0)
    }
}

impl Sub for Zeit {
    type Output = Zeit;
    fn sub(self, andere: Zeit) -> Zeit {
        Zeit(self.0 - andere.0)
    }
}

/// Die Zeitbasis eines Datenstroms: ein Tick dauert `zaehler / nenner` Sekunden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Zeitbasis {
    pub zaehler: i64,
    pub nenner: i64,
}

impl Zeitbasis {
    pub fn lesen(text: &str) -> Option<Zeitbasis> {
        let (z, n) = text.split_once('/')?;
        let basis = Zeitbasis { zaehler: z.parse().ok()?, nenner: n.parse().ok()? };
        (basis.zaehler > 0 && basis.nenner > 0).then_some(basis)
    }

    pub fn zeit(self, ticks: i64) -> Zeit {
        Zeit(self.umrechnen(ticks, 1_000_000))
    }

    /// Der letzte Tick, der nicht nach dieser Zeit liegt
    pub fn ticks(self, zeit: Zeit) -> i64 {
        let oben = zeit.0 as i128 * self.nenner as i128;
        oben.div_euclid(self.zaehler as i128 * 1_000_000) as i64
    }

    /// Ticks dieser Basis in Ticks zu je `1 / ziel` Sekunden, kaufmännisch gerundet.
    pub fn umrechnen(self, ticks: i64, ziel: i64) -> i64 {
        let oben = ticks as i128 * self.zaehler as i128 * ziel as i128;
        let unten = self.nenner as i128;
        ((2 * oben + unten).div_euclid(2 * unten)) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn umrechnen_rundet_auch_unter_null_richtig() {
        let basis = Zeitbasis { zaehler: 1, nenner: 30_000 };
        assert_eq!(basis.zeit(1001), Zeit(33_367));
        assert_eq!(basis.zeit(-1001), Zeit(-33_367));
        assert_eq!(basis.umrechnen(1001, 30_000), 1001);
    }

    #[test]
    fn unsinnige_zeitbasis_wird_abgelehnt() {
        assert_eq!(Zeitbasis::lesen("0/0"), None);
        assert_eq!(Zeitbasis::lesen("1/90000"), Some(Zeitbasis { zaehler: 1, nenner: 90_000 }));
    }
}
