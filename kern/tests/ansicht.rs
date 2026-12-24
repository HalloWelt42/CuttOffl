//! Vorschaubilder, Pegel und Vorschaukopien, nachgemessen an Prüfvideos mit Bildnummern und Knacken.

mod hilfe;

use cuttoffl_kern::ansicht::{
    einzelbild, pegel, spielt_der_mac, spielt_der_mac_ton, tonkopie, vorschaukopie, PEGEL_JE_SEKUNDE,
};
use cuttoffl_kern::quelle::Quelldatei;
use cuttoffl_kern::schnittliste::Projekt;
use cuttoffl_kern::sprache::erkennen;
use cuttoffl_kern::steuerung::Steuerung;
use cuttoffl_kern::tonspur::Tondatei;
use cuttoffl_kern::untertitel::Wort;
use cuttoffl_kern::zeit::Zeit;
use hilfe::{bildnummern, erzeugen, knacke, nur_ton, ordner, werkzeuge, Pruefvideo, HOEHE};
use std::path::Path;

const H264: &[&str] = &["-c:v", "libx264", "-g", "40", "-bf", "2", "-pix_fmt", "yuv420p"];
const VP9: &[&str] = &["-c:v", "libvpx-vp9", "-g", "40", "-b:v", "2M", "-cpu-used", "8", "-c:a", "libopus"];

fn lesen(pfad: &Path) -> Quelldatei {
    Quelldatei::lesen(&werkzeuge(), pfad, &Steuerung::default()).unwrap()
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
        let bild = einzelbild(&werkzeuge(), &quelle, Zeit(zeit), HOEHE as u32, &Steuerung::default()).unwrap();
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
    let werte = pegel(&werkzeuge(), &quelle.tonort().unwrap(), &Steuerung::default()).unwrap();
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
    vorschaukopie(&werkzeuge(), &quelle, &ziel, &Steuerung::default()).unwrap();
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
    let w = werkzeuge();
    let quellen = cuttoffl_kern::rendern::quellen_lesen(&w, &projekt, &Steuerung::default()).unwrap();
    let ziel = ordner.join("film.mp4");
    cuttoffl_kern::rendern::rendern(&w, &projekt, &quellen, &ziel, &hilfe::malen, &Steuerung::default()).unwrap();
    let (stellen, _) = knacke(&ziel);
    let soll = [0.0, 0.4, 0.8, 1.2, 2.4, 2.8, 3.2, 3.6];
    assert_eq!(stellen.len(), soll.len(), "{stellen:?}");
    assert!(stellen.iter().zip(soll).all(|(a, b)| (a - b).abs() < 0.006), "{stellen:?}");
}

#[test]
fn tonkopie_sitzt_auf_die_millisekunde() {
    let ordner = ordner("ansicht-tonkopie");
    let film = erzeugen(&ordner, &video("a.mp4", H264));
    let mp3 = nur_ton(&film, "a.mp3", &["-c:a", "libmp3lame"]);
    let ton = Tondatei::lesen(&werkzeuge(), &mp3, &Steuerung::default()).unwrap();
    assert!(!spielt_der_mac_ton(&ton));
    let kopie = ordner.join("kopie.m4a");
    tonkopie(&werkzeuge(), &ton, &kopie, &Steuerung::default()).unwrap();
    assert!(spielt_der_mac_ton(&Tondatei::lesen(&werkzeuge(), &kopie, &Steuerung::default()).unwrap()));
    let (soll, ist) = (knacke(&film).0, knacke(&kopie).0);
    assert_eq!(soll.len(), ist.len());
    assert!(soll.iter().zip(&ist).all(|(a, b)| (a - b).abs() < 0.001), "{soll:?} und {ist:?}");
}

#[test]
fn erkannte_woerter_stehen_an_ihrer_stelle_im_ton() {
    let ordner = ordner("ansicht-sprache");
    // 11 Minuten Rauschen mit Pausen: drei Abschnitte
    let ton = ordner.join("lang.wav");
    let laut = "aevalsrc='if(lt(mod(t,50),48),0.3*sin(880*PI*t),0)':d=660:s=16000";
    let mut befehl = std::process::Command::new(werkzeuge().ffmpeg);
    assert!(befehl.args(["-v", "error", "-y", "-f", "lavfi", "-i", laut]).arg(&ton).status().unwrap().success());
    let ton = Tondatei::lesen(&werkzeuge(), &ton, &Steuerung::default()).unwrap();
    let laengen = std::cell::RefCell::new(Vec::new());
    let erkenner = |wav: &[u8]| {
        laengen.borrow_mut().push((wav.len() - 44) as f64 / 32_000.0);
        Ok(vec![Wort { text: "Hallo.".into(), von: 1.0, bis: 2.0 }])
    };
    let zeilen = erkennen(&werkzeuge(), &ton.tonort(), ton.dauer, &erkenner, &Steuerung::default()).unwrap();
    let laengen = laengen.into_inner();
    assert_eq!(laengen.len(), 3);
    assert!((laengen.iter().sum::<f64>() - 660.0).abs() < 0.01);
    let ende = laengen[0] % 50.0;
    assert!((48.0..50.0).contains(&ende), "getrennt wird in der Pause, war bei {ende}");
    let beginne: Vec<f64> = zeilen.iter().map(|z| z.von.sekunden()).collect();
    let soll = [1.0, 1.0 + laengen[0], 1.0 + laengen[0] + laengen[1]];
    assert!(beginne.iter().zip(soll).all(|(a, b)| (a - b).abs() < 0.001), "{beginne:?} statt {soll:?}");
}
