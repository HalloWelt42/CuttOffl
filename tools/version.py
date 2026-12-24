#!/usr/bin/env python3
"""Zentrale Fassung von CuttOffl: zählt hoch, zieht die Spiegel mit und prüft sie.

Die einzige Wahrheit ist version.json im Wurzelordner:

    { "version": "0.1.0", "id": "a1b2c3", "voll": "v0.1.0-a1b2c3" }

Spiegel (werden nie von Hand geändert): die Fassung des Arbeitsbereichs in Cargo.toml und die Einträge der eigenen
Pakete in Cargo.lock. Ein Haken prüft vor jedem Commit, dass alles übereinstimmt.

Aufruf wie in den anderen Projekten über tools/version.sh:

    bash tools/version.sh                 zeigt die Fassung und ob die Spiegel stimmen
    bash tools/version.sh patch           Fehlerbehebung, kleine Änderung: 0.5.4 wird 0.5.5
    bash tools/version.sh minor           neue Funktion: 0.5.4 wird 0.6.0
    bash tools/version.sh major           1.0.0
    bash tools/version.sh id              nur eine neue Kennung
    bash tools/version.sh pruefen         Ende mit Fehler, wenn ein Spiegel abweicht
    bash tools/version.sh auto            ruft der Git-Hook vor jedem Commit (tools/git-hooks/pre-commit)

Regel: jeder Commit trägt eine höhere Fassung als sein Vorgänger. Wer vor dem Commit selbst hochzählt (minor für eine
neue Funktion), bekommt vom Hook nur eine neue Kennung; sonst zählt der Hook die letzte Stelle hoch.
"""

from __future__ import annotations

import json
import re
import secrets
import subprocess
import sys
from pathlib import Path

WURZEL = Path(__file__).resolve().parents[1]
QUELLE = WURZEL / "version.json"
CARGO = WURZEL / "Cargo.toml"
SPERRE = WURZEL / "Cargo.lock"
PAKETE = ("cuttoffl-kern", "cuttoffl-app")

Fassung = tuple[int, int, int]


def zerlegen(text: str) -> Fassung:
    treffer = re.fullmatch(r"(\d+)\.(\d+)\.(\d+)", text.strip())
    if not treffer:
        sys.exit(f"Keine Fassung der Form 1.2.3: {text!r}")
    return int(treffer[1]), int(treffer[2]), int(treffer[3])


def als_text(fassung: Fassung) -> str:
    return ".".join(str(teil) for teil in fassung)


def lesen() -> dict:
    return json.loads(QUELLE.read_text(encoding="utf-8"))


def schreiben(fassung: Fassung) -> dict:
    """Schreibt die Quelle mit neuer Kennung und zieht alle Spiegel mit."""
    kennung = secrets.token_hex(3)
    text = als_text(fassung)
    stand = {"version": text, "id": kennung, "voll": f"v{text}-{kennung}"}
    QUELLE.write_text(json.dumps(stand, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    spiegel_setzen(text)
    return stand


def cargo_fassung(inhalt: str) -> re.Match[str]:
    treffer = re.search(r'(\[workspace\.package\]\nversion = ")([^"]+)(")', inhalt)
    if not treffer:
        sys.exit("Cargo.toml: [workspace.package] mit version als erster Zeile nicht gefunden")
    return treffer


def sperre_muster(paket: str) -> re.Pattern[str]:
    return re.compile(rf'(name = "{re.escape(paket)}"\nversion = ")([^"]+)(")')


def spiegel_setzen(text: str) -> None:
    inhalt = CARGO.read_text(encoding="utf-8")
    treffer = cargo_fassung(inhalt)
    CARGO.write_text(inhalt[: treffer.start(2)] + text + inhalt[treffer.end(2) :], encoding="utf-8")
    sperre = SPERRE.read_text(encoding="utf-8")
    for paket in PAKETE:
        sperre, anzahl = sperre_muster(paket).subn(rf"\g<1>{text}\g<3>", sperre)
        if anzahl != 1:
            sys.exit(f"Cargo.lock: Paket {paket} nicht genau einmal gefunden")
    SPERRE.write_text(sperre, encoding="utf-8")


def abweichungen() -> list[str]:
    stand = lesen()
    text = stand.get("version", "")
    zerlegen(text)
    fehler = []
    if stand.get("voll") != f"v{text}-{stand.get('id')}":
        fehler.append(f"version.json: voll ({stand.get('voll')}) passt nicht zu version und id")
    cargo = cargo_fassung(CARGO.read_text(encoding="utf-8"))[2]
    if cargo != text:
        fehler.append(f"Cargo.toml nennt {cargo}, version.json {text}")
    sperre = SPERRE.read_text(encoding="utf-8")
    for paket in PAKETE:
        treffer = sperre_muster(paket).search(sperre)
        if not treffer or treffer[2] != text:
            fehler.append(f"Cargo.lock nennt für {paket} {treffer[2] if treffer else 'nichts'}, version.json {text}")
    return fehler


def git(*teile: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(["git", "-C", str(WURZEL), *teile], capture_output=True, text=True)


def fassung_im_letzten_commit() -> Fassung | None:
    ergebnis = git("show", "HEAD:version.json")
    if ergebnis.returncode != 0:
        return None
    return zerlegen(json.loads(ergebnis.stdout)["version"])


def vor_dem_commit() -> None:
    """Sorgt dafür, dass der Commit eine höhere Fassung trägt als sein Vorgänger, und nimmt die Dateien mit auf."""
    if not git("diff", "--cached", "--name-only").stdout.strip():
        return  # nichts vorgemerkt: Git lehnt den Commit selbst ab
    jetzt = zerlegen(lesen()["version"])
    vorher = fassung_im_letzten_commit()
    if vorher is not None and jetzt < vorher:
        sys.exit(f"Fassung {als_text(jetzt)} liegt unter der des letzten Commits ({als_text(vorher)}). Bitte berichtigen.")
    # Schon von Hand hochgezählt (etwa minor für eine neue Funktion): nur neue Kennung. Sonst die letzte Stelle.
    neu = jetzt if vorher is None or jetzt > vorher else (jetzt[0], jetzt[1], jetzt[2] + 1)
    stand = schreiben(neu)
    fehler = abweichungen()
    if fehler:
        sys.exit("Fassung nicht einheitlich:\n  " + "\n  ".join(fehler))
    git("add", str(QUELLE), str(CARGO), str(SPERRE))
    print(f"Fassung {stand['voll']}")


def main() -> None:
    befehl = sys.argv[1] if len(sys.argv) > 1 else "zeigen"
    if befehl in ("patch", "minor", "major", "id"):
        a, b, c = zerlegen(lesen()["version"])
        neu = {"patch": (a, b, c + 1), "minor": (a, b + 1, 0), "major": (a + 1, 0, 0), "id": (a, b, c)}[befehl]
        print(schreiben(neu)["voll"])
    elif befehl == "auto":
        vor_dem_commit()
    elif befehl in ("zeigen", "pruefen"):
        fehler = abweichungen()
        print(lesen().get("voll") or lesen()["version"])
        for zeile in fehler:
            print(f"  Abweichung: {zeile}")
        if fehler and befehl == "pruefen":
            sys.exit(1)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
