# Marguerite 官网管理后台实现范式调研

- 调研日期：2026-11-03
- 范围：`fastapi-admin`、SQLAdmin、FastAPI Users、Starlette Admin、Django Admin、Flask-Admin、Supabase Studio、Directus、Appwrite Console、PocketBase Admin UI、NocoDB、Ghost Admin、Plausible、Umami、Listmonk、Hyperswitch、Cal.com，共 17 项。
- 硬约束：单个 FastAPI + SQLite 站点；zip 解压到宝塔后使用；无 Node 构建链、无容器编排、无独立微前端；后台静态资源随服务器分发。
- 证据口径：优先官方文档、官方仓库 README、明确列出的源码文件。未克隆仓库，未做全仓源码审计，未运行这些项目的后台 UI。文中的“未查到”只表示本次查阅的官方资料未证实，不等于断言上游绝对没有该能力。

## 一、结论

1. **本站选择“FastAPI + Jinja2/原生模板 + 现有 `sqlite3` 数据层”，不引入 SQLAdmin。** SQLAdmin 本身可以免 npm 接入 FastAPI，但其 0.32.0 依赖 SQLAlchemy 2；本站当前直接使用 `sqlite3`，并且已有自定义审核、邀请码、邮件、支付占位和导出逻辑。引入它会先增加一层 ORM 与事务语义迁移，不是单纯增加一个 UI 库。[cite:1]
2. **鉴权选择“SQLite 服务端会话 + HttpOnly Cookie + CSRF + 小型 RBAC”，浏览器后台不选 JWT。** JWT 与 RBAC 不是同一层：前者是凭证策略，后者是授权模型。授权四档是产品权益，不能直接当管理员角色。
3. **最值得内化的机制**是：Directus 的 Activity + Revisions、Cal.com 的 actor/action/target/result/source/前后值审计结构、Ghost 的可筛选 History、PocketBase 的预编译资源随单包分发、Appwrite 的“配置未完成就不启用 provider”、Listmonk/Hyperswitch 的明确失败。[cite:8][cite:9][cite:10][cite:15][cite:16][cite:17]
4. **Supabase Studio、Appwrite Console、NocoDB、Plausible 和 fastapi-admin 判为不适用。** 主要原因分别是 Postgres/多服务、Compose/多服务、Node 元数据服务与付费审计、PostgreSQL + ClickHouse，以及 Tortoise ORM + Redis + CDN 资源，而不是 UI 不好看。
5. **本站现有代码已经具备一部分正确方向**：免构建后台、HMAC 签名 Cookie、写操作 CSRF、SMTP/支付未配置错误和两张基础日志表均已存在；本报告建议是在其上补强，不是重做一个后台。此处仅为静态阅读结论，未运行本站测试或真实 SMTP/微信支付。

## 二、三分类表

分类含义：

- **能直接用**：技术上可作为 Python 依赖接入现有 ASGI 应用，使用发行包时不需要 npm；不代表在现有 `sqlite3` 底座上是最终推荐。
- **只能借思路**：不应把产品或运行时接进本站，但其具体机制有明确复用价值。
- **不适用**：部署或数据层硬冲突明显，接入会违背单站 zip 约束；个别失败处理仍可作为外部证据引用。

| 分类 | 项目与地址 | 技术栈与免构建边界 | 鉴权模型 | 扩展方式 | 审计日志做法 | 对本站的判断与具体原因 |
|---|---|---|---|---|---|---|
| 能直接用 | [SQLAdmin](https://github.com/smithyhq/sqladmin) / [文档](https://smithyhq.github.io/sqladmin/) [cite:1] | FastAPI/Starlette + SQLAlchemy 2 + WTForms/Jinja2，Python ≥3.10；pip 包含核心 CSS/JS，普通模板定制免 npm | 可选 `AuthenticationBackend`，基于 session；凭证校验仍由应用完成；另有可选 `AuthorizationBackend` 和组权限 RBAC | `ModelView`、`BaseView + @expose`、动作、模板覆盖 | 0.32.0 有 opt-in CUD 审计；`DBAuditBackend` 需自建表，独立事务且失败不阻断已提交业务变更 | **技术上能接，但本站不选。** 当前不是 SQLAlchemy；审核、发送、支付占位仍需自定义视图，关键审计也不能只依赖其 best-effort CUD 后端 |
| 能直接用 | [Starlette Admin](https://github.com/jowilf/starlette-admin) / [文档](https://jowilf.github.io/starlette-admin/) [cite:2] | Starlette/Jinja2/Tabler，Python ≥3.11，支持 SQLAlchemy 等；核心静态资源随包，但默认模板另加载 `rsms.me` Inter 字体 | `AuthProvider` 用 session 恢复用户；`OAuthProvider` 支持 OAuth2/OIDC；用户与权限仍由应用提供 | `CustomView`、widgets、自定义路由、模板、插件 API、事件订阅 | 官方事件文档以 audit subscriber 为扩展示例；本次未证实内建持久审计表 | **可作 SQLAdmin 替代候选，不是当前最小方案。** 仍需适配数据层；还要本地化字体并自写持久审计 |
| 能直接用（仅鉴权） | [FastAPI Users](https://github.com/fastapi-users/fastapi-users) / [文档](https://fastapi-users.github.io/fastapi-users/latest/) [cite:4] | Python 鉴权库，不是 Admin UI；pip 免 npm；官方已声明 maintenance mode，不再加新功能 | Cookie/Bearer 与 JWT/Database/Redis strategy 可组合；内建 active/verified/superuser 条件，本次未证实通用 RBAC | 用户模型、数据库适配器、认证 backend、路由和依赖 | 功能清单未列业务审计，需要围绕业务路由自写 | **只在需要完整注册用户体系时直接引入。** 本站已有管理员登录，且它不提供 CRUD、审核、统计或审计页面，当前无需增加 |
| 只能借思路 | [Django Admin](https://github.com/django/django) / [文档](https://docs.djangoproject.com/en/stable/ref/contrib/admin/) [cite:5] | Django + Django ORM；发行包与 Python/模板定制免 npm，部署需 `collectstatic` | 内建用户、staff、用户/组权限；默认数据库 session，Cookie 只存 session ID | `ModelAdmin`、`AdminSite`、自定义 view、表单和模板覆盖 | 内建 `LogEntry`，表 `django_admin_log`，记录用户、对象、动作、时间与 `change_message` | **借 `LogEntry`、权限与只读历史视图，不引入 Django。** 引入意味着第二套路由、ORM、迁移、session 与静态资源体系 |
| 只能借思路 | [Flask-Admin](https://github.com/pallets-eco/flask-admin) / [文档](https://flask-admin.readthedocs.io/en/latest/) [cite:6] | Flask/Jinja2/WTForms，支持 SQLAlchemy 等；pip 包含 static，免 npm，但不是 FastAPI/ASGI 组件 | 登录、注册、账户体系由应用提供；用 `is_accessible` 接 Flask-Login/Security 等 | `BaseView + @expose`、ModelView、模板、表单规则、提交前后钩子 | 本次未查到内建持久审计表；可在 `after_model_change`、`after_model_delete` 等钩子写日志 | **只借视图和提交后钩子。** 挂 Flask 会带来第二请求上下文和会话体系，且本站现有流程页仍要自写 |
| 只能借思路 | [Directus](https://github.com/directus/directus) / [官网](https://directus.com) [cite:8] | Node/Express/Knex API + Vue3/Vite/Pinia Studio；官方镜像免本地构建，源码定制需 pnpm/Vite；运行时仍是独立 Node 服务 | Bearer/static token、HttpOnly session cookie、外部 JWT；Role + Policy + Permissions | App/API extensions、npm 包、已构建 `dist` 扩展目录 | 默认 Activity + Revisions；记录用户、时间、IP、UA、变化及完整版本快照，可恢复旧状态 | **重点借审计快照和 Policy 模型。** 不把 Node/Directus 运行时打进 zip；其“官方镜像免构建”不等于“能挂进 FastAPI” |
| 只能借思路 | [PocketBase Admin UI](https://pocketbase.io) / [仓库](https://github.com/pocketbase/pocketbase) [cite:10] | Go + 嵌入式 SQLite；Admin UI 经 Vite 构建后 `go:embed`，官方单二进制免 Go/Node/Docker；改 UI 仍需 npm | 无传统服务端 session；superuser 使用 JWT Bearer，普通记录由 collection API rules 控制，不是完整多级 RBAC | `pb_hooks` JS hooks 或 Go framework；Admin UI 扩展 API 并非稳定通用插件面 | 有 SQLite 请求/应用日志及保留设置；本次未证实 Directus 式对象快照/回滚审计 | **借“预编译静态资源随单包走”的分发方式。** `ui/dist` 是 PocketBase API 专用客户端，直接复制到 FastAPI 并不能用 |
| 只能借思路 | [Ghost Admin](https://github.com/TryGhost/Ghost) / [官网](https://ghost.org) [cite:12] | Node.js + Ember Admin + Bookshelf/Knex；生产通常为 MySQL 8；Ghost-CLI 分发免本地构建，源码定制需 Node/pnpm | Admin 登录使用 HttpOnly session cookie；Admin API key 生成短期 JWT | Handlebars 主题、Content/Admin API、自定义 integrations | Settings → Advanced → History 记录员工对内容、设置、集成、tier/offer 等的变更，支持人员和事件筛选 | **借 History 的筛选与业务对象覆盖，不引入 CMS。** Node + MySQL + Ghost 数据模型均超出小站边界 |
| 只能借思路 | [Umami](https://github.com/umami-software/umami) / [官网](https://umami.is) [cite:14] | Next.js/React/Prisma/PostgreSQL；官方镜像免本地构建，源码需 pnpm build；不是静态 PHP/Python 面板 | 登录返回 Bearer token；可在 Redis 保存服务端认证状态；另有 API key 和 2FA | REST API、API key、可选 MCP；本次未证实通用 Admin UI 插件接口 | 本次未查到专门的对象级管理审计日志 | **只借统计页面的查询维度和空态，不接入运行时。** 下载统计可直接在现有 SQLite 聚合，无需再养 PostgreSQL 与 Node |
| 只能借思路 | [Listmonk](https://github.com/knadh/listmonk) / [官网](https://listmonk.app) [cite:15] | Go + PostgreSQL + 预编译 Web Admin；官方单二进制免构建，源码分发需 Go/Bun；仍需 PostgreSQL | Cookie session，并有 OIDC、2FA、细粒度角色和 API token | REST API、Messenger HTTP webhook | 运行日志不能替代持久对象审计；本次未证实完整后台审计表 | **借 SMTP 池、campaign 和真实发送失败语义。** 它适合独立邮件系统，不适合嵌入 FastAPI + SQLite zip |
| 只能借思路 | [Hyperswitch](https://github.com/juspay/hyperswitch) / [文档](https://docs.hyperswitch.io) [cite:16] | Rust App Server + ReScript Control Center + PostgreSQL/Redis；Compose 分发免本地构建，源码控制端需 Node/npm | secret/admin/publishable/ephemeral API keys 与 Control Center JWT 分用途 | 新 connector 实现 Rust connector traits；另有 SDK/API，不是轻量后台插件 | 对账通过旧版本归档保留不可变轨迹；另有 OpenTelemetry/Loki 等观测，不能等同完整 Admin 审计 | **只借 connector 配置状态和结构化错误码。** 当前连支付通道都没有，引入支付编排、两种基础数据库和控制端明显过度 |
| 只能借思路 | [Cal.com](https://github.com/calcom/cal.com) / [官网](https://cal.com) [cite:17] | 当前仓库为 Cal.diy 社区版；Next.js/tRPC/React/Prisma/PostgreSQL；Docker 或 Node/Yarn 构建 | NextAuth JWT session cookie，支持 credentials/Email/OAuth；API 另有 OAuth/Bearer key | App Store、API v2 | 企业审计含 action、actor、result、source、target、前后值、时间；IP 只存 HMAC，并有专门读权限 | **借审计字段和权限，不引入日程系统。** 审计是企业能力，不能假定所有自托管社区版都具备 |
| 不适用 | [fastapi-admin](https://github.com/fastapi-admin/fastapi-admin) [cite:3] | FastAPI + Tortoise ORM + Redis + Jinja2/Tabler；pip 使用免 npm，但基础模板含 CDN CSS/JS | 随机 token 存 Redis，HttpOnly Cookie 携带；管理员模型由 Tortoise 提供 | Provider、Resource、模板目录 | 当前 v1 所读模型未见内建审计；旧 release 的 admin log 不能外推到重写的 v1 | **判否。** 现有模型要迁 Tortoise，还要新增 Redis；CDN 也削弱 zip 离线可控性 |
| 不适用 | [Supabase Studio](https://github.com/supabase/supabase/tree/master/apps/studio) / [官网](https://supabase.com) [cite:7] | React/Next.js，亦含 TanStack Start/Vite 路径；Docker 镜像免本地构建，源码需 Node/pnpm；依赖 Supabase/Postgres 多服务 | 自托管 Studio 可用 HTTP Basic；应用 Auth 为 JWT + Postgres RLS/API keys | 主要是改源码和 Supabase API；未证实通用 Studio UI 插件面 | Platform Audit 属特定付费团队档；Auth 另有 `auth.audit_log_entries`；自托管默认能力不能按 Cloud 宣传推断 | **判否。** Studio 不是独立通用 CRUD 壳，Compose + Postgres + Auth/Gateway 与单 FastAPI/SQLite 硬冲突 |
| 不适用 | [Appwrite Console](https://github.com/appwrite/appwrite/tree/main/apps/console) / [官网](https://appwrite.io) [cite:9] | 当前 main 为 React 19 + TanStack Start + Vite，Bun 1.4 运行时；自托管镜像免本地构建，定制需 Bun build；完整栈用 Compose | 安全 cookie session、JWT、带 scope API key、Team/Role 资源权限 | Functions、REST/SDK；未证实通用 Console UI 插件面 | Cloud 有 Activity/Audit；自托管能力及保留期须单独核对，不能直接套用 Cloud | **判否。** Console 绑定 Appwrite API，默认多容器且无 SQLite；但其 provider 配置流程值得单独借鉴 |
| 不适用 | [NocoDB](https://github.com/nocodb/nocodb) / [官网](https://nocodb.com) [cite:11] | NestJS/Express/Knex + Nuxt/Vue3；Docker/试用二进制免构建，源码需 Node/pnpm/Nuxt；另有元数据 DB，job queue 可需 Redis | 登录 JWT、API token（`xc-token` 或 Bearer）、Workspace/Base 角色与 token scope | REST/SDK、Webhooks、integrations | Workspace Audit 覆盖数据、Auth、字段和 token；完整能力限 Cloud Scale+ 或有许可证的自托管 Scale+ | **判否。** 会重复引入整套元数据/API/UI，且最相关的审计能力受版本和许可证约束 |
| 不适用 | [Plausible](https://github.com/plausible/analytics) / [CE](https://github.com/plausible/community-edition) [cite:13] | Elixir/Phoenix + React/Tailwind + PostgreSQL + ClickHouse；CE 以 Docker Compose 分发，源码还需 Erlang/Node | 登录 session 可查看和远程注销；Stats API 用团队作用域 Bearer key | Events/Stats API；CE 与商业版 API 能力有差异 | 官方安全页的内部系统访问日志不等于 CE 管理对象审计；本次未证实 CE 内建通用审计 | **判否。** 双数据库与 ClickHouse 运维远超下载统计需求；现有 SQLite 聚合足够先满足本站 |

## 三、当前代码基线对选型的影响

以下只读检查用于避免给出脱离现状的“重写建议”，不代表对当前实现做了完整安全审计或运行验收。

| 已读位置 | 静态事实 | 对决策的影响 |
|---|---|---|
| [db.py](../../server/app/db.py#L14-L18)、[schema.sql](../../server/db/schema.sql#L59-L75) | 数据层直接使用 `sqlite3`；已有 `admin_audit` 与 `email_messages` | SQLAdmin/Starlette Admin 的 SQLAlchemy CRUD 不是零成本复用；应先扩展现有表，而非镜像一套 ORM 模型 |
| [admin_static/index.html](../../server/app/admin_static/index.html) | 已有随服务分发的免构建后台入口 | 不需要为了得到静态 Admin 再引一套前端；Jinja2 可只用于共享布局和服务端数据注入 |
| [auth.py](../../server/app/auth.py#L46-L81) | 当前 Cookie 是带 exp、CSRF 的 HMAC 签名自包含 payload；写操作要求 `X-Admin-CSRF` | 它不是标准 JWT，但同样缺少服务端单点吊销；保留 CSRF 方向，补服务端 session 记录 |
| [extended.py](../../server/app/extended.py#L241-L304) | 支付未配置返回 503，参数齐全但未实现返回 501；SMTP 未配置返回 503 并记录失败 | “未配置不假装成功”的服务端语义已有，不需要推翻；应补 UI 状态、幂等与更完整日志 |
| [schema.sql](../../server/db/schema.sql#L99-L118)、[extended.py](../../server/app/extended.py#L375-L452) | 邀请码有高熵随机值、邮箱绑定、有效期、吊销和 `BEGIN IMMEDIATE` 兑换事务 | 防重复兑换已有基础；后续重点是登录/兑换限流、泛化错误、减少明文邀请码持久化和展示 |

## 四、鉴权与会话的选择

### 4.1 明确选择

**浏览器后台：SQLite 服务端 session + 不透明 session ID Cookie；不采用自包含 JWT。**

- 浏览器只持有高熵随机 session ID；SQLite 保存其哈希、管理员 ID、CSRF 哈希、创建/最后活动/绝对过期时间和吊销时间。登出、改密、权限变化时删除或吊销服务端记录。
- 生产 HTTPS 下 Cookie 使用 `Secure; HttpOnly; SameSite=Lax; Path=/`，不设置 `Domain`，可采用 `__Host-` 前缀；高风险操作要求重新输入口令。OWASP 要求权限级别变化后更新 session ID，并提供 Secure/HttpOnly/SameSite 等 Cookie 防护。[cite:18]
- 保留当前自定义 `X-Admin-CSRF` 的方向，并增加 `Origin` 校验、`Referer` 兜底和 CSRF 轮换；所有状态变更坚持 POST/PUT/PATCH/DELETE，不用 GET。SameSite 只是纵深防御，不是完整 CSRF 方案。[cite:19]
- 可保留“8 小时绝对过期”，再增加较短空闲过期；具体秒数应作为配置和测试项，而不是只写在前端倒计时里。
- JWT 只留给未来独立的机器 API，且应短寿命、限定 audience/scope；不要把浏览器 session 改成 localStorage JWT。FastAPI Users 官方也明确指出 JWT 到期前不能服务端失效，而 Database strategy 可通过删记录吊销。[cite:4]

**授权：小型、显式 RBAC，不上外部 IdP，也不把授权四档当角色。**

- 单管理员阶段只需 `owner`；多人后再增加 `operator`、`reviewer`、`auditor` 等岗位角色。角色到权限的映射默认拒绝，所有 API、下载和自定义动作都在服务端检查，不能只隐藏菜单。
- `license_tiers` 的个人/团队等四档是产品权益；它与管理员的 `owner/reviewer/auditor` 是两张表、两套权限语义，禁止相互推导。
- SQLAdmin 的 `AuthorizationBackend` 可在未来采用该库时复用，但其权限检查不会自动覆盖本站独立 API、导出、SMTP 和支付路由。[cite:1]

### 4.2 失败模式与防线

| 失败模式 | 实际攻击/故障链 | 本站应有的处理 |
|---|---|---|
| 管理员口令泄露 | 弱口令被在线猜测；数据库或备份泄露后离线破解；口令进入异常日志；泄露后旧 session 继续可用 | 登录限流与指数退避、统一登录错误、审计成功/失败、口令只存带盐慢哈希、日志禁止记录口令；改密/泄露时吊销全部 session。现有 PBKDF2 可先做参数基准与升级策略，不必为追新强引依赖；OWASP 首选 Argon2id，也列出其他可接受慢哈希。[cite:20] |
| CSRF | 攻击页诱导浏览器自动带 Cookie 发起审核、改 SMTP、吊销邀请码等写操作 | session 写操作必须校验 synchronizer token 或等效签名 token，并校验 Origin；SameSite=Lax 不能替代 token；GET 不改状态；高敏操作重新认证。[cite:19] |
| 会话固定 | 攻击者让受害者使用攻击者已知 session ID，登录后复用同一 ID | 登录成功、改密、提权都生成全新随机 ID并废弃旧记录；只接受服务端签发的 ID，不从请求参数恢复 session。[cite:18] |
| Cookie/token 被盗与登出失效不完整 | XSS、代理日志或终端泄露复制 token；用户点登出只清浏览器，复制件仍可使用 | HttpOnly、CSP、模板转义、缩短空闲/绝对寿命；服务端删除 session 行；Bearer 自动化 token 与浏览器 session 分开 scope、轮换和吊销 |
| 邀请码被刷或并发兑换 | 低熵码被枚举；不同错误码帮助探测有效码；同一码并发兑换；数据库泄露直接得到全部未使用码 | 至少 128 bit 随机、只存哈希和必要末位、一次性/有效期/邮箱绑定、原子条件更新或 `BEGIN IMMEDIATE`；按 IP/邮箱/设备限流、泛化兑换错误、审计不记原码；管理列表默认不全量展示原码 |
| RBAC 与权益混淆 | 把“企业版/高档授权”误当管理员权限，或只在前端隐藏审核按钮 | 产品 tier 与 admin role 分离；每个服务端路由独立鉴权，默认 deny；审计 `denied`，定期做跨角色越权测试 |

## 五、审计日志与邮件发送记录的最小表结构

本站已经有基础表，因此以下是**目标最小结构**，不是要求另建一套平行日志。`detail_json` 只存白名单字段和必要前后值；密码、SMTP 密码、API v3 key、私钥、完整 session、邀请码原码和邮件正文一律不入日志。

### 5.1 `admin_audit`

| 字段 | SQLite 类型与约束 | 用途 |
|---|---|---|
| `id` | `INTEGER PRIMARY KEY AUTOINCREMENT` | 稳定游标与严格先后次序 |
| `at` | `TEXT NOT NULL` | 带时区 ISO8601 时间；全表统一 UTC 或既有 `+08:00` 口径 |
| `actor_id` | `TEXT NULL` | 服务端从 session 得出的管理员 ID；system/anonymous 可为空 |
| `request_id` | `TEXT NOT NULL` | 串联同一请求的 API、审计和邮件记录 |
| `action` | `TEXT NOT NULL` | 稳定动词，如 `campaign.update`、`smtp.test`、`invite.redeem` |
| `target_type` | `TEXT NOT NULL` | `campaign`、`asset`、`smtp`、`payment` 等 |
| `target_id` | `TEXT NULL` | 对象主键；系统级动作可为空 |
| `result` | `TEXT NOT NULL` | `success` / `failure` / `denied`，不要只记成功 |
| `source` | `TEXT NOT NULL` | `admin_ui` / `api` / `system` |
| `ip_hash` | `TEXT NULL` | 带服务端秘密的 HMAC；不存原始 IP，参考 Cal.com。[cite:17] |
| `error_code` | `TEXT NULL` | 稳定机器码，如 `SMTP_NOT_CONFIGURED` |
| `detail_json` | `TEXT NOT NULL DEFAULT '{}'` | 脱敏后的原因、变更字段、必要 before/after；应用层保证合法 JSON |

最小索引：

```sql
CREATE INDEX idx_admin_audit_at_id
  ON admin_audit (at DESC, id DESC);
CREATE INDEX idx_admin_audit_target
  ON admin_audit (target_type, target_id, at DESC, id DESC);
CREATE INDEX idx_admin_audit_actor
  ON admin_audit (actor_id, at DESC, id DESC);
CREATE INDEX idx_admin_audit_request
  ON admin_audit (request_id);
```

约束：本地业务写与审计写应在**同一事务**提交；审计表只追加，不提供更新/删除 API。SQLAdmin 的 `DBAuditBackend` 是独立事务、best-effort，适合参考其字段映射，却不能替代支付、审核、改 SMTP 等关键动作的强一致审计。[cite:1]

### 5.2 `email_messages`

| 字段 | SQLite 类型与约束 | 用途 |
|---|---|---|
| `id` | `INTEGER PRIMARY KEY AUTOINCREMENT` | 记录 ID |
| `at` | `TEXT NOT NULL` | 创建发送尝试的时间 |
| `completed_at` | `TEXT NULL` | 收到 SMTP 成功或异常的时间 |
| `request_id` | `TEXT NOT NULL` | 与 `admin_audit.request_id` 对账 |
| `idempotency_key` | `TEXT NOT NULL` | 同一逻辑发送重试时复用，防止重复邮件 |
| `type` | `TEXT NOT NULL` | 模板/业务类型，如 `review_notification`、`invite` |
| `recipient` | `TEXT NOT NULL` | 单行一个收件人，规范化小写 |
| `result` | `TEXT NOT NULL CHECK (...)` | `sending` / `sent` / `failed`；未配置而拒绝的 API 尝试记 `failed` |
| `provider_message_id` | `TEXT NULL` | SMTP/provider 返回的 ID；没有就保持空，不伪造 |
| `error_code` | `TEXT NULL` | `SMTP_NOT_CONFIGURED`、`SMTP_SEND_FAILED`、`EMAIL_NOT_SUBSCRIBED` 等 |
| `failure_reason` | `TEXT NOT NULL DEFAULT ''` | 脱敏、截断的异常类别或诊断，不包含密码和邮件正文 |

最小索引：

```sql
CREATE INDEX idx_email_messages_status_at
  ON email_messages (result, at DESC, id DESC);
CREATE INDEX idx_email_messages_recipient_at
  ON email_messages (recipient, at DESC, id DESC);
CREATE INDEX idx_email_messages_request
  ON email_messages (request_id);
CREATE UNIQUE INDEX idx_email_messages_idempotency_recipient
  ON email_messages (idempotency_key, recipient);
```

发送前插入 `sending`，SMTP 返回后更新为 `sent/failed`。这里的 `sent` 只能解释为“SMTP 服务器已接受”，不能展示为“对方已收到”；崩溃后遗留的 `sending` 是结果未知，不应未经对账自动重发。当前表已有 `at/type/recipient/result/failure_reason`，最小演进重点是补 `request_id`、幂等键、完成时间、稳定错误码和索引。

## 六、“未配置就不假装成功”的真实参考

### 6.1 外部项目的已核机制

| 项目 | 已核行为与位置 | 可借点 | 证据边界 |
|---|---|---|---|
| Appwrite | 自托管邮件文档规定 `_APP_SMTP_HOST` 默认为空，空字符串会禁用服务端全部邮件发送；Messaging SMTP 文档规定 provider 先保存，**配置完成前不会启用**。[cite:9] | 把“已保存草稿”和“已启用”拆成两个状态；配置未完成时不能进入真实发送 | 官方文档证据；未点击 Console。Console README 还明确 self-hosted profile 会关闭 billing 等 Cloud-only 页面，可借作能力空态，但不是 SMTP 按钮实测 |
| Listmonk | [`internal/messenger/email/email.go`](https://raw.githubusercontent.com/knadh/listmonk/master/internal/messenger/email/email.go) 的 `Push()` 在 SMTP 池为空时返回 `no SMTP servers available for messenger %q`。[cite:15] | 没有可用 SMTP 就走真实 error，不生成成功记录 | 已读该源码；未追踪所有 HTTP 映射，因此不写死它一定返回某个 HTTP 状态码 |
| Hyperswitch | [`api_error_response.rs`](https://raw.githubusercontent.com/juspay/hyperswitch/main/crates/hyperswitch_domain_models/src/errors/api_error_response.rs) 将 `MerchantConnectorAccountNotFound` 定义为 `HE_02`；官方错误表给 `HE_02` HTTP 404 / `object_not_found`。`IncorrectConnectorNameGiven` 为 `HE_04`，无效 connector config 另有 `IR_30` HTTP 400。[cite:16] | 区分“没有连接器”“名称/连接器不可用”“配置无效”，给稳定机器码和可执行修正建议 | 只证明这些路径，不能泛化为所有零 connector 请求或 Control Center UI |
| Cal.com（反例） | 所读邮件代码在未配置 Resend/`EMAIL_SERVER` 时回退 `/usr/sbin/sendmail`，发送实现又可能只打印 Nodemailer 错误。[cite:17] | 不把隐式回退和“已调用发送函数”当作可观察成功 | 仅作反例；未运行其部署，不声称每次都会吞错 |

### 6.2 本站已有的对应实现

静态阅读显示，本站已经实现与上述方向一致的两条服务端路径：

- SMTP 缺 host/port/from 时，先写入 `failed / SMTP_NOT_CONFIGURED`，再返回 **503 `SMTP_NOT_CONFIGURED`**；SMTP 异常返回 **502 `SMTP_SEND_FAILED`**。[extended.py](../../server/app/extended.py#L257-L304)
- 微信支付参数不全返回 **503 `PAYMENT_NOT_CONFIGURED`**；参数齐全但仍是占位实现时返回 **501 `PAYMENT_NOT_IMPLEMENTED`**，并显式暴露 `mode = placeholder_only`。[extended.py](../../server/app/extended.py#L215-L249)
- 对应测试源码已经覆盖这两条路径，但本次**没有运行测试**，因此只陈述“代码与测试用例存在”，不陈述“测试通过”。[test_admin_extended.py](../../server/tests/test_admin_extended.py#L80-L106)

### 6.3 后台 UI 应呈现的状态

| 场景 | UI 空态/按钮与说明 | API | 记录 |
|---|---|---|---|
| SMTP 未配置 | 状态卡显示“未配置”；“发送测试”禁用，旁边写“先填写 SMTP 主机、端口和发件地址；当前不会发送邮件” | 即使绕过 UI，也返回 503 `SMTP_NOT_CONFIGURED` | 只有实际调用发送 API 才记 `failed + SMTP_NOT_CONFIGURED`；禁用按钮本身不制造失败日志 |
| SMTP 已配置但未验证 | 显示“已保存，尚未验证”；允许发送真实测试邮件，成功后只写“SMTP 已接受” | 网络/认证失败返回 502，不能把保存配置当测试成功 | 保存配置与发送结果是两类审计；均脱敏 |
| 微信支付参数不全 | 显示“参数预留，未完整配置”；下单按钮禁用并说明“不会创建支付订单” | 503 `PAYMENT_NOT_CONFIGURED` | 记录配置变更和伪造下单尝试，不记录 API v3 key/证书内容 |
| 微信支付参数齐全但功能未实现 | 显示“参数已保存 / 支付不可用”；下单按钮仍禁用，说明“当前版本未接入微信支付交易” | 501 `PAYMENT_NOT_IMPLEMENTED`，直到真实交易链路上线 | `configured=true` 绝不能被 UI 解释为 `available=true`；不得出现成功订单或成功 toast |

## 七、最小依赖方案建议

### 7.1 决策：保留 FastAPI + Jinja2/原生模板，不引入 SQLAdmin

建议依赖边界保持在：**FastAPI + 现有 `sqlite3` + Jinja2（仅在需要共享布局时）+ 现有静态 CSS/JS + Python 标准库 SMTP**。不新增 SQLAlchemy、WTForms、Redis、Node、外部 IdP 或独立 BaaS。

理由不是“自写一定更好”，而是当前代码事实改变了成本：

1. **数据层复用优先。** 现有连接、迁移、事务和查询全部直接围绕 `sqlite3`；SQLAdmin 的硬依赖是 SQLAlchemy 2。为其建立模型镜像会带来字段约束、迁移和事务边界的双维护。[cite:1]
2. **现有后台已经不是空白。** 免构建静态页、认证、CSRF、审核、邀请码、SMTP、支付占位和日志表都存在。此时换库的净收益主要是通用列表/表单，而不是从零获得整个后台。
3. **核心页面是工作流，不只是 CRUD。** 资产审核、申请审核、邀请码发放、SMTP 测试、下载统计和支付能力状态都需要自定义服务端动作。即便采用 SQLAdmin，也仍要用 `BaseView`/自定义路由实现这些部分。[cite:1]
4. **Jinja2 不等于重写全部页面。** 可以只抽共享 layout、导航、状态卡和表单片段；交互较少的页面服务端渲染，现有无构建 JS 继续处理必要异步动作，不引入 npm。

如果未来另一条数据线已经独立迁到 SQLAlchemy 2，且大部分页面变成标准 CRUD，再重新评估 SQLAdmin；那是数据层变化后的新决策，不是当前缺口。

### 7.2 如果现在改选 SQLAdmin，将来改 Admin 页面要付的代价

| 代价 | 具体表现 |
|---|---|
| ORM 与迁移绑定 | 每个 campaign、tier、asset、application、invite、audit、email 模型都要维护 SQLAlchemy 映射；现有 SQL、`BEGIN IMMEDIATE`、导出副作用和约束要重新验证，不能只做 `@property` 包装 |
| 自定义页面升级成本 | SMTP、审核、统计、支付页面会依赖 SQLAdmin 的模板 block、路由名、表单上下文和静态资源版本；上游升级后需要逐页回归，深度定制时可能长期覆盖大段模板 |
| 业务逻辑仍然自写 | `ModelView` 不会自动提供邀请码原子兑换、SMTP 测试、微信支付占位、申请状态机或下载统计；自定义动作仍需认证、CSRF、权限和审计 |
| 审计覆盖错觉 | 内建 CUD 审计只覆盖 Admin 内 create/update/delete，且数据库后端独立事务、失败不阻断业务；独立 API 和关键动作仍须统一审计服务，不能只看 SQLAdmin 日志就宣称全量覆盖 |
| 安全边界仍归本站 | `AuthenticationBackend` 只给接入点，口令校验、session 吊销、CSRF、限流和独立 API 权限仍是应用责任；采用库不等于这些自动完成 |
| 退出成本 | 将来移出库时，数据可留在 SQLAlchemy，但 ModelView 配置、模板覆盖、动作路由、权限适配和 Admin 测试都要重写；锁定主要在 Admin 代码，不在数据库文件 |

## 八、明确不适用项

| 不适用类别 | 涉及项目 | 判否理由 |
|---|---|---|
| Node/Bun/Next/Nuxt 运行时或独立前端服务 | Supabase Studio、Directus、NocoDB、Ghost、Umami、Cal.com；Hyperswitch Control Center 也属此类 | “官方镜像免本地构建”只消除构建步骤，不消除 Node/Bun 运行时、专属 API 和升级链；均不应进入本站 zip |
| Docker Compose、多服务或额外重型数据库 | Supabase、Appwrite、Plausible、Hyperswitch；Listmonk 需 PostgreSQL | 与“宝塔解压单站、SQLite、无容器编排”直接冲突；为了几个后台页面引入整套系统不成比例 |
| 强制第二 ORM/第二 Web 框架/Redis | fastapi-admin；Django Admin、Flask-Admin 也不嵌入 | fastapi-admin 要 Tortoise + Redis；Django/Flask 要各自应用上下文。现有 `sqlite3` 与 FastAPI 流程不应为 UI 迁移 |
| 关键能力受 Cloud/付费许可证约束 | NocoDB Audit、Supabase Platform Audit、Cal.com Audit；Appwrite Cloud/self-hosted 差异 | 不能把付费或 Cloud 功能写成自托管 zip 的既有能力；需要的审计字段应在自己 SQLite 中最小实现 |
| 需要 Kubernetes 的方案 | 本次未发现上述项目在最基本官方自托管路径中一律强制 Kubernetes | 不拿 Kubernetes 当虚假否决理由；但任何只能经 Kubernetes 发行的后续候选应直接排除 |
| 需要外部 IdP 的方案 | 本次所查项目的 OIDC/OAuth 多为可选，不应误判为硬依赖 | 本站不采用“必须外部 IdP 才能登录”的方案；可选 OIDC 不构成引入理由，本地 session 已足够 |

## 九、未验证项与限制

1. **未运行任何被调研产品的后台，也未做浏览器点击验证。** 因此除了 Appwrite 官方 README 明确写到关闭 Cloud-only 页面、官方文档明确写到 provider 配置完成前不启用外，不声称已验证某个按钮的实际禁用样式、空态截图或响应式表现。
2. **未克隆仓库、未做全仓审计。** 技术栈主要来自官方 README、`package.json`/`pyproject.toml` 和文档；源码结论只覆盖文中明确链接的文件。多数项目的“未查到内建审计”不是“证明没有审计”。
3. **Flask-Admin 文档站在主线复核时返回安全验证页。** 该行依据官方仓库/README 与已取得的官方文档信息，未独立通读全部 API 文档；未读其完整模型实现源码。
4. **版本边界：** SQLAdmin 结论对应当日 main/0.32.0 文档，Starlette Admin 对应当日 main 文档；Cal.com 当前仓库已显示 Cal.diy 社区版。实施时应锁定版本并复核变更日志，不能用旧文章覆盖新行为。
5. **商业能力边界：** Supabase、NocoDB、Cal.com 的审计有套餐/版本限制；Appwrite Cloud 与自托管能力不能混写。报告没有把这些能力当作本站可免费复用的现成模块。
6. **本站仅静态阅读，未运行测试。** 未执行 `server` 测试套件，未启动后台，未发真实 SMTP，未连接微信支付，也未验证现有 zip 在宝塔中的安装过程。现有测试文件被用来说明覆盖意图，不被当作通过证据。
7. **未做性能测量。** 没有比较 SQLAdmin 与自写模板的首屏时间、查询数或 zip 体积；选型依据是依赖和迁移成本，不是未经验证的性能数字。

## Sources

[cite:1] SQLAdmin 官方资料：[仓库与文档](https://smithyhq.github.io/sqladmin/)、[Authentication](https://smithyhq.github.io/sqladmin/authentication/)、[Authorization](https://smithyhq.github.io/sqladmin/authorization/)、[Custom Views](https://smithyhq.github.io/sqladmin/writing_custom_views/)、[Audit Logging](https://smithyhq.github.io/sqladmin/cookbook/audit_logging/)、[`pyproject.toml`](https://raw.githubusercontent.com/smithyhq/sqladmin/main/pyproject.toml)、[`base.html`](https://raw.githubusercontent.com/smithyhq/sqladmin/main/sqladmin/templates/sqladmin/base.html)。

[cite:2] Starlette Admin 官方资料：[仓库](https://github.com/jowilf/starlette-admin)、[Auth](https://jowilf.github.io/starlette-admin/user-guide/auth/)、[Custom Views](https://jowilf.github.io/starlette-admin/user-guide/custom-views/)、[Plugins](https://jowilf.github.io/starlette-admin/advanced/plugins/)、[Events](https://jowilf.github.io/starlette-admin/advanced/events/)、[`base.html`](https://raw.githubusercontent.com/jowilf/starlette-admin/main/starlette_admin/templates/base.html)、[`pyproject.toml`](https://raw.githubusercontent.com/jowilf/starlette-admin/main/pyproject.toml)。

[cite:3] fastapi-admin 官方资料：[仓库](https://github.com/fastapi-admin/fastapi-admin)、[`pyproject.toml`](https://raw.githubusercontent.com/fastapi-admin/fastapi-admin/dev/pyproject.toml)、[Redis + Cookie 登录](https://raw.githubusercontent.com/fastapi-admin/fastapi-admin/dev/fastapi_admin/providers/login.py)、[基础模板](https://raw.githubusercontent.com/fastapi-admin/fastapi-admin/dev/fastapi_admin/templates/base.html)、[当前模型](https://raw.githubusercontent.com/fastapi-admin/fastapi-admin/dev/fastapi_admin/models.py)。

[cite:4] FastAPI Users 官方资料：[首页与维护声明](https://fastapi-users.github.io/fastapi-users/latest/)、[Transport + Strategy](https://fastapi-users.github.io/fastapi-users/latest/configuration/authentication/)、[Cookie](https://fastapi-users.github.io/fastapi-users/latest/configuration/authentication/transports/cookie/)、[JWT](https://fastapi-users.github.io/fastapi-users/latest/configuration/authentication/strategies/jwt/)、[Current User](https://fastapi-users.github.io/fastapi-users/latest/usage/current-user/)。

[cite:5] Django 官方资料：[Admin](https://docs.djangoproject.com/en/stable/ref/contrib/admin/)、[Auth](https://docs.djangoproject.com/en/stable/topics/auth/default/)、[Sessions](https://docs.djangoproject.com/en/stable/topics/http/sessions/)、[Static Files](https://docs.djangoproject.com/en/stable/ref/contrib/staticfiles/)、[`LogEntry`](https://raw.githubusercontent.com/django/django/stable/5.2.x/django/contrib/admin/models.py)。

[cite:6] Flask-Admin 官方资料：[仓库](https://github.com/pallets-eco/flask-admin)、[文档](https://flask-admin.readthedocs.io/en/latest/)、[Authorization](https://flask-admin.readthedocs.io/en/latest/introduction/#authorization-permissions)、[ModelView hooks](https://flask-admin.readthedocs.io/en/latest/api/mod_model/)、[包内 static](https://github.com/pallets-eco/flask-admin/tree/master/flask_admin/static)。

[cite:7] Supabase 官方资料：[Studio](https://github.com/supabase/supabase/tree/master/apps/studio)、[`package.json`](https://raw.githubusercontent.com/supabase/supabase/master/apps/studio/package.json)、[Self-hosting](https://supabase.com/docs/guides/self-hosting/docker)、[Auth](https://supabase.com/docs/guides/auth)、[Platform Audit](https://supabase.com/docs/guides/security/platform-audit-logs)、[Auth Audit](https://supabase.com/docs/guides/auth/audit-logs)。

[cite:8] Directus 官方资料：[仓库](https://github.com/directus/directus)、[`app/package.json`](https://raw.githubusercontent.com/directus/directus/main/app/package.json)、[Tokens/Cookies](https://directus.com/docs/guides/auth/tokens-cookies)、[Self-hosting Requirements](https://directus.com/docs/self-hosting/requirements)、[Accountability](https://directus.com/docs/guides/data-model/collections#accountability)、[Extensions](https://directus.com/docs/self-hosting/including-extensions)。

[cite:9] Appwrite 官方资料：[Console README](https://raw.githubusercontent.com/appwrite/appwrite/main/apps/console/README.md)、[REST Auth/Roles](https://appwrite.io/docs/rest)、[Audit Logs](https://appwrite.io/docs/advanced/security/audit-logs)、[Installation](https://appwrite.io/docs/advanced/self-hosting/installation)、[Email Delivery](https://appwrite.io/docs/advanced/self-hosting/configuration/email)、[Messaging SMTP](https://appwrite.io/docs/products/messaging/smtp)。

[cite:10] PocketBase 官方资料：[官网](https://pocketbase.io)、[仓库](https://github.com/pocketbase/pocketbase)、[Authentication](https://pocketbase.io/docs/authentication/)、[API Rules](https://pocketbase.io/docs/api-rules-and-filters/)、[JS Logging](https://pocketbase.io/docs/js-logging/)、[`ui/embed.go`](https://raw.githubusercontent.com/pocketbase/pocketbase/master/ui/embed.go)、[`ui/src/pb.js`](https://raw.githubusercontent.com/pocketbase/pocketbase/master/ui/src/pb.js)。

[cite:11] NocoDB 官方资料：[仓库](https://github.com/nocodb/nocodb)、[`nc-gui/package.json`](https://raw.githubusercontent.com/nocodb/nocodb/develop/packages/nc-gui/package.json)、[Self-hosting](https://nocodb.com/docs/self-hosting/installation/docker)、[Environment Variables](https://nocodb.com/docs/self-hosting/environment-variables)、[Workspace Audit](https://nocodb.com/docs/product/workspaces/workspace-audit)、[API Tokens](https://nocodb.com/docs/product/account-settings/api-tokens)、[Roles](https://nocodb.com/docs/product-docs/roles-and-permissions/roles-permissions-overview)。

[cite:12] Ghost 官方资料：[仓库](https://github.com/TryGhost/Ghost)、[Source Install](https://docs.ghost.org/install/source)、[Production Install](https://docs.ghost.org/install/ubuntu)、[Admin API Auth](https://docs.ghost.org/admin-api)、[History Log](https://ghost.org/help/history/)。

[cite:13] Plausible 官方资料：[仓库](https://github.com/plausible/analytics)、[Community Edition](https://github.com/plausible/community-edition)、[Login Sessions](https://plausible.io/docs/login-management)、[Stats API](https://plausible.io/docs/stats-api)、[Security](https://plausible.io/security)。

[cite:14] Umami 官方资料：[仓库](https://github.com/umami-software/umami)、[API Authentication](https://umami.is/docs/api/authentication)、[登录源码](https://raw.githubusercontent.com/umami-software/umami/master/src/app/api/auth/login/route.ts)。

[cite:15] Listmonk 官方资料：[仓库](https://github.com/knadh/listmonk)、[Developer Setup](https://listmonk.app/docs/developer-setup/)、[API/Permissions](https://listmonk.app/docs/apis/apis/)、[Configuration](https://listmonk.app/docs/configuration/)、[`email.go`](https://raw.githubusercontent.com/knadh/listmonk/master/internal/messenger/email/email.go)。

[cite:16] Hyperswitch 官方资料：[仓库](https://github.com/juspay/hyperswitch)、[Docker Setup](https://docs.hyperswitch.io/hyperswitch-open-source/readme-1/unified-local-setup-using-docker)、[Authentication](https://api-reference.hyperswitch.io/essentials/authentication)、[Error Codes](https://api-reference.hyperswitch.io/essentials/error_codes)、[`api_error_response.rs`](https://raw.githubusercontent.com/juspay/hyperswitch/main/crates/hyperswitch_domain_models/src/errors/api_error_response.rs)、[Reconciliation Audit Trail](https://docs.hyperswitch.io/about-hyperswitch/payments-modules/reconciliation-product/how-reconciliation-works)。

[cite:17] Cal.com 官方资料：[仓库](https://github.com/calcom/cal.com)、[Self-hosting](https://cal.com/docs/self-hosting/installation)、[NextAuth 配置](https://raw.githubusercontent.com/calcom/cal.com/main/packages/features/auth/lib/next-auth-options.ts)、[Audit Logs](https://cal.com/docs/developing/guides/audit-logs.md)、[邮件 transport 选择](https://raw.githubusercontent.com/calcom/cal.com/main/packages/lib/serverConfig.ts)、[邮件发送实现](https://raw.githubusercontent.com/calcom/cal.com/main/packages/emails/templates/_base-email.ts)。

[cite:18] OWASP：[Session Management Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html)。

[cite:19] OWASP：[Cross-Site Request Forgery Prevention Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Cross-Site_Request_Forgery_Prevention_Cheat_Sheet.html)。

[cite:20] OWASP：[Password Storage Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html)。
