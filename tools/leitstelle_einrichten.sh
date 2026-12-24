#!/usr/bin/env bash
# Richtet in CuttOffl die Spracherkennung über eine Leitstelle ein (docs/LEITSTELLE.md). Danach CuttOffl neu starten.
#   bash tools/leitstelle_einrichten.sh <Adresse> <Schlüsseldatei> [Kennung des Modells]
# Ohne Modell nimmt sie das erste, das zuhören kann. Den Schlüssel liest nur dieses Skript; er steht in keiner Ausgabe.
set -euo pipefail
[ $# -ge 2 ] || { sed -n '2,4p' "$0" >&2; exit 2; }
adresse="${1%/}" quelle="$2" modell="${3:-}"
case "$adresse" in https://*) ;; *) echo "Die Adresse muss mit https:// beginnen." >&2; exit 2 ;; esac
if [ -n "${CUTTOFFL_DATEN:-}" ]; then
  ordner="$CUTTOFFL_DATEN/daten"
else
  ordner="$HOME/Library/Application Support/io.github.hallowelt42.cuttoffl"
fi

# Über die Standardeingabe, damit der Schlüssel nicht in der Prozessliste steht
antwort="$(printf 'header = "Authorization: Bearer %s"\n' "$(tr -d '[:space:]' <"$quelle")" |
  curl --silent --show-error --fail --max-time 20 --config - "$adresse/v1/dienste")"
modell="$(printf '%s' "$antwort" | python3 -c '
import json, sys
hoeren = [d for d in json.load(sys.stdin)["data"] if "hoeren" in d.get("faehigkeiten", []) and d.get("aufruf_erlaubt")]
gewuenscht = sys.argv[1]
passend = [d for d in hoeren if not gewuenscht or d["kennung"] == gewuenscht]
if not passend:
    sys.exit("Dieser Zugang erlaubt: " + (", ".join(d["kennung"] for d in hoeren) or "keine Spracherkennung"))
print(passend[0]["kennung"])
' "$modell")"

mkdir -p "$ordner"
(umask 077 && tr -d '[:space:]' <"$quelle" >"$ordner/leitstelle.schluessel")
chmod 600 "$ordner/leitstelle.schluessel"
python3 -c 'import json, sys; print(json.dumps({"adresse": sys.argv[1], "modell": sys.argv[2]}, indent=2))' \
  "$adresse" "$modell" >"$ordner/leitstelle.json"
echo "Eingerichtet: $adresse mit $modell. CuttOffl neu starten."
