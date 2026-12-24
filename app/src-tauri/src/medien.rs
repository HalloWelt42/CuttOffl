//! Bilder und Pegel für die Oberfläche unter dem eigenen Schema `cuttoffl:`.
//!
//! - `/bild/<Video>/<Mikrosekunden>/<Spielraum>`: das Bild zu dieser Zeit oder ein schneller lesbares höchstens so viele
//!   Mikrosekunden davor, JPEG
//! - `/pegel/<Video>`: ein Byte je Fünfzigstelsekunde
//! - `/titel/<Projekt>`: Titelbild eines Projekts, JPEG

use crate::werkstatt::Werkstatt;
use cuttoffl_kern::zeit::Zeit;
use tauri::http::{Response, StatusCode};

pub const SCHEMA: &str = "cuttoffl";

/// Antwortet auf eine Anfrage. Rechnet, läuft also in einem eigenen Faden.
pub fn antworten(werkstatt: &Werkstatt, weg: &str) -> Response<Vec<u8>> {
    let teile: Vec<&str> = weg.trim_matches('/').split('/').collect();
    let ergebnis = match teile.as_slice() {
        ["bild", video, zeit, spielraum] => bild(werkstatt, video, zeit, spielraum),
        ["pegel", video] => {
            video.parse().ok().and_then(|v| werkstatt.mit_quelle(v, |q| werkstatt.speicher().pegel(q).ok())?)
        }
        ["titel", projekt] => projekt.parse().ok().and_then(|p| werkstatt.titelbild(p).ok()),
        _ => None,
    };
    let art = if teile[0] == "pegel" { "application/octet-stream" } else { "image/jpeg" };
    let antwort = Response::builder().header("access-control-allow-origin", "*");
    let antwort = match ergebnis {
        Some(inhalt) => antwort.header("content-type", art).body(inhalt),
        None => antwort.status(StatusCode::NOT_FOUND).body(Vec::new()),
    };
    antwort.expect("Kopfzeilen sind fest")
}

fn bild(werkstatt: &Werkstatt, video: &str, zeit: &str, spielraum: &str) -> Option<Vec<u8>> {
    let (zeit, spielraum) = (Zeit(zeit.parse().ok()?), Zeit(spielraum.parse().ok()?));
    werkstatt
        .mit_quelle(video.parse().ok()?, |q| werkstatt.speicher().bild(q, q.schnell_lesbar(zeit, spielraum)).ok())
        .flatten()
}
