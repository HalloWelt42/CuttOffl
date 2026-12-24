//! Mac-App von CuttOffl: ein Fenster mit der Oberfläche, darunter das Bild des System-Players, dahinter der Kern.
//!
//! - [`vertrag`]: was Hülle und Oberfläche austauschen
//! - [`befehle`], [`medien`], [`menue`]: Eingänge
//! - [`werkstatt`]: das offene Projekt, Hintergrundarbeit und Export
//! - [`offen`]: das Rechnen am offenen Projekt, ohne Fäden und Fenster
//! - [`vorschau`]: der System-Player
//! - [`ablage`], [`zwischenspeicher`]: Dateien der App

mod ablage;
mod befehle;
mod mac;
mod medien;
mod menue;
mod offen;
#[cfg(feature = "pruefstand")]
mod pruefstand;
mod vertrag;
mod vorschau;
mod werkstatt;
mod zwischenspeicher;

use ablage::Ablage;
use cuttoffl_kern::programm::Werkzeuge;
use std::path::PathBuf;
use tauri::{
    AppHandle, LogicalPosition, Manager, RunEvent, TitleBarStyle, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use vorschau::Vorschau;
use werkstatt::Werkstatt;
use zwischenspeicher::Zwischenspeicher;

pub const FENSTER: &str = "haupt";
/// Ein eigener Ordner für alles, was die App ablegt; für Prüfungen, damit echte Projekte unberührt bleiben
const DATEN: &str = "CUTTOFFL_DATEN";

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol(medien::SCHEMA, |app, anfrage, antwort| {
            let app = app.app_handle().clone();
            std::thread::spawn(move || {
                antwort.respond(medien::antworten(&app.state::<Werkstatt>(), anfrage.uri().path()));
            });
        })
        .invoke_handler(tauri::generate_handler![
            befehle::anfang,
            befehle::projekte,
            befehle::projekt_neu,
            befehle::projekt_oeffnen,
            befehle::projekt_umbenennen,
            befehle::projekt_entfernen,
            befehle::videos_waehlen,
            befehle::ordner_waehlen,
            befehle::videos_aufnehmen,
            befehle::video_zuordnen,
            befehle::video_entfernen,
            befehle::clip_einfuegen,
            befehle::clip_teilen,
            befehle::clip_trimmen,
            befehle::clip_bild,
            befehle::clip_verschieben,
            befehle::clip_entfernen,
            befehle::clip_lautstaerke,
            befehle::zuruecknehmen,
            befehle::wiederholen,
            befehle::ausgabe_setzen,
            befehle::springen,
            befehle::spielen,
            befehle::original,
            befehle::rahmen,
            befehle::exportieren,
            befehle::export_abbrechen,
            befehle::export_vergessen,
            befehle::im_finder,
            befehle::abspielen,
            befehle::einstellungen_setzen,
            befehle::speicher_groesse,
            befehle::speicher_leeren,
            menue::menue_stand,
        ])
        .on_menu_event(|app, ereignis| menue::gewaehlt(app, ereignis.id().as_ref()))
        .on_window_event(|fenster, ereignis| {
            if let WindowEvent::CloseRequested { api, .. } = ereignis {
                api.prevent_close();
                beenden(fenster.app_handle());
            }
        })
        .setup(|app| einrichten(app.handle()))
        .build(tauri::generate_context!())
        .expect("CuttOffl startet nicht")
        .run(geschehen);
}

fn einrichten(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let eigene = std::env::var_os(DATEN).map(PathBuf::from);
    let pfade = app.path();
    let (daten, speicher, filme) = match eigene {
        Some(ordner) => (ordner.join("daten"), ordner.join("speicher"), ordner.join("filme")),
        None => (pfade.app_data_dir()?, pfade.app_cache_dir()?.join("videos"), pfade.video_dir()?),
    };
    let werkzeuge = werkzeuge();
    let speicher = Zwischenspeicher::neu(speicher, werkzeuge.clone())?;
    let werkstatt = Werkstatt::neu(app.clone(), Ablage::neu(daten)?, speicher, werkzeuge, filme);
    app.manage(werkstatt.clone());
    menue::einrichten(app)?;
    let fenster = WebviewWindowBuilder::new(app, FENSTER, WebviewUrl::default())
        .title("CuttOffl")
        .inner_size(1440.0, 900.0)
        .min_inner_size(1080.0, 680.0)
        .title_bar_style(TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(LogicalPosition::new(16.0, 26.0))
        // Der Prüfstand klickt, ohne das Fenster nach vorn zu holen und den Nutzer zu stören.
        .accept_first_mouse(cfg!(feature = "pruefstand"))
        .build()?;
    mac::oberflaeche(&fenster, move |ansicht| {
        Vorschau::einrichten(ansicht, move |meldung| werkstatt.vom_player(meldung));
    })?;
    #[cfg(feature = "pruefstand")]
    pruefstand::starten(app);
    Ok(())
}

/// FFmpeg liegt neben dem Programm in der App. Beim Entwickeln gilt das installierte.
fn werkzeuge() -> Werkzeuge {
    let ordner = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf()));
    let orte = ordner.into_iter().chain(cfg!(debug_assertions).then(|| PathBuf::from("/opt/homebrew/bin")));
    orte.map(|o| Werkzeuge { ffmpeg: o.join("ffmpeg"), ffprobe: o.join("ffprobe") })
        .find(|w| w.ffmpeg.exists() && w.ffprobe.exists())
        .unwrap_or_else(Werkzeuge::installierte)
}

fn geschehen(app: &AppHandle, ereignis: RunEvent) {
    match ereignis {
        // Videos auf dem Symbol im Dock oder "Öffnen mit" im Finder
        RunEvent::Opened { urls } => {
            let pfade: Vec<PathBuf> = urls.iter().filter_map(|u| u.to_file_path().ok()).collect();
            // Beim Start kommt das vor dem Einrichten.
            let app = app.clone();
            std::thread::spawn(move || {
                while app.try_state::<Werkstatt>().is_none() {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                let werkstatt = app.state::<Werkstatt>();
                if let Err(f) = werkstatt.videos_aufnehmen(pfade) {
                    werkstatt.fehler(f);
                }
            });
        }
        RunEvent::Exit => app.state::<Werkstatt>().enden(),
        _ => {}
    }
}

/// Beendet die App. Läuft noch ein Export, entscheidet der Nutzer.
pub fn beenden(app: &AppHandle) {
    if !app.state::<Werkstatt>().exportiert_gerade() {
        return app.exit(0);
    }
    let handle = app.clone();
    app.dialog()
        .message("Beenden bricht den Export ab. Die halbe Datei wird gelöscht, deine Videos bleiben unberührt.")
        .title("Ein Export läuft noch")
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Export abbrechen und beenden".into(),
            "Weiter exportieren".into(),
        ))
        .show(move |ja| {
            if ja {
                handle.exit(0);
            }
        });
}
