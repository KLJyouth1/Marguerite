#!/usr/bin/env bash
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"
if [[ -x "$ROOT/.venv/bin/python" ]]; then PY="$ROOT/.venv/bin/python"; else PY="$ROOT/.venv/Scripts/python.exe"; fi
PORT_VALUE="$("$PY" -c 'from app.envfile import read_env; print(read_env().get("PORT", "18800"))')"
BASE="http://127.0.0.1:${PORT_VALUE}"
TOKEN="$("$PY" -c 'from app.envfile import read_env; print(read_env().get("ADMIN_TOKEN", ""))')"
PASSED=0
FAILED=0
check() {
  local name="$1" expected="$2" url="$3" auth="${4:-}"
  local body status
  if [[ "$name" == "payment-unconfigured" ]]; then
    body="$(curl -sS -w '\n%{http_code}' -X POST -H 'Content-Type: application/json' -d '{}' "$BASE$url")"
  elif [[ -n "$auth" ]]; then
    body="$(curl -sS -w '\n%{http_code}' -H "Authorization: Bearer $auth" "$BASE$url")"
  else
    body="$(curl -sS -w '\n%{http_code}' "$BASE$url")"
  fi
  local curl_exit=$?
  status="${body##*$'\n'}"
  body="${body%$'\n'*}"
  if [[ "$curl_exit" -eq 0 && "$status" == "$expected" ]] && EXPECTED="$expected" BODY="$body" CHECK="$name" "$PY" -c 'import json,os; b=json.loads(os.environ["BODY"]); c=os.environ["CHECK"]; assert c!="health" or (b["status"]=="ok" and b["db"]=="ok"); assert c!="campaigns" or isinstance(b,list); assert c!="license-tiers" or len(b)==4; assert c!="assets-empty" or b==[]; assert c!="stats" or b["source"]=="sqlite"; assert c!="payment-unconfigured" or b["code"]=="PAYMENT_NOT_CONFIGURED"' >/dev/null 2>&1; then
    echo "[PASS] $name curl_exit=$curl_exit http=$status body=$body"
    PASSED=$((PASSED+1))
  else
    echo "[FAIL] $name curl_exit=$curl_exit expected=$expected actual=$status body=$body"
    FAILED=$((FAILED+1))
  fi
}
check health 200 /api/health
check campaigns 200 '/api/campaigns?at=2026-11-15T12%3A00%3A00%2B08%3A00&page=/index.html&scope=all'
check license-tiers 200 /api/license-tiers
check assets-empty 200 /api/assets
check stats 200 /api/stats/summary "$TOKEN"
check payment-unconfigured 503 /api/payments/wechat/orders
if "$PY" "$ROOT/scripts/smoke_license.py"; then
  PASSED=$((PASSED+1))
else
  FAILED=$((FAILED+1))
fi
printf 'SMOKE_SUMMARY pass=%d fail=%d total=7\n' "$PASSED" "$FAILED"
[[ "$FAILED" -eq 0 ]]
