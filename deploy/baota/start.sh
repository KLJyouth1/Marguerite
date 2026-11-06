#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"
if [[ -x "$ROOT/.venv/bin/python" ]]; then PY="$ROOT/.venv/bin/python"; else PY="$ROOT/.venv/Scripts/python.exe"; fi
if [[ ! -x "$PY" ]]; then echo "[FAIL] 虚拟环境不存在，请先运行 install.sh" >&2; exit 2; fi
mkdir -p "$ROOT/logs"
if [[ -f "$ROOT/server.pid" ]]; then
  OLD_PID="$(cat "$ROOT/server.pid")"
  if kill -0 "$OLD_PID" 2>/dev/null; then echo "server_already_running pid=$OLD_PID"; exit 0; fi
  rm -f "$ROOT/server.pid"
fi
"$PY" "$ROOT/scripts/bootstrap_auth.py"
"$PY" "$ROOT/scripts/render_nginx.py"
HOST_VALUE="$("$PY" -c 'from app.envfile import read_env; print(read_env().get("HOST", "127.0.0.1"))')"
PORT_VALUE="$("$PY" -c 'from app.envfile import read_env; print(read_env().get("PORT", "18800"))')"
if [[ "$(uname -s)" == MINGW* || "$(uname -s)" == MSYS* || "$(uname -s)" == CYGWIN* ]]; then
  PID="$("$PY" "$ROOT/scripts/spawn_server.py" "$HOST_VALUE" "$PORT_VALUE")"
else
  nohup "$PY" -m uvicorn app.main:app --host "$HOST_VALUE" --port "$PORT_VALUE" >> "$ROOT/logs/server.log" 2>&1 &
  PID=$!
fi
echo "$PID" > "$ROOT/server.pid"
for attempt in $(seq 1 30); do
  if curl -fsS "http://127.0.0.1:${PORT_VALUE}/api/health" >/dev/null 2>&1; then
    echo "server_started pid=$PID url=http://${HOST_VALUE}:${PORT_VALUE}"
    exit 0
  fi
  if [[ "$(uname -s)" != MINGW* && "$(uname -s)" != MSYS* && "$(uname -s)" != CYGWIN* ]] && ! kill -0 "$PID" 2>/dev/null; then break; fi
  sleep 1
done
echo "[FAIL] 服务未就绪，查看 logs/server.log" >&2
exit 1
