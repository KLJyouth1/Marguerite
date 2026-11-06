#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"
if [[ -x "$ROOT/.venv/bin/python" ]]; then PY="$ROOT/.venv/bin/python"; else PY="$ROOT/.venv/Scripts/python.exe"; fi
STAMP="$(date +%Y%m%d-%H%M%S)"
WORK="$ROOT/backups/.snapshot-$STAMP-$$"
ARCHIVE="$ROOT/backups/marguerite-site-$STAMP.tar.gz"
mkdir -p "$WORK"
"$PY" -c 'import sqlite3; from app.db import sqlite_path; from app.envfile import read_env; src=sqlite3.connect(sqlite_path(read_env().get("DATABASE_URL", "sqlite:///data/site.db"))); dst=sqlite3.connect("'"$WORK"'/site.db"); src.backup(dst); dst.close(); src.close()'
if [[ -d "$ROOT/uploads" ]]; then cp -a "$ROOT/uploads" "$WORK/uploads"; fi
if [[ -d "$ROOT/data" ]]; then cp -a "$ROOT/data" "$WORK/data-json"; fi
tar -czf "$ARCHIVE" -C "$WORK" .
rm -rf "$WORK"
find "$ROOT/backups" -maxdepth 1 -type f -name 'marguerite-site-*.tar.gz' -printf '%T@ %p\n' | sort -nr | tail -n +8 | cut -d' ' -f2- | while IFS= read -r old; do rm -f -- "$old"; done
echo "backup_created=$ARCHIVE retained_max=7"
