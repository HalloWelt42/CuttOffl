//! Das offene Projekt mit seinen gelesenen Videos und der Stelle, an der die Vorschau steht. Hier läuft kein Faden und
//! kein Fenster: Es ist nur Rechnen, das Drumherum steht in werkstatt.rs.

use crate::vertrag::{
    Clipstand, Filmzeilenstand, Lage, Planstand, Projektstand, Sprung, Stufenstand, Tondateistand, Tonstand,
    Untertitelstand, Video, Videostand,
};
use crate::vorschau::{Bruch, Folge, Klang, Teil};
use cuttoffl_kern::plan::{abschnitt, planen, Plan, Quellen};
use cuttoffl_kern::quelle::Quelldatei;
use cuttoffl_kern::schnittliste::{Clip, Quelle, LAUT_WIE_ORIGINAL};
use cuttoffl_kern::steuerung::Steuerung;
use cuttoffl_kern::stufen::Angebot;
use cuttoffl_kern::tonspur::{Tondatei, Tonstueck};
use cuttoffl_kern::untertitel::im_film;
use cuttoffl_kern::verlauf::Verlauf;
use cuttoffl_kern::zeit::Zeit;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Knapp hinter den Beginn eines Bildes gezielt, trifft der Player es auch, wenn Zeiten gerundet sind.
const ZIELPUNKT: Zeit = Zeit(4_000);

pub enum Videolage {
    Liest,
    /// Gelesen; die Angaben stehen in `quellen`.
    Bereit(Kopie),
    Fehlt,
    Fehler(String),
}

/// Was der Mac von diesem Video abspielt.
pub enum Kopie {
    Unnoetig,
    Entsteht { anteil: f32, steuerung: Steuerung },
    Da(PathBuf),
}

/// Eine Datei der Tonspur
pub enum Tonlage {
    Liest,
    Bereit {
        datei: Tondatei,
        /// Was der Mac abspielt, sie selbst oder eine Kopie
        spielt: PathBuf,
    },
    Fehlt,
    Fehler(String),
}

pub struct Offen {
    pub id: Uuid,
    pub verlauf: Verlauf,
    pub quellen: Quellen,
    pub videos: HashMap<Uuid, Videolage>,
    pub toene: HashMap<PathBuf, Tonlage>,
    /// Diese Videos kommen ganz in den Schnitt, sobald sie gelesen sind.
    pub anhaengen: HashSet<Uuid>,
    pub ungesichert: bool,
    /// Das Video, dessen Original gerade zu sehen ist
    pub original: Option<Uuid>,
    pub laeuft: bool,
    im_film: Zeit,
    im_original: Zeit,
}

/// Ein Stück dessen, was gerade zu sehen ist: ein Clip des Films oder das ganze Original.
#[derive(Debug, Clone, Copy)]
struct Strecke<'a> {
    video: Uuid,
    quelle: Option<&'a Quelldatei>,
    von: Zeit,
    bis: Zeit,
    ab: Zeit,
}

impl Strecke<'_> {
    fn dauer(&self) -> Zeit {
        self.bis - self.von
    }

    /// Beginn des Bildes, das zu dieser Zeit des Videos zu sehen ist.
    fn bildbeginn(&self, zeit: Zeit) -> Zeit {
        self.quelle.map_or(zeit, |q| q.beginn(q.bild_bei(zeit))).max(self.von)
    }

    fn letztes_bild(&self) -> Zeit {
        self.bildbeginn(self.bis - Zeit(1))
    }

    /// Das Bild danach oder davor, wenn es noch zu dieser Strecke gehört.
    fn nachbar(&self, zeit: Zeit, vor: bool) -> Option<Zeit> {
        let quelle = self.quelle?;
        let bild = quelle.bild_bei(zeit);
        let neu = if vor { quelle.beginn(bild + 1) } else { quelle.beginn(bild.checked_sub(1)?) };
        if vor {
            (neu < self.bis).then_some(neu)
        } else {
            (quelle.beginn(bild) > self.von).then_some(neu.max(self.von))
        }
    }
}

impl Offen {
    pub fn neu(id: Uuid, verlauf: Verlauf) -> Offen {
        Offen {
            id,
            verlauf,
            quellen: Quellen::new(),
            videos: HashMap::new(),
            toene: HashMap::new(),
            anhaengen: HashSet::new(),
            ungesichert: false,
            original: None,
            laeuft: false,
            im_film: Zeit::NULL,
            im_original: Zeit::NULL,
        }
    }

    /// Hängt die neuen Videos an, in der Reihenfolge der Liste und nicht in der, in der sie gelesen wurden. Auf ein
    /// Video davor, das noch gelesen wird, warten die dahinter.
    pub fn gelesene_anhaengen(&mut self) {
        let liste: Vec<Uuid> = self.verlauf.projekt().quellen.iter().map(|q| q.id).collect();
        for video in liste.into_iter().filter(|v| self.anhaengen.contains(v)).collect::<Vec<_>>() {
            let Some(dauer) = self.quellen.get(&video).map(Quelldatei::dauer) else { return };
            self.anhaengen.remove(&video);
            let _ = self.verlauf.ziehen("anhaengen".into(), |p| p.anhaengen(video, Zeit::NULL, dauer));
            self.ungesichert = true;
        }
    }

    pub fn clip(&self, id: Uuid) -> Option<&Clip> {
        self.verlauf.projekt().clips.iter().find(|c| c.id == id)
    }

    /// Wo ein Clip im Film beginnt.
    pub fn beginn(&self, id: Uuid) -> Option<Zeit> {
        let mut ab = Zeit::NULL;
        for clip in &self.verlauf.projekt().clips {
            if clip.id == id {
                return Some(ab);
            }
            ab = ab + clip.dauer();
        }
        None
    }

    fn strecken(&self) -> Vec<Strecke<'_>> {
        if let Some(video) = self.original {
            let quelle = self.quellen.get(&video);
            let bis = quelle.map_or(Zeit::NULL, Quelldatei::dauer);
            return vec![Strecke { video, quelle, von: Zeit::NULL, bis, ab: Zeit::NULL }];
        }
        let mut ab = Zeit::NULL;
        let mut strecken = Vec::new();
        for c in &self.verlauf.projekt().clips {
            strecken.push(Strecke { video: c.quelle, quelle: self.quellen.get(&c.quelle), von: c.von, bis: c.bis, ab });
            ab = ab + c.dauer();
        }
        strecken
    }

    fn zeit(&self) -> Zeit {
        if self.original.is_some() {
            self.im_original
        } else {
            self.im_film
        }
    }

    fn zeit_setzen(&mut self, zeit: Zeit) {
        if self.original.is_some() {
            self.im_original = zeit;
        } else {
            self.im_film = zeit;
        }
    }

    pub fn lage(&self) -> Lage {
        Lage { zeit: self.zeit().0, laeuft: self.laeuft, original: self.original }
    }

    /// Wohin der Player springen muss, damit genau das Bild zu sehen ist, auf dem die Lage steht.
    pub fn zielpunkt(&self) -> Zeit {
        let zeit = self.zeit();
        let strecken = self.strecken();
        let Some(s) = strecke_bei(&strecken, zeit) else { return zeit };
        let hier = zeit - s.ab + s.von;
        let danach = s.nachbar(hier, true).unwrap_or(s.bis);
        zeit + ZIELPUNKT.min(Zeit((danach - hier).0 / 2))
    }

    /// Wo der Abspielkopf im Film steht, auch wenn gerade ein Original zu sehen ist
    pub fn filmzeit(&self) -> Zeit {
        self.im_film
    }

    /// Welches Video gerade zu sehen ist, an welcher Stelle, und bis wohin es dort läuft
    pub fn stelle(&self) -> Option<(Uuid, Zeit, Zeit)> {
        let strecken = self.strecken();
        let s = strecke_bei(&strecken, self.zeit())?;
        Some((s.video, self.zeit() - s.ab + s.von, s.bis))
    }

    /// Der Clip unter dem Abspielkopf und die Stelle in seinem Video.
    pub fn unter_dem_kopf(&self) -> Option<(Uuid, Zeit)> {
        let strecken = self.strecken();
        let platz = platz_bei(&strecken, self.zeit())?;
        let s = &strecken[platz];
        let clip = self.original.is_none().then(|| self.verlauf.projekt().clips[platz].id)?;
        Some((clip, self.zeit() - s.ab + s.von))
    }

    pub fn springen(&mut self, sprung: Sprung) {
        let strecken = self.strecken();
        let jetzt = self.zeit();
        let neu =
            match sprung {
                Sprung::Zu { zeit } => Zeit(zeit),
                Sprung::Sekunden { anzahl } => jetzt + Zeit::aus_sekunden(anzahl),
                Sprung::Schnitt { vor: true } => {
                    strecken.iter().map(|s| s.ab).find(|ab| *ab > jetzt).unwrap_or(Zeit(i64::MAX / 2))
                }
                Sprung::Schnitt { vor: false } => {
                    strecken.iter().rev().map(|s| s.ab).find(|ab| *ab < jetzt).unwrap_or(Zeit::NULL)
                }
                Sprung::Bilder { anzahl } => {
                    let vor = anzahl > 0;
                    (0..anzahl.unsigned_abs())
                        .try_fold(jetzt, |z, _| bild_weiter(&strecken, z, vor))
                        .unwrap_or(if vor { Zeit(i64::MAX / 2) } else { Zeit::NULL })
                }
            };
        let neu = eingerastet(&strecken, neu);
        self.zeit_setzen(neu);
    }

    /// Nach einer Änderung kann der Film kürzer sein; die Stelle bleibt dann auf dem letzten Bild.
    pub fn stelle_pruefen(&mut self) {
        if self.original.is_some_and(|v| self.verlauf.projekt().quelle(v).is_none()) {
            self.original = None;
        }
        self.springen(Sprung::Zu { zeit: self.zeit().0 });
    }

    pub fn am_ende(&self) -> bool {
        self.strecken().last().is_none_or(|s| self.zeit() - s.ab + s.von >= s.letztes_bild())
    }

    /// Was der Player abspielen soll.
    pub fn folge(&self) -> Folge {
        let strecken = self.strecken();
        let mut erstes = None;
        let mut gemischt = false;
        for q in strecken.iter().filter_map(|s| s.quelle) {
            let art = (q.bild.angezeigt(), q.bild.drehung);
            gemischt |= *erstes.get_or_insert(art) != art;
        }
        let projekt = self.verlauf.projekt();
        let teile = strecken.iter().enumerate().map(|(i, s)| {
            let laut = match self.original {
                Some(_) => LAUT_WIE_ORIGINAL,
                None if projekt.videoton_aus => 0,
                None => projekt.clips[i].lautstaerke,
            };
            self.teil(s, laut)
        });
        let teile = teile.filter(|t| t.dauer.oben > 0).collect();
        let einpassen = erstes.filter(|_| gemischt).map(|((b, h), _)| (b as f64, h as f64));
        let klaenge = if self.original.is_some() { Vec::new() } else { self.klaenge() };
        Folge { teile, einpassen, klaenge }
    }

    /// Was von der Tonspur im Film zu hören ist und schon gelesen wurde.
    fn klaenge(&self) -> Vec<Klang> {
        let projekt = self.verlauf.projekt();
        let dauer = projekt.dauer();
        let hoerbar = projekt.tonspur.iter().filter_map(|t| t.im_film(dauer));
        let klang = |t: Tonstueck| {
            let Some(Tonlage::Bereit { spielt, .. }) = self.toene.get(&t.pfad) else { return None };
            Some(Klang {
                datei: spielt.clone(),
                von: t.von,
                dauer: t.dauer(),
                ab: t.ab,
                lautstaerke: t.lautstaerke as f32 / LAUT_WIE_ORIGINAL as f32,
                einblenden: t.einblenden,
                ausblenden: t.ausblenden,
            })
        };
        hoerbar.filter_map(klang).collect()
    }

    fn teil(&self, s: &Strecke, lautstaerke: u16) -> Teil {
        let mikro = |z: Zeit| Bruch { oben: z.0, unten: 1_000_000 };
        let lautstaerke = lautstaerke as f32 / LAUT_WIE_ORIGINAL as f32;
        let leer = Teil { datei: None, von: mikro(Zeit::NULL), dauer: mikro(s.dauer()), lautstaerke };
        let (Some(quelle), Some(Videolage::Bereit(kopie))) = (s.quelle, self.videos.get(&s.video)) else { return leer };
        match kopie {
            Kopie::Entsteht { .. } => leer,
            Kopie::Da(datei) => Teil { datei: Some(datei.clone()), von: mikro(s.von), ..leer },
            Kopie::Unnoetig => {
                let basis = quelle.verzeichnis.zeitbasis;
                let clip = Clip { id: s.video, quelle: s.video, von: s.von, bis: s.bis, lautstaerke: 0 };
                let (Some(a), Ok(unten)) = (abschnitt(&clip, quelle), i32::try_from(basis.nenner)) else { return leer };
                let bruch = |ticks: i64| Bruch { oben: ticks * basis.zaehler, unten };
                Teil { datei: Some(quelle.pfad.clone()), von: bruch(a.von), dauer: bruch(a.bis - a.von), lautstaerke }
            }
        }
    }

    /// Der Plan für den Export, wenn alle benutzten Videos gelesen sind.
    pub fn plan(&self) -> Option<Plan> {
        planen(self.verlauf.projekt(), &self.quellen).ok()
    }

    pub fn stand(&self) -> Projektstand {
        let projekt = self.verlauf.projekt();
        let plan = self.plan();
        let mut kopiert = plan.as_ref().map(|p| self.kopiert(p)).unwrap_or_default().into_iter();
        let mut ab = 0;
        let clips = projekt.clips.iter().map(|c| {
            let clip = Clipstand {
                id: c.id,
                video: c.quelle,
                ab,
                von: c.von.0,
                bis: c.bis.0,
                lautstaerke: c.lautstaerke,
                kopiert: kopiert.next().unwrap_or_default(),
            };
            ab += c.dauer().0;
            clip
        });
        let clips = clips.collect();
        Projektstand {
            id: self.id,
            name: projekt.name.clone(),
            videos: projekt.quellen.iter().map(|q| self.video(q)).collect(),
            clips,
            dauer: ab,
            untertitel: self.untertitel(),
            filmzeilen: self.filmzeilen(),
            tonspur: projekt.tonspur.iter().map(|t| self.tonstand(t)).collect(),
            videoton_aus: projekt.videoton_aus,
            ausgabe: projekt.ausgabe.clone(),
            zurueck: self.verlauf.kann_zurueck(),
            vor: self.verlauf.kann_vor(),
            plan: plan.map(|p| self.planstand(p)),
        }
    }

    fn untertitel(&self) -> Vec<Untertitelstand> {
        let zeilen = self.verlauf.projekt().untertitel.iter();
        let stand = zeilen.map(|u| Untertitelstand {
            id: u.id,
            video: u.quelle,
            von: u.von.0,
            bis: u.bis.0,
            text: u.text.clone(),
        });
        stand.collect()
    }

    fn filmzeilen(&self) -> Vec<Filmzeilenstand> {
        let projekt = self.verlauf.projekt();
        let zeilen = im_film(&projekt.clips, &projekt.untertitel).into_iter();
        let stand = zeilen.map(|z| Filmzeilenstand {
            untertitel: z.untertitel,
            clip: z.clip,
            von: z.zeile.von.0,
            bis: z.zeile.bis.0,
        });
        stand.collect()
    }

    fn tonstand(&self, t: &Tonstueck) -> Tonstand {
        let stand = match self.toene.get(&t.pfad) {
            Some(Tonlage::Bereit { .. }) => Tondateistand::Bereit,
            Some(Tonlage::Fehlt) => Tondateistand::Fehlt,
            Some(Tonlage::Fehler(meldung)) => Tondateistand::Fehler { meldung: meldung.clone() },
            Some(Tonlage::Liest) | None => Tondateistand::Liest,
        };
        Tonstand {
            id: t.id,
            name: t.anzeigename(),
            pfad: t.pfad.clone(),
            ab: t.ab.0,
            von: t.von.0,
            bis: t.bis.0,
            lautstaerke: t.lautstaerke,
            einblenden: t.einblenden.0,
            ausblenden: t.ausblenden.0,
            stand,
        }
    }

    /// Wie lang die Datei eines Stücks ist, sobald sie gelesen ist
    pub fn tonlaenge(&self, pfad: &Path) -> Option<Zeit> {
        match self.toene.get(pfad)? {
            Tonlage::Bereit { datei, .. } => Some(datei.dauer),
            _ => None,
        }
    }

    fn kopiert(&self, plan: &Plan) -> Vec<Vec<(i64, i64)>> {
        let clips = &self.verlauf.projekt().clips;
        let bilder: Vec<_> =
            clips.iter().map(|c| abschnitt(c, &self.quellen[&c.quelle]).map_or(0..0, |a| a.bilder)).collect();
        let je_clip = plan.kopiert_je_clip(&bilder);
        let zeiten = clips.iter().zip(je_clip).map(|(c, stellen)| {
            let q = &self.quellen[&c.quelle];
            stellen.into_iter().map(|b| (q.beginn(b.start).max(c.von).0, q.beginn(b.end).min(c.bis).0)).collect()
        });
        zeiten.collect()
    }

    fn planstand(&self, plan: Plan) -> Planstand {
        let projekt = self.verlauf.projekt();
        let ausgabe = &projekt.ausgabe;
        let original = ausgabe.wie_original();
        let angebot = Angebot::fuer(&self.quellen[&projekt.clips[0].quelle]);
        let stufen = angebot.stufen.iter().map(|s| Stufenstand {
            name: s.name,
            aufloesung: s.aufloesung,
            bildrate: s.bildrate,
            ausgabe: s.anwenden(ausgabe),
        });
        Planstand {
            kopiert: plan.kopierte_bilder() as f64 / plan.bilder().max(1) as f64,
            originalgroesse: plan.groesse_im_original(&self.quellen, original.tonrate()),
            grund: plan.grund,
            hinweise: plan.hinweise,
            codec: plan.codec,
            original,
            stufen: stufen.collect(),
            aufloesungen: angebot.aufloesungen,
            bildraten: angebot.bildraten,
        }
    }

    fn video(&self, quelle: &Quelle) -> Video {
        let stand = match (self.videos.get(&quelle.id), self.quellen.get(&quelle.id)) {
            (Some(Videolage::Fehlt), _) => Videostand::Fehlt,
            (Some(Videolage::Fehler(meldung)), _) => Videostand::Fehler { meldung: meldung.clone() },
            (Some(Videolage::Bereit(kopie)), Some(q)) => {
                let (breite, hoehe) = q.bild.angezeigt();
                let kopie = match kopie {
                    Kopie::Entsteht { anteil, .. } => Some(*anteil),
                    _ => None,
                };
                Videostand::Bereit { dauer: q.dauer().0, breite, hoehe, ton: q.ton.is_some(), kopie }
            }
            _ => Videostand::Liest,
        };
        Video { id: quelle.id, name: quelle.anzeigename(), pfad: quelle.pfad.clone(), stand }
    }
}

fn platz_bei(strecken: &[Strecke], zeit: Zeit) -> Option<usize> {
    let hinter = strecken.partition_point(|s| s.ab <= zeit);
    (!strecken.is_empty()).then(|| hinter.saturating_sub(1))
}

fn strecke_bei<'a, 'b>(strecken: &'b [Strecke<'a>], zeit: Zeit) -> Option<&'b Strecke<'a>> {
    platz_bei(strecken, zeit).map(|platz| &strecken[platz])
}

/// Der Beginn des Bildes, das zu dieser Zeit zu sehen ist; hinter dem Ende das letzte.
fn eingerastet(strecken: &[Strecke], zeit: Zeit) -> Zeit {
    let zeit = zeit.max(Zeit::NULL);
    let Some(s) = strecke_bei(strecken, zeit) else { return Zeit::NULL };
    let in_quelle = (zeit - s.ab + s.von).min(s.bis - Zeit(1)).max(s.von);
    s.bildbeginn(in_quelle) - s.von + s.ab
}

fn bild_weiter(strecken: &[Strecke], zeit: Zeit, vor: bool) -> Option<Zeit> {
    let platz = platz_bei(strecken, zeit)?;
    let s = &strecken[platz];
    if let Some(neu) = s.nachbar(zeit - s.ab + s.von, vor) {
        return Some(neu - s.von + s.ab);
    }
    if vor {
        strecken.get(platz + 1).map(|n| n.ab)
    } else {
        strecken.get(platz.checked_sub(1)?).map(|n| n.letztes_bild() - n.von + n.ab)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cuttoffl_kern::quelle::{Bildformat, Bildverzeichnis, Farbraum, Paket};
    use cuttoffl_kern::zeit::Zeitbasis;

    /// 25 Bilder je Sekunde, 10 s, alle 50 Bilder ein Schlüsselbild
    fn quelle(pfad: &str, breite: u32) -> Quelldatei {
        let pakete = (0..250).map(|i| Paket { pts: i, groesse: 1000, schluessel: i % 50 == 0 }).collect();
        Quelldatei {
            pfad: pfad.into(),
            strom: 0,
            bild: Bildformat {
                codec: "h264".into(),
                breite,
                hoehe: 1080,
                punktformat: "yuv420p".into(),
                punktverhaeltnis: (1, 1),
                drehung: 0,
                farbraum: Farbraum::default(),
                halbbilder: false,
            },
            ton: None,
            verzeichnis: Bildverzeichnis::neu(Zeitbasis { zaehler: 1, nenner: 25 }, pakete, 1),
            nullpunkt: Zeit::NULL,
            springbar: true,
        }
    }

    fn bild(n: i64) -> Zeit {
        Zeit(n * 40_000)
    }

    /// Film aus den Bildern 10 bis 14 und 100 bis 102 desselben Videos
    fn offen() -> (Offen, Uuid) {
        let mut o = Offen::neu(Uuid::new_v4(), Verlauf::default());
        let video = o
            .verlauf
            .aendern(|p| {
                let q = p.quelle_aufnehmen("a.mp4");
                p.anhaengen(q, bild(10), bild(15))?;
                p.anhaengen(q, bild(100), bild(103))?;
                Ok(q)
            })
            .unwrap();
        o.quellen.insert(video, quelle("a.mp4", 1920));
        o.videos.insert(video, Videolage::Bereit(Kopie::Unnoetig));
        (o, video)
    }

    fn nach(o: &mut Offen, sprung: Sprung) -> i64 {
        o.springen(sprung);
        o.lage().zeit / 40_000
    }

    #[test]
    fn einzelbilder_laufen_ueber_den_schnitt() {
        let (mut o, _) = offen();
        nach(&mut o, Sprung::Zu { zeit: 3 * 40_000 + 17 });
        assert_eq!(o.lage().zeit, 3 * 40_000, "mitten im Bild rastet auf seinen Beginn");
        assert_eq!(nach(&mut o, Sprung::Bilder { anzahl: 2 }), 5);
        assert_eq!(o.unter_dem_kopf().unwrap().1, bild(100));
        assert_eq!(nach(&mut o, Sprung::Bilder { anzahl: -1 }), 4);
        assert_eq!(o.unter_dem_kopf().unwrap().1, bild(14));
        assert_eq!(nach(&mut o, Sprung::Bilder { anzahl: 10 }), 7, "hinten bleibt das letzte Bild stehen");
        assert!(o.am_ende());
        assert_eq!(nach(&mut o, Sprung::Bilder { anzahl: -100 }), 0);
    }

    #[test]
    fn schnitte_anspringen() {
        let (mut o, _) = offen();
        assert_eq!(nach(&mut o, Sprung::Schnitt { vor: true }), 5);
        assert_eq!(nach(&mut o, Sprung::Schnitt { vor: true }), 7);
        assert_eq!(nach(&mut o, Sprung::Schnitt { vor: false }), 5);
        assert_eq!(nach(&mut o, Sprung::Schnitt { vor: false }), 0);
        assert_eq!(nach(&mut o, Sprung::Sekunden { anzahl: 60.0 }), 7);
    }

    #[test]
    fn ziel_liegt_im_bild_und_nicht_auf_der_kante() {
        let (mut o, _) = offen();
        nach(&mut o, Sprung::Zu { zeit: 40_000 });
        assert_eq!(o.zielpunkt(), Zeit(44_000));
    }

    #[test]
    fn original_hat_seine_eigene_stelle() {
        let (mut o, video) = offen();
        nach(&mut o, Sprung::Zu { zeit: 120_000 });
        o.original = Some(video);
        assert_eq!(nach(&mut o, Sprung::Zu { zeit: 5_000_000 }), 125);
        assert_eq!(o.folge().teile.len(), 1);
        assert!(o.unter_dem_kopf().is_none(), "im Original gibt es keinen Clip zu teilen");
        o.original = None;
        assert_eq!(o.lage().zeit, 120_000);
    }

    #[test]
    fn folge_nennt_ticks_und_laesst_fehlendes_leer() {
        let (mut o, video) = offen();
        let folge = o.folge();
        assert_eq!(folge.einpassen, None);
        assert_eq!(folge.teile[1].von, Bruch { oben: 100, unten: 25 });
        assert_eq!(folge.teile[1].dauer, Bruch { oben: 3, unten: 25 });
        o.videos.insert(video, Videolage::Fehlt);
        assert!(o.folge().teile.iter().all(|t| t.datei.is_none() && t.dauer.oben > 0));
    }

    #[test]
    fn verschieden_grosse_videos_werden_eingepasst() {
        let (mut o, _) = offen();
        let zweites = o
            .verlauf
            .aendern(|p| {
                let q = p.quelle_aufnehmen("b.mp4");
                p.anhaengen(q, bild(0), bild(5))?;
                Ok(q)
            })
            .unwrap();
        o.quellen.insert(zweites, quelle("b.mp4", 1440));
        o.videos.insert(zweites, Videolage::Bereit(Kopie::Da("k.mov".into())));
        let folge = o.folge();
        assert_eq!(folge.einpassen, Some((1920.0, 1080.0)));
        assert_eq!(folge.teile[2].datei, Some("k.mov".into()));
    }

    #[test]
    fn stand_zeigt_kopierte_stellen_je_clip() {
        let (mut o, _) = offen();
        let id = o.verlauf.projekt().clips[0].id;
        o.verlauf.aendern(|p| p.trimmen(id, bild(30), bild(120))).unwrap();
        let stand = o.stand();
        assert_eq!(stand.clips[0].kopiert, [(bild(50).0, bild(100).0)]);
        assert_eq!((stand.clips[1].ab, stand.dauer), (bild(90).0, bild(93).0));
        assert!((stand.plan.unwrap().kopiert - 50.0 / 93.0).abs() < 1e-9);
    }

    #[test]
    fn musik_endet_mit_dem_film_und_wartet_auf_ihre_datei() {
        let (mut o, video) = offen();
        let stueck = Tonstueck { ausblenden: bild(2), ..Tonstueck::neu("m.mp3".into(), bild(100), bild(2)) };
        o.verlauf.aendern(|p| p.ton_einfuegen(stueck)).unwrap();
        assert!(o.folge().klaenge.is_empty());
        let datei = Tondatei {
            pfad: "m.mp3".into(),
            strom: 0,
            codec: "mp3".into(),
            kanaele: 2,
            dauer: bild(100),
            nullpunkt: Zeit::NULL,
        };
        o.toene.insert("m.mp3".into(), Tonlage::Bereit { datei, spielt: "k.m4a".into() });
        let klang = o.folge().klaenge.remove(0);
        assert_eq!((klang.ab, klang.dauer, klang.ausblenden), (bild(2), bild(6), bild(2)));
        assert_eq!(klang.datei, PathBuf::from("k.m4a"));
        o.verlauf
            .aendern(|p| {
                p.videoton_aus = true;
                Ok(())
            })
            .unwrap();
        assert!(o.folge().teile.iter().all(|t| t.lautstaerke == 0.0));
        o.original = Some(video);
        assert!(o.folge().klaenge.is_empty() && o.folge().teile[0].lautstaerke == 1.0, "das Original klingt für sich");
    }

    #[test]
    fn stelle_bleibt_nach_dem_kuerzen_im_film() {
        let (mut o, _) = offen();
        nach(&mut o, Sprung::Zu { zeit: 7 * 40_000 });
        let letzter = o.verlauf.projekt().clips[1].id;
        o.verlauf.aendern(|p| p.entfernen(letzter)).unwrap();
        o.stelle_pruefen();
        assert_eq!(o.lage().zeit, 4 * 40_000);
    }

    #[test]
    fn neue_videos_stehen_in_der_reihenfolge_der_liste() {
        let mut o = Offen::neu(Uuid::new_v4(), Verlauf::default());
        let namen = ["a.mp4", "b.mp4", "c.mp4"];
        let ids = o.verlauf.aendern(|p| Ok(namen.map(|n| p.quelle_aufnehmen(n)))).unwrap();
        o.anhaengen.extend(ids);
        for n in [2, 0, 1] {
            o.quellen.insert(ids[n], quelle(namen[n], 1920));
            o.gelesene_anhaengen();
            assert_eq!(o.verlauf.projekt().clips.len(), [0, 1, 3][[2, 0, 1].iter().position(|k| *k == n).unwrap()]);
        }
        assert!(o.verlauf.projekt().clips.iter().map(|c| c.quelle).eq(ids));
        o.verlauf.zurueck();
        assert!(o.verlauf.projekt().clips.is_empty(), "alle zusammen sind ein Schritt");
    }

    #[test]
    fn leeres_projekt_steht_am_anfang() {
        let mut o = Offen::neu(Uuid::new_v4(), Verlauf::default());
        assert_eq!(nach(&mut o, Sprung::Bilder { anzahl: 1 }), 0);
        assert!(o.am_ende() && o.folge().teile.is_empty() && o.stand().plan.is_none());
    }
}
