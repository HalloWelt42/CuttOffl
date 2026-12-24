//! Hält das offene Projekt, liest Videos im Hintergrund, sichert, exportiert und meldet der Oberfläche jede Änderung.

use crate::ablage::{sekunden, Ablage};
use crate::leitstelle::Leitstelle;
use crate::mac;
use crate::offen::{Kopie, Offen, Videolage};
use crate::schrift;
use crate::untertitel::{daneben, Hoeren, ENDUNGEN};
use crate::vertrag::{Anfang, Einstellungen, Exporte, Exporteintrag, Lage, Projekteintrag, Projektstand, Sprung};
use crate::vorab::Vorab;
use crate::vorschau::{Meldung, Vorschau};
use crate::zwischenspeicher::Zwischenspeicher;
use cuttoffl_kern::ansicht;
use cuttoffl_kern::auftrag::{Auftrag, Stand, Warteschlange};
use cuttoffl_kern::fehler::{Ergebnis, Fehler};
use cuttoffl_kern::plan::Quellen;
use cuttoffl_kern::programm::Werkzeuge;
use cuttoffl_kern::quelle::Quelldatei;
use cuttoffl_kern::rendern::{rendern, untertiteldatei};
use cuttoffl_kern::schnittliste::{Ausgabe, Behaelter, Projekt};
use cuttoffl_kern::steuerung::Steuerung;
use cuttoffl_kern::verlauf::Verlauf;
use cuttoffl_kern::zeit::Zeit;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

/// So bald steht eine Änderung auf der Platte. Beim Ziehen am Regler wird nicht jede einzelne geschrieben.
const SICHERN_ALLE: Duration = Duration::from_millis(500);
const OHNE_NAMEN: &str = "Neues Projekt";
/// Was beim Ziehen ins Fenster auf die Tonspur kommt; alles andere gilt als Video.
pub const MUSIK: &[&str] =
    &["mp3", "m4a", "aac", "wav", "aif", "aiff", "caf", "flac", "ogg", "oga", "opus", "wma", "ac3"];

/// Ein Griff an der Werkstatt; Kopien meinen dieselbe.
#[derive(Clone)]
pub struct Werkstatt(pub(crate) Arc<Innen>);

pub(crate) struct Innen {
    app: AppHandle,
    pub ablage: Ablage,
    speicher: Zwischenspeicher,
    pub werkzeuge: Werkzeuge,
    pub leitstelle: Leitstelle,
    filme: PathBuf,
    pub offen: Mutex<Option<Offen>>,
    einstellungen: Mutex<Einstellungen>,
    exporte: Arc<Mutex<Exporte>>,
    /// Beim Beenden herausgenommen; das bricht Laufendes ab und wartet, bis aufgeräumt ist.
    schlange: Mutex<Option<Warteschlange>>,
    /// Vorschaukopien entstehen nacheinander.
    kopieren: Mutex<()>,
    pub vorab: Vorab,
    pub hoeren: Mutex<Vec<Hoeren>>,
    /// Auch erkannt wird nacheinander.
    pub einzeln_hoeren: Mutex<()>,
}

pub(crate) fn sperren<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn kein_projekt() -> Fehler {
    Fehler::Schnitt("Es ist kein Projekt offen.".into())
}

impl Werkstatt {
    pub fn neu(
        app: AppHandle,
        ablage: Ablage,
        speicher: Zwischenspeicher,
        werkzeuge: Werkzeuge,
        leitstelle: Leitstelle,
        filme: PathBuf,
    ) -> Werkstatt {
        let exporte = Arc::new(Mutex::new(Exporte { auftraege: Vec::new(), fertig: ablage.exporte() }));
        let schlange = {
            let (exporte, ablage, app) = (exporte.clone(), ablage.clone(), app.clone());
            Warteschlange::neu(move |auftrag| {
                let mut exporte = sperren(&exporte);
                nachtragen(&mut exporte, auftrag);
                if auftrag.stand.beendet() {
                    if let Err(f) = ablage.exporte_sichern(&exporte.fertig) {
                        let _ = app.emit("fehler", f.to_string());
                    }
                }
                let _ = app.emit("exporte", &*exporte);
            })
        };
        let werkstatt = Werkstatt(Arc::new(Innen {
            einstellungen: Mutex::new(ablage.einstellungen()),
            app,
            ablage,
            speicher,
            werkzeuge,
            leitstelle,
            filme,
            offen: Mutex::default(),
            exporte,
            schlange: Mutex::new(Some(schlange)),
            kopieren: Mutex::default(),
            vorab: Vorab::default(),
            hoeren: Mutex::default(),
            einzeln_hoeren: Mutex::default(),
        }));
        let sichern = werkstatt.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(SICHERN_ALLE);
            sichern.sichern();
        });
        werkstatt
    }

    // ---------- Melden ----------

    pub(crate) fn senden(&self, was: &str, inhalt: impl Serialize + Clone) {
        let _ = self.0.app.emit(was, inhalt);
    }

    pub fn fehler(&self, fehler: impl ToString) {
        self.senden("fehler", fehler.to_string());
    }

    pub fn anfang(&self) -> Anfang {
        let offen = sperren(&self.0.offen);
        Anfang {
            fassung: self.0.app.package_info().version.to_string(),
            einstellungen: self.einstellungen(),
            filme: self.0.filme.clone(),
            projekte: self.0.ablage.projekte(),
            projekt: offen.as_ref().map(Offen::stand),
            exporte: sperren(&self.0.exporte).clone(),
            lage: offen.as_ref().map_or(Lage { zeit: 0, laeuft: false, original: None }, Offen::lage),
            erkennt: self.0.leitstelle.eingerichtet(),
            erkennungen: self.erkennungen(),
        }
    }

    fn lage_melden(&self, offen: &Offen) {
        self.senden("lage", offen.lage());
    }

    // ---------- Projekte ----------

    pub fn projekte(&self) -> Vec<Projekteintrag> {
        self.sichern();
        self.0.ablage.projekte()
    }

    pub fn projekt_neu(&self, name: &str) -> Uuid {
        let name = if name.trim().is_empty() { OHNE_NAMEN } else { name.trim() };
        let projekt = Projekt { name: name.into(), ..Projekt::default() };
        self.aufschlagen(Uuid::new_v4(), projekt, true)
    }

    pub fn projekt_oeffnen(&self, id: Uuid) -> Ergebnis<()> {
        if sperren(&self.0.offen).as_ref().is_some_and(|o| o.id == id) {
            return Ok(());
        }
        let projekt = self.0.ablage.projekt_laden(id)?;
        self.aufschlagen(id, projekt, false);
        Ok(())
    }

    fn aufschlagen(&self, id: Uuid, projekt: Projekt, neu: bool) -> Uuid {
        self.schliessen();
        let quellen = projekt.quellen.clone();
        let mut offen = Offen::neu(id, Verlauf::neu(projekt));
        offen.ungesichert = neu;
        self.toene_lesen(&mut offen);
        *sperren(&self.0.offen) = Some(offen);
        for q in quellen {
            self.lesen(id, q.id, q.pfad);
        }
        if let Some(offen) = &*sperren(&self.0.offen) {
            self.zeigen(offen);
        }
        id
    }

    /// Sichert und schließt das offene Projekt. Vorschaukopien, die dafür noch entstehen, brechen ab.
    fn schliessen(&self) {
        self.sichern();
        let Some(offen) = sperren(&self.0.offen).take() else { return };
        for lage in offen.videos.values() {
            if let Videolage::Bereit(Kopie::Entsteht { steuerung, .. }) = lage {
                steuerung.abbrechen();
            }
        }
    }

    pub fn projekt_umbenennen(&self, id: Uuid, name: &str) -> Ergebnis<()> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(());
        }
        if let Some(offen) = sperren(&self.0.offen).as_mut().filter(|o| o.id == id) {
            offen.verlauf.ueberall(|p| p.name = name.into());
            offen.ungesichert = true;
            self.senden("projekt", Some(offen.stand()));
            return Ok(());
        }
        self.projekt_aendern(id, |p| p.name = name.into())
    }

    /// Ändert ein Projekt, ob es offen ist oder nicht. Im offenen lässt es sich zurücknehmen.
    pub fn projekt_aendern(&self, id: Uuid, aenderung: impl FnOnce(&mut Projekt)) -> Ergebnis<()> {
        if sperren(&self.0.offen).as_ref().is_some_and(|o| o.id == id) {
            return self.nebenbei(|o| {
                o.verlauf.aendern(|p| {
                    aenderung(p);
                    Ok(())
                })
            });
        }
        let mut projekt = self.0.ablage.projekt_laden(id)?;
        aenderung(&mut projekt);
        self.0.ablage.projekt_sichern(id, &projekt)
    }

    /// Legt die Projektdatei in den Papierkorb. Videos und Exporte bleiben, wo sie sind.
    pub fn projekt_entfernen(&self, id: Uuid) -> Ergebnis<()> {
        self.erkennungen_abbrechen(Some(id));
        if sperren(&self.0.offen).as_ref().is_some_and(|o| o.id == id) {
            self.schliessen();
            self.senden("projekt", None::<Projektstand>);
        }
        let datei = self.0.ablage.projektdatei(id);
        mac::in_den_papierkorb(&datei).map_err(Fehler::Schnitt)
    }

    /// Schreibt das offene Projekt, wenn sich etwas geändert hat.
    pub fn sichern(&self) {
        let mut offen = sperren(&self.0.offen);
        let Some(o) = offen.as_mut().filter(|o| o.ungesichert) else { return };
        match self.0.ablage.projekt_sichern(o.id, o.verlauf.projekt()) {
            Ok(()) => o.ungesichert = false,
            Err(f) => self.fehler(format!("Das Projekt ließ sich nicht sichern. {f}")),
        }
    }

    // ---------- Videos ----------

    /// Verteilt, was ins Fenster gezogen wurde: Videos in die Liste, Untertitel zu ihrem Video, Musik auf die Tonspur.
    pub fn dateien_aufnehmen(&self, pfade: Vec<PathBuf>) -> Ergebnis<()> {
        let ist = |pfad: &Path, arten: &[&str]| {
            pfad.extension().is_some_and(|e| arten.iter().any(|a| e.eq_ignore_ascii_case(a)))
        };
        let (untertitel, pfade): (Vec<_>, Vec<_>) = pfade.into_iter().partition(|p| ist(p, ENDUNGEN));
        let (musik, videos): (Vec<_>, Vec<_>) = pfade.into_iter().partition(|p| ist(p, MUSIK));
        self.videos_aufnehmen(videos)?;
        untertitel.iter().try_for_each(|p| self.untertitel_laden(p, None))?;
        if !musik.is_empty() {
            self.musik_aufnehmen(musik)?;
        }
        Ok(())
    }

    /// Nimmt Videos auf; ist kein Projekt offen, entsteht eines. In einem leeren Schnitt stehen sie gleich ganz.
    pub fn videos_aufnehmen(&self, pfade: Vec<PathBuf>) -> Ergebnis<()> {
        let Some(erstes) = pfade.first() else { return Ok(()) };
        if sperren(&self.0.offen).is_none() {
            self.projekt_neu(&erstes.file_stem().unwrap_or_default().to_string_lossy());
        }
        let mut sperre = sperren(&self.0.offen);
        let offen = sperre.as_mut().ok_or_else(kein_projekt)?;
        let bekannt: Vec<PathBuf> = offen.verlauf.projekt().quellen.iter().map(|q| q.pfad.clone()).collect();
        let neu: Vec<PathBuf> = pfade.into_iter().filter(|p| !bekannt.contains(p)).collect();
        let leer = offen.verlauf.projekt().clips.is_empty();
        let zeilen: Vec<_> = neu.iter().map(|q| daneben(q)).collect();
        let ids = offen.verlauf.aendern(|p| {
            let aufnehmen = neu.iter().zip(zeilen).map(|(pfad, zeilen)| {
                let id = p.quelle_aufnehmen(pfad);
                p.untertitel_ersetzen(id, zeilen.unwrap_or_default());
                id
            });
            Ok(aufnehmen.collect::<Vec<_>>())
        })?;
        if leer {
            offen.anhaengen.extend(&ids);
        }
        offen.ungesichert = true;
        let id = offen.id;
        drop(sperre);
        for (video, pfad) in ids.into_iter().zip(neu) {
            self.lesen(id, video, pfad);
        }
        if let Some(offen) = &*sperren(&self.0.offen) {
            self.senden("projekt", Some(offen.stand()));
        }
        Ok(())
    }

    /// Die Datei eines Videos liegt jetzt hier.
    pub fn video_zuordnen(&self, video: Uuid, pfad: PathBuf) -> Ergebnis<()> {
        let mut sperre = sperren(&self.0.offen);
        let offen = sperre.as_mut().ok_or_else(kein_projekt)?;
        offen.verlauf.ueberall(|p| p.quelle_umziehen(video, &pfad));
        offen.quellen.remove(&video);
        offen.ungesichert = true;
        let id = offen.id;
        drop(sperre);
        self.lesen(id, video, pfad);
        Ok(())
    }

    fn lesen(&self, projekt: Uuid, video: Uuid, pfad: PathBuf) {
        if let Some(offen) = sperren(&self.0.offen).as_mut() {
            offen.videos.insert(video, Videolage::Liest);
        }
        let hier = self.clone();
        std::thread::spawn(move || {
            let gelesen = hier.0.speicher.quelle(&pfad, &Steuerung::default());
            hier.gelesen(projekt, video, &pfad, gelesen);
        });
    }

    fn gelesen(&self, projekt: Uuid, video: Uuid, pfad: &Path, ergebnis: Ergebnis<Quelldatei>) {
        let mut sperre = sperren(&self.0.offen);
        // Inzwischen kann ein anderes Projekt offen oder das Video einer anderen Datei zugeordnet sein.
        let Some(offen) = sperre.as_mut().filter(|o| o.id == projekt) else { return };
        if offen.verlauf.projekt().quelle(video).is_none_or(|q| q.pfad != pfad) {
            return;
        }
        let mut kopieren = None;
        match ergebnis {
            Ok(quelle) => {
                let kopie = if ansicht::spielt_der_mac(&quelle) {
                    Kopie::Unnoetig
                } else {
                    match self.0.speicher.kopie(&quelle) {
                        Ok(datei) if datei.exists() => Kopie::Da(datei),
                        _ => {
                            let steuerung = self.kopie_verfolgen(projekt, video);
                            kopieren = Some((quelle.clone(), steuerung.clone()));
                            Kopie::Entsteht { anteil: 0.0, steuerung }
                        }
                    }
                };
                let mut geaendert = false;
                offen.verlauf.projekt().clone().einrasten(video, &quelle).then(|| geaendert = true);
                offen.verlauf.ueberall(|p| {
                    p.einrasten(video, &quelle);
                });
                offen.ungesichert |= geaendert;
                offen.quellen.insert(video, quelle);
                offen.videos.insert(video, Videolage::Bereit(kopie));
            }
            Err(Fehler::DateiFehlt(_)) => {
                offen.anhaengen.remove(&video);
                offen.videos.insert(video, Videolage::Fehlt);
            }
            Err(fehler) => {
                offen.anhaengen.remove(&video);
                let benutzt = offen.verlauf.projekt().clips.iter().any(|c| c.quelle == video);
                self.fehler(&fehler);
                if benutzt {
                    offen.videos.insert(video, Videolage::Fehler(fehler.to_string()));
                } else {
                    // Was kein Video ist, bleibt gar nicht erst in der Liste.
                    offen.verlauf.ueberall(|p| p.quelle_entfernen(video));
                    offen.ungesichert = true;
                }
            }
        }
        offen.gelesene_anhaengen();
        offen.stelle_pruefen();
        self.zeigen(offen);
        drop(sperre);
        if let Some((quelle, steuerung)) = kopieren {
            let _einzeln = sperren(&self.0.kopieren);
            let ergebnis = steuerung.weiter().and_then(|()| self.0.speicher.kopie_rechnen(&quelle, &steuerung));
            self.kopiert(projekt, video, ergebnis);
        }
    }

    fn kopie_verfolgen(&self, projekt: Uuid, video: Uuid) -> Steuerung {
        let hier = self.clone();
        Steuerung::neu(move |fortschritt| {
            let mut sperre = sperren(&hier.0.offen);
            let Some(offen) = sperre.as_mut().filter(|o| o.id == projekt) else { return };
            if let Some(Videolage::Bereit(Kopie::Entsteht { anteil, .. })) = offen.videos.get_mut(&video) {
                *anteil = fortschritt.anteil;
                hier.senden("projekt", Some(offen.stand()));
            }
        })
    }

    fn kopiert(&self, projekt: Uuid, video: Uuid, ergebnis: Ergebnis<PathBuf>) {
        let mut sperre = sperren(&self.0.offen);
        let Some(offen) = sperre.as_mut().filter(|o| o.id == projekt) else { return };
        let lage = match ergebnis {
            Ok(datei) => Videolage::Bereit(Kopie::Da(datei)),
            Err(Fehler::Abgebrochen) => return,
            Err(f) => {
                self.fehler(&f);
                Videolage::Fehler(f.to_string())
            }
        };
        offen.videos.insert(video, lage);
        self.zeigen(offen);
    }

    pub fn mit_quelle<T>(&self, video: Uuid, tun: impl FnOnce(&Quelldatei) -> T) -> Option<T> {
        // Nur die Angaben holen und die Sperre loslassen: Ein Vorschaubild zu rechnen dauert.
        let quelle = sperren(&self.0.offen).as_ref()?.quellen.get(&video)?.clone();
        Some(tun(&quelle))
    }

    pub fn speicher(&self) -> &Zwischenspeicher {
        &self.0.speicher
    }

    /// Das Titelbild eines Projekts: die Mitte seines ersten Clips.
    pub fn titelbild(&self, projekt: Uuid) -> Ergebnis<Vec<u8>> {
        let projekt = match &*sperren(&self.0.offen) {
            Some(o) if o.id == projekt => o.verlauf.projekt().clone(),
            _ => self.0.ablage.projekt_laden(projekt)?,
        };
        let clip = projekt.clips.first().ok_or(Fehler::SchnittlisteLeer)?;
        let quelle = projekt.quelle(clip.quelle).ok_or(Fehler::SchnittlisteLeer)?;
        let quelle = self.0.speicher.quelle(&quelle.pfad, &Steuerung::default())?;
        let mitte = Zeit((clip.von.0 + clip.bis.0) / 2);
        self.0.speicher.bild(&quelle, quelle.schnell_lesbar(mitte, mitte - clip.von))
    }

    // ---------- Schnitt ----------

    /// Zeichnet alles neu und gibt dem Player die neue Folge.
    pub(crate) fn zeigen(&self, offen: &Offen) {
        self.senden("projekt", Some(offen.stand()));
        self.lage_melden(offen);
        Vorschau.zeigen(offen.folge(), offen.zielpunkt());
        Vorschau.spielen(offen.laeuft);
    }

    pub fn mit_offenem<T>(&self, tun: impl FnOnce(&mut Offen) -> Ergebnis<T>) -> Ergebnis<T> {
        tun(sperren(&self.0.offen).as_mut().ok_or_else(kein_projekt)?)
    }

    /// Eine Änderung am Schnitt: Der Player hält an, zeigt den neuen Stand, und das Projekt wird bald gesichert.
    pub fn schneiden<T>(&self, tun: impl FnOnce(&mut Offen) -> Ergebnis<T>) -> Ergebnis<T> {
        self.mit_offenem(|offen| {
            let vorher = offen.folge();
            let ergebnis = tun(offen)?;
            offen.laeuft = false;
            offen.ungesichert = true;
            offen.stelle_pruefen();
            let nachher = offen.folge();
            self.senden("projekt", Some(offen.stand()));
            self.lage_melden(offen);
            Vorschau.spielen(false);
            if nachher == vorher {
                Vorschau.springen(offen.zielpunkt());
            } else {
                Vorschau.zeigen(nachher, offen.zielpunkt());
            }
            Ok(ergebnis)
        })
    }

    /// Eine Änderung, die Bild und Stelle nicht betrifft; der Player läuft weiter.
    pub fn nebenbei<T>(&self, tun: impl FnOnce(&mut Offen) -> Ergebnis<T>) -> Ergebnis<T> {
        self.mit_offenem(|offen| {
            let vorher = offen.folge();
            let ergebnis = tun(offen)?;
            offen.ungesichert = true;
            self.senden("projekt", Some(offen.stand()));
            let nachher = offen.folge();
            if nachher != vorher {
                Vorschau.zeigen(nachher, offen.zielpunkt());
            }
            Ok(ergebnis)
        })
    }

    pub fn ausgabe_setzen(&self, ausgabe: Ausgabe) -> Ergebnis<()> {
        self.nebenbei(|offen| {
            offen.verlauf.ueberall(|p| p.ausgabe = ausgabe.clone());
            Ok(())
        })
    }

    // ---------- Vorschau ----------

    pub fn springen(&self, sprung: Sprung) -> Ergebnis<()> {
        self.mit_offenem(|offen| {
            offen.springen(sprung);
            self.lage_melden(offen);
            Vorschau.springen(offen.zielpunkt());
            Ok(())
        })
    }

    pub fn spielen(&self, an: bool) -> Ergebnis<()> {
        self.mit_offenem(|offen| {
            offen.laeuft = an && !offen.folge().teile.is_empty();
            if offen.laeuft && offen.am_ende() {
                offen.springen(Sprung::Zu { zeit: 0 });
                Vorschau.springen(offen.zielpunkt());
            }
            Vorschau.spielen(offen.laeuft);
            if !offen.laeuft {
                // Der Player hält irgendwo im Bild; Anzeige und Player sollen auf demselben stehen.
                Vorschau.springen(offen.zielpunkt());
            }
            self.lage_melden(offen);
            Ok(())
        })
    }

    pub fn original(&self, video: Option<Uuid>) -> Ergebnis<()> {
        self.mit_offenem(|offen| {
            if offen.original != video {
                if video.is_some() {
                    offen.original = video;
                    offen.springen(Sprung::Zu { zeit: 0 });
                } else {
                    offen.original = None;
                }
                offen.laeuft = false;
                self.zeigen(offen);
            }
            Ok(())
        })
    }

    pub fn vom_player(&self, meldung: Meldung) {
        let mut sperre = sperren(&self.0.offen);
        let Some(offen) = sperre.as_mut() else { return };
        match meldung {
            Meldung::Zeit(zeit) if offen.laeuft => offen.springen(Sprung::Zu { zeit: zeit.0 }),
            Meldung::Zeit(_) => return,
            Meldung::Ende => {
                offen.springen(Sprung::Zu { zeit: i64::MAX / 2 });
                offen.laeuft = false;
            }
            Meldung::Fehler(grund) => {
                offen.laeuft = false;
                self.fehler(grund);
            }
        }
        self.lage_melden(offen);
    }

    // ---------- Export ----------

    /// Was ein Export braucht: das Projekt, wie es jetzt ist, und seine gelesenen Videos.
    pub(crate) fn exportgrundlage(&self) -> Ergebnis<(Projekt, Quellen)> {
        self.mit_offenem(|offen| {
            let projekt = offen.verlauf.projekt().clone();
            let benutzt = |id: &Uuid| projekt.clips.iter().any(|c| c.quelle == *id);
            if offen.plan().is_none() {
                return Err(Fehler::Schnitt("Der Export braucht mindestens einen Clip und alle seine Videos.".into()));
            }
            let quellen: Quellen =
                offen.quellen.iter().filter(|(id, _)| benutzt(id)).map(|(id, q)| (*id, q.clone())).collect();
            Ok((projekt, quellen))
        })
    }

    pub fn exportieren(&self, name: &str, ordner: Option<PathBuf>) -> Ergebnis<()> {
        let (projekt, quellen) = self.exportgrundlage()?;
        let ordner = ordner.or_else(|| self.einstellungen().exportordner).unwrap_or_else(|| self.0.filme.clone());
        let endung = match projekt.ausgabe.behaelter {
            Behaelter::Mp4 => "mp4",
            Behaelter::Mov => "mov",
        };
        let name = dateiname(name);
        let werkzeuge = self.0.werkzeuge.clone();
        if let Some(schlange) = &*sperren(&self.0.schlange) {
            schlange.einreihen(format!("{name}.{endung}"), move |steuerung| {
                std::fs::create_dir_all(&ordner).map_err(Fehler::datei(&ordner))?;
                // Erst jetzt einen freien Namen suchen: Der Export davor kann denselben gerade benutzt haben.
                let ziel = freier_name(&ordner, &name, endung);
                rendern(&werkzeuge, &projekt, &quellen, &ziel, &schrift::malen, steuerung)
            });
        }
        Ok(())
    }

    pub fn export_abbrechen(&self, id: Uuid) {
        let laeuft = sperren(&self.0.schlange).as_ref().is_some_and(|s| s.abbrechen(id));
        if !laeuft {
            // Ein fehlgeschlagener wird nur aus der Liste genommen.
            let mut exporte = sperren(&self.0.exporte);
            exporte.auftraege.retain(|a| a.id != id);
            self.senden("exporte", exporte.clone());
        }
    }

    /// Nimmt einen fertigen Export aus der Liste. Die Datei bleibt.
    pub fn export_vergessen(&self, id: Uuid) -> Ergebnis<()> {
        let mut exporte = sperren(&self.0.exporte);
        exporte.fertig.retain(|e| e.id != id);
        self.senden("exporte", exporte.clone());
        self.0.ablage.exporte_sichern(&exporte.fertig)
    }

    pub fn exportiert_gerade(&self) -> bool {
        sperren(&self.0.exporte).auftraege.iter().any(|a| !a.stand.beendet())
    }

    // ---------- Einstellungen und Ende ----------

    pub fn einstellungen(&self) -> Einstellungen {
        sperren(&self.0.einstellungen).clone()
    }

    pub fn einstellungen_setzen(&self, werte: Einstellungen) -> Ergebnis<()> {
        *sperren(&self.0.einstellungen) = werte.clone();
        self.senden("einstellungen", werte.clone());
        self.0.ablage.einstellungen_sichern(&werte)
    }

    pub fn speicher_leeren(&self) -> Ergebnis<()> {
        let sperre = sperren(&self.0.offen);
        let videos = sperre.iter().flat_map(|o| o.quellen.values().map(|q| q.pfad.as_path()));
        let toene = sperre.iter().flat_map(|o| o.toene.keys().map(PathBuf::as_path));
        self.0.speicher.leeren(&videos.chain(toene).collect::<Vec<_>>())
    }

    /// Sichert alles und bricht Laufendes ab. Kehrt erst zurück, wenn kein FFmpeg mehr läuft.
    pub fn enden(&self) {
        self.erkennungen_abbrechen(None);
        self.0.vorab.enden();
        self.schliessen();
        let schlange = sperren(&self.0.schlange).take();
        drop(schlange);
    }
}

fn nachtragen(exporte: &mut Exporte, auftrag: &Auftrag) {
    let platz = exporte.auftraege.iter().position(|a| a.id == auftrag.id);
    match &auftrag.stand {
        Stand::Fertig { ergebnis } => {
            exporte.auftraege.retain(|a| a.id != auftrag.id);
            let groesse = ergebnis.metadata().map_or(0, |m| m.len());
            let wann = sekunden(SystemTime::now());
            exporte.fertig.insert(0, Exporteintrag { id: auftrag.id, datei: ergebnis.clone(), groesse, wann });
        }
        Stand::Abgebrochen => exporte.auftraege.retain(|a| a.id != auftrag.id),
        _ => match platz {
            Some(platz) => exporte.auftraege[platz] = auftrag.clone(),
            None => exporte.auftraege.push(auftrag.clone()),
        },
    }
}

/// Macht aus der Eingabe einen Namen, den jedes Laufwerk nimmt.
fn dateiname(eingabe: &str) -> String {
    let ersetzt: String = eingabe.trim().chars().map(|c| if matches!(c, '/' | ':' | '\\') { '-' } else { c }).collect();
    let name = ersetzt.trim_start_matches('.').trim();
    if name.is_empty() {
        OHNE_NAMEN.into()
    } else {
        name.into()
    }
}

/// Der Name ist frei, wenn weder der Film noch seine Untertiteldatei schon da ist.
fn freier_name(ordner: &Path, name: &str, endung: &str) -> PathBuf {
    let mit = |zusatz: String| ordner.join(format!("{name}{zusatz}.{endung}"));
    std::iter::once(String::new())
        .chain((2..).map(|n| format!(" {n}")))
        .map(mit)
        .find(|p| !p.exists() && !untertiteldatei(p).exists())
        .expect("Die Zahlen gehen nie aus")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namen_taugen_als_datei() {
        assert_eq!(dateiname(" See/Tag 1: morgens "), "See-Tag 1- morgens");
        assert_eq!(dateiname("..."), OHNE_NAMEN);
    }

    #[test]
    fn vorhandenes_bekommt_eine_nummer() {
        let ordner = tempfile::tempdir().unwrap();
        for name in ["See.mp4", "See 2.mp4"] {
            std::fs::write(ordner.path().join(name), "").unwrap();
        }
        assert_eq!(freier_name(ordner.path(), "See", "mp4"), ordner.path().join("See 3.mp4"));
        assert_eq!(freier_name(ordner.path(), "See", "mov"), ordner.path().join("See.mov"));
        std::fs::write(ordner.path().join("Tal.srt"), "").unwrap();
        assert_eq!(freier_name(ordner.path(), "Tal", "mp4"), ordner.path().join("Tal 2.mp4"));
    }

    #[test]
    fn exporte_wandern_von_laufend_zu_fertig() {
        let mut exporte = Exporte::default();
        let mut auftrag = Auftrag { id: Uuid::new_v4(), titel: "a.mp4".into(), stand: Stand::Wartet };
        nachtragen(&mut exporte, &auftrag);
        auftrag.stand = Stand::Laeuft { fortschritt: None };
        nachtragen(&mut exporte, &auftrag);
        assert_eq!((exporte.auftraege.len(), exporte.fertig.len()), (1, 0));
        auftrag.stand = Stand::Fertig { ergebnis: "/a.mp4".into() };
        nachtragen(&mut exporte, &auftrag);
        assert_eq!((exporte.auftraege.len(), exporte.fertig.len()), (0, 1));
    }
}
