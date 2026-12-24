//! Prüfvideos, die ihre Bildnummer in jedem Bild tragen, und das Auslesen fertiger Videos.
//!
//! Oben im Bild stehen 16 helle oder dunkle Felder, die Nummer als Binärzahl. Darunter liegt Bewegung, damit der
//! Kodierer etwas zu tun hat. Alle zehn Bilder knackt der Ton genau zum Beginn des Bildes.

// Jede Testdatei übersetzt diese Hilfe für sich und braucht nur einen Teil davon.
#![allow(dead_code)]

use cuttoffl_kern::programm::Werkzeuge;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const BREITE: usize = 320;
pub const HOEHE: usize = 192;
pub const RATE: usize = 48_000;
pub const KNACK_ALLE: usize = 10;

/// Womit der Kern arbeitet: das installierte FFmpeg, oder das aus dem Ordner in `CUTTOFFL_WERKZEUGE`. So laufen dieselben
/// Prüfungen auch mit dem, das der App beiliegt. Prüfvideos macht immer das installierte.
pub fn werkzeuge() -> Werkzeuge {
    match std::env::var_os("CUTTOFFL_WERKZEUGE").map(PathBuf::from) {
        Some(ordner) => Werkzeuge { ffmpeg: ordner.join("ffmpeg"), ffprobe: ordner.join("ffprobe") },
        None => Werkzeuge::installierte(),
    }
}

pub struct Pruefvideo {
    pub name: &'static str,
    pub bilder: usize,
    /// Bilder je Sekunde als Bruch
    pub bildrate: (usize, usize),
    pub video: &'static [&'static str],
    pub ton: bool,
}

pub fn ordner(name: &str) -> PathBuf {
    let ordner = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&ordner);
    std::fs::create_dir_all(&ordner).unwrap();
    ordner
}

fn ausfuehren(befehl: &mut Command) -> Vec<u8> {
    let aus = befehl.output().unwrap();
    assert!(aus.status.success(), "{befehl:?}\n{}", String::from_utf8_lossy(&aus.stderr));
    aus.stdout
}

fn ffmpeg() -> Command {
    let mut befehl = Command::new("ffmpeg");
    befehl.args(["-y", "-v", "error", "-nostats"]);
    befehl
}

fn bild_malen(nummer: usize, punkte: &mut [u8]) {
    let (helligkeit, farbe) = punkte.split_at_mut(BREITE * HOEHE);
    for y in 0..HOEHE {
        for x in 0..BREITE {
            helligkeit[y * BREITE + x] = if y < HOEHE / 2 {
                if nummer >> (x * 16 / BREITE) & 1 == 1 {
                    220
                } else {
                    30
                }
            } else {
                (((x + nummer * 3) ^ (y + nummer)) & 0x7f) as u8 + 60
            };
        }
    }
    farbe.fill(128);
}

pub fn erzeugen(ordner: &Path, video: &Pruefvideo) -> PathBuf {
    let ziel = ordner.join(video.name);
    let (zaehler, nenner) = video.bildrate;
    let tondatei = ordner.join(format!("{}.wav.raw", video.name));
    let mut befehl = ffmpeg();
    befehl.args(["-f", "rawvideo", "-pix_fmt", "yuv420p", "-s", &format!("{BREITE}x{HOEHE}")]);
    befehl.args(["-r", &format!("{zaehler}/{nenner}"), "-i", "pipe:0"]);
    if video.ton {
        std::fs::write(&tondatei, knacken(video)).unwrap();
        befehl.args(["-f", "f32le", "-ar", &RATE.to_string(), "-ac", "1", "-i"]).arg(&tondatei);
        befehl.args(["-c:a", "aac", "-b:a", "192k"]);
    }
    let mut kind = befehl.args(video.video).arg(&ziel).stdin(Stdio::piped()).spawn().unwrap();
    let mut eingabe = std::io::BufWriter::new(kind.stdin.take().unwrap());
    let mut punkte = vec![0; BREITE * HOEHE * 3 / 2];
    for nummer in 0..video.bilder {
        bild_malen(nummer, &mut punkte);
        eingabe.write_all(&punkte).unwrap();
    }
    drop(eingabe);
    assert!(kind.wait().unwrap().success(), "{} ließ sich nicht erzeugen", video.name);
    let _ = std::fs::remove_file(tondatei);
    ziel
}

fn knacken(video: &Pruefvideo) -> Vec<u8> {
    let (zaehler, nenner) = video.bildrate;
    let mut ton = vec![0f32; video.bilder * nenner * RATE / zaehler];
    for bild in (0..video.bilder).step_by(KNACK_ALLE) {
        let ab = (bild * nenner * RATE + zaehler / 2) / zaehler;
        for i in 0..RATE / 200 {
            if let Some(wert) = ton.get_mut(ab + i) {
                *wert = (i as f32 * 0.6).sin() * 0.8;
            }
        }
    }
    ton.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// Verändert nur den Behälter, etwa um eine Drehung einzutragen.
pub fn umpacken(quelle: &Path, name: &str, davor: &[&str], danach: &[&str]) -> PathBuf {
    let ziel = quelle.with_file_name(name);
    ausfuehren(ffmpeg().args(davor).arg("-i").arg(quelle).args(["-map", "0", "-c", "copy"]).args(danach).arg(&ziel));
    ziel
}

/// Bildnummern in der Reihenfolge des Abspielens, gelesen mit FFmpeg. Kein Bild darf fehlerhaft sein.
pub fn bildnummern(datei: &Path) -> Vec<usize> {
    let mut befehl = ffmpeg();
    befehl.args(["-xerror", "-err_detect", "explode", "-noautorotate", "-i"]).arg(datei).args(["-map", "0:v:0"]);
    let filter = format!("scale={BREITE}:{HOEHE}:flags=area,format=gray");
    let roh = ausfuehren(befehl.args(["-vf", &filter, "-fps_mode", "passthrough", "-f", "rawvideo", "-"]));
    roh.chunks(BREITE * HOEHE).map(nummer_lesen).collect()
}

fn nummer_lesen(bild: &[u8]) -> usize {
    let zeile = &bild[HOEHE / 4 * BREITE..][..BREITE];
    (0..16).filter(|bit| zeile[bit * BREITE / 16 + BREITE / 32] > 125).map(|bit| 1 << bit).sum()
}

fn ffprobe(datei: &Path, angaben: &[&str]) -> String {
    let aus =
        ausfuehren(Command::new("ffprobe").args(["-v", "error"]).args(angaben).args(["-of", "csv=p=0"]).arg(datei));
    String::from_utf8(aus).unwrap()
}

/// Beginn jedes Bildes in Sekunden, wie es abgespielt wird.
pub fn bildzeiten(datei: &Path) -> Vec<f64> {
    let text = ffprobe(datei, &["-select_streams", "v:0", "-show_entries", "packet=pts_time"]);
    let mut zeiten: Vec<f64> = text.lines().filter_map(|z| z.trim_end_matches(',').parse().ok()).collect();
    zeiten.sort_by(f64::total_cmp);
    zeiten
}

pub fn eintrag(datei: &Path, strom: &str, was: &str) -> String {
    ffprobe(datei, &["-select_streams", strom, "-show_entries", was])
        .lines()
        .next()
        .unwrap_or_default()
        .trim_end_matches(',')
        .to_owned()
}

/// Zeitpunkte, an denen der Ton knackt, und seine ganze Länge, in Sekunden.
pub fn knacke(datei: &Path) -> (Vec<f64>, f64) {
    let mut befehl = ffmpeg();
    befehl.arg("-i").arg(datei).args(["-map", "0:a:0", "-ac", "1", "-ar", &RATE.to_string(), "-f", "f32le", "-"]);
    let roh = ausfuehren(&mut befehl);
    let ton: Vec<f32> = roh.as_chunks().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    let mut stellen = Vec::new();
    let mut i = 0;
    while i < ton.len() {
        if ton[i].abs() > 0.25 {
            stellen.push(i as f64 / RATE as f64);
            i += RATE / 20;
        } else {
            i += 1;
        }
    }
    (stellen, ton.len() as f64 / RATE as f64)
}

/// Liest das Video mit den Bordmitteln des Mac: Bildnummern und Zeiten. So spielt es auch die App ab.
#[cfg(target_os = "macos")]
pub fn mit_bordmitteln(datei: &Path) -> Vec<(usize, f64)> {
    use std::sync::OnceLock;
    static PROGRAMM: OnceLock<PathBuf> = OnceLock::new();
    let programm = PROGRAMM.get_or_init(|| {
        let quelltext = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/hilfe/bordmittel.swift");
        let ziel = Path::new(env!("CARGO_TARGET_TMPDIR")).join("bordmittel");
        ausfuehren(Command::new("xcrun").args(["swiftc", "-O"]).arg(quelltext).arg("-o").arg(&ziel));
        ziel
    });
    let text = String::from_utf8(ausfuehren(Command::new(programm).arg(datei))).unwrap();
    let zeile = |z: &str| z.split_once(' ').map(|(n, t)| (n.parse().unwrap(), t.parse().unwrap()));
    text.lines().filter_map(zeile).collect()
}
