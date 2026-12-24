//! Untertitel fest im Bild. Der Kern weiß, welches Bild welchen Text trägt; das Malen der Schrift übernimmt, wer ihn
//! aufruft. FFmpeg legt die gemalten Bilder dann bildgenau über das Video.

use crate::fehler::{Ergebnis, Fehler};
use crate::plan::{Abschnitt, Farbtiefe, Plan, Quellen, Ziel};
use crate::quelle::Quelldatei;
use crate::untertitel::Zeile;
use crate::zeit::Zeit;
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// Schriftgröße als Anteil der kürzeren Seite des Bildes; die Vorschau nimmt denselben Wert.
pub const SCHRIFTGROESSE: f64 = 0.046;
/// Abstand vom unteren Rand als Anteil der Höhe
pub const RAND_UNTEN: f64 = 0.06;
/// Breite des Textes als Anteil der Bildbreite
pub const TEXTBREITE: f64 = 0.84;

/// Was zu malen ist: weißer Text auf durchsichtigem Grund, mittig, unten am Rand der Fläche.
#[derive(Debug, Clone, PartialEq)]
pub struct Textbild<'a> {
    /// Ohne Text bleibt die Fläche leer.
    pub text: &'a str,
    pub breite: u32,
    pub hoehe: u32,
    pub schriftgroesse: f64,
    pub rand_unten: f64,
    pub textbreite: f64,
}

/// Malt einen Untertitel und gibt ihn als PNG zurück.
pub type Maler<'a> = dyn Fn(&Textbild) -> Ergebnis<Vec<u8>> + 'a;

/// Teilt einen Abschnitt dort, wo während eines Standbilds der Text wechselt; sonst bliebe der alte stehen.
pub(crate) fn an_texten_teilen(
    abschnitt: Abschnitt,
    quelle: &Quelldatei,
    beginn_im_film: Zeit,
    texte: &[Zeile],
) -> Vec<Abschnitt> {
    let v = &quelle.verzeichnis;
    let anfang = v.zeitbasis.zeit(abschnitt.von) - quelle.nullpunkt;
    let mut rest = abschnitt;
    let mut teile = Vec::new();
    for grenze in texte.iter().flat_map(|z| [z.von, z.bis]).filter(|g| *g > beginn_im_film) {
        let stelle = quelle.einrasten(anfang + (grenze - beginn_im_film));
        let ticks = v.zeitbasis.ticks(stelle + quelle.nullpunkt);
        if ticks <= rest.von || ticks >= rest.bis {
            continue;
        }
        let bild = quelle.bild_bei(stelle);
        if ticks > v.beginn(bild) && stelle != quelle.beginn(bild) {
            teile.push(Abschnitt { bilder: rest.bilder.start..bild + 1, bis: ticks, ..rest });
            rest = Abschnitt { bilder: bild..rest.bilder.end, von: ticks, ..rest };
        }
    }
    teile.push(rest);
    teile
}

/// Die gemalten Texte eines Films und zu jedem Abschnitt eine Liste, wann welcher zu sehen ist.
pub(crate) struct Einblendungen {
    listen: Vec<PathBuf>,
    /// Oberkante der gemalten Fläche im Bild
    oben: u32,
    /// Weiß in HDR-Videos so hell wie übliche Schrift, nicht so hell wie die Sonne
    helligkeit: f64,
    format: &'static str,
}

impl Einblendungen {
    pub fn malen(plan: &Plan, quellen: &Quellen, maler: &Maler, ordner: &Path) -> Ergebnis<Option<Einblendungen>> {
        let Ziel::Neu { breite, hoehe } = plan.ziel else { return Ok(None) };
        if plan.texte.is_empty() {
            return Ok(None);
        }
        let flaeche = hoehe.div_ceil(4) * 2;
        let malen = |text: &str, name: String| {
            let bild = Textbild {
                text,
                breite,
                hoehe: flaeche,
                schriftgroesse: breite.min(hoehe) as f64 * SCHRIFTGROESSE,
                rand_unten: hoehe as f64 * RAND_UNTEN,
                textbreite: breite as f64 * TEXTBREITE,
            };
            let datei = ordner.join(name);
            std::fs::write(&datei, maler(&bild)?).map_err(Fehler::datei(&datei))
        };
        malen("", bildname(None))?;
        for (n, zeile) in plan.texte.iter().enumerate() {
            malen(&zeile.text, bildname(Some(n)))?;
        }
        let mut ab = Zeit::NULL;
        let mut listen = Vec::with_capacity(plan.abschnitte.len());
        for (nummer, abschnitt) in plan.abschnitte.iter().enumerate() {
            let quelle = &quellen[&abschnitt.quelle];
            let datei = ordner.join(format!("texte-{nummer}.ffconcat"));
            std::fs::write(&datei, liste(abschnitt, quelle, ab, &plan.texte)).map_err(Fehler::datei(&datei))?;
            listen.push(datei);
            ab = ab + quelle.verzeichnis.zeitbasis.zeit(abschnitt.bis - abschnitt.von);
        }
        let kennlinie = quellen[&plan.abschnitte[0].quelle].bild.farbraum.kennlinie.as_deref();
        Ok(Some(Einblendungen {
            listen,
            oben: hoehe - flaeche,
            helligkeit: match kennlinie {
                Some("smpte2084") => 0.58,
                Some("arib-std-b67") => 0.75,
                _ => 1.0,
            },
            format: if plan.farbtiefe == Farbtiefe::ZehnBit { "yuv420p10" } else { "yuv420" },
        }))
    }

    pub fn liste(&self, abschnitt: usize) -> &Path {
        &self.listen[abschnitt]
    }

    /// Filter, der die Texte aus dem zweiten Eingang über das Bild `[bild]` legt.
    pub fn filter(&self) -> String {
        let h = self.helligkeit;
        format!(
            "[1:v]format=rgba,colorchannelmixer=rr={h}:gg={h}:bb={h}[text];\
             [bild][text]overlay=0:{}:format={}:eof_action=repeat",
            self.oben, self.format
        )
    }
}

fn bildname(text: Option<usize>) -> String {
    text.map_or("leer.png".into(), |n| format!("text-{n}.png"))
}

/// Welcher Text zu jedem Bild gehört, entscheidet seine Mitte; aufeinanderfolgende gleiche werden ein Eintrag.
fn liste(abschnitt: &Abschnitt, quelle: &Quelldatei, ab: Zeit, texte: &[Zeile]) -> String {
    let v = &quelle.verzeichnis;
    let seit_beginn = |ticks: i64| v.zeitbasis.zeit(ticks.clamp(abschnitt.von, abschnitt.bis) - abschnitt.von);
    let mut eintraege: Vec<(Zeit, Option<usize>)> = Vec::new();
    for bild in abschnitt.bilder.clone() {
        let (von, bis) = (seit_beginn(v.beginn(bild)), seit_beginn(v.beginn(bild + 1)));
        let mitte = ab + Zeit((von.0 + bis.0) / 2);
        let nummer = texte.partition_point(|z| z.bis <= mitte);
        let text = texte.get(nummer).filter(|z| z.von <= mitte).map(|_| nummer);
        if eintraege.last().is_none_or(|(_, letzter)| *letzter != text) {
            eintraege.push((von, text));
        }
    }
    let ende = seit_beginn(abschnitt.bis);
    let mut inhalt = String::from("ffconcat version 1.0\n");
    for (n, (von, text)) in eintraege.iter().enumerate() {
        // FFmpeg zählt die Liste in Millisekunden. Einen Hauch früher zu wechseln trifft noch dasselbe Bild.
        let frueher = |z: Zeit| if z == Zeit::NULL { 0 } else { z.0 / 1000 - 1 };
        let dauer = frueher(eintraege.get(n + 1).map_or(ende, |(z, _)| *z)) - frueher(*von);
        let _ = write!(inhalt, "file {}\noption framerate 1000\nduration {}ms\n", bildname(*text), dauer.max(1));
    }
    inhalt
}
