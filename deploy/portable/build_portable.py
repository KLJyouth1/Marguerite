#!/usr/bin/env python3
"""构建可转移的 Marguerite 一体化部署包。

产出：`deploy/portable/dist/marguerite-portable-<version>.zip`
内容：
  app/ config/ db/ scripts/ wheels/ website/
  install.sh install-baota.sh start.sh stop.sh smoke.sh
  install.bat start.bat stop.bat
  marguerite.service nginx-site.conf.example .env.example README.md SHA256SUMS

约束：
  · 不打包 .env、data/*.db、uploads、__pycache__、测试与原型；
  · 依赖使用随包 wheels 离线安装；
  · 可选把裂隙行动静态构建放入 website/play/rift-strike/。
"""
from __future__ import annotations

import hashlib
import os
from pathlib import Path
import sys
import zipfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from public_payload import include_payload
REPO = HERE.parents[1]
SERVER = REPO / "server"
WEBSITE = REPO / "website"
BAOTA = REPO / "deploy" / "baota"
OUT_DIR = HERE / "dist"
VERSION = (SERVER / "VERSION").read_text(encoding="utf-8").strip()


def add_tree(entries: dict[str, bytes], source: Path, prefix: str, *, skip=None) -> None:
    if not source.is_dir():
        return
    for path in source.rglob("*"):
        if not path.is_file():
            continue
        rel = path.relative_to(source).as_posix()
        if "__pycache__" in path.parts or path.suffix in {".pyc", ".pyo"}:
            continue
        if skip and skip(rel, path):
            continue
        name = f"{prefix}/{rel}"
        data = path.read_bytes()
        if include_payload(name, data):
            entries[name] = data


def add_file(entries: dict[str, bytes], path: Path, target: str) -> None:
    if path.is_file():
        entries[target] = path.read_bytes()


def build_entries(include_game: bool) -> dict[str, bytes]:
    entries: dict[str, bytes] = {}

    add_tree(entries, SERVER / "app", "app")
    add_tree(entries, SERVER / "config", "config")
    add_tree(entries, SERVER / "db", "db")
    add_tree(entries, SERVER / "scripts", "scripts")
    # baota 目录里有两个启动辅助脚本不在 server/scripts（render_nginx/port_probe）。
    for name in ("render_nginx.py", "port_probe.py", "smoke_license.py"):
        add_file(entries, BAOTA / "scripts" / name, f"scripts/{name}")
    add_tree(entries, BAOTA / "wheels", "wheels")
    add_file(entries, BAOTA / "requirements.txt", "requirements.txt")

    # 官网：只收发布用文件，排除原型与本地数据。
    def website_skip(rel: str, path: Path) -> bool:
        if "prototype" in rel.lower():
            return True
        if rel.startswith("play/") and not include_game:
            return True
        return False

    add_tree(entries, WEBSITE, "website", skip=website_skip)
    if include_game:
        game_dist = Path(os.environ.get("MARGUERITE_GAME_DIST", "D:/Downloads/裂隙行动/dist-play"))
        if not game_dist.is_dir():
            game_dist = Path("D:/Downloads/裂隙行动/dist")
        if game_dist.is_dir():
            add_tree(entries, game_dist, "website/play/rift-strike")
            print(f"game_included=true source={game_dist}")
        else:
            print("game_included=false（未找到裂隙行动构建产物，可设 MARGUERITE_GAME_DIST）")

    # 站点基础资料
    add_file(entries, SERVER / "VERSION", "VERSION")
    entries["app/__init__.py"] = entries.get("app/__init__.py", b"")

    # 环境模板：在 baota 模板上补齐生态开关。
    env_text = (BAOTA / ".env.example").read_text(encoding="utf-8")
    if "MARGUERITE_ENV" not in env_text:
        env_text = env_text.rstrip() + "\nMARGUERITE_ENV=staging\n"
    if "MARGUERITE_ECO" not in env_text:
        env_text += (
            "# 生态市场：目录不预置商品，真实商品由创作者发布并经后台审核；production 禁用 sandbox 支付。\n"
            "MARGUERITE_ECO_STORAGE_POLICY=external-link-only\n"
        )
    entries[".env.example"] = env_text.encode("utf-8")

    entries.update(build_launchers())
    entries["README.md"] = README.encode("utf-8")
    entries["marguerite.service"] = SYSTEMD.encode("utf-8")
    entries["nginx-site.conf.example"] = NGINX.encode("utf-8")

    # 随包文档与可复现资产工具。
    add_file(entries, REPO / "docs" / "ecosystem-open-source-2026-11-21.md", "docs/ecosystem-open-source-2026-11-21.md")
    add_file(entries, REPO / "docs" / "prd" / "2026-11-21-ecosystem-b2b2c.html", "docs/prd/2026-11-21-ecosystem-b2b2c.html")
    add_file(entries, Path("D:/Downloads/裂隙行动/tools/blender_optimize.py"), "tools/blender_optimize.py")
    return entries


def build_launchers() -> dict[str, bytes]:
    linux_install = r"""#!/usr/bin/env bash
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
"$PYTHON_BIN" -c 'import sys; assert sys.version_info >= (3, 11), "需要 Python 3.11+"'
if [[ ! -x "$ROOT/.venv/bin/python" && ! -x "$ROOT/.venv/Scripts/python.exe" ]]; then
  "$PYTHON_BIN" -m venv "$ROOT/.venv"
fi
if [[ -x "$ROOT/.venv/bin/python" ]]; then VENV_PY="$ROOT/.venv/bin/python"; else VENV_PY="$ROOT/.venv/Scripts/python.exe"; fi
"$VENV_PY" -m pip install --no-index --find-links "$ROOT/wheels" -r "$ROOT/requirements.txt"
if [[ ! -f "$ROOT/.env" ]]; then cp "$ROOT/.env.example" "$ROOT/.env"; fi
"$VENV_PY" "$ROOT/scripts/bootstrap_auth.py" --token-only
"$VENV_PY" "$ROOT/scripts/migrate.py" --export
mkdir -p "$ROOT/logs" "$ROOT/backups" "$ROOT/uploads" "$ROOT/data"
chmod 600 "$ROOT/.env" 2>/dev/null || true
chmod +x "$ROOT"/*.sh 2>/dev/null || true
printf '\n[PASS] 离线依赖与数据库已初始化。\n下一步：bash start.sh\n'
"""
    linux_start = r"""#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"
if [[ -x "$ROOT/.venv/bin/python" ]]; then PY="$ROOT/.venv/bin/python"; else PY="$ROOT/.venv/Scripts/python.exe"; fi
if [[ ! -x "$PY" ]]; then echo "[FAIL] 虚拟环境不存在，请先运行 bash install.sh" >&2; exit 2; fi
mkdir -p "$ROOT/logs"
HOST_VALUE="$("$PY" -c 'from app.envfile import read_env; print(read_env().get("HOST","127.0.0.1"))')"
PORT_VALUE="$("$PY" -c 'from app.envfile import read_env; print(read_env().get("PORT","18800"))')"
if [[ -f "$ROOT/server.pid" ]]; then
  OLD_PID="$(cat "$ROOT/server.pid" 2>/dev/null || true)"
  if [[ -n "$OLD_PID" ]] && kill -0 "$OLD_PID" 2>/dev/null; then
    echo "server_already_running pid=$OLD_PID"; exit 0
  fi
  rm -f "$ROOT/server.pid"
fi
nohup "$PY" -m uvicorn app.main:app --host "$HOST_VALUE" --port "$PORT_VALUE" >> "$ROOT/logs/server.log" 2>&1 &
PID=$!
echo "$PID" > "$ROOT/server.pid"
for _ in $(seq 1 30); do
  if "$PY" -c 'import sys,urllib.request; urllib.request.urlopen(sys.argv[1],timeout=2).read()' "http://127.0.0.1:${PORT_VALUE}/api/health" >/dev/null 2>&1; then
    echo "[PASS] 服务已启动：http://${HOST_VALUE}:${PORT_VALUE}/"
    exit 0
  fi
  sleep 1
done
echo "[FAIL] 30s 内未就绪，查看 logs/server.log" >&2
exit 1
"""
    linux_stop = r"""#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ -f "$ROOT/server.pid" ]]; then
  PID="$(cat "$ROOT/server.pid")"
  if kill -0 "$PID" 2>/dev/null; then kill "$PID"; fi
  rm -f "$ROOT/server.pid"
fi
echo "server_stopped"
"""
    linux_smoke = r"""#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ -x "$ROOT/.venv/bin/python" ]]; then PY="$ROOT/.venv/bin/python"; else PY="$ROOT/.venv/Scripts/python.exe"; fi
PORT="$("$PY" -c 'from app.envfile import read_env; print(read_env().get("PORT","18800"))')"
"$PY" - "$PORT" <<'PY'
import json, sys, urllib.request
port = sys.argv[1]
for path in ("/api/health", "/api/eco/bootstrap", "/api/eco/catalog?page_size=3", "/ecosystem.html", "/eco-admin/"):
    with urllib.request.urlopen(f"http://127.0.0.1:{port}{path}", timeout=5) as response:
        body = response.read()
        print(f"[PASS] {path} status={response.status} bytes={len(body)}")
PY
"""
    baota_install = r"""#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TARGET="${MARGUERITE_HOME:-/www/wwwroot/marguerite}"
SERVICE_NAME="${MARGUERITE_SERVICE:-marguerite}"
if [[ "$(id -u)" -ne 0 ]]; then echo "[FAIL] 宝塔安装需要 root" >&2; exit 2; fi
mkdir -p "$TARGET"
cp -a "$ROOT/." "$TARGET/"
cd "$TARGET"
bash install.sh
# 监听地址改成回环，由 nginx 反代对外。
sed -i 's/^HOST=.*/HOST=127.0.0.1/' .env
cat > "/etc/systemd/system/${SERVICE_NAME}.service" <<EOF
[Unit]
Description=Marguerite Site + Ecosystem
After=network.target

[Service]
Type=simple
WorkingDirectory=${TARGET}
EnvironmentFile=${TARGET}/.env
ExecStart=${TARGET}/.venv/bin/python -m uvicorn app.main:app --host 127.0.0.1 --port 18800 --workers 2
Restart=always
RestartSec=3
User=root

[Install]
WantedBy=multi-user.target
EOF
systemctl daemon-reload
systemctl enable --now "${SERVICE_NAME}"
PORT_VALUE="$(grep -E '^PORT=' .env | cut -d= -f2)"
for _ in $(seq 1 30); do
  if command -v curl >/dev/null 2>&1 && curl -fsS "http://127.0.0.1:${PORT_VALUE}/api/health" >/dev/null; then break; fi
  sleep 1
done
echo "[PASS] 已安装为 systemd 服务：${SERVICE_NAME}"
echo "下一步：把 nginx-site.conf.example 放进宝塔站点配置，替换域名与证书路径。"
"""
    win_install = r"""@echo off
setlocal
cd /d "%~dp0"
where python >nul 2>nul
if errorlevel 1 (
  echo [FAIL] 未找到 Python，请安装 Python 3.11+ 并勾选 Add to PATH
  pause
  exit /b 2
)
if not exist ".venv\Scripts\python.exe" (
  python -m venv .venv
)
.venv\Scripts\python.exe -m pip install --no-index --find-links wheels -r requirements.txt
if errorlevel 1 (
  echo [FAIL] 离线依赖安装失败
  pause
  exit /b 3
)
if not exist ".env" copy ".env.example" ".env" >nul
.venv\Scripts\python.exe scripts\bootstrap_auth.py --token-only
.venv\Scripts\python.exe scripts\migrate.py --export
if not exist logs mkdir logs
if not exist uploads mkdir uploads
if not exist data mkdir data
echo.
echo [PASS] 初始化完成。下一步运行 start.bat
pause
"""
    win_start = r"""@echo off
setlocal
cd /d "%~dp0"
if not exist ".venv\Scripts\python.exe" (
  echo [FAIL] 未初始化，请先运行 install.bat
  pause
  exit /b 2
)
if not exist logs mkdir logs
start "Marguerite Server" /min .venv\Scripts\python.exe -m uvicorn app.main:app --host 127.0.0.1 --port 18800
timeout /t 3 >nul
start "" http://127.0.0.1:18800/
echo [PASS] 已启动：http://127.0.0.1:18800/
echo 管理台：http://127.0.0.1:18800/eco-admin/
"""
    win_stop = r"""@echo off
setlocal
cd /d "%~dp0"
for /f "tokens=5" %%p in ('netstat -ano ^| findstr ":18800" ^| findstr "LISTENING"') do (
  taskkill /PID %%p /F >nul 2>nul
)
echo server_stopped
"""
    return {
        "install.sh": linux_install.encode("utf-8"),
        "start.sh": linux_start.encode("utf-8"),
        "stop.sh": linux_stop.encode("utf-8"),
        "smoke.sh": linux_smoke.encode("utf-8"),
        "install-baota.sh": baota_install.encode("utf-8"),
        "install.bat": win_install.replace("\n", "\r\n").encode("utf-8"),
        "start.bat": win_start.replace("\n", "\r\n").encode("utf-8"),
        "stop.bat": win_stop.replace("\n", "\r\n").encode("utf-8"),
    }


README = """# Marguerite 一体化部署包

官网 + 生态市场 + 后台 + 游戏专区 + 作品专区 + 协议中心，单包可转移。

## 包含

- `app/` FastAPI 站点与生态市场（协议、订单、许可、积分、反作弊、桌面同步）
- `website/` 官网静态页（含 `ecosystem.html` / `games.html` / `works.html` / `legal.html`）
- `wheels/` 离线 Python 依赖（Linux/Windows 轮子）
- `install.sh` / `start.sh` / `stop.sh` / `smoke.sh`
- `install.bat` / `start.bat` / `stop.bat`
- `install-baota.sh` + `nginx-site.conf.example` + `marguerite.service`

## Linux 一键

```bash
unzip marguerite-portable-*.zip -d marguerite
cd marguerite
bash install.sh
bash start.sh
bash smoke.sh
```

打开 `http://127.0.0.1:18800/`；运营台 `http://127.0.0.1:18800/eco-admin/`。

## Windows 一键

1. 安装 Python 3.11+（勾选 Add to PATH）
2. 解压后双击 `install.bat`
3. 双击 `start.bat`

## 宝塔

```bash
sudo bash install-baota.sh
```

默认安装到 `/www/wwwroot/marguerite`，注册 systemd 服务 `marguerite`，监听 `127.0.0.1:18800`。
把 `nginx-site.conf.example` 复制到宝塔站点配置，替换域名、证书路径与静态目录。

## 环境

首次安装会从 `.env.example` 生成 `.env`，并生成：
- `ADMIN_TOKEN`（运营台令牌）
- `PRIVACY_SALT`
- Ed25519 许可签名密钥

`MARGUERITE_ENV=staging` 用于联调；正式运营改为 `production`，sandbox 支付禁用，目录只展示审核通过的真实商品。

## 边界

平台不存储、不转存作品与游戏文件；商品与游戏的交付链接由作者自行托管。购买前必须同意协议，同意记录含版本、正文哈希、时间与上下文。

## 静态外链

如果 `website/play/rift-strike/` 存在，游戏会以 `/play/rift-strike/` 提供；否则游戏专区只展示商品与外部链接。

## 随包文档与工具

- `docs/ecosystem-open-source-2026-11-21.md`：近 10 年开源项目选型、许可证边界与集成优先级
- `docs/prd/2026-11-21-ecosystem-b2b2c.html`：B2B2C 产品需求、买卖双方权益、游戏经济与桌面权益
- `tools/blender_optimize.py`：Blender 5.2 无头资产优化脚本；优化清单在 `website/play/rift-strike/models/v3-opt/optimization-manifest.json`
"""

SYSTEMD = """[Unit]
Description=Marguerite Site + Ecosystem
After=network.target

[Service]
Type=simple
WorkingDirectory=/www/wwwroot/marguerite
EnvironmentFile=/www/wwwroot/marguerite/.env
ExecStart=/www/wwwroot/marguerite/.venv/bin/python -m uvicorn app.main:app --host 127.0.0.1 --port 18800 --workers 2
Restart=always
RestartSec=3
User=root

[Install]
WantedBy=multi-user.target
"""

NGINX = """# 宝塔站点配置示例：替换 example.com 与证书路径。
server {
    listen 80;
    server_name example.com;
    return 301 https://$host$request_uri;
}

server {
    listen 443 ssl http2;
    server_name example.com;

    ssl_certificate     /www/server/panel/vhost/cert/example.com/fullchain.pem;
    ssl_certificate_key /www/server/panel/vhost/cert/example.com/privkey.pem;

    client_max_body_size 32m;

    location / {
        proxy_pass http://127.0.0.1:18800;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
        proxy_read_timeout 120s;
    }

    location /assets/ {
        proxy_pass http://127.0.0.1:18800;
        expires 7d;
        add_header Cache-Control "public, max-age=604800";
    }

    location = /api/health {
        proxy_pass http://127.0.0.1:18800;
        access_log off;
    }
}
"""


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    include_game = os.environ.get("MARGUERITE_INCLUDE_GAME", "1").strip() != "0"
    entries = build_entries(include_game)
    checksums = "".join(
        f"{hashlib.sha256(entries[name]).hexdigest()}  {name}\n" for name in sorted(entries)
    )
    entries["SHA256SUMS"] = checksums.encode("utf-8")
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    output = OUT_DIR / f"marguerite-portable-{VERSION}.zip"
    with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as package:
        for name in sorted(entries):
            package.writestr(name, entries[name])
    with zipfile.ZipFile(output) as package:
        bad = package.testzip()
        assert bad is None, f"zip 损坏：{bad}"
        assert len(package.namelist()) == len(entries)
    digest = hashlib.sha256(output.read_bytes()).hexdigest()
    print(f"package={output}")
    print(f"files={len(entries)} bytes={output.stat().st_size} sha256={digest}")
    print(f"version={VERSION} game_included={include_game}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
