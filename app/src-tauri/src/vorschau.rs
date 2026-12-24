//! Die Vorschau: der System-Player des Mac spielt die Schnittliste, ohne dass etwas gerendert wird. Sein Bild liegt
//! unter der durchsichtigen Oberfläche, die an dieser Stelle ein Loch lässt.
//!
//! Zwei Bahnen wechseln sich ab. Ändert sich der Schnitt, lädt die hintere den neuen Stand und springt an die richtige
//! Stelle; erst wenn ihr Bild steht, kommt sie nach vorn. So blitzt beim Ziehen an einem Clip nie Schwarz auf.
//!
//! Alles hier läuft im Hauptfaden. [`Vorschau`] ist der Griff daran für alle anderen.

use crate::vertrag::Rahmen;
use block2::RcBlock;
use cuttoffl_kern::zeit::Zeit;
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2::{msg_send, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSView, NSWindowOrderingMode};
use objc2_av_foundation::*;
use objc2_core_foundation::{CGAffineTransform, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGColor;
use objc2_core_media::{CMTime, CMTimeFlags, CMTimeRange};
use objc2_foundation::{NSArray, NSDictionary, NSNotification, NSNotificationCenter, NSNumber, NSString, NSURL};
use objc2_quartz_core::CATransaction;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Zeittakt für alles, was in Mikrosekunden gerechnet ist
const MIKRO: i32 = 1_000_000;
/// So oft meldet der Player beim Abspielen seine Stelle, je Sekunde.
const MELDUNGEN: i32 = 30;
/// So oft wird beim Laden nachgesehen, wie weit es ist.
const TAKT: Duration = Duration::from_millis(4);
/// Länger wartet das Laden auf kein Video, etwa auf einem Netzlaufwerk, das nicht mehr antwortet.
const LADEFRIST: Duration = Duration::from_secs(20);
/// Hat die Stelle kein Bild (fehlendes Video), kommt auch keines; dann wechselt die Bahn trotzdem.
const BILDFRIST: Duration = Duration::from_millis(400);

/// Eine Zeit als Bruch in der Zählung der Quelle, damit beim Zusammensetzen nichts gerundet wird.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bruch {
    pub oben: i64,
    pub unten: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Teil {
    /// Die Datei, die der Mac abspielt: das Original oder seine Vorschaukopie. Ohne Datei bleibt es hier schwarz.
    pub datei: Option<PathBuf>,
    pub von: Bruch,
    pub dauer: Bruch,
    /// 1 ist wie das Original
    pub lautstaerke: f32,
}

/// Was abgespielt wird, vom ersten bis zum letzten Bild.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Folge {
    pub teile: Vec<Teil>,
    /// Größe des Films, wenn sich die Videos unterscheiden und jedes für sich eingepasst wird
    pub einpassen: Option<(f64, f64)>,
    /// Musik und anderer Ton unter dem Film; nichts davon reicht über sein Ende
    pub klaenge: Vec<Klang>,
}

/// Ein Stück der Tonspur an seinem Platz
#[derive(Debug, Clone, PartialEq)]
pub struct Klang {
    pub datei: PathBuf,
    pub von: Zeit,
    pub dauer: Zeit,
    pub ab: Zeit,
    pub lautstaerke: f32,
    pub einblenden: Zeit,
    pub ausblenden: Zeit,
}

impl Folge {
    fn dateien(&self) -> impl Iterator<Item = &PathBuf> {
        self.teile.iter().filter_map(|t| t.datei.as_ref()).chain(self.klaenge.iter().map(|k| &k.datei))
    }
}

pub enum Meldung {
    /// Der Player ist beim Abspielen hier angekommen.
    Zeit(Zeit),
    Ende,
    Fehler(String),
}

type Melder = Arc<dyn Fn(Meldung) + Send + Sync>;

/// Der Griff an der Vorschau, von jedem Faden aus benutzbar.
#[derive(Clone, Copy)]
pub struct Vorschau;

impl Vorschau {
    /// Legt das Bild unter die Oberfläche. Nur im Hauptfaden.
    pub fn einrichten(ueber: &NSView, melder: impl Fn(Meldung) + Send + Sync + 'static) {
        let mtm = MainThreadMarker::new().expect("Die Vorschau entsteht im Hauptfaden");
        let buehne = Buehne::neu(mtm, ueber, Arc::new(melder));
        BUEHNE.with_borrow_mut(|b| *b = Some(buehne));
    }

    /// Zeigt diese Folge an dieser Stelle. Kommt schneller Neues, als es lädt, zählt nur das Letzte.
    pub fn zeigen(self, folge: Folge, stelle: Zeit) {
        mit(move |b| b.zeigen(folge, stelle));
    }

    pub fn springen(self, stelle: Zeit) {
        mit(move |b| b.springen(stelle));
    }

    pub fn spielen(self, an: bool) {
        mit(move |b| b.spielen(an));
    }

    pub fn rahmen(self, rahmen: Rahmen) {
        mit(move |b| b.rahmen_setzen(rahmen));
    }
}

thread_local! {
    static BUEHNE: RefCell<Option<Buehne>> = const { RefCell::new(None) };
}

fn mit(tun: impl FnOnce(&mut Buehne) + Send + 'static) {
    DispatchQueue::main().exec_async(move || {
        BUEHNE.with_borrow_mut(|b| {
            if let Some(b) = b {
                tun(b);
            }
        });
    });
}

fn mit_spaeter(tun: impl FnOnce(&mut Buehne) + Send + 'static) {
    let Ok(wann) = DispatchTime::try_from(TAKT) else { return mit(tun) };
    let _ = DispatchQueue::main().after(wann, move || {
        BUEHNE.with_borrow_mut(|b| {
            if let Some(b) = b {
                tun(b);
            }
        });
    });
}

struct Bahn {
    spieler: Retained<AVPlayer>,
    schicht: Retained<AVPlayerLayer>,
    /// Hält die Meldungen am Leben; endet mit der App.
    _beobachter: Retained<AnyObject>,
}

enum Phase {
    /// Die Dateien werden geöffnet.
    Oeffnen,
    /// Der Player macht die Folge bereit.
    Bereit(Retained<AVPlayerItem>),
    /// Er springt an die verlangte Stelle.
    Springt,
    /// Das Bild kommt auf den Schirm.
    Bild(Instant),
}

struct Ladung {
    folge: Folge,
    stelle: Zeit,
    seit: Instant,
    phase: Phase,
}

struct Buehne {
    mtm: MainThreadMarker,
    melder: Melder,
    flaeche: Retained<NSView>,
    bahnen: [Bahn; 2],
    vorn: usize,
    dateien: HashMap<PathBuf, Retained<AVURLAsset>>,
    ladung: Option<Ladung>,
    /// Was als Nächstes zu laden ist
    danach: Option<(Folge, Zeit)>,
    springt: bool,
    /// Wohin danach zu springen ist
    sprung: Option<Zeit>,
    laeuft: bool,
}

fn mikro(zeit: Zeit) -> CMTime {
    unsafe { CMTime::new(zeit.0, MIKRO) }
}

fn cm(b: Bruch) -> CMTime {
    unsafe { CMTime::new(b.oben, b.unten) }
}

fn null() -> CMTime {
    mikro(Zeit::NULL)
}

fn ohne_uebergang(tun: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    tun();
    CATransaction::commit();
}

impl Bahn {
    fn neu(mtm: MainThreadMarker, nummer: usize) -> Bahn {
        unsafe {
            let spieler = AVPlayer::new(mtm);
            spieler.setActionAtItemEnd(AVPlayerActionAtItemEnd::Pause);
            let schicht = AVPlayerLayer::playerLayerWithPlayer(Some(&spieler));
            if let Some(art) = AVLayerVideoGravityResizeAspect {
                schicht.setVideoGravity(art);
            }
            schicht.setHidden(true);
            let melden = RcBlock::new(move |zeit: CMTime| {
                let zeit = Zeit::aus_sekunden(zeit.seconds());
                mit(move |b| b.angekommen(nummer, zeit));
            });
            let abstand = CMTime::new(1, MELDUNGEN);
            let beobachter = spieler.addPeriodicTimeObserverForInterval_queue_usingBlock(abstand, None, &melden);
            Bahn { spieler, schicht, _beobachter: beobachter }
        }
    }
}

impl Buehne {
    fn neu(mtm: MainThreadMarker, ueber: &NSView, melder: Melder) -> Buehne {
        let flaeche = NSView::initWithFrame(NSView::alloc(mtm), CGRect::default());
        flaeche.setWantsLayer(true);
        let bahnen = [Bahn::neu(mtm, 0), Bahn::neu(mtm, 1)];
        if let Some(schicht) = flaeche.layer() {
            schicht.setBackgroundColor(Some(&CGColor::new_generic_rgb(0.0, 0.0, 0.0, 1.0)));
            schicht.setMasksToBounds(true);
            bahnen.iter().for_each(|b| schicht.addSublayer(&b.schicht));
        }
        // SAFETY: Beide Ansichten leben im Hauptfaden, die Oberfläche ist schon im Fenster.
        if let Some(eltern) = unsafe { ueber.superview() } {
            eltern.addSubview_positioned_relativeTo(&flaeche, NSWindowOrderingMode::Below, Some(ueber));
        }
        zu_ende_melden();
        Buehne {
            mtm,
            melder,
            flaeche,
            bahnen,
            vorn: 0,
            dateien: HashMap::new(),
            ladung: None,
            danach: None,
            springt: false,
            sprung: None,
            laeuft: false,
        }
    }

    fn rahmen_setzen(&mut self, r: Rahmen) {
        // SAFETY: wie in `neu`
        let Some(eltern) = (unsafe { self.flaeche.superview() }) else { return };
        // Die Oberfläche zählt von oben, das Fenster von unten.
        let y = if eltern.isFlipped() { r.y } else { eltern.bounds().size.height - r.y - r.hoehe };
        let groesse = CGSize::new(r.breite.max(0.0), r.hoehe.max(0.0));
        ohne_uebergang(|| {
            self.flaeche.setFrame(CGRect::new(CGPoint::new(r.x, y), groesse));
            if let Some(schicht) = self.flaeche.layer() {
                schicht.setCornerRadius(r.ecke);
            }
            for bahn in &self.bahnen {
                bahn.schicht.setFrame(CGRect::new(CGPoint::new(0.0, 0.0), groesse));
            }
        });
    }

    fn zeigen(&mut self, folge: Folge, stelle: Zeit) {
        self.sprung = None;
        self.danach = Some((folge, stelle));
        if self.ladung.is_none() {
            self.naechste();
        }
    }

    fn naechste(&mut self) {
        let Some((folge, stelle)) = self.danach.take() else { return };
        if folge.teile.is_empty() {
            self.leeren();
            return;
        }
        self.dateien.retain(|pfad, _| folge.dateien().any(|d| d == pfad));
        for pfad in folge.dateien() {
            if !self.dateien.contains_key(pfad) {
                self.dateien.insert(pfad.clone(), oeffnen(pfad));
            }
        }
        self.ladung = Some(Ladung { folge, stelle, seit: Instant::now(), phase: Phase::Oeffnen });
        self.weiter();
    }

    fn leeren(&mut self) {
        for bahn in &self.bahnen {
            unsafe { bahn.spieler.replaceCurrentItemWithPlayerItem(None) };
            ohne_uebergang(|| bahn.schicht.setHidden(true));
        }
        self.dateien.clear();
    }

    /// Bringt das Laden so weit voran, wie es gerade geht, und sieht sonst gleich wieder nach.
    fn weiter(&mut self) {
        let hinten = 1 - self.vorn;
        let Some(ladung) = &mut self.ladung else { return };
        if ladung.seit.elapsed() > LADEFRIST {
            return self.scheitert("Ein Video antwortet nicht. Ist das Laufwerk noch verbunden?".into());
        }
        let spieler = self.bahnen[hinten].spieler.clone();
        match &ladung.phase {
            Phase::Oeffnen => {
                if ladung.folge.dateien().any(|p| laedt_noch(&self.dateien[p])) {
                    return mit_spaeter(Buehne::weiter);
                }
                match zusammensetzen(&ladung.folge, &self.dateien, self.mtm) {
                    Ok(posten) => {
                        unsafe { spieler.replaceCurrentItemWithPlayerItem(Some(&posten)) };
                        ladung.phase = Phase::Bereit(posten);
                        mit_spaeter(Buehne::weiter)
                    }
                    Err(grund) => self.scheitert(grund),
                }
            }
            Phase::Bereit(posten) => match unsafe { posten.status() } {
                AVPlayerItemStatus::ReadyToPlay => {
                    let stelle = mikro(ladung.stelle);
                    ladung.phase = Phase::Springt;
                    let da = RcBlock::new(|_: Bool| {
                        mit(|b| {
                            if let Some(l) = &mut b.ladung {
                                l.phase = Phase::Bild(Instant::now());
                            }
                            b.weiter();
                        })
                    });
                    unsafe {
                        spieler.seekToTime_toleranceBefore_toleranceAfter_completionHandler(stelle, null(), null(), &da)
                    };
                }
                AVPlayerItemStatus::Failed => {
                    let grund = unsafe { posten.error() }.map(|f| f.localizedDescription().to_string());
                    self.scheitert(grund.unwrap_or_else(|| "Das Video lässt sich nicht abspielen.".into()));
                }
                _ => mit_spaeter(Buehne::weiter),
            },
            Phase::Springt => {}
            Phase::Bild(seit) => {
                let da = unsafe { self.bahnen[hinten].schicht.isReadyForDisplay() };
                if !da && seit.elapsed() < BILDFRIST {
                    return mit_spaeter(Buehne::weiter);
                }
                self.wechseln();
            }
        }
    }

    /// Die hintere Bahn ist fertig und kommt nach vorn.
    fn wechseln(&mut self) {
        self.ladung = None;
        let alt = self.vorn;
        self.vorn = 1 - alt;
        ohne_uebergang(|| {
            self.bahnen[self.vorn].schicht.setHidden(false);
            self.bahnen[alt].schicht.setHidden(true);
        });
        unsafe {
            self.bahnen[alt].spieler.pause();
            self.bahnen[alt].spieler.replaceCurrentItemWithPlayerItem(None);
        }
        if self.danach.is_some() {
            self.sprung = None;
            return self.naechste();
        }
        if let Some(stelle) = self.sprung.take() {
            return self.springen(stelle);
        }
        if self.laeuft {
            unsafe { self.bahnen[self.vorn].spieler.play() };
        }
    }

    fn scheitert(&mut self, grund: String) {
        self.ladung = None;
        self.laeuft = false;
        (self.melder)(Meldung::Fehler(grund));
        self.naechste();
    }

    fn springen(&mut self, stelle: Zeit) {
        if let Some((_, wartend)) = &mut self.danach {
            *wartend = stelle;
            return;
        }
        if self.ladung.is_some() || self.springt {
            self.sprung = Some(stelle);
            return;
        }
        self.springt = true;
        let spieler = &self.bahnen[self.vorn].spieler;
        let da = RcBlock::new(|_: Bool| mit(Buehne::gesprungen));
        unsafe {
            if spieler.currentItem().is_none() {
                self.springt = false;
                return;
            }
            // Solange gesprungen wird, steht der Player; sonst liefe er zwischen zwei Sprüngen ein Stück weiter.
            spieler.pause();
            spieler.seekToTime_toleranceBefore_toleranceAfter_completionHandler(mikro(stelle), null(), null(), &da);
        }
    }

    fn gesprungen(&mut self) {
        self.springt = false;
        if self.ladung.is_some() {
            return;
        }
        if let Some(stelle) = self.sprung.take() {
            return self.springen(stelle);
        }
        if self.laeuft {
            unsafe { self.bahnen[self.vorn].spieler.play() };
        }
    }

    fn spielen(&mut self, an: bool) {
        self.laeuft = an;
        // Lädt oder springt er gerade, geht es von selbst weiter, sobald er da ist.
        if self.ladung.is_some() || self.springt {
            return;
        }
        let spieler = &self.bahnen[self.vorn].spieler;
        unsafe {
            if an {
                spieler.play()
            } else {
                spieler.pause()
            }
        }
    }

    fn angekommen(&mut self, bahn: usize, zeit: Zeit) {
        if bahn != self.vorn || !self.laeuft || self.ladung.is_some() || self.springt {
            return;
        }
        (self.melder)(Meldung::Zeit(zeit));
    }

    /// Der Player hat eine Folge zu Ende gespielt. Es kann noch eine alte gewesen sein.
    fn zu_ende(&mut self) {
        let vorn = unsafe { self.bahnen[self.vorn].spieler.currentItem() };
        let am_ende = vorn.is_some_and(|p| unsafe { p.currentTime().compare(p.duration()) >= 0 });
        if am_ende && self.laeuft && self.ladung.is_none() && !self.springt {
            self.laeuft = false;
            (self.melder)(Meldung::Ende);
        }
    }
}

/// Hört auf das Ende jeder Folge. Die Zeitmeldungen des Players reichen dafür nicht: Nach dem letzten Bild kommt oft
/// keine mehr.
fn zu_ende_melden() {
    let melden = RcBlock::new(|_: NonNull<NSNotification>| mit(Buehne::zu_ende));
    unsafe {
        let name = Some(AVPlayerItemDidPlayToEndTimeNotification);
        let beobachter =
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(name, None, None, &melden);
        // Gilt, solange die App läuft.
        std::mem::forget(beobachter);
    }
}

fn oeffnen(pfad: &Path) -> Retained<AVURLAsset> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&pfad.to_string_lossy()));
    let genau = NSNumber::new_bool(true);
    unsafe {
        let wahl = NSDictionary::<NSString, AnyObject>::from_slices(
            &[AVURLAssetPreferPreciseDurationAndTimingKey],
            &[genau.as_ref()],
        );
        let datei = AVURLAsset::URLAssetWithURL_options(&url, Some(&wahl));
        // Öffnet die Datei im Hintergrund. Ohne das stünde die ganze App, bis ein langsames Laufwerk antwortet.
        datei.loadValuesAsynchronouslyForKeys_completionHandler(&schluessel(), None);
        datei
    }
}

fn schluessel() -> Retained<NSArray<NSString>> {
    NSArray::from_retained_slice(&[NSString::from_str("tracks")])
}

fn laedt_noch(datei: &AVURLAsset) -> bool {
    let frage = NSString::from_str("tracks");
    // SAFETY: Die Methode gehört zu AVAsynchronousKeyValueLoading, das jede Datei kann; der Fehler ist hier egal.
    let stand: AVKeyValueStatus =
        unsafe { msg_send![datei, statusOfValueForKey: &*frage, error: std::ptr::null_mut::<*mut AnyObject>()] };
    stand == AVKeyValueStatus::Loading || stand == AVKeyValueStatus::Unknown
}

/// Die Spuren sind hier schon geladen; der Aufruf wartet also nicht.
#[allow(deprecated)]
fn spur(datei: &AVAsset, art: Option<&AVMediaType>) -> Option<Retained<AVAssetTrack>> {
    unsafe { datei.tracksWithMediaType(art?) }.firstObject()
}

/// Baut aus der Folge, was der Player abspielt. Dabei wird nur verwiesen, nichts kopiert.
fn zusammensetzen(
    folge: &Folge,
    dateien: &HashMap<PathBuf, Retained<AVURLAsset>>,
    mtm: MainThreadMarker,
) -> Result<Retained<AVPlayerItem>, String> {
    let gescheitert = || "Die Vorschau lässt sich nicht zusammensetzen.".to_owned();
    unsafe {
        let film = AVMutableComposition::composition();
        let neue_spur = |art: Option<&AVMediaType>| film.addMutableTrackWithMediaType_preferredTrackID(art?, 0);
        let bild = neue_spur(AVMediaTypeVideo).ok_or_else(gescheitert)?;
        let ton = neue_spur(AVMediaTypeAudio).ok_or_else(gescheitert)?;
        let regler = AVMutableAudioMixInputParameters::audioMixInputParametersWithTrack(Some(&ton));
        let einpassen =
            AVMutableVideoCompositionLayerInstruction::videoCompositionLayerInstructionWithAssetTrack(&bild);
        let mut ab = null();
        let mut gedreht = false;
        for teil in &folge.teile {
            let dauer = cm(teil.dauer);
            let bereich = CMTimeRange::new(cm(teil.von), dauer);
            if let Some(datei) = teil.datei.as_ref().map(|p| &dateien[p]) {
                let quelle = spur(datei, AVMediaTypeVideo)
                    .ok_or_else(|| format!("\"{}\" lässt sich nicht abspielen.", name(teil)))?;
                einsetzen(&bild, &quelle, bereich, ab)?;
                if let Some(quelle) = spur(datei, AVMediaTypeAudio) {
                    einsetzen(&ton, &quelle, bereich, ab)?;
                }
                if let Some(ziel) = folge.einpassen {
                    let lage = eingepasst(quelle.naturalSize(), quelle.preferredTransform(), ziel);
                    einpassen.setTransform_atTime(lage, ab);
                } else if !gedreht {
                    bild.setPreferredTransform(quelle.preferredTransform());
                    gedreht = true;
                }
            }
            regler.setVolume_atTime(teil.lautstaerke, ab);
            ab = ab.add(dauer);
        }
        // Fehlt das letzte Video oder ist sein Ton kürzer, reicht der Film trotzdem bis zum Ende.
        let bis_jetzt = film.duration();
        if bis_jetzt.compare(ab) < 0 {
            bild.insertEmptyTimeRange(CMTimeRange::from_time_to_time(bis_jetzt, ab));
        }
        let mut reglerliste: Vec<Retained<AVAudioMixInputParameters>> = vec![Retained::into_super(regler)];
        for gruppe in nebeneinander(&folge.klaenge) {
            let ton = neue_spur(AVMediaTypeAudio).ok_or_else(gescheitert)?;
            let regler = AVMutableAudioMixInputParameters::audioMixInputParametersWithTrack(Some(&ton));
            for klang in gruppe {
                // Eine Datei ohne Ton bleibt still; der Export sagt, was mit ihr ist.
                let Some(quelle) = spur(&dateien[&klang.datei], AVMediaTypeAudio) else { continue };
                einsetzen(&ton, &quelle, CMTimeRange::new(mikro(klang.von), mikro(klang.dauer)), mikro(klang.ab))?;
                blenden(&regler, klang);
            }
            reglerliste.push(Retained::into_super(regler));
        }
        let posten = AVPlayerItem::playerItemWithAsset(&film, mtm);
        if !folge.klaenge.is_empty() || folge.teile.iter().any(|t| t.lautstaerke != 1.0) {
            let mischung = AVMutableAudioMix::audioMix();
            mischung.setInputParameters(&NSArray::from_retained_slice(&reglerliste));
            posten.setAudioMix(Some(&mischung));
        }
        if let Some((breite, hoehe)) = folge.einpassen {
            let anweisung = AVMutableVideoCompositionInstruction::videoCompositionInstruction();
            anweisung.setTimeRange(CMTimeRange::new(null(), ab));
            let einpassen: Retained<AVVideoCompositionLayerInstruction> = Retained::into_super(einpassen);
            anweisung.setLayerInstructions(&NSArray::from_retained_slice(&[einpassen]));
            let bildfolge = AVMutableVideoComposition::videoComposition();
            bildfolge.setRenderSize(CGSize::new(breite, hoehe));
            bildfolge.setFrameDuration(CMTime::new(1, 60));
            let anweisung: Retained<ProtocolObject<dyn AVVideoCompositionInstructionProtocol>> =
                ProtocolObject::from_retained(anweisung);
            bildfolge.setInstructions(&NSArray::from_retained_slice(&[anweisung]));
            posten.setVideoComposition(Some(&bildfolge));
        }
        Ok(posten)
    }
}

/// Verteilt Stücke auf Spuren, in denen sich keine zwei überlappen.
fn nebeneinander(klaenge: &[Klang]) -> Vec<Vec<&Klang>> {
    let mut geordnet: Vec<&Klang> = klaenge.iter().collect();
    geordnet.sort_by_key(|k| k.ab);
    let mut spuren: Vec<Vec<&Klang>> = Vec::new();
    for klang in geordnet {
        match spuren.iter_mut().find(|s| s.last().is_none_or(|l| l.ab + l.dauer <= klang.ab)) {
            Some(spur) => spur.push(klang),
            None => spuren.push(vec![klang]),
        }
    }
    spuren
}

unsafe fn blenden(regler: &AVMutableAudioMixInputParameters, k: &Klang) {
    let ende = k.ab + k.dauer;
    let rampe = |von: f32, bis: f32, ab: Zeit, dauer: Zeit| {
        let bereich = CMTimeRange::new(mikro(ab), mikro(dauer));
        regler.setVolumeRampFromStartVolume_toEndVolume_timeRange(von, bis, bereich);
    };
    if k.einblenden > Zeit::NULL {
        rampe(0.0, k.lautstaerke, k.ab, k.einblenden);
    } else {
        regler.setVolume_atTime(k.lautstaerke, mikro(k.ab));
    }
    if k.ausblenden > Zeit::NULL {
        rampe(k.lautstaerke, 0.0, ende - k.ausblenden, k.ausblenden);
    }
}

fn name(teil: &Teil) -> String {
    teil.datei.as_ref().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy().into_owned()
}

/// Setzt ein Stück einer Spur an seinen Platz. Beginnt oder endet die Spur mittendrin, bleibt der Rest leer.
unsafe fn einsetzen(
    ziel: &AVMutableCompositionTrack,
    quelle: &AVAssetTrack,
    bereich: CMTimeRange,
    ab: CMTime,
) -> Result<(), String> {
    let vorhanden = bereich.intersection(quelle.timeRange());
    if !vorhanden.duration.flags.contains(CMTimeFlags::Valid) || vorhanden.duration.value <= 0 {
        return Ok(());
    }
    let ab = ab.add(vorhanden.start.subtract(bereich.start));
    ziel.insertTimeRange_ofTrack_atTime_error(vorhanden, quelle, ab).map_err(|f| f.localizedDescription().to_string())
}

/// Dreht ein Bild richtig herum und setzt es ganz sichtbar in die Mitte, wie es auch der Export tut.
fn eingepasst(groesse: CGSize, t: CGAffineTransform, ziel: (f64, f64)) -> CGAffineTransform {
    let ecken = [(0.0, 0.0), (groesse.width, 0.0), (0.0, groesse.height), (groesse.width, groesse.height)];
    let gedreht = ecken.map(|(x, y)| (t.a * x + t.c * y + t.tx, t.b * x + t.d * y + t.ty));
    let kleinste = |f: fn(&(f64, f64)) -> f64| gedreht.iter().map(f).fold(f64::INFINITY, f64::min);
    let groesste = |f: fn(&(f64, f64)) -> f64| gedreht.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    let (links, oben) = (kleinste(|p| p.0), kleinste(|p| p.1));
    let (breite, hoehe) = (groesste(|p| p.0) - links, groesste(|p| p.1) - oben);
    let faktor = (ziel.0 / breite).min(ziel.1 / hoehe);
    CGAffineTransform {
        a: t.a * faktor,
        b: t.b * faktor,
        c: t.c * faktor,
        d: t.d * faktor,
        tx: (t.tx - links) * faktor + (ziel.0 - breite * faktor) / 2.0,
        ty: (t.ty - oben) * faktor + (ziel.1 - hoehe * faktor) / 2.0,
    }
}

/// Was die vordere Bahn gerade spielt, für den Prüfstand.
#[cfg(feature = "pruefstand")]
pub fn pruefen() -> serde_json::Value {
    BUEHNE.with_borrow(|b| {
        let Some(b) = b else { return serde_json::Value::Null };
        let bahn = &b.bahnen[b.vorn];
        let rahmen = b.flaeche.frame();
        unsafe {
            serde_json::json!({
                "zeit": bahn.spieler.currentTime().seconds(),
                "rate": bahn.spieler.rate(),
                "bild": bahn.schicht.isReadyForDisplay(),
                "ruhig": b.ladung.is_none() && b.danach.is_none() && !b.springt,
                "rahmen": [rahmen.origin.x, rahmen.origin.y, rahmen.size.width, rahmen.size.height],
            })
        }
    })
}

/// Schreibt, was gerade zu hören wäre, mit allen Reglern in eine Datei. `fertig` kommt später.
#[cfg(feature = "pruefstand")]
pub fn tonprobe(ziel: &Path, fertig: impl Fn(Option<String>) + 'static) {
    let posten = BUEHNE.with_borrow(|b| b.as_ref().and_then(|b| unsafe { b.bahnen[b.vorn].spieler.currentItem() }));
    let Some(posten) = posten else { return fertig(Some("nichts geladen".into())) };
    unsafe {
        let Some(lauf) =
            AVAssetExportSession::exportSessionWithAsset_presetName(&posten.asset(), AVAssetExportPresetAppleM4A)
        else {
            return fertig(Some("kein Export".into()));
        };
        lauf.setOutputFileType(AVFileTypeAppleM4A);
        lauf.setOutputURL(Some(&NSURL::fileURLWithPath(&NSString::from_str(&ziel.to_string_lossy()))));
        lauf.setAudioMix(posten.audioMix().as_deref());
        let hier = lauf.clone();
        lauf.exportAsynchronouslyWithCompletionHandler(&RcBlock::new(move || {
            fertig(hier.error().map(|f| f.localizedDescription().to_string()));
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anwenden(t: CGAffineTransform, x: f64, y: f64) -> (i64, i64) {
        ((t.a * x + t.c * y + t.tx).round() as i64, (t.b * x + t.d * y + t.ty).round() as i64)
    }

    #[test]
    fn hochformat_steht_mitten_im_querformat() {
        // 1920 x 1080, um 90 Grad gedreht gespeichert, in einem Film mit 1920 x 1080
        let gedreht = CGAffineTransform { a: 0.0, b: 1.0, c: -1.0, d: 0.0, tx: 1080.0, ty: 0.0 };
        let t = eingepasst(CGSize::new(1920.0, 1080.0), gedreht, (1920.0, 1080.0));
        assert_eq!(anwenden(t, 0.0, 1080.0), (656, 0));
        assert_eq!(anwenden(t, 1920.0, 0.0), (1264, 1080));
    }

    #[test]
    fn ueberlappende_stuecke_bekommen_eigene_spuren() {
        let klang = |ab: i64, dauer: i64| Klang {
            datei: "a.wav".into(),
            von: Zeit::NULL,
            dauer: Zeit(dauer),
            ab: Zeit(ab),
            lautstaerke: 1.0,
            einblenden: Zeit::NULL,
            ausblenden: Zeit::NULL,
        };
        let klaenge = [klang(5, 5), klang(0, 5), klang(3, 4), klang(10, 1)];
        let beginne: Vec<Vec<i64>> =
            nebeneinander(&klaenge).iter().map(|s| s.iter().map(|k| k.ab.0).collect()).collect();
        assert_eq!(beginne, [vec![0, 5, 10], vec![3]]);
    }

    #[test]
    fn kleineres_video_wird_auf_die_groesse_des_films_gebracht() {
        let gerade = CGAffineTransform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 };
        let t = eingepasst(CGSize::new(640.0, 480.0), gerade, (1920.0, 1080.0));
        assert_eq!((anwenden(t, 0.0, 0.0), anwenden(t, 640.0, 480.0)), ((240, 0), (1680, 1080)));
    }
}
