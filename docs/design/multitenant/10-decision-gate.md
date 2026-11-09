# 10 · 运行接线审计、两套权威模型裁决与计量/PG 合并设计

日期：2026-11-06。**本文是监理审计与“计量四态 / 本机无 PG”要求的单一合并入口。用户已拍板选 C 作为登录、支付、配额的唯一交易权威；Q 的质量标定、回执、部署证据与 Device Code 已按独立 `mtq_` 边界移植。PostgreSQL 能力仍未实机验证，公网上线不在本次证据范围内。**

## 1. 主应用挂载审计（已核实）

### 1.1 拍板前事实（初次审计）

- `server/app/main.py:438-440` 只有 `extended_router`、`license_router` 与 `/admin` 静态挂载，没有 `app.multitenant.api.router`。
- `server/scripts/migrate.py` 没有调用 `app.multitenant.db.migrate_connection`；`git diff -- server/app/main.py server/scripts/migrate.py server/app/config.py` 无输出。
- `server/app/multitenant/api.py` 已存在候选路由，但源码树中存在 router 不等于 ASGI 进程能访问它。
- 全 `server/app` 检索 `/api/v1`，命中只在候选包内部的邮件/支付 URL 生成器；现有路由没有 `/api/v1` 前缀冲突。
- 因而监理结论**属实**：现在真实进程走不到候选多租户能力。此前通过的 19 项非 HTTP 测试只证明候选服务/SQLite 行为，不能证明主应用已接线。

### 1.2 为什么没挂

新代码先放在新增包，避免覆盖工作区大量并发改动。入口接线曾安排为独立子任务，但该子任务没有形成入口文件 diff；主会话复核时也未把“文件存在”当成“已挂载”。现在新增“两套模型先拍板”的约束，因此在裁决前**冻结挂载和权威迁移**，不自行把候选方案变成生产事实。此处没有商户密钥或域名导致的技术阻塞。

### 1.3 已实施的最小挂载点与影响

核心挂载/迁移改动仅限两处现有文件，配套运行时配置见 §6；不重写现有接口：

1. `server/app/main.py::create_app`：在 `include_router(extended_router)` / `include_router(license_router)` 之后、`app.mount('/admin',...)` 之前，加入 `from .multitenant.api import router as multitenant_router` 与 `app.include_router(multitenant_router,prefix='/api/v1')`。
2. `server/scripts/migrate.py::migrate`：在现有 SQLite 同一事务中调用 `migrate_connection(connection)`，使老 schema、候选 schema、seed 任一失败一起回滚。PostgreSQL 使用候选包自己的迁移入口，不把现有 SQLite-only 老 schema 假装成 PG 可迁移。

影响边界：现有 `/api/*` 路由、后台 `/admin/`、静态站与签名授权路径不变；新增 `/api/v1/*` 无已知冲突；新表统一 `mt_` 前缀，不修改旧表。挂载后会新增公开注册/登录和沙箱回调面，必须在测试环境启用沙箱、生产默认拒绝真实 provider，不可把沙箱当真实支付。

回退方式（不用 git restore/checkout，不碰其他会话）：编辑移除上述 import/include 与迁移调用即可，旧路由恢复原状；新增 `mt_` 表保留不删，避免破坏性回退。候选包保留为不可达代码，不宣称能力存在。

## 2. 两套模型的直接对照

### 2.1 命名与证据

- **方案 Q：质量守恒 / HarnessMM 模型**。`docs/design/multitenant-v1.sql` + `docs/design/2026-11-06-multitenant-quality-harness.md`。本次重新执行 `python scripts/verify_multitenant_ddl.py`，SQLite **33/33 PASS、exit 0**，覆盖 I1/I2/I3/I4、基线与 append-only。
- **方案 C：官网交易控制面模型**。`server/app/multitenant/migrations/001_init.sql` + 同包服务。当前 19 项非 HTTP 测试通过，覆盖组织/成员、支付、配额、四态、退款与审计；未挂主应用，PG 未验证。

### 2.2 字段与边界

| 维度 | 方案 Q（质量守恒） | 方案 C（交易控制面） |
|---|---|---|
| 租户 | `tenants(tenant_id,plan_code,status)`；`identities` 直接带一个 `tenant_id` 与 role，用户默认单租户（SQL:19-39） | `mt_users`、`mt_orgs`、`mt_memberships(org_id,user_id,role)`，用户可属于多个 org，角色实时裁决（001:1-25） |
| 登录 | `auth_sessions` 带 `device_code_hash`、exp/revoked，适合 OIDC/Device Code（SQL:41-49）；没有密码、邮箱验证、找回、登录限流字段 | scrypt 口令、HttpOnly 双 token、refresh 旋转、CSRF、设备会话、限流、邮件 token/投递快照（001:27-69） |
| 资源隔离 | 文档提出 tenant→workspace→user 与 RLS 注释，但 DDL 没有 workspace/membership/共享白名单表 | org 谓词 + `mt_resources` + `mt_resource_shares`；公共资产/社区 EDG 白名单（001:71-89） |
| 权益 | feature_key、enabled、rollout_pct、source/expires，适合灰度与功能开关（SQL:66-76） | 计划版本、来源订单、有效期/active/revoked，适合支付发货与退款（001:155-166） |
| 订单支付 | `subscriptions` 只有 period/status/payment_ref（SQL:51-63）；无订单状态机、provider 事件、幂等键、回调验签、退款表 | plans/campaigns/orders/payment_events；金额 minor units、回调快照、事件唯一约束、full refund（001:91-153） |
| 配额 | 每行保存 actor budget/used、saved、verification budget/spent；I3 `verification_spent<=verification_budget<=saved_tokens`（SQL:79-92） | token/EDG 独立 signed delta + 余额快照、软/硬限、UTC 日/周/月周期、并发条件扣减、退款冲正（001:168-200） |
| 计量 | `reuse_audit` 有 ExactHit/SemanticHit/CallbackBypass、verdict、token_saved；`quality_receipts` 有 verifier/ΔQ/部署证据 | `mt_quota_ledger` 仅 METERED；`mt_metering_ledger` 四态、可空 usage/saved、host 分母、traffic_class、checkpoint 幂等（001:183-219） |
| 质量约束 | 强项：I1 部署、I2 质量、I3 再投资、I4 实测标定；calibration_baselines/quality_receipts/deployment_actions（SQL:95-182） | 当前只保证计量/计费诚实，不含 Q 的质量闸门与标定基线 |
| 审计 | reuse_audit + append-only 质量/基线/账本 | 统一 `mt_audit_log` 记录价格、活动、调额、支付、成员、资源与系统动作（001:221-237） |
| PG | 文件尾部只有 RLS 注释示例，未执行 PG | 共同 DDL + SQLite/PG 方言触发器适配；未执行 PG；有显式隔离验证入口 |

### 2.3 迁移代价

**选 Q 的代价：高（交易侧重建）**

1. `identities.tenant_id` 需拆成 user + membership，迁移单租户用户且处理多 org 角色。
2. 新增 orders/payment_events/plans、资源白名单、密码/邮件/限流、统一审计。
3. 现有 `quota_ledger` 是不可变累计观测行，不是 signed delta；必须新增余额快照与可结算流水，或把所有结算重写为“由累计行求差”。退款、并发扣减和跨周期回收不能用当前 CHECK 直接完成。
4. `token_saved DEFAULT 0 NOT NULL` 与 reuse_audit 必须增加可空语义和四态，否则会把 UNMETERED 写成 0。
5. 可原样保留 Q 最有价值的 calibration/quality/deployment 三族表与 33 项 DDL 约束。

**选 C 的代价：中（质量/离线侧增量接入）**

1. 保留交易、四态与支付原子事务；把 Q 的 calibration_baselines、quality_receipts、deployment_actions、reuse_audit 作为质量模块移植为 `mt_quality_*`，tenant_id 映射 org_id。
2. 不引入第二份“配额真相源”。Q 的 Actor/验证预算若需要，另立非计费 `quality_budget_ledger`，不能和 mt_quota_ledger 互算余额。
3. Q 的 feature 灰度可拆为 `mt_feature_entitlements`，避免和支付来源 `mt_entitlements` 混义。
4. Device Code、离线 outbox、冲突对账需要新增；不能把 Cookie 会话直接当桌面离线授权。

### 2.4 对离线可用的影响

| 项 | Q | C |
|---|---|---|
| 本地 MIT 内核 | 明确本地优先，离线不锁执行 | 同样不新增客户端付费锁，本地执行不受影响 |
| 桌面登录 | Device Code 更自然 | 浏览器 Cookie 适合官网，不足以覆盖桌面 Device Code |
| 离线配额/节省 | 已有“本地 append-only、联网幂等对账”的设计语义 | 当前只有服务端权威账本；离线 cloud 结算/冲突对账尚未实现 |
| 质量凭证 | 离线标定、版本绑定与 verifier 语义完整 | 需移植 Q，不能凭计量四态自称质量守恒 |
| 断网风险 | 冲突仲裁仍有未决项，不能假称已解决 | 断网不放宽本地能力；云端配额不能离线伪造，也不提供离线云端额度承诺 |

### 2.5 哪套接 HarnessMM 四态更顺

**C 更顺。** 四态已经在同一张只追加观测账本中：非 METERED 不扣费，UNMETERED 为 NULL/未知，usage 与 saved 分列，生产分母为 host_known_model_tool_rounds，checkpoint/流量类别可去重与隔离。Q 的质量凭证更强，但其 `saved_tokens/token_saved` 非空默认 0、累计 quota_ledger 和 hit_kind 需要迁移才能避免“未知=0”；四态不能靠新增一个枚举字段就完成，还要改约束、结算与报表。

## 3. 拍板结果与双预算结构

**用户已选择 C 作为官网登录/支付/配额的唯一交易权威，增量移植 Q 的质量约束与 Device Code/离线证据，不保留两套配额权威。** 理由：本任务不可退让的是多组织成员、订单幂等、钱/权益/额度原子、退款冲正、四态不计假账；Q 在这些方面需要重建，C 只缺质量与离线模块。Q 的 I1–I4 不应丢弃，其 33 项 SQLite 约束证据比重新发明质量闸门更有价值。

结构落实：`mt_quota_ledger` / `mt_quota_balances` 只属于交易；`mtq_quality_budget_ledger` 只保存 Actor/验证质量预算，`mtq_calibration_baselines`、`mtq_quality_receipts`、`mtq_deployment_actions`、`mtq_reuse_audit` 保存质量证据。任何 `mtq_` 表都没有指向 `mt_` 的外键，字段不使用 granted/consumed/delta，不建立跨族视图或合并报表。`quality_boundary.py` 与 `test_quality_boundary.py` 会拒绝跨族 REFERENCES、JOIN/UNION/合并计算及预算影响交易余额的反例；仅靠开发者自觉不算边界。

## 4. 计量四态（完整合并版）

### 4.1 账本与结算

`mt_quota_ledger` 只接受 METERED 的授予、消费、退款与调额；`mt_metering_ledger` 保存四态观测。usage_amount 与 saved_amount 独立，禁止用原始 token 差值冒充节省。

| state | 语义 | usage/saved | 扣费/收费 | 报表 |
|---|---|---|---|---|
| METERED | 正常、已知来源的计量 | 实际观测；未知项保持 NULL | 可扣配额 | 仅 production 可进入生产用量/节省 |
| NOT_EVALUATED | 路径未接线、未评估 | 均 NULL | 否 | 未接线，不伪造 lookup/hit/miss |
| NATIVE_NO_DECISION | 直调 RPC、入站 MCP、设备调用，无 LLM 决策可省 | 均 NULL；不等于节省 0 | 否 | 无决策，不进命中率 |
| UNMETERED | 插件内部不可见 | 均 NULL，表示未知 | 否 | 未知，绝不画 0 |

- 覆盖率分母只用 production 的 host_known_model_tool_rounds；宿主未提供时保持 NULL/分母 0，不默认伪造一轮。
- checkpoint_id + usage_id 幂等；重放若改变 saved、host 或 state 返回 IDEMPOTENCY_CONFLICT，不能重复记命中或静默改历史。
- asset_download/public_race 是独立 traffic_class，不能携带生产 saved/host，不混进生产命中；其真实用量可单独结算。
- UNMETERED 永不用于收费、节省或对账归零；任何覆盖率文案不得暗示插件内部已覆盖。

### 4.2 域名与既有后台呈现

不新增页面。既有统计视图应通过 `/api/v1/admin/orgs/{org}/metering/{unit}` 查询；`UNMETERED` 显示“未知（存在未计量路径）”和 `UNKNOWN_PARTIAL_COVERAGE`，`NOT_EVALUATED` 显示“未接线”，`NATIVE_NO_DECISION` 显示“无 LLM 决策”，不能显示 0、0% 或“已节省”。

空基址、127.0.0.1、局域网 IP、域名和路径前缀只改变 URL 推导，不改变状态语义。报表 API 使用相对路径；基址为空时由 Host + X-Forwarded-Proto 推导，订单/邮件仍按创建时快照，改域名不回写旧记录。

## 5. 本机无 PostgreSQL 的可执行方案（完整合并版）

HarnessMM 的现场记录（`docs/design/harnessmm/03-dual-store-ddl.md:800-804`）表明本机没有 psql/postgres/pg_ctl、5432/5433/15432 监听、Docker/Podman 或可用 WSL。本任务没有把这当作自己重新检测的证据；当前新验证只有 SQLite。

### 5.1 推荐：E 盘便携版 PG 15+（一次性、免服务）

从官方 Windows 二进制分发渠道取得便携包，记录 URL、版本、SHA-256，放 `E:\agent-work\pgsql`，不得放 D 盘：

```powershell
E:\agent-work\pgsql\bin\initdb.exe -D E:\agent-work\mt-pg-data -U postgres --auth=trust --encoding=UTF8
E:\agent-work\pgsql\bin\pg_ctl.exe -D E:\agent-work\mt-pg-data -o "-p 55432 -h 127.0.0.1" -l E:\agent-work\mt-pg.log start
$env:MT_POSTGRES_DSN="postgresql://postgres@127.0.0.1:55432/postgres"
$env:PYTHONPATH="d:\Downloads\Marguerite\server"
python -m app.multitenant.postgres_verify
```

代价：数百 MB 下载、可能的 VC++ 运行库与清理工作；收益是真实 PG 权限、CHECK、锁和查询计划验证，无需安装 Windows 服务。EDB 安装器适合长期开发但要管理员权限与服务/卸载清理，一次性验收不优先。Docker/WSL 当前不可用，安装它们不能写成现有验证结果。

`postgres_verify` 创建随机 schema、共同迁移跑两次、核对表集合、跑沙箱权益/账本、检查代表性索引计划与 append-only，最后 `DROP SCHEMA ... CASCADE` 并要求 `pg_namespace=0`。缺 DSN/psycopg 时 exit 2，已实测不是 SKIP；PG 本体尚未运行。

### 5.2 SQLite 完全没有覆盖的 PG 能力

RLS/角色权限、PL/pgSQL 触发器、PG CHECK 三值逻辑、ON CONFLICT 与可空唯一约束、事务隔离/行锁/真实并发、psycopg 参数绑定、索引与 EXPLAIN、迁移幂等与清理。SQLite 的 19 项候选测试和 Q 的 33 项 DDL 测试都不能为这些 PG 能力背书。

### 5.3 上线前隔离 PG 必做清单

对齐 `docs/design/harnessmm/03-dual-store-ddl.md:806-819`：

1. 建 `mt_verify_<uuid>` schema 并固定 search_path，核对 current_schema。
2. 共同 DDL 连跑两次 exit 0；表/索引/字段与 SQLite 对账，登记的方言差异以外不得漂移。
3. CHECK 正反例验证 NULL 不绕过支付、配额、四态、共享约束；非法行零落库。
4. 两个组织与最小权限角色验证跨组织读写；RLS 运行角色必须非 owner/非 BYPASSRLS；代表性 tenant 查询 EXPLAIN 命中 org 前缀索引。
5. 并发同键下单、重复回调、配额扣减、周期重置，核对唯一约束、锁、账本/快照一致；不能用单线程替代。
6. 验证 append-only、退款冲正、checkpoint 重放与公共流量排除，记录 PG 版本、schema、DDL SHA-256、退出码与原始日志。
7. DROP SCHEMA 后 pg_namespace=0，无角色、连接、进程、临时文件残留；任一步失败停止，SKIP 不算通过。

**PG 未验证前禁止宣称**：支持 PostgreSQL、PG 行级隔离已验证、PG 并发/性能可用、生产双数据库就绪。只能分别报告 Q 的 SQLite 33/33 与 C 的 SQLite 候选测试，以及 PG 共同迁移“已实现、未实机验证”。

## 6. 拍板后的实际接线与分级证据

### 6.1 实际 diff 范围

- `server/app/main.py`：现有两个 router 后新增 3 行，按 `MARGUERITE_MULTITENANT_ENABLED` 条件挂载 `/api/v1`，默认 false。
- `server/scripts/migrate.py`：现有 SQLite 事务内新增 3 行条件迁移；另为既有 email_messages 补 base_url_snapshot。
- `server/app/config.py`：SITE_BASE_URL 默认空、COOKIE_SECURE=auto、新增多租户开关。
- `server/app/multitenant/`：C 交易包、mtq_ 质量证据、Device Code、共同迁移和 PG 显式验证入口。
- `server/app/extended.py`：现有后台站点基址读写、按协议设置 Secure、发信基址快照；没有重写旧授权路由。
- 既有 admin 只改 payment/stats 两个视图，没有新增页面或导航项。

### 6.2 真实 HTTP 证据（不是 33/33 或早期 19 项非 HTTP 证据）

统一命令：`PYTHONPATH=deploy/baota/wheels/starlette-0.38.6-py3-none-any.whl; python -m pytest server/tests/multitenant -q`，结果 **30 passed、exit 0**。其中直接支撑接口可用的用例为 test_live_http_e2e（真实 Uvicorn 回环 TCP）、test_base_url_flow、test_http_payment_failures、test_device_flow、test_runtime_backout、test_admin_audit；其余为服务/DDL 证据。

| 用例 | 真实结果 |
|---|---|
| 空基址 + 127.0.0.1 | 注册 201 → 登录 200 → 下单 201 → 沙箱回调 200 → paid；通知 URL 为 `http://127.0.0.1/api/v1/payments/sandbox/callback`；权益查询 1 条 active，token granted=10 |
| 改基址 | 不重启改为 `https://configured.invalid:8443/prefix` 后，新订单/新邮件使用新值；旧 pending 订单仍保留旧 notify URL 并可 paid |
| 重复回调 | HTTP 200、`duplicate=true`、order=paid；entitlement 仍 1 条，granted=10、consumed=0 |
| 错误签名 | HTTP 401、`PAYMENT_SIGNATURE_INVALID`；order 仍 pending、entitlement 为空 |
| 余额不足 | HTTP 409、`QUOTA_EXCEEDED`；granted=10、consumed=0、available=10，未扣减 |
| Device Code | pending 400 → 注册/批准 200 → token 200 → Bearer `/auth/me` 200；重复兑换 409 `DEVICE_CODE_CONSUMED` |

### 6.3 回退演练

`test_runtime_backout.py`：同一 SQLite 连跑两次迁移，mt_schema_migrations=1、mt_plans=1，表/用户快照一致；随后 `MARGUERITE_MULTITENANT_ENABLED=false` 创建应用，`/api/health=200`、`/api/v1/auth/register=404`，mt_ 表、计划和用户数据不变；重新开启后 `/api/v1/auth/me` 到达鉴权并返回 401，而非 404。整个回退没有 DROP/DELETE mt_ 表。

### 6.4 其它边界

- `QUALITY_BUDGET_BOUNDARY PASS`：schema 无 mtq_→mt_ 外键，跨族合并 SQL 反例被静态守卫拒绝。
- 页面契约改为显式必需页面清单 + 源文件/ZIP 内可读 + HTML 完整，允许额外 prototype 页面；既有后台回归 **34 passed、exit 0**。ZIP 与当前源码的版本 freshness 不在该契约内，不据此宣称安装包已刷新。价格门禁 `PRICING_GATE PASS errors=0`。
- 当前证明包括本地 SQLite + Uvicorn 真实回环 TCP 全流程及三个失败分支，以及其余 ASGI HTTP/服务测试。真实商户、SMTP 送达、PG 组织库/社区库和公网部署仍未验证；PG 相关能力对外只能写“设计中”。
- 全量测试输出的 **2088 条警告属已知噪声、非本次引入**：它们来自 Python 3.14 下既有 FastAPI/Uvicorn/WebSocket 依赖弃用提示，不改变上述通过结论，也无需作为新缺陷重复排查。

## 7. 对外可见性与 PG 未验证影响面

### 7.1 默认关闭的统一口径

`MARGUERITE_MULTITENANT_ENABLED` 默认值为 `false`。因此任何文档、后台面板和官网文案，对多租户、登录、支付、配额、计量和 Device Code 只允许写：

> **已实现、默认关闭、内测开启。**

禁止写“已上线”“已可用”“生产可用”，也不得用“测试通过”暗示公网已经开放。测试证据只表示本地内测路径成立；开启开关是内测动作，不是发布动作。既有统计视图直接标注“内测功能默认关闭”，后台站点基址设置只说明配置能力，不暗示多租户已上线。

### 7.2 PG 影响面清单（逐项只能写“设计中”）

| 能力 | 当前对外状态 | 原因 |
|---|---|---|
| 组织库（PG schema、组织角色、组织数据隔离） | **设计中** | 无隔离 PG 实例、角色与跨组织读写证据 |
| 社区库（社区 schema、exporter、公共资产隔离） | **设计中** | 无 PG 角色/视图权限与社区数据面验证 |
| 行级权限（RLS、非 owner / 非 BYPASSRLS 运行角色） | **设计中** | SQLite 的 org 查询谓词不能证明 PG RLS |
| PG 并发下单、重复回调、权益与配额原子事务 | **设计中** | 未验证 PG 锁、唯一冲突与事务隔离行为 |
| PG 并发扣减、周期重置、退款冲正 | **设计中** | 未验证 PG 条件 UPDATE、锁等待与账本/快照一致性 |
| PG append-only 触发器、CHECK 三值逻辑、可空唯一约束 | **设计中** | SQLite 与 PG 语义不同，不能互相背书 |
| PG 索引、EXPLAIN 查询计划、并发吞吐与性能 | **设计中** | 无 PG 查询计划或性能实测 |
| psycopg 连接、共同迁移实机幂等与清理 | **设计中** | 只有显式验证入口和缺失配置失败证据，未运行 PG 本体 |
| 生产双数据库 / PostgreSQL 就绪 | **设计中** | 上述验收尚未完成，SKIP 不算通过 |

本地 SQLite 与 Uvicorn 回环 TCP 的 30 项测试只能支撑“已实现、默认关闭、内测开启”，不能覆盖上表任何 PG 能力。
