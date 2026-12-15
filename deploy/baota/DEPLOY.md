# Marguerite 官网后端 · 宝塔部署手册

## 0. 前置条件与在线边界

- **大陆服务器**对外提供网站必须先完成 **ICP 备案**；未备案域名在大陆机器上会被拦截或停站。**境外服务器**不需要 ICP 备案，但中国大陆访问延迟通常更高。
- 备案未完成时，验收只能停在「本机/内网/直接 IP/临时子域预验收」，不得宣称目标域名已可对公网提供网站，也不得执行正式切换。
- **单官网（2026-11-14）**：仓库只保留 `website/` 一份页面源码，也只保留服务器这一套部署；GitHub Pages 工作流已删除。部署包包含 `website/`（页面与资源）、`app/`（FastAPI）与 `db/`（SQLite 结构及种子），由 **nginx 直接托管 `website/`**，同一个进程提供 `/api/*`、`/admin/` 与 `/account/`。
- 页面运行时只读同源 `/api`：档位、活动、资产与健康状态都不再有静态副本，接口失败时显示真实失败原因。

> 目标：解压到 `/www/wwwroot/marguerite-site` 后，由 nginx 直出 `website/`，同一个 FastAPI/Uvicorn 进程提供 `/api/*`、`/admin/` 与 `/account/`。默认 SQLite，bundle 下载后不依赖本服务，可完全离线运行。
>
> **验证边界**：本机没有宝塔面板，也没有 Linux 服务器、域名或 SSL 证书。因此下方宝塔 UI、Linux 运行、nginx、域名与 SSL 步骤均为**未在本机验证的操作文档**，不是部署事实。本机实际验证仅覆盖 Windows 全新临时目录中的解压、离线安装、启动、API、下载、反例与停止。

## 1. 包内容与前置条件

- 一台 x86_64 Linux 服务器，宝塔面板可安装 Python 3.11。
- 一个已解析到服务器 IP 的域名（DNS 解析本身需你先在域名服务商完成）。
- ZIP 自带 `wheels/`：通用纯 Python wheel、CP311 manylinux x86_64、CP311/CP314 Windows x86_64。安装命令使用 `--no-index`，不需要访问 PyPI。
- 其他 CPU 架构或 Python 小版本没有对应 wheel；需另行执行一次 `pip download` 补齐，**这些平台未验证**。

成功时你会看到：ZIP 内根目录直接包含 `app/`、`website/`、`db/`、`scripts/`、`wheels/`、`install.sh` 与 `DEPLOY.md`，没有多套后端、多个静态目录或多个服务进程。

### 1.1 打包前置条件（构建机门禁）

`build_package.py` 在写 ZIP 之前会跑门禁，任何一条红都**直接拒绝打包**：不产新包、不覆盖已有 ZIP。**没有绕行开关**（没有 `--allow-plain-tree`、没有跳过参数）。

**发布顺序只有这一版，以本节为准（第 1、2、4 步由 `main()` 判定，第 3 步是人工动作）：**

1. `website/` 静置：连续 30 秒零写入。官网线还在写时，活动导出可能把半成品封进包。
2. `pyengine/src`、`core/src` 冻结：连续 5 分钟零写入。源码还在写时比较指纹只是在测移动靶。
3. 全量原生重编：`python scripts/compile_pyengine_native.py`。**这是人工步骤，门禁不会替你重编。**
4. 校验：`NATIVE.json` 源码指纹一致（SHA-256 判据）+ 逐文件 `.pyd` 不落后（mtime 判据）+ 技能 `102/102/102`。
5. 打包：`python deploy/baota/build_package.py`，输出 `pyd_stale=0 / pyengine_assets=… / skills=102/102/102 / fingerprint=…` 才算完成。

只跑第 5 步等于跳过前四步的判定；门禁会以退出码 2 或 4 拒绝。

遇到红时按下表定位到对应步骤，不要去找开关：

| 退出码 | 门禁 | 红时的首行 | 怎么办 |
|---|---|---|---|
| `2` | 源码未冻结 | `[FAIL] 源码未冻结（最近写入 Ns 前，要求 ≥300s…）` | 回到第 2 步：`pyengine/src`、`core/src` 停写满 5 分钟。输出里逐条列出 `new/changed/removed`，按文件找写入手 |
| `2` | 官网线未静置 | `[FAIL] website/ 未静置（最近写入 Ns 前…）` | 回到第 1 步：等 `website/` 停写满 30 秒再重试 |
| `4` | 没有原生清单 | `[FAIL] 原生清单缺失：缺少 gui/src-tauri/resources/pyengine/NATIVE.json。本次拒绝打包（fail-closed）。` | 回到第 3 步重编，重编会写出该清单 |
| `4` | 原生清单坏 | `[FAIL] 原生清单格式坏/字段缺/指纹为空：…` | 回到第 3 步重编生成。**不要手写或修补 `NATIVE.json`**；读不出来不等于没有原生运行态 |
| `4` | 产物落后 | `[FAIL] 原生产物落后于源码：N 个 .pyd（mtime 判据），本次拒绝打包。` | 回到第 3 步重编后重试；逐条给出 `source`、`src_mtime`、`pyd_mtime`、`lag` |
| `4` | 指纹不一致 | `[FAIL] 源码指纹不一致（SHA-256 判据）：NATIVE.json=… 当前源码=…` | 回到第 3 步重编后重试；指纹是 16 位，由 `pyengine/src/opensquilla` 下全部 `.py` 的路径与内容算出 |

口径提醒：报「落后多少个」时必须写清判据。**`（mtime 判据）`** 是逐文件比较 `.py` 与对应 `.pyd` 的修改时间，数出来是「几个文件」；**`（SHA-256 判据）`** 是整体源码指纹比对，只有「一致 / 不一致」两种结果。两个数字不能互相替代，也不能拿来对账。

全部通过时输出一行读数：`pyd_stale=0 / pyengine_assets=<n> / skills=102/102/102 / fingerprint=<16 位>`。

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

成功时你会看到：7 行 `[PASS]` 与 `SMOKE_SUMMARY pass=7 fail=0 total=7`，脚本退出码为 0。第 7 项真实执行「创建授权用户 → 账号激活 → 在线续期 → Ed25519 验签」，不会打印 access token 或私钥。`smoke.sh` 从 `.env` 读取 `PORT`，改过端口也会打到正确的实例。

`start.sh` 的进程语义：

- 启动前先探测端口；已被任何进程占用时**直接失败**（`[FAIL] 端口 18800 已被 pid=... 占用`，exit 3），不会启动第二个实例。
- 启动后要求「本进程存活 + 健康检查通过 + 端口属于本进程」三条同时成立才算成功；任一不满足会终止进程、删除 `server.pid` 并 exit 1（日志末尾 20 行打印到 stderr）。
- `server.pid` 记录的是**真正监听端口的 uvicorn 进程**，不是启动包装进程。
- `stop.sh` 只有在进程结束且端口确认释放后才返回 0；否则 exit 1 并打印仍占用端口的 PID。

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

> **一键路径（推荐）**：在绑定域名的机器上直接执行 `bash install.sh 你的域名`。
> 脚本会幂等地把 `MARGUERITE_ENV=production`、`SITE_BASE_URL=https://你的域名`、
> `COOKIE_SECURE=true` 写入 `.env`，其余键原样保留；重复执行不会叠加。
> 之后再按本节 2–4 步生成 nginx 配置并在宝塔绑定站点与 SSL。
> 不带域名执行 `bash install.sh` 则保持开发默认（沙箱支付可用），适合内网试点。

1. **改域名只改 `.env` 的 `SITE_BASE_URL` 这一处**，不要全局搜索替换，也不要直接编辑 nginx 模板。默认为空，空值按请求的 `Host` 与 `X-Forwarded-Proto` 推导；支持 IP、端口与路径前缀。空、非法或填错均不阻止启动，只在后台提示。改 `PORT` 同理：`render_nginx.py` 会把 `.env` 的端口写进反代上游。
2. 执行 `.venv/bin/python scripts/render_nginx.py`（`install.sh` 与 `start.sh` 也会自动执行），从 `SITE_BASE_URL` 与 `PORT` 生成 `nginx-site.conf`；模板里的 `__MARGUERITE_SERVER_NAME__` 与 `__MARGUERITE_UPSTREAM_PORT__` 是仅有的两个替换点。
3. 在宝塔「网站」添加站点，绑定同一个 `SITE_BASE_URL` 中的域名；网站根目录设置为 `/www/wwwroot/marguerite-site/website`。
4. 不需要 Node、npm 或前端构建。将生成的 `nginx-site.conf` 中对应 `location /api/`、`location ^~ /admin/` 与 `location ^~ /account/` 三段合并到站点配置；根目录与 SSL 由宝塔管理，不要盲目覆盖整个配置。`^~` 用于阻止下面的静态资源正则抢走后台 CSS/JS。

成功时你会看到：`https://你的域名/index.html` 返回官网静态页，`https://你的域名/api/health` 返回 JSON，`https://你的域名/admin/` 显示管理台登录页，`https://你的域名/account/` 显示个人中心登录页。

## 7. SSL 与生产环境变量

1. 在宝塔站点「SSL」签发或上传证书并强制 HTTPS。
2. 只修改 `.env` 中的这一项，并重新生成 nginx 配置：

```dotenv
MARGUERITE_ENV=production
SITE_BASE_URL=https://新域名
COOKIE_SECURE=true
```

`MARGUERITE_ENV=production` 是生产支付安全开关，不要删除或改成 staging/development；否则可能放行仅限演示的 sandbox 支付。

```bash
.venv/bin/python scripts/render_nginx.py
```

3. 重启 Python 项目。

成功时你会看到：浏览器证书有效，后台登录 cookie 带 `Secure`、`HttpOnly`、`SameSite=Lax`。营销邮件中的退订链接使用 `SITE_BASE_URL`。

## 8. 伪静态 / 反向代理

本包不是前端 history 路由 SPA，静态页使用 `try_files $uri $uri/ =404`，无需把所有请求 rewrite 到 `index.html`。仅 `/api/`、`/admin/` 和 `/account/` 反代到 `127.0.0.1:18800`；两个页面入口使用 `^~` 前缀，确保各自的 CSS/JS 不被静态资源正则拦截。上传体积在 nginx 与后端都限制为 200 MiB。

成功时你会看到：不存在的静态文件返回 404；`/api/assets` 返回 JSON；大文件超过限制会被拒绝，而不是 nginx 413 后才到后端。

## 9. 定时备份

宝塔「计划任务」新增 Shell 脚本任务，例如每天 03:20：

```bash
bash /www/wwwroot/marguerite-site/backup.sh
```

脚本按 `.env` 的 `DATABASE_URL` 选方言生成一致性快照：SQLite 走官方 backup API（产物 `site.db`），MySQL 走 `mysqldump --single-transaction`（产物 `site.sql`，需要本机有 `mysql-client`）。随后打包 DB、上传目录、JSON 副本**与 `.env`**，最多保留 7 份。任一步失败都会清掉半成品快照目录并以非零码退出——不会留下一个看起来正常、其实没有库的包。

成功时你会看到：`backup_created=/www/wwwroot/marguerite-site/backups/marguerite-site-....tar.gz retained_max=7 includes=site.db,uploads,data-json,.env`（MySQL 部署时 `includes=site.sql,...`），并且同目录旧备份不超过 7 份。

**`.env` 里有 `ADMIN_TOKEN`、`PRIVACY_SALT` 与 Ed25519 私钥，备份包等同于站点控制权**：只放在与站点同等级权限的位置，不要放进 `website/`、不要上传网盘/仓库、不要贴进日志或工单。

### 9.1 还原步骤（按顺序）

1. `bash stop.sh`，确认输出 `released=true`。
2. 解包到临时目录：`mkdir -p /tmp/mg-restore && tar -xzf backups/marguerite-site-<时间>.tar.gz -C /tmp/mg-restore`。
3. 先留后路：`cp -a .env .env.before-restore`、`cp -a data/site.db data/site.db.before-restore`。
4. 覆盖数据（顺序无关，但必须整组一起）：`cp -a /tmp/mg-restore/site.db data/site.db`、`cp -a /tmp/mg-restore/uploads/. uploads/`、`cp -a /tmp/mg-restore/data-json/. data/`。
   MySQL 部署改用 SQL 文本：`mysql --defaults-extra-file=/etc/marguerite-mysql.cnf marguerite < /tmp/mg-restore/site.sql`（先确认目标库已建好且为空）。
5. 还原密钥与环境：`cp /tmp/mg-restore/.env .env && chmod 600 .env`。
6. 对齐库结构：`.venv/bin/python scripts/migrate.py --export`。
7. 启动并验收：`bash start.sh && bash smoke.sh`（应 7/7）。
8. 清理：`rm -rf /tmp/mg-restore`。

**密钥丢失的后果**：`.env` 不在备份里（或还原时漏掉）就等于换了身份——Ed25519 私钥变了，所有历史授权签名无法验签（只能重新签发）；`PRIVACY_SALT` 变了，既有 IP/UA 摘要与新记录对不上，审计无法串联；`ADMIN_TOKEN` 变了，外部集成全部 401。`bootstrap_auth.py` 只补缺失项，不会找回旧值。

## 10. 验收清单

- [ ] `bash smoke.sh` 为 7/7、exit 0，含真实授权签发与验签。
- [ ] `/admin/` 能用首次启动口令登录，刷新后 session 仍有效。
- [ ] 活动新增/编辑/删除后，`data/campaigns.json` 同步变化；`end <= start` 返回 422。
- [ ] 上传 bundle 后默认为 `public` 且为 `pending`；审核后仍按 `visibility` 校验，私有详情/下载无 entitlement 或缺少 `market.private.*` 时被拒绝。
- [ ] 下载响应带 `Content-Disposition` 与 `X-Content-SHA256`；改坏库内摘要返回 409。
- [ ] SMTP 未配置时发送返回 503 `SMTP_NOT_CONFIGURED`，发送记录写明失败原因。
- [ ] 微信支付未配置时返回 503 `PAYMENT_NOT_CONFIGURED`；填全也只是预留，仍返回 501 `PAYMENT_NOT_IMPLEMENTED`。
- [ ] `bash start.sh` 在端口已被占用时 exit 3 且不启动第二个实例；`server.pid` 等于端口占用者 PID。
- [ ] `bash stop.sh` 输出 `released=true`，之后 `ss -ltnp | grep 18800` 无输出。
- [ ] 备份包含 `.env`：`tar -tzf backups/marguerite-site-*.tar.gz | grep '^.env$'`。

## 11. MySQL 切换路径

应用层已支持 MySQL：`app/db.py` 的 `connect()` 按 `DATABASE_URL` 在 SQLite 与 MySQL 之间切换（MySQL 走 `app/multitenant/db.py` 的连接包装 + `app/sqlcompat.py` 的方言翻译），发布包内带 `scripts/migrate_mysql.py` 与 PyMySQL wheel，生产环境即运行在 MySQL 8.0.46 上。

切换时需要：把 `.env` 的 `DATABASE_URL` 改成 `mysql://user:pass@host:port/dbname`，用 `scripts/migrate_mysql.py` 建库建表，再把既有数据迁过去。**默认安装（`install.sh`）仍然初始化 SQLite**，`backup.sh` 会按 `.env` 自动切到 `mysqldump` 快照。

未覆盖：宝塔面板内的 MySQL 安装与参数调优、MySQL 主从/备份策略、SQLite → MySQL 的在线迁移脚本。

## 12. 明确不在能力范围内

无真实支付交易、无客户端内置付费锁、无 CDN、无多租户、无真实商户号、无默认管理员弱口令；服务端授权激活与签名已提供，客户端验签集成不在本部署包内；SMTP 真实投递需你的邮件服务商参数并另行实测；宝塔 UI、Linux、nginx、域名、SSL 均未在本机验证（MySQL 见 §11：应用层已支持并在生产运行，但本发布包未提供 SQLite → MySQL 的迁移脚本）。
