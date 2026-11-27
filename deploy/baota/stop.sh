#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"
if [[ -x "$ROOT/.venv/bin/python" ]]; then PY="$ROOT/.venv/bin/python"; else PY="$ROOT/.venv/Scripts/python.exe"; fi
if [[ ! -x "$PY" ]]; then echo "[FAIL] 虚拟环境不存在，请先运行 install.sh" >&2; exit 2; fi
PORT_VALUE="$("$PY" -c 'from app.envfile import read_env; print(read_env().get("PORT", "18800"))')"
probe() { "$PY" "$ROOT/scripts/port_probe.py" "$PORT_VALUE"; }
PID_FILE="$ROOT/server.pid"

PORT_STATE="$(probe)"
if [[ ! -f "$PID_FILE" ]]; then
  if [[ "$PORT_STATE" == free ]]; then
    echo "server_not_running pid_file=absent port=$PORT_VALUE released=true"
    exit 0
  fi
  echo "[FAIL] 无 pid 文件但端口 $PORT_VALUE 仍被占用：$PORT_STATE（请人工确认占用者）" >&2
  exit 1
fi

PID="$(cat "$PID_FILE" 2>/dev/null || true)"
if [[ -z "$PID" ]]; then
  rm -f "$PID_FILE"
  if [[ "$PORT_STATE" == free ]]; then
    echo "server_not_running pid_file=empty port=$PORT_VALUE released=true"
    exit 0
  fi
  echo "[FAIL] pid 文件为空但端口 $PORT_VALUE 仍被占用：$PORT_STATE" >&2
  exit 1
fi

if ! kill -0 "$PID" 2>/dev/null; then
  if [[ "$PORT_STATE" == free ]]; then
    rm -f "$PID_FILE"
    echo "server_not_running stale_pid=$PID port=$PORT_VALUE released=true"
    exit 0
  fi
  if [[ "$PORT_STATE" == "pid=$PID" ]]; then
    echo "[INFO] kill -0 无法校验 pid=$PID（常见于 Git Bash），端口仍由它监听，继续强制结束" >&2
  else
    echo "[FAIL] pid=$PID 已不存在，但端口 $PORT_VALUE 被 $PORT_STATE 占用（不是本服务）" >&2
    exit 1
  fi
fi

if [[ "$(uname -s)" == MINGW* || "$(uname -s)" == MSYS* || "$(uname -s)" == CYGWIN* ]]; then
  "$PY" "$ROOT/scripts/stop_server.py" "$PID" || true
else
  kill "$PID" 2>/dev/null || true
  for _ in $(seq 1 15); do
    kill -0 "$PID" 2>/dev/null || break
    sleep 1
  done
  if kill -0 "$PID" 2>/dev/null; then
    kill -9 "$PID" 2>/dev/null || true
    sleep 1
  fi
fi

for _ in $(seq 1 20); do
  PORT_STATE="$(probe)"
  if [[ "$PORT_STATE" == free ]]; then
    rm -f "$PID_FILE"
    echo "server_stopped pid=$PID port=$PORT_VALUE released=true"
    exit 0
  fi
  sleep 0.5
done

echo "[FAIL] 进程已结束，但端口 $PORT_VALUE 仍被占用：$PORT_STATE" >&2
exit 1
