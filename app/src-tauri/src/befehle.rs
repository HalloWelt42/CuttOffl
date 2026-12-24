//! Was die Oberfläche aufrufen kann. Jeder Befehl gibt nur weiter; Antworten auf Änderungen kommen als Ereignis.

use crate::mac;
use crate::untertitel::ENDUNGEN;
use crate::vertrag::{
    Altprojektstand, Anfang, Einstellungen, Erkennungsdienst, Probe, Projekteintrag, Rahmen, Sprung, Tonwerte,
};
use crate::vorschau::Vorschau;
use crate::werkstatt::{Werkstatt, MUSIK};
use cuttoffl_kern::fehler::{Ergebnis, Fehler};
use cuttoffl_kern::probe::Schaetzung;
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

fn waehlen(app: &AppHandle, art: &str, endungen: &[&str], mehrere: bool) -> Vec<PathBuf> {
    #[cfg(feature = "pruefstand")]
    if let Some(pfade) = crate::pruefstand::gewaehlt() {
        return pfade;
    }
    let dialog = app.dialog().file().add_filter(art, endungen);
    let gewaehlt = if mehrere {
        dialog.blocking_pick_files().unwrap_or_default()
    } else {
        dialog.blocking_pick_file().into_iter().collect()
    };
    gewaehlt.into_iter().filter_map(|p| p.into_path().ok()).collect()
}

#[tauri::command(async)]
pub fn videos_waehlen(app: AppHandle, mehrere: bool) -> Vec<PathBuf> {
    waehlen(&app, "Videos", VIDEOS, mehrere)
}

/// Auch der Ton eines Videos taugt als Musik.
#[tauri::command(async)]
pub fn musik_waehlen(app: AppHandle, mehrere: bool) -> Vec<PathBuf> {
    waehlen(&app, "Musik", &[MUSIK, VIDEOS].concat(), mehrere)
}

#[tauri::command(async)]
pub fn untertitel_waehlen(app: AppHandle) -> Vec<PathBuf> {
    waehlen(&app, "Untertitel", ENDUNGEN, false)
}

#[tauri::command(async)]
pub fn ordner_waehlen(app: AppHandle, ab: Option<PathBuf>) -> Option<PathBuf> {
    #[cfg(feature = "pruefstand")]
    if let Some(pfade) = crate::pruefstand::gewaehlt() {
        return pfade.into_iter().next();
    }
    let dialog = app.dialog().file();
    let dialog = match ab {
        Some(ab) => dialog.set_directory(ab),
        None => dialog,
    };
    dialog.blocking_pick_folder()?.into_path().ok()
}

#[tauri::command(async)]
pub fn dateien_aufnehmen(w: W, pfade: Vec<PathBuf>) -> Antwort<()> {
    klartext(w.dateien_aufnehmen(pfade))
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
pub fn musik_aufnehmen(w: W, pfade: Vec<PathBuf>) -> Antwort<Vec<Uuid>> {
    klartext(w.musik_aufnehmen(pfade))
}

#[tauri::command(async)]
pub fn ton_aendern(w: W, id: Uuid, werte: Tonwerte, zug: String) -> Antwort<()> {
    klartext(w.ton_aendern(id, werte, zug))
}

/// Teilt ein Stück der Tonspur am Abspielkopf; der hintere Teil ist danach ein neues Stück.
#[tauri::command(async)]
pub fn ton_teilen(w: W, id: Uuid) -> Antwort<Uuid> {
    klartext(w.nebenbei(|o| {
        let bei = o.filmzeit();
        o.verlauf.aendern(|p| p.ton_teilen(id, bei))
    }))
}

#[tauri::command(async)]
pub fn ton_entfernen(w: W, id: Uuid) -> Antwort<()> {
    klartext(w.nebenbei(|o| o.verlauf.aendern(|p| p.ton_entfernen(id))))
}

#[tauri::command(async)]
pub fn ton_zuordnen(w: W, id: Uuid, pfad: PathBuf) -> Antwort<()> {
    klartext(w.ton_zuordnen(id, &pfad))
}

/// Schaltet den Ton aller Videos aus oder wieder an; die Tonspur bleibt zu hören.
#[tauri::command(async)]
pub fn videoton(w: W, an: bool) -> Antwort<()> {
    klartext(w.nebenbei(|o| {
        o.verlauf.aendern(|p| {
            p.videoton_aus = !an;
            Ok(())
        })
    }))
}

#[tauri::command(async)]
pub fn untertitel_laden(w: W, pfad: PathBuf, video: Option<Uuid>) -> Antwort<()> {
    klartext(w.untertitel_laden(&pfad, video))
}

#[tauri::command(async)]
pub fn untertitel_neu(w: W) -> Antwort<Uuid> {
    klartext(w.untertitel_neu())
}

#[tauri::command(async)]
pub fn untertitel_text(w: W, id: Uuid, text: String) -> Antwort<()> {
    klartext(w.untertitel_text(id, &text))
}

#[tauri::command(async)]
pub fn untertitel_zeiten(w: W, id: Uuid, von: Option<i64>, bis: Option<i64>, zug: String) -> Antwort<()> {
    klartext(w.untertitel_zeiten(id, von, bis, zug))
}

#[tauri::command(async)]
pub fn untertitel_entfernen(w: W, id: Uuid) -> Antwort<()> {
    klartext(w.untertitel_entfernen(id))
}

#[tauri::command(async)]
pub fn untertitel_erkennen(w: W, video: Uuid) -> Antwort<()> {
    klartext(w.erkennen(video))
}

#[tauri::command(async)]
pub fn erkennung_abbrechen(w: W, id: Uuid) {
    w.erkennung_abbrechen(id);
}

#[tauri::command(async)]
pub fn erkennungsdienst(w: W) -> Option<Erkennungsdienst> {
    w.0.leitstelle.stand()
}

#[tauri::command(async)]
pub fn erkennungsmodell(w: W, modell: String) -> Antwort<()> {
    klartext(w.0.leitstelle.modell_setzen(modell))
}

#[tauri::command(async)]
pub fn altprojekte(w: W, ordner: PathBuf) -> Antwort<Vec<Altprojektstand>> {
    klartext(w.altprojekte(&ordner))
}

#[tauri::command(async)]
pub fn altprojekte_uebernehmen(w: W, ordner: PathBuf, auswahl: Vec<Uuid>) -> Antwort<()> {
    klartext(w.altprojekte_uebernehmen(&ordner, &auswahl))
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

/// Nichts, wenn inzwischen eine neuere Anfrage kam
fn neueste<T>(ergebnis: Ergebnis<T>) -> Antwort<Option<T>> {
    match ergebnis {
        Err(Fehler::Abgebrochen) => Ok(None),
        andere => klartext(andere).map(Some),
    }
}

#[tauri::command(async)]
pub fn export_ueberschlagen(w: W, ausgaben: Vec<Ausgabe>) -> Antwort<Option<Vec<Schaetzung>>> {
    neueste(w.export_ueberschlagen(ausgaben))
}

#[tauri::command(async)]
pub fn export_empfehlen(w: W, groesse: u64) -> Antwort<Option<Ausgabe>> {
    neueste(w.export_empfehlen(groesse))
}

#[tauri::command(async)]
pub fn export_probe(w: W, stelle: i64) -> Antwort<Option<Probe>> {
    neueste(w.export_probe(Zeit(stelle)))
}

#[tauri::command(async)]
pub fn export_probe_abbrechen(w: W) {
    w.export_probe_abbrechen();
}

#[tauri::command(async)]
pub fn export_vorab_ende(w: W) {
    w.export_vorab_ende();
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
