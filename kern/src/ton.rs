//! Eine Tonspur über alle Clips. Der Ton wird immer neu kodiert: AAC-Blöcke sind 21 ms lang, an jedem kopierten
//! Schnitt verschöbe sich der Ton gegen das Bild. So stimmt jeder Schnitt auf das Abtastmuster genau.

use crate::fehler::{Ergebnis, Fehler};
use crate::kodierer::Kodierer;
use crate::plan::{Quellen, Tonteil};
use crate::programm::{als_datei, Laufend};
use crate::rendern::Lauf;
use crate::schnittliste::LAUT_WIE_ORIGINAL;
use std::io::{Read, Write};
use std::path::Path;

const RATE: i64 = 48_000;
const BYTES_JE_WERT: usize = 4;
/// So viel früher beginnt das Lesen, damit der Decoder am Schnitt eingeschwungen ist.
const ANLAUF: f64 = 1.0;

/// Rechnet die Tonspur nach `ziel`. `false`, wenn keine der Quellen Ton hat.
pub(crate) fn rechnen(
    lauf: &Lauf,
    kodierer: &Kodierer,
    datenrate: u32,
    ziel: &Path,
    fertig: impl Fn(f64),
) -> Ergebnis<bool> {
    let Lauf { werkzeuge, plan, quellen, steuerung } = *lauf;
    let tonspuren = plan.ton.iter().filter_map(|a| quellen[&a.quelle].ton.as_ref());
    let Some(kanaele) = tonspuren.map(|t| if t.kanaele == 6 { 6 } else { t.kanaele.min(2) }).max() else {
        return Ok(false);
    };
    let mut befehl = werkzeuge.ffmpeg();
    befehl
        .args(["-f", "f32le", "-ar", &RATE.to_string(), "-ac", &kanaele.to_string(), "-i", "pipe:0"])
        .args(["-c:a", kodierer.ton()?, "-b:a", &format!("{datenrate}k"), "-f", "mp4"])
        .arg(als_datei(ziel));
    let mut ausgabe = Laufend::starten(befehl, true)?;
    let mut eingabe = ausgabe.eingabe();

    // Die Länge folgt der laufenden Summe, so summiert sich über viele Schnitte kein Rundungsfehler auf.
    let dauern = plan.ton.iter().map(|a| dauer(a, quellen));
    let gesamt: f64 = dauern.clone().sum();
    let mut zeit = 0.0;
    let mut proben = 0i64;
    for (teil, dauer) in plan.ton.iter().zip(dauern) {
        zeit += dauer;
        let bis = (zeit * RATE as f64).round() as i64;
        let laenge = (bis - proben) as usize * kanaele as usize * BYTES_JE_WERT;
        proben = bis;
        let geschrieben = teil_schreiben(lauf, teil, kanaele, laenge, &mut eingabe);
        // Ist der Kodierer gestorben, zählt seine Meldung und nicht die gebrochene Leitung.
        if let Err(Fehler::Datei { .. }) = geschrieben {
            drop(eingabe);
            ausgabe.abschliessen(steuerung)?;
            return Err(Fehler::Pruefung("Der Ton wurde nicht vollständig geschrieben.".into()));
        }
        geschrieben?;
        fertig(zeit / gesamt);
    }
    drop(eingabe);
    ausgabe.abschliessen(steuerung)?;
    Ok(true)
}

fn dauer(teil: &Tonteil, quellen: &Quellen) -> f64 {
    let basis = quellen[&teil.quelle].verzeichnis.zeitbasis;
    (teil.bis - teil.von) as f64 * basis.zaehler as f64 / basis.nenner as f64
}

/// Lauter als das Original kann übersteuern; der Begrenzer fängt nur die Spitzen ab und verschiebt nichts.
fn lautstaerke(prozent: u16) -> String {
    let faktor = prozent as f64 / LAUT_WIE_ORIGINAL as f64;
    match prozent {
        LAUT_WIE_ORIGINAL => String::new(),
        p if p < LAUT_WIE_ORIGINAL => format!(",volume={faktor}"),
        _ => format!(",volume={faktor},alimiter=limit=0.97:level=0:latency=1"),
    }
}

/// Schreibt genau `laenge` Bytes Ton: was die Quelle hergibt, danach Stille.
fn teil_schreiben(lauf: &Lauf, teil: &Tonteil, kanaele: u32, laenge: usize, ziel: &mut impl Write) -> Ergebnis<()> {
    let Lauf { werkzeuge, quellen, steuerung, .. } = *lauf;
    let quelle = &quellen[&teil.quelle];
    let mut offen = laenge;
    let mut puffer = vec![0u8; 1 << 16];
    let schreibfehler = Fehler::datei;
    if let Some(ton) = &quelle.ton {
        let beginn = quelle.verzeichnis.zeitbasis.zeit(teil.von).sekunden();
        let ende = beginn + dauer(teil, quellen);
        let mut befehl = werkzeuge.ffmpeg();
        if beginn - ANLAUF > quelle.nullpunkt.sekunden() {
            befehl.args(["-seek_timestamp", "1", "-noaccurate_seek", "-ss", &format!("{:.6}", beginn - ANLAUF)]);
        }
        // Fängt der Ton später an als der Abschnitt, füllt aresample vorn mit Stille auf.
        let mut filter = format!(
            "atrim=start={beginn:.6}:end={ende:.6},asetpts=PTS-{beginn:.6}/TB,aresample={RATE}:async=1:first_pts=0"
        );
        filter += &lautstaerke(teil.lautstaerke);
        befehl
            .arg("-copyts")
            .arg("-i")
            .arg(als_datei(&quelle.pfad))
            .args(["-map", &format!("0:{}", ton.strom), "-af", &filter, "-ac", &kanaele.to_string()])
            .args(["-t", &format!("{:.6}", ende - beginn), "-f", "f32le", "pipe:1"]);
        let mut laufend = Laufend::starten(befehl, false)?;
        let mut strom = laufend.ausgabe();
        while offen > 0 {
            steuerung.weiter()?;
            let platz = offen.min(puffer.len());
            let n = strom.read(&mut puffer[..platz]).map_err(schreibfehler(&quelle.pfad))?;
            if n == 0 {
                break;
            }
            ziel.write_all(&puffer[..n]).map_err(schreibfehler(&quelle.pfad))?;
            offen -= n;
        }
        if offen > 0 {
            laufend.abschliessen(steuerung)?;
        }
    }
    puffer.fill(0);
    while offen > 0 {
        steuerung.weiter()?;
        let n = offen.min(puffer.len());
        ziel.write_all(&puffer[..n]).map_err(schreibfehler(&quelle.pfad))?;
        offen -= n;
    }
    Ok(())
}
