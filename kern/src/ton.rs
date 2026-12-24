//! Eine Tonspur über alle Clips, dazu Musik und anderer Ton darunter. Der Ton wird immer neu kodiert: AAC-Blöcke sind
//! 21 ms lang, an jedem kopierten Schnitt verschöbe sich der Ton gegen das Bild. So stimmt jeder Schnitt auf das
//! Abtastmuster genau.

use crate::fehler::{Ergebnis, Fehler};
use crate::kodierer::Kodierer;
use crate::plan::{Quellen, Tonteil};
use crate::programm::{als_datei, Laufend, Werkzeuge};
use crate::rendern::Lauf;
use crate::schnittliste::{Ausgabe, Tonwahl, LAUT_WIE_ORIGINAL};
use crate::steuerung::Steuerung;
use crate::tonspur::{Tondatei, Tonstueck};
use crate::zeit::Zeit;
use std::io::{Read, Write};
use std::path::Path;
use std::process::ChildStdout;

const RATE: i64 = 48_000;
/// So viel früher beginnt das Lesen, damit der Decoder am Schnitt eingeschwungen ist.
const ANLAUF: f64 = 1.0;
/// So viele Abtastwerte je Kanal gehen in einem Zug durch das Mischen.
const BLOCK: usize = 8_192;
/// Fängt nur Spitzen ab und verschiebt nichts.
const BEGRENZER: &str = "alimiter=limit=0.97:level=0:latency=1";
/// Übliche Lautheit im Netz; der Filter rechnet mit 192 kHz und muss danach zurück.
const GLEICH_LAUT: &str = "loudnorm=I=-16:TP=-1.5:LRA=11,aresample=48000";

/// Ein Stück der Tonspur samt dem, was in seiner Datei steckt.
pub(crate) type Stuecke = [(Tonstueck, Tondatei)];

/// Rechnet die Tonspur nach `ziel`. `false`, wenn es nichts zu hören gibt.
pub(crate) fn rechnen(
    lauf: &Lauf,
    kodierer: &Kodierer,
    ausgabe: &Ausgabe,
    ziel: &Path,
    fertig: impl Fn(f64),
) -> Ergebnis<bool> {
    let Lauf { werkzeuge, plan, quellen, tonspur, steuerung } = *lauf;
    let aus_videos = plan.ton.iter().filter(|_| !plan.videoton_aus);
    let aus_videos = aus_videos.filter_map(|a| quellen[&a.quelle].ton.as_ref()).map(|t| t.kanaele);
    // Musik unter einem einkanaligen Video bleibt zweikanalig.
    let aus_tonspur = tonspur.iter().map(|(_, datei)| datei.kanaele.max(2));
    let Some(kanaele) = aus_videos.chain(aus_tonspur).map(|k| if k == 6 { 6 } else { k.min(2) }).max() else {
        return Ok(false);
    };
    let kanaele = if ausgabe.mono { 1 } else { kanaele };
    let mut befehl = werkzeuge.ffmpeg();
    befehl.args(["-f", "f32le", "-ar", &RATE.to_string(), "-ac", &kanaele.to_string(), "-i", "pipe:0"]);
    match ausgabe.ton {
        Tonwahl::GleichLaut => befehl.args(["-af", GLEICH_LAUT]),
        _ if !tonspur.is_empty() => befehl.args(["-af", BEGRENZER]),
        _ => &mut befehl,
    };
    befehl
        .args(["-c:a", kodierer.ton()?, "-b:a", &format!("{}k", ausgabe.ton_datenrate), "-f", "mp4"])
        .arg(als_datei(ziel));
    let mut kodieren = Laufend::starten(befehl, true)?;
    let kanaele = kanaele as usize;
    let mut mischer = Mischer {
        werkzeuge,
        steuerung,
        kanaele,
        ziel: kodieren.eingabe(),
        probe: 0,
        wartend: tonspur.iter().collect(),
        laufend: Vec::new(),
    };

    // Die Länge folgt der laufenden Summe, so summiert sich über viele Schnitte kein Rundungsfehler auf.
    let dauern = plan.ton.iter().map(|a| dauer(a, quellen));
    let gesamt: f64 = dauern.clone().sum();
    let mut zeit = 0.0;
    for (teil, dauer) in plan.ton.iter().zip(dauern) {
        zeit += dauer;
        let bis = (zeit * RATE as f64).round() as i64;
        let geschrieben = teil_schreiben(lauf, teil, bis, &mut mischer);
        // Ist der Kodierer gestorben, zählt seine Meldung und nicht die gebrochene Leitung.
        if let Err(Fehler::Datei { .. }) = geschrieben {
            drop(mischer);
            kodieren.abschliessen(steuerung)?;
            return Err(Fehler::Pruefung("Der Ton wurde nicht vollständig geschrieben.".into()));
        }
        geschrieben?;
        fertig(zeit / gesamt);
    }
    drop(mischer);
    kodieren.abschliessen(steuerung)?;
    Ok(true)
}

fn dauer(teil: &Tonteil, quellen: &Quellen) -> f64 {
    let basis = quellen[&teil.quelle].verzeichnis.zeitbasis;
    (teil.bis - teil.von) as f64 * basis.zaehler as f64 / basis.nenner as f64
}

fn lautstaerke(prozent: u16) -> String {
    let faktor = prozent as f64 / LAUT_WIE_ORIGINAL as f64;
    match prozent {
        LAUT_WIE_ORIGINAL => String::new(),
        p if p < LAUT_WIE_ORIGINAL => format!(",volume={faktor}"),
        _ => format!(",volume={faktor},{BEGRENZER}"),
    }
}

/// Schreibt den Ton bis genau zum Abtastwert `bis` des Films: was die Quelle hergibt, danach Stille.
fn teil_schreiben(lauf: &Lauf, teil: &Tonteil, bis: i64, mischer: &mut Mischer) -> Ergebnis<()> {
    let Lauf { werkzeuge, plan, quellen, steuerung, .. } = *lauf;
    let quelle = &quellen[&teil.quelle];
    let mut ton = match &quelle.ton {
        Some(ton) if !plan.videoton_aus && teil.lautstaerke > 0 => {
            let beginn = quelle.verzeichnis.zeitbasis.zeit(teil.von).sekunden();
            let strecke = Strecke {
                pfad: &quelle.pfad,
                strom: ton.strom,
                kanaele: ton.kanaele,
                nullpunkt: quelle.nullpunkt,
                beginn,
                dauer: dauer(teil, quellen),
            };
            Some(Leser::starten(werkzeuge, &strecke, mischer.kanaele, &lautstaerke(teil.lautstaerke))?)
        }
        _ => None,
    };
    let mut werte = vec![0f32; BLOCK * mischer.kanaele];
    while mischer.probe < bis {
        steuerung.weiter()?;
        let laenge = ((bis - mischer.probe) as usize).min(BLOCK) * mischer.kanaele;
        let block = &mut werte[..laenge];
        block.fill(0.0);
        if let Some(leser) = &mut ton {
            if leser.lesen(block)? < block.len() {
                // Zu Ende oder gescheitert; im zweiten Fall sagt das Programm, warum.
                ton.take().map_or(Ok(()), |l| l.laufend.abschliessen(steuerung))?;
            }
        }
        mischer.schreiben(block)?;
    }
    Ok(())
}

/// Ein Ausschnitt aus dem Ton einer Datei; Zeiten in Sekunden, `beginn` in Zeit der Datei
struct Strecke<'a> {
    pfad: &'a Path,
    strom: u32,
    kanaele: u32,
    nullpunkt: Zeit,
    beginn: f64,
    dauer: f64,
}

/// Liest einen Ausschnitt als Abtastwerte mit 48 kHz. Fängt der Ton später an als der Ausschnitt, steht vorn Stille.
struct Leser {
    laufend: Laufend,
    strom: ChildStdout,
    pfad: std::path::PathBuf,
    puffer: Vec<u8>,
}

impl Leser {
    fn starten(werkzeuge: &Werkzeuge, s: &Strecke, kanaele: usize, filter: &str) -> Ergebnis<Leser> {
        let mut befehl = werkzeuge.ffmpeg();
        let Strecke { beginn, dauer, .. } = *s;
        if beginn - ANLAUF > s.nullpunkt.sekunden() {
            befehl.args(["-seek_timestamp", "1", "-noaccurate_seek", "-ss", &format!("{:.6}", beginn - ANLAUF)]);
        }
        let ende = beginn + dauer;
        // Von sich aus senkte ffmpeg Mono dabei um 3 dB; der Mac spielt es auf beiden Seiten in voller Stärke.
        // Umgekehrt addierte es mehrere Kanäle, bis es übersteuert; die Obergrenze 1 macht daraus den Mittelwert.
        let verteilen = match (s.kanaele, kanaele) {
            (1, 2) => ",pan=stereo|c0=c0|c1=c0",
            (2.., 1) => ":ochl=mono:rematrix_maxval=1",
            _ => "",
        };
        let filter = format!(
            "atrim=start={beginn:.6}:end={ende:.6},asetpts=PTS-{beginn:.6}/TB,aresample={RATE}:async=1:first_pts=0{verteilen}{filter}"
        );
        befehl
            .arg("-copyts")
            .arg("-i")
            .arg(als_datei(s.pfad))
            .args(["-map", &format!("0:{}", s.strom), "-af", &filter, "-ac", &kanaele.to_string()])
            .args(["-t", &format!("{dauer:.6}"), "-f", "f32le", "pipe:1"]);
        let mut laufend = Laufend::starten(befehl, false)?;
        let strom = laufend.ausgabe();
        Ok(Leser { laufend, strom, pfad: s.pfad.to_path_buf(), puffer: Vec::new() })
    }

    /// Füllt `werte` und sagt, wie viele kamen; weniger als verlangt heißt: Der Ausschnitt ist zu Ende.
    fn lesen(&mut self, werte: &mut [f32]) -> Ergebnis<usize> {
        self.puffer.resize(size_of_val(werte), 0);
        let mut voll = 0;
        while voll < self.puffer.len() {
            match self.strom.read(&mut self.puffer[voll..]).map_err(Fehler::datei(&self.pfad))? {
                0 => break,
                n => voll += n,
            }
        }
        let gelesen = self.puffer[..voll].as_chunks().0;
        for (wert, bytes) in werte.iter_mut().zip(gelesen) {
            *wert = f32::from_le_bytes(*bytes);
        }
        Ok(gelesen.len())
    }
}

/// Mischt die Tonspur unter den Ton der Videos und reicht beides an den Kodierer weiter.
struct Mischer<'a, W: Write = std::process::ChildStdin> {
    werkzeuge: &'a Werkzeuge,
    steuerung: &'a Steuerung,
    kanaele: usize,
    ziel: W,
    /// Wie viele Abtastwerte je Kanal schon geschrieben sind
    probe: i64,
    wartend: Vec<&'a (Tonstueck, Tondatei)>,
    laufend: Vec<(Leser, Verlauf)>,
}

impl<W: Write> Mischer<'_, W> {
    fn schreiben(&mut self, block: &mut [f32]) -> Ergebnis<()> {
        let ab = self.probe;
        let bis = ab + (block.len() / self.kanaele) as i64;
        let (jetzt, spaeter) = self.wartend.drain(..).partition(|(s, _)| Verlauf::neu(s).ab < bis);
        self.wartend = spaeter;
        let jetzt: Vec<&(Tonstueck, Tondatei)> = jetzt;
        for (stueck, datei) in jetzt {
            let strecke = Strecke {
                pfad: &stueck.pfad,
                strom: datei.strom,
                kanaele: datei.kanaele,
                nullpunkt: datei.nullpunkt,
                beginn: (stueck.von + datei.nullpunkt).sekunden(),
                dauer: stueck.dauer().sekunden(),
            };
            self.laufend.push((Leser::starten(self.werkzeuge, &strecke, self.kanaele, "")?, Verlauf::neu(stueck)));
        }
        let mut eigene = Vec::new();
        for (mut leser, verlauf) in std::mem::take(&mut self.laufend) {
            let von = verlauf.ab.max(ab);
            let stelle = (von - ab) as usize * self.kanaele;
            let laenge = (verlauf.ende.min(bis) - von).max(0) as usize * self.kanaele;
            eigene.resize(laenge, 0.0);
            let gelesen = leser.lesen(&mut eigene)?;
            for (n, probe) in eigene[..gelesen].chunks(self.kanaele).enumerate() {
                let faktor = verlauf.faktor(von + n as i64);
                let platz = stelle + n * self.kanaele;
                block[platz..].iter_mut().zip(probe).for_each(|(b, p)| *b += p * faktor);
            }
            if gelesen < laenge {
                leser.laufend.abschliessen(self.steuerung)?;
            } else if verlauf.ende > bis {
                self.laufend.push((leser, verlauf));
            }
        }
        let bytes: Vec<u8> = block.iter().flat_map(|w| w.to_le_bytes()).collect();
        self.ziel.write_all(&bytes).map_err(Fehler::datei(Path::new("Tonspur")))?;
        self.probe = bis;
        Ok(())
    }
}

/// Wie laut ein Stück an welcher Stelle des Films ist, in Abtastwerten gerechnet
struct Verlauf {
    ab: i64,
    ende: i64,
    ein: i64,
    aus: i64,
    laut: f32,
}

impl Verlauf {
    fn neu(s: &Tonstueck) -> Verlauf {
        let proben = |z: Zeit| (z.sekunden() * RATE as f64).round() as i64;
        Verlauf {
            ab: proben(s.ab),
            ende: proben(s.ende()),
            ein: proben(s.einblenden),
            aus: proben(s.ausblenden),
            laut: s.lautstaerke as f32 / LAUT_WIE_ORIGINAL as f32,
        }
    }

    fn faktor(&self, probe: i64) -> f32 {
        let anteil = |stelle: i64, laenge: i64| if laenge > 0 { (stelle as f32 / laenge as f32).min(1.0) } else { 1.0 };
        self.laut * anteil(probe - self.ab, self.ein) * anteil(self.ende - probe, self.aus)
    }
}
