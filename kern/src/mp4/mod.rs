//! Fertige Stücke zu einer MP4- oder MOV-Datei verbinden, ohne ein Bild anzufassen.
//!
//! Warum selbst: Kopierte und neu gerechnete Bilder stammen von verschiedenen Kodierern und brauchen verschiedene
//! Angaben zum Entpacken. Das Dateiformat sieht dafür je Stück eine eigene Formatbeschreibung vor. Das Zusammenfügen
//! von FFmpeg schreibt nur die erste; HEVC-Dateien sind danach auf Apple-Geräten ab dem zweiten Stück unlesbar
//! (gemessen am 24.12.2026: 50 von 350 Bildern). Nebenbei bekommt so jedes Bild genau die Zeit aus der Quelle.

mod kasten;
mod lesen;
mod schreiben;

pub(crate) use lesen::{lesen, Spur};
pub(crate) use schreiben::{groesse, schreiben, Bildspur, Bildstueck, Film, Tonspur};
