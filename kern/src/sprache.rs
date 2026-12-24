//! Gesprochenes in Untertitel verwandeln. Der Kern zerlegt den Ton in handliche Abschnitte und macht aus den erkannten
//! Wörtern Zeilen; das Erkennen selbst übernimmt, wer ihn aufruft.

use crate::ansicht::fuellen;
use crate::fehler::{Ergebnis, Fehler};
use crate::programm::Werkzeuge;
use crate::steuerung::{Schritt, Steuerung};
use crate::tonspur::Tonort;
use crate::untertitel::{zeilen_aus_worten, Wort, Zeile};
use crate::zeit::Zeit;
use std::cmp::Reverse;

/// Damit arbeiten die üblichen Spracherkenner.
const RATE: usize = 16_000;
/// So lang ist ein Abschnitt höchstens. Kürzere zeigen öfter, wie weit es ist, und lassen sich schneller abbrechen.
const ABSCHNITT: usize = 300 * RATE;
/// In diesem letzten Stück eines Abschnitts wird die leiseste Stelle gesucht; dort zu trennen zerreißt kein Wort.
const SUCHE: usize = 60 * RATE;
const FENSTER: usize = RATE * 2 / 5;
/// Ist nichts lauter als das, spricht niemand. In Stille hören Erkenner gern Sätze, die es nicht gibt.
const STILLE: u16 = 100;

/// Hört einen Abschnitt (WAV) und nennt die Wörter mit ihren Zeiten darin.
pub type Erkenner<'a> = dyn Fn(&[u8]) -> Ergebnis<Vec<Wort>> + 'a;

/// Alle Zeilen eines Tons. `dauer` dient nur dem Fortschritt.
pub fn erkennen(
    werkzeuge: &Werkzeuge,
    ton: &Tonort,
    dauer: Zeit,
    erkenner: &Erkenner,
    steuerung: &Steuerung,
) -> Ergebnis<Vec<Zeile>> {
    let mut laufend = ton.proben(werkzeuge, RATE)?;
    let mut strom = laufend.ausgabe();
    let mut worte = Vec::new();
    let mut offen: Vec<i16> = Vec::new();
    let mut ab = 0;
    loop {
        steuerung.weiter()?;
        let mut neu = vec![0u8; (ABSCHNITT - offen.len()) * 2];
        let gelesen = fuellen(&mut strom, &mut neu).map_err(Fehler::datei(ton.pfad))?;
        offen.extend(neu[..gelesen].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)));
        let ende = if offen.len() < ABSCHNITT { offen.len() } else { leiseste_stelle(&offen) };
        if ende == 0 {
            break;
        }
        let abschnitt = &offen[..ende];
        if abschnitt.iter().any(|p| p.unsigned_abs() > STILLE) {
            let (beginn, laenge) = (ab as f64 / RATE as f64, ende as f64 / RATE as f64);
            let gehoert = erkenner(&wav(abschnitt))?;
            worte.extend(gehoert.into_iter().filter(|w| w.von < laenge).map(|w| Wort {
                von: beginn + w.von.max(0.0),
                bis: beginn + w.bis.clamp(w.von.max(0.0), laenge),
                text: w.text,
            }));
        }
        offen.drain(..ende);
        ab += ende;
        steuerung.melden(Schritt::Ton, ab as f64 / RATE as f64 / dauer.sekunden().max(0.001));
    }
    laufend.abschliessen(steuerung)?;
    Ok(zeilen_aus_worten(&worte))
}

fn leiseste_stelle(proben: &[i16]) -> usize {
    let summe = |ab: usize| proben[ab..ab + FENSTER].iter().map(|p| p.unsigned_abs() as u64).sum::<u64>();
    let ab = proben.len() - SUCHE;
    // Bei gleich leisen Stellen gewinnt die späteste.
    let stellen = (ab..=proben.len() - FENSTER).step_by(FENSTER / 4);
    let stelle = stellen.min_by_key(|ab| (summe(*ab), Reverse(*ab))).unwrap_or(ab);
    stelle + FENSTER / 2
}

fn wav(proben: &[i16]) -> Vec<u8> {
    let laenge = (proben.len() * 2) as u32;
    let mut datei = Vec::with_capacity(44 + proben.len() * 2);
    datei.extend(b"RIFF");
    datei.extend((36 + laenge).to_le_bytes());
    datei.extend(b"WAVEfmt ");
    datei.extend(16u32.to_le_bytes());
    // Unkomprimiert, ein Kanal
    datei.extend([1u16, 1].iter().flat_map(|w| w.to_le_bytes()));
    datei.extend([RATE as u32, RATE as u32 * 2].iter().flat_map(|w| w.to_le_bytes()));
    datei.extend([2u16, 16].iter().flat_map(|w| w.to_le_bytes()));
    datei.extend(b"data");
    datei.extend(laenge.to_le_bytes());
    datei.extend(proben.iter().flat_map(|p| p.to_le_bytes()));
    datei
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn getrennt_wird_in_der_pause() {
        let mut proben = vec![4000i16; ABSCHNITT];
        let pause = ABSCHNITT - 20 * RATE;
        proben[pause..pause + RATE].fill(3);
        let stelle = leiseste_stelle(&proben);
        assert!((pause..pause + RATE).contains(&stelle), "{stelle} statt ab {pause}");
    }

    #[test]
    fn wav_hat_den_ueblichen_kopf() {
        let datei = wav(&[1, -1]);
        assert_eq!((datei.len(), &datei[..4], &datei[36..40]), (48, b"RIFF".as_slice(), b"data".as_slice()));
        assert_eq!(datei[44..], [1, 0, 255, 255]);
    }
}
