#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PID_FILE="$ROOT/server.pid"
if [[ ! -f "$PID_FILE" ]]; then echo "server_not_running pid_file=absent"; exit 0; fi
PID="$(cat "$PID_FILE")"
if [[ "$(uname -s)" == MINGW* || "$(uname -s)" == MSYS* || "$(uname -s)" == CYGWIN* ]]; then
  if [[ -x "$ROOT/.venv/bin/python" ]]; then PY="$ROOT/.venv/bin/python"; else PY="$ROOT/.venv/Scripts/python.exe"; fi
  "$PY" "$ROOT/scripts/stop_server.py" "$PID"
  rm -f "$PID_FILE"
  exit 0
fi
if ! kill -0 "$PID" 2>/dev/null; then
  rm -f "$PID_FILE"
  echo "server_not_running stale_pid=$PID"
  exit 0
fi
kill "$PID"
for attempt in $(seq 1 20); do
  if ! kill -0 "$PID" 2>/dev/null; then
    rm -f "$PID_FILE"
    echo "server_stopped pid=$PID"
    exit 0
  fi
  sleep 1
done
kill -9 "$PID" 2>/dev/null || true
sleep 1
if kill -0 "$PID" 2>/dev/null; then echo "[FAIL] 进程仍存在 pid=$PID" >&2; exit 1; fi
rm -f "$PID_FILE"
echo "server_stopped pid=$PID forced=true"
