//! Fehler des Kerns im Klartext: was nicht ging und was das für den Nutzer heißt.

use std::path::{Path, PathBuf};

pub type Ergebnis<T> = Result<T, Fehler>;

#[derive(Debug, thiserror::Error)]
pub enum Fehler {
    #[error("Abgebrochen.")]
    Abgebrochen,
    #[error("\"{}\" ist nicht da. Wurde die Datei verschoben oder ist das Laufwerk getrennt?", .0.display())]
    DateiFehlt(PathBuf),
    #[error("\"{}\" gibt es schon. Es wurde nichts überschrieben.", .0.display())]
    ZielVorhanden(PathBuf),
    #[error("\"{}\" ist selbst eine Quelle dieses Projekts und darf nicht überschrieben werden.", .0.display())]
    ZielIstQuelle(PathBuf),
    #[error("\"{}\" lässt sich nicht lesen: {grund}", .pfad.display())]
    NichtLesbar { pfad: PathBuf, grund: String },
    #[error("Die Schnittliste ist leer. Es gibt nichts zu rendern.")]
    SchnittlisteLeer,
    #[error("{0}")]
    Schnitt(String),
    #[error("Das Projekt stammt aus einer neueren Fassung von CuttOffl (Format {0}) und wird nicht geöffnet.")]
    ProjektZuNeu(u32),
    #[error("Das Projekt lässt sich nicht lesen: {0}")]
    ProjektKaputt(#[from] serde_json::Error),
    #[error(
        "Hier liegen keine Projekte der früheren Fassung. Gesucht wird die Datei cuttoffl.db, meist im Ordner data."
    )]
    KeineAltenProjekte,
    #[error("Die alten Projekte lassen sich nicht lesen: {0}")]
    AlteProjekte(#[from] rusqlite::Error),
    #[error("{programm} lässt sich nicht starten: {grund}")]
    ProgrammFehlt { programm: String, grund: String },
    #[error("{programm} hat mit einem Fehler aufgehört: {meldung}")]
    Programm { programm: String, meldung: String },
    #[error("Kein passender Kodierer für {0} vorhanden.")]
    KeinKodierer(&'static str),
    #[error(
        "So klein geht es mit diesen Einstellungen nicht: Die Datei hätte mindestens {}. Eine kleinere Auflösung, \
         weniger Bilder je Sekunde oder weniger Ton helfen.", groesse(*.0)
    )]
    ZielgroesseZuKlein(u64),
    #[error("Die Prüfung des Ergebnisses schlug fehl, es wurde nichts gespeichert: {0}")]
    Pruefung(String),
    #[error("\"{}\": {grund}", .pfad.display())]
    Datei { pfad: PathBuf, grund: std::io::Error },
}

/// Wie der Finder zählt: 1 MB sind eine Million Bytes.
fn groesse(bytes: u64) -> String {
    let mb = bytes as f64 / 1e6;
    let stellen = if mb < 10.0 { 1 } else { 0 };
    format!("{mb:.stellen$} MB").replace('.', ",")
}

impl Fehler {
    pub fn datei(pfad: &Path) -> impl FnOnce(std::io::Error) -> Fehler + '_ {
        move |grund| Fehler::Datei { pfad: pfad.to_path_buf(), grund }
    }
}
