#!/usr/bin/env bash
# Baut die Mac-App, signiert sie und legt sie als CuttOffl.app in den Ordner Programme; eine schon installierte ersetzt
# sie. Projekte und Einstellungen liegen woanders und bleiben.
#   bash tools/installieren.sh              bauen und installieren
#   bash tools/installieren.sh --nur-bauen  bauen und signieren, ohne zu installieren
# CUTTOFFL_SIGNATUR nennt die Identität im Schlüsselbund ("-": ohne). Mit derselben bleiben Freigaben des Systems, etwa
# für den Schreibtisch, über neue Versionen hinweg bestehen.
set -euo pipefail
wurzel="$(cd "$(dirname "$0")/.." && pwd)"
signatur="${CUTTOFFL_SIGNATUR:-Lichtspiel Dev}"
kennung="io.github.hallowelt42.cuttoffl"
gebaut="${CARGO_TARGET_DIR:-$wurzel/target}/release/bundle/macos/CuttOffl.app"
ziel="/Applications/CuttOffl.app"

if [ "$signatur" != "-" ] && ! security find-identity -v -p codesigning | grep -qF "\"$signatur\""; then
  echo "Im Schlüsselbund fehlt die Identität \"$signatur\". CUTTOFFL_SIGNATUR=- baut ohne sie." >&2
  exit 1
fi
[ -x "$wurzel/app/src-tauri/binaries/ffmpeg-aarch64-apple-darwin" ] || bash "$wurzel/tools/ffmpeg_bauen.sh"
# Meldungen des Programms sollen nicht verraten, in welchem Ordner es gebaut wurde
export RUSTFLAGS="--remap-path-prefix=$wurzel=cuttoffl --remap-path-prefix=$HOME=heim -Clink-arg=-Wl,-S"
(cd "$wurzel/app/src-tauri" && APPLE_SIGNING_IDENTITY="$signatur" ../../oberflaeche/node_modules/.bin/tauri build \
  --bundles app --config tauri.verpacken.json)
codesign --verify --deep --strict "$gebaut"
if grep -rqF "$HOME" "$gebaut"; then
  echo "Im Paket steht noch der Ordner, in dem es gebaut wurde." >&2
  exit 1
fi
version="$(plutil -extract CFBundleShortVersionString raw "$gebaut/Contents/Info.plist")"
echo "Gebaut: $gebaut (v$version)"
[ "${1:-}" = "--nur-bauen" ] && exit 0

laeuft() { pgrep -qf "^$ziel/Contents/MacOS/cuttoffl-app"; }
if laeuft; then
  # Auf dem üblichen Weg: CuttOffl fragt selbst, wenn noch ein Export läuft
  osascript -e "tell application id \"$kennung\" to quit" >/dev/null 2>&1 || true
  for _ in $(seq 1 60); do laeuft || break; sleep 0.5; done
  if laeuft; then
    echo "CuttOffl läuft noch und bleibt, wie es ist. Beenden und noch einmal versuchen." >&2
    exit 1
  fi
fi

# Erst daneben ablegen, dann tauschen: Bricht etwas ab, bleibt die alte Version heil
neu="$ziel.neu" alt="$ziel.alt"
rm -rf "$neu" "$alt"
ditto "$gebaut" "$neu"
if [ -d "$ziel" ]; then mv "$ziel" "$alt"; fi
mv "$neu" "$ziel"
rm -rf "$alt"
# Finder, Dock und Links kennen sie damit gleich, und nur sie: Das Paket im Bauordner stünde sonst doppelt da
anmeldung=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
"$anmeldung" -f "$ziel"
"$anmeldung" -u "$gebaut" >/dev/null 2>&1 || true
echo "Installiert: $ziel (v$version)"
