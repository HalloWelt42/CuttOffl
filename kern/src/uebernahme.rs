//! Projekte der früheren Fassung, die im Browser lief. Ihre Datenbank wird nur kopiert und aus der Kopie gelesen; am
//! alten Datenordner ändert sich nichts.

use crate::fehler::{Ergebnis, Fehler};
use crate::schnittliste::{
    Ausgabe, Behaelter, Projekt, Qualitaet, Tonwahl, Videoformat, LAUT_HOECHSTENS, LAUT_WIE_ORIGINAL,
};
use crate::tonspur::Tonstueck;
use crate::untertitel::srt_lesen;
use crate::zeit::Zeit;
use rusqlite::{Connection, Row};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const DATENBANK: &str = "cuttoffl.db";

/// Ein altes Projekt im neuen Format, samt dem, was der Nutzer darüber wissen sollte.
#[derive(Debug, Clone, PartialEq)]
pub struct Altprojekt {
    /// Aus der alten Kennung abgeleitet: Dasselbe Projekt bekommt immer dieselbe.
    pub id: Uuid,
    pub projekt: Projekt,
    pub hinweise: Vec<String>,
}

/// Findet und liest die alten Projekte, zuletzt bearbeitete zuerst. Es genügt, den Datenordner, den Ordner darüber oder
/// die Datenbank selbst zu nennen.
pub fn lesen(auswahl: &Path) -> Ergebnis<Vec<Altprojekt>> {
    let datenbank = finden(auswahl).ok_or(Fehler::KeineAltenProjekte)?;
    let kopie = tempfile::tempdir().map_err(Fehler::datei(&datenbank))?;
    for endung in ["", "-wal"] {
        let neben = |ordner: &Path| ordner.join(format!("{DATENBANK}{endung}"));
        let original = neben(datenbank.parent().unwrap_or(Path::new(".")));
        if original.exists() {
            std::fs::copy(&original, neben(kopie.path())).map_err(Fehler::datei(&original))?;
        }
    }
    let verbindung = Connection::open(kopie.path().join(DATENBANK))?;
    let daten = datenbank.parent().and_then(Path::parent).unwrap_or(Path::new("."));
    let bestand = Bestand { dateien: dateien(&verbindung)?, originale: originale(daten), daten: daten.into() };
    let mut abfrage =
        verbindung.prepare("SELECT id, name, source_file_id, edl_json FROM projects ORDER BY updated_at DESC")?;
    let zeilen = abfrage.query_map([], |z| {
        Ok((z.get::<_, String>(0)?, z.get::<_, String>(1)?, z.get::<_, Option<String>>(2)?, z.get::<_, String>(3)?))
    })?;
    zeilen
        .map(|zeile| {
            let (kennung, name, video, schnitt) = zeile?;
            Ok(bestand.umwandeln(&kennung, name, video.as_deref(), &schnitt))
        })
        .collect()
}

fn finden(auswahl: &Path) -> Option<PathBuf> {
    let orte = ["", DATENBANK, "db/cuttoffl.db", "data/db/cuttoffl.db", "backend/data/db/cuttoffl.db"];
    let orte = orte.iter().map(|o| if o.is_empty() { auswahl.to_path_buf() } else { auswahl.join(o) });
    orte.into_iter().find(|p| p.is_file() && p.file_name().is_some_and(|n| n == DATENBANK))
}

/// Eine Zeile aus der alten Dateiliste
struct Datei {
    name: String,
    abgelegt_als: String,
    pfad: PathBuf,
    codec: Option<String>,
    transkript: Option<PathBuf>,
}

fn dateien(verbindung: &Connection) -> Ergebnis<HashMap<String, Datei>> {
    // Ganz frühe Datenbanken kennen noch keine Transkripte.
    let mut abfrage = verbindung.prepare("SELECT * FROM files")?;
    let text = |z: &Row, spalte: &str| z.get::<_, Option<String>>(spalte).ok().flatten();
    let zeilen = abfrage.query_map([], |z| {
        let datei = Datei {
            name: z.get("original_name")?,
            abgelegt_als: z.get("stored_name")?,
            pfad: z.get::<_, String>("path")?.into(),
            codec: text(z, "video_codec"),
            transkript: text(z, "transcript_path").map(PathBuf::from),
        };
        Ok((z.get::<_, String>("id")?, datei))
    })?;
    Ok(zeilen.collect::<Result<_, _>>()?)
}

/// Wo die Videos lagen: im Datenordner oder dort, wo es in der alten App eingestellt war.
fn originale(daten: &Path) -> Vec<PathBuf> {
    #[derive(Deserialize)]
    struct Eingestellt {
        originals_dir: Option<PathBuf>,
    }
    let eingestellt = std::fs::read(daten.join("user_config.json")).ok();
    let eingestellt = eingestellt.and_then(|t| serde_json::from_slice::<Eingestellt>(&t).ok()?.originals_dir);
    std::iter::once(daten.join("originals")).chain(eingestellt).collect()
}

struct Bestand {
    dateien: HashMap<String, Datei>,
    originale: Vec<PathBuf>,
    daten: PathBuf,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Schnitt {
    source_file_id: String,
    timeline: Vec<Stelle>,
    audio_track: Vec<Tonstelle>,
    mute_original: bool,
    output: Vorgaben,
}

#[derive(Deserialize)]
struct Stelle {
    src_start: f64,
    src_end: f64,
}

#[derive(Deserialize)]
struct Tonstelle {
    file_id: String,
    src_start: f64,
    src_end: f64,
    #[serde(default)]
    timeline_start: f64,
    #[serde(default)]
    gain_db: f64,
    #[serde(default)]
    fade_in_s: f64,
    #[serde(default)]
    fade_out_s: f64,
}

#[derive(Deserialize)]
#[serde(default)]
struct Vorgaben {
    codec: String,
    resolution: String,
    bitrate: Option<String>,
    crf: Option<u32>,
    container: String,
    audio_bitrate: String,
    audio_normalize: bool,
    audio_mono: bool,
    audio_mute: bool,
}

impl Default for Vorgaben {
    fn default() -> Vorgaben {
        Vorgaben {
            codec: "h264".into(),
            resolution: "source".into(),
            bitrate: None,
            crf: Some(23),
            container: "mp4".into(),
            audio_bitrate: "160k".into(),
            audio_normalize: false,
            audio_mono: false,
            audio_mute: false,
        }
    }
}

impl Bestand {
    fn umwandeln(&self, kennung: &str, name: String, video: Option<&str>, schnitt: &str) -> Altprojekt {
        let mut hinweise = Vec::new();
        let schnitt: Schnitt = serde_json::from_str(schnitt).unwrap_or_else(|_| {
            hinweise.push("Der Schnitt ließ sich nicht lesen. Es kommt nur das Video mit.".into());
            Schnitt::default()
        });
        let mut projekt = Projekt { name, videoton_aus: schnitt.mute_original, ..Projekt::default() };
        let video = Some(schnitt.source_file_id.as_str()).filter(|v| !v.is_empty()).or(video);
        let datei = video.and_then(|v| self.dateien.get(v));
        projekt.ausgabe = ausgabe(&schnitt.output, datei.and_then(|d| d.codec.as_deref()), &mut hinweise);
        match datei {
            Some(datei) => self.video_uebernehmen(&mut projekt, datei, &schnitt.timeline, &mut hinweise),
            None => hinweise.push("Das Video war in der alten App schon gelöscht. Der Schnitt fehlt deshalb.".into()),
        }
        for stelle in &schnitt.audio_track {
            self.ton_uebernehmen(&mut projekt, stelle, &mut hinweise);
        }
        hinweise.dedup();
        let id = Uuid::new_v5(&Uuid::NAMESPACE_URL, format!("cuttoffl-alt:{kennung}").as_bytes());
        Altprojekt { id, projekt, hinweise }
    }

    fn video_uebernehmen(&self, projekt: &mut Projekt, datei: &Datei, stellen: &[Stelle], hinweise: &mut Vec<String>) {
        let quelle = projekt.quelle_aufnehmen(self.ort(datei, hinweise));
        projekt.quellen[0].name = Some(datei.name.clone());
        for s in stellen {
            let zeiten = (Zeit::aus_sekunden(s.src_start), Zeit::aus_sekunden(s.src_end));
            if projekt.anhaengen(quelle, zeiten.0, zeiten.1).is_err() {
                hinweise.push("Ein Clip hatte keine gültigen Zeiten und fehlt.".into());
            }
        }
        if let Some(transkript) = &datei.transkript {
            let im_ordner = transkript.file_name().map(|n| self.daten.join("transcripts").join(n));
            let orte = [Some(transkript.clone()), im_ordner];
            match orte.into_iter().flatten().find_map(|p| std::fs::read(p).ok()) {
                Some(text) => projekt.untertitel_ersetzen(quelle, srt_lesen(&text)),
                None => hinweise.push("Die Untertitel lagen in einer Datei, die es nicht mehr gibt.".into()),
            }
        }
    }

    fn ton_uebernehmen(&self, projekt: &mut Projekt, s: &Tonstelle, hinweise: &mut Vec<String>) {
        let Some(datei) = self.dateien.get(&s.file_id) else {
            return hinweise.push("Eine Datei der Tonspur war in der alten App schon gelöscht.".into());
        };
        let faktor = 10f64.powf(s.gain_db / 20.0) * LAUT_WIE_ORIGINAL as f64;
        if faktor.round() > LAUT_HOECHSTENS as f64 {
            hinweise
                .push(format!("Lauter als {LAUT_HOECHSTENS} % geht nicht; ein Stück der Tonspur ist jetzt leiser."));
        }
        let mut stueck = Tonstueck {
            von: Zeit::aus_sekunden(s.src_start),
            name: Some(datei.name.clone()),
            lautstaerke: faktor.round().clamp(0.0, LAUT_HOECHSTENS as f64) as u16,
            einblenden: Zeit::aus_sekunden(s.fade_in_s),
            ausblenden: Zeit::aus_sekunden(s.fade_out_s),
            ..Tonstueck::neu(
                self.ort(datei, hinweise),
                Zeit::aus_sekunden(s.src_end),
                Zeit::aus_sekunden(s.timeline_start),
            )
        };
        stueck.einpassen();
        if projekt.ton_einfuegen(stueck).is_err() {
            hinweise.push("Ein Stück der Tonspur hatte keine gültigen Zeiten und fehlt.".into());
        }
    }

    /// Wo die Datei heute liegt. Findet sie sich nicht, bleibt der alte Pfad stehen, und die App fragt danach.
    fn ort(&self, datei: &Datei, hinweise: &mut Vec<String>) -> PathBuf {
        let im_bestand = self.originale.iter().map(|o| o.join(&datei.abgelegt_als));
        let gefunden = std::iter::once(datei.pfad.clone()).chain(im_bestand).find(|p| p.is_file());
        gefunden.unwrap_or_else(|| {
            hinweise.push(format!("\"{}\" ist nicht da.", datei.name));
            datei.pfad.clone()
        })
    }
}

fn ausgabe(v: &Vorgaben, codec: Option<&str>, hinweise: &mut Vec<String>) -> Ausgabe {
    let hoehe = v.resolution.trim_end_matches('p').rsplit('x').next().and_then(|h| h.parse().ok());
    let video = match v.codec.as_str() {
        // Die alte App hat kopiert, wenn sich nichts änderte; das heißt hier "Wie Original".
        wahl if hoehe.is_none() && v.bitrate.is_none() && (wahl == "source" || codec == Some(wahl)) => {
            Videoformat::WieQuelle
        }
        "source" if codec == Some("hevc") => Videoformat::Hevc,
        "hevc" => Videoformat::Hevc,
        _ => Videoformat::H264,
    };
    if v.container == "mkv" {
        hinweise.push("Exportiert wird als MP4 statt als MKV.".into());
    }
    if v.audio_mono {
        hinweise.push("Der Ton bleibt mehrkanalig, auch wenn er bisher auf einen Kanal gemischt wurde.".into());
    }
    let vorgabe = Ausgabe::default();
    Ausgabe {
        video,
        hoehe,
        behaelter: if v.container == "mov" { Behaelter::Mov } else { Behaelter::Mp4 },
        qualitaet: match (v.bitrate.as_deref().and_then(kilobit), v.crf) {
            (Some(rate), _) => Qualitaet::Datenrate(rate),
            (None, Some(..=20)) => Qualitaet::Hoch,
            (None, Some(26..)) => Qualitaet::Klein,
            _ => Qualitaet::Mittel,
        },
        ton: match (v.audio_mute, v.audio_normalize) {
            (true, _) => Tonwahl::Ohne,
            (false, true) => Tonwahl::GleichLaut,
            _ => Tonwahl::Original,
        },
        ton_datenrate: kilobit(&v.audio_bitrate).unwrap_or(vorgabe.ton_datenrate),
        ..vorgabe
    }
}

/// `8M`, `500k` oder `1500000`
fn kilobit(text: &str) -> Option<u32> {
    let zahl = |t: &str| t.parse::<u32>().ok();
    let rate = match text.trim().to_ascii_lowercase() {
        t if t.ends_with('m') => zahl(&t[..t.len() - 1])?.checked_mul(1000)?,
        t if t.ends_with('k') => zahl(&t[..t.len() - 1])?,
        t => zahl(&t)? / 1000,
    };
    (rate > 0).then_some(rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ein Datenordner, wie ihn die alte App hinterließ; die Datenbank ist noch offen, ihr Inhalt steht im WAL.
    fn alter_ordner(wurzel: &Path, schnitt: &str) -> Connection {
        let daten = wurzel.join("data");
        for ordner in ["db", "originals", "transcripts"] {
            std::fs::create_dir_all(daten.join(ordner)).unwrap();
        }
        std::fs::write(daten.join("originals/ab12.mp4"), "video").unwrap();
        std::fs::write(daten.join("transcripts/v1.srt"), "1\n00:00:01,000 --> 00:00:02,000\nMoin\n").unwrap();
        let db = Connection::open(daten.join("db").join(DATENBANK)).unwrap();
        db.pragma_update(None, "journal_mode", "WAL").unwrap();
        db.execute_batch(
            "CREATE TABLE files (id TEXT, original_name TEXT, stored_name TEXT, path TEXT, video_codec TEXT, transcript_path TEXT);
             CREATE TABLE projects (id TEXT, name TEXT, source_file_id TEXT, edl_json TEXT, updated_at TEXT);
             INSERT INTO files VALUES ('v1', 'See.mp4', 'ab12.mp4', '/app/data/originals/ab12.mp4', 'h264', '/app/data/transcripts/v1.srt');
             INSERT INTO files VALUES ('m1', 'Lied.mp3', 'cd34.mp3', '/app/data/originals/cd34.mp3', NULL, NULL);
             INSERT INTO projects VALUES ('alt', 'Alt', 'v1', '{}', '2025-01-01');",
        )
        .unwrap();
        db.execute("INSERT INTO projects VALUES ('p1', 'Urlaub', 'v1', ?1, '2026-01-01')", [schnitt]).unwrap();
        db
    }

    fn sek(s: f64) -> Zeit {
        Zeit::aus_sekunden(s)
    }

    #[test]
    fn projekt_kommt_mit_allem_an() {
        let ordner = tempfile::tempdir().unwrap();
        let _db = alter_ordner(
            ordner.path(),
            r#"{"source_file_id": "v1", "mute_original": true,
                "timeline": [{"id": "a", "src_start": 1.5, "src_end": 4, "mode": "copy"}, {"id": "b", "src_start": 9, "src_end": 8}],
                "audio_track": [{"id": "m", "file_id": "m1", "src_start": 2, "src_end": 12, "timeline_start": 0.5,
                                 "gain_db": -6, "fade_in_s": 1, "fade_out_s": 2}],
                "output": {"codec": "h264", "resolution": "source", "crf": 18, "container": "mov", "audio_normalize": true}}"#,
        );
        let vorher = std::fs::read_dir(ordner.path().join("data/db")).unwrap().count();
        let liste = lesen(ordner.path()).unwrap();
        assert_eq!(liste.iter().map(|a| a.projekt.name.as_str()).collect::<Vec<_>>(), ["Urlaub", "Alt"]);
        let Altprojekt { projekt: p, hinweise, id } = &liste[0];
        assert_eq!(p.quellen[0].pfad, ordner.path().join("data/originals/ab12.mp4"));
        assert_eq!(p.quellen[0].anzeigename(), "See.mp4");
        assert_eq!((p.clips.len(), p.clips[0].von, p.clips[0].bis), (1, sek(1.5), sek(4.0)));
        assert_eq!((p.untertitel.len(), p.untertitel[0].text.as_str()), (1, "Moin"));
        let t = &p.tonspur[0];
        assert_eq!((t.von, t.bis, t.ab, t.lautstaerke), (sek(2.0), sek(12.0), sek(0.5), 50));
        assert_eq!((t.einblenden, t.ausblenden, t.anzeigename().as_str()), (sek(1.0), sek(2.0), "Lied.mp3"));
        let a = &p.ausgabe;
        assert!(p.videoton_aus && a.ton == Tonwahl::GleichLaut && a.video == Videoformat::WieQuelle);
        assert_eq!((a.behaelter, a.qualitaet, a.ton_datenrate), (Behaelter::Mov, Qualitaet::Hoch, 160));
        assert_eq!(hinweise, &["Ein Clip hatte keine gültigen Zeiten und fehlt.", "\"Lied.mp3\" ist nicht da."]);

        // Dieselbe Kennung beim zweiten Mal, und am alten Ordner hat sich nichts geändert.
        assert_eq!(lesen(&ordner.path().join("data")).unwrap()[0].id, *id);
        assert_eq!(lesen(&ordner.path().join("data/db/cuttoffl.db")).unwrap().len(), 2);
        assert_eq!(std::fs::read_dir(ordner.path().join("data/db")).unwrap().count(), vorher);
    }

    #[test]
    fn kaputter_schnitt_und_falscher_ordner() {
        let ordner = tempfile::tempdir().unwrap();
        assert!(matches!(lesen(ordner.path()), Err(Fehler::KeineAltenProjekte)));
        let _db = alter_ordner(ordner.path(), "kein json");
        let liste = lesen(ordner.path()).unwrap();
        assert!(liste[0].hinweise[0].contains("nicht lesen") && liste[0].projekt.quellen.len() == 1);
    }

    #[test]
    fn ausgabe_wird_uebersetzt() {
        let mut h = Vec::new();
        let v = Vorgaben { resolution: "1280x720".into(), bitrate: Some("8M".into()), ..Vorgaben::default() };
        let a = ausgabe(&v, Some("h264"), &mut h);
        assert_eq!((a.video, a.hoehe, a.qualitaet), (Videoformat::H264, Some(720), Qualitaet::Datenrate(8000)));
        let v = Vorgaben { codec: "source".into(), resolution: "1080p".into(), container: "mkv".into(), ..v };
        let a = ausgabe(&v, Some("hevc"), &mut h);
        assert_eq!((a.video, a.hoehe, a.behaelter), (Videoformat::Hevc, Some(1080), Behaelter::Mp4));
        assert_eq!(h.len(), 1);
        assert_eq!((kilobit("500k"), kilobit("1500000"), kilobit("0")), (Some(500), Some(1500), None));
    }
}
