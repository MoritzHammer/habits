#!/usr/bin/env bash
# Wiederherstellungsprobe: prüft eine Sicherung, ohne die laufende App anzufassen.
# Aufruf: restore-check.sh /srv/backups/habits/habits-2026-12-20_030000.sqlite
set -euo pipefail
FILE="${1:?Pfad zur Sicherung angeben}"
DIR="$(cd "$(dirname "$FILE")" && pwd)"
NAME="$(basename "$FILE")"
docker run --rm -v "$DIR":/b:ro alpine:3 sh -c '
  set -e
  apk add --no-cache sqlite >/dev/null
  echo "integrity_check: $(sqlite3 "file:/b/'"$NAME"'?mode=ro" "PRAGMA integrity_check;")"
  echo "Nutzer:  $(sqlite3 "file:/b/'"$NAME"'?mode=ro" "SELECT COUNT(*) FROM users;")"
  echo "Habits:  $(sqlite3 "file:/b/'"$NAME"'?mode=ro" "SELECT COUNT(*) FROM habits;")"
  echo "Eintraege: $(sqlite3 "file:/b/'"$NAME"'?mode=ro" "SELECT COUNT(*) FROM checks;")"
  echo "Neuester Eintrag: $(sqlite3 "file:/b/'"$NAME"'?mode=ro" "SELECT MAX(day) FROM checks;")"
'
