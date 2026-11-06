#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"
PYTHON_BIN="${PYTHON:-}"
if [[ -z "$PYTHON_BIN" ]]; then
  for candidate in python3.11 python3 python; do
    if command -v "$candidate" >/dev/null 2>&1; then PYTHON_BIN="$candidate"; break; fi
  done
fi
if [[ -z "$PYTHON_BIN" ]]; then echo "[FAIL] 未找到 Python 3.11+" >&2; exit 2; fi
"$PYTHON_BIN" -c 'import sys; assert sys.version_info >= (3, 11), "需要 Python 3.11+"; print(sys.version)'
if [[ ! -x "$ROOT/.venv/bin/python" && ! -x "$ROOT/.venv/Scripts/python.exe" ]]; then
  "$PYTHON_BIN" -m venv "$ROOT/.venv"
fi
if [[ -x "$ROOT/.venv/bin/python" ]]; then VENV_PY="$ROOT/.venv/bin/python"; else VENV_PY="$ROOT/.venv/Scripts/python.exe"; fi
"$VENV_PY" -m pip install --no-index --find-links "$ROOT/wheels" -r "$ROOT/requirements.txt"
if [[ ! -f "$ROOT/.env" ]]; then cp "$ROOT/.env.example" "$ROOT/.env"; fi
"$VENV_PY" "$ROOT/scripts/bootstrap_auth.py" --token-only
"$VENV_PY" "$ROOT/scripts/migrate.py" --export
"$VENV_PY" "$ROOT/scripts/render_nginx.py"
mkdir -p "$ROOT/logs" "$ROOT/backups" "$ROOT/uploads" "$ROOT/data"
chmod 600 "$ROOT/.env" 2>/dev/null || true
chmod +x "$ROOT"/*.sh 2>/dev/null || true
printf '\n[PASS] 离线依赖与数据库已初始化。\n'
printf '下一步：先运行 bash start.sh；首次启动会只打印一次后台管理员口令。\n'
printf '随后运行 bash smoke.sh；生产域名与 COOKIE_SECURE=true 写入 .env。\n'
