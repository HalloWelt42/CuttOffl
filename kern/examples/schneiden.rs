//! Schneidet auf der Kommandozeile, zum Ausprobieren des Kerns:
//!
//!     cargo run --release --example schneiden -- ziel.mp4 quelle.mov 12.5 20 quelle.mov 31 40.2

use cuttoffl_kern::plan::planen;
use cuttoffl_kern::programm::Werkzeuge;
use cuttoffl_kern::rendern::{quellen_lesen, rendern};
use cuttoffl_kern::schnittliste::Projekt;
use cuttoffl_kern::steuerung::Steuerung;
use cuttoffl_kern::zeit::Zeit;
use std::error::Error;
use std::path::Path;
use std::time::Instant;

fn main() -> Result<(), Box<dyn Error>> {
    let angaben: Vec<String> = std::env::args().skip(1).collect();
    let Some((ziel, clips)) = angaben.split_first().filter(|(_, c)| !c.is_empty() && c.len() % 3 == 0) else {
        return Err("Aufruf: schneiden ZIEL QUELLE VON BIS [QUELLE VON BIS ...], Zeiten in Sekunden".into());
    };
    let mut projekt = Projekt::default();
    for clip in clips.chunks(3) {
        let quelle = projekt.quelle_aufnehmen(&clip[0]);
        projekt.anhaengen(quelle, Zeit::aus_sekunden(clip[1].parse()?), Zeit::aus_sekunden(clip[2].parse()?))?;
    }
    let (werkzeuge, steuerung) = (Werkzeuge::installierte(), Steuerung::default());
    let beginn = Instant::now();
    let quellen = quellen_lesen(&werkzeuge, &projekt, &steuerung)?;
    let gelesen = beginn.elapsed();
    let plan = planen(&projekt, &quellen)?;
    rendern(&werkzeuge, &projekt, &quellen, Path::new(ziel), &|_| Ok(Vec::new()), &steuerung)?;
    println!("{} Bilder, davon {} kopiert", plan.bilder(), plan.kopierte_bilder());
    println!("{:.2} s lesen, {:.2} s rendern", gelesen.as_secs_f64(), (beginn.elapsed() - gelesen).as_secs_f64());
    plan.grund.iter().chain(&plan.hinweise).for_each(|text| println!("{text}"));
    Ok(())
}
