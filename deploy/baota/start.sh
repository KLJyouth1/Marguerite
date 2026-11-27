#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"
if [[ -x "$ROOT/.venv/bin/python" ]]; then PY="$ROOT/.venv/bin/python"; else PY="$ROOT/.venv/Scripts/python.exe"; fi
if [[ ! -x "$PY" ]]; then echo "[FAIL] 虚拟环境不存在，请先运行 install.sh" >&2; exit 2; fi
mkdir -p "$ROOT/logs"

read_env() {
  "$PY" -c 'import sys; from app.envfile import read_env; print(read_env().get(sys.argv[1], sys.argv[2]))' "$1" "$2"
}
HOST_VALUE="$(read_env HOST 127.0.0.1)"
PORT_VALUE="$(read_env PORT 18800)"
HEALTH_URL="http://127.0.0.1:${PORT_VALUE}/api/health"
probe() { "$PY" "$ROOT/scripts/port_probe.py" "$PORT_VALUE"; }

if [[ -f "$ROOT/server.pid" ]]; then
  OLD_PID="$(cat "$ROOT/server.pid" 2>/dev/null || true)"
  if [[ -n "$OLD_PID" ]] && kill -0 "$OLD_PID" 2>/dev/null; then
    echo "server_already_running pid=$OLD_PID"
    exit 0
  fi
  rm -f "$ROOT/server.pid"
fi

STATE="$(probe)"
case "$STATE" in
  free) ;;
  pid=*) echo "[FAIL] 端口 ${PORT_VALUE} 已被 pid=${STATE#pid=} 占用，未启动新实例" >&2; exit 3 ;;
  *) echo "[FAIL] 端口 ${PORT_VALUE} 已被占用（无法读取占用进程），未启动新实例" >&2; exit 3 ;;
esac

"$PY" "$ROOT/scripts/bootstrap_auth.py"
"$PY" "$ROOT/scripts/render_nginx.py"

LOG_BEFORE=$(wc -c < "$ROOT/logs/server.log" 2>/dev/null || echo 0)
log_since_start() { tail -c +"$((LOG_BEFORE + 1))" "$ROOT/logs/server.log" 2>/dev/null; }

if [[ "$(uname -s)" == MINGW* || "$(uname -s)" == MSYS* || "$(uname -s)" == CYGWIN* ]]; then
  PID="$("$PY" "$ROOT/scripts/spawn_server.py" "$HOST_VALUE" "$PORT_VALUE")"
else
  nohup "$PY" -m uvicorn app.main:app --host "$HOST_VALUE" --port "$PORT_VALUE" >> "$ROOT/logs/server.log" 2>&1 &
  PID=$!
fi
if [[ ! "$PID" =~ ^[0-9]+$ ]]; then
  echo "[FAIL] 启动器未返回有效 PID（got=$PID）" >&2
  exit 1
fi
echo "$PID" > "$ROOT/server.pid"

health_ok() {
  "$PY" -c 'import sys, urllib.request; urllib.request.urlopen(sys.argv[1], timeout=2).read()' "$HEALTH_URL" >/dev/null 2>&1
}

cleanup_failed_start() {
  local owner
  owner="$(probe)"
  if [[ "$owner" == pid=* ]]; then
    if log_since_start | grep -q 'Application startup complete'; then
      if [[ "$(uname -s)" == MINGW* || "$(uname -s)" == MSYS* || "$(uname -s)" == CYGWIN* ]]; then
        "$PY" "$ROOT/scripts/stop_server.py" "${owner#pid=}" >/dev/null 2>&1 || true
      else
        kill -9 "${owner#pid=}" 2>/dev/null || true
      fi
    else
      echo "[WARN] 端口占用者 pid=${owner#pid=} 没有本次启动的启动日志，未终止（避免误杀）" >&2
    fi
  fi
  rm -f "$ROOT/server.pid"
  sleep 1
  echo "cleanup_port_state=$(probe)"
}

READY=0
for attempt in $(seq 1 30); do
  if health_ok; then
    OWNER="$(probe)"
    if [[ "$OWNER" == pid=* ]]; then
      if [[ "${OWNER#pid=}" != "$PID" ]]; then
        echo "adopted_port_owner=true launcher_pid=$PID pid=${OWNER#pid=}" >&2
      fi
      PID="${OWNER#pid=}"
      echo "$PID" > "$ROOT/server.pid"
      READY=1
      break
    fi
    if [[ "$OWNER" == free ]]; then
      echo "[WARN] 健康检查通过但端口未监听，继续等待（pid=$PID）" >&2
    fi
  fi
  if ! kill -0 "$PID" 2>/dev/null && log_since_start | grep -qE 'Traceback|ERROR:|Address already in use'; then
    echo "[FAIL] 启动失败：logs/server.log 出现错误" >&2
    cleanup_failed_start
    log_since_start | tail -n 20 >&2 || true
    exit 1
  fi
  sleep 1
done

if [[ "$READY" -ne 1 ]]; then
  echo "[FAIL] 30s 内未就绪，终止启动进程 pid=$PID；logs/server.log 末尾：" >&2
  kill "$PID" 2>/dev/null || true
  cleanup_failed_start
  log_since_start | tail -n 20 >&2 || true
  exit 1
fi
echo "server_started pid=$PID url=http://${HOST_VALUE}:${PORT_VALUE} port_owner=$(probe)"
