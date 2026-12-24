//! Die Menüleiste. Die Hülle kennt nur Namen und Kürzel; was ein Punkt tut und ob er gerade geht, weiß die Oberfläche
//! (oberflaeche/src/lib/tun.svelte.ts). Sie bekommt die Kennung als Ereignis `menue`.

use std::collections::HashMap;
use std::sync::Mutex;
use tauri::menu::{AboutMetadataBuilder, CheckMenuItemBuilder, Menu, MenuItemBuilder, MenuItemKind, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Manager, Wry};

/// Beenden wirkt auch, wenn die Oberfläche nicht antwortet.
const BEENDEN: &str = "beenden";

enum Teil {
    Punkt(&'static str, &'static str, Option<&'static str>),
    Haken(&'static str, &'static str),
    Strich,
}
use Teil::{Haken, Punkt, Strich};

const ABLAGE: &[Teil] = &[
    Punkt("projekt_neu", "Neues Projekt", Some("Cmd+N")),
    Punkt("oeffnen", "Öffnen ...", Some("Cmd+O")),
    Punkt("video_dazu", "Video hinzufügen ...", Some("Cmd+I")),
    Punkt("musik_dazu", "Musik hinzufügen ...", Some("Shift+Cmd+I")),
    Punkt("untertitel_laden", "Untertitel laden ...", None),
    Strich,
    Punkt("export", "Exportieren ...", Some("Cmd+E")),
    Strich,
    Punkt("altprojekte", "Frühere Projekte übernehmen ...", None),
];

const SCHNITT: &[Teil] = &[
    Punkt("spielen", "Abspielen & Pause", None),
    Punkt("teilen", "Am Abspielkopf teilen", Some("Cmd+B")),
    Punkt("entfernen", "Entfernen", None),
    Strich,
    Punkt("untertitel_neu", "Untertitel einfügen", Some("Cmd+T")),
    Haken("videoton", "Ton der Videos"),
    Strich,
    Punkt("schnitt_zurueck", "Zum vorigen Schnitt", None),
    Punkt("schnitt_vor", "Zum nächsten Schnitt", None),
];

const DARSTELLUNG: &[Teil] = &[
    Haken("thema_dunkel", "Dunkel"),
    Haken("thema_hell", "Hell"),
    Haken("thema_system", "Wie das System"),
    Strich,
    Punkt("schrift_groesser", "Schrift größer", Some("Alt+Cmd+Plus")),
    Punkt("schrift_kleiner", "Schrift kleiner", Some("Alt+Cmd+-")),
    Strich,
    Punkt("zoom_rein", "Schnitt größer zeigen", Some("Cmd+Plus")),
    Punkt("zoom_raus", "Schnitt kleiner zeigen", Some("Cmd+-")),
    Punkt("zoom_alles", "Alles zeigen", Some("Cmd+0")),
    Strich,
    Haken("schmal", "Seitenleiste schmal"),
    Punkt("vollbild", "Bild als Vollbild", Some("Ctrl+Cmd+F")),
];

/// Die gebauten Punkte nach ihrer Kennung.
#[derive(Default)]
pub struct Leiste(Mutex<HashMap<String, MenuItemKind<Wry>>>);

type Bau<'a> = SubmenuBuilder<'a, Wry, AppHandle>;

fn anfuegen<'a>(
    app: &AppHandle,
    punkte: &mut HashMap<String, MenuItemKind<Wry>>,
    mut menue: Bau<'a>,
    teile: &[Teil],
) -> tauri::Result<Bau<'a>> {
    for teil in teile {
        let (id, punkt) = match teil {
            Strich => {
                menue = menue.separator();
                continue;
            }
            Punkt(id, text, kuerzel) => {
                let mut punkt = MenuItemBuilder::with_id(*id, text.replace('&', "&&"));
                if let Some(kuerzel) = kuerzel {
                    punkt = punkt.accelerator(kuerzel);
                }
                (*id, MenuItemKind::MenuItem(punkt.build(app)?))
            }
            Haken(id, text) => (*id, MenuItemKind::Check(CheckMenuItemBuilder::with_id(*id, *text).build(app)?)),
        };
        menue = match &punkt {
            MenuItemKind::Check(p) => menue.item(p),
            MenuItemKind::MenuItem(p) => menue.item(p),
            _ => menue,
        };
        punkte.insert(id.to_owned(), punkt);
    }
    Ok(menue)
}

pub fn einrichten(app: &AppHandle) -> tauri::Result<()> {
    let mut punkte = HashMap::new();
    let mut fuellen = |menue, teile: &[Teil]| anfuegen(app, &mut punkte, menue, teile);
    let ueber = AboutMetadataBuilder::new()
        .version(Some(app.package_info().version.to_string()))
        .copyright(Some("© 2026 HalloWelt42"))
        .build();
    let programm = SubmenuBuilder::new(app, "CuttOffl").about_with_text("Über CuttOffl", Some(ueber)).separator();
    let programm = fuellen(programm, &[Punkt("einstellungen", "Einstellungen ...", Some("Cmd+,")), Strich])?
        .hide_with_text("CuttOffl ausblenden")
        .hide_others_with_text("Andere ausblenden")
        .show_all_with_text("Alle einblenden")
        .separator();
    let programm = fuellen(programm, &[Punkt(BEENDEN, "CuttOffl beenden", Some("Cmd+Q"))])?.build()?;
    let ablage = fuellen(SubmenuBuilder::new(app, "Ablage"), ABLAGE)?
        .separator()
        .close_window_with_text("Fenster schließen")
        .build()?;
    let widerrufen =
        [Punkt("zurueck", "Widerrufen", Some("Cmd+Z")), Punkt("vor", "Wiederholen", Some("Shift+Cmd+Z")), Strich];
    let bearbeiten = fuellen(SubmenuBuilder::new(app, "Bearbeiten"), &widerrufen)?
        .cut_with_text("Ausschneiden")
        .copy_with_text("Kopieren")
        .paste_with_text("Einsetzen")
        .select_all_with_text("Alles auswählen")
        .build()?;
    let schnitt = fuellen(SubmenuBuilder::new(app, "Schnitt"), SCHNITT)?.build()?;
    let darstellung = fuellen(SubmenuBuilder::new(app, "Darstellung"), DARSTELLUNG)?.build()?;
    let fenster = SubmenuBuilder::new(app, "Fenster")
        .minimize_with_text("Im Dock ablegen")
        .maximize_with_text("Zoomen")
        .build()?;
    let hilfe = fuellen(SubmenuBuilder::new(app, "Hilfe"), &[Punkt("hilfe", "CuttOffl Hilfe", Some("Cmd+Shift+/"))])?
        .build()?;
    let leiste = Menu::with_items(app, &[&programm, &ablage, &bearbeiten, &schnitt, &darstellung, &fenster, &hilfe])?;
    app.set_menu(leiste)?;
    fenster.set_as_windows_menu_for_nsapp()?;
    hilfe.set_as_help_menu_for_nsapp()?;
    app.manage(Leiste(Mutex::new(punkte)));
    Ok(())
}

pub fn gewaehlt(app: &AppHandle, kennung: &str) {
    if kennung == BEENDEN {
        crate::beenden(app);
    } else {
        let _ = app.emit("menue", kennung);
    }
}

/// Sperrt, was gerade nicht geht, und setzt die Haken.
#[tauri::command]
pub fn menue_stand(app: AppHandle, gesperrt: Vec<String>, haken: Vec<String>) -> Result<(), String> {
    let leiste = app.state::<Leiste>();
    let punkte = leiste.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for (kennung, punkt) in punkte.iter() {
        let frei = !gesperrt.contains(kennung);
        let gesetzt = match punkt {
            MenuItemKind::MenuItem(p) => p.set_enabled(frei),
            MenuItemKind::Check(p) => p.set_enabled(frei).and_then(|()| p.set_checked(haken.contains(kennung))),
            _ => Ok(()),
        };
        gesetzt.map_err(|f| f.to_string())?;
    }
    Ok(())
}
