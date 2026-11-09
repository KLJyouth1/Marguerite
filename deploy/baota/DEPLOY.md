# Marguerite 官网后端 · 宝塔部署手册

## 0. 前置条件与在线边界

- **大陆服务器**对外提供网站必须先完成 **ICP 备案**；未备案域名在大陆机器上会被拦截或停站。**境外服务器**不需要 ICP 备案，但中国大陆访问延迟通常更高。
- 备案未完成时，验收只能停在「本机/内网/直接 IP/临时子域预验收」，不得宣称目标域名已可对公网提供网站，也不得执行正式切换。
- 当前线上官网由 GitHub Pages 发布主仓库 `master` 根目录的 `website/`，Pages `cname` 为空；目标域名当前为 NXDOMAIN。**迁移完成前，Pages 是唯一在线的官网。**不要把服务器预验收写成已切换。
- GitHub Pages 只提供静态页；后台、授权接口、SMTP 与微信支付预留必须运行在服务器。部署包包含 `static/`（9 个既有页面及资源）、`app/`（FastAPI）与 `db/`（SQLite 结构及种子），由 **nginx 直接托管 `static/`**，不依赖 Pages。
- 迁移完成后，Pages 可以停用；迁移前不要转 private。两条不断站路径、DNS/HTTPS 验证与回滚见 [`CUTOVER.md`](CUTOVER.md)。

> 目标：解压到 `/www/wwwroot/marguerite-site` 后，由 nginx 直出 `static/`，同一个 FastAPI/Uvicorn 进程提供 `/api/*` 与 `/admin/`。默认 SQLite，bundle 下载后不依赖本服务，可完全离线运行。
>
> **验证边界**：本机没有宝塔面板，也没有 Linux 服务器、域名或 SSL 证书。因此下方宝塔 UI、Linux 运行、nginx、域名与 SSL 步骤均为**未在本机验证的操作文档**，不是部署事实。本机实际验证仅覆盖 Windows 全新临时目录中的解压、离线安装、启动、API、下载、反例与停止。

## 1. 包内容与前置条件

- 一台 x86_64 Linux 服务器，宝塔面板可安装 Python 3.11。
- 一个已解析到服务器 IP 的域名（DNS 解析本身需你先在域名服务商完成）。
- ZIP 自带 `wheels/`：通用纯 Python wheel、CP311 manylinux x86_64、CP311/CP314 Windows x86_64。安装命令使用 `--no-index`，不需要访问 PyPI。
- 其他 CPU 架构或 Python 小版本没有对应 wheel；需另行执行一次 `pip download` 补齐，**这些平台未验证**。

成功时你会看到：ZIP 内根目录直接包含 `app/`、`static/`、`db/`、`scripts/`、`wheels/`、`install.sh` 与 `DEPLOY.md`，没有多套后端或多个服务进程。

## 2. 上传与解压

1. 宝塔「文件」进入 `/www/wwwroot`，上传 `marguerite-site-<ver>.zip`。
2. 解压后把文件放到 `/www/wwwroot/marguerite-site/`（ZIP 本身不带顶层目录，直接选择该目录即可）。
3. 可在 SSH 执行：

```bash
cd /www/wwwroot/marguerite-site
ls -la
sha256sum -c SHA256SUMS
```

成功时你会看到：`SHA256SUMS` 中每项均为「确定/OK」；若任一项失败，不要继续安装。

## 3. 软件商店安装 Python 3.11

在宝塔「软件商店」安装 Python 3.11（若面板用 Python 项目管理器提供该版本，也在那里安装）。SSH 确认：

```bash
python3.11 --version
```

成功时你会看到：`Python 3.11.x`。若可执行文件叫 `python3`，用 `python3 --version` 确认版本不低于 3.11，并在下一步设置 `PYTHON=python3`。

## 4. 离线安装与首次启动

先在 SSH 前台执行，不要先让面板在后台启动：

```bash
cd /www/wwwroot/marguerite-site
bash install.sh
bash start.sh
```

`install.sh` 会创建 `.venv`、完全离线安装依赖、幂等初始化 `data/site.db`、生成随机 Bearer token、隐私盐与 Ed25519 授权密钥对，并导出活动/授权 JSON 副本。私钥只写入权限为 600 的服务端 `.env`，不会复制到 `static/`。

成功时你会看到：

- `database_ready=...`
- `[PASS] 离线依赖与数据库已初始化。`
- `start.sh` 输出 `首次启动管理员口令（仅显示这一次...）`，随后是随机口令和 `server_started pid=...`。

**立即保存该口令。** `.env` 只保存 PBKDF2-SHA256 口令摘要，不保存明文；再次执行 `start.sh` 不会再打印。若遗失，需删除 `.env` 中的 `ADMIN_PASSWORD_HASH` 行后重新执行 `start.sh` 生成新口令。会话是 `admin_sessions` 表中的服务端记录；登出会写入 `revoked_at` 并立即失效，不是自包含 JWT。

再执行：

```bash
bash smoke.sh
```

成功时你会看到：7 行 `[PASS]` 与 `SMOKE_SUMMARY pass=7 fail=0 total=7`，脚本退出码为 0。第 7 项真实执行「创建授权用户 → 账号激活 → 在线续期 → Ed25519 验签」，不会打印 access token 或私钥。

## 5. 宝塔「Python 项目」新建项目

> 本节 UI 名称可能随宝塔版本变化，**未在本机验证**。核心是让面板始终运行同一条 Uvicorn，不要再起第二个后端。

在「Python 项目」新建：

| 配置项 | 填写值 |
|---|---|
| 项目名称 | `marguerite-site` |
| 工作目录 | `/www/wwwroot/marguerite-site` |
| Python 版本 | 3.11 |
| 虚拟环境 | `/www/wwwroot/marguerite-site/.venv` |
| 启动方式 | `uvicorn` / 自定义命令（以面板实际名称为准） |
| 启动模块 | `app.main:app` |
| host | `127.0.0.1` |
| 端口 | `18800` |
| 完整命令（若面板允许） | `/www/wwwroot/marguerite-site/.venv/bin/python -m uvicorn app.main:app --host 127.0.0.1 --port 18800` |

先执行过 `start.sh` 的话，用 `bash stop.sh` 停掉临时验证进程，再由面板启动，避免端口冲突。

成功时你会看到：面板状态为「运行中」，并且 `curl http://127.0.0.1:18800/api/health` 返回 `"status":"ok"` 与 `"db":"ok"`。

## 6. 绑定域名与静态站点

1. **改域名只改 `.env` 的 `SITE_BASE_URL` 这一处**，不要全局搜索替换，也不要直接编辑 nginx 模板。默认为空，空值按请求的 `Host` 与 `X-Forwarded-Proto` 推导；支持 IP、端口与路径前缀。空、非法或填错均不阻止启动，只在后台提示。
2. 执行 `.venv/bin/python scripts/render_nginx.py`（`install.sh` 与 `start.sh` 也会自动执行），从该值生成 `nginx-site.conf`；模板里的 `__MARGUERITE_SERVER_NAME__` 是唯一替换点。
3. 在宝塔「网站」添加站点，绑定同一个 `SITE_BASE_URL` 中的域名；网站根目录设置为 `/www/wwwroot/marguerite-site/static`。
4. 不需要 Node、npm 或前端构建。将生成的 `nginx-site.conf` 中对应 `location /api/` 与 `location /admin/` 两段合并到站点配置；根目录与 SSL 由宝塔管理，不要盲目覆盖整个配置。

成功时你会看到：`https://你的域名/index.html` 返回官网静态页，`https://你的域名/api/health` 返回 JSON，`https://你的域名/admin/` 显示管理台登录页。

## 7. SSL 与生产环境变量

1. 在宝塔站点「SSL」签发或上传证书并强制 HTTPS。
2. 只修改 `.env` 中的这一项，并重新生成 nginx 配置：

```dotenv
SITE_BASE_URL=https://新域名
COOKIE_SECURE=true
```

```bash
.venv/bin/python scripts/render_nginx.py
```

3. 重启 Python 项目。

成功时你会看到：浏览器证书有效，后台登录 cookie 带 `Secure`、`HttpOnly`、`SameSite=Lax`。营销邮件中的退订链接使用 `SITE_BASE_URL`。

## 8. 伪静态 / 反向代理

本包不是前端 history 路由 SPA，静态页使用 `try_files $uri $uri/ =404`，无需把所有请求 rewrite 到 `index.html`。仅 `/api/` 和 `/admin/` 反代到 `127.0.0.1:18800`。上传体积在 nginx 与后端都限制为 200 MiB。

成功时你会看到：不存在的静态文件返回 404；`/api/assets` 返回 JSON；大文件超过限制会被拒绝，而不是 nginx 413 后才到后端。

## 9. 定时备份

宝塔「计划任务」新增 Shell 脚本任务，例如每天 03:20：

```bash
bash /www/wwwroot/marguerite-site/backup.sh
```

脚本通过 SQLite backup API 生成一致性快照，打包 DB、上传目录与 JSON 副本，最多保留 7 份。

成功时你会看到：`backup_created=/www/wwwroot/marguerite-site/backups/marguerite-site-....tar.gz retained_max=7`，并且同目录旧备份不超过 7 份。

## 10. 验收清单

- [ ] `bash smoke.sh` 为 7/7、exit 0，含真实授权签发与验签。
- [ ] `/admin/` 能用首次启动口令登录，刷新后 session 仍有效。
- [ ] 活动新增/编辑/删除后，`data/campaigns.json` 同步变化；`end <= start` 返回 422。
- [ ] 上传 bundle 后默认为 `public` 且为 `pending`；审核后仍按 `visibility` 校验，私有详情/下载无 entitlement 或缺少 `market.private.*` 时被拒绝。
- [ ] 下载响应带 `Content-Disposition` 与 `X-Content-SHA256`；改坏库内摘要返回 409。
- [ ] SMTP 未配置时发送返回 503 `SMTP_NOT_CONFIGURED`，发送记录写明失败原因。
- [ ] 微信支付未配置时返回 503 `PAYMENT_NOT_CONFIGURED`；填全也只是预留，仍返回 501 `PAYMENT_NOT_IMPLEMENTED`。
- [ ] `bash stop.sh` 后 PID 不再存在；面板托管时改由面板停止并核对进程。

## 11. MySQL 切换路径（未验证）

当前代码与迁移器只接受 `sqlite:///...`。直接改写成 `mysql://...` 会明确失败，不会静默退回 SQLite。后续切 MySQL 需要：引入 MySQL 驱动与 SQLAlchemy/等价数据层、把 `AUTOINCREMENT`/JSON/布尔/事务语句改为 MySQL 方言、提供迁移、重新执行全部 API 与并发审核测试。**这条路径未实现、未验证，不属于本发布包能力。**

## 12. 明确不在能力范围内

无真实支付交易、无客户端内置付费锁、无 CDN、无多租户、无真实商户号、无默认管理员弱口令；服务端授权激活与签名已提供，客户端验签集成不在本部署包内；SMTP 真实投递需你的邮件服务商参数并另行实测；宝塔 UI、Linux、nginx、域名、SSL、MySQL 均未在本机验证。
