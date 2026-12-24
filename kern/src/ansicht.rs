//! Was die Oberfläche von einer Quelle zeigt: kleine Bilder für die Leisten, den Pegel des Tons und, falls der Mac das
//! Format nicht selbst abspielt, eine Kopie nur für die Vorschau. Gerendert wird immer aus dem Original.

use crate::fehler::{Ergebnis, Fehler};
use crate::kodierer::Kodierer;
use crate::plan::{Codec, Farbtiefe};
use crate::programm::{als_datei, mit_bilderzahl, Laufend, Werkzeuge};
use crate::quelle::Quelldatei;
use crate::schnittliste::Qualitaet;
use crate::steuerung::{Schritt, Steuerung};
use crate::tonspur::{Tondatei, Tonort};
use crate::zeit::Zeit;
use std::io::Read;
use std::path::Path;

/// So viele Werte je Sekunde hat der Pegel.
pub const PEGEL_JE_SEKUNDE: usize = 50;
/// Abtastrate, mit der der Pegel gemessen wird: ein Vielfaches von `PEGEL_JE_SEKUNDE` und hoch genug, dass auch helle
/// Geräusche zählen
const PEGEL_RATE: usize = 24_000;
/// Abtastrate einer Vorschaukopie von Musik
const KOPIE_RATE: usize = 48_000;
/// So hoch ist das Bild einer gerechneten Vorschaukopie höchstens.
const VORSCHAU_HOEHE: u32 = 1080;
/// Dichte Schlüsselbilder: In der Vorschau zählt schnelles Springen mehr als Platz.
const VORSCHAU_SCHLUESSELBILD: &str = "15";
/// Das Lesen beginnt so viel vor dem gesuchten Bild, falls dessen Zeit gerundet ist.
const SPIEL: f64 = 0.0005;

/// Das Bild, das zu dieser Zeit zu sehen ist, als JPEG mit dieser Höhe.
pub fn einzelbild(
    werkzeuge: &Werkzeuge,
    quelle: &Quelldatei,
    zeit: Zeit,
    hoehe: u32,
    steuerung: &Steuerung,
) -> Ergebnis<Vec<u8>> {
    let bild = quelle.bild_bei(zeit);
    // Vor einem Schlüsselbild liest FFmpeg sonst alles seit dem vorigen. Manche Dateien nennen Schlüsselbilder, die der
    // Decoder nicht dafür hält; dann kommt so keines, und es geht den langen Weg.
    if quelle.verzeichnis.pakete[bild].schluessel {
        let schnell = bild_lesen(werkzeuge, quelle, bild, hoehe, true, steuerung)?;
        if !schnell.is_empty() {
            return Ok(schnell);
        }
    }
    let genau = bild_lesen(werkzeuge, quelle, bild, hoehe, false, steuerung)?;
    if genau.is_empty() {
        return Err(Fehler::NichtLesbar { pfad: quelle.pfad.clone(), grund: "An dieser Stelle ist kein Bild.".into() });
    }
    Ok(genau)
}

fn bild_lesen(
    werkzeuge: &Werkzeuge,
    quelle: &Quelldatei,
    bild: usize,
    hoehe: u32,
    nur_schluesselbilder: bool,
    steuerung: &Steuerung,
) -> Ergebnis<Vec<u8>> {
    let beginn = (quelle.beginn(bild) + quelle.nullpunkt).sekunden();
    let mut befehl = werkzeuge.ffmpeg();
    if nur_schluesselbilder {
        befehl.args(["-skip_frame", "nokey"]);
    }
    if beginn > quelle.nullpunkt.sekunden() + SPIEL {
        befehl.args(["-seek_timestamp", "1", "-ss", &format!("{:.6}", beginn - SPIEL)]);
    }
    befehl.arg("-i").arg(als_datei(&quelle.pfad)).args(["-map", &format!("0:{}", quelle.strom)]);
    let filter = format!("scale=trunc(iw*sar*{hoehe}/ih/2)*2:{hoehe},setsar=1,format=yuvj420p");
    befehl.args(["-frames:v", "1", "-vf", &filter, "-c:v", "mjpeg", "-q:v", "4", "-f", "mjpeg", "pipe:1"]);
    let mut laufend = Laufend::starten(befehl, false)?;
    let mut inhalt = Vec::new();
    laufend.ausgabe().read_to_end(&mut inhalt).map_err(Fehler::datei(&quelle.pfad))?;
    laufend.abschliessen(steuerung)?;
    Ok(inhalt)
}

/// Lauteste Stelle je Fünfzigstelsekunde von 0 bis 255, ab Beginn der Datei.
pub fn pegel(werkzeuge: &Werkzeuge, ton: &Tonort, steuerung: &Steuerung) -> Ergebnis<Vec<u8>> {
    let mut laufend = ton.proben(werkzeuge, PEGEL_RATE)?;
    let mut strom = std::io::BufReader::with_capacity(1 << 16, laufend.ausgabe());
    let mut werte = Vec::new();
    let mut fenster = [0u8; PEGEL_RATE / PEGEL_JE_SEKUNDE * 2];
    loop {
        steuerung.weiter()?;
        let gelesen = fuellen(&mut strom, &mut fenster).map_err(Fehler::datei(ton.pfad))?;
        let proben = fenster[..gelesen].as_chunks::<2>().0;
        let lauteste = proben.iter().map(|b| i16::from_le_bytes(*b).unsigned_abs()).max();
        let Some(lauteste) = lauteste else { break };
        werte.push((lauteste / 128).min(255) as u8);
    }
    laufend.abschliessen(steuerung)?;
    Ok(werte)
}

pub(crate) fn fuellen(strom: &mut impl Read, puffer: &mut [u8]) -> std::io::Result<usize> {
    let mut voll = 0;
    while voll < puffer.len() {
        match strom.read(&mut puffer[voll..])? {
            0 => break,
            n => voll += n,
        }
    }
    Ok(voll)
}

/// Spielt jeder Mac dieses Video selbst ab? AV1 zählt nicht dazu, dafür fehlt älteren Geräten die Videoeinheit.
pub fn spielt_der_mac(quelle: &Quelldatei) -> bool {
    let behaelter = quelle.pfad.extension().and_then(|e| e.to_str()).map(str::to_lowercase);
    matches!(behaelter.as_deref(), Some("mp4" | "m4v" | "mov" | "qt"))
        && matches!(quelle.bild.codec.as_str(), "h264" | "hevc" | "prores")
        && !quelle.bild.halbbilder
}

/// Spielt der Mac diese Tondatei selbst und auf die Millisekunde genau ab? Bei MP3 und Verwandten schätzt er die Stelle.
pub fn spielt_der_mac_ton(ton: &Tondatei) -> bool {
    let behaelter = ton.pfad.extension().and_then(|e| e.to_str()).map(str::to_lowercase);
    let codec = ton.codec.as_str();
    matches!(behaelter.as_deref(), Some("wav" | "aif" | "aiff" | "caf" | "m4a" | "mp4" | "m4v" | "mov"))
        && (matches!(codec, "aac" | "alac") || codec.starts_with("pcm_"))
}

/// Schreibt eine verlustfreie Kopie einer Tondatei, die der Mac genau abspielt.
pub fn tonkopie(werkzeuge: &Werkzeuge, ton: &Tondatei, ziel: &Path, steuerung: &Steuerung) -> Ergebnis<()> {
    let ordner = ziel.parent().unwrap_or(Path::new("."));
    let werkstatt = tempfile::Builder::new().prefix(".kopie-").tempdir_in(ordner).map_err(Fehler::datei(ordner))?;
    let fertig = werkstatt.path().join("ton.m4a");
    let ort = ton.tonort();
    let mut befehl = werkzeuge.ffmpeg();
    befehl.arg("-copyts").arg("-i").arg(als_datei(&ton.pfad)).args(["-map", &format!("0:{}", ort.strom)]);
    befehl.args(["-af", &ort.ab_null(KOPIE_RATE), "-ac", &ton.kanaele.clamp(1, 2).to_string()]);
    befehl.args(["-c:a", "alac", "-f", "mov"]).arg(als_datei(&fertig));
    Laufend::starten(befehl, false)?.abschliessen(steuerung)?;
    std::fs::rename(&fertig, ziel).map_err(Fehler::datei(ziel))
}

/// Schreibt eine Kopie, die der Mac abspielt und in der jedes Bild dieselbe Zeit hat wie im Original. H.264 und HEVC
/// wechseln nur den Behälter, alles andere wird gerechnet.
pub fn vorschaukopie(werkzeuge: &Werkzeuge, quelle: &Quelldatei, ziel: &Path, steuerung: &Steuerung) -> Ergebnis<()> {
    let ordner = ziel.parent().unwrap_or(Path::new("."));
    let werkstatt = tempfile::Builder::new().prefix(".kopie-").tempdir_in(ordner).map_err(Fehler::datei(ordner))?;
    let fertig = werkstatt.path().join("vorschau.mov");
    let umpacken = matches!(quelle.bild.codec.as_str(), "h264" | "hevc") && !quelle.bild.halbbilder;
    let mut befehl = werkzeuge.ffmpeg();
    befehl.args(["-copyts", "-fflags", "+genpts", "-i"]).arg(als_datei(&quelle.pfad));
    befehl.args(["-map", &format!("0:{}", quelle.strom)]);
    if let Some(ton) = &quelle.ton {
        befehl.args(["-map", &format!("0:{}", ton.strom)]);
    }
    let kodierer = Kodierer::suchen(werkzeuge, steuerung)?;
    if umpacken {
        befehl.args(["-c:v", "copy", "-tag:v", if quelle.bild.codec == "hevc" { "hvc1" } else { "avc1" }]);
    } else {
        let tief = quelle.bild.zehn_bit();
        let (codec, tiefe) = if tief { (Codec::Hevc, Farbtiefe::ZehnBit) } else { (Codec::H264, Farbtiefe::AchtBit) };
        let entflechten = if quelle.bild.halbbilder { "bwdif=mode=send_frame," } else { "" };
        let filter = format!(
            "{entflechten}scale=trunc(iw*sar*min(1\\,{VORSCHAU_HOEHE}/ih)/2)*2:trunc(min(ih\\,{VORSCHAU_HOEHE})/2)*2,setsar=1"
        );
        befehl.args(["-vf", &filter, "-fps_mode", "passthrough", "-enc_time_base", "demux"]);
        befehl.args(kodierer.bild(codec, tiefe, Qualitaet::Mittel)?);
        befehl.args(["-g", VORSCHAU_SCHLUESSELBILD, "-bf", "0"]);
    }
    let kanaele = quelle.ton.as_ref().map_or(2, |t| t.kanaele.clamp(1, 2));
    befehl.args(["-c:a", kodierer.ton()?, "-b:a", "192k", "-ac", &kanaele.to_string()]);
    // Der Mac zählt ab Beginn der Datei, die Schnittliste ab dem Nullpunkt der Quelle.
    let versatz = format!("{:.6}", -quelle.nullpunkt.sekunden());
    befehl.args(["-output_ts_offset", &versatz, "-video_track_timescale", "90000", "-f", "mov"]);
    befehl.arg(als_datei(&fertig));
    let anzahl = quelle.verzeichnis.anzahl().max(1);
    mit_bilderzahl(befehl, steuerung, |bilder| {
        steuerung.melden(Schritt::Vorbereiten, bilder as f64 / anzahl as f64);
    })?;
    std::fs::rename(&fertig, ziel).map_err(Fehler::datei(ziel))
}
