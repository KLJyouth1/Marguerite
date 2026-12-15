---
name: "marguerite-server-deploy"
description: "Marguerite 官网生产服务器部署与同步：香港 45.207.195.85（root，Ubuntu 24.04，nginx 直出 /var/www/marguerite，FastAPI /opt/marguerite-server，systemd marguerite-site.service:18800，Rust 网关 marguerite-gateway.service:18790）。当用户要求把本地最新代码同步/发布/部署到线上服务器、更新官网静态页或站点后端、重启服务、做部署后健康检查、回滚到上一版、排查线上 5xx/白屏/接口 404、核对服务器目录与凭据、或另一个智能体正在同一台服务器上并行改动需要先做差异核对时调用。触发词：部署、同步、上线、发布、服务器、官网、重启、回滚、健康检查、marguerite.gxggm.com、45.207.195.85、rsync、scp、systemd、nginx。"
---

# Marguerite 官网服务器部署

> 目标：把本地仓库同步到线上，并且**只覆盖代码，不碰生产数据与密钥**。
> 本文的每条路径与端口都来自 2026-12-07 实测；改服务器结构后必须回来更新本文。

## 1. 生产事实（实测）

| 项 | 值 |
|---|---|
| 服务器 | `45.207.195.85`（香港 CN2，实例 `ecs-k5blhe`，8C/8G/50G，Ubuntu 24.04.1） |
| 登录 | `root`，密钥 `%USERPROFILE%\.ssh\marguerite_server`（**必须 `-i` 指定**，默认 `id_ed25519` 不是它；2026-12-15 起本机用这把，早先的 `id_ed25519_marguerite` 已随主目录误删丢失） |
| 域名 | `marguerite.gxggm.com`，nginx 1.24（系统原生，非宝塔），TLS 由 Certbot 管理 |
| 官网静态根 | `/var/www/marguerite`（其中 `downloads/` 约 1.2G 安装包，**永不随代码同步**） |
| 站点后端 | `/opt/marguerite-server`（`VERSION` = 1.0.0），FastAPI + uvicorn `127.0.0.1:18800` |
| 站点服务 | `marguerite-site.service`，用户 `marguerite`，`EnvironmentFile=/etc/marguerite-site.env` |
| 生产数据库 | `/var/lib/marguerite-site/site.db`（`ReadWritePaths` 只放行 `/var/lib/marguerite-site`） |
| Rust 网关 | `/opt/marguerite-target/release/marguerite-core`，`marguerite-gateway.service`，`:18790` |
| nginx 反代 | `/api/` `/admin` `/account` `/gateway/` `/market-admin/` `/eco-admin/` `/store-admin/` → `:18800`；`/gw/` → `:18790`（Bearer）；`/downloads/` autoindex |
| 运行时 | Python 3.12.3；**无 cargo / rustc / unzip**；有 `tar`、`rsync`、`python3` |
| 健康检查 | `curl -fsS http://127.0.0.1:18800/api/health` → `{"status":"ok","db":"ok",...}` |

> 凭据纪律：管理员只有 PBKDF2 哈希（`/etc/marguerite-site.env` 的 `ADMIN_PASSWORD_HASH`），
> 没有明文密码可读。口令只允许经环境变量传给临时脚本，**不写进仓库、不写进日志、不回显**。

## 2. 绝对禁止覆盖

| 路径 | 原因 |
|---|---|
| `/etc/marguerite-site.env` | 生产密钥：`SESSION_SECRET` / `PRIVACY_SALT` / SMTP / 管理员哈希 / `MCP_CLAIM_SECRET` |
| `/opt/marguerite-server/.env` | 生产密钥（同步包不含它）。**权限必须是 `root:marguerite` + `640`**：服务以 `marguerite` 用户运行，要读它。见 §6 的 chown 例外与 §10 的启动崩溃循环条目 |
| `/var/lib/marguerite-site/site.db` | 生产库（用户、订单、授权、审计） |
| `/opt/marguerite-server/data/` | `campaigns.json` / `license-tiers.json` 等运行期数据 |
| `/opt/marguerite-server/.venv/` | 服务器本地虚拟环境 |
| `/opt/marguerite-server/uploads/`、`backups/`、`server.pid` | 上传物、备份、进程号 |
| `/var/www/marguerite/downloads/` | 1.2G 安装包，同步包必须排除 |

**同步只做“覆盖写”，不做 `rsync --delete`。** 服务器上可能有另一个智能体/同事直接改的文件；
删除式同步会静默抹掉对方的工作。

## 3. 开工前：先核对差异（并行协作时必做）

```powershell
# 1) 连通性（主机指纹变过就 ssh-keygen -R 45.207.195.85 后重新接受）
ssh -o BatchMode=yes -i "$env:USERPROFILE\.ssh\marguerite_server" root@45.207.195.85 "echo SSH_OK; systemctl is-active marguerite-site marguerite-gateway"

# 2) 拉远端校验和，与本地逐文件比对（排除 downloads / .venv / data / pycache）
ssh -i "$env:USERPROFILE\.ssh\marguerite_server" root@45.207.195.85 "cd /var/www/marguerite && find . -path ./downloads -prune -o -type f -print0 | xargs -0 sha256sum | sed 's|  \./|  |'" > "$env:TEMP\remote_website.sha"
ssh -i "$env:USERPROFILE\.ssh\marguerite_server" root@45.207.195.85 "cd /opt/marguerite-server && find app db scripts config docs -type f -print0 | xargs -0 sha256sum; sha256sum requirements.txt VERSION .env.example" > "$env:TEMP\remote_app.sha"
```

判据：本地是开发真源；远端若出现**本地没有、且不是 `__pycache__`**的文件，先问清楚再同步。
只覆盖 `CHANGED` + `ONLY_LOCAL`，保留 `ONLY_REMOTE`。

## 4. 备份（不可跳过）

```bash
ssh -i "$env:USERPROFILE\.ssh\marguerite_server" root@45.207.195.85 '
set -e
mkdir -p /root/backups
TS=$(date +%Y%m%d-%H%M%S)
tar -czf /root/backups/site-app-$TS.tgz -C /opt \
  --exclude=marguerite-server/.venv --exclude=marguerite-server/data \
  --exclude=marguerite-server/uploads --exclude=marguerite-server/backups \
  marguerite-server;
tar -czf /root/backups/website-$TS.tgz -C /var/www --exclude=marguerite/downloads marguerite;
echo BACKUP_TS=$TS
ls -lh /root/backups | tail -3
'
```

## 5. 打包与上传（Windows 本地）

Windows 自带 `tar.exe`（bsdtar），可直接 `-czf`；**不要**用 PowerShell 管道把 tar 流接给 ssh
（PS 5.1 会把二进制当文本转码，包会坏）。一律“先落盘，再 scp”。

```powershell
$KEY = "$env:USERPROFILE\.ssh\marguerite_server"
$TMP = "C:\Users\Administrator\AppData\Local\Temp"

# 官网：排除 downloads，隐藏文件（.nojekyll）要显式带上
tar -czf "$TMP\mg-website.tgz" -C "d:\Downloads\Marguerite\website" --exclude downloads .
# 站点后端：只带代码与结构；不带 .env / data / uploads / .venv / tests
tar -czf "$TMP\mg-server.tgz" -C "d:\Downloads\Marguerite\server" app db scripts config docs requirements.txt VERSION .env.example

scp -i $KEY "$TMP\mg-website.tgz" "$TMP\mg-server.tgz" root@45.207.195.85:/root/
```

## 6. 解包与依赖

```bash
ssh -i "$env:USERPROFILE\.ssh\marguerite_server" root@45.207.195.85 '
set -e
tar -xzf /root/mg-website.tgz -C /var/www/marguerite;
tar -xzf /root/mg-server.tgz -C /opt/marguerite-server;
chown -R root:root /var/www/marguerite /opt/marguerite-server
# .env 例外：它是生产密钥且**不在同步包里**，服务以 marguerite 用户运行必须能读它。
# `chown -R root:root` 会把它变成 root:root（配合 600），uvicorn 启动即 PermissionError
# 并进入 auto-restart 崩溃循环 —— 站点 API 全挂而 nginx 静态页仍 200，极易误判为正常。
if [ -f /opt/marguerite-server/.env ]; then
  chown root:marguerite /opt/marguerite-server/.env
  chmod 640 /opt/marguerite-server/.env
fi
rm -f /root/mg-website.tgz /root/mg-server.tgz
sha256sum /opt/marguerite-server/requirements.txt
'

**权限判据**：`.env` 修完应为 `root:marguerite` + `640`（`stat -c '%U:%G %a'` 核对）。
服务用户能否读到它不需单独探测：读不到时 uvicorn 启动即 `PermissionError`，
§7 的 `systemctl is-active` 与 `/api/health` 会直接暴露。
```

`requirements.txt` 哈希与同步前不同才装依赖（装前先看 `.venv/bin/pip --version`）：

```bash
cd /opt/marguerite-server && .venv/bin/pip install -r requirements.txt
```

## 7. 重启与验收（缺一条都不算成功）

```bash
ssh -i "$env:USERPROFILE\.ssh\marguerite_server" root@45.207.195.85 '
set -e
systemctl restart marguerite-site
sleep 3
systemctl is-active marguerite-site
curl -fsS http://127.0.0.1:18800/api/health; echo
# 公网域名验收：HTTP 应 301 到 HTTPS，HTTPS 才是 200。
curl -sS -o /dev/null -w "https_index=%{http_code}\n" https://marguerite.gxggm.com/
curl -sS -o /dev/null -w "https_login=%{http_code}\n" https://marguerite.gxggm.com/login.html
curl -sS -o /dev/null -w "http_redirect=%{http_code}\n" http://marguerite.gxggm.com/
journalctl -u marguerite-site -n 30 --no-pager
'
```

验收判据（2026-12-06 实测）：`/api/health` 的 `status` 与 `db` 都是 `ok`；`https_index` / `https_login` = 200；
`http_redirect` = 301；`/account/` = 200；`/admin/` = **404 属正常**（未完成两因子绑定时按设计返回普通 404）。
**不要**用 `curl -H "Host: …" http://127.0.0.1/` 做验收：端口 80 的 server block 会按 Host 走 HTTPS 跳转，得到 301/400。
任一步失败 → 先看 `journalctl`，再按 §8 回滚；**不得**用“页面能打开”代替接口健康。

## 8. 回滚

```bash
ssh -i "$env:USERPROFILE\.ssh\marguerite_server" root@45.207.195.85 '
set -e
TS=<BACKUP_TS>
tar -xzf /root/backups/site-app-$TS.tgz -C /opt
tar -xzf /root/backups/website-$TS.tgz -C /var/www
systemctl restart marguerite-site
curl -fsS http://127.0.0.1:18800/api/health; echo
'
```

## 9. Rust 网关的二等公民现状

服务器**没有 Rust 工具链**，网关只能“传二进制”：

- 本地交叉编译到 `x86_64-unknown-linux-gnu` 目前**未打通**（无 WSL/Docker，MSVC 侧缺 Linux 链接器）。
- 因此改 `core/` 后**不要**声称网关已上线；`marguerite-gateway.service` 继续跑旧二进制，
  直到有可信的 Linux 构建产物（在 Linux CI/容器里 `cargo build --release -p marguerite-core`）。
- 传二进制前必须校验：`file` 显示 ELF x86-64、`--version` 与仓库一致、大小与构建产物一致；
  替换前 `cp` 一份旧二进制到 `/root/backups/`。

## 10. 常见故障

| 现象 | 先查 |
|---|---|
| `Permission denied (publickey,password)` | 是否漏了 `-i` 指定密钥；`ssh -v` 看实际投递的 key |
| `REMOTE HOST IDENTIFICATION HAS CHANGED` | 服务器重装/换机：`ssh-keygen -R 45.207.195.85` 后重新接受指纹 |
| 502 / 空白页 | `systemctl status marguerite-site`、`journalctl -u marguerite-site -n 100`、端口 `ss -ltnp | grep 18800` |
| `is-active` 显示 `activating` 且 `:18800` 拒绝连接 | 看 `systemctl show marguerite-site -p NRestarts`：非 0 即崩溃循环。最常见根因是 `.env` 权限（`PermissionError: '/opt/marguerite-server/.env'`），按 §6 的例外行修回 `root:marguerite 640` 后重启。注意此时 nginx 静态页仍 200，**不能用「页面能打开」判健康** |
| `/api/health` 503 | 看是否缺表：`MARGUERITE_AUTO_MIGRATE` 与启动日志里的 `missing_tables` |
| 静态页 404 | `nginx -t`、`/etc/nginx/sites-enabled/marguerite` 的 `root` 与 `try_files` |
| 超脑 `/api/superbrain/evidence/*` 500，日志里是 `sqlite3.OperationalError: unable to open database file` | 审计库默认路径 `/opt/marguerite-server/audit.db` 落在 `ProtectSystem=strict` 的只读区（`ReadWritePaths` 只有 `/var/lib/marguerite-site`），服务用户 `marguerite` 也写不了该目录。**不要改 `/etc/marguerite-site.env`**：加一个 systemd drop-in（`/etc/systemd/system/marguerite-site.service.d/10-superbrain-audit.conf`）写 `Environment=SUPERBRAIN_AUDIT_DB=/var/lib/marguerite-site/superbrain-audit.db`（事件包导出同理 `SUPERBRAIN_EVIDENCE_EXPORT_ROOT`），`systemctl daemon-reload` + 重启即可；`systemctl show marguerite-site -p Environment` 能确认变量已生效 |
| 扩展 token 调 `/api/superbrain/agent/actions/read`、`/alerts/escalate-due`、`/tokens/revoke-all`、`/defense/unban` 401/403 | 这是**设计如此**：这些端点是 `require_roles("owner")`，扩展只能经已登录的管理台页面同源代跑。契约里这些动作带 `auth: "owner"`（`capabilities_api.OWNER_ONLY_ACTIONS` 单一真源），扩展据此在没管理台标签页时先禁用并说明原因 |
| 忘记管理员口令 | 删 `/etc/marguerite-site.env` 的 `ADMIN_PASSWORD_HASH` 后按仓库 `start.sh`/`bootstrap_auth.py` 重新生成（会换口令，需当面交付） |

## 11. 验证（本技能自身）

探针句（新开会话应命中本技能）：
- “把最新的代码同步到官网服务器，然后重启并做健康检查”
- “线上 /api/health 500 了，帮我回滚到上一个备份”

判据：回答里必须出现 §2 的禁止覆盖清单与 §7 的健康检查三连，缺一即视为未按本技能执行。
