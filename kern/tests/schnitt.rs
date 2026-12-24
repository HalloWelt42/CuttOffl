//! Rendert echte Videos und misst das Ergebnis: jedes Bild, seine Zeit und den Ton.

mod hilfe;

use cuttoffl_kern::fehler::Fehler;
use cuttoffl_kern::plan::{planen, Plan};
use cuttoffl_kern::programm::Werkzeuge;
use cuttoffl_kern::quelle::Quelldatei;
use cuttoffl_kern::rendern::{quellen_lesen, rendern};
use cuttoffl_kern::schnittliste::{Behaelter, Projekt, Qualitaet, Videoformat};
use cuttoffl_kern::steuerung::Steuerung;
use cuttoffl_kern::zeit::Zeit;
use hilfe::{werkzeuge, Pruefvideo, KNACK_ALLE};
use std::ops::Range;
use std::path::{Path, PathBuf};

const H264: &[&str] = &["-c:v", "libx264", "-preset", "veryfast", "-g", "50", "-pix_fmt", "yuv420p"];
const H264_VOLL: &[&str] =
    &["-vf", "scale=out_range=pc", "-c:v", "libx264", "-preset", "veryfast", "-g", "50", "-pix_fmt", "yuvj420p"];
const HEVC: &[&str] = &[
    "-c:v",
    "libx265",
    "-preset",
    "veryfast",
    "-x265-params",
    "log-level=error:keyint=50:open-gop=0",
    "-tag:v",
    "hvc1",
];
const HEVC_OFFEN: &[&str] = &[
    "-c:v",
    "libx265",
    "-preset",
    "veryfast",
    "-x265-params",
    "log-level=error:keyint=50:min-keyint=50:scenecut=0:open-gop=1",
    "-tag:v",
    "hvc1",
];
const HEVC_10: &[&str] = &[
    "-c:v",
    "libx265",
    "-preset",
    "veryfast",
    "-x265-params",
    "log-level=error:keyint=50:open-gop=0",
    "-pix_fmt",
    "yuv420p10le",
    "-tag:v",
    "hvc1",
    "-vf",
    "setparams=color_primaries=bt2020:color_trc=arib-std-b67:colorspace=bt2020nc",
];

fn video(name: &'static str, art: &'static [&'static str]) -> Pruefvideo {
    Pruefvideo { name, bilder: 300, bildrate: (25, 1), video: art, ton: true }
}

/// Baut ein Projekt aus Bildbereichen, rendert es und prüft das Ergebnis gegen die Quellen.
struct Versuch {
    projekt: Projekt,
    soll: Vec<(usize, f64)>,
    dauer: f64,
    genau: f64,
}

impl Versuch {
    fn neu() -> Versuch {
        Versuch { projekt: Projekt::default(), soll: Vec::new(), dauer: 0.0, genau: 0.00002 }
    }

    /// Hängt die Bilder `bilder` der Quelle an.
    fn clip(mut self, pfad: &Path, bilder: Range<usize>) -> Versuch {
        let datei = lesen(pfad);
        let (von, bis) = (datei.beginn(bilder.start), datei.beginn(bilder.end));
        let quelle = self.projekt.quelle_aufnehmen(pfad);
        self.projekt.anhaengen(quelle, von, bis).unwrap();
        self.soll.extend(bilder.map(|b| (b, self.dauer + (datei.beginn(b) - von).sekunden())));
        self.dauer += (bis - von).sekunden();
        self
    }

    fn rendern(&self, ziel: &Path) -> Plan {
        let (werkzeuge, steuerung) = (werkzeuge(), Steuerung::default());
        let quellen = quellen_lesen(&werkzeuge, &self.projekt, &steuerung).unwrap();
        let plan = planen(&self.projekt, &quellen).unwrap();
        rendern(&werkzeuge, &self.projekt, &quellen, ziel, &steuerung).unwrap();
        self.bild_pruefen(ziel);
        plan
    }

    fn bild_pruefen(&self, ziel: &Path) {
        let nummern: Vec<usize> = self.soll.iter().map(|(n, _)| *n).collect();
        assert_eq!(hilfe::bildnummern(ziel), nummern, "Bilder in {}", ziel.display());
        self.zeiten_pruefen(&hilfe::bildzeiten(ziel));
        #[cfg(target_os = "macos")]
        {
            let gelesen = hilfe::mit_bordmitteln(ziel);
            assert_eq!(gelesen.iter().map(|(n, _)| *n).collect::<Vec<_>>(), nummern, "mit Bordmitteln gelesen");
            self.zeiten_pruefen(&gelesen.iter().map(|(_, t)| *t).collect::<Vec<_>>());
        }
        let dauer: f64 = hilfe::eintrag(ziel, "v:0", "stream=duration").parse().unwrap();
        assert!((dauer - self.dauer).abs() <= 2.0 * self.genau, "Dauer {dauer} statt {}", self.dauer);
    }

    fn zeiten_pruefen(&self, zeiten: &[f64]) {
        for ((nummer, soll), ist) in self.soll.iter().zip(zeiten) {
            assert!((soll - ist).abs() <= self.genau, "Bild {nummer} kommt bei {ist} statt {soll}");
        }
    }

    fn ton_pruefen(&self, ziel: &Path) {
        let soll: Vec<f64> = self.soll.iter().filter(|(n, _)| n % KNACK_ALLE == 0).map(|(_, t)| *t).collect();
        let (ist, laenge) = hilfe::knacke(ziel);
        assert_eq!(ist.len(), soll.len(), "Zahl der Knacke, soll {soll:?}, ist {ist:?}");
        for (s, i) in soll.iter().zip(&ist) {
            assert!((s - i).abs() < 0.002, "Ton kommt bei {i} statt {s}");
        }
        laenge_pruefen(ziel, laenge, self.dauer);
    }
}

/// Die Datei nennt die genaue Länge, und der Mac spielt genau sie. FFmpeg liest darüber hinaus die angefangenen AAC-Blöcke
/// zu Ende. Der Kodierer des Mac braucht nach dem letzten Ton bis zu zwei.
fn laenge_pruefen(ziel: &Path, gelesen: f64, soll: f64) {
    let genannt: f64 = hilfe::eintrag(ziel, "a:0", "stream=duration").parse().unwrap();
    assert!((genannt - soll).abs() < 0.001, "Ton dauert {genannt} statt {soll}");
    let ueberhang = gelesen - soll;
    assert!((-0.001..2048.0 / hilfe::RATE as f64).contains(&ueberhang), "Ton ist {gelesen} statt {soll} lang");
}

fn lesen(pfad: &Path) -> Quelldatei {
    Quelldatei::lesen(&werkzeuge(), pfad, &Steuerung::default()).unwrap()
}

/// Schnitte in der Bildgruppe, genau auf Schlüsselbildern, sehr kurz und bis zum letzten Bild.
fn gemischt(quelle: &Path) -> Versuch {
    Versuch::neu()
        .clip(quelle, 73..227)
        .clip(quelle, 50..100)
        .clip(quelle, 10..11)
        .clip(quelle, 131..149)
        .clip(quelle, 240..300)
}

fn durchspielen(name: &str, art: &'static [&'static str], endung: &'static str) {
    let ordner = hilfe::ordner(name);
    let quelle = hilfe::erzeugen(&ordner, &video(endung, art));
    let versuch = gemischt(&quelle);
    let ziel = ordner.join("fertig.mp4");
    let plan = versuch.rendern(&ziel);
    versuch.ton_pruefen(&ziel);
    assert_eq!(plan.grund, None);
    assert!(plan.kopierte_bilder() >= 200, "nur {} von {} Bildern kopiert", plan.kopierte_bilder(), plan.bilder());
}

#[test]
fn h264_aus_mp4() {
    durchspielen("h264_mp4", H264, "quelle.mp4");
}

#[test]
fn bildschirmaufnahme_behaelt_vollen_farbbereich() {
    durchspielen("voll", H264_VOLL, "quelle.mp4");
    let ziel = Path::new(env!("CARGO_TARGET_TMPDIR")).join("voll/fertig.mp4");
    assert_eq!(hilfe::eintrag(&ziel, "v:0", "stream=pix_fmt,color_range"), "yuvj420p,pc");
}

/// Ein FFmpeg, das bei bestimmten Angaben scheitert, wie es Videoeinheit und seltsame Dateien in echt tun.
#[test]
#[cfg(unix)]
fn scheitert_ein_weg_hilft_der_naechste() {
    use std::os::unix::fs::PermissionsExt;
    let ordner = hilfe::ordner("umweg");
    let quelle = hilfe::erzeugen(&ordner, &video("quelle.mp4", H264));
    let versuch = gemischt(&quelle);
    let stolpernd = ordner.join("ffmpeg");
    let echtes = werkzeuge().ffmpeg.display().to_string();
    for (name, woran) in [("einheit", "*' -hwaccel '*"), ("kopieren", "*' -c copy '*")] {
        let skript =
            format!("#!/bin/sh\ncase \" $* \" in {woran}) echo gewollt >&2; exit 1;; esac\nexec '{echtes}' \"$@\"\n");
        std::fs::write(&stolpernd, skript).unwrap();
        std::fs::set_permissions(&stolpernd, PermissionsExt::from_mode(0o755)).unwrap();
        let werkzeuge = Werkzeuge { ffmpeg: stolpernd.clone(), ..werkzeuge() };
        let ziel = ordner.join(format!("{name}.mp4"));
        let quellen = quellen_lesen(&werkzeuge, &versuch.projekt, &Steuerung::default()).unwrap();
        rendern(&werkzeuge, &versuch.projekt, &quellen, &ziel, &Steuerung::default()).unwrap();
        versuch.bild_pruefen(&ziel);
        versuch.ton_pruefen(&ziel);
    }
}

#[test]
fn h264_aus_mkv() {
    durchspielen("h264_mkv", H264, "quelle.mkv");
}

#[test]
fn hevc_aus_mov() {
    durchspielen("hevc_mov", HEVC, "quelle.mov");
}

#[test]
fn hevc_zehn_bit_behaelt_farben() {
    durchspielen("hevc_10", HEVC_10, "quelle.mp4");
    let ziel = Path::new(env!("CARGO_TARGET_TMPDIR")).join("hevc_10/fertig.mp4");
    let farben = hilfe::eintrag(&ziel, "v:0", "stream=pix_fmt,color_space,color_transfer,color_primaries");
    assert_eq!(farben, "yuv420p10le,bt2020nc,arib-std-b67,bt2020");
}

#[test]
fn offene_bildgruppen_verlieren_kein_bild() {
    let ordner = hilfe::ordner("offen");
    let quelle = hilfe::erzeugen(&ordner, &video("quelle.mp4", HEVC_OFFEN));
    gemischt(&quelle).rendern(&ordner.join("fertig.mp4"));
}

#[test]
fn krumme_bildrate_laeuft_nicht_auseinander() {
    let ordner = hilfe::ordner("krumm");
    let quelle = hilfe::erzeugen(&ordner, &Pruefvideo { bildrate: (30_000, 1001), ..video("quelle.mp4", H264) });
    let mut versuch = Versuch::neu();
    for i in 0..20 {
        versuch = versuch.clip(&quelle, i * 13 + 1..i * 13 + 18);
    }
    let ziel = ordner.join("fertig.mp4");
    versuch.rendern(&ziel);
    versuch.ton_pruefen(&ziel);
}

#[test]
fn wechselnde_bildrate_behaelt_jede_zeit() {
    const UNGLEICH: &[&str] = &[
        "-vf",
        "setpts=round((N+3*floor(N/7))/25/TB)",
        "-fps_mode",
        "passthrough",
        "-enc_time_base",
        "1/600",
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-g",
        "50",
    ];
    let ordner = hilfe::ordner("wechselnd");
    let quelle = hilfe::erzeugen(&ordner, &Pruefvideo { ton: false, ..video("quelle.mp4", UNGLEICH) });
    let ziel = ordner.join("fertig.mp4");
    // Schnitte nur an kurzen Bildern: lange gelten als Standbild und dürfen geteilt werden.
    Versuch::neu().clip(&quelle, 71..228).clip(&quelle, 15..18).rendern(&ziel);
    assert_eq!(hilfe::eintrag(&ziel, "a:0", "stream=codec_name"), "", "ohne Ton in der Quelle entsteht keine Tonspur");
}

#[test]
fn hochformat_bleibt_gedreht() {
    let ordner = hilfe::ordner("hochformat");
    let quer = hilfe::erzeugen(&ordner, &video("quer.mp4", HEVC));
    for grad in ["-90", "90", "180"] {
        let quelle = hilfe::umpacken(&quer, &format!("hoch{grad}.mov"), &["-display_rotation", grad], &[]);
        let ziel = ordner.join(format!("fertig{grad}.mov"));
        let mut versuch = Versuch::neu().clip(&quelle, 40..160);
        versuch.projekt.ausgabe.behaelter = Behaelter::Mov;
        versuch.rendern(&ziel);
        let drehung = |datei: &Path| hilfe::eintrag(datei, "v:0", "stream_side_data=rotation");
        assert_eq!(drehung(&ziel), drehung(&quelle));
    }
}

#[test]
fn verschiedene_quellen_in_einem_film() {
    let ordner = hilfe::ordner("verschieden");
    let a = hilfe::erzeugen(&ordner, &video("a.mp4", H264));
    let b = hilfe::erzeugen(&ordner, &Pruefvideo { bildrate: (30, 1), ton: false, ..video("b.mkv", HEVC) });
    let mut versuch = Versuch::neu().clip(&a, 30..80).clip(&b, 100..163).clip(&a, 200..250);
    versuch.genau = 0.001;
    versuch.projekt.ausgabe.hoehe = Some(384);
    let ziel = ordner.join("fertig.mp4");
    versuch.rendern(&ziel);
    assert_eq!(hilfe::eintrag(&ziel, "v:0", "stream=codec_name,width,height"), "h264,640,384");
    // Die zweite Quelle ist stumm: In ihrer Strecke steht Stille, danach stimmt der Ton wieder.
    let stumm = 50.0 / 25.0..50.0 / 25.0 + 63.0 / 30.0;
    let (knacke, laenge) = hilfe::knacke(&ziel);
    laenge_pruefen(&ziel, laenge, versuch.dauer);
    assert_eq!(knacke.len(), 10, "{knacke:?}");
    assert!(knacke.iter().all(|k| !stumm.contains(k) || (k - stumm.end).abs() < 0.002), "{knacke:?}");
}

#[test]
fn transportstrom_wird_neu_gerechnet() {
    let ordner = hilfe::ordner("transport");
    let quelle = hilfe::erzeugen(&ordner, &video("quelle.ts", H264));
    let mut versuch = Versuch::neu().clip(&quelle, 73..227).clip(&quelle, 3..20);
    versuch.projekt.ausgabe.qualitaet = Qualitaet::Datenrate(3000);
    let ziel = ordner.join("fertig.mp4");
    let plan = versuch.rendern(&ziel);
    versuch.ton_pruefen(&ziel);
    assert!(plan.grund.unwrap().contains("Dateityp"));
}

#[test]
fn umwandeln_nach_hevc() {
    let ordner = hilfe::ordner("nach_hevc");
    let quelle = hilfe::erzeugen(&ordner, &video("quelle.mp4", H264));
    let mut versuch = Versuch::neu().clip(&quelle, 20..120);
    versuch.projekt.ausgabe.video = Videoformat::Hevc;
    let ziel = ordner.join("fertig.mp4");
    versuch.rendern(&ziel);
    assert_eq!(hilfe::eintrag(&ziel, "v:0", "stream=codec_name"), "hevc");
}

fn inhalt(ordner: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(ordner).unwrap().map(|e| e.unwrap().path()).collect()
}

#[test]
fn abbruch_beendet_ffmpeg_und_raeumt_auf() {
    use cuttoffl_kern::auftrag::{Stand, Warteschlange};
    use std::time::{Duration, Instant};
    let ordner = hilfe::ordner("abbruch");
    let quelle = hilfe::erzeugen(&ordner, &Pruefvideo { bilder: 3000, ..video("quelle.mp4", H264) });
    let mut projekt = Projekt::default();
    let id = projekt.quelle_aufnehmen(&quelle);
    projekt.anhaengen(id, Zeit(0), Zeit(120_000_000)).unwrap();
    projekt.ausgabe.hoehe = Some(2160);
    let schlange = Warteschlange::neu(|_| {});
    let ziel = ordner.join("fertig.mp4");
    let fuer_auftrag = ziel.clone();
    let auftrag = schlange.einreihen("Abbruch", move |steuerung| {
        let werkzeuge = werkzeuge();
        let quellen = quellen_lesen(&werkzeuge, &projekt, steuerung)?;
        rendern(&werkzeuge, &projekt, &quellen, &fuer_auftrag, steuerung)
    });
    let stand = || schlange.auftraege()[0].stand.clone();
    let laeuft = |s: &Stand| matches!(s, Stand::Laeuft { fortschritt: Some(f) } if f.anteil > 0.0);
    let beginn = Instant::now();
    while !laeuft(&stand()) {
        assert!(beginn.elapsed() < Duration::from_secs(20) && !stand().beendet(), "{:?}", stand());
        std::thread::sleep(Duration::from_millis(5));
    }
    let abbruch = Instant::now();
    assert!(schlange.abbrechen(auftrag));
    while !stand().beendet() {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(stand(), Stand::Abgebrochen);
    assert!(abbruch.elapsed() < Duration::from_secs(1), "Abbruch dauerte {:?}", abbruch.elapsed());
    assert_eq!(inhalt(&ordner), std::slice::from_ref(&quelle), "es bleibt nur die Quelle");
    let laufende = std::process::Command::new("pgrep").args(["-f", &ordner.display().to_string()]).output().unwrap();
    assert!(laufende.stdout.is_empty(), "FFmpeg läuft noch");
}

#[test]
fn vorhandene_dateien_und_quellen_bleiben_unberuehrt() {
    let ordner = hilfe::ordner("vorhanden");
    let quelle = hilfe::erzeugen(&ordner, &Pruefvideo { bilder: 50, ..video("quelle.mp4", H264) });
    let vorher = std::fs::read(&quelle).unwrap();
    let versuch = Versuch::neu().clip(&quelle, 0..25);
    let (werkzeuge, steuerung) = (werkzeuge(), Steuerung::default());
    let quellen = quellen_lesen(&werkzeuge, &versuch.projekt, &steuerung).unwrap();
    let ergebnis = rendern(&werkzeuge, &versuch.projekt, &quellen, &quelle, &steuerung);
    assert!(matches!(ergebnis, Err(Fehler::ZielVorhanden(_))));
    assert_eq!(std::fs::read(&quelle).unwrap(), vorher);
}

#[test]
fn unlesbare_dateien_sagen_warum() {
    let ordner = hilfe::ordner("unlesbar");
    let text = ordner.join("brief: neu.mp4");
    std::fs::write(&text, "kein Video").unwrap();
    let lesen = |pfad: &Path| Quelldatei::lesen(&werkzeuge(), pfad, &Steuerung::default()).unwrap_err();
    assert!(matches!(lesen(&text), Fehler::NichtLesbar { .. }));
    assert!(matches!(lesen(&ordner.join("fehlt.mp4")), Fehler::DateiFehlt(_)));
    let ohne = Werkzeuge { ffmpeg: "gibt-es-nicht".into(), ffprobe: "gibt-es-nicht".into() };
    let fehler = Quelldatei::lesen(&ohne, &text, &Steuerung::default()).unwrap_err();
    assert!(matches!(fehler, Fehler::ProgrammFehlt { .. }));
}
