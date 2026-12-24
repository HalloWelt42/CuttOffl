//! Welche Kodierer das FFmpeg an unserer Seite hat und wie Qualität bei ihnen heißt. Der Mac rechnet mit seiner
//! Videoeinheit; die Kodierer in Software sind der Ersatz, wo es sie gibt.

use crate::fehler::{Ergebnis, Fehler};
use crate::plan::{Codec, Farbtiefe};
use crate::programm::{zeilen, Werkzeuge};
use crate::schnittliste::Qualitaet;
use crate::steuerung::Steuerung;
use std::collections::HashSet;

/// Abstand der Schlüsselbilder in neu gerechneten Teilen: dicht genug zum schnellen Springen.
const SCHLUESSELBILD_ALLE: &str = "60";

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

    /// Angaben an FFmpeg, um Bilder zu rechnen.
    pub fn bild(&self, codec: Codec, tiefe: Farbtiefe, qualitaet: Qualitaet) -> Ergebnis<Vec<String>> {
        let name = match codec {
            Codec::H264 => self.erster(&["h264_videotoolbox", "libx264"], "H.264")?,
            Codec::Hevc => self.erster(&["hevc_videotoolbox", "libx265"], "HEVC")?,
        };
        let mut angaben: Vec<&str> = vec!["-c:v", name, "-g", SCHLUESSELBILD_ALLE];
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
        angaben.extend(guete(name, qualitaet));
        Ok(angaben)
    }
}

/// Die Videoeinheit zählt Güte von 0 bis 100 aufwärts, die Kodierer in Software von 0 bis 51 abwärts.
fn guete(name: &str, qualitaet: Qualitaet) -> [String; 2] {
    let (schalter, hoch, mittel, klein) = match name {
        "libx264" => ("-crf", 17, 21, 26),
        "libx265" => ("-crf", 19, 23, 28),
        _ => ("-q:v", 75, 60, 45),
    };
    let wert = match qualitaet {
        Qualitaet::Hoch => hoch,
        Qualitaet::Mittel => mittel,
        Qualitaet::Klein => klein,
        Qualitaet::Datenrate(kilobit) => return ["-b:v".into(), format!("{kilobit}k")],
    };
    [schalter.into(), wert.to_string()]
}
