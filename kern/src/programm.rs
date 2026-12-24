//! FFmpeg und ffprobe ausführen: Ausgabe lesen, Fortschritt melden, beim Abbruch sofort beenden.

use crate::fehler::{Ergebnis, Fehler};
use crate::steuerung::Steuerung;
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::Duration;

/// So oft schaut eine wartende Arbeit nach, ob sie abgebrochen wurde.
const TAKT: Duration = Duration::from_millis(50);
/// Von Fehlermeldungen genügt das Ende; FFmpeg kann bei kaputten Dateien endlos melden.
const MELDUNG_HOECHSTENS: usize = 2_000;

/// Wo die beiden Programme liegen. Die App legt sie bei, Tests nehmen die installierten.
#[derive(Debug, Clone)]
pub struct Werkzeuge {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

impl Werkzeuge {
    /// Die Programme aus dem Suchpfad.
    pub fn installierte() -> Werkzeuge {
        Werkzeuge { ffmpeg: "ffmpeg".into(), ffprobe: "ffprobe".into() }
    }

    pub(crate) fn ffmpeg(&self) -> Command {
        let mut befehl = Command::new(&self.ffmpeg);
        befehl.args(["-hide_banner", "-nostdin", "-nostats", "-y", "-v", "error"]);
        befehl
    }

    pub(crate) fn ffprobe(&self) -> Command {
        let mut befehl = Command::new(&self.ffprobe);
        befehl.args(["-hide_banner", "-v", "error"]);
        befehl
    }
}

/// Ein laufendes Programm. Wird es fallen gelassen, endet auch das Programm; so bleibt nach Abbruch oder Fehler nichts
/// im Hintergrund zurück.
pub(crate) struct Laufend {
    name: String,
    kind: Child,
    meldungen: Option<JoinHandle<String>>,
}

impl Laufend {
    pub fn starten(mut befehl: Command, eingabe: bool) -> Ergebnis<Laufend> {
        let name = Path::new(befehl.get_program()).file_name().unwrap_or_default().to_string_lossy().into_owned();
        befehl.stdin(if eingabe { Stdio::piped() } else { Stdio::null() });
        befehl.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut kind =
            befehl.spawn().map_err(|e| Fehler::ProgrammFehlt { programm: name.clone(), grund: e.to_string() })?;
        let fehlerausgabe = kind.stderr.take().expect("stderr ist umgeleitet");
        let meldungen = Some(std::thread::spawn(move || ende_lesen(fehlerausgabe)));
        Ok(Laufend { name, kind, meldungen })
    }

    pub fn eingabe(&mut self) -> ChildStdin {
        self.kind.stdin.take().expect("stdin ist umgeleitet und noch nicht vergeben")
    }

    pub fn ausgabe(&mut self) -> ChildStdout {
        self.kind.stdout.take().expect("stdout ist umgeleitet und noch nicht vergeben")
    }

    /// Wartet auf das Ende und macht aus einem Fehlschlag die Meldung des Programms.
    pub fn abschliessen(mut self, steuerung: &Steuerung) -> Ergebnis<()> {
        let status = loop {
            steuerung.weiter()?;
            match self.kind.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => std::thread::sleep(TAKT / 5),
                Err(e) => return Err(Fehler::Programm { programm: self.name.clone(), meldung: e.to_string() }),
            }
        };
        let meldung = self.meldungen.take().and_then(|m| m.join().ok()).unwrap_or_default();
        if status.success() {
            return Ok(());
        }
        let meldung = if meldung.is_empty() { status.to_string() } else { meldung };
        Err(Fehler::Programm { programm: self.name.clone(), meldung })
    }
}

impl Drop for Laufend {
    fn drop(&mut self) {
        // Schon beendet: beide Aufrufe tun nichts.
        let _ = self.kind.kill();
        let _ = self.kind.wait();
    }
}

fn ende_lesen(mut strom: impl Read) -> String {
    let mut behalten: Vec<u8> = Vec::new();
    let mut puffer = [0u8; 4096];
    while let Ok(n) = strom.read(&mut puffer) {
        if n == 0 {
            break;
        }
        behalten.extend_from_slice(&puffer[..n]);
        if behalten.len() > 2 * MELDUNG_HOECHSTENS {
            behalten.drain(..behalten.len() - MELDUNG_HOECHSTENS);
        }
    }
    String::from_utf8_lossy(&behalten).trim().to_owned()
}

/// Führt ein Programm aus und reicht jede Zeile seiner Ausgabe weiter.
pub(crate) fn zeilen(
    befehl: Command,
    steuerung: &Steuerung,
    mut zeile: impl FnMut(&str) -> Ergebnis<()>,
) -> Ergebnis<()> {
    let mut laufend = Laufend::starten(befehl, false)?;
    let ausgabe = BufReader::new(laufend.ausgabe());
    // Eigener Faden zum Lesen: so wirkt der Abbruch auch, wenn das Programm lange nichts ausgibt.
    let (senden, empfangen) = mpsc::sync_channel::<String>(1024);
    std::thread::spawn(move || {
        for text in ausgabe.lines().map_while(Result::ok) {
            if senden.send(text).is_err() {
                break;
            }
        }
    });
    loop {
        steuerung.weiter()?;
        match empfangen.recv_timeout(TAKT) {
            Ok(text) => zeile(&text)?,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    laufend.abschliessen(steuerung)
}

/// Führt FFmpeg aus und meldet, wie viele Bilder fertig sind.
pub(crate) fn mit_bilderzahl(mut befehl: Command, steuerung: &Steuerung, bilder: impl Fn(usize)) -> Ergebnis<()> {
    befehl.args(["-progress", "pipe:1"]);
    zeilen(befehl, steuerung, |text| {
        if let Some(zahl) = text.strip_prefix("frame=").and_then(|z| z.trim().parse().ok()) {
            bilder(zahl);
        }
        Ok(())
    })
}

/// Pfad als Eingabe für FFmpeg. Der Vorsatz `file:` verhindert, dass ein Name mit Doppelpunkt als Protokoll gilt.
pub(crate) fn als_datei(pfad: &Path) -> std::ffi::OsString {
    let mut text = std::ffi::OsString::from("file:");
    text.push::<&OsStr>(pfad.as_os_str());
    text
}
