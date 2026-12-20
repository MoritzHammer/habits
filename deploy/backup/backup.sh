#!/usr/bin/env bash
# Sichert Datenbank und Schlüssel von Habits. Aufruf per Cron, siehe SETUP.md Abschnitt 20.
# Nutzt einen kurzlebigen Container mit sqlite3, damit das Habits-Image unverändert bleibt.
set -euo pipefail

VOLUME="${HABITS_VOLUME:-habits_data}"        # Name des Docker-Volumes
TARGET="${BACKUP_DIR:-/srv/backups/habits}"   # Zielordner auf dem Host
KEEP_DAYS="${KEEP_DAYS:-30}"                  # Ältere Sicherungen werden gelöscht
STAMP="$(date +%Y-%m-%d_%H%M%S)"

umask 077
mkdir -p "$TARGET"

# .backup ist auch bei laufender App konsistent (WAL). Eine reine Dateikopie wäre es nicht.
docker run --rm -v "$VOLUME":/data:ro -v "$TARGET":/out alpine:3 sh -c '
  set -e
  apk add --no-cache sqlite >/dev/null
  sqlite3 "file:/data/habits.sqlite?mode=ro" ".backup /out/habits-'"$STAMP"'.sqlite"
  sqlite3 /out/habits-'"$STAMP"'.sqlite "PRAGMA integrity_check;" | grep -qx ok
  # Schlüssel (nur vorhanden, wenn nicht per SECRET_KEY gesetzt). Getrennt vom Datenbank-Backup aufbewahren.
  for k in secret.key ntfy.key; do [ -f /data/$k ] && cp /data/$k /out/$k-'"$STAMP"'; done
  true
'

find "$TARGET" -type f -mtime +"$KEEP_DAYS" -delete
echo "Gesichert nach $TARGET (habits-$STAMP.sqlite)"
