//! Malt Untertitel für den Export, mit derselben Schrift und demselben Umbruch, wie sie in der Vorschau stehen
//! (`.untertitel` in oberflaeche/src/stile/stil.css).

use cuttoffl_kern::einbrennen::Textbild;
use cuttoffl_kern::fehler::{Ergebnis, Fehler};
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2::AllocAnyThread;
use objc2_app_kit::*;
use objc2_core_foundation::{CFArray, CFData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_text::CTFontManagerCreateFontDescriptorsFromData;
use objc2_foundation::{NSArray, NSAttributedString, NSAttributedStringKey, NSDictionary, NSString};

/// Barlow halbfett; was dem ersten Schnitt fehlt, steht im zweiten, alles Übrige kommt aus den Schriften des Mac.
const BARLOW: [&[u8]; 2] = [
    include_bytes!("../../../oberflaeche/node_modules/@fontsource/barlow/files/barlow-latin-600-normal.woff2"),
    include_bytes!("../../../oberflaeche/node_modules/@fontsource/barlow/files/barlow-latin-ext-600-normal.woff2"),
];
const ZEILENHOEHE: f64 = 1.2;
/// Zwei Schatten wie in der Vorschau: Versatz nach unten und Unschärfe, in Schriftgrößen
const SCHATTEN: [(f64, f64); 2] = [(0.0, 0.16), (0.04, 0.12)];

/// Weiß auf durchsichtig als PNG, der Text mittig am unteren Rand.
pub fn malen(bild: &Textbild) -> Ergebnis<Vec<u8>> {
    autoreleasepool(|_| gemalt(bild)).ok_or_else(|| Fehler::Schnitt("Die Untertitel lassen sich nicht malen.".into()))
}

fn gemalt(bild: &Textbild) -> Option<Vec<u8>> {
    // SAFETY: Ohne eigenen Speicher legt das Bild ihn selbst an; vier Kanäle zu acht Bit passen zum Farbraum.
    let flaeche = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), std::ptr::null_mut(), bild.breite as isize, bild.hoehe as isize, 8, 4, true,
            false, NSDeviceRGBColorSpace, 0, 0,
        )
    }?;
    if !bild.text.is_empty() {
        let umgebung = NSGraphicsContext::graphicsContextWithBitmapImageRep(&flaeche)?;
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&umgebung));
        schreiben(bild);
        NSGraphicsContext::restoreGraphicsState_class();
    }
    // SAFETY: Keine Angaben, also auch keine vom falschen Typ
    let png = unsafe { flaeche.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) };
    png.map(|p| p.to_vec())
}

fn schreiben(bild: &Textbild) {
    let breite = bild.breite as f64 * bild.textbreite;
    let art = NSStringDrawingOptions::UsesLineFragmentOrigin;
    for (versatz, unschaerfe) in SCHATTEN {
        let schatten = NSShadow::new();
        schatten.setShadowOffset(CGSize::new(0.0, -versatz * bild.schriftgroesse));
        schatten.setShadowBlurRadius(unschaerfe * bild.schriftgroesse);
        schatten.setShadowColor(Some(&NSColor::blackColor()));
        let text = gesetzt(bild, &schatten);
        let hoehe = text.boundingRectWithSize_options_context(CGSize::new(breite, 0.0), art, None).size.height.ceil();
        let links = (bild.breite as f64 - breite) / 2.0;
        let platz = CGRect::new(CGPoint::new(links, bild.rand_unten), CGSize::new(breite, hoehe));
        text.drawWithRect_options_context(platz, art, None);
    }
}

fn gesetzt(bild: &Textbild, schatten: &NSShadow) -> Retained<NSAttributedString> {
    let absatz = NSMutableParagraphStyle::new();
    absatz.setAlignment(NSTextAlignment::Center);
    absatz.setMinimumLineHeight(bild.schriftgroesse * ZEILENHOEHE);
    absatz.setMaximumLineHeight(bild.schriftgroesse * ZEILENHOEHE);
    let schrift = schrift(bild.schriftgroesse);
    // SAFETY: Zu jedem Schlüssel gehört der Typ, den AppKit dafür nennt.
    unsafe {
        let schluessel: [&NSAttributedStringKey; 4] =
            [NSFontAttributeName, NSForegroundColorAttributeName, NSParagraphStyleAttributeName, NSShadowAttributeName];
        let weiss = NSColor::whiteColor();
        let werte: [&AnyObject; 4] = [schrift.as_ref(), weiss.as_ref(), absatz.as_ref(), schatten.as_ref()];
        let angaben = NSDictionary::from_slices(&schluessel, &werte);
        NSAttributedString::initWithString_attributes(
            NSAttributedString::alloc(),
            &NSString::from_str(bild.text),
            Some(&angaben),
        )
    }
}

fn schrift(groesse: f64) -> Retained<NSFont> {
    let barlow = || {
        let [erste, zweite] = BARLOW.map(schnitt);
        let ersatz = NSArray::from_retained_slice(&[zweite?]);
        // SAFETY: Die Liste enthält Schriftbeschreibungen, wie der Schlüssel es verlangt.
        let beide = unsafe {
            let ersatz: &AnyObject = ersatz.as_ref();
            erste?
                .fontDescriptorByAddingAttributes(&NSDictionary::from_slices(&[NSFontCascadeListAttribute], &[ersatz]))
        };
        NSFont::fontWithDescriptor_size(&beide, groesse)
    };
    barlow().unwrap_or_else(|| NSFont::boldSystemFontOfSize(groesse))
}

fn schnitt(datei: &'static [u8]) -> Option<Retained<NSFontDescriptor>> {
    // SAFETY: Die Funktion liefert eine Liste von CTFontDescriptor; das ist dieselbe Klasse wie NSFontDescriptor.
    unsafe {
        let liste: CFRetained<CFArray> = CTFontManagerCreateFontDescriptorsFromData(&CFData::from_static_bytes(datei));
        let liste: &NSArray<NSFontDescriptor> = &*CFRetained::as_ptr(&liste).as_ptr().cast();
        liste.firstObject()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn textbild(text: &str) -> Textbild<'_> {
        Textbild { text, breite: 1280, hoehe: 360, schriftgroesse: 33.12, rand_unten: 43.2, textbreite: 0.84 }
    }

    /// Umriss des Weißen, von links oben: links, oben, rechts, unten
    fn umriss(png: &[u8]) -> Option<(isize, isize, isize, isize)> {
        let daten = objc2_foundation::NSData::with_bytes(png);
        let bild = NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), &daten).unwrap();
        let weiss = |x: isize, y: isize| {
            bild.colorAtX_y(x, y).is_some_and(|f| f.alphaComponent() > 0.9 && f.redComponent() > 0.9)
        };
        let punkte: Vec<_> = (0..bild.pixelsHigh())
            .flat_map(|y| (0..bild.pixelsWide()).map(move |x| (x, y)))
            .filter(|(x, y)| weiss(*x, *y))
            .collect();
        let (x, y) = (|| punkte.iter().map(|p| p.0), || punkte.iter().map(|p| p.1));
        Some((x().min()?, y().min()?, x().max()?, y().max()?))
    }

    #[test]
    fn text_steht_mittig_unten_in_barlow() {
        assert!(schrift(20.0).familyName().unwrap().to_string().starts_with("Barlow"));
        let (links, oben, rechts, unten) = umriss(&malen(&textbild("Grüße vom See")).unwrap()).unwrap();
        assert!((links + rechts - 1280).abs() <= 4, "mittig: {links} bis {rechts}");
        let grundlinie = 360.0 - 43.2;
        assert!((unten as f64) < grundlinie && unten as f64 > grundlinie - 12.0, "unten: {unten}");
        assert!(unten - oben < 40, "eine Zeile: {oben} bis {unten}");
    }

    #[test]
    fn langer_text_bricht_um_und_leerer_bleibt_leer() {
        let lang = "Das ist ein Satz, der auf keinen Fall in eine einzige Zeile passt, weil er dafür viel zu lang ist";
        let (links, oben, rechts, unten) = umriss(&malen(&textbild(lang)).unwrap()).unwrap();
        assert!(unten - oben > 55 && unten - oben < 85, "zwei Zeilen: {oben} bis {unten}");
        assert!(links >= 102 && rechts <= 1178, "in der Textbreite: {links} bis {rechts}");
        assert_eq!(umriss(&malen(&textbild("")).unwrap()), None);
    }
}
