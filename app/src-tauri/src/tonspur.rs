//! Werkstatt, Teil Tonspur: Musik lesen, an ihren Platz setzen und einer verschobenen Datei nachgehen.

use crate::offen::{Offen, Tonlage};
use crate::vertrag::Tonwerte;
use crate::werkstatt::{sperren, Werkstatt};
use cuttoffl_kern::fehler::{Ergebnis, Fehler};
use cuttoffl_kern::tonspur::Tonstueck;
use cuttoffl_kern::zeit::Zeit;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Kürzer lässt sich ein Stück nicht ziehen.
const MINDESTENS: Zeit = Zeit(100_000);

impl Werkstatt {
    /// Setzt Musik an den Abspielkopf, mehrere Dateien hintereinander. Kehrt zurück, wenn alle gelesen sind.
    pub fn musik_aufnehmen(&self, pfade: Vec<PathBuf>) -> Ergebnis<Vec<Uuid>> {
        let (projekt, mut ab) = self.mit_offenem(|o| Ok((o.id, o.filmzeit())))?;
        let zug = format!("musik {}", Uuid::new_v4());
        let mut neue = Vec::new();
        for pfad in pfade {
            let (datei, spielt) = self.speicher().ton(&pfad)?;
            let stueck = Tonstueck::neu(pfad.clone(), datei.dauer, ab);
            ab = stueck.ende();
            neue.push(self.nebenbei(|o| {
                if o.id != projekt {
                    return Err(Fehler::Schnitt("Inzwischen ist ein anderes Projekt offen.".into()));
                }
                o.toene.insert(pfad, Tonlage::Bereit { datei, spielt });
                o.verlauf.ziehen(zug.clone(), |p| p.ton_einfuegen(stueck))
            })?);
        }
        Ok(neue)
    }

    /// Liest im Hintergrund alle Dateien der Tonspur, die noch nicht bekannt sind.
    pub fn toene_lesen(&self, offen: &mut Offen) {
        for pfad in offen.verlauf.projekt().tonspur.iter().map(|t| t.pfad.clone()).collect::<Vec<_>>() {
            if offen.toene.contains_key(&pfad) {
                continue;
            }
            offen.toene.insert(pfad.clone(), Tonlage::Liest);
            let (hier, projekt) = (self.clone(), offen.id);
            std::thread::spawn(move || {
                let lage = match hier.speicher().ton(&pfad) {
                    Ok((datei, spielt)) => Tonlage::Bereit { datei, spielt },
                    Err(Fehler::DateiFehlt(_)) => Tonlage::Fehlt,
                    Err(f) => Tonlage::Fehler(f.to_string()),
                };
                hier.ton_gelesen(projekt, pfad, lage);
            });
        }
    }

    fn ton_gelesen(&self, projekt: Uuid, pfad: PathBuf, lage: Tonlage) {
        if let Some(offen) = sperren(&self.0.offen).as_mut().filter(|o| o.id == projekt) {
            offen.toene.insert(pfad, lage);
            self.zeigen(offen);
        }
    }

    /// Die Datei dieses Stücks liegt jetzt hier; das gilt für alle Stücke daraus.
    pub fn ton_zuordnen(&self, id: Uuid, neu: &Path) -> Ergebnis<()> {
        self.nebenbei(|o| {
            let alt = stueck(o, id)?.pfad.clone();
            o.verlauf.ueberall(|p| p.ton_umziehen(&alt, neu));
            o.toene.remove(neu);
            self.toene_lesen(o);
            Ok(())
        })
    }

    /// Ändert ein Stück. Wird es vorn gekürzt, bleibt das Übrige im Film, wo es ist.
    pub fn ton_aendern(&self, id: Uuid, werte: Tonwerte, zug: String) -> Ergebnis<()> {
        self.nebenbei(|o| {
            let laenge = o.tonlaenge(&stueck(o, id)?.pfad).unwrap_or(Zeit(i64::MAX / 2));
            o.verlauf.ziehen(zug, |p| p.ton_aendern(id, |t| anwenden(t, werte, laenge)))
        })
    }

    /// Lautstärkeverlauf eines Videos oder einer Datei der Tonspur; nichts, wenn es die Kennung nicht gibt.
    pub fn pegel(&self, id: Uuid) -> Option<Ergebnis<Vec<u8>>> {
        if let Some(quelle) = self.mit_quelle(id, Clone::clone) {
            return Some(quelle.tonort().map_or(Ok(Vec::new()), |ton| self.speicher().pegel(&ton)));
        }
        let datei = {
            let offen = sperren(&self.0.offen);
            let offen = offen.as_ref()?;
            match offen.toene.get(&stueck(offen, id).ok()?.pfad)? {
                Tonlage::Bereit { datei, .. } => datei.clone(),
                _ => return None,
            }
        };
        Some(self.speicher().pegel(&datei.tonort()))
    }
}

fn stueck(offen: &Offen, id: Uuid) -> Ergebnis<&Tonstueck> {
    let gefunden = offen.verlauf.projekt().tonspur.iter().find(|t| t.id == id);
    gefunden.ok_or_else(|| Fehler::Schnitt("Dieses Stück gibt es in der Tonspur nicht mehr.".into()))
}

fn anwenden(t: &mut Tonstueck, werte: Tonwerte, laenge: Zeit) {
    if let Some(von) = werte.von.map(Zeit) {
        let von = von.max(Zeit::NULL).max(t.von - t.ab).min(t.bis - MINDESTENS);
        t.ab = t.ab + (von - t.von);
        t.von = von;
    }
    if let Some(bis) = werte.bis.map(Zeit) {
        t.bis = bis.min(laenge).max(t.von + MINDESTENS);
    }
    if let Some(ab) = werte.ab.map(Zeit) {
        t.ab = ab.max(Zeit::NULL);
    }
    t.lautstaerke = werte.lautstaerke.unwrap_or(t.lautstaerke);
    t.einblenden = werte.einblenden.map_or(t.einblenden, Zeit);
    t.ausblenden = werte.ausblenden.map_or(t.ausblenden, Zeit);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stuecke_bleiben_in_ihrer_datei_und_im_film() {
        let s = |n: i64| Zeit(n * 1_000_000);
        let mut t = Tonstueck::neu("a.wav".into(), s(10), s(2));
        let von = |n: i64| Tonwerte { von: Some(s(n).0), ..Tonwerte::default() };
        anwenden(&mut t, von(4), s(10));
        assert_eq!((t.ab, t.von, t.bis), (s(6), s(4), s(10)), "der Rest bleibt an seinem Platz");
        anwenden(&mut t, von(-9), s(10));
        assert_eq!((t.ab, t.von), (s(2), s(0)));
        anwenden(&mut t, von(99), s(10));
        assert_eq!(t.dauer(), MINDESTENS);
        anwenden(&mut t, Tonwerte { bis: Some(s(99).0), ab: Some(-5), ..Tonwerte::default() }, s(10));
        assert_eq!((t.ab, t.bis), (s(0), s(10)));
    }
}
