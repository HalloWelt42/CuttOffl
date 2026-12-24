//! Liest aus einem Stück, das FFmpeg geschrieben hat, wo jedes Bild und jeder Tonblock liegt.

use super::kasten::{finden, kaesten, Leser};
use crate::fehler::{Ergebnis, Fehler};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Probe {
    pub ort: u64,
    pub groesse: u32,
    pub dauer: u32,
    /// Zeit beim Abspielen, im Takt der Spur
    pub zeigen: i64,
    pub schluessel: bool,
}

#[derive(Debug)]
pub(crate) struct Spur {
    /// Die Formatbeschreibung, wie sie in der Datei steht
    pub beschreibung: Vec<u8>,
    pub takt: u32,
    /// Ab hier wird die Spur gezeigt; davor liegt bei AAC der Vorlauf des Kodierers.
    pub medienbeginn: i64,
    pub proben: Vec<Probe>,
}

/// Liest die erste Spur der Art `vide` oder `soun`.
pub(crate) fn lesen(pfad: &Path, art: &[u8; 4]) -> Ergebnis<Spur> {
    let verzeichnis = verzeichnis(pfad).map_err(Fehler::datei(pfad))?;
    verzeichnis
        .as_deref()
        .and_then(|moov| {
            kaesten(moov)
                .filter(|(name, _)| name == b"trak")
                .find(|(_, trak)| finden(trak, &[b"mdia", b"hdlr"]).and_then(|h| h.get(8..12)) == Some(art))
        })
        .and_then(|(_, trak)| spur(trak))
        .ok_or_else(|| Fehler::Pruefung("Ein Zwischenstück ließ sich nicht lesen.".into()))
}

/// Holt den Kasten `moov`, ohne die Bilddaten zu laden.
fn verzeichnis(pfad: &Path) -> std::io::Result<Option<Vec<u8>>> {
    let mut datei = File::open(pfad)?;
    let ende = datei.metadata()?.len();
    let mut ort = 0;
    while ort + 8 <= ende {
        datei.seek(SeekFrom::Start(ort))?;
        let mut kopf = [0u8; 16];
        datei.read_exact(&mut kopf[..8])?;
        let (mut laenge, mut kopflaenge) = (u32::from_be_bytes(kopf[..4].try_into().unwrap()) as u64, 8);
        if laenge == 1 {
            datei.read_exact(&mut kopf[8..])?;
            (laenge, kopflaenge) = (u64::from_be_bytes(kopf[8..].try_into().unwrap()), 16);
        } else if laenge == 0 {
            laenge = ende - ort;
        }
        if laenge < kopflaenge || ort + laenge > ende {
            return Ok(None);
        }
        if &kopf[4..8] == b"moov" {
            let mut inhalt = vec![0; (laenge - kopflaenge) as usize];
            datei.read_exact(&mut inhalt)?;
            return Ok(Some(inhalt));
        }
        ort += laenge;
    }
    Ok(None)
}

fn spur(trak: &[u8]) -> Option<Spur> {
    let mut kopf = Leser(finden(trak, &[b"mdia", b"mdhd"])?);
    let fassung = kopf.fassung()?;
    kopf.breit(fassung)?;
    kopf.breit(fassung)?;
    let takt = kopf.u32()?;
    let tabellen = finden(trak, &[b"mdia", b"minf", b"stbl"])?;

    // Nach Fassung und Anzahl folgt die Beschreibung samt eigener Länge; je Stück gibt es genau eine.
    let beschreibung = finden(tabellen, &[b"stsd"])?.get(8..)?.to_vec();
    Some(Spur { beschreibung, takt, medienbeginn: medienbeginn(trak).unwrap_or(0), proben: proben(tabellen)? })
}

fn medienbeginn(trak: &[u8]) -> Option<i64> {
    let mut liste = Leser(finden(trak, &[b"edts", b"elst"])?);
    let fassung = liste.fassung()?;
    for _ in 0..liste.u32()? {
        liste.breit(fassung)?;
        let beginn = if fassung == 0 { liste.u32()? as i32 as i64 } else { liste.u64()? as i64 };
        liste.u32()?;
        // -1 steht für eine leere Strecke am Anfang.
        if beginn >= 0 {
            return Some(beginn);
        }
    }
    None
}

fn proben(tabellen: &[u8]) -> Option<Vec<Probe>> {
    let tabelle = |name: &[u8; 4]| -> Option<(u8, Leser)> {
        let mut leser = Leser(finden(tabellen, &[name])?);
        Some((leser.fassung()?, leser))
    };
    let (_, mut stsz) = tabelle(b"stsz")?;
    let (einheitlich, anzahl) = (stsz.u32()?, stsz.u32()? as usize);
    let groessen: Vec<u32> = if einheitlich > 0 {
        vec![einheitlich; anzahl]
    } else {
        (0..anzahl).map(|_| stsz.u32()).collect::<Option<_>>()?
    };

    let (_, mut stts) = tabelle(b"stts")?;
    let mut dauern = Vec::with_capacity(anzahl);
    for _ in 0..stts.u32()? {
        let (wie_oft, dauer) = (stts.u32()? as usize, stts.u32()?);
        dauern.extend(std::iter::repeat_n(dauer, wie_oft.min(anzahl - dauern.len())));
    }
    let mut versatz = vec![0i64; anzahl];
    if let Some((_, mut ctts)) = tabelle(b"ctts") {
        let mut platz = 0;
        for _ in 0..ctts.u32()? {
            // In Fassung 1 mit Vorzeichen; Fassung 0 kommt nie über i32 hinaus.
            let (wie_oft, wert) = (ctts.u32()? as usize, ctts.u32()? as i32 as i64);
            let bis = (platz + wie_oft).min(anzahl);
            versatz[platz..bis].fill(wert);
            platz = bis;
        }
    }
    let mut schluessel = vec![false; anzahl];
    match tabelle(b"stss") {
        Some((_, mut stss)) => {
            for _ in 0..stss.u32()? {
                *schluessel.get_mut((stss.u32()? as usize).checked_sub(1)?)? = true;
            }
        }
        None => schluessel.fill(true),
    }
    let orte = orte(&tabelle, &groessen)?;
    if dauern.len() != anzahl {
        return None;
    }
    let mut zeit = 0i64;
    let proben = (0..anzahl).map(|i| {
        let zeigen = zeit + versatz[i];
        zeit += i64::from(dauern[i]);
        Probe { ort: orte[i], groesse: groessen[i], dauer: dauern[i], zeigen, schluessel: schluessel[i] }
    });
    Some(proben.collect())
}

fn orte<'a>(tabelle: &impl Fn(&[u8; 4]) -> Option<(u8, Leser<'a>)>, groessen: &[u32]) -> Option<Vec<u64>> {
    let bloecke: Vec<u64> = match tabelle(b"stco") {
        Some((_, mut stco)) => (0..stco.u32()?).map(|_| stco.u32().map(u64::from)).collect::<Option<_>>()?,
        None => {
            let (_, mut co64) = tabelle(b"co64")?;
            (0..co64.u32()?).map(|_| co64.u64()).collect::<Option<_>>()?
        }
    };
    let (_, mut stsc) = tabelle(b"stsc")?;
    let gruppen: Vec<(usize, usize)> = (0..stsc.u32()?)
        .map(|_| {
            let (ab, je_block, _) = (stsc.u32()?, stsc.u32()?, stsc.u32()?);
            Some((ab as usize, je_block as usize))
        })
        .collect::<Option<_>>()?;
    let mut orte = Vec::with_capacity(groessen.len());
    let mut gruppe = 0;
    for (nummer, beginn) in bloecke.iter().enumerate() {
        while gruppen.get(gruppe + 1).is_some_and(|(ab, _)| *ab <= nummer + 1) {
            gruppe += 1;
        }
        let mut ort = *beginn;
        for _ in 0..gruppen.get(gruppe)?.1 {
            let Some(groesse) = groessen.get(orte.len()) else { break };
            orte.push(ort);
            ort += u64::from(*groesse);
        }
    }
    (orte.len() == groessen.len()).then_some(orte)
}
