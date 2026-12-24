//! Führt einen Plan aus. Alles entsteht in einem eigenen Ordner neben dem Ziel; erst eine geprüfte, vollständige Datei
//! bekommt den gewünschten Namen. Nach Abbruch oder Fehler bleibt nichts liegen.

use crate::auswahl::bedingung;
use crate::einbrennen::{Einblendungen, Maler};
use crate::fehler::{Ergebnis, Fehler};
use crate::kodierer::{Bildguete, Kodierer};
use crate::mp4::{self, Bildspur, Bildstueck, Film, Spur, Tonspur};
use crate::plan::{planen, Abschnitt, Art, Plan, Quellen, Stueck, Ziel};
use crate::probe::{schaetzen, Gedaechtnis, Stand, Umfeld, Zielsuche};
use crate::programm::{als_datei, mit_bilderzahl, Werkzeuge};
use crate::quelle::Quelldatei;
use crate::schnittliste::{Projekt, Qualitaet, Tonwahl, Untertitelwahl};
use crate::steuerung::{Schritt, Steuerung};
use crate::ton;
use crate::tonspur::{Tondatei, Tonstueck};
use crate::untertitel;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Aufwand eines kopierten Bildes gemessen an einem gerechneten, für den Fortschritt
const AUFWAND_KOPIEREN: f64 = 0.02;
/// Anteile am ganzen Fortschritt
const BIS_TON: f64 = 0.07;
const BIS_BILD: f64 = 0.93;
/// So viel vom Rest bekommt jeder Durchgang; ob noch einer folgt, zeigt sich erst danach.
const ANTEIL_DURCHGANG: f64 = 0.65;
/// So voll soll die gewünschte Größe mindestens werden.
const ZIEL_VOLL: f64 = 0.92;
/// Zugabe an den Grenzen, damit gerundete Zeiten kein Bild verlieren; kein Bild ist so kurz.
const SPIEL: f64 = 0.0002;
/// FFmpeg springt bei manchen Behältern so viel früher an als verlangt.
const SPRUNG_VORHALT: f64 = 0.2;
/// Behälter ohne genaues Verzeichnis: so viel früher beginnen, dann bis zum richtigen Bild lesen.
const ANLAUF_UNGENAU: f64 = 10.0;

/// Was jeder Schritt eines Laufs braucht.
pub(crate) struct Lauf<'a> {
    pub werkzeuge: &'a Werkzeuge,
    pub plan: &'a Plan,
    pub quellen: &'a Quellen,
    pub tonspur: &'a ton::Stuecke,
    pub steuerung: &'a Steuerung,
}

/// Liest alle Quellen, die in der Schnittliste vorkommen.
pub fn quellen_lesen(werkzeuge: &Werkzeuge, projekt: &Projekt, steuerung: &Steuerung) -> Ergebnis<Quellen> {
    let mut gelesen: Quellen = HashMap::new();
    for clip in &projekt.clips {
        if let (Some(quelle), false) = (projekt.quelle(clip.quelle), gelesen.contains_key(&clip.quelle)) {
            gelesen.insert(quelle.id, Quelldatei::lesen(werkzeuge, &quelle.pfad, steuerung)?);
        }
    }
    Ok(gelesen)
}

/// Wo die Untertitel liegen, wenn sie als eigene Datei neben den Film kommen: gleicher Name, andere Endung.
pub fn untertiteldatei(film: &Path) -> PathBuf {
    film.with_extension("srt")
}

/// Rendert das Projekt nach `ziel` und gibt den Pfad zurück. Überschreibt nie eine vorhandene Datei. `maler` malt die
/// Untertitel, die fest ins Bild kommen.
pub fn rendern(
    werkzeuge: &Werkzeuge,
    projekt: &Projekt,
    quellen: &Quellen,
    ziel: &Path,
    maler: &Maler,
    steuerung: &Steuerung,
) -> Ergebnis<PathBuf> {
    let zeilen = match projekt.ausgabe.untertitel {
        Untertitelwahl::Datei => untertitel::im_film(&projekt.clips, &projekt.untertitel),
        _ => Vec::new(),
    };
    let textziel = (!zeilen.is_empty()).then(|| untertiteldatei(ziel));
    if let Some(vorhanden) = [Some(ziel), textziel.as_deref()].into_iter().flatten().find(|z| z.exists()) {
        return Err(Fehler::ZielVorhanden(vorhanden.to_path_buf()));
    }
    steuerung.melden(Schritt::Vorbereiten, 0.0);
    let tonspur = tonspur_lesen(werkzeuge, projekt, steuerung)?;
    let plan = planen(projekt, quellen)?;
    let kodierer = Kodierer::suchen(werkzeuge, steuerung)?;
    let ordner = match ziel.parent() {
        Some(ordner) if !ordner.as_os_str().is_empty() => ordner,
        _ => Path::new("."),
    };
    let werkstatt = tempfile::Builder::new().prefix(".cuttoffl-").tempdir_in(ordner).map_err(Fehler::datei(ordner))?;

    let lauf = Lauf { werkzeuge, plan: &plan, quellen, tonspur: &tonspur, steuerung };
    let texte = Einblendungen::malen(&plan, quellen, maler, werkstatt.path())?;
    let tondatei = werkstatt.path().join("ton.m4a");
    let ton_melden = |anteil| steuerung.melden(Schritt::Ton, BIS_TON * anteil);
    let hat_ton = projekt.ausgabe.ton != Tonwahl::Ohne
        && ton::rechnen(&lauf, &kodierer, &projekt.ausgabe, &tondatei, ton_melden)?;
    let ton = if hat_ton { Some(Tonspur { spur: mp4::lesen(&tondatei, b"soun")?, datei: tondatei }) } else { None };

    let mut film = Film { bild: bildspur(&plan, quellen, Vec::new())?, ton, behaelter: projekt.ausgabe.behaelter };
    let durchgang = |guete: Bildguete, ordner: &Path, von: f64, bis: f64| {
        let sparsam = plan.kopierte_bilder() == 0;
        let angaben = kodierer.bild(plan.codec, plan.farbtiefe, guete, sparsam)?;
        let melden =
            |anteil| steuerung.melden(Schritt::Bild, BIS_TON + (BIS_BILD - BIS_TON) * (von + (bis - von) * anteil));
        bildspur(&plan, quellen, bilder_rechnen(&lauf, &angaben, texte.as_ref(), ordner, melden)?)
    };
    // Mit einer Zielgröße kann es mehrere Durchgänge geben; hier liegt der beste, die anderen räumen sich selbst weg.
    let mut bester_ordner = None;
    match projekt.ausgabe.qualitaet {
        Qualitaet::Guete(wert) => film.bild = durchgang(Bildguete::Wert(wert), werkstatt.path(), 0.0, 1.0)?,
        Qualitaet::Datenrate(kilobit) => {
            film.bild = durchgang(Bildguete::Datenrate(kilobit), werkstatt.path(), 0.0, 1.0)?
        }
        Qualitaet::Groesse(ziel) => {
            // Mit gleichbleibender Güte sieht ein Film besser aus als mit fester Datenrate, und nur die fertige Datei
            // verrät ihre Größe. Also schätzen, rechnen, messen und bei Bedarf noch einmal.
            let umfeld = Umfeld { werkzeuge, quellen, gedaechtnis: &Gedaechtnis::default(), steuerung };
            let guete = schaetzen(umfeld, projekt)?.guete;
            let mut suche = Zielsuche::neu(ziel, guete.unwrap_or(Zielsuche::START), ZIEL_VOLL);
            let mut von = 0.0;
            loop {
                let bis = von + (1.0 - von) * ANTEIL_DURCHGANG;
                let ordner = tempfile::tempdir_in(werkstatt.path()).map_err(Fehler::datei(werkstatt.path()))?;
                let guete = suche.guete();
                let voriger =
                    std::mem::replace(&mut film.bild, durchgang(Bildguete::Wert(guete), ordner.path(), von, bis)?);
                von = bis;
                let groesse = mp4::groesse(&film);
                let stand = suche.gemessen(groesse);
                if suche.beste() == Some((guete, groesse)) {
                    bester_ordner = Some(ordner);
                } else {
                    film.bild = voriger;
                }
                match stand {
                    Stand::Getroffen => break,
                    Stand::Weiter => {}
                    Stand::Unmoeglich => return Err(Fehler::ZielgroesseZuKlein(groesse)),
                }
            }
        }
    }
    let fertig = werkstatt.path().join("film");
    mp4::schreiben(&film, &fertig, steuerung, |anteil| {
        steuerung.melden(Schritt::Verbinden, BIS_BILD + (1.0 - BIS_BILD) * anteil)
    })?;
    drop(bester_ordner);
    steuerung.weiter()?;
    if let Some(textziel) = &textziel {
        let datei = werkstatt.path().join("untertitel");
        let srt = untertitel::srt_schreiben(zeilen.iter().map(|z| &z.zeile));
        std::fs::write(&datei, srt).map_err(Fehler::datei(&datei))?;
        ablegen(&datei, textziel)?;
    }
    ablegen(&fertig, ziel).inspect_err(|_| {
        // Untertitel ohne Film nützen niemandem; diese Datei ist eben erst entstanden.
        let _ = textziel.as_deref().map(std::fs::remove_file);
    })?;
    Ok(ziel.to_path_buf())
}

/// Gibt einer fertigen Datei ihren Namen. Ein zweiter Name statt eines Umbenennens: das schlägt fehl, wenn es das Ziel
/// inzwischen gibt.
fn ablegen(fertig: &Path, ziel: &Path) -> Ergebnis<()> {
    match std::fs::hard_link(fertig, ziel) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(Fehler::ZielVorhanden(ziel.into())),
        // Manche Netzlaufwerke und USB-Platten kennen keine zweiten Namen.
        Err(_) if !ziel.exists() => std::fs::rename(fertig, ziel).map_err(Fehler::datei(ziel)),
        Err(e) => Err(Fehler::datei(ziel)(e)),
    }
}

/// Was von der Tonspur im Film zu hören ist, samt den Angaben zu den Dateien.
fn tonspur_lesen(
    werkzeuge: &Werkzeuge,
    projekt: &Projekt,
    steuerung: &Steuerung,
) -> Ergebnis<Vec<(Tonstueck, Tondatei)>> {
    if projekt.ausgabe.ton == Tonwahl::Ohne {
        return Ok(Vec::new());
    }
    let dauer = projekt.dauer();
    let hoerbar = projekt.tonspur.iter().filter_map(|s| s.im_film(dauer));
    hoerbar.map(|s| Tondatei::lesen(werkzeuge, &s.pfad, steuerung).map(|datei| (s, datei))).collect()
}

fn bilder_rechnen(
    lauf: &Lauf,
    angaben: &[String],
    texte: Option<&Einblendungen>,
    werkstatt: &Path,
    melden: impl Fn(f64),
) -> Ergebnis<Vec<(PathBuf, Spur)>> {
    let plan = lauf.plan;
    let aufwand = |s: &Stueck| s.bilder.len() as f64 * if s.art == Art::Kopieren { AUFWAND_KOPIEREN } else { 1.0 };
    let gesamt: f64 = plan.stuecke.iter().map(aufwand).sum();
    let mut erledigt = 0.0;
    let mut fertige = Vec::with_capacity(plan.stuecke.len());
    for (nummer, stueck) in plan.stuecke.iter().enumerate() {
        let datei = werkstatt.join(format!("bild-{nummer}.mp4"));
        // Mit Text im Bild wird nichts kopiert, jeder Abschnitt ist dann genau ein Stück.
        let texte = texte.map(|t| (t, t.liste(nummer)));
        let spur = stueck_rechnen(lauf, stueck, angaben, texte, &datei, |anteil| {
            melden((erledigt + aufwand(stueck) * anteil) / gesamt);
        })?;
        erledigt += aufwand(stueck);
        fertige.push((datei, spur));
    }
    Ok(fertige)
}

/// Wege zu einem Stück, vom schnellsten zum sichersten. Liefert einer nicht genau die verlangten Bilder, kommt der
/// nächste dran. Das kommt vor: Die Videoeinheit des Mac verliert bei manchen Videos nach dem Anspringen ein Bild.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Weg {
    Kopieren,
    Videoeinheit,
    Software,
}

impl Weg {
    fn alle(art: Art) -> impl Iterator<Item = Weg> {
        [Weg::Kopieren, Weg::Videoeinheit, Weg::Software].into_iter().filter(move |weg| match weg {
            Weg::Kopieren => art == Art::Kopieren,
            Weg::Videoeinheit => cfg!(target_os = "macos"),
            Weg::Software => true,
        })
    }
}

pub(crate) fn stueck_rechnen(
    lauf: &Lauf,
    stueck: &Stueck,
    angaben: &[String],
    texte: Option<(&Einblendungen, &Path)>,
    datei: &Path,
    fertig: impl Fn(f64),
) -> Ergebnis<Spur> {
    let Lauf { werkzeuge, quellen, steuerung, .. } = *lauf;
    let quelle = &quellen[&stueck.quelle];
    let anzahl = stueck.anzahl();
    let auswahl = auswahldatei(stueck, datei)?;
    let versuchen = |weg: Weg| {
        let mut befehl = match weg {
            Weg::Kopieren => kopieren(werkzeuge, quelle, stueck),
            _ => neu_rechnen(lauf, stueck, angaben, texte, auswahl.as_deref(), weg == Weg::Videoeinheit),
        };
        befehl.args(["-frames:v", &anzahl.to_string(), "-f", "mp4"]).arg(als_datei(datei));
        mit_bilderzahl(befehl, steuerung, |bilder| fertig((bilder as f64 / anzahl as f64).min(1.0)))?;
        let spur = mp4::lesen(datei, b"vide")?;
        pruefen(&spur, quelle, stueck, weg)?;
        Ok(spur)
    };
    let mut ergebnis = Err(Fehler::Abgebrochen);
    for weg in Weg::alle(stueck.art) {
        ergebnis = versuchen(weg);
        if !matches!(ergebnis, Err(Fehler::Pruefung(_) | Fehler::Programm { .. })) {
            break;
        }
    }
    ergebnis
}

/// Bei wechselnder Bildrate wird die Auswahl zu lang für die Befehlszeile, deshalb liest FFmpeg sie aus einer Datei.
fn auswahldatei(stueck: &Stueck, neben: &Path) -> Ergebnis<Option<PathBuf>> {
    let Some(auswahl) = &stueck.auswahl else { return Ok(None) };
    let datei = neben.with_extension("auswahl");
    std::fs::write(&datei, bedingung(auswahl, stueck.bilder.start)).map_err(Fehler::datei(&datei))?;
    Ok(Some(datei))
}

fn sprung(befehl: &mut Command, sekunden: f64) {
    befehl.args(["-seek_timestamp", "1", "-noaccurate_seek", "-ss", &format!("{sekunden:.6}")]);
}

/// Zeit in der Datei, zu der ein Bild beginnt, in Sekunden.
fn dateizeit(quelle: &Quelldatei, bild: usize) -> f64 {
    let basis = quelle.verzeichnis.zeitbasis;
    quelle.verzeichnis.beginn(bild) as f64 * basis.zaehler as f64 / basis.nenner as f64
}

fn kopieren(werkzeuge: &Werkzeuge, quelle: &Quelldatei, stueck: &Stueck) -> Command {
    let mut befehl = werkzeuge.ffmpeg();
    let bild = stueck.bilder.start;
    if bild > 0 {
        // Knapp hinter das Schlüsselbild zielen, aber sicher vor das nächste.
        let verzeichnis = &quelle.verzeichnis;
        let naechstes = verzeichnis.pakete[bild + 1..]
            .iter()
            .position(|p| p.schluessel)
            .map_or(stueck.bilder.end, |n| bild + 1 + n);
        let hier = dateizeit(quelle, bild);
        sprung(&mut befehl, hier + SPRUNG_VORHALT.min((dateizeit(quelle, naechstes) - hier) / 2.0));
    }
    befehl.arg("-i").arg(als_datei(&quelle.pfad)).args(["-map", &format!("0:{}", quelle.strom), "-map_metadata", "-1"]);
    let marke = if quelle.bild.codec == "hevc" { "hvc1" } else { "avc1" };
    befehl.args(["-c", "copy", "-tag:v", marke]);
    befehl
}

/// Rechnet ein Stück neu. Mit `videoeinheit` entpackt der Mac in Hardware, sofern sie das Format kennt.
fn neu_rechnen(
    lauf: &Lauf,
    stueck: &Stueck,
    angaben: &[String],
    texte: Option<(&Einblendungen, &Path)>,
    auswahl: Option<&Path>,
    videoeinheit: bool,
) -> Command {
    let Lauf { werkzeuge, plan, quellen, .. } = *lauf;
    let quelle = &quellen[&stueck.quelle];
    let mut befehl = werkzeuge.ffmpeg();
    if videoeinheit {
        befehl.args(["-hwaccel", "videotoolbox"]);
    }
    let beginn = dateizeit(quelle, stueck.bilder.start);
    let ende = dateizeit(quelle, stueck.bilder.end);
    let ab = beginn - if quelle.springbar { 0.0 } else { ANLAUF_UNGENAU };
    if ab > quelle.nullpunkt.sekunden() {
        sprung(&mut befehl, ab);
    }
    befehl.arg("-copyts");
    let mut filter = format!("trim=start={:.6}:end={:.6},setpts=PTS-STARTPTS", beginn - SPIEL, ende - SPIEL);
    match &plan.ziel {
        Ziel::WieQuelle(_) => {
            befehl.arg("-noautorotate");
        }
        Ziel::Neu { breite, hoehe } => {
            if quelle.bild.halbbilder {
                filter += ",bwdif=mode=send_frame";
            }
            if let Some(datei) = auswahl {
                filter += &format!(",select=/e='{}'", datei.display());
            }
            filter += &format!(
                ",scale=trunc(iw*sar/2)*2:ih,setsar=1,scale={breite}:{hoehe}:force_original_aspect_ratio=decrease:\
                 force_divisible_by=2,pad={breite}:{hoehe}:(ow-iw)/2:(oh-ih)/2,setsar=1"
            );
        }
    }
    befehl.arg("-i").arg(als_datei(&quelle.pfad));
    let strom = quelle.strom;
    match texte {
        Some((texte, liste)) => {
            befehl.args(["-f", "concat", "-safe", "0", "-i"]).arg(als_datei(liste));
            let filter = format!("[0:{strom}]{filter}[bild];{}[fertig]", texte.filter());
            befehl.args(["-filter_complex", &filter, "-map", "[fertig]"]);
        }
        None => {
            befehl.args(["-map", &format!("0:{strom}"), "-vf", &filter]);
        }
    }
    befehl.args(["-map_metadata", "-1"]);
    befehl.args(["-fps_mode", "passthrough", "-enc_time_base", "demux"]).args(angaben);
    befehl
}

/// Ein Stück muss genau die Bilder enthalten, die der Plan nennt. Bei kopierten verrät die Größe jedes Pakets, ob es
/// die richtigen sind. Lieber eine Fehlermeldung als ein Video, in dem etwas fehlt.
fn pruefen(spur: &Spur, quelle: &Quelldatei, stueck: &Stueck, weg: Weg) -> Ergebnis<()> {
    let (soll, ist) = (stueck.anzahl(), spur.proben.len());
    if soll != ist {
        return Err(Fehler::Pruefung(format!("Ein Teil des Videos hat {ist} statt {soll} Bilder.")));
    }
    let pakete = &quelle.verzeichnis.pakete;
    if weg == Weg::Kopieren
        && !pakete[stueck.bilder.clone()].iter().zip(&spur.proben).all(|(p, probe)| p.groesse == probe.groesse)
    {
        return Err(Fehler::Pruefung("Ein kopierter Teil enthält andere Bilder als das Original.".into()));
    }
    Ok(())
}

fn bildspur(plan: &Plan, quellen: &Quellen, stuecke: Vec<(PathBuf, Spur)>) -> Ergebnis<Bildspur> {
    let mut fertig = Vec::with_capacity(stuecke.len());
    let mut offene = plan.stuecke.iter().zip(stuecke).peekable();
    let mut dauer = 0;
    for abschnitt in &plan.abschnitte {
        let quelle = &quellen[&abschnitt.quelle];
        let mut bild = abschnitt.bilder.start;
        while let Some((stueck, (datei, spur))) = offene
            .next_if(|(s, _)| s.quelle == abschnitt.quelle && s.bilder.start == bild && bild < abschnitt.bilder.end)
        {
            let zeiten = zeiten(plan, quelle, abschnitt, stueck, &spur, dauer);
            bild = stueck.bilder.end;
            fertig.push(Bildstueck { datei, spur, zeiten });
        }
        dauer += quelle.verzeichnis.zeitbasis.umrechnen(abschnitt.bis - abschnitt.von, plan.takt);
    }
    let (breite, hoehe, punktverhaeltnis, drehung) = match &plan.ziel {
        Ziel::WieQuelle(b) => (b.breite, b.hoehe, b.punktverhaeltnis, b.drehung),
        Ziel::Neu { breite, hoehe } => (*breite, *hoehe, (1, 1), 0),
    };
    Ok(Bildspur { stuecke: fertig, takt: plan.takt as u32, dauer, breite, hoehe, punktverhaeltnis, drehung })
}

/// Gibt jedem Bild des Stücks seine Zeit aus der Quelle, verschoben an den Platz im Film. Die Zeiten des Stücks selbst
/// dienen nur dazu, die Reihenfolge der Bilder zu kennen.
fn zeiten(plan: &Plan, quelle: &Quelldatei, abschnitt: &Abschnitt, stueck: &Stueck, spur: &Spur, ab: i64) -> Vec<i64> {
    let mut rang: Vec<usize> = (0..spur.proben.len()).collect();
    rang.sort_by_key(|i| spur.proben[*i].zeigen);
    let v = &quelle.verzeichnis;
    let mut zeiten = vec![0; rang.len()];
    for (platz, probe) in rang.into_iter().enumerate() {
        let bild = stueck.nummer(platz);
        let seit_beginn = (v.beginn(bild) - abschnitt.von).max(0);
        zeiten[probe] = ab + v.zeitbasis.umrechnen(seit_beginn, plan.takt);
    }
    zeiten
}
