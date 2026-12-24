//! Was Hülle und Oberfläche austauschen. Daraus entstehen die Typen in oberflaeche/src/vertrag (`cargo test`).
//! Alle Zeiten sind ganze Mikrosekunden.

use cuttoffl_kern::auftrag::Auftrag;
use cuttoffl_kern::plan::Codec;
use cuttoffl_kern::probe::Schaetzung;
use cuttoffl_kern::schnittliste::Ausgabe;
use cuttoffl_kern::stufen::{Aufloesung, Bildrate, Stufenname};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ts_rs::TS;
use uuid::Uuid;

/// Das offene Projekt, wie die Oberfläche es zeichnet.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Projektstand {
    pub id: Uuid,
    pub name: String,
    pub videos: Vec<Video>,
    pub clips: Vec<Clipstand>,
    #[ts(type = "number")]
    pub dauer: i64,
    /// Zeilen aller Videos in deren Zeiten, je Video geordnet
    pub untertitel: Vec<Untertitelstand>,
    /// Wo sie im Film stehen, nach ihrem Platz geordnet
    pub filmzeilen: Vec<Filmzeilenstand>,
    pub tonspur: Vec<Tonstand>,
    pub videoton_aus: bool,
    pub ausgabe: Ausgabe,
    pub zurueck: bool,
    pub vor: bool,
    /// Was der Export daraus macht; nichts, solange Videos fehlen, gelesen werden oder kein Clip da ist
    pub plan: Option<Planstand>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Planstand {
    /// Anteil unverändert übernommener Bilder, 0 bis 1
    pub kopiert: f64,
    /// Warum trotz "Wie Original" alles neu gerechnet wird
    pub grund: Option<String>,
    pub hinweise: Vec<String>,
    /// Womit wirklich gespeichert wird, auch bei "Wie Original"
    pub codec: Codec,
    /// "Wie Original" und wie viele Bytes das etwa ergibt
    pub original: Ausgabe,
    #[ts(type = "number")]
    pub originalgroesse: u64,
    pub aufloesungen: Vec<Aufloesung>,
    pub bildraten: Vec<Bildrate>,
    pub stufen: Vec<Stufenstand>,
}

/// Eine fertige Stufe und was sie einstellt
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Stufenstand {
    pub name: Stufenname,
    pub aufloesung: Aufloesung,
    pub bildrate: Bildrate,
    pub ausgabe: Ausgabe,
}

/// Ein paar Sekunden des Exports, vorab gerechnet; Bilder und Film liegen unter `/probe/<id>/`
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Probe {
    pub id: Uuid,
    /// Bildpunkte des Originals und des Exports
    pub original: (u32, u32),
    pub export: (u32, u32),
    pub schaetzung: Schaetzung,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Video {
    pub id: Uuid,
    pub name: String,
    pub pfad: PathBuf,
    pub stand: Videostand,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "art", rename_all = "snake_case")]
#[ts(export)]
pub enum Videostand {
    Liest,
    Bereit {
        #[ts(type = "number")]
        dauer: i64,
        breite: u32,
        hoehe: u32,
        ton: bool,
        /// Fortschritt der Vorschaukopie, solange sie entsteht
        kopie: Option<f32>,
    },
    Fehlt,
    Fehler {
        meldung: String,
    },
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Clipstand {
    pub id: Uuid,
    pub video: Uuid,
    /// Platz im Film
    #[ts(type = "number")]
    pub ab: i64,
    #[ts(type = "number")]
    pub von: i64,
    #[ts(type = "number")]
    pub bis: i64,
    pub lautstaerke: u16,
    /// Unverändert übernommene Stellen, in Zeiten des Videos
    #[ts(type = "[number, number][]")]
    pub kopiert: Vec<(i64, i64)>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Untertitelstand {
    pub id: Uuid,
    pub video: Uuid,
    #[ts(type = "number")]
    pub von: i64,
    #[ts(type = "number")]
    pub bis: i64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Filmzeilenstand {
    pub untertitel: Uuid,
    pub clip: Uuid,
    #[ts(type = "number")]
    pub von: i64,
    #[ts(type = "number")]
    pub bis: i64,
}

/// Ein Stück der Tonspur
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Tonstand {
    pub id: Uuid,
    pub name: String,
    pub pfad: PathBuf,
    /// Platz im Film
    #[ts(type = "number")]
    pub ab: i64,
    /// Welcher Teil der Datei
    #[ts(type = "number")]
    pub von: i64,
    #[ts(type = "number")]
    pub bis: i64,
    pub lautstaerke: u16,
    #[ts(type = "number")]
    pub einblenden: i64,
    #[ts(type = "number")]
    pub ausblenden: i64,
    pub stand: Tondateistand,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "art", rename_all = "snake_case")]
#[ts(export)]
pub enum Tondateistand {
    Liest,
    Bereit,
    Fehlt,
    Fehler { meldung: String },
}

/// Was sich an einem Stück der Tonspur ändern soll; was fehlt, bleibt.
#[derive(Debug, Clone, Copy, Default, Deserialize, TS)]
#[serde(default)]
#[ts(export, optional_fields)]
pub struct Tonwerte {
    #[ts(type = "number", optional)]
    pub ab: Option<i64>,
    #[ts(type = "number", optional)]
    pub von: Option<i64>,
    #[ts(type = "number", optional)]
    pub bis: Option<i64>,
    pub lautstaerke: Option<u16>,
    #[ts(type = "number", optional)]
    pub einblenden: Option<i64>,
    #[ts(type = "number", optional)]
    pub ausblenden: Option<i64>,
}

/// Eine Spracherkennung, die wartet oder läuft
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Erkennung {
    pub id: Uuid,
    pub video: Uuid,
    pub titel: String,
    /// 0 bis 1; nichts, solange sie wartet
    pub anteil: Option<f32>,
}

/// Der Dienst, der Gesprochenes erkennt
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Erkennungsdienst {
    pub adresse: String,
    /// Kennung des gewählten Modells
    pub modell: String,
    /// Was er anbietet; leer, wenn er nicht antwortet
    pub modelle: Vec<Modell>,
    /// Warum er gerade nicht geht
    pub grund: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Modell {
    pub kennung: String,
    pub name: String,
}

/// Ein Projekt der früheren Fassung, bevor es übernommen wird
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Altprojektstand {
    pub id: Uuid,
    pub name: String,
    #[ts(type = "number")]
    pub dauer: i64,
    pub clips: usize,
    /// Schon übernommen; es wird nicht überschrieben.
    pub schon_da: bool,
    pub hinweise: Vec<String>,
}

/// Wo die Vorschau steht.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Lage {
    #[ts(type = "number")]
    pub zeit: i64,
    pub laeuft: bool,
    /// Das Video, dessen Original gerade zu sehen ist, sonst der Film
    pub original: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(tag = "art", rename_all = "snake_case")]
#[ts(export)]
pub enum Sprung {
    Zu {
        #[ts(type = "number")]
        zeit: i64,
    },
    Bilder {
        anzahl: i32,
    },
    Sekunden {
        anzahl: f64,
    },
    /// Zum nächsten oder vorigen Schnitt
    Schnitt {
        vor: bool,
    },
}

/// Der Platz des Bildes im Fenster, in Punkten von oben links.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, TS)]
#[ts(export)]
pub struct Rahmen {
    pub x: f64,
    pub y: f64,
    pub breite: f64,
    pub hoehe: f64,
    pub ecke: f64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Projekteintrag {
    pub id: Uuid,
    pub name: String,
    #[ts(type = "number")]
    pub dauer: i64,
    /// Sekunden seit 1970
    #[ts(type = "number")]
    pub geaendert: u64,
    /// So viele seiner Videos liegen nicht mehr am alten Ort
    pub fehlen: usize,
    pub datei: PathBuf,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Thema {
    #[default]
    Dunkel,
    Hell,
    System,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct Einstellungen {
    pub thema: Thema,
    /// 0 normal, 1 groß, 2 sehr groß
    pub schrift: u8,
    /// Seitenleiste nur mit Symbolen
    pub schmal: bool,
    /// Wohin exportiert wird; ohne Angabe in den Ordner Filme
    pub exportordner: Option<PathBuf>,
}

/// Ein fertiger Export. Bleibt in der Liste, bis der Nutzer ihn herausnimmt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Exporteintrag {
    pub id: Uuid,
    pub datei: PathBuf,
    #[ts(type = "number")]
    pub groesse: u64,
    /// Sekunden seit 1970
    #[ts(type = "number")]
    pub wann: u64,
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct Exporte {
    /// Wartende, laufende, abgebrochene und fehlgeschlagene
    pub auftraege: Vec<Auftrag>,
    /// Neueste zuerst
    pub fertig: Vec<Exporteintrag>,
}

/// Alles, was die Oberfläche beim Start braucht.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Anfang {
    pub fassung: String,
    pub einstellungen: Einstellungen,
    /// Der Ordner, der gilt, wenn keiner eingestellt ist
    pub filme: PathBuf,
    pub projekte: Vec<Projekteintrag>,
    pub projekt: Option<Projektstand>,
    pub exporte: Exporte,
    pub lage: Lage,
    /// Ein Erkennungsdienst ist eingerichtet
    pub erkennt: bool,
    pub erkennungen: Vec<Erkennung>,
}
