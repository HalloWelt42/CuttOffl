//! Vorschaubilder, Pegel und Vorschaukopien, nachgemessen an Prüfvideos mit Bildnummern und Knacken.

mod hilfe;

use cuttoffl_kern::ansicht::{einzelbild, pegel, spielt_der_mac, vorschaukopie, PEGEL_JE_SEKUNDE};
use cuttoffl_kern::programm::Werkzeuge;
use cuttoffl_kern::quelle::Quelldatei;
use cuttoffl_kern::schnittliste::Projekt;
use cuttoffl_kern::steuerung::Steuerung;
use cuttoffl_kern::zeit::Zeit;
use hilfe::{bildnummern, erzeugen, knacke, ordner, Pruefvideo, HOEHE};
use std::path::Path;

const H264: &[&str] = &["-c:v", "libx264", "-g", "40", "-bf", "2", "-pix_fmt", "yuv420p"];
const VP9: &[&str] = &["-c:v", "libvpx-vp9", "-g", "40", "-b:v", "2M", "-cpu-used", "8", "-c:a", "libopus"];

fn lesen(pfad: &Path) -> Quelldatei {
    Quelldatei::lesen(&Werkzeuge::installierte(), pfad, &Steuerung::default()).unwrap()
}

fn video(name: &'static str, video: &'static [&'static str]) -> Pruefvideo {
    Pruefvideo { name, bilder: 100, bildrate: (25, 1), video, ton: true }
}

#[test]
fn vorschaubild_zeigt_das_bild_zur_zeit() {
    let ordner = ordner("ansicht-bild");
    let quelle = lesen(&erzeugen(&ordner, &video("a.mp4", H264)));
    for (zeit, nummer) in [
        (0, 0),
        (39_999, 0),
        (40_000, 1),
        (1_500_000, 37),
        (1_600_000, 40),
        (3_200_000, 80),
        (3_960_000, 99),
        (99_000_000, 99),
    ] {
        let bild =
            einzelbild(&Werkzeuge::installierte(), &quelle, Zeit(zeit), HOEHE as u32, &Steuerung::default()).unwrap();
        let datei = ordner.join(format!("{zeit}.jpg"));
        std::fs::write(&datei, bild).unwrap();
        assert_eq!(bildnummern(&datei), [nummer], "bei {zeit}");
    }
}

#[test]
fn schnell_lesbar_bleibt_im_spielraum() {
    let quelle = lesen(&erzeugen(&ordner("ansicht-schnell"), &video("a.mp4", H264)));
    let sekunde = Zeit(1_000_000);
    // Schlüsselbilder bei 0, 1,6 und 3,2 s
    assert_eq!(quelle.schnell_lesbar(Zeit(2_000_000), sekunde), Zeit(1_600_000));
    assert_eq!(quelle.schnell_lesbar(Zeit(3_100_000), sekunde), Zeit(3_100_000));
    assert_eq!(quelle.schnell_lesbar(Zeit(1_600_000), sekunde), Zeit(1_600_000));
}

#[test]
fn pegel_knackt_an_der_richtigen_stelle() {
    let ordner = ordner("ansicht-pegel");
    let quelle = lesen(&erzeugen(&ordner, &video("a.mp4", H264)));
    let werte = pegel(&Werkzeuge::installierte(), &quelle, &Steuerung::default()).unwrap();
    assert!(werte.len().abs_diff(4 * PEGEL_JE_SEKUNDE) <= 2, "{}", werte.len());
    // Alle zehn Bilder ein Knacken, also alle 0,4 s
    let laut: Vec<usize> = (0..werte.len()).filter(|i| werte[*i] > 80).collect();
    assert!(laut.iter().all(|i| i % 20 <= 1 || i % 20 == 19), "{laut:?}");
    assert!(laut.len() >= 10);
}

fn kopie_pruefen(name: &str, art: Pruefvideo) {
    let ordner = ordner(name);
    let quelle = lesen(&erzeugen(&ordner, &art));
    assert!(!spielt_der_mac(&quelle));
    let ziel = ordner.join("kopie.mov");
    vorschaukopie(&Werkzeuge::installierte(), &quelle, &ziel, &Steuerung::default()).unwrap();
    let kopie = lesen(&ziel);
    assert!(spielt_der_mac(&kopie));
    assert_eq!(bildnummern(&ziel), (0..100).collect::<Vec<_>>());
    for bild in 0..100 {
        let abstand = (kopie.beginn(bild) - quelle.beginn(bild)).0.abs();
        assert!(abstand <= 1_000, "Bild {bild} liegt {abstand} Mikrosekunden daneben");
    }
    let (stellen, _) = knacke(&ziel);
    assert!(stellen.iter().enumerate().all(|(i, t)| (t - i as f64 * 0.4).abs() < 0.03), "{stellen:?}");
    #[cfg(target_os = "macos")]
    assert_eq!(hilfe::mit_bordmitteln(&ziel).len(), 100);
}

#[test]
fn mkv_wird_nur_umgepackt() {
    kopie_pruefen("ansicht-mkv", video("a.mkv", H264));
}

#[test]
fn webm_wird_gerechnet() {
    kopie_pruefen("ansicht-webm", video("a.webm", VP9));
}

#[test]
fn schnitte_rasten_auf_bilder_ein() {
    let ordner = ordner("ansicht-einrasten");
    let quelle = lesen(&erzeugen(&ordner, &video("a.mp4", H264)));
    let zeiten =
        [(-5, 0), (19_000, 0), (21_000, 40_000), (40_000, 40_000), (3_990_000, 4_000_000), (9_000_000, 4_000_000)];
    for (zeit, soll) in zeiten {
        assert_eq!(quelle.einrasten(Zeit(zeit)), Zeit(soll), "bei {zeit}");
    }
}

#[test]
fn lautstaerke_je_clip_verschiebt_nichts() {
    let ordner = ordner("ansicht-laut");
    let pfad = erzeugen(&ordner, &video("a.mp4", H264));
    let mut projekt = Projekt::default();
    let q = projekt.quelle_aufnehmen(&pfad);
    projekt.anhaengen(q, Zeit(0), Zeit(1_600_000)).unwrap();
    let stumm = projekt.anhaengen(q, Zeit(1_600_000), Zeit(2_400_000)).unwrap();
    let laut = projekt.anhaengen(q, Zeit(2_400_000), Zeit(4_000_000)).unwrap();
    projekt.lautstaerke(stumm, 0).unwrap();
    projekt.lautstaerke(laut, 200).unwrap();
    let w = Werkzeuge::installierte();
    let quellen = cuttoffl_kern::rendern::quellen_lesen(&w, &projekt, &Steuerung::default()).unwrap();
    let ziel = ordner.join("film.mp4");
    cuttoffl_kern::rendern::rendern(&w, &projekt, &quellen, &ziel, &Steuerung::default()).unwrap();
    let (stellen, _) = knacke(&ziel);
    let soll = [0.0, 0.4, 0.8, 1.2, 2.4, 2.8, 3.2, 3.6];
    assert_eq!(stellen.len(), soll.len(), "{stellen:?}");
    assert!(stellen.iter().zip(soll).all(|(a, b)| (a - b).abs() < 0.006), "{stellen:?}");
}
