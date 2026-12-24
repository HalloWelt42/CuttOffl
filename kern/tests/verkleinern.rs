//! Videos verkleinern: Zielgröße einhalten, Größe vorab schätzen, Mono und die Probe zum Vergleichen.

mod hilfe;

use cuttoffl_kern::fehler::Fehler;
use cuttoffl_kern::plan::Quellen;
use cuttoffl_kern::probe::{empfehlen, schaetzen, ueberschlagen, vorschau, Gedaechtnis, Umfeld};
use cuttoffl_kern::rendern::{quellen_lesen, rendern};
use cuttoffl_kern::schnittliste::{Projekt, Qualitaet, Videoformat};
use cuttoffl_kern::steuerung::Steuerung;
use cuttoffl_kern::zeit::Zeit;
use hilfe::{malen, werkzeuge, Pruefvideo, HOEHE};
use std::path::{Path, PathBuf};

/// Bewegtes Rauschen, damit die Dateigröße wirklich von der Güte abhängt
const RAUSCHEN: &[&str] = &[
    "-vf",
    "scale=640:360:flags=neighbor,noise=alls=14:allf=t",
    "-c:v",
    "libx264",
    "-preset",
    "veryfast",
    "-crf",
    "16",
    "-g",
    "50",
    "-pix_fmt",
    "yuv420p",
];
const KLAR: &[&str] = &["-c:v", "libx264", "-preset", "veryfast", "-g", "50", "-pix_fmt", "yuv420p"];

macro_rules! umfeld {
    ($quellen:expr) => {
        Umfeld {
            werkzeuge: &werkzeuge(),
            quellen: $quellen,
            gedaechtnis: &Gedaechtnis::default(),
            steuerung: &Steuerung::default(),
        }
    };
}

fn projekt(ordner: &Path, bilder: usize, art: &'static [&'static str]) -> (Projekt, Quellen) {
    let video = Pruefvideo { name: "quelle.mp4", bilder, bildrate: (25, 1), video: art, ton: true };
    let mut projekt = Projekt::default();
    let quelle = projekt.quelle_aufnehmen(hilfe::erzeugen(ordner, &video));
    projekt.anhaengen(quelle, Zeit::NULL, Zeit((bilder as i64) * 40_000)).unwrap();
    projekt.ausgabe.video = Videoformat::Hevc;
    let quellen = quellen_lesen(&werkzeuge(), &projekt, &Steuerung::default()).unwrap();
    (projekt, quellen)
}

fn exportieren(projekt: &Projekt, quellen: &Quellen, ziel: PathBuf) -> Result<u64, Fehler> {
    rendern(&werkzeuge(), projekt, quellen, &ziel, &malen, &Steuerung::default())?;
    Ok(std::fs::metadata(&ziel).unwrap().len())
}

#[test]
fn zielgroesse_wird_eingehalten_und_genutzt() {
    let ordner = hilfe::ordner("zielgroesse");
    let (mut projekt, quellen) = projekt(&ordner, 750, RAUSCHEN);
    for ziel in [2_000_000u64, 4_000_000] {
        projekt.ausgabe.qualitaet = Qualitaet::Groesse(ziel);
        let groesse = exportieren(&projekt, &quellen, ordner.join(format!("{ziel}.mp4"))).unwrap();
        assert!(groesse <= ziel && groesse as f64 > 0.8 * ziel as f64, "{groesse} statt {ziel}");
    }
}

#[test]
fn unmoegliche_zielgroesse_sagt_wie_klein_es_geht() {
    let ordner = hilfe::ordner("unmoeglich");
    let (mut projekt, quellen) = projekt(&ordner, 100, RAUSCHEN);
    projekt.ausgabe.qualitaet = Qualitaet::Groesse(20_000);
    let geschaetzt = schaetzen(umfeld!(&quellen), &projekt).unwrap();
    assert!(geschaetzt.zu_klein, "{geschaetzt:?}");
    let ziel = ordner.join("nie.mp4");
    let fehler = exportieren(&projekt, &quellen, ziel.clone()).unwrap_err();
    assert!(matches!(fehler, Fehler::ZielgroesseZuKlein(mindestens) if mindestens > 20_000), "{fehler}");
    assert!(!ziel.exists());
}

#[test]
fn schaetzung_trifft_die_fertige_datei() {
    let ordner = hilfe::ordner("schaetzung");
    let (mut projekt, quellen) = projekt(&ordner, 1000, RAUSCHEN);
    for (nummer, (guete, hoehe, bildrate)) in
        [(60.0, None, None), (40.0, Some(240), None), (50.0, None, Some(12.5))].into_iter().enumerate()
    {
        projekt.ausgabe.qualitaet = Qualitaet::Guete(guete);
        (projekt.ausgabe.hoehe, projekt.ausgabe.bildrate) = (hoehe, bildrate);
        let gedaechtnis = Gedaechtnis::default();
        let (werkzeuge, steuerung) = (werkzeuge(), Steuerung::default());
        let umfeld =
            Umfeld { werkzeuge: &werkzeuge, quellen: &quellen, gedaechtnis: &gedaechtnis, steuerung: &steuerung };
        let grob = ueberschlagen(umfeld, &projekt).unwrap();
        let geschaetzt = schaetzen(umfeld, &projekt).unwrap();
        assert!(!grob.gerechnet && geschaetzt.gerechnet);
        assert_eq!(ueberschlagen(umfeld, &projekt).unwrap(), geschaetzt, "Gerechnetes gilt ab dann");
        let geschaetzt = geschaetzt.groesse;
        let groesse = exportieren(&projekt, &quellen, ordner.join(format!("{nummer}.mp4"))).unwrap();
        let verhaeltnis = geschaetzt as f64 / groesse as f64;
        assert!((0.8..1.25).contains(&verhaeltnis), "{geschaetzt} geschätzt, {groesse} geworden");
    }
}

#[test]
fn empfehlung_wird_mit_der_groesse_kleiner() {
    let ordner = hilfe::ordner("empfehlung");
    let (projekt, quellen) = projekt(&ordner, 1000, RAUSCHEN);
    let waehlen = |groesse| empfehlen(umfeld!(&quellen), &projekt, groesse).unwrap();
    let (gross, klein) = (waehlen(60_000_000), waehlen(500_000));
    assert_eq!((gross.hoehe, gross.bildrate, gross.mono), (None, None, false));
    assert!(klein.hoehe.is_some() && klein.mono && klein.ton_datenrate < gross.ton_datenrate, "{klein:?}");
    assert_eq!(klein.qualitaet, Qualitaet::Groesse(500_000));
}

#[test]
fn mono_mischt_beide_seiten_ohne_lauter_zu_werden() {
    let ordner = hilfe::ordner("nach-mono");
    let (mut projekt, quellen) = projekt(&ordner, 100, KLAR);
    let laut = |datei: &Path| hilfe::spitzen(datei, 0.4, 0.4)[0];
    for datenrate in [96, 32] {
        projekt.ausgabe.mono = true;
        projekt.ausgabe.ton_datenrate = datenrate;
        let ziel = ordner.join(format!("{datenrate}.mp4"));
        exportieren(&projekt, &quellen, ziel.clone()).unwrap();
        assert_eq!(hilfe::eintrag(&ziel, "a:0", "stream=channels"), "1");
        let verhaeltnis = laut(&ziel) / laut(&ordner.join("quelle.mp4"));
        assert!((verhaeltnis - 1.0).abs() < 0.15, "{datenrate}: {verhaeltnis}");
    }
}

#[test]
fn probe_zeigt_dasselbe_bild_vorher_und_nachher() {
    let ordner = hilfe::ordner("probe");
    let (mut projekt, quellen) = projekt(&ordner, 250, KLAR);
    projekt.ausgabe.hoehe = Some(HOEHE as u32);
    projekt.ausgabe.bildrate = Some(12.5);
    projekt.ausgabe.qualitaet = Qualitaet::Guete(70.0);
    let quelle = projekt.quellen[0].id;
    projekt.clips.clear();
    projekt.anhaengen(quelle, Zeit(0), Zeit(2_000_000)).unwrap();
    projekt.anhaengen(quelle, Zeit(4_000_000), Zeit(9_000_000)).unwrap();
    // Bild 1,48 s, kurz nach dem Schnitt, letztes Bild
    for (n, (stelle, nummer)) in [(1_480_000, 36), (2_100_000, 102), (6_999_999, 224)].into_iter().enumerate() {
        let film = ordner.join(format!("probe-{n}.mp4"));
        let v = vorschau(&werkzeuge(), &projekt, &quellen, Zeit(stelle), &film, &malen, &Steuerung::default()).unwrap();
        let mut gesehen = Vec::new();
        for (name, bild) in [("vorher", &v.vorher), ("nachher", &v.nachher)] {
            let datei = ordner.join(format!("{n}-{name}.jpg"));
            std::fs::write(&datei, bild).unwrap();
            gesehen.extend(hilfe::bildnummern(&datei));
        }
        assert_eq!(gesehen[0], gesehen[1], "bei {stelle}");
        assert!(gesehen[0].abs_diff(nummer) <= 1, "bei {stelle}: Bild {} statt {nummer}", gesehen[0]);
        assert!(film.exists());
    }
}
