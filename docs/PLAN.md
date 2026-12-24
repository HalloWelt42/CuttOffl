# CuttOffl - Plan des Neubaus

Neubau als Mac-App, beschlossen am 24.12.2026 (CUT-1). Seit CUT-3 liegt er auf `main` und löst die
Fassung für den Browser ab. Deren letzter Stand ist der Commit `06a822b`.

## Entscheidungen

| Frage | Wahl |
|---|---|
| Form | Mac-App mit Tauri. Der Kern hängt nicht an Tauri, ein Dienst für den Raspberry Pi bleibt möglich |
| Kern | Rust, ruft `ffmpeg` und `ffprobe` als eigene Programme auf. Kein Python |
| Quellen | Werden nur gelesen. Sie bleiben, wo sie liegen, und werden nicht in eine Bibliothek kopiert |
| Projekt | Eine JSON-Datei mit Formatnummer: Quellen, Clips, Ausgabe. Mehrere Quellen je Projekt |
| Zeit | Ganze Mikrosekunden ab Beginn der Quelle. Ein Clip enthält alle Bilder, die ab `von` und vor `bis` beginnen |
| Schnitt | Immer auf das Bild genau. Die Mitte zwischen zwei Schlüsselbildern des Originals wird kopiert, nur die Ränder werden neu gerechnet |
| Ton | Wird immer neu kodiert, auf das Abtastmuster genau. Kopierte AAC-Blöcke würden den Ton an jedem Schnitt verschieben |
| Zusammenfügen | Eigener MP4-Schreiber. Jedes Stück behält seine Formatbeschreibung, jedes Bild seine Zeit aus der Quelle |
| Ausgabe | MP4 und MOV, H.264 und HEVC, 8 und 10 Bit |
| Kodierer | Videoeinheit des Mac, sonst Software, falls das FFmpeg sie mitbringt |

## Warum ein eigener MP4-Schreiber

Kopierte und neu gerechnete Bilder brauchen verschiedene Angaben zum Entpacken. Das Zusammenfügen von FFmpeg behält nur
die erste. Gemessen am 24.12.2026 mit einem HEVC-Video: Apples Decoder las 50 von 350 Bildern. Mit einer eigenen
Beschreibung je Stück liest er alle.

## Sicherungen beim Rendern

- Nach jedem Stück zählt der Kern die Bilder nach, bei kopierten vergleicht er dazu die Größe jedes Pakets.
- Stimmt etwas nicht, nimmt er den nächstsicheren Weg: Kopieren, Videoeinheit, Software. Nötig ist das wirklich: Bei
  einem 4K-Video verlor die Videoeinheit nach dem Anspringen das erste Bild.
- Alles entsteht in einem Ordner neben dem Ziel. Erst die fertige Datei bekommt ihren Namen, vorhandene Dateien werden
  nie überschrieben, nach Abbruch oder Fehler bleibt nichts liegen.

## Aufbau

| Baustein | Aufgabe |
|---|---|
| `schnittliste` | Projekt des Nutzers und was man damit tun kann |
| `quelle` | Format und Verzeichnis aller Bilder einer Datei, immer aus dem Original |
| `plan` | Was kopiert und was gerechnet wird, und warum; startet kein Programm |
| `rendern`, `ton`, `mp4` | Führen den Plan aus |
| `untertitel`, `einbrennen` | Zeilen in Zeiten des Videos, SRT lesen und schreiben, Text im Bild |
| `tonspur` | Musik mit Platz im Film, Lautstärke und Blenden |
| `sprache` | Zerlegt den Ton für die Spracherkennung und macht aus Wörtern Zeilen; kennt kein Netz |
| `uebernahme` | Liest Projekte der früheren Fassung, ohne an ihnen etwas zu ändern |
| `stufen`, `probe` | Auflösungen, Bildraten und Qualitätsstufen; Größe, Zielgröße und Vergleichsbild aus kurzen Proben |
| `auftrag`, `steuerung` | Warteschlange, Fortschritt, Abbruch |
| `verlauf`, `ansicht` | Widerrufen und Wiederholen; Vorschaubilder, Pegel und Vorschaukopien |

Die App liegt in zwei Teilen darüber:

- **Hülle** (`app/src-tauri`, Rust): Sie hält das offene Projekt und damit die einzige Wahrheit, sichert es laufend und
  führt die Exporte. Die Oberfläche schickt Befehle und bekommt den neuen Stand als Ereignis.
- **Oberfläche** (`oberflaeche`, Svelte): Sie zeichnet, was die Hülle meldet. Die Typen dafür entstehen aus dem
  Rust-Code (`oberflaeche/src/vertrag`, geschrieben von `cargo test`).

**Vorschau:** Der Player des Mac spielt die Originale direkt und liegt hinter der durchsichtigen Oberfläche. Was er nicht
lesen kann, bekommt eine Vorschaukopie im Zwischenspeicher. Exportiert wird immer aus dem Original.

**Verkleinern:** Nach jeder Änderung überschlägt der Kern die Größe nur; dafür genügt je Film eine Messung. Erst wenn der
Nutzer die Vorschau rechnen lässt, entstehen acht kurze Proben aus dem ganzen Film und das Vergleichsbild. Jede Messung
macht den Überschlag genauer. Von jeder Probe zählen die ersten 1,5 Sekunden nicht, so lange läuft der Kodierer an.

Gemessen am 24.12.2026 an vier Videos: Der Überschlag lag meist höchstens 20 % neben den Proben, an den Enden der
Stufenliste bis 60 %. Die Proben trafen die fertige Datei bei zwei Videos auf 7 %, bei einem bewegten Film lagen sie bis
zu 26 % darunter, bei einer Bildschirmaufnahme bis zu 60 % darüber. Eine Zielgröße hängt daran nicht: Der Export misst
die fertige Datei und rechnet das Bild noch einmal, wenn sie zu groß ist. Die vier Videos nutzten ihr Ziel zu 90 bis 99 %.

**Untertitel** hängen am Video, nicht am Film: Wird umgestellt oder gekürzt, wandern sie mit. Im Bild zeichnet sie die
Vorschau mit denselben Maßen und derselben Schrift wie der Export.

**Spracherkennung** läuft über eine Leitstelle im eigenen Netz und nur, wenn eine eingerichtet ist
([`LEITSTELLE.md`](LEITSTELLE.md)).

## Etappen

1. **Kern** (fertig): Schnittliste, Rendern, Aufträge, Messung an Prüfvideos.
2. **Entwürfe der Oberfläche** (fertig).
3. **Mac-App** (fertig): Videos öffnen, schneiden, exportieren. FFmpeg liegt der App bei, gebaut ohne GPL-Teile
   (`tools/ffmpeg_bauen.sh`), denn die Videoeinheit genügt.
4. **Untertitel und Tonspur** (fertig), dazu Spracherkennung und die Übernahme früherer Projekte.

## Bekannte Grenzen des Kerns

- H.264 mit 10 Bit, Halbbilder und Transportströme werden ganz neu gerechnet, ebenso Projekte aus ungleichen Videos.
- Offene Bildgruppen (häufig bei HEVC aus Software) taugen nicht als Schnittstelle, dort wird mehr neu gerechnet.
- Zusatzangaben zu Dolby Vision und HDR10 sind noch nicht geprüft.

## Prüfen

    cargo test --workspace
    CUTTOFFL_WERKZEUGE=<Ordner mit ffmpeg und ffprobe> cargo test -p cuttoffl-kern      dasselbe mit dem beigelegten FFmpeg
    npm --prefix oberflaeche run pruefen && npm --prefix oberflaeche test

    npm --prefix oberflaeche run build
    cargo build -p cuttoffl-app --features pruefstand
    node app/pruefung/pruefen.mjs       schneidet mit Maus und Tastatur und liest Bildnummern vom Schirm und aus Exporten
    node app/pruefung/rundherum.mjs     Lautstärke, Ablegen, Entfernen, Menü, hartes Beenden
    node app/pruefung/spuren.mjs        Untertitel, Musik, Spracherkennung mit einer Attrappe, Übernahme; misst auch den Ton
    node app/pruefung/verkleinern.mjs   Exportfenster: Stufen, Zielgröße, Bildrate, Mono, Vergleichsbild
    node app/pruefung/ansichten.mjs     alle Seiten in allen Größen, hell und dunkel, auf Abgeschnittenes

Die Bedienprüfungen starten die echte App mit einem eigenen Datenordner; Projekte des Nutzers bleiben unberührt.

Die Tests erzeugen Videos, die in jedem Bild ihre Nummer tragen und alle zehn Bilder knacken. Jedes gerenderte Video
wird mit FFmpeg und auf dem Mac zusätzlich mit AVFoundation gelesen; Reihenfolge, Zeit und Ton müssen stimmen. Nötig sind
`ffmpeg` mit libx264 und libx265 sowie die Xcode-Werkzeuge.
