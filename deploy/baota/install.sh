#!/usr/bin/env bash
set -euo pipefail
# 用法：
#   bash install.sh                # 开发/内网：保持 .env.example 默认（沙箱支付可用）
#   bash install.sh 你的域名        # 生产一键：自动写 MARGUERITE_ENV=production /
#                                  # SITE_BASE_URL=https://域名 / COOKIE_SECURE=true
DOMAIN="${1:-}"
DOMAIN="${DOMAIN#http://}"; DOMAIN="${DOMAIN#https://}"; DOMAIN="${DOMAIN%/}"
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
if [[ -n "$DOMAIN" ]]; then
  # 生产一键：只改这三项，其余键原样保留（幂等；重复执行不会叠加）。
  # 生产模式下沙箱充值/沙箱支付全部 fail-closed，这是防「漏配免费发许可」的核心开关。
  "$VENV_PY" - "$ROOT/.env" "$DOMAIN" <<'PY'
import sys
path, domain = sys.argv[1], sys.argv[2]
want = {
    "MARGUERITE_ENV": "production",
    "SITE_BASE_URL": f"https://{domain}",
    "COOKIE_SECURE": "true",
}
lines = open(path, encoding="utf-8").read().splitlines()
seen = set()
out = []
for line in lines:
    key = line.split("=", 1)[0].strip() if "=" in line and not line.lstrip().startswith("#") else ""
    if key in want:
        out.append(f"{key}={want[key]}")
        seen.add(key)
    else:
        out.append(line)
for key, value in want.items():
    if key not in seen:
        out.append(f"{key}={value}")
open(path, "w", encoding="utf-8", newline="\n").write("\n".join(out) + "\n")
print(f"[PASS] 已写入生产环境变量：MARGUERITE_ENV=production / SITE_BASE_URL=https://{domain} / COOKIE_SECURE=true")
PY
fi
"$VENV_PY" "$ROOT/scripts/bootstrap_auth.py" --token-only
"$VENV_PY" "$ROOT/scripts/migrate.py" --export
"$VENV_PY" "$ROOT/scripts/render_nginx.py"
mkdir -p "$ROOT/logs" "$ROOT/backups" "$ROOT/uploads" "$ROOT/data"
chmod 600 "$ROOT/.env" 2>/dev/null || true
chmod +x "$ROOT"/*.sh 2>/dev/null || true
printf '\n[PASS] 离线依赖与数据库已初始化。\n'
if [[ -n "$DOMAIN" ]]; then
  printf '生产模式已开启（域名 %s）。沙箱充值与沙箱支付已关闭。\n' "$DOMAIN"
else
  printf '当前为开发默认（未开启生产模式）。绑定正式域名后请执行：bash install.sh 你的域名\n'
fi
printf '下一步：先运行 bash start.sh；首次启动会只打印一次后台管理员口令。\n'
printf '随后运行 bash smoke.sh；SSL 由宝塔站点签发，并确保域名解析到本机。\n'
