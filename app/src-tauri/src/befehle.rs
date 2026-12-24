//! Was die Oberfläche aufrufen kann. Jeder Befehl gibt nur weiter; Antworten auf Änderungen kommen als Ereignis.

use crate::mac;
use crate::vertrag::{Anfang, Einstellungen, Projekteintrag, Rahmen, Sprung};
use crate::vorschau::Vorschau;
use crate::werkstatt::Werkstatt;
use cuttoffl_kern::fehler::{Ergebnis, Fehler};
use cuttoffl_kern::schnittliste::Ausgabe;
use cuttoffl_kern::zeit::Zeit;
use std::path::PathBuf;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use uuid::Uuid;

type W<'a> = State<'a, Werkstatt>;
type Antwort<T> = Result<T, String>;

/// Endungen, die der Auswahldialog anbietet. Beim Ziehen aus dem Finder entscheidet allein, ob FFmpeg die Datei liest.
const VIDEOS: &[&str] = &[
    "mp4", "m4v", "mov", "qt", "mkv", "webm", "avi", "mts", "m2ts", "ts", "mpg", "mpeg", "wmv", "flv", "3gp", "mxf",
    "ogv",
];

fn klartext<T>(ergebnis: Ergebnis<T>) -> Antwort<T> {
    ergebnis.map_err(|f| f.to_string())
}

#[tauri::command(async)]
pub fn anfang(w: W) -> Anfang {
    w.anfang()
}

#[tauri::command(async)]
pub fn projekte(w: W) -> Vec<Projekteintrag> {
    w.projekte()
}

#[tauri::command(async)]
pub fn projekt_neu(w: W, name: String) -> Uuid {
    w.projekt_neu(&name)
}

#[tauri::command(async)]
pub fn projekt_oeffnen(w: W, id: Uuid) -> Antwort<()> {
    klartext(w.projekt_oeffnen(id))
}

#[tauri::command(async)]
pub fn projekt_umbenennen(w: W, id: Uuid, name: String) -> Antwort<()> {
    klartext(w.projekt_umbenennen(id, &name))
}

#[tauri::command(async)]
pub fn projekt_entfernen(w: W, id: Uuid) -> Antwort<()> {
    klartext(w.projekt_entfernen(id))
}

#[tauri::command(async)]
pub fn videos_waehlen(app: AppHandle, mehrere: bool) -> Vec<PathBuf> {
    let dialog = app.dialog().file().add_filter("Videos", VIDEOS);
    let gewaehlt = if mehrere {
        dialog.blocking_pick_files().unwrap_or_default()
    } else {
        dialog.blocking_pick_file().into_iter().collect()
    };
    gewaehlt.into_iter().filter_map(|p| p.into_path().ok()).collect()
}

#[tauri::command(async)]
pub fn ordner_waehlen(app: AppHandle, ab: Option<PathBuf>) -> Option<PathBuf> {
    let dialog = app.dialog().file();
    let dialog = match ab {
        Some(ab) => dialog.set_directory(ab),
        None => dialog,
    };
    dialog.blocking_pick_folder()?.into_path().ok()
}

#[tauri::command(async)]
pub fn videos_aufnehmen(w: W, pfade: Vec<PathBuf>) -> Antwort<()> {
    klartext(w.videos_aufnehmen(pfade))
}

#[tauri::command(async)]
pub fn video_zuordnen(w: W, id: Uuid, pfad: PathBuf) -> Antwort<()> {
    klartext(w.video_zuordnen(id, pfad))
}

#[tauri::command(async)]
pub fn video_entfernen(w: W, id: Uuid) -> Antwort<()> {
    klartext(w.schneiden(|o| {
        o.verlauf.aendern(|p| {
            p.quelle_entfernen(id);
            Ok(())
        })
    }))
}

/// Setzt eine Stelle eines Videos hinter einen Clip, ohne Angabe ans Ende. Ohne Zeiten das ganze Video.
#[tauri::command(async)]
pub fn clip_einfuegen(w: W, video: Uuid, stelle: Option<(i64, i64)>, nach: Option<Uuid>) -> Antwort<Uuid> {
    klartext(w.schneiden(|o| {
        let quelle =
            o.quellen.get(&video).ok_or_else(|| Fehler::Schnitt("Das Video ist noch nicht gelesen.".into()))?;
        let (von, bis) = stelle.unwrap_or((0, i64::MAX / 2));
        let (von, bis) = (quelle.einrasten(Zeit(von)), quelle.einrasten(Zeit(bis)));
        let clips = &o.verlauf.projekt().clips;
        let platz = nach.and_then(|n| clips.iter().position(|c| c.id == n)).map_or(clips.len(), |p| p + 1);
        let id = o.verlauf.aendern(|p| p.einfuegen(platz, video, von, bis))?;
        if o.original.is_none() {
            let zeit = o.beginn(id).unwrap_or_default().0;
            o.springen(Sprung::Zu { zeit });
        }
        Ok(id)
    }))
}

/// Teilt den Clip unter dem Abspielkopf; der hintere Teil ist danach ein neuer Clip.
#[tauri::command(async)]
pub fn clip_teilen(w: W) -> Antwort<Uuid> {
    klartext(w.schneiden(|o| {
        let (clip, bei) = o.unter_dem_kopf().ok_or_else(|| Fehler::Schnitt("Hier liegt kein Clip.".into()))?;
        o.verlauf.aendern(|p| p.teilen(clip, bei))
    }))
}

/// Verschiebt Anfang oder Ende eines Clips um Zeit oder Bilder und zeigt das neue Randbild. Aufrufe mit demselben `zug`
/// lassen sich zusammen zurücknehmen.
#[tauri::command(async)]
pub fn clip_trimmen(w: W, id: Uuid, von: Option<i64>, bis: Option<i64>, zug: String) -> Antwort<()> {
    klartext(w.schneiden(|o| {
        let clip = o.clip(id).ok_or_else(|| Fehler::Schnitt("Diesen Clip gibt es nicht mehr.".into()))?.clone();
        let quelle =
            o.quellen.get(&clip.quelle).ok_or_else(|| Fehler::Schnitt("Das Video ist noch nicht gelesen.".into()))?;
        let (mut neu_von, mut neu_bis) = (clip.von, clip.bis);
        // Mindestens ein Bild bleibt immer stehen.
        if let Some(von) = von {
            let letztes = quelle.beginn(quelle.bild_bei(clip.bis - Zeit(1)));
            neu_von = quelle.einrasten(Zeit(von.max(0))).min(letztes);
        }
        if let Some(bis) = bis {
            let zweites = quelle.beginn(quelle.bild_bei(clip.von) + 1);
            neu_bis = quelle.einrasten(Zeit(bis)).max(zweites);
        }
        o.verlauf.ziehen(zug, |p| p.trimmen(id, neu_von, neu_bis))?;
        o.original = None;
        let ab = o.beginn(id).unwrap_or_default();
        let zeit = if von.is_some() { ab } else { ab + (neu_bis - neu_von) - Zeit(1) };
        o.springen(Sprung::Zu { zeit: zeit.0 });
        Ok(())
    }))
}

/// Ein Bild früher oder später am Anfang oder Ende eines Clips.
#[tauri::command(async)]
pub fn clip_bild(w: W, id: Uuid, anfang: bool, vor: bool) -> Antwort<()> {
    let ziel = w
        .mit_offenem(|o| {
            let clip = o.clip(id).ok_or_else(|| Fehler::Schnitt("Diesen Clip gibt es nicht mehr.".into()))?;
            let Some(q) = o.quellen.get(&clip.quelle) else { return Ok(None) };
            let rand = if anfang { clip.von } else { clip.bis };
            // Das Ende ist der Beginn des ersten Bildes, das nicht mehr dabei ist, am Schluss das Ende des Videos.
            let am_schluss = rand >= q.dauer();
            let bild = q.bild_bei(rand);
            Ok(Some(match (vor, am_schluss) {
                (true, true) => rand,
                (true, false) => q.beginn(bild + 1),
                (false, true) => q.beginn(bild),
                (false, false) => q.beginn(bild.saturating_sub(1)),
            }))
        })
        .map_err(|f| f.to_string())?;
    let Some(ziel) = ziel.map(|z| z.0) else { return Ok(()) };
    let (von, bis) = if anfang { (Some(ziel), None) } else { (None, Some(ziel)) };
    clip_trimmen(w, id, von, bis, format!("bild {id} {anfang}"))
}

#[tauri::command(async)]
pub fn clip_verschieben(w: W, id: Uuid, platz: usize) -> Antwort<()> {
    klartext(w.schneiden(|o| {
        o.verlauf.aendern(|p| p.verschieben(id, platz))?;
        let zeit = o.beginn(id).unwrap_or_default().0;
        o.springen(Sprung::Zu { zeit });
        Ok(())
    }))
}

#[tauri::command(async)]
pub fn clip_entfernen(w: W, id: Uuid) -> Antwort<()> {
    klartext(w.schneiden(|o| {
        let zeit = o.beginn(id).unwrap_or_default().0;
        o.verlauf.aendern(|p| p.entfernen(id))?;
        o.springen(Sprung::Zu { zeit });
        Ok(())
    }))
}

#[tauri::command(async)]
pub fn clip_lautstaerke(w: W, id: Uuid, prozent: u16, zug: String) -> Antwort<()> {
    klartext(w.nebenbei(|o| o.verlauf.ziehen(zug, |p| p.lautstaerke(id, prozent))))
}

#[tauri::command(async)]
pub fn zuruecknehmen(w: W) -> Antwort<()> {
    klartext(w.schneiden(|o| {
        o.verlauf.zurueck();
        Ok(())
    }))
}

#[tauri::command(async)]
pub fn wiederholen(w: W) -> Antwort<()> {
    klartext(w.schneiden(|o| {
        o.verlauf.vor();
        Ok(())
    }))
}

#[tauri::command(async)]
pub fn ausgabe_setzen(w: W, ausgabe: Ausgabe) -> Antwort<()> {
    klartext(w.ausgabe_setzen(ausgabe))
}

#[tauri::command(async)]
pub fn springen(w: W, sprung: Sprung) -> Antwort<()> {
    klartext(w.springen(sprung))
}

#[tauri::command(async)]
pub fn spielen(w: W, an: bool) -> Antwort<()> {
    klartext(w.spielen(an))
}

#[tauri::command(async)]
pub fn original(w: W, video: Option<Uuid>) -> Antwort<()> {
    klartext(w.original(video))
}

#[tauri::command(async)]
pub fn rahmen(rahmen: Rahmen) {
    Vorschau.rahmen(rahmen);
}

#[tauri::command(async)]
pub fn exportieren(w: W, name: String, ordner: Option<PathBuf>) -> Antwort<()> {
    klartext(w.exportieren(&name, ordner))
}

#[tauri::command(async)]
pub fn export_abbrechen(w: W, id: Uuid) {
    w.export_abbrechen(id);
}

#[tauri::command(async)]
pub fn export_vergessen(w: W, id: Uuid) -> Antwort<()> {
    klartext(w.export_vergessen(id))
}

#[tauri::command]
pub fn im_finder(pfad: PathBuf) -> Antwort<()> {
    if !pfad.exists() {
        return Err(Fehler::DateiFehlt(pfad).to_string());
    }
    mac::im_finder(&pfad);
    Ok(())
}

#[tauri::command]
pub fn abspielen(pfad: PathBuf) -> Antwort<()> {
    if !pfad.exists() {
        return Err(Fehler::DateiFehlt(pfad).to_string());
    }
    mac::oeffnen(&pfad);
    Ok(())
}

#[tauri::command(async)]
pub fn einstellungen_setzen(w: W, werte: Einstellungen) -> Antwort<()> {
    klartext(w.einstellungen_setzen(werte))
}

#[tauri::command(async)]
pub fn speicher_groesse(w: W) -> u64 {
    w.speicher().groesse()
}

#[tauri::command(async)]
pub fn speicher_leeren(w: W) -> Antwort<()> {
    klartext(w.speicher_leeren())
}
