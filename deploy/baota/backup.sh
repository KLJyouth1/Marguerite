#!/usr/bin/env bash
set -euo pipefail
umask 077
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"
if [[ -x "$ROOT/.venv/bin/python" ]]; then PY="$ROOT/.venv/bin/python"; else PY="$ROOT/.venv/Scripts/python.exe"; fi
STAMP="$(date +%Y%m%d-%H%M%S)"
WORK="$ROOT/backups/.snapshot-$STAMP-$$"
ARCHIVE="$ROOT/backups/marguerite-site-$STAMP.tar.gz"
mkdir -p "$WORK"
# 任何一步失败都要清掉半成品快照目录，否则 backups/ 会堆满残缺目录。
trap 'rm -rf "$WORK"' EXIT
# 快照名跟随方言：SQLite 是库文件，MySQL 是 mysqldump 的 SQL 文本。
DB_NAME="site.db"
if [[ -f "$ROOT/.env" ]] && grep -qE '^[[:space:]]*DATABASE_URL[[:space:]]*=[[:space:]]*mysql' "$ROOT/.env"; then
  DB_NAME="site.sql"
fi
"$PY" "$ROOT/scripts/backup_db.py" "backups/.snapshot-$STAMP-$$/$DB_NAME"
if [[ -d "$ROOT/uploads" ]]; then cp -a "$ROOT/uploads" "$WORK/uploads"; fi
if [[ -d "$ROOT/data" ]]; then cp -a "$ROOT/data" "$WORK/data-json"; fi
# .env 含 ADMIN_TOKEN / PRIVACY_SALT / Ed25519 私钥：必须备份，且不得打印内容
if [[ -f "$ROOT/.env" ]]; then
  cp "$ROOT/.env" "$WORK/.env"
  chmod 600 "$WORK/.env" 2>/dev/null || true
fi
tar -czf "$ARCHIVE" -C "$WORK" .
find "$ROOT/backups" -maxdepth 1 -type f -name 'marguerite-site-*.tar.gz' -printf '%T@ %p\n' | sort -nr | tail -n +8 | cut -d' ' -f2- | while IFS= read -r old; do rm -f -- "$old"; done
echo "backup_created=$ARCHIVE retained_max=7 includes=$DB_NAME,uploads,data-json,.env"
