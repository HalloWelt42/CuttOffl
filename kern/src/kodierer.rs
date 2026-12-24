//! Welche Kodierer das FFmpeg an unserer Seite hat und wie Qualität bei ihnen heißt. Der Mac rechnet mit seiner
//! Videoeinheit; die Kodierer in Software sind der Ersatz, wo es sie gibt.

use crate::fehler::{Ergebnis, Fehler};
use crate::plan::{Codec, Farbtiefe};
use crate::programm::{zeilen, Werkzeuge};
use crate::steuerung::Steuerung;
use std::collections::HashSet;

/// Abstand der Schlüsselbilder in Rändern neben kopierten Teilen: dicht genug zum schnellen Springen
const SCHLUESSELBILD_ALLE: u32 = 60;
/// Abstand in ganz neu gerechneten Filmen. Schlüsselbilder sind groß, seltenere sparen gerade bei kleinen Dateien.
pub(crate) const SCHLUESSELBILD_SPARSAM: u32 = 240;
/// Bilder dazwischen, die auch auf spätere zurückgreifen: bei gleicher Größe sichtbar besser (gemessen in CUT-5)
const ZWISCHENBILDER: &str = "2";

/// Wie genau Bilder gespeichert werden
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Bildguete {
    /// 1 bis 100
    Wert(f64),
    /// Kilobit je Sekunde
    Datenrate(u32),
}

pub(crate) struct Kodierer {
    vorhanden: HashSet<String>,
}

impl Kodierer {
    pub fn suchen(werkzeuge: &Werkzeuge, steuerung: &Steuerung) -> Ergebnis<Kodierer> {
        let mut befehl = werkzeuge.ffmpeg();
        befehl.arg("-encoders");
        let mut vorhanden = HashSet::new();
        zeilen(befehl, steuerung, |zeile| {
            vorhanden.extend(zeile.split_whitespace().nth(1).map(str::to_owned));
            Ok(())
        })?;
        Ok(Kodierer { vorhanden })
    }

    fn erster(&self, namen: &[&'static str], wofuer: &'static str) -> Ergebnis<&'static str> {
        namen.iter().copied().find(|n| self.vorhanden.contains(*n)).ok_or(Fehler::KeinKodierer(wofuer))
    }

    pub fn ton(&self) -> Ergebnis<&'static str> {
        self.erster(&["aac_at", "aac"], "AAC")
    }

    /// Angaben an FFmpeg, um Bilder zu rechnen. `sparsam` gilt für Filme, in denen nichts kopiert wird.
    pub fn bild(&self, codec: Codec, tiefe: Farbtiefe, guete: Bildguete, sparsam: bool) -> Ergebnis<Vec<String>> {
        let name = match codec {
            Codec::H264 => self.erster(&["h264_videotoolbox", "libx264"], "H.264")?,
            Codec::Hevc => self.erster(&["hevc_videotoolbox", "libx265"], "HEVC")?,
        };
        let mut angaben: Vec<&str> = vec!["-c:v", name];
        let videoeinheit = name.ends_with("videotoolbox");
        if videoeinheit {
            angaben.extend(["-allow_sw", "1"]);
        }
        let punktformat = match tiefe {
            Farbtiefe::AchtBit => "yuv420p",
            Farbtiefe::AchtBitVoll => "yuvj420p",
            Farbtiefe::ZehnBit if videoeinheit => "p010le",
            Farbtiefe::ZehnBit => "yuv420p10le",
        };
        let (profil, marke) = match (codec, tiefe) {
            (Codec::H264, _) => ("high", "avc1"),
            (Codec::Hevc, Farbtiefe::ZehnBit) => ("main10", "hvc1"),
            (Codec::Hevc, _) => ("main", "hvc1"),
        };
        angaben.extend(["-pix_fmt", punktformat, "-profile:v", profil, "-tag:v", marke]);
        if name == "libx265" {
            angaben.extend(["-x265-params", "log-level=error:open-gop=0"]);
        }
        let mut angaben: Vec<String> = angaben.into_iter().map(str::to_owned).collect();
        let abstand = if sparsam { SCHLUESSELBILD_SPARSAM } else { SCHLUESSELBILD_ALLE };
        angaben.extend(["-g".into(), abstand.to_string()]);
        if sparsam {
            angaben.extend(["-bf".into(), ZWISCHENBILDER.into()]);
        }
        angaben.extend(schalter(name, guete));
        Ok(angaben)
    }
}

/// Die Videoeinheit zählt Güte von 1 bis 100 aufwärts, die Kodierer in Software von 0 bis 51 abwärts.
fn schalter(name: &str, guete: Bildguete) -> [String; 2] {
    let wert = match guete {
        Bildguete::Wert(wert) => wert.clamp(1.0, 100.0),
        Bildguete::Datenrate(kilobit) => return ["-b:v".into(), format!("{kilobit}k")],
    };
    let in_software = |bei_75: f64| ["-crf".into(), format!("{:.2}", (bei_75 + (75.0 - wert) * 0.3).clamp(0.0, 51.0))];
    match name {
        "libx264" => in_software(17.0),
        "libx265" => in_software(19.0),
        _ => ["-q:v".into(), format!("{wert:.2}")],
    }
}
