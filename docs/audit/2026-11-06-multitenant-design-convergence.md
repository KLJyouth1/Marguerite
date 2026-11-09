# 多租户设计双实现收敛裁决登记（2026-11-06，只读对比，不合并）

> 状态：**待主控 / 用户裁决**。本文只做证据对比与归属建议，**不删除、不覆盖、不合并**任一方的文件。两处设计由不同会话在 20 分钟内先后落地，正面撞车；不登记裁决就提交，会留下两份互相矛盾的「权威」。
>
> 本轮产物：`docs/audit/2026-11-06-multitenant-design-convergence.md`（本文件）。

## 1. 先更正我上一轮的证据错误

上一轮（`docs/design/2026-11-06-multitenant-quality-harness.md` §2 / 会话回复）我写过：

> 「仓库确无任何多租户代码（`tenant_id` / `quota_ledger` / `subscription` / `RLS` 全空）→ 这是真·新建轨」

**这个结论是错的**，错在侦察范围：当时只扫了 `core/src`、`webui/src`、`gui/src-tauri`、`scripts`，**漏扫了 `server/`**。磁盘事实：

```
server/app/main.py            FastAPI 应用入口
server/app/db.py              SQLite 连接
server/app/auth.py            后台 PBKDF2 / Bearer / CSRF
server/app/licensing.py       授权与许可
server/app/asset_auth.py      资产授权
server/scripts/migrate.py     schema 与 seed
server/db/schema.sql          活动 / 价格 / 后台账号 / 授权用户
server/tests/multitenant/     并行会话已落的多租户测试目录
```

所以正确的定性是：**Rust `core/` 层确无租户语义，但 Python `server/` 层已有可复用的后端基础设施**。登录/支付/配额不是「从零建」，而是「在既有 FastAPI 上扩」。并行会话 `docs/design/multitenant/00-overview-and-inventory.md` 里「复用现有 FastAPI，不另造 Web 框架」是贴着仓库实际写的，比我的独立 SQLite 九表更贴。

这条更正已同步登记到主设计文档头部与 `OPEN-DECISIONS.md`。

## 2. 两套设计逐项对比

| 维度 | A：本会话上轮 `docs/design/multitenant-v1.sql` + 主设计文档 | B：并行会话 `docs/design/multitenant/00–08` + `server/` |
|---|---|---|
| 落盘时间 | 22:37（SQL）/ 22:56（文档） | 22:58–23:02（00–08）/ `server/` 为既有 |
| 框架 | 无框架，纯 SQLite DDL + Rust `quality_gate.rs` 判定 | **复用既有 FastAPI**（`app.main:app`），薄 DB-API 适配器 |
| 表名 | `tenants` / `identities` / `auth_sessions` / `subscriptions` / `entitlements` / `quota_ledger` / `deployment_actions` / `quality_receipts` / `reuse_audit` / `calibration_baselines` | `mt_users` / `mt_orgs` / `mt_memberships` / `mt_resources` / `mt_resource_shares` / `mt_entitlements` / `mt_quota_ledger` / `mt_quota_balances` / `mt_orders` / `mt_audit_log` … |
| 主体模型 | 单表 `tenants` = 租户 | **自然人 `/ org` / `membership` 三体分离**，用户可加入多个 org，角色实时裁决 |
| 鉴权 | `auth_sessions` 设备码哈希，抽象 OIDC `subject` | opaque token + HttpOnly Cookie + 服务端会话表；新终端用户 `hashlib.scrypt`，既有后台 PBKDF2 保持不动 |
| 隔离 | 应用谓词 + PostgreSQL RLS 注释（每表 `tenant_id`） | 应用谓词为主，PG RLS 为第二道防线；越权统一 404；SQLite 不靠 RLS |
| 配额 | `quota_ledger` 双账本（Actor + 验证预算）、append-only trigger | `mt_quota_ledger` 只追加真相源 + `mt_quota_balances` 同事务快照；`token` / `edg_cache` 两种独立计费单元，禁止折算 |
| 支付 | `subscriptions.payment_ref` 一个字段 | `05-payments.md` 完整状态机 + 验签回调 + 幂等；`06-entitlement-atomicity.md` 「钱到账/额度到账」同事务原子性 |
| 质量守恒 | **有**（I1–I4、`quality_receipts` CHECK、Rust 判定、守卫、基准） | 未见等价物（B 侧重控制面，不覆盖 Agent 执行质量） |
| 证据等级 | DDL 真建表 + 非法写入拒绝验收 22/22（本轮扩到含 I4） | 设计文档 + `server/tests/multitenant/` 测试目录（未在本轮验证） |

## 3. 冲突点（不裁决就会出脏历史）

1. **租户主表冲突**：A 的 `tenants` 与 B 的 `mt_orgs` 是同一概念的两套主键，质量回执若各写一边的 `tenant_id`，跨系统对账必然串户。
2. **配额账本冲突**：A 的 `quota_ledger` 与 B 的 `mt_quota_ledger` 都自称「只追加真相源」。两份真相源 = 无真相源。
3. **鉴权冲突**：A 的 `auth_sessions` 与 B 的 opaque token 会话表并存，会出现两套登录态。
4. **设计稿红线已被用户拍板推翻**：`session-asset-architecture.md:13`「不把静态 JSON 当成有登录/支付/订单能力的后端」已由 U1 于本会话 supersede；B 的设计正是按 U1 展开的，A 的主设计文档已登记该变更。两边**在这一点上不冲突**，冲突的是表结构。

## 4. 归属建议（建议，不是裁决）

按本仓「复用优先、防双实现漂移」的第一原则：

- **控制面权威 = B**：`server/` 既有 FastAPI + `docs/design/multitenant/00–08`。理由：复用既有设施、三体模型更贴近多租户实际、支付/权益原子性有完整状态机、并行会话已有 `server/tests/multitenant/` 测试落点。
- **A 降级为「质量域局部契约」**：保留 `deployment_actions`、`quality_receipts`、`reuse_audit`、`calibration_baselines` 四表及 I1–I4 硬约束，作为 Agent 执行质量回执域的独立 schema；`tenant_id` 字段**改为引用 B 的 `mt_orgs.id`**（或由主控指定映射），不得自建租户主键。
- **A 的前五表 + `quota_ledger` 标注为「与 `mt_*` 冲突，待合并/废弃」**：在裁决前不得作为全量租户模型提交、不得被官网或 RPC 引用。`quota_ledger` 里的「验证预算」概念可迁入 B 的 `mt_quota_ledger`（作为第三种 unit 或独立列），由主控定。
- **主设计文档保留但加更正指针**：`2026-11-06-multitenant-quality-harness.md` 的 I1–I4、经济性三视角、决策台账仍然有效；只有 §2 的「仓库无多租户代码」与部署拓扑的「从零建」措辞需要按 §1 更正。

## 5. 本轮不做什么（边界）

- 不删除 `multitenant-v1.sql` 的任何表（本轮还要用它做 I4 四侧同步验收）。
- 不改写 `docs/design/multitenant/00–08` 与 `docs/design/harnessmm/`（并行会话正在写，23:03 仍有新文件）。
- 不把两套表合并成第三套「统一 schema」—— 在裁决前合并只会制造第三份权威。
- 不动 `server/` 任何代码；不碰生产官网页面。

## 6. 待拍板项（产品/主控决策，架构师不代拍）

1. 租户主键以 `mt_orgs.id` 还是另立全局 `tenant_id` 为准？质量回执域如何映射？
2. `quota_ledger` 的「验证预算」并入 `mt_quota_ledger` 的方式（新增 unit / 独立列 / 独立账本）？
3. A 的前五表是「废弃」还是「保留为本地离线降级态」？离线时本地执行是否需要一套最小租户标识？
4. 支付渠道与结算主体、付费锚点组合、断网时推理算力来源与权益吊销窗口（沿用上轮未拍板项）。

## 7. 证据指针

- `docs/design/multitenant-v1.sql`（A，含本轮 I4 增量）
- `docs/design/2026-11-06-multitenant-quality-harness.md`（A 主设计，§2 待更正）
- `docs/design/multitenant/00-overview-and-inventory.md` … `08-domain-and-base-url.md`（B）
- `server/app/main.py`、`server/app/auth.py`、`server/db/schema.sql`、`server/scripts/migrate.py`（既有设施）
- `docs/design/session-asset-architecture.md:13`（已被 U1 supersede 的红线原文）
- `docs/audit/2026-11-06-measurement-gap-register.md`（本轮同族登记）
