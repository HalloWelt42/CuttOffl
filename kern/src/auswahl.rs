//! Weniger Bilder je Sekunde: welche bleiben. Es werden nur Bilder weggelassen, nie neue erfunden, und jedes behält seine
//! Zeit. Bei gleichmäßigen Videos bleibt so jedes zweite, dritte oder vierte Bild, die Bewegung läuft rund.

use crate::quelle::Bildverzeichnis;
use std::ops::Range;

/// So viel früher als verlangt darf ein Bild kommen: Zeiten sind oft auf Millisekunden gerundet.
const NACHSICHT: f64 = 0.1;

/// Die Bilder, die bei höchstens `rate` Bildern je Sekunde bleiben, oder nichts, wenn alle bleiben. Das erste ist immer
/// dabei. Ein Bild, das lange steht (Bildschirmaufnahmen), bleibt auch; sonst stünde stattdessen das davor.
pub(crate) fn auswaehlen(v: &Bildverzeichnis, bilder: &Range<usize>, rate: f64) -> Option<Vec<usize>> {
    let abstand = v.zeitbasis.nenner as f64 / (v.zeitbasis.zaehler as f64 * rate);
    let mut letztes = None;
    let bleibt = bilder.clone().filter(|bild| {
        let beginn = v.beginn(*bild);
        let faellig = letztes.is_none_or(|l| (beginn - l) as f64 >= abstand * (1.0 - NACHSICHT));
        let steht = (v.beginn(bild + 1) - beginn) as f64 >= abstand * (1.0 + NACHSICHT);
        if faellig || steht {
            letztes = Some(beginn);
        }
        faellig || steht
    });
    let bleibt: Vec<usize> = bleibt.collect();
    (bleibt.len() < bilder.len()).then_some(bleibt)
}

/// Bilder in gleichem Abstand: ab `erstes` jedes `schritt`-te vor `ende`
struct Lauf {
    erstes: usize,
    schritt: usize,
    ende: usize,
}

/// Dieselbe Auswahl als Bedingung für den Filter `select`; er zählt die Bilder des Stücks ab 0.
pub(crate) fn bedingung(auswahl: &[usize], beginn: usize) -> String {
    let mut laeufe: Vec<Lauf> = Vec::new();
    let mut n = 0;
    while n < auswahl.len() {
        let erstes = auswahl[n] - beginn;
        let schritt = auswahl.get(n + 1).map_or(1, |naechstes| naechstes - auswahl[n]);
        let laenge = auswahl[n..].windows(2).take_while(|p| p[1] - p[0] == schritt).count() + 1;
        n += laenge;
        let ende = auswahl.get(n).map_or(usize::MAX, |naechstes| naechstes - beginn);
        laeufe.push(Lauf { erstes, schritt, ende: ende.min(erstes + (laenge - 1) * schritt + 1) });
    }
    baum(&laeufe)
}

/// Halbiert, statt aufzuzählen: So bleibt es auch bei Tausenden Läufen schnell, und FFmpeg begrenzt die Tiefe.
fn baum(laeufe: &[Lauf]) -> String {
    match laeufe {
        [] => "0".into(),
        [l] => format!("gte(n,{0})*lt(n,{1})*not(mod(n-{0},{2}))", l.erstes, l.ende, l.schritt),
        _ => {
            let (links, rechts) = laeufe.split_at(laeufe.len() / 2);
            format!("if(lt(n,{}),{},{})", rechts[0].erstes, baum(links), baum(rechts))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quelle::Paket;
    use crate::zeit::Zeitbasis;

    fn verzeichnis(nenner: i64, zeiten: impl IntoIterator<Item = i64>) -> Bildverzeichnis {
        let pakete = zeiten.into_iter().map(|pts| Paket { pts, groesse: 1, schluessel: pts == 0 }).collect();
        Bildverzeichnis::neu(Zeitbasis { zaehler: 1, nenner }, pakete, 0)
    }

    #[test]
    fn gleichmaessig_auch_bei_gerundeten_zeiten() {
        let genau = verzeichnis(60, 0..120);
        assert_eq!(auswaehlen(&genau, &(10..20), 30.0), Some(vec![10, 12, 14, 16, 18]));
        assert_eq!(auswaehlen(&genau, &(0..9), 20.0), Some(vec![0, 3, 6]));
        assert_eq!(auswaehlen(&genau, &(0..120), 60.0), None);
        let gerundet = verzeichnis(1000, (0..600).map(|n| (n as f64 * 1001.0 / 60.0).round() as i64));
        let jedes_zweite: Vec<usize> = (0..600).step_by(2).collect();
        assert_eq!(auswaehlen(&gerundet, &(0..600), 30.0), Some(jedes_zweite.clone()));
        assert_eq!(auswaehlen(&gerundet, &(0..600), 30_000.0 / 1001.0), Some(jedes_zweite));
        // 50 geht nicht glatt in 30: lieber ruhige 25 als ruckelnde 30
        assert_eq!(auswaehlen(&verzeichnis(50, 0..100), &(0..6), 30.0), Some(vec![0, 2, 4]));
    }

    #[test]
    fn was_lange_steht_bleibt() {
        let aufnahme = verzeichnis(1000, [0, 16, 33, 3000, 3016, 3033, 3050]);
        assert_eq!(auswaehlen(&aufnahme, &(0..7), 30.0), Some(vec![0, 2, 3, 5]));
    }

    #[test]
    fn bedingung_waehlt_dieselben() {
        assert_eq!(bedingung(&[10, 12, 14], 10), "gte(n,0)*lt(n,5)*not(mod(n-0,2))");
        assert!(bedingung(&[10, 12, 14, 15, 18, 21], 10).starts_with("if(lt(n,"));
    }
}
