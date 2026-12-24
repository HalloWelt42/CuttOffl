# Lizenzen und Drittsoftware

CuttOffl selbst steht unter der nicht-kommerziellen Lizenz v2.0 (`LicenseRef-CuttOffl-NC-2.0`, siehe `LICENSE`).
Die Bausteine unten behalten ihre eigenen Lizenzen.

## Beiliegende Programme

| Programm | Lizenz | Quelle |
|---|---|---|
| FFmpeg und FFprobe 9.1 | LGPL-2.1-or-later | https://ffmpeg.org |
| dav1d 1.5.5, in FFmpeg eingebaut | BSD-2-Clause | https://code.videolan.org/videolan/dav1d |

Beide sind unverändert und ohne GPL-Teile gebaut. Die App ruft sie als eigene Programme auf. Sie liegen im Paket unter
`Contents/MacOS` und lassen sich dort durch einen eigenen Bau ersetzen. Wie sie entstehen, mit den Adressen und
Prüfsummen der Quelltexte, steht vollständig in `tools/ffmpeg_bauen.sh`.

## App und Kern (Rust)

| Baustein | Lizenz | Quelle |
|---|---|---|
| Tauri mit wry, tao und dem Baustein für Dateifenster | MIT oder Apache-2.0, tao: Apache-2.0 | https://tauri.app |
| objc2, block2, dispatch2 und die Anbindungen an macOS | MIT, zum Teil auch Zlib oder Apache-2.0 | https://github.com/madsmtm/objc2 |
| serde, serde_json, thiserror, tempfile, uuid | MIT oder Apache-2.0 | https://crates.io |
| rusqlite mit SQLite, für Projekte der früheren Fassung | MIT, SQLite: gemeinfrei | https://github.com/rusqlite/rusqlite |
| ureq mit rustls, für die Spracherkennung | MIT oder Apache-2.0, rustls auch ISC | https://github.com/algesten/ureq |
| ts-rs, nur beim Bauen | MIT | https://github.com/Aleph-Alpha/ts-rs |

Mit Tauri kommen weitere Bausteine, alle unter MIT, Apache-2.0, BSD, ISC, Zlib, Unlicense, Unicode-3.0 oder MPL-2.0. Unter
MPL-2.0 stehen `cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext` und `selectors`; sie sind unverändert, ihr
Quelltext liegt auf https://crates.io. Die genauen Fassungen stehen in `Cargo.lock`.

## Oberfläche

| Baustein | Lizenz | Quelle |
|---|---|---|
| Svelte | MIT | https://svelte.dev |
| Tauri-Anbindung für JavaScript | MIT oder Apache-2.0 | https://tauri.app |
| Barlow | OFL-1.1 | https://github.com/jpt/barlow |
| Chakra Petch | OFL-1.1 | https://github.com/cadsondemak/Chakra-Petch |
| Font Awesome Free | Symbole CC BY 4.0, Schrift OFL-1.1, Code MIT | https://fontawesome.com |

## Netz

CuttOffl baut von sich aus keine Verbindung ins Netz auf. Es gibt keine Statistik und kein Konto, Schriften und Symbole
liegen bei. Einzige Ausnahme ist die Spracherkennung: Wer sie einrichtet, schickt den Ton eines Videos auf Tastendruck an
die eigene Leitstelle (`docs/LEITSTELLE.md`).
