//! Was in einer Videodatei steckt. Das Bildverzeichnis kommt immer aus dem Original: Nur dort stehen die Schlüsselbilder,
//! an denen sich ohne neues Rechnen schneiden lässt.

use crate::fehler::{Ergebnis, Fehler};
use crate::programm::{als_datei, zeilen, Werkzeuge};
use crate::steuerung::Steuerung;
use crate::tonspur::{Tondatei, Tonort};
use crate::zeit::{Zeit, Zeitbasis};
use serde::{Deserialize, Serialize};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// Ab dieser Länge gilt ein Bild als Standbild, das ein Schnitt mittendrin teilen darf (Bildschirmaufnahmen halten ein
/// Bild oft sekundenlang). Kürzere Bilder gehören ganz zu dem Clip, in dem sie beginnen.
pub(crate) const STANDBILD: Zeit = Zeit(100_000);

/// Alles am Bild, was gleich sein muss, damit Stücke ohne neues Rechnen in eine Datei passen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bildformat {
    /// Name bei FFmpeg, etwa `h264` oder `hevc`
    pub codec: String,
    /// Größe, wie sie gespeichert ist, also vor dem Drehen
    pub breite: u32,
    pub hoehe: u32,
    pub punktformat: String,
    /// Seitenverhältnis eines Bildpunkts
    pub punktverhaeltnis: (u32, u32),
    /// Drehung im Uhrzeigersinn beim Anzeigen: 0, 90, 180 oder 270 Grad
    pub drehung: u16,
    pub farbraum: Farbraum,
    pub halbbilder: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Farbraum {
    pub bereich: Option<String>,
    pub primaerfarben: Option<String>,
    pub kennlinie: Option<String>,
    pub matrix: Option<String>,
}

impl Bildformat {
    /// Größe beim Anzeigen: gedreht und mit quadratischen Bildpunkten.
    pub fn angezeigt(&self) -> (u32, u32) {
        let (oben, unten) = self.punktverhaeltnis;
        let breite = (self.breite as f64 * oben as f64 / unten as f64).round() as u32;
        if self.drehung % 180 == 90 {
            (self.hoehe, breite)
        } else {
            (breite, self.hoehe)
        }
    }

    pub fn zehn_bit(&self) -> bool {
        ["10le", "10be", "12le", "12be"].iter().any(|ende| self.punktformat.ends_with(ende))
            || self.punktformat == "p010"
    }

    pub fn hdr(&self) -> bool {
        matches!(self.farbraum.kennlinie.as_deref(), Some("smpte2084" | "arib-std-b67"))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tonformat {
    /// Nummer des Datenstroms in der Datei
    pub strom: u32,
    pub kanaele: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paket {
    pub pts: i64,
    pub groesse: u32,
    pub schluessel: bool,
}

/// Alle Bilder der Datei. Die Pakete stehen in der Reihenfolge der Datei, `anzeige` in der Reihenfolge beim Abspielen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bildverzeichnis {
    pub zeitbasis: Zeitbasis,
    pub pakete: Vec<Paket>,
    anzeige: Vec<i64>,
    ende: i64,
    schnittstellen: Vec<usize>,
}

impl Bildverzeichnis {
    pub fn neu(zeitbasis: Zeitbasis, pakete: Vec<Paket>, letzte_dauer: i64) -> Bildverzeichnis {
        let mut anzeige: Vec<i64> = pakete.iter().map(|p| p.pts).collect();
        anzeige.sort_unstable();
        // Ohne Angabe zur Dauer des letzten Bildes gilt der Abstand zum vorletzten.
        let abstand = match anzeige.as_slice() {
            [.., a, b] => b - a,
            _ => 1,
        };
        let ende =
            anzeige.last().map_or(0, |letztes| letztes + if letzte_dauer > 0 { letzte_dauer } else { abstand.max(1) });
        let schnittstellen = schnittstellen(&pakete);
        Bildverzeichnis { zeitbasis, pakete, anzeige, ende, schnittstellen }
    }

    pub fn anzahl(&self) -> usize {
        self.anzeige.len()
    }

    /// Beginn eines Bildes in Ticks; für die Zahl hinter dem letzten Bild das Ende der Datei.
    pub fn beginn(&self, bild: usize) -> i64 {
        self.anzeige.get(bild).copied().unwrap_or(self.ende)
    }

    /// Bilder, die ab `von` und vor `bis` beginnen. `nullpunkt` ist die Zeit der Datei, die als 0 gilt.
    pub fn bereich(&self, nullpunkt: Zeit, von: Zeit, bis: Zeit) -> Range<usize> {
        let vor = |grenze: Zeit| self.anzeige.partition_point(|t| self.zeitbasis.zeit(*t) - nullpunkt < grenze);
        vor(von)..vor(bis)
    }

    /// Bilder, vor denen sich ohne neues Rechnen schneiden lässt, dazu das Ende der Datei. An diesen Stellen stimmen
    /// die Reihenfolge der Datei und die beim Abspielen überein: Bild `n` ist auch Paket `n`.
    pub fn schnittstellen(&self) -> &[usize] {
        &self.schnittstellen
    }
}

/// Ein Schlüsselbild taugt nur, wenn kein späteres Paket ein früheres Bild trägt und umgekehrt. Sonst fehlten dem
/// Stück Bilder, die auf das vorige zurückgreifen (offene Bildgruppen, bei HEVC verbreitet).
fn schnittstellen(pakete: &[Paket]) -> Vec<usize> {
    let mut kleinste_danach = vec![i64::MAX; pakete.len() + 1];
    for (i, p) in pakete.iter().enumerate().rev() {
        kleinste_danach[i] = kleinste_danach[i + 1].min(p.pts);
    }
    let mut groesste_davor = i64::MIN;
    let mut stellen = Vec::new();
    for (i, p) in pakete.iter().enumerate() {
        if p.schluessel && groesste_davor < p.pts && p.pts < kleinste_danach[i + 1] {
            stellen.push(i);
        }
        groesste_davor = groesste_davor.max(p.pts);
    }
    stellen.push(pakete.len());
    stellen
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Quelldatei {
    pub pfad: PathBuf,
    /// Nummer des Bildstroms in der Datei
    pub strom: u32,
    pub bild: Bildformat,
    pub ton: Option<Tonformat>,
    pub verzeichnis: Bildverzeichnis,
    /// Zeit der Datei, die beim Abspielen als 0 gilt
    pub nullpunkt: Zeit,
    /// Ob sich der Behälter bildgenau anspringen lässt; nur dann wird kopiert.
    pub springbar: bool,
}

impl Quelldatei {
    /// Wo der Ton liegt, falls es einen gibt
    pub fn tonort(&self) -> Option<Tonort<'_>> {
        self.ton.as_ref().map(|t| Tonort { pfad: &self.pfad, strom: t.strom, nullpunkt: self.nullpunkt })
    }

    pub fn dauer(&self) -> Zeit {
        self.verzeichnis.zeitbasis.zeit(self.verzeichnis.ende) - self.nullpunkt
    }

    /// Beginn eines Bildes in Zeit der Quelle.
    pub fn beginn(&self, bild: usize) -> Zeit {
        self.verzeichnis.zeitbasis.zeit(self.verzeichnis.beginn(bild)) - self.nullpunkt
    }

    /// Nummer des Bildes, das zu dieser Zeit zu sehen ist; davor das erste, danach das letzte.
    pub fn bild_bei(&self, zeit: Zeit) -> usize {
        self.verzeichnis.bereich(self.nullpunkt, zeit, zeit + Zeit(1)).end.saturating_sub(1)
    }

    /// Eine Zeit, deren Bild sich schnell lesen lässt: das Schlüsselbild davor, wenn es höchstens so weit weg ist, sonst
    /// die Zeit selbst.
    pub fn schnell_lesbar(&self, zeit: Zeit, spielraum: Zeit) -> Zeit {
        let davor = self.verzeichnis.pakete[..=self.bild_bei(zeit)].iter().rposition(|p| p.schluessel);
        davor.map(|bild| self.beginn(bild)).filter(|beginn| zeit - *beginn <= spielraum).unwrap_or(zeit)
    }

    /// Die nächste Stelle, an der sich schneiden lässt: der Beginn eines Bildes, das Ende des Videos oder mitten in einem
    /// Standbild.
    pub fn einrasten(&self, zeit: Zeit) -> Zeit {
        let bild = self.bild_bei(zeit);
        let (davor, danach) = (self.beginn(bild), self.beginn(bild + 1));
        if danach - davor > STANDBILD {
            if danach - zeit > STANDBILD {
                zeit.max(davor)
            } else {
                danach
            }
        } else if zeit - davor <= danach - zeit {
            davor
        } else {
            danach
        }
    }

    /// Liest Format und Bildverzeichnis. Bei langen Videos dauert das einige Sekunden, die ganze Datei wird durchgesehen.
    pub fn lesen(werkzeuge: &Werkzeuge, pfad: &Path, steuerung: &Steuerung) -> Ergebnis<Quelldatei> {
        let nicht_lesbar = |grund: String| Fehler::NichtLesbar { pfad: pfad.to_path_buf(), grund };
        let probe = probe(werkzeuge, pfad, steuerung)?;
        let bild = probe
            .streams
            .iter()
            .find(|s| s.codec_type.as_deref() == Some("video") && s.disposition.attached_pic == 0)
            .ok_or_else(|| nicht_lesbar("Die Datei enthält kein Bild.".into()))?;
        let verzeichnis = verzeichnis(werkzeuge, pfad, bild, steuerung)?;
        if verzeichnis.anzahl() == 0 {
            return Err(nicht_lesbar("Die Datei enthält kein einziges Bild.".into()));
        }
        Ok(Quelldatei {
            pfad: pfad.to_path_buf(),
            strom: bild.index,
            bild: bildformat(bild).ok_or_else(|| nicht_lesbar("Bildgröße oder Codec sind unbekannt.".into()))?,
            ton: probe.ton().map(|s| Tonformat { strom: s.index, kanaele: s.channels.unwrap_or(2) }),
            verzeichnis,
            nullpunkt: probe.format.nullpunkt(),
            springbar: probe.format.isomedien() || probe.format.ist("matroska"),
        })
    }
}

#[derive(Deserialize)]
struct Probe {
    streams: Vec<Strom>,
    format: Format,
}

impl Probe {
    /// Der erste Datenstrom, der Ton enthält
    fn ton(&self) -> Option<&Strom> {
        self.streams.iter().find(|s| s.codec_type.as_deref() == Some("audio") && s.channels.unwrap_or(0) > 0)
    }
}

#[derive(Deserialize)]
struct Format {
    format_name: Option<String>,
    start_time: Option<String>,
}

impl Format {
    fn ist(&self, name: &str) -> bool {
        self.format_name.as_deref().unwrap_or_default().split(',').any(|n| n == name)
    }

    fn isomedien(&self) -> bool {
        self.ist("mp4") || self.ist("mov")
    }

    /// MP4 und MOV zählen ab ihrem eigenen Anfang, andere Behälter ab dem ersten Datenstrom.
    fn nullpunkt(&self) -> Zeit {
        match self.start_time.as_deref().and_then(|t| t.parse().ok()) {
            Some(beginn) if !self.isomedien() => Zeit::aus_sekunden(beginn),
            _ => Zeit::NULL,
        }
    }
}

#[derive(Deserialize)]
struct Strom {
    index: u32,
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    pix_fmt: Option<String>,
    sample_aspect_ratio: Option<String>,
    field_order: Option<String>,
    color_range: Option<String>,
    color_primaries: Option<String>,
    color_transfer: Option<String>,
    color_space: Option<String>,
    time_base: Option<String>,
    channels: Option<u32>,
    #[serde(default)]
    disposition: Disposition,
    #[serde(default)]
    side_data_list: Vec<Beigabe>,
}

#[derive(Default, Deserialize)]
struct Disposition {
    #[serde(default)]
    attached_pic: u8,
}

#[derive(Deserialize)]
struct Beigabe {
    rotation: Option<f64>,
}

fn probe(werkzeuge: &Werkzeuge, pfad: &Path, steuerung: &Steuerung) -> Ergebnis<Probe> {
    if !pfad.is_file() {
        return Err(Fehler::DateiFehlt(pfad.to_path_buf()));
    }
    let nicht_lesbar = |grund: String| Fehler::NichtLesbar { pfad: pfad.to_path_buf(), grund };
    let mut befehl = werkzeuge.ffprobe();
    befehl.args(["-show_streams", "-show_format", "-of", "json"]).arg(als_datei(pfad));
    let mut text = String::new();
    let gelesen = zeilen(befehl, steuerung, |zeile| {
        text.push_str(zeile);
        Ok(())
    });
    gelesen.map_err(|e| match e {
        Fehler::Programm { meldung, .. } => nicht_lesbar(meldung),
        sonst => sonst,
    })?;
    serde_json::from_str(&text).map_err(|e| nicht_lesbar(e.to_string()))
}

/// Liest eine Datei der Tonspur. Die Länge kommt aus den Paketen; was im Kopf steht, ist oft nur geschätzt.
pub(crate) fn tondatei_lesen(werkzeuge: &Werkzeuge, pfad: &Path, steuerung: &Steuerung) -> Ergebnis<Tondatei> {
    let nicht_lesbar = |grund: &str| Fehler::NichtLesbar { pfad: pfad.to_path_buf(), grund: grund.into() };
    let probe = probe(werkzeuge, pfad, steuerung)?;
    let ton = probe.ton().ok_or_else(|| nicht_lesbar("Die Datei enthält keinen Ton."))?;
    let mut befehl = werkzeuge.ffprobe();
    befehl
        .args(["-select_streams", &ton.index.to_string(), "-show_entries", "packet=pts_time,duration_time"])
        .args(["-of", "csv=p=0"])
        .arg(als_datei(pfad));
    let mut ende = 0f64;
    zeilen(befehl, steuerung, |zeile| {
        let mut felder = zeile.split(',').map(|f| f.parse::<f64>());
        if let (Some(Ok(beginn)), Some(Ok(dauer))) = (felder.next(), felder.next()) {
            ende = ende.max(beginn + dauer);
        }
        Ok(())
    })?;
    let nullpunkt = probe.format.nullpunkt();
    let dauer = Zeit::aus_sekunden(ende) - nullpunkt;
    if dauer <= Zeit::NULL {
        return Err(nicht_lesbar("Die Datei enthält keinen Ton."));
    }
    Ok(Tondatei {
        pfad: pfad.to_path_buf(),
        strom: ton.index,
        codec: ton.codec_name.clone().unwrap_or_default(),
        kanaele: ton.channels.unwrap_or(2),
        dauer,
        nullpunkt,
    })
}

fn bildformat(strom: &Strom) -> Option<Bildformat> {
    let punktverhaeltnis = strom
        .sample_aspect_ratio
        .as_deref()
        .and_then(|t| t.split_once(':'))
        .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
        .filter(|(a, b)| *a > 0 && *b > 0)
        .unwrap_or((1, 1));
    // ffprobe nennt die Drehung gegen den Uhrzeigersinn, iPhone-Videos im Hochformat haben dort -90.
    let gegen = strom.side_data_list.iter().find_map(|b| b.rotation).unwrap_or(0.0).round() as i32;
    let bekannt = |wert: &Option<String>| wert.clone().filter(|w| w != "unknown" && w != "reserved");
    Some(Bildformat {
        codec: strom.codec_name.clone()?,
        breite: strom.width.filter(|b| *b > 0)?,
        hoehe: strom.height.filter(|h| *h > 0)?,
        punktformat: strom.pix_fmt.clone()?,
        punktverhaeltnis,
        drehung: (-gegen).rem_euclid(360) as u16,
        farbraum: Farbraum {
            bereich: bekannt(&strom.color_range),
            primaerfarben: bekannt(&strom.color_primaries),
            kennlinie: bekannt(&strom.color_transfer),
            matrix: bekannt(&strom.color_space),
        },
        halbbilder: !matches!(strom.field_order.as_deref(), None | Some("progressive" | "unknown")),
    })
}

fn verzeichnis(werkzeuge: &Werkzeuge, pfad: &Path, strom: &Strom, steuerung: &Steuerung) -> Ergebnis<Bildverzeichnis> {
    let nicht_lesbar = |grund: &str| Fehler::NichtLesbar { pfad: pfad.to_path_buf(), grund: grund.into() };
    let zeitbasis =
        strom.time_base.as_deref().and_then(Zeitbasis::lesen).ok_or_else(|| nicht_lesbar("Die Zeitbasis fehlt."))?;
    let mut befehl = werkzeuge.ffprobe();
    befehl
        .args(["-fflags", "+genpts", "-select_streams", &strom.index.to_string(), "-show_packets"])
        .args(["-show_entries", "packet=pts,duration,size,flags", "-of", "compact=p=0"])
        .arg(als_datei(pfad));
    let mut pakete = Vec::new();
    let mut letztes = (i64::MIN, 0);
    zeilen(befehl, steuerung, |zeile| {
        if zeile.is_empty() {
            return Ok(());
        }
        let Some((paket, dauer, verworfen)) = paket_lesen(zeile) else {
            return Err(nicht_lesbar("Einem Bild fehlt die Zeitangabe."));
        };
        // Bilder vor dem Anfang der Bearbeitungsliste braucht nur der Decoder, sie werden nie gezeigt.
        if !verworfen {
            pakete.push(paket);
            letztes = letztes.max((paket.pts, dauer));
        }
        Ok(())
    })?;
    Ok(Bildverzeichnis::neu(zeitbasis, pakete, letztes.1))
}

/// Liest eine Zeile wie `pts=512|duration=512|size=1043|flags=K__`: Paket, Dauer und ob es verworfen wird.
fn paket_lesen(zeile: &str) -> Option<(Paket, i64, bool)> {
    let feld = |name: &str| {
        zeile.split('|').find_map(|teil| teil.split_once('=').filter(|(n, _)| *n == name).map(|(_, wert)| wert))
    };
    let flaggen = feld("flags").unwrap_or_default();
    let paket = Paket {
        pts: feld("pts")?.parse().ok()?,
        groesse: feld("size")?.parse().ok()?,
        schluessel: flaggen.contains('K'),
    };
    Some((paket, feld("duration").and_then(|d| d.parse().ok()).unwrap_or(0), flaggen.contains('D')))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASIS: Zeitbasis = Zeitbasis { zaehler: 1, nenner: 25 };

    fn verzeichnis(pakete: &[(i64, bool)]) -> Bildverzeichnis {
        let pakete = pakete.iter().map(|&(pts, schluessel)| Paket { pts, groesse: 1, schluessel }).collect();
        Bildverzeichnis::neu(BASIS, pakete, 1)
    }

    #[test]
    fn geschlossene_gruppen_lassen_sich_trennen() {
        let v = verzeichnis(&[(0, true), (2, false), (1, false), (3, true), (5, false), (4, false)]);
        assert_eq!(v.schnittstellen(), [0, 3, 6]);
    }

    #[test]
    fn offene_gruppe_ist_keine_schnittstelle() {
        // Bild 2 steht hinter dem Schlüsselbild 3, wird aber vorher gezeigt und greift auf die Gruppe davor zurück.
        let v = verzeichnis(&[(0, true), (1, false), (3, true), (2, false), (4, false)]);
        assert_eq!(v.schnittstellen(), [0, 5]);
    }

    #[test]
    fn bereich_nimmt_das_bild_an_der_grenze_nur_einmal() {
        let v = verzeichnis(&(0..50).map(|i| (i, i == 0)).collect::<Vec<_>>());
        let a = v.bereich(Zeit::NULL, Zeit(0), Zeit(400_000));
        let b = v.bereich(Zeit::NULL, Zeit(400_000), Zeit(800_000));
        assert_eq!((a, b), (0..10, 10..20));
        assert_eq!(v.bereich(Zeit(1_000_000), Zeit(0), Zeit(40_000)), 25..26);
        assert_eq!(v.beginn(50), 50);
    }

    #[test]
    fn paketzeilen() {
        let (paket, dauer, verworfen) = paket_lesen("pts=512|duration=N/A|size=1043|flags=KD_").unwrap();
        assert_eq!((paket, dauer, verworfen), (Paket { pts: 512, groesse: 1043, schluessel: true }, 0, true));
        assert!(paket_lesen("pts=N/A|duration=1|size=3|flags=___").is_none());
    }
}
