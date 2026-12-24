//! Untertitel gehören zu einem Video, nicht zum Film: Wird geschnitten oder umgestellt, wandern sie mit dem mit, was
//! gesprochen wird. Wo eine Zeile im Film steht, ergibt sich daraus jedes Mal neu.

use crate::schnittliste::Clip;
use crate::zeit::Zeit;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Schneidet ein Clip von einer Zeile nur einen so kurzen Rest an, fällt er weg; er blitzte nur auf.
const REST_MINDESTENS: Zeit = Zeit(300_000);
/// Eine erkannte Zeile wird höchstens so lang, zwei Zeilen im Bild.
const ZEICHEN_HOECHSTENS: usize = 74;
const DAUER_HOECHSTENS: f64 = 6.0;
/// Ab dieser Pause beim Sprechen beginnt eine neue Zeile.
const SPRECHPAUSE: f64 = 0.7;
/// Kürzer steht keine erkannte Zeile, sofern danach Platz ist.
const DAUER_MINDESTENS: f64 = 1.2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Untertitel {
    pub id: Uuid,
    pub quelle: Uuid,
    pub von: Zeit,
    pub bis: Zeit,
    pub text: String,
}

/// Eine Zeile an ihrem Platz, im Video oder im Film.
#[derive(Debug, Clone, PartialEq)]
pub struct Zeile {
    pub von: Zeit,
    pub bis: Zeit,
    pub text: String,
}

/// Ein Untertitel, wie er im Film steht. Kommt eine Stelle mehrmals vor, steht er mehrmals da.
#[derive(Debug, Clone, PartialEq)]
pub struct Filmzeile {
    pub untertitel: Uuid,
    /// Der erste Clip, in dem die Zeile steht
    pub clip: Uuid,
    pub zeile: Zeile,
}

/// Alle Zeilen des Films, nach ihrem Platz geordnet.
pub fn im_film(clips: &[Clip], untertitel: &[Untertitel]) -> Vec<Filmzeile> {
    let mut zeilen: Vec<Filmzeile> = Vec::new();
    let mut ab = Zeit::NULL;
    for (platz, clip) in clips.iter().enumerate() {
        // Eine Zeile, die über eine bloße Teilung läuft, bleibt eine.
        let nahtlos = platz > 0 && clips[platz - 1].quelle == clip.quelle && clips[platz - 1].bis == clip.von;
        for u in untertitel.iter().filter(|u| u.quelle == clip.quelle && u.von < clip.bis && u.bis > clip.von) {
            let von = ab + (u.von.max(clip.von) - clip.von);
            let bis = ab + (u.bis.min(clip.bis) - clip.von);
            if nahtlos && u.von < clip.von {
                if let Some(z) = zeilen.iter_mut().rev().find(|z| z.untertitel == u.id && z.zeile.bis == ab) {
                    z.zeile.bis = bis;
                    continue;
                }
            }
            let zeile = Zeile { von, bis, text: u.text.clone() };
            zeilen.push(Filmzeile { untertitel: u.id, clip: clip.id, zeile });
        }
        ab = ab + clip.dauer();
    }
    zeilen.retain(|z| {
        let ganz = untertitel.iter().find(|u| u.id == z.untertitel).map_or(Zeit::NULL, |u| u.bis - u.von);
        let dauer = z.zeile.bis - z.zeile.von;
        dauer >= REST_MINDESTENS || dauer == ganz
    });
    zeilen.sort_by_key(|z| (z.zeile.von, z.zeile.bis));
    zeilen
}

/// Was wann zu sehen ist, lückenlos geordnet und ohne Überschneidung: Zeilen zur selben Zeit stehen untereinander.
pub fn anzeige<'a>(zeilen: impl Iterator<Item = &'a Zeile>) -> Vec<Zeile> {
    let zeilen: Vec<&Zeile> = zeilen.collect();
    let mut grenzen: Vec<Zeit> = zeilen.iter().flat_map(|z| [z.von, z.bis]).collect();
    grenzen.sort_unstable();
    grenzen.dedup();
    let mut stellen: Vec<Zeile> = Vec::new();
    for (von, bis) in grenzen.iter().zip(grenzen.iter().skip(1)).map(|(a, b)| (*a, *b)) {
        let texte: Vec<&str> =
            zeilen.iter().filter(|z| z.von <= von && z.bis >= bis).map(|z| z.text.as_str()).collect();
        if texte.is_empty() {
            continue;
        }
        let text = texte.join("\n");
        match stellen.last_mut() {
            Some(l) if l.bis == von && l.text == text => l.bis = bis,
            _ => stellen.push(Zeile { von, bis, text }),
        }
    }
    stellen
}

/// Liest SRT, auch mit den kleinen Abweichungen, die im Umlauf sind (Punkt statt Komma, fehlende Nummern, WebVTT).
/// Blöcke ohne brauchbare Zeiten oder ohne Text bleiben weg.
pub fn srt_lesen(inhalt: &[u8]) -> Vec<Zeile> {
    let text = match std::str::from_utf8(inhalt) {
        Ok(text) => text.to_owned(),
        // Ältere Programme schreiben Latin-1; dort entspricht jedes Byte seinem Zeichen.
        Err(_) => inhalt.iter().map(|b| *b as char).collect(),
    };
    let mut zeilen: Vec<Zeile> = Vec::new();
    let mut offen: Option<Zeile> = None;
    let mut fertig = |offen: &mut Option<Zeile>| {
        zeilen.extend(offen.take().filter(|z| z.bis > z.von && !z.text.is_empty()));
    };
    let mut davor = "";
    for zeile in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if let Some((von, bis)) = zeiten_lesen(zeile) {
            // Fehlt die Leerzeile, hängt die Nummer des neuen Blocks noch am alten Text.
            if let Some(o) = offen.as_mut().filter(|_| davor.parse::<u32>().is_ok()) {
                o.text.truncate(o.text.len() - davor.len());
                o.text.truncate(o.text.trim_end().len());
            }
            fertig(&mut offen);
            offen = Some(Zeile { von, bis, text: String::new() });
        } else if zeile.is_empty() {
            fertig(&mut offen);
        } else if let Some(o) = &mut offen {
            if !o.text.is_empty() {
                o.text.push('\n');
            }
            o.text += ohne_auszeichnung(zeile).trim();
        }
        davor = zeile;
    }
    fertig(&mut offen);
    zeilen.sort_by_key(|z| (z.von, z.bis));
    zeilen
}

fn zeiten_lesen(zeile: &str) -> Option<(Zeit, Zeit)> {
    let (von, bis) = zeile.split_once("-->")?;
    Some((zeit_lesen(von.trim())?, zeit_lesen(bis.split_whitespace().next()?)?))
}

/// `1:02:03,456`, die Stunden dürfen fehlen.
fn zeit_lesen(text: &str) -> Option<Zeit> {
    let mut sekunden = 0.0;
    for teil in text.replace(',', ".").split(':') {
        let wert: f64 = teil.trim().parse().ok().filter(|w: &f64| *w >= 0.0 && w.is_finite())?;
        sekunden = sekunden * 60.0 + wert;
    }
    Some(Zeit::aus_sekunden(sekunden))
}

/// Nimmt `<i>` und `{\an8}` heraus; ein einzelnes Kleiner-Zeichen im Text bleibt.
fn ohne_auszeichnung(text: &str) -> String {
    let mut ergebnis = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(auf) = rest.find(['<', '{']) {
        let zu = if rest[auf..].starts_with('<') { '>' } else { '}' };
        let innen = &rest[auf + 1..];
        let auszeichnung = innen.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '\\');
        let Some(ende) = innen.find(zu).filter(|_| auszeichnung) else {
            ergebnis += &rest[..=auf];
            rest = innen;
            continue;
        };
        ergebnis += &rest[..auf];
        rest = &innen[ende + 1..];
    }
    ergebnis + rest
}

pub fn srt_schreiben<'a>(zeilen: impl Iterator<Item = &'a Zeile>) -> String {
    let zeit = |z: Zeit| {
        let ms = (z.0 + 500) / 1000;
        format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
    };
    zeilen.enumerate().map(|(n, z)| format!("{}\n{} --> {}\n{}\n\n", n + 1, zeit(z.von), zeit(z.bis), z.text)).collect()
}

/// Ein erkanntes Wort mit seiner Zeit in Sekunden.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Wort {
    #[serde(alias = "word")]
    pub text: String,
    #[serde(alias = "start")]
    pub von: f64,
    #[serde(alias = "end")]
    pub bis: f64,
}

/// Macht aus erkannten Wörtern lesbare Zeilen: Sie enden mit dem Satz, bei einer Sprechpause oder wenn sie voll sind,
/// dann möglichst hinter einem Komma.
pub fn zeilen_aus_worten(worte: &[Wort]) -> Vec<Zeile> {
    let mut gruppen: Vec<&[Wort]> = Vec::new();
    let mut ab = 0;
    for i in 0..worte.len() {
        let naechstes = worte.get(i + 1);
        let satz = worte[i].text.trim_end().ends_with(['.', '!', '?', '…']);
        let pause = naechstes.is_some_and(|n| n.von - worte[i].bis >= SPRECHPAUSE);
        if satz || pause || naechstes.is_none() {
            teilen(&worte[ab..=i], &mut gruppen);
            ab = i + 1;
        }
    }
    let mut zeilen = Vec::with_capacity(gruppen.len());
    for (n, gruppe) in gruppen.iter().enumerate() {
        let (von, bis) = (gruppe[0].von, gruppe[gruppe.len() - 1].bis);
        let platz = gruppen.get(n + 1).map_or(f64::MAX, |g| g[0].von);
        let bis = bis.max((von + DAUER_MINDESTENS).min(platz));
        let text = text(gruppe);
        if !text.is_empty() && bis > von {
            zeilen.push(Zeile { von: Zeit::aus_sekunden(von), bis: Zeit::aus_sekunden(bis), text });
        }
    }
    zeilen
}

fn text(worte: &[Wort]) -> String {
    worte.iter().map(|w| w.text.trim()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Halbiert, was zu lang ist, bis jeder Teil passt. Ein Komma nahe der Mitte ist die bessere Stelle als die Mitte.
fn teilen<'a>(worte: &'a [Wort], gruppen: &mut Vec<&'a [Wort]>) {
    let laenge = text(worte).chars().count();
    let dauer = worte[worte.len() - 1].bis - worte[0].von;
    if worte.len() < 2 || (laenge <= ZEICHEN_HOECHSTENS && dauer <= DAUER_HOECHSTENS) {
        return gruppen.push(worte);
    }
    let mut bisher = 0;
    let mut beste = (f64::MAX, 1);
    for i in 1..worte.len() {
        bisher += worte[i - 1].text.trim().chars().count() + 1;
        let weg = (bisher as f64 / laenge as f64 - 0.5).abs();
        let komma = worte[i - 1].text.trim_end().ends_with([',', ';', ':']);
        let wert = weg - if komma { 0.25 } else { 0.0 };
        if wert < beste.0 {
            beste = (wert, i);
        }
    }
    let (vorn, hinten) = worte.split_at(beste.1);
    teilen(vorn, gruppen);
    teilen(hinten, gruppen);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schnittliste::Projekt;

    fn sek(s: f64) -> Zeit {
        Zeit::aus_sekunden(s)
    }

    /// Ein Video mit Zeilen bei 1 bis 3 und 5 bis 8 Sekunden
    fn projekt(clips: &[(f64, f64)]) -> Projekt {
        let mut p = Projekt::default();
        let q = p.quelle_aufnehmen("a.mp4");
        for (von, bis) in clips {
            p.anhaengen(q, sek(*von), sek(*bis)).unwrap();
        }
        let zeile = |von, bis, text: &str| Zeile { von: sek(von), bis: sek(bis), text: text.into() };
        p.untertitel_ersetzen(q, vec![zeile(1.0, 3.0, "eins"), zeile(5.0, 8.0, "zwei")]);
        p
    }

    fn film(p: &Projekt) -> Vec<(f64, f64, String)> {
        let zeilen = im_film(&p.clips, &p.untertitel).into_iter().map(|z| z.zeile);
        zeilen.map(|z| (z.von.sekunden(), z.bis.sekunden(), z.text)).collect()
    }

    #[test]
    fn zeilen_wandern_mit_dem_schnitt() {
        assert_eq!(film(&projekt(&[(0.0, 10.0)])), [(1.0, 3.0, "eins".into()), (5.0, 8.0, "zwei".into())]);
        // Hinten zuerst, der Anfang der zweiten Zeile ist weggeschnitten
        let p = projekt(&[(6.0, 10.0), (0.0, 4.0)]);
        assert_eq!(film(&p), [(0.0, 2.0, "zwei".into()), (5.0, 7.0, "eins".into())]);
    }

    #[test]
    fn teilen_verdoppelt_keine_zeile() {
        let p = projekt(&[(0.0, 6.0), (6.0, 10.0)]);
        assert_eq!(film(&p), [(1.0, 3.0, "eins".into()), (5.0, 8.0, "zwei".into())]);
    }

    #[test]
    fn dieselbe_stelle_zweimal_hat_zwei_zeilen() {
        assert_eq!(film(&projekt(&[(0.0, 4.0), (0.0, 4.0)])).len(), 2);
    }

    #[test]
    fn winziger_rest_faellt_weg() {
        assert_eq!(film(&projekt(&[(2.9, 4.0)])), []);
        assert_eq!(film(&projekt(&[(2.5, 4.0)])).len(), 1);
    }

    #[test]
    fn gleichzeitiges_steht_untereinander() {
        let z = |von, bis, text: &str| Zeile { von: sek(von), bis: sek(bis), text: text.into() };
        let alle = [z(0.0, 4.0, "a"), z(2.0, 5.0, "b"), z(5.0, 6.0, "b")];
        assert_eq!(anzeige(alle.iter()), [z(0.0, 2.0, "a"), z(2.0, 4.0, "a\nb"), z(4.0, 6.0, "b")]);
    }

    #[test]
    fn srt_hin_und_zurueck() {
        let z = |von, bis, text: &str| Zeile { von: sek(von), bis: sek(bis), text: text.into() };
        let zeilen = vec![z(0.5, 2.25, "Größe & Maß"), z(3723.004, 3725.0, "zwei\nZeilen")];
        let srt = srt_schreiben(zeilen.iter());
        assert!(srt.starts_with("1\n00:00:00,500 --> 00:00:02,250\nGröße & Maß\n\n2\n01:02:03,004 --> "), "{srt}");
        assert_eq!(srt_lesen(srt.as_bytes()), zeilen);
    }

    #[test]
    fn srt_mit_eigenheiten() {
        let z = |von, bis, text: &str| Zeile { von: sek(von), bis: sek(bis), text: text.into() };
        let text = "\u{feff}1\r\n00:00:01.000 --> 00:00:02.000 X1:0\r\n<i>schräg</i> {\\an8}oben\r\n\
                    2\r\n00:00:03,000 --> 00:00:04,000\r\nim Jahr\r\n1999\r\n\r\n\
                    WEBVTT\r\n\r\n01:05.500 --> 01:06.000\r\n3 < 4\r\n\r\n4\r\n00:00:09,000 --> 00:00:08,000\r\nrückwärts\r\n";
        let soll = [z(1.0, 2.0, "schräg oben"), z(3.0, 4.0, "im Jahr\n1999"), z(65.5, 66.0, "3 < 4")];
        assert_eq!(srt_lesen(text.as_bytes()), soll);
        assert_eq!(srt_lesen(b"1\n00:00:01,000 --> 00:00:02,000\nSch\xf6n\n")[0].text, "Schön");
        assert_eq!(srt_lesen(b"\x00\x01kein SRT"), []);
    }

    fn worte(text: &str, jedes: f64) -> Vec<Wort> {
        let wort =
            |(i, w): (usize, &str)| Wort { text: format!(" {w}"), von: i as f64 * jedes, bis: (i + 1) as f64 * jedes };
        text.split(' ').enumerate().map(wort).collect()
    }

    #[test]
    fn erkanntes_endet_mit_dem_satz() {
        let zeilen = zeilen_aus_worten(&worte("Endlich raus aus der Stadt. Hinten rauscht schon der Bach.", 0.4));
        let texte: Vec<&str> = zeilen.iter().map(|z| z.text.as_str()).collect();
        assert_eq!(texte, ["Endlich raus aus der Stadt.", "Hinten rauscht schon der Bach."]);
        assert_eq!((zeilen[0].bis, zeilen[1].von), (sek(2.0), sek(2.0)));
    }

    #[test]
    fn langes_wird_am_komma_geteilt_und_nichts_geht_verloren() {
        let satz = "Als wir am Abend endlich oben an der Hütte ankamen, war das Feuer schon aus und niemand wollte noch einmal hinaus in den Regen.";
        let zeilen = zeilen_aus_worten(&worte(satz, 0.3));
        assert!(zeilen.len() >= 2 && zeilen[0].text.ends_with("ankamen,"), "{zeilen:?}");
        assert!(zeilen.iter().all(|z| z.text.chars().count() <= ZEICHEN_HOECHSTENS));
        assert_eq!(zeilen.iter().map(|z| z.text.as_str()).collect::<Vec<_>>().join(" "), satz);
    }

    #[test]
    fn kurzer_ausruf_steht_lange_genug() {
        let mut w = worte("Halt!", 0.2);
        w.push(Wort { text: "Dort".into(), von: 0.9, bis: 1.0 });
        let zeilen = zeilen_aus_worten(&w);
        assert_eq!((zeilen[0].bis, zeilen[1].bis), (sek(0.9), sek(2.1)));
        assert_eq!(zeilen_aus_worten(&[]), []);
    }
}
