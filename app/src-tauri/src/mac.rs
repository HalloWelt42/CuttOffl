//! Die wenigen Stellen, die macOS direkt ansprechen, weil die Fensterbibliothek dafür nichts anbietet.

use objc2::runtime::AnyObject;
use objc2::{msg_send, MainThreadMarker};
use objc2_app_kit::{NSView, NSWorkspace};
use objc2_foundation::{NSArray, NSFileManager, NSNumber, NSString, NSURL};
use std::path::Path;
use tauri::WebviewWindow;

fn url(pfad: &Path) -> objc2::rc::Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&pfad.to_string_lossy()))
}

/// Macht die Oberfläche durchsichtig und reicht sie weiter, damit das Bild darunter Platz findet.
pub fn oberflaeche(fenster: &WebviewWindow, einrichten: impl FnOnce(&NSView) + Send + 'static) -> tauri::Result<()> {
    fenster.with_webview(move |ansicht| {
        debug_assert!(MainThreadMarker::new().is_some());
        let zeiger = ansicht.inner();
        // SAFETY: `inner` ist die lebende WKWebView, eine NSView, und wir sind im Hauptfaden. `drawsBackground` ist
        // die übliche Einstellung dafür; WebKit bietet sie nur über diesen Weg an.
        unsafe {
            let objekt = &*zeiger.cast::<AnyObject>();
            let aus = NSNumber::new_bool(false);
            let () = msg_send![objekt, setValue: &*aus, forKey: &*NSString::from_str("drawsBackground")];
            einrichten(&*zeiger.cast::<NSView>());
        }
    })
}

pub fn im_finder(pfad: &Path) {
    NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[url(pfad)]));
}

/// Öffnet eine Datei mit dem Programm, das der Nutzer dafür eingestellt hat.
pub fn oeffnen(pfad: &Path) {
    NSWorkspace::sharedWorkspace().openURL(&url(pfad));
}

pub fn in_den_papierkorb(pfad: &Path) -> Result<(), String> {
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url(pfad), None)
        .map_err(|f| f.localizedDescription().to_string())
}

/// Die Nummer des Fensters im System, für ein Bild davon.
#[cfg(feature = "pruefstand")]
pub fn nummer(fenster: &WebviewWindow) -> Option<isize> {
    let zeiger = fenster.ns_window().ok()?.cast::<objc2_app_kit::NSWindow>();
    MainThreadMarker::new()?;
    // SAFETY: Der Zeiger gehört dem lebenden Fenster, und wir sind im Hauptfaden
    Some(unsafe { &*zeiger }.windowNumber())
}

/// Die linke Maustaste an dieser Stelle der Seite, so wie macOS sie meldet. Der Zeiger des Nutzers bleibt, wo er ist.
#[cfg(feature = "pruefstand")]
pub fn maus(fenster: &WebviewWindow, griff: crate::pruefstand::Griff, x: f64, y: f64) {
    use crate::pruefstand::Griff;
    use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType, NSWindow};
    use objc2_foundation::NSPoint;

    let Ok(zeiger) = fenster.ns_window() else { return };
    // SAFETY: Der Zeiger gehört dem lebenden Fenster, und der Prüfstand ruft im Hauptfaden
    let fenster = unsafe { &*zeiger.cast::<NSWindow>() };
    let Some(inhalt) = fenster.contentView() else { return };
    let art = match griff {
        Griff::Druecken => NSEventType::LeftMouseDown,
        Griff::Ziehen => NSEventType::LeftMouseDragged,
        Griff::Loslassen => NSEventType::LeftMouseUp,
    };
    let stelle = NSPoint::new(x, inhalt.frame().size.height - y);
    let ereignis = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        art, stelle, NSEventModifierFlags::empty(), 0.0, fenster.windowNumber(), None, 0, 1, 1.0,
    );
    if let Some(ereignis) = ereignis {
        fenster.sendEvent(&ereignis);
    }
}
