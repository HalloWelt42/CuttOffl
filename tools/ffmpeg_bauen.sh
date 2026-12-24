#!/usr/bin/env bash
# Baut das FFmpeg, das der App beiliegt: ohne GPL-Teile, ohne fremde Bibliotheken zur Laufzeit, nur für Apple Silicon.
# Gerechnet wird mit der Videoeinheit des Mac; dav1d kommt fest hinein, damit AV1 auf jedem Mac lesbar ist.
#   bash tools/ffmpeg_bauen.sh
# Lädt die Quelltexte einmal nach target/ffmpeg und prüft sie gegen die Prüfsummen hier. Nötig sind die Xcode-Werkzeuge,
# meson, ninja und pkg-config.
set -euo pipefail
wurzel="$(cd "$(dirname "$0")/.." && pwd)"
bau="$wurzel/target/ffmpeg"
ziel="$wurzel/app/src-tauri/binaries"
export MACOSX_DEPLOYMENT_TARGET=13.3

FFMPEG=ffmpeg-9.1
FFMPEG_SUMME=1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433
DAV1D=dav1d-1.5.5
DAV1D_SUMME=ca96b1d0ba3f01f55de7231d775892b64994ba061aaeeaaa4f662a390b3abf9e

mkdir -p "$bau/quellen" "$ziel"

holen() { # Adresse, Datei, Prüfsumme
  local datei="$bau/quellen/$2"
  [ -f "$datei" ] || { curl -fL --retry 3 -o "$datei.teil" "$1" && mv "$datei.teil" "$datei"; }
  if ! echo "$3  $datei" | shasum -a 256 -c - >/dev/null; then
    echo "Die Prüfsumme von $2 stimmt nicht. Die Datei liegt in $bau/quellen." >&2
    exit 1
  fi
}
holen "https://ffmpeg.org/releases/$FFMPEG.tar.xz" "$FFMPEG.tar.xz" "$FFMPEG_SUMME"
holen "https://downloads.videolan.org/pub/videolan/dav1d/${DAV1D#dav1d-}/$DAV1D.tar.xz" "$DAV1D.tar.xz" "$DAV1D_SUMME"

# Der Bau beginnt immer frisch, dann hängt nichts von einem früheren Lauf ab
arbeit="$bau/arbeit" fertig="$bau/fertig"
rm -rf "$arbeit" "$fertig"
mkdir -p "$arbeit"
tar -xf "$bau/quellen/$DAV1D.tar.xz" -C "$arbeit"
tar -xf "$bau/quellen/$FFMPEG.tar.xz" -C "$arbeit"

meson setup "$arbeit/dav1d-bau" "$arbeit/$DAV1D" --prefix "$fertig" --libdir lib --buildtype release \
  --default-library static -Denable_tools=false -Denable_tests=false >"$bau/dav1d.txt"
ninja -C "$arbeit/dav1d-bau" install >>"$bau/dav1d.txt"

# Nur das eigene dav1d ist sichtbar: Aus Homebrew darf nichts hineingeraten, das auf anderen Macs fehlt
cd "$arbeit/$FFMPEG"
PKG_CONFIG_LIBDIR="$fertig/lib/pkgconfig" ./configure --arch=arm64 --cc=clang \
  --disable-autodetect --disable-network --disable-doc --disable-ffplay --disable-debug --disable-shared \
  --enable-static --enable-videotoolbox --enable-audiotoolbox --enable-zlib --enable-libdav1d \
  --extra-ldflags="-Wl,-dead_strip" >"$bau/ffmpeg.txt"
make -j"$(sysctl -n hw.ncpu)" >>"$bau/ffmpeg.txt" 2>&1

for name in ffmpeg ffprobe; do
  programm="$arbeit/$FFMPEG/$name"
  if otool -L "$programm" | tail -n +2 | grep -vE '^\s+(/usr/lib/|/System/)'; then
    echo "$name braucht eine Bibliothek, die auf anderen Macs fehlt." >&2
    exit 1
  fi
  if "$programm" -hide_banner -L | grep -q "GNU General Public"; then
    echo "$name enthält GPL-Teile." >&2
    exit 1
  fi
  if grep -qF "$HOME" "$programm"; then
    echo "$name verrät den Ordner, in dem es gebaut wurde." >&2
    exit 1
  fi
  cp "$programm" "$ziel/$name-aarch64-apple-darwin"
done
cd "$wurzel"
rm -rf "$arbeit"
ls -lh "$ziel"
