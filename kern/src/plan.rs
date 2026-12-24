//! Rechnet aus Schnittliste und Quellen aus, was beim Rendern geschieht. Hier läuft kein Programm; der Plan lässt sich
//! deshalb auch vorab zeigen: was kopiert wird, was neu gerechnet wird und warum.

use crate::auswahl::auswaehlen;
use crate::einbrennen::an_texten_teilen;
use crate::fehler::{Ergebnis, Fehler};
use crate::quelle::{Bildformat, Quelldatei, STANDBILD};
use crate::schnittliste::{Ausgabe, Clip, Projekt, Untertitelwahl, Videoformat};
use crate::untertitel::{self, Zeile};
use crate::zeit::Zeit;
use serde::Serialize;
use std::collections::HashMap;
use std::ops::Range;
use uuid::Uuid;

/// Gelesene Quellen nach ihrer Kennung im Projekt.
pub type Quellen = HashMap<Uuid, Quelldatei>;

/// Zeittakt der Ausgabe, wenn die Quellen verschieden zählen; 90000 trifft alle üblichen Bildraten.
const GEMEINSAMER_TAKT: i64 = 90_000;

/// Name bei FFmpeg für 8 Bit mit vollem Zahlenbereich
const VOLLER_BEREICH: &str = "yuvj420p";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Art {
    Kopieren,
    Rechnen,
}

/// Bilder, die in einem Zug entstehen.
#[derive(Debug, Clone, PartialEq)]
pub struct Stueck {
    pub quelle: Uuid,
    pub bilder: Range<usize>,
    pub art: Art,
    /// Welche davon bei kleinerer Bildrate bleiben; ohne Angabe alle
    pub auswahl: Option<Vec<usize>>,
}

impl Stueck {
    /// Wie viele Bilder das fertige Stück hat
    pub fn anzahl(&self) -> usize {
        self.auswahl.as_ref().map_or(self.bilder.len(), Vec::len)
    }

    /// Nummern der Bilder im fertigen Stück
    pub(crate) fn nummer(&self, platz: usize) -> usize {
        self.auswahl.as_ref().map_or(self.bilder.start + platz, |a| a[platz])
    }
}

/// Ein zusammenhängender Teil einer Quelle. `von` und `bis` in Ticks der Quelle; nur bei Standbildern weichen sie vom
/// Beginn des ersten und vom Ende des letzten Bildes ab.
#[derive(Debug, Clone, PartialEq)]
pub struct Abschnitt {
    pub quelle: Uuid,
    pub bilder: Range<usize>,
    pub von: i64,
    pub bis: i64,
}

/// Ein Teil der Tonspur. Zusammengefasst wird nur, was nahtlos anschließt und gleich laut ist.
#[derive(Debug, Clone, PartialEq)]
pub struct Tonteil {
    pub quelle: Uuid,
    pub von: i64,
    pub bis: i64,
    /// In Prozent des Originals
    pub lautstaerke: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "vertrag", derive(ts_rs::TS))]
pub enum Codec {
    H264,
    Hevc,
}

impl Codec {
    fn aus_name(name: &str) -> Option<Codec> {
        match name {
            "h264" => Some(Codec::H264),
            "hevc" => Some(Codec::Hevc),
            _ => None,
        }
    }
}

/// Wie fein und wie weit Helligkeit gespeichert wird
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Farbtiefe {
    AchtBit,
    /// Wie bei vielen Bildschirmaufnahmen: 8 Bit, die den ganzen Zahlenbereich nutzen
    AchtBitVoll,
    ZehnBit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ziel {
    /// Alles wie in der Quelle, auch die Drehung; neu gerechnete Ränder passen sich an.
    WieQuelle(Bildformat),
    /// Jedes Bild wird neu gerechnet, aufrecht und mit quadratischen Bildpunkten.
    Neu { breite: u32, hoehe: u32 },
}

#[derive(Debug, Clone)]
pub struct Plan {
    pub abschnitte: Vec<Abschnitt>,
    pub ton: Vec<Tonteil>,
    /// Der Ton der Videos schweigt.
    pub videoton_aus: bool,
    /// Untertitel, die fest ins Bild kommen, in Zeit des Films
    pub texte: Vec<Zeile>,
    pub stuecke: Vec<Stueck>,
    pub ziel: Ziel,
    pub codec: Codec,
    pub farbtiefe: Farbtiefe,
    /// Ticks je Sekunde in der Ausgabe
    pub takt: i64,
    /// Warum alles neu gerechnet wird, obwohl "wie Quelle" gewählt ist
    pub grund: Option<String>,
    /// Was der Nutzer vor dem Rendern wissen sollte
    pub hinweise: Vec<String>,
}

impl Plan {
    pub fn bilder(&self) -> usize {
        self.stuecke.iter().map(|s| s.bilder.len()).sum()
    }

    pub fn kopierte_bilder(&self) -> usize {
        self.stuecke.iter().filter(|s| s.art == Art::Kopieren).map(|s| s.bilder.len()).sum()
    }

    /// Welche Bilder jeder Clip unverändert übernimmt, in der Reihenfolge der Clips. `je_clip` nennt deren Bilder.
    pub fn kopiert_je_clip(&self, je_clip: &[Range<usize>]) -> Vec<Vec<Range<usize>>> {
        // Clips und Stücke zählen im Film dieselben Bilder durch, nur an anderen Stellen geteilt.
        let mut stuecke = Vec::with_capacity(self.stuecke.len());
        let mut ab = 0;
        for s in &self.stuecke {
            stuecke.push((ab..ab + s.bilder.len(), s.art));
            ab += s.bilder.len();
        }
        let mut ab = 0;
        let mut ergebnis = Vec::with_capacity(je_clip.len());
        for bilder in je_clip {
            let film = ab..ab + bilder.len();
            ab = film.end;
            let erstes = stuecke.partition_point(|(s, _)| s.end <= film.start);
            let kopiert = stuecke[erstes..].iter().take_while(|(s, _)| s.start < film.end);
            let kopiert = kopiert.filter(|(_, art)| *art == Art::Kopieren).map(|(s, _)| {
                let in_quelle = |platz: usize| bilder.start + platz - film.start;
                in_quelle(s.start.max(film.start))..in_quelle(s.end.min(film.end))
            });
            ergebnis.push(kopiert.collect());
        }
        ergebnis
    }

    /// Ungefähre Größe des Films in Bytes, wenn kopiert wird. Neu gerechnete Bilder geraten etwa so groß wie das
    /// Original; wird alles neu gerechnet, hängt die Größe am Inhalt, dann schätzt [`crate::probe`].
    pub fn groesse_beim_kopieren(&self, quellen: &Quellen, ton_datenrate: u32) -> Option<u64> {
        matches!(self.ziel, Ziel::WieQuelle(_)).then(|| self.groesse_im_original(quellen, ton_datenrate))
    }

    /// Wie viel dieselben Bilder im Original belegen, in Bytes und mit Ton
    pub fn groesse_im_original(&self, quellen: &Quellen, ton_datenrate: u32) -> u64 {
        let bild: u64 = self
            .stuecke
            .iter()
            .flat_map(|s| &quellen[&s.quelle].verzeichnis.pakete[s.bilder.clone()])
            .map(|p| p.groesse as u64)
            .sum();
        bild + (self.sekunden(quellen) * ton_datenrate as f64 * 125.0) as u64
    }

    /// Länge des Films
    pub fn sekunden(&self, quellen: &Quellen) -> f64 {
        let dauer = |a: &Abschnitt| quellen[&a.quelle].verzeichnis.zeitbasis.zeit(a.bis - a.von).sekunden();
        self.abschnitte.iter().map(dauer).sum()
    }
}

pub fn planen(projekt: &Projekt, quellen: &Quellen) -> Ergebnis<Plan> {
    if projekt.clips.is_empty() {
        return Err(Fehler::SchnittlisteLeer);
    }
    let mut abschnitte: Vec<Abschnitt> = Vec::new();
    let mut ton: Vec<Tonteil> = Vec::new();
    for (nummer, clip) in projekt.clips.iter().enumerate() {
        let neu = abschnitt(clip, quelle(quellen, clip.quelle)?).ok_or_else(|| {
            Fehler::Schnitt(format!(
                "Clip {} enthält kein Bild. Er liegt hinter dem Ende des Videos oder ist zu kurz.",
                nummer + 1
            ))
        })?;
        match ton.last_mut() {
            Some(t) if t.quelle == neu.quelle && t.bis == neu.von && t.lautstaerke == clip.lautstaerke => {
                t.bis = neu.bis
            }
            _ => ton.push(Tonteil { quelle: neu.quelle, von: neu.von, bis: neu.bis, lautstaerke: clip.lautstaerke }),
        }
        // Zwei Clips, die nahtlos aufeinander folgen, sind für das Rendern einer.
        match abschnitte.last_mut() {
            Some(letzter)
                if letzter.quelle == neu.quelle && letzter.bis == neu.von && letzter.bilder.end == neu.bilder.start =>
            {
                letzter.bis = neu.bis;
                letzter.bilder.end = neu.bilder.end;
            }
            _ => abschnitte.push(neu),
        }
    }
    let benutzt = benutzte(&abschnitte, quellen)?;
    let erstes = &benutzt[0].bild;
    let wie_quelle = projekt.ausgabe.wie_quelle();
    let texte = if projekt.ausgabe.untertitel == Untertitelwahl::Bild {
        let zeilen = untertitel::im_film(&projekt.clips, &projekt.untertitel);
        untertitel::anzeige(zeilen.iter().map(|z| &z.zeile))
    } else {
        Vec::new()
    };
    let grund = match wie_quelle {
        true if !texte.is_empty() => Some("Die Untertitel kommen fest ins Bild.".into()),
        true => warum_neu_rechnen(&benutzt),
        false => None,
    };
    let kopieren = wie_quelle && grund.is_none();

    let codec = match projekt.ausgabe.video {
        Videoformat::H264 => Codec::H264,
        Videoformat::Hevc => Codec::Hevc,
        Videoformat::WieQuelle if erstes.zehn_bit() => Codec::Hevc,
        Videoformat::WieQuelle => Codec::aus_name(&erstes.codec).unwrap_or(Codec::H264),
    };
    let tief = benutzt.iter().any(|q| q.bild.zehn_bit());
    let farbtiefe = if tief && codec == Codec::Hevc {
        Farbtiefe::ZehnBit
    } else if kopieren && erstes.punktformat == VOLLER_BEREICH {
        Farbtiefe::AchtBitVoll
    } else {
        Farbtiefe::AchtBit
    };
    let mut hinweise = Vec::new();
    if tief && farbtiefe != Farbtiefe::ZehnBit {
        hinweise.push(
            "H.264 speichert hier nur 8 Bit je Farbe. Feine Verläufe und HDR gehen verloren, HEVC behält sie.".into(),
        );
    }
    if benutzt.iter().any(|q| q.bild.hdr()) && benutzt.iter().any(|q| !q.bild.hdr()) {
        hinweise.push("Das Projekt mischt Videos mit und ohne HDR. Farben und Helligkeit können springen.".into());
    }
    if !texte.is_empty() {
        let mut ab = Zeit::NULL;
        let mut geteilt = Vec::with_capacity(abschnitte.len());
        for a in abschnitte {
            let quelle = &quellen[&a.quelle];
            let dauer = quelle.verzeichnis.zeitbasis.zeit(a.bis - a.von);
            geteilt.extend(an_texten_teilen(a, quelle, ab, &texte));
            ab = ab + dauer;
        }
        abschnitte = geteilt;
    }
    let mut stuecke: Vec<Stueck> = abschnitte.iter().flat_map(|a| zerlegen(a, &quellen[&a.quelle], kopieren)).collect();
    if let Some(rate) = projekt.ausgabe.bildrate {
        for s in &mut stuecke {
            s.auswahl = auswaehlen(&quellen[&s.quelle].verzeichnis, &s.bilder, rate);
        }
    }
    let ziel = if kopieren { Ziel::WieQuelle(erstes.clone()) } else { zielgroesse(erstes, &projekt.ausgabe) };
    Ok(Plan {
        takt: takt(&benutzt),
        abschnitte,
        ton,
        videoton_aus: projekt.videoton_aus,
        texte,
        stuecke,
        ziel,
        codec,
        farbtiefe,
        grund,
        hinweise,
    })
}

fn quelle(quellen: &Quellen, id: Uuid) -> Ergebnis<&Quelldatei> {
    quellen.get(&id).ok_or_else(|| Fehler::Schnitt("Eine Quelle des Projekts wurde noch nicht gelesen.".into()))
}

fn benutzte<'a>(abschnitte: &[Abschnitt], quellen: &'a Quellen) -> Ergebnis<Vec<&'a Quelldatei>> {
    let mut gesehen: Vec<Uuid> = Vec::new();
    for a in abschnitte {
        if !gesehen.contains(&a.quelle) {
            gesehen.push(a.quelle);
        }
    }
    gesehen.into_iter().map(|id| quelle(quellen, id)).collect()
}

/// Welche Bilder und welche Zeitspanne der Quelle ein Clip umfasst. Nichts, wenn er hinter ihrem Ende liegt.
pub fn abschnitt(clip: &Clip, quelle: &Quelldatei) -> Option<Abschnitt> {
    let v = &quelle.verzeichnis;
    let mut bilder = v.bereich(quelle.nullpunkt, clip.von, clip.bis);
    let ticks = |zeit: Zeit| v.zeitbasis.ticks(zeit + quelle.nullpunkt);
    let ende_datei = quelle.dauer();
    if clip.von >= ende_datei {
        return None;
    }
    let mut von = v.beginn(bilder.start);
    if bilder.start > 0 && quelle.beginn(bilder.start) - clip.von > STANDBILD {
        bilder.start -= 1;
        von = ticks(clip.von);
    }
    let mut bis = v.beginn(bilder.end);
    if quelle.beginn(bilder.end) - clip.bis > STANDBILD {
        bis = ticks(clip.bis);
    }
    (!bilder.is_empty() && bis > von).then_some(Abschnitt { quelle: clip.quelle, bilder, von, bis })
}

/// Der Grund, warum sich die Quellen nicht ohne neues Rechnen verbinden lassen, oder nichts.
fn warum_neu_rechnen(quellen: &[&Quelldatei]) -> Option<String> {
    let erstes = &quellen[0].bild;
    let grund = if quellen.iter().any(|q| q.bild != *erstes) {
        "Die Videos unterscheiden sich in Größe, Codec, Drehung oder Farben."
    } else if Codec::aus_name(&erstes.codec).is_none() {
        "Kopieren geht nur bei H.264 und HEVC."
    } else if !quellen.iter().all(|q| q.springbar) {
        "Dieser Dateityp lässt sich nicht bildgenau anspringen."
    } else if erstes.halbbilder {
        "Das Video besteht aus Halbbildern."
    } else if !matches!(
        (erstes.codec.as_str(), erstes.punktformat.as_str()),
        (_, "yuv420p" | VOLLER_BEREICH) | ("hevc", "yuv420p10le")
    ) {
        "Die Farbabtastung des Videos lässt sich an den Schnitten nicht genauso nachrechnen."
    } else {
        return None;
    };
    Some(grund.into())
}

/// Teilt einen Abschnitt: die Mitte zwischen zwei Schnittstellen wird kopiert, die Ränder werden neu gerechnet.
fn zerlegen(abschnitt: &Abschnitt, quelle: &Quelldatei, kopieren: bool) -> Vec<Stueck> {
    let Range { start, end } = abschnitt.bilder;
    let stellen = quelle.verzeichnis.schnittstellen();
    let stueck = |bilder: Range<usize>, art| Stueck { quelle: abschnitt.quelle, bilder, art, auswahl: None };
    let mitte = kopieren
        .then(|| {
            let erste = *stellen.get(stellen.partition_point(|s| *s < start))?;
            let letzte = stellen[stellen.partition_point(|s| *s <= end).checked_sub(1)?];
            (erste < letzte).then_some(erste..letzte)
        })
        .flatten();
    let teile = match mitte {
        Some(m) => vec![
            stueck(start..m.start, Art::Rechnen),
            stueck(m.clone(), Art::Kopieren),
            stueck(m.end..end, Art::Rechnen),
        ],
        None => vec![stueck(start..end, Art::Rechnen)],
    };
    teile.into_iter().filter(|s| !s.bilder.is_empty()).collect()
}

fn zielgroesse(erstes: &Bildformat, ausgabe: &Ausgabe) -> Ziel {
    let gerade = |wert: f64| ((wert / 2.0).round() as u32 * 2).max(2);
    let (breite, hoehe) = erstes.angezeigt();
    let ziel = ausgabe.hoehe.unwrap_or(hoehe);
    Ziel::Neu { breite: gerade(breite as f64 * ziel as f64 / hoehe as f64), hoehe: gerade(ziel as f64) }
}

fn takt(quellen: &[&Quelldatei]) -> i64 {
    let basis = quellen[0].verzeichnis.zeitbasis;
    let gleich = quellen.iter().all(|q| q.verzeichnis.zeitbasis == basis);
    if gleich && basis.zaehler == 1 && basis.nenner <= u32::MAX as i64 {
        basis.nenner
    } else {
        GEMEINSAMER_TAKT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quelle::{Bildverzeichnis, Farbraum, Paket};
    use crate::zeit::Zeitbasis;

    fn format() -> Bildformat {
        Bildformat {
            codec: "h264".into(),
            breite: 1920,
            hoehe: 1080,
            punktformat: "yuv420p".into(),
            punktverhaeltnis: (1, 1),
            drehung: 0,
            farbraum: Farbraum::default(),
            halbbilder: false,
        }
    }

    /// 25 Bilder je Sekunde, alle 50 Bilder ein Schlüsselbild
    fn datei(bilder: i64, bild: Bildformat) -> Quelldatei {
        let pakete = (0..bilder).map(|i| Paket { pts: i, groesse: 1, schluessel: i % 50 == 0 }).collect();
        mit_paketen(pakete, bild)
    }

    fn mit_paketen(pakete: Vec<Paket>, bild: Bildformat) -> Quelldatei {
        Quelldatei {
            pfad: "a.mp4".into(),
            strom: 0,
            bild,
            ton: None,
            verzeichnis: Bildverzeichnis::neu(Zeitbasis { zaehler: 1, nenner: 25 }, pakete, 1),
            nullpunkt: Zeit::NULL,
            springbar: true,
        }
    }

    fn bild(nummer: i64) -> Zeit {
        Zeit(nummer * 40_000)
    }

    fn projekt(clips: &[(i64, i64)], datei: Quelldatei) -> (Projekt, Quellen) {
        let mut p = Projekt::default();
        let q = p.quelle_aufnehmen("a.mp4");
        for (a, b) in clips {
            p.anhaengen(q, bild(*a), bild(*b)).unwrap();
        }
        (p, Quellen::from([(q, datei)]))
    }

    fn teile(plan: &Plan) -> Vec<(Range<usize>, Art)> {
        plan.stuecke.iter().map(|s| (s.bilder.clone(), s.art)).collect()
    }

    use Art::{Kopieren, Rechnen};

    #[test]
    fn kleinere_bildrate_rechnet_alles_und_laesst_bilder_weg() {
        let (mut p, q) = projekt(&[(30, 170)], datei(500, format()));
        p.ausgabe.bildrate = Some(12.5);
        let plan = planen(&p, &q).unwrap();
        assert_eq!(teile(&plan), [(30..170, Rechnen)]);
        assert_eq!((plan.stuecke[0].anzahl(), plan.stuecke[0].nummer(3)), (70, 36));
        assert!(matches!(plan.ziel, Ziel::Neu { hoehe: 1080, .. }));
    }

    #[test]
    fn mitte_kopieren_raender_rechnen() {
        let (p, q) = projekt(&[(30, 170)], datei(500, format()));
        let plan = planen(&p, &q).unwrap();
        assert_eq!(teile(&plan), [(30..50, Rechnen), (50..150, Kopieren), (150..170, Rechnen)]);
        assert_eq!((plan.bilder(), plan.kopierte_bilder()), (140, 100));
    }

    #[test]
    fn genau_auf_schluesselbildern_wird_nur_kopiert() {
        let (p, q) = projekt(&[(50, 100), (450, 500)], datei(500, format()));
        assert_eq!(teile(&planen(&p, &q).unwrap()), [(50..100, Kopieren), (450..500, Kopieren)]);
    }

    #[test]
    fn zwischen_zwei_schluesselbildern_wird_nur_gerechnet() {
        let (p, q) = projekt(&[(51, 99)], datei(500, format()));
        assert_eq!(teile(&planen(&p, &q).unwrap()), [(51..99, Rechnen)]);
    }

    #[test]
    fn geteilter_clip_kostet_nichts() {
        let (p, q) = projekt(&[(50, 77), (77, 150)], datei(500, format()));
        assert_eq!(teile(&planen(&p, &q).unwrap()), [(50..150, Kopieren)]);
    }

    #[test]
    fn kopiert_wird_je_clip_gezeigt() {
        let (p, q) = projekt(&[(30, 77), (77, 170), (201, 220)], datei(500, format()));
        let plan = planen(&p, &q).unwrap();
        let je_clip = plan.kopiert_je_clip(&[30..77, 77..170, 201..220]);
        let kopiert: Vec<_> = je_clip.iter().map(|b| b.first().cloned()).collect();
        assert_eq!(kopiert, [Some(50..77), Some(77..150), None]);
    }

    #[test]
    fn andere_lautstaerke_trennt_nur_den_ton() {
        let (mut p, q) = projekt(&[(50, 77), (77, 150)], datei(500, format()));
        p.lautstaerke(p.clips[1].id, 40).unwrap();
        let plan = planen(&p, &q).unwrap();
        assert_eq!(teile(&plan), [(50..150, Kopieren)]);
        let ton: Vec<_> = plan.ton.iter().map(|t| (t.von, t.bis, t.lautstaerke)).collect();
        assert_eq!(ton, [(50, 77, 100), (77, 150, 40)]);
    }

    #[test]
    fn groesse_nur_beim_kopieren() {
        let (mut p, q) = projekt(&[(50, 100)], datei(500, format()));
        assert_eq!(planen(&p, &q).unwrap().groesse_beim_kopieren(&q, 8), Some(50 + 2000));
        p.ausgabe.video = Videoformat::Hevc;
        assert_eq!(planen(&p, &q).unwrap().groesse_beim_kopieren(&q, 8), None);
    }

    #[test]
    fn andere_groesse_rechnet_alles() {
        let (mut p, q) = projekt(&[(50, 100)], datei(500, format()));
        p.ausgabe.hoehe = Some(720);
        let plan = planen(&p, &q).unwrap();
        assert_eq!(teile(&plan), [(50..100, Rechnen)]);
        assert_eq!(plan.ziel, Ziel::Neu { breite: 1280, hoehe: 720 });
        assert_eq!(plan.grund, None, "gewollt, also kein Grund zu nennen");
    }

    #[test]
    fn verschiedene_quellen_nennen_den_grund() {
        let (mut p, mut q) = projekt(&[(50, 100)], datei(500, format()));
        let zweite = p.quelle_aufnehmen("b.mp4");
        p.anhaengen(zweite, bild(0), bild(10)).unwrap();
        q.insert(zweite, datei(100, Bildformat { breite: 1280, hoehe: 720, ..format() }));
        let plan = planen(&p, &q).unwrap();
        assert!(plan.grund.unwrap().contains("Größe"));
        assert_eq!(plan.stuecke.iter().filter(|s| s.art == Kopieren).count(), 0);
    }

    #[test]
    fn hochformat_steht_aufrecht() {
        let (mut p, q) = projekt(&[(0, 10)], datei(500, Bildformat { drehung: 90, ..format() }));
        p.ausgabe.video = Videoformat::H264;
        assert_eq!(planen(&p, &q).unwrap().ziel, Ziel::Neu { breite: 1080, hoehe: 1920 });
    }

    #[test]
    fn standbild_wird_mitten_im_bild_geteilt() {
        // Bild 1 beginnt bei 0,04 s und steht bis 4 s.
        let pakete = [0, 1, 100, 101].map(|pts| Paket { pts, groesse: 1, schluessel: pts == 0 }).to_vec();
        let (p, q) = projekt(&[(25, 50)], mit_paketen(pakete, format()));
        let plan = planen(&p, &q).unwrap();
        assert_eq!(plan.abschnitte.len(), 1);
        let a = &plan.abschnitte[0];
        assert_eq!((a.bilder.clone(), a.von, a.bis), (1..2, 25, 50));
    }

    #[test]
    fn clip_hinter_dem_ende_wird_gemeldet() {
        let (p, q) = projekt(&[(0, 10), (600, 700)], datei(500, format()));
        assert!(planen(&p, &q).unwrap_err().to_string().contains("Clip 2"));
        assert!(matches!(planen(&Projekt::default(), &q), Err(Fehler::SchnittlisteLeer)));
    }

    #[test]
    fn zehn_bit_bleibt_oder_wird_genannt() {
        let tief = Bildformat { codec: "hevc".into(), punktformat: "yuv420p10le".into(), ..format() };
        let (mut p, q) = projekt(&[(10, 100)], datei(500, tief));
        assert_eq!(planen(&p, &q).unwrap().farbtiefe, Farbtiefe::ZehnBit);
        p.ausgabe.video = Videoformat::H264;
        let plan = planen(&p, &q).unwrap();
        assert_eq!((plan.farbtiefe, plan.hinweise.len()), (Farbtiefe::AchtBit, 1));
    }
}
