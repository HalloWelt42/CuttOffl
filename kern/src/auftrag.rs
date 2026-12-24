//! Warteschlange für lange Arbeiten: eine nach der anderen, jede mit Stand, Fortschritt und einem Abbruch, der wirkt.

use crate::fehler::{Ergebnis, Fehler};
use crate::steuerung::{Fortschritt, Steuerung};
use serde::Serialize;
use std::collections::VecDeque;
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "art", rename_all = "snake_case")]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub enum Stand {
    Wartet,
    Laeuft { fortschritt: Option<Fortschritt> },
    Fertig { ergebnis: PathBuf },
    Abgebrochen,
    Fehlgeschlagen { meldung: String },
}

impl Stand {
    pub fn beendet(&self) -> bool {
        !matches!(self, Stand::Wartet | Stand::Laeuft { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub struct Auftrag {
    pub id: Uuid,
    pub titel: String,
    pub stand: Stand,
}

type Arbeit = Box<dyn FnOnce(&Steuerung) -> Ergebnis<PathBuf> + Send>;
type Melder = Arc<dyn Fn(&Auftrag) + Send + Sync>;

struct Eintrag {
    auftrag: Auftrag,
    steuerung: Steuerung,
}

#[derive(Default)]
struct Innen {
    eintraege: Vec<Eintrag>,
    schlange: VecDeque<(Uuid, Arbeit)>,
    schluss: bool,
}

struct Geteilt {
    innen: Mutex<Innen>,
    wecker: Condvar,
    melder: Melder,
}

impl Geteilt {
    fn innen(&self) -> MutexGuard<'_, Innen> {
        self.innen.lock().unwrap_or_else(|vergiftet| vergiftet.into_inner())
    }

    /// Setzt den Stand und meldet ihn. Ein beendeter Auftrag bleibt, wie er ist. Gemeldet wird unter der Sperre, damit
    /// die Meldungen in der Reihenfolge der Änderungen ankommen; der Melder darf die Warteschlange nicht aufrufen.
    fn setzen(&self, innen: &mut Innen, id: Uuid, stand: Stand) {
        let Some(eintrag) = innen.eintraege.iter_mut().find(|e| e.auftrag.id == id) else { return };
        if !eintrag.auftrag.stand.beendet() {
            eintrag.auftrag.stand = stand;
            (self.melder)(&eintrag.auftrag);
        }
    }
}

pub struct Warteschlange {
    geteilt: Arc<Geteilt>,
    arbeiter: Option<JoinHandle<()>>,
}

impl Warteschlange {
    /// `melder` erfährt jede Änderung. Er läuft unter der Sperre der Warteschlange: weiterreichen und zurückkehren.
    pub fn neu(melder: impl Fn(&Auftrag) + Send + Sync + 'static) -> Warteschlange {
        let geteilt = Arc::new(Geteilt { innen: Mutex::default(), wecker: Condvar::new(), melder: Arc::new(melder) });
        let fuer_arbeiter = geteilt.clone();
        let arbeiter = std::thread::spawn(move || abarbeiten(&fuer_arbeiter));
        Warteschlange { geteilt, arbeiter: Some(arbeiter) }
    }

    pub fn einreihen(
        &self,
        titel: impl Into<String>,
        arbeit: impl FnOnce(&Steuerung) -> Ergebnis<PathBuf> + Send + 'static,
    ) -> Uuid {
        let id = Uuid::new_v4();
        let schwach = Arc::downgrade(&self.geteilt);
        let steuerung = Steuerung::neu(move |fortschritt| {
            if let Some(geteilt) = schwach.upgrade() {
                let mut innen = geteilt.innen();
                geteilt.setzen(&mut innen, id, Stand::Laeuft { fortschritt: Some(fortschritt) });
            }
        });
        let auftrag = Auftrag { id, titel: titel.into(), stand: Stand::Wartet };
        let mut innen = self.geteilt.innen();
        (self.geteilt.melder)(&auftrag);
        innen.eintraege.push(Eintrag { auftrag, steuerung });
        innen.schlange.push_back((id, Box::new(arbeit)));
        self.geteilt.wecker.notify_one();
        id
    }

    /// Bricht einen Auftrag ab. `false`, wenn es ihn nicht gibt oder er schon beendet ist. Ein laufender Auftrag gilt
    /// erst als abgebrochen, wenn er wirklich aufgehört hat.
    pub fn abbrechen(&self, id: Uuid) -> bool {
        let mut innen = self.geteilt.innen();
        let Some(eintrag) = innen.eintraege.iter().find(|e| e.auftrag.id == id) else { return false };
        if eintrag.auftrag.stand.beendet() {
            return false;
        }
        eintrag.steuerung.abbrechen();
        if let Some(platz) = innen.schlange.iter().position(|(wartend, _)| *wartend == id) {
            innen.schlange.remove(platz);
            self.geteilt.setzen(&mut innen, id, Stand::Abgebrochen);
        }
        true
    }

    /// Alle Aufträge in der Reihenfolge, in der sie eingereiht wurden.
    pub fn auftraege(&self) -> Vec<Auftrag> {
        self.geteilt.innen().eintraege.iter().map(|e| e.auftrag.clone()).collect()
    }

    /// Nimmt beendete Aufträge aus der Liste.
    pub fn aufraeumen(&self) {
        self.geteilt.innen().eintraege.retain(|e| !e.auftrag.stand.beendet());
    }
}

impl Drop for Warteschlange {
    /// Bricht alles ab und wartet, bis die laufende Arbeit aufgehört hat; danach läuft kein FFmpeg mehr.
    fn drop(&mut self) {
        {
            let mut innen = self.geteilt.innen();
            innen.schluss = true;
            innen.schlange.clear();
            innen.eintraege.iter().for_each(|e| e.steuerung.abbrechen());
        }
        self.geteilt.wecker.notify_all();
        if let Some(arbeiter) = self.arbeiter.take() {
            let _ = arbeiter.join();
        }
    }
}

fn abarbeiten(geteilt: &Geteilt) {
    loop {
        let (id, arbeit, steuerung) = {
            let mut innen = geteilt.innen();
            loop {
                if innen.schluss {
                    return;
                }
                if let Some((id, arbeit)) = innen.schlange.pop_front() {
                    let steuerung = innen.eintraege.iter().find(|e| e.auftrag.id == id).map(|e| e.steuerung.clone());
                    geteilt.setzen(&mut innen, id, Stand::Laeuft { fortschritt: None });
                    break (id, arbeit, steuerung.unwrap_or_default());
                }
                innen = geteilt.wecker.wait(innen).unwrap_or_else(|vergiftet| vergiftet.into_inner());
            }
        };
        // Ein Absturz in einer Arbeit darf die Warteschlange nicht anhalten.
        let stand = match std::panic::catch_unwind(AssertUnwindSafe(|| arbeit(&steuerung))) {
            Ok(Ok(ergebnis)) => Stand::Fertig { ergebnis },
            Ok(Err(Fehler::Abgebrochen)) => Stand::Abgebrochen,
            Ok(Err(fehler)) => Stand::Fehlgeschlagen { meldung: fehler.to_string() },
            Err(_) => Stand::Fehlgeschlagen { meldung: "Unerwarteter Fehler in CuttOffl.".into() },
        };
        let mut innen = geteilt.innen();
        geteilt.setzen(&mut innen, id, stand);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steuerung::Schritt;
    use std::sync::mpsc;
    use std::time::Duration;

    fn warten(schlange: &Warteschlange, id: Uuid) -> Stand {
        for _ in 0..500 {
            let stand = schlange.auftraege().into_iter().find(|a| a.id == id).unwrap().stand;
            if stand.beendet() {
                return stand;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("Auftrag endet nicht");
    }

    fn bis_abbruch(steuerung: &Steuerung) -> Ergebnis<PathBuf> {
        loop {
            steuerung.weiter()?;
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn meldet_jeden_schritt_in_der_reihenfolge() {
        let (senden, empfangen) = mpsc::channel();
        let schlange = Warteschlange::neu(move |a| senden.send(a.stand.clone()).unwrap());
        let id = schlange.einreihen("Probe", |s| {
            s.melden(Schritt::Bild, 0.5);
            Ok("fertig.mp4".into())
        });
        assert_eq!(warten(&schlange, id), Stand::Fertig { ergebnis: "fertig.mp4".into() });
        let halb = Fortschritt { schritt: Schritt::Bild, anteil: 0.5 };
        let erwartet = [
            Stand::Wartet,
            Stand::Laeuft { fortschritt: None },
            Stand::Laeuft { fortschritt: Some(halb) },
            Stand::Fertig { ergebnis: "fertig.mp4".into() },
        ];
        assert_eq!(empfangen.try_iter().collect::<Vec<_>>(), erwartet);
    }

    #[test]
    fn abbruch_wirkt_auf_laufende_und_wartende() {
        let schlange = Warteschlange::neu(|_| {});
        let laufend = schlange.einreihen("läuft", bis_abbruch);
        let wartend = schlange.einreihen("wartet", |_| panic!("darf nie anfangen"));
        assert!(schlange.abbrechen(wartend));
        assert!(schlange.abbrechen(laufend));
        assert_eq!(warten(&schlange, laufend), Stand::Abgebrochen);
        assert_eq!(warten(&schlange, wartend), Stand::Abgebrochen);
        assert!(!schlange.abbrechen(laufend), "ein beendeter Auftrag lässt sich nicht abbrechen");
        assert!(!schlange.abbrechen(Uuid::new_v4()));
    }

    #[test]
    fn nach_fehler_und_absturz_geht_es_weiter() {
        let schlange = Warteschlange::neu(|_| {});
        let fehler = schlange.einreihen("Fehler", |_| Err(Fehler::SchnittlisteLeer));
        let absturz = schlange.einreihen("Absturz", |_| panic!("gewollt"));
        let gut = schlange.einreihen("gut", |_| Ok("a".into()));
        assert!(matches!(warten(&schlange, fehler), Stand::Fehlgeschlagen { meldung } if meldung.contains("leer")));
        assert!(matches!(warten(&schlange, absturz), Stand::Fehlgeschlagen { .. }));
        assert!(matches!(warten(&schlange, gut), Stand::Fertig { .. }));
        schlange.aufraeumen();
        assert!(schlange.auftraege().is_empty());
    }

    #[test]
    fn beenden_wartet_auf_die_laufende_arbeit() {
        let (senden, empfangen) = mpsc::channel();
        let schlange = Warteschlange::neu(|_| {});
        schlange.einreihen("läuft", move |s| {
            let ergebnis = bis_abbruch(s);
            senden.send(()).unwrap();
            ergebnis
        });
        while !matches!(schlange.auftraege()[0].stand, Stand::Laeuft { .. }) {
            std::thread::yield_now();
        }
        drop(schlange);
        assert!(empfangen.try_recv().is_ok());
    }
}
