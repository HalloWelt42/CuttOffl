#!/usr/bin/env bash
# Zentrale Fassung von CuttOffl hochzählen und prüfen; Einzelheiten und Befehle stehen in tools/version.py.
#   bash tools/version.sh [patch|minor|major|id|pruefen|auto]
exec python3 "$(cd "$(dirname "$0")" && pwd)/version.py" "$@"
