//! Rendert echte Videos und misst das Ergebnis: jedes Bild, seine Zeit und den Ton.

mod hilfe;

use cuttoffl_kern::fehler::Fehler;
use cuttoffl_kern::plan::{planen, Plan};
use cuttoffl_kern::programm::Werkzeuge;
use cuttoffl_kern::quelle::Quelldatei;
use cuttoffl_kern::rendern::untertiteldatei;
use cuttoffl_kern::rendern::{quellen_lesen, rendern};
use cuttoffl_kern::schnittliste::{Behaelter, Projekt, Qualitaet, Videoformat};
use cuttoffl_kern::schnittliste::{Tonwahl, Untertitelwahl};
use cuttoffl_kern::steuerung::Steuerung;
use cuttoffl_kern::tonspur::{Tondatei, Tonstueck};
use cuttoffl_kern::untertitel::{srt_lesen, Zeile};
use cuttoffl_kern::zeit::Zeit;
use hilfe::{malen, werkzeuge, Pruefvideo, KNACK_ALLE};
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
        rendern(&werkzeuge, &self.projekt, &quellen, ziel, &malen, &steuerung).unwrap();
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
        rendern(&werkzeuge, &versuch.projekt, &quellen, &ziel, &malen, &Steuerung::default()).unwrap();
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

/// Weniger Bilder je Sekunde: genau die erwarteten bleiben, jedes zu seiner Zeit, und der Ton bleibt wie er war.
#[test]
fn kleinere_bildrate_laesst_gleichmaessig_bilder_weg() {
    let ordner = hilfe::ordner("bildrate");
    let quelle = hilfe::erzeugen(&ordner, &video("quelle.mp4", H264));
    let mut versuch = Versuch::neu().clip(&quelle, 21..120).clip(&quelle, 200..263);
    versuch.projekt.ausgabe.bildrate = Some(12.5);
    versuch.projekt.ausgabe.hoehe = Some(200);
    let knacke: Vec<f64> = versuch.soll.iter().filter(|(n, _)| n % KNACK_ALLE == 0).map(|(_, t)| *t).collect();
    versuch.soll.retain(|(n, _)| if *n < 200 { (n - 21) % 2 == 0 } else { n % 2 == 0 });
    let ziel = ordner.join("fertig.mp4");
    versuch.rendern(&ziel);
    let (gehoert, _) = hilfe::knacke(&ziel);
    assert_eq!(gehoert.len(), knacke.len());
    assert!(knacke.iter().zip(&gehoert).all(|(s, i)| (s - i).abs() < 0.002), "{knacke:?} {gehoert:?}");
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
        rendern(&werkzeuge, &projekt, &quellen, &fuer_auftrag, &malen, steuerung)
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
    let ergebnis = rendern(&werkzeuge, &versuch.projekt, &quellen, &quelle, &malen, &steuerung);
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

fn sek(s: f64) -> Zeit {
    Zeit::aus_sekunden(s)
}

/// Der Ton knackt alle zehn Bilder, also alle 0,4 Sekunden; jede Datei bringt denselben Knack an dieselbe Stelle.
#[test]
fn musik_liegt_auf_die_millisekunde_genau() {
    let ordner = hilfe::ordner("musik");
    let stumm = hilfe::erzeugen(&ordner, &Pruefvideo { ton: false, ..video("stumm.mp4", H264) });
    let mit_ton = hilfe::erzeugen(&ordner, &video("mit_ton.mp4", H264));
    let arten: [(&str, &[&str]); 5] = [
        ("a.wav", &[]),
        ("a.flac", &[]),
        ("a.m4a", &["-c:a", "aac"]),
        ("a.mp3", &["-c:a", "libmp3lame", "-q:a", "4"]),
        ("a.opus", &["-c:a", "libopus"]),
    ];
    for (name, art) in arten {
        let musik = hilfe::nur_ton(&mit_ton, name, art);
        let datei = Tondatei::lesen(&werkzeuge(), &musik, &Steuerung::default()).unwrap();
        assert!((datei.dauer.sekunden() - 12.0).abs() < 0.06, "{name} dauert {:?}", datei.dauer);
        let mut versuch = Versuch::neu().clip(&stumm, 0..200);
        // Ab 1,3 s im Film kommt die Datei ab 3,0 s; der erste Knack darin liegt bei 3,2 s.
        let stueck = Tonstueck { von: sek(3.0), bis: sek(7.1), ..Tonstueck::neu(musik, sek(12.0), sek(1.3)) };
        versuch.projekt.ton_einfuegen(stueck).unwrap();
        let ziel = ordner.join(format!("{name}.mp4"));
        versuch.rendern(&ziel);
        let (ist, laenge) = hilfe::knacke(&ziel);
        let soll: Vec<f64> = (0..10).map(|n| 1.5 + n as f64 * 0.4).collect();
        assert_eq!(ist.len(), soll.len(), "{name}: {ist:?}");
        assert!(ist.iter().zip(&soll).all(|(i, s)| (i - s).abs() < 0.003), "{name}: {ist:?}");
        laenge_pruefen(&ziel, laenge, 8.0);
        assert_eq!(hilfe::eintrag(&ziel, "a:0", "stream=channels"), "2");
    }
}

#[test]
fn musik_mischt_sich_unter_den_ton_und_endet_mit_dem_film() {
    let ordner = hilfe::ordner("mischen");
    let quelle = hilfe::erzeugen(&ordner, &video("quelle.mp4", H264));
    let musik = hilfe::nur_ton(&quelle, "a.wav", &[]);
    let mut versuch = Versuch::neu().clip(&quelle, 0..100);
    // Um 0,2 s versetzt: Die Knacke der Musik liegen genau zwischen denen des Videos.
    versuch.projekt.ton_einfuegen(Tonstueck::neu(musik.clone(), sek(12.0), sek(0.2))).unwrap();
    let ziel = ordner.join("beides.mp4");
    versuch.rendern(&ziel);
    let (ist, laenge) = hilfe::knacke(&ziel);
    assert_eq!(ist.len(), 20, "{ist:?}");
    assert!(ist.iter().enumerate().all(|(n, i)| (i - n as f64 * 0.2).abs() < 0.003), "{ist:?}");
    laenge_pruefen(&ziel, laenge, 4.0);

    versuch.projekt.videoton_aus = true;
    let ziel = ordner.join("nur-musik.mp4");
    versuch.rendern(&ziel);
    assert_eq!(hilfe::knacke(&ziel).0.len(), 10);

    // Ausgeblendet wird zum Ende des Films hin, nicht zum Ende der Datei.
    let id = versuch.projekt.tonspur[0].id;
    versuch.projekt.ton_aendern(id, |t| (t.einblenden, t.ausblenden) = (sek(2.0), sek(1.8))).unwrap();
    let ziel = ordner.join("geblendet.mp4");
    versuch.rendern(&ziel);
    let spitzen = hilfe::spitzen(&ziel, 0.2, 0.4);
    let soll = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0, 0.78, 0.56, 0.33, 0.11];
    for (n, (ist, soll)) in spitzen.iter().zip(soll).enumerate() {
        assert!((ist / 0.8 - soll).abs() < 0.08, "Knack {n}: {ist} statt {}", soll * 0.8);
    }

    versuch.projekt.tonspur.clear();
    let ziel = ordner.join("still.mp4");
    versuch.rendern(&ziel);
    assert_eq!(hilfe::eintrag(&ziel, "a:0", "stream=codec_name"), "", "Ohne Ton keine Tonspur");
}

#[test]
fn mono_bleibt_in_stereo_so_laut_wie_es_ist() {
    let ordner = hilfe::ordner("mono");
    let quelle = hilfe::erzeugen(&ordner, &video("quelle.mp4", H264));
    let mono = hilfe::umpacken(&quelle, "mono.mp4", &[], &["-c:v", "copy", "-c:a", "aac", "-ac", "1"]);
    let musik = hilfe::nur_ton(&quelle, "mono.wav", &["-ac", "1"]);
    let mut versuch = Versuch::neu().clip(&mono, 0..100);
    let pruefen = |versuch: &Versuch, name: &str, von: &Path| {
        let ziel = ordner.join(name);
        versuch.rendern(&ziel);
        assert_eq!(hilfe::eintrag(&ziel, "a:0", "stream=channels"), "2");
        let (ist, soll) = (hilfe::spitzen(&ziel, 0.4, 0.4)[0], hilfe::spitzen(von, 0.4, 0.4)[0]);
        assert!((ist / soll - 1.0).abs() < 0.1, "{name}: {ist} statt {soll}");
    };
    versuch.projekt.ton_einfuegen(Tonstueck::neu(musik.clone(), sek(12.0), sek(0.0))).unwrap();
    versuch.projekt.videoton_aus = true;
    pruefen(&versuch, "musik.mp4", &musik);
    // Auch der Ton des Videos: Er wird mit einer stummen Musik zusammen zu Stereo.
    versuch.projekt.videoton_aus = false;
    versuch.projekt.tonspur[0].lautstaerke = 0;
    pruefen(&versuch, "video.mp4", &mono);
}

#[test]
fn gleich_laut_hebt_leises_an_und_verschiebt_nichts() {
    let ordner = hilfe::ordner("gleich_laut");
    let quelle = hilfe::erzeugen(&ordner, &video("quelle.mp4", H264));
    let leise = hilfe::rauschen(&ordner, "leise.wav", 12.0, 0.02);
    let mut versuch = Versuch::neu().clip(&quelle, 0..300);
    versuch.projekt.videoton_aus = true;
    versuch.projekt.ton_einfuegen(Tonstueck::neu(leise, sek(12.0), sek(0.0))).unwrap();
    let laut = |versuch: &Versuch, name: &str| {
        let ziel = ordner.join(name);
        versuch.rendern(&ziel);
        laenge_pruefen(&ziel, hilfe::knacke(&ziel).1, 12.0);
        hilfe::lautheit(&ziel)
    };
    let vorher = laut(&versuch, "original.mp4");
    versuch.projekt.ausgabe.ton = Tonwahl::GleichLaut;
    let nachher = laut(&versuch, "gleich.mp4");
    assert!(vorher < -25.0 && (nachher + 16.0).abs() < 1.5, "vorher {vorher}, nachher {nachher} LUFS");
}

fn zeile(von: f64, bis: f64, text: &str) -> Zeile {
    Zeile { von: sek(von), bis: sek(bis), text: text.into() }
}

#[test]
fn untertitel_liegen_als_datei_neben_dem_film() {
    let ordner = hilfe::ordner("srt");
    let quelle = hilfe::erzeugen(&ordner, &video("quelle.mp4", H264));
    let mut versuch = Versuch::neu().clip(&quelle, 100..200).clip(&quelle, 0..50);
    let id = versuch.projekt.quellen[0].id;
    versuch.projekt.untertitel_ersetzen(id, vec![zeile(0.5, 1.5, "Anfang"), zeile(5.0, 9.0, "Größe")]);
    let ziel = ordner.join("Mein Film.mp4");
    versuch.rendern(&ziel);
    let srt = std::fs::read(untertiteldatei(&ziel)).unwrap();
    assert_eq!(srt_lesen(&srt), [zeile(1.0, 4.0, "Größe"), zeile(4.5, 5.5, "Anfang")]);

    // Liegt dort schon etwas, bleibt es, und es entsteht auch kein Film.
    std::fs::remove_file(&ziel).unwrap();
    let quellen = quellen_lesen(&werkzeuge(), &versuch.projekt, &Steuerung::default()).unwrap();
    let ergebnis = rendern(&werkzeuge(), &versuch.projekt, &quellen, &ziel, &malen, &Steuerung::default());
    assert!(matches!(ergebnis, Err(Fehler::ZielVorhanden(p)) if p == untertiteldatei(&ziel)) && !ziel.exists());

    versuch.projekt.ausgabe.untertitel = Untertitelwahl::Ohne;
    let ohne = ordner.join("ohne.mp4");
    versuch.rendern(&ohne);
    assert!(!untertiteldatei(&ohne).exists());
}

/// Der Prüfmaler färbt die untere Bildhälfte je nach Text; gemessen wird, welches Bild welchen Text trägt.
#[test]
fn untertitel_im_bild_wechseln_auf_das_bild_genau() {
    let ordner = hilfe::ordner("im_bild");
    // In HDR ist Weiß auf drei Viertel gedämpft.
    for (name, art, weiss) in [("h264", H264, 1.0), ("voll", H264_VOLL, 1.0), ("hevc10", HEVC_10, 0.75)] {
        let quelle = hilfe::erzeugen(&ordner, &video("quelle.mp4", art));
        let mut versuch = Versuch::neu().clip(&quelle, 40..140).clip(&quelle, 200..260);
        let id = versuch.projekt.quellen[0].id;
        // Bilder 50 bis 74 und 75 bis 99 des Videos, dazu 210 bis 219
        let texte = vec![zeile(2.0, 3.0, "2"), zeile(3.0, 4.0, "3"), zeile(8.41, 8.79, "1")];
        versuch.projekt.untertitel_ersetzen(id, texte);
        versuch.projekt.ausgabe.untertitel = Untertitelwahl::Bild;
        let ziel = ordner.join(format!("{name}.mp4"));
        let plan = versuch.rendern(&ziel);
        assert!(plan.grund.unwrap().contains("Untertitel"));
        versuch.ton_pruefen(&ziel);
        let mut soll = vec![0; 160];
        soll[10..35].fill(2);
        soll[35..60].fill(3);
        soll[110..120].fill(1);
        assert_eq!(hilfe::texte_im_bild(&ziel, weiss), soll, "{name}");
        std::fs::remove_file(&quelle).unwrap();
    }
}

#[test]
fn untertitel_im_bild_bei_hochformat() {
    let ordner = hilfe::ordner("im_bild_hoch");
    let quer = hilfe::erzeugen(&ordner, &video("quer.mp4", H264));
    let quelle = hilfe::umpacken(&quer, "hoch.mov", &["-display_rotation", "-90"], &[]);
    let mut projekt = Projekt::default();
    let id = projekt.quelle_aufnehmen(&quelle);
    projekt.anhaengen(id, sek(0.0), sek(2.0)).unwrap();
    projekt.untertitel_ersetzen(id, vec![zeile(1.0, 1.4, "3")]);
    projekt.ausgabe.untertitel = Untertitelwahl::Bild;
    let quellen = quellen_lesen(&werkzeuge(), &projekt, &Steuerung::default()).unwrap();
    let ziel = ordner.join("fertig.mp4");
    rendern(&werkzeuge(), &projekt, &quellen, &ziel, &malen, &Steuerung::default()).unwrap();
    assert_eq!(hilfe::eintrag(&ziel, "v:0", "stream=width,height"), "192,320");
    let texte = hilfe::texte_im_bild(&ziel, 1.0);
    assert_eq!((texte.len(), &texte[24..36]), (50, &[0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0][..]));
}

/// Bildschirmaufnahmen halten ein Bild oft lange. Wechselt währenddessen der Text, muss das Bild zweimal vorkommen.
#[test]
fn untertitel_im_bild_wechseln_auch_im_standbild() {
    const STANDBILDER: &[&str] = &[
        "-vf",
        "setpts=N*2/TB",
        "-fps_mode",
        "passthrough",
        "-enc_time_base",
        "1/600",
        "-c:v",
        "libx264",
        "-g",
        "3",
        "-pix_fmt",
        "yuv420p",
    ];
    let ordner = hilfe::ordner("im_bild_still");
    let quelle = hilfe::erzeugen(&ordner, &Pruefvideo { bilder: 6, ton: false, ..video("quelle.mp4", STANDBILDER) });
    let mut projekt = Projekt::default();
    let id = projekt.quelle_aufnehmen(&quelle);
    projekt.anhaengen(id, sek(1.0), sek(9.0)).unwrap();
    projekt.untertitel_ersetzen(id, vec![zeile(2.5, 3.0, "1"), zeile(3.95, 6.7, "2")]);
    projekt.ausgabe.untertitel = Untertitelwahl::Bild;
    let quellen = quellen_lesen(&werkzeuge(), &projekt, &Steuerung::default()).unwrap();
    let ziel = ordner.join("fertig.mp4");
    rendern(&werkzeuge(), &projekt, &quellen, &ziel, &malen, &Steuerung::default()).unwrap();
    let zeiten = hilfe::bildzeiten(&ziel);
    let gesehen: Vec<(usize, i64, usize)> = hilfe::bildnummern(&ziel)
        .into_iter()
        .zip(&zeiten)
        .zip(hilfe::texte_im_bild(&ziel, 1.0))
        .map(|((bild, zeit), text)| (bild, (zeit * 100.0).round() as i64, text))
        .collect();
    let soll = [(0, 0, 0), (1, 100, 0), (1, 150, 1), (1, 200, 0), (2, 300, 2), (3, 500, 2), (3, 570, 0), (4, 700, 0)];
    assert_eq!(gesehen, soll);
}
