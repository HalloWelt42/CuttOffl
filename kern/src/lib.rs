//! Kern von CuttOffl: alles, was mit Schnitt und Video zu tun hat, ohne Oberfläche und ohne Netz.
//!
//! - [`zeit`]: Zeitpunkte in Mikrosekunden, ab Beginn der Quelle
//! - [`schnittliste`]: das Projekt des Nutzers: Quellen, Clips, Ausgabe, und was man damit tun kann
//! - [`untertitel`]: Zeilen je Video, ihr Platz im Film, SRT lesen und schreiben
//! - [`tonspur`]: Musik und anderer Ton unter dem Film
//! - [`quelle`]: was in einer Videodatei steckt, samt Verzeichnis aller Bilder
//! - [`plan`]: rechnet aus Schnittliste und Quellen aus, welche Bilder kopiert und welche neu gerechnet werden
//! - [`uebernahme`]: Projekte der früheren Fassung lesen, die im Browser lief
//! - [`verlauf`]: das Projekt samt Rückgängig und Wiederholen
//! - [`ansicht`]: Vorschaubilder, Tonpegel und Vorschaukopien; was die Oberfläche von einer Quelle zeigt
//! - [`sprache`]: Gesprochenes in Untertitel verwandeln; wer zuhört, bestimmt der Aufrufer
//! - [`rendern`]: führt den Plan aus
//! - [`stufen`]: welche Auflösungen, Bildraten und fertigen Stufen zu einem Video passen
//! - [`probe`]: Größe schätzen, Zielgröße treffen und vorab zeigen, wie der Export aussieht
//! - [`einbrennen`]: Untertitel fest im Bild
//! - `auswahl`: welche Bilder bei kleinerer Bildrate bleiben
//! - `ton`: eine Tonspur über alle Clips, auf das Abtastmuster genau so lang wie das Bild
//! - `kodierer`: welche Kodierer das beiliegende FFmpeg hat und wie Qualität bei ihnen heißt
//! - `mp4`: Stücke lesen und zu einer Datei verbinden, ohne ein Bild anzufassen
//! - [`programm`]: FFmpeg und ffprobe mit Fortschritt und Abbruch ausführen
//! - [`steuerung`]: Abbruch und Fortschritt langer Arbeiten
//! - [`auftrag`]: Warteschlange für lange Arbeiten
//! - [`fehler`]: Meldungen im Klartext

pub mod ansicht;
pub mod auftrag;
mod auswahl;
pub mod einbrennen;
pub mod fehler;
mod kodierer;
mod mp4;
pub mod plan;
pub mod probe;
pub mod programm;
pub mod quelle;
pub mod rendern;
pub mod schnittliste;
pub mod sprache;
pub mod steuerung;
pub mod stufen;
mod ton;
pub mod tonspur;
pub mod uebernahme;
pub mod untertitel;
pub mod verlauf;
pub mod zeit;
