//! Schreibt aus Stücken eine Datei. Das Verzeichnis steht vorn, damit das Abspielen sofort beginnt; Bild und Ton
//! liegen abwechselnd, damit beim Abspielen nichts hin und her springt.

use super::kasten::{kasten, voller_kasten};
use super::lesen::{Probe, Spur};
use crate::fehler::{Ergebnis, Fehler};
use crate::schnittliste::Behaelter;
use crate::steuerung::Steuerung;
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// So viele Blöcke Bild je Sekunde, dazwischen liegt der passende Ton.
const BLOECKE_JE_SEKUNDE: i64 = 2;
const PUFFER: usize = 1 << 20;

pub(crate) struct Bildstueck {
    pub datei: PathBuf,
    pub spur: Spur,
    /// Wann jedes Bild gezeigt wird, im Takt der Ausgabe, in der Reihenfolge der Datei
    pub zeiten: Vec<i64>,
}

pub(crate) struct Bildspur {
    pub stuecke: Vec<Bildstueck>,
    pub takt: u32,
    pub dauer: i64,
    pub breite: u32,
    pub hoehe: u32,
    pub punktverhaeltnis: (u32, u32),
    /// Im Uhrzeigersinn
    pub drehung: u16,
}

pub(crate) struct Tonspur {
    pub datei: PathBuf,
    pub spur: Spur,
}

pub(crate) struct Film {
    pub bild: Bildspur,
    pub ton: Option<Tonspur>,
    pub behaelter: Behaelter,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Herkunft {
    /// Nummer des Bildstücks
    Bild(usize),
    Ton,
}

/// Proben, die in der Datei beieinander liegen.
struct Block {
    herkunft: Herkunft,
    proben: Range<usize>,
}

impl Film {
    fn quelle(&self, herkunft: Herkunft) -> (&Path, &Spur) {
        match (herkunft, &self.ton) {
            (Herkunft::Bild(nummer), _) => (&self.bild.stuecke[nummer].datei, &self.bild.stuecke[nummer].spur),
            (Herkunft::Ton, Some(ton)) => (&ton.datei, &ton.spur),
            (Herkunft::Ton, None) => unreachable!("ohne Tonspur entsteht kein Tonblock"),
        }
    }

    fn proben(&self, block: &Block) -> &[Probe] {
        &self.quelle(block.herkunft).1.proben[block.proben.clone()]
    }

    fn groesse(&self, block: &Block) -> u64 {
        self.proben(block).iter().map(|p| u64::from(p.groesse)).sum()
    }
}

/// Wie viele Bytes die Datei des Films haben wird, genau.
pub(crate) fn groesse(film: &Film) -> u64 {
    let bloecke = bloecke(film);
    let daten: u64 = bloecke.iter().map(|b| film.groesse(b)).sum();
    (vorspann(film).len() + verzeichnis(film, &bloecke, 0).len() + 16) as u64 + daten
}

fn vorspann(film: &Film) -> Vec<u8> {
    let marke: &[u8] = match film.behaelter {
        Behaelter::Mp4 => b"isom\0\0\x02\0isomiso2mp41",
        Behaelter::Mov => b"qt  \0\0\x02\0qt  ",
    };
    kasten(b"ftyp", &[marke])
}

/// Schreibt den Film. `fertig` erfährt den Anteil der geschriebenen Daten.
pub(crate) fn schreiben(film: &Film, ziel: &Path, steuerung: &Steuerung, fertig: impl Fn(f64)) -> Ergebnis<()> {
    let bloecke = bloecke(film);
    let kopf = vorspann(film);
    // Die Länge des Verzeichnisses hängt nicht von den Orten darin ab: einmal bauen, um sie zu kennen.
    let daten_ab = (kopf.len() + verzeichnis(film, &bloecke, 0).len() + 16) as u64;
    let gesamt: u64 = bloecke.iter().map(|b| film.groesse(b)).sum();

    let mut aus = BufWriter::with_capacity(PUFFER, File::create(ziel).map_err(Fehler::datei(ziel))?);
    let vorspann =
        [&kopf[..], &verzeichnis(film, &bloecke, daten_ab), &[0, 0, 0, 1], b"mdat", &(gesamt + 16).to_be_bytes()];
    aus.write_all(&vorspann.concat()).map_err(Fehler::datei(ziel))?;

    // Offen sind nur das laufende Bildstück und der Ton: Hunderte Schnitte brauchen keine hundert offenen Dateien.
    let mut offen: [Option<(Herkunft, BufReader<File>)>; 2] = [None, None];
    let mut geschrieben = 0u64;
    for block in &bloecke {
        steuerung.weiter()?;
        let (pfad, _) = film.quelle(block.herkunft);
        let platz = &mut offen[usize::from(block.herkunft == Herkunft::Ton)];
        if platz.as_ref().is_none_or(|(herkunft, _)| *herkunft != block.herkunft) {
            let datei = File::open(pfad).map_err(Fehler::datei(pfad))?;
            *platz = Some((block.herkunft, BufReader::with_capacity(PUFFER, datei)));
        }
        let (_, leser) = platz.as_mut().expect("eben geöffnet");
        for probe in film.proben(block) {
            let hier = leser.stream_position().map_err(Fehler::datei(pfad))?;
            leser.seek_relative(probe.ort as i64 - hier as i64).map_err(Fehler::datei(pfad))?;
            let laenge = u64::from(probe.groesse);
            let kopiert = std::io::copy(&mut leser.by_ref().take(laenge), &mut aus).map_err(Fehler::datei(ziel))?;
            if kopiert != laenge {
                return Err(Fehler::Pruefung("Ein Zwischenstück ist kürzer als sein Verzeichnis.".into()));
            }
            geschrieben += laenge;
        }
        fertig(geschrieben as f64 / gesamt.max(1) as f64);
    }
    let datei = aus.into_inner().map_err(|e| Fehler::Datei { pfad: ziel.into(), grund: e.into_error() })?;
    datei.sync_all().map_err(Fehler::datei(ziel))
}

/// Teilt Bild und Ton in Blöcke, die sich abwechseln. Ein Block bleibt immer in einem Stück, denn die
/// Formatbeschreibung gilt je Block.
fn bloecke(film: &Film) -> Vec<Block> {
    let takt = i64::from(film.bild.takt);
    let mut ton = Tonverteiler::neu(film.ton.as_ref().map(|t| &t.spur));
    let mut bloecke = Vec::new();
    for (nummer, stueck) in film.bild.stuecke.iter().enumerate() {
        let abschnitt = |probe: usize| stueck.zeiten[probe] * BLOECKE_JE_SEKUNDE / takt;
        let mut beginn = 0;
        for probe in 1..=stueck.zeiten.len() {
            let voll = probe == stueck.zeiten.len() || abschnitt(probe) > abschnitt(beginn);
            if voll {
                bloecke.push(Block { herkunft: Herkunft::Bild(nummer), proben: beginn..probe });
                bloecke.extend(ton.bis(stueck.zeiten[probe - 1] as f64 / takt as f64));
                beginn = probe;
            }
        }
    }
    bloecke.extend(ton.bis(f64::INFINITY));
    bloecke
}

/// Gibt die Tonproben der Reihe nach aus, jeweils bis zu einer Zeit.
struct Tonverteiler<'a> {
    spur: Option<&'a Spur>,
    naechste: usize,
}

impl<'a> Tonverteiler<'a> {
    fn neu(spur: Option<&'a Spur>) -> Self {
        Tonverteiler { spur, naechste: 0 }
    }

    fn bis(&mut self, sekunden: f64) -> Option<Block> {
        let spur = self.spur?;
        let vor = |p: &Probe| (p.zeigen - spur.medienbeginn) as f64 / f64::from(spur.takt) <= sekunden;
        let anzahl = spur.proben[self.naechste..].iter().take_while(|p| vor(p)).count();
        let proben = self.naechste..self.naechste + anzahl;
        self.naechste = proben.end;
        (!proben.is_empty()).then_some(Block { herkunft: Herkunft::Ton, proben })
    }
}

/// Alles, was eine Spur von der anderen unterscheidet.
struct Spurangaben<'a> {
    nummer: u32,
    takt: u32,
    /// Länge der gezeigten Strecke im Takt des Films
    dauer: i64,
    medienbeginn: i64,
    kennungen: SpurKopf<'a>,
    beschreibungen: Vec<&'a [u8]>,
    dauern: Vec<u32>,
    versaetze: Option<Vec<u32>>,
    schluessel: Option<Vec<u32>>,
}

struct SpurKopf<'a> {
    art: &'a [u8; 4],
    name: &'a [u8],
    medienkopf: Vec<u8>,
    lautstaerke: u16,
    matrix: [i32; 9],
    groesse: (u32, u32),
}

fn verzeichnis(film: &Film, bloecke: &[Block], daten_ab: u64) -> Vec<u8> {
    let takt = film.bild.takt;
    let mut spuren = vec![spur(&bildangaben(&film.bild), film, bloecke, daten_ab)];
    if let Some(ton) = &film.ton {
        spuren.push(spur(&tonangaben(&ton.spur, film.bild.dauer), film, bloecke, daten_ab));
    }
    let film_kopf = [
        &[0u8; 16][..],
        &takt.to_be_bytes(),
        &film.bild.dauer.to_be_bytes(),
        &0x0001_0000u32.to_be_bytes(),
        &0x0100u16.to_be_bytes(),
        &[0; 10],
        &matrix_bytes(&matrix(0, 0, 0)),
        &[0; 24],
        &(spuren.len() as u32 + 1).to_be_bytes(),
    ]
    .concat();
    let mut teile = voller_kasten(b"mvhd", 1, 0, &[&film_kopf]);
    spuren.iter().for_each(|s| teile.extend(s));
    kasten(b"moov", &[&teile])
}

fn bildangaben(bild: &Bildspur) -> Spurangaben<'_> {
    // Entpackt wird in der Reihenfolge der Datei, gezeigt nach `zeiten`. Als Uhr zum Entpacken dienen die sortierten
    // Zeiten, um `vorlauf` vorverlegt, damit kein Bild gezeigt werden muss, bevor es entpackt ist.
    let zeiten: Vec<i64> = bild.stuecke.iter().flat_map(|s| &s.zeiten).copied().collect();
    let mut uhr = zeiten.clone();
    uhr.sort_unstable();
    let vorlauf = uhr.iter().zip(&zeiten).map(|(u, z)| u - z).max().unwrap_or(0);
    let danach = uhr.iter().skip(1).chain(std::iter::once(&bild.dauer));
    let schluessel = bild.stuecke.iter().flat_map(|s| &s.spur.proben).enumerate();
    let (breite, hoehe) = (bild.breite, bild.hoehe);
    let gezeigt = (u64::from(breite) * u64::from(bild.punktverhaeltnis.0) / u64::from(bild.punktverhaeltnis.1)) as u32;
    Spurangaben {
        nummer: 1,
        takt: bild.takt,
        dauer: bild.dauer,
        medienbeginn: vorlauf,
        kennungen: SpurKopf {
            art: b"vide",
            name: b"VideoHandler\0",
            medienkopf: voller_kasten(b"vmhd", 0, 1, &[&[0; 8]]),
            lautstaerke: 0,
            matrix: matrix(bild.drehung, gezeigt, hoehe),
            groesse: (gezeigt, hoehe),
        },
        beschreibungen: bild.stuecke.iter().map(|s| &s.spur.beschreibung[..]).collect(),
        dauern: uhr.iter().zip(danach).map(|(a, b)| (b - a) as u32).collect(),
        versaetze: Some(uhr.iter().zip(&zeiten).map(|(u, z)| (z - u + vorlauf) as u32).collect()),
        schluessel: Some(schluessel.filter(|(_, p)| p.schluessel).map(|(i, _)| i as u32 + 1).collect()),
    }
}

fn tonangaben(spur: &Spur, dauer: i64) -> Spurangaben<'_> {
    Spurangaben {
        nummer: 2,
        takt: spur.takt,
        dauer,
        medienbeginn: spur.medienbeginn,
        kennungen: SpurKopf {
            art: b"soun",
            name: b"SoundHandler\0",
            medienkopf: voller_kasten(b"smhd", 0, 0, &[&[0; 4]]),
            lautstaerke: 0x0100,
            matrix: matrix(0, 0, 0),
            groesse: (0, 0),
        },
        beschreibungen: vec![&spur.beschreibung],
        dauern: spur.proben.iter().map(|p| p.dauer).collect(),
        versaetze: None,
        schluessel: None,
    }
}

fn spur(angaben: &Spurangaben, film: &Film, bloecke: &[Block], daten_ab: u64) -> Vec<u8> {
    let kopf = &angaben.kennungen;
    let spurkopf = [
        &[0u8; 16][..],
        &angaben.nummer.to_be_bytes(),
        &[0; 4],
        &angaben.dauer.to_be_bytes(),
        &[0; 12],
        &kopf.lautstaerke.to_be_bytes(),
        &[0; 2],
        &matrix_bytes(&kopf.matrix),
        &(kopf.groesse.0 << 16).to_be_bytes(),
        &(kopf.groesse.1 << 16).to_be_bytes(),
    ]
    .concat();
    let strecke = [
        &1u32.to_be_bytes()[..],
        &angaben.dauer.to_be_bytes(),
        &angaben.medienbeginn.to_be_bytes(),
        &0x0001_0000u32.to_be_bytes(),
    ]
    .concat();
    let mediendauer: i64 = angaben.dauern.iter().map(|d| i64::from(*d)).sum();
    // Hinter Takt und Dauer steht die Sprache, 0x55C4 heißt unbestimmt.
    let medienkopf =
        [&[0u8; 16][..], &angaben.takt.to_be_bytes(), &mediendauer.to_be_bytes(), &[0x55, 0xC4, 0, 0]].concat();
    let handhabung = [&[0u8; 4][..], kopf.art, &[0; 12], kopf.name].concat();
    let hier = voller_kasten(b"url ", 0, 1, &[]);
    let datenort = kasten(b"dinf", &[&voller_kasten(b"dref", 0, 0, &[&1u32.to_be_bytes(), &hier])]);
    let tabellen = tabellen(angaben, film, bloecke, daten_ab);
    kasten(
        b"trak",
        &[
            &voller_kasten(b"tkhd", 1, 3, &[&spurkopf]),
            &kasten(b"edts", &[&voller_kasten(b"elst", 1, 0, &[&strecke])]),
            &kasten(
                b"mdia",
                &[
                    &voller_kasten(b"mdhd", 1, 0, &[&medienkopf]),
                    &voller_kasten(b"hdlr", 0, 0, &[&handhabung]),
                    &kasten(b"minf", &[&kopf.medienkopf, &datenort, &tabellen]),
                ],
            ),
        ],
    )
}

fn tabellen(angaben: &Spurangaben, film: &Film, bloecke: &[Block], daten_ab: u64) -> Vec<u8> {
    let ist_ton = angaben.kennungen.art == b"soun";
    let mut ort = daten_ab;
    let mut orte: Vec<u8> = Vec::new();
    let mut gruppen: Vec<[u32; 3]> = Vec::new();
    let mut groessen: Vec<u8> = Vec::new();
    let mut anzahl = 0u32;
    for block in bloecke {
        if (block.herkunft == Herkunft::Ton) == ist_ton {
            anzahl += 1;
            orte.extend(ort.to_be_bytes());
            groessen.extend(film.proben(block).iter().flat_map(|p| p.groesse.to_be_bytes()));
            let beschreibung = if let Herkunft::Bild(nummer) = block.herkunft { nummer as u32 + 1 } else { 1 };
            let inhalt = [block.proben.len() as u32, beschreibung];
            if gruppen.last().is_none_or(|g| g[1..] != inhalt) {
                gruppen.push([anzahl, inhalt[0], inhalt[1]]);
            }
        }
        ort += film.groesse(block);
    }
    let gruppen: Vec<u8> =
        zahl(gruppen.len()).into_iter().chain(gruppen.iter().flatten().flat_map(|w| w.to_be_bytes())).collect();
    let beschreibungen = angaben.beschreibungen.concat();
    let mut teile = vec![
        voller_kasten(b"stsd", 0, 0, &[&zahl(angaben.beschreibungen.len()), &beschreibungen]),
        voller_kasten(b"stts", 0, 0, &[&laeufe(&angaben.dauern)]),
        voller_kasten(b"stsc", 0, 0, &[&gruppen]),
        voller_kasten(b"stsz", 0, 0, &[&[0; 4], &zahl(groessen.len() / 4), &groessen]),
        voller_kasten(b"co64", 0, 0, &[&zahl(anzahl as usize), &orte]),
    ];
    if let Some(versaetze) = angaben.versaetze.as_ref().filter(|v| v.iter().any(|w| *w != 0)) {
        teile.push(voller_kasten(b"ctts", 0, 0, &[&laeufe(versaetze)]));
    }
    if let Some(schluessel) = &angaben.schluessel {
        let nummern: Vec<u8> = schluessel.iter().flat_map(|n| n.to_be_bytes()).collect();
        teile.push(voller_kasten(b"stss", 0, 0, &[&zahl(schluessel.len()), &nummern]));
    }
    kasten(b"stbl", &[&teile.concat()])
}

fn zahl(anzahl: usize) -> [u8; 4] {
    (anzahl as u32).to_be_bytes()
}

/// Gleiche Werte hintereinander als "wie oft, welcher Wert", mit der Zahl der Läufe davor.
fn laeufe(werte: &[u32]) -> Vec<u8> {
    let mut laeufe: Vec<[u32; 2]> = Vec::new();
    for wert in werte {
        match laeufe.last_mut() {
            Some([wie_oft, letzter]) if letzter == wert => *wie_oft += 1,
            _ => laeufe.push([1, *wert]),
        }
    }
    zahl(laeufe.len()).into_iter().chain(laeufe.iter().flatten().flat_map(|w| w.to_be_bytes())).collect()
}

/// Abbildung beim Anzeigen: Drehung im Uhrzeigersinn, danach zurück in den sichtbaren Bereich geschoben.
fn matrix(drehung: u16, breite: u32, hoehe: u32) -> [i32; 9] {
    const EINS: i32 = 1 << 16;
    let (b, h) = (breite as i32 * EINS, hoehe as i32 * EINS);
    let (a, c, d, e, x, y) = match drehung {
        90 => (0, EINS, -EINS, 0, h, 0),
        180 => (-EINS, 0, 0, -EINS, b, h),
        270 => (0, -EINS, EINS, 0, 0, b),
        _ => (EINS, 0, 0, EINS, 0, 0),
    };
    [a, c, 0, d, e, 0, x, y, 1 << 30]
}

fn matrix_bytes(matrix: &[i32; 9]) -> Vec<u8> {
    matrix.iter().flat_map(|w| w.to_be_bytes()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn laeufe_fassen_gleiche_werte_zusammen() {
        let erwartet: Vec<u8> = [2u32, 3, 7, 1, 9].iter().flat_map(|w| w.to_be_bytes()).collect();
        assert_eq!(laeufe(&[7, 7, 7, 9]), erwartet);
    }

    #[test]
    fn bilder_mit_vorgriff_werden_nie_vor_dem_entpacken_gezeigt() {
        let proben = |n: usize| vec![Probe { ort: 0, groesse: 1, dauer: 1, zeigen: 0, schluessel: true }; n];
        let stueck = |zeiten: &[i64]| Bildstueck {
            datei: "a".into(),
            spur: Spur { beschreibung: vec![1], takt: 25, medienbeginn: 0, proben: proben(zeiten.len()) },
            zeiten: zeiten.to_vec(),
        };
        let bild = Bildspur {
            stuecke: vec![stueck(&[0, 1]), stueck(&[2, 5, 4, 3])],
            takt: 25,
            dauer: 6,
            breite: 16,
            hoehe: 16,
            punktverhaeltnis: (1, 1),
            drehung: 0,
        };
        let a = bildangaben(&bild);
        assert_eq!((a.medienbeginn, a.dauern), (2, vec![1; 6]));
        assert_eq!(a.versaetze.unwrap(), [2, 2, 2, 4, 2, 0]);
    }
}
