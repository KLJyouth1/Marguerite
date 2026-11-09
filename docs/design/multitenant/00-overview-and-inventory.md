# 多租户控制面：现状、选型与边界

日期：2026-11-06。本文及同目录 01–09 是设计过程记录。**两套模型裁决、主应用挂载、计量四态与 PostgreSQL 方案的单一合并权威入口是 [10-decision-gate.md](10-decision-gate.md)。用户已拍板选 C；真实 HTTP、回退和未验证边界见该文 §6。**

## 1. 现状盘点（磁盘证据）

| 领域 | 当前实现 | 结论 |
|---|---|---|
| 框架与入口 | `server/app/main.py:12-25` 使用 FastAPI；`server/app/main.py:153-157` 创建应用；`deploy/baota/DEPLOY.md:89-92` 以 `app.main:app` 启动 | 复用现有 FastAPI，不另造 Web 框架 |
| 数据库 | `server/app/db.py:7-18` 仅接受 SQLite；`server/scripts/migrate.py:37-56` 执行 schema 与 seed | 新包用可移植 DDL + 薄 DB-API 适配器，现有库不被重写 |
| 现有表 | `server/db/schema.sql:3-31` 为活动与价格；`:83-105` 为后台账号/会话；`:196-225` 为授权用户/授权/激活 token | 后台管理员、授权用户、租户用户是不同概念，不混用角色 |
| 后台鉴权 | `server/app/auth.py:30-43` 为 PBKDF2；`:63-99` 支持 Bearer 或 HttpOnly 后台会话，写操作校验 CSRF | 可复用后台 RBAC；新终端用户改用 scrypt 与独立会话表 |
| 授权凭证 | `server/app/licensing.py:33-56` 签发 Ed25519 entitlement；`server/app/asset_auth.py:27-69` 在线核验授权与 feature | 私有资产已有服务端强制校验；新支付不复制签名凭证体系 |
| 价格与活动 | `server/db/seed.sql:2-16` 为服务端种子；`website/site-config.js:6-74` 为静态投影；`website/pricing.js:46-115` 为展示价计算 | 新订单必须读取服务端价格版本并保存成交价快照，不能信任浏览器金额 |
| 支付 | `server/app/extended.py:225-271` 仅保存微信参数并返回 501/503；`deploy/baota/DEPLOY.md:158-160` 明确无真实交易 | 没有可续用的交易实现；只新增明确标识的沙箱 provider |
| 配额 | 既有授权表没有 token / EDG 结算账本；`docs/design/multitenant-v1.sql:73-87` 是另一并行设计的 Actor/验证预算，不是本任务的计费账本 | 新建 token 与 EDG 缓存双账本，不覆盖并行 DDL |
| 部署边界 | `deploy/baota/DEPLOY.md:7-13` 记录 Pages、NXDOMAIN 与本机验证边界 | 不把沙箱、本机测试或设计稿写成已上线 |

## 2. 三种路线与候选

1. **模块化单体（候选推荐，未拍板）**：在 `server/app/multitenant/` 新增包，拍板后才挂载到现有 FastAPI；共用一个部署进程和迁移入口。优点是复用后台、审计、打包与回环/反代配置，事务可覆盖订单、权益和配额。
2. 独立支付微服务：进程边界清晰，但“钱到账 + 权益 + 配额”会变成分布式事务；当前没有消息队列与运维底座，不采纳。
3. 托管 BaaS / 支付编排平台：减少基础设施工作，但会引入外部账号、数据驻留与商户配置依赖；当前无法真实验收，不作为默认实现。

## 3. 架构

```mermaid
flowchart LR
  Browser[官网/现有后台] --> API[现有 FastAPI]
  API --> MT[新增 multitenant 包]
  MT --> Auth[用户/组织/会话]
  MT --> Pay[订单 + provider 适配器]
  MT --> Quota[token / EDG 只追加账本]
  MT --> DB[(SQLite；同迁移可跑 PostgreSQL)]
  Pay -->|同一数据库事务| Ent[权益]
  Ent -->|同一数据库事务| Quota
  Pay --> Sandbox[沙箱 provider]
  Pay -.仅接口位，未接商户.-> Real[微信 / 支付宝 / Stripe]
```

内核、CLI、TUI 与桌面本地执行保持 MIT 和离线可用；付费只控制官网/云端资源。本设计不增加客户端付费锁，不新增生产官网页面。

## 4. 实施边界

- **候选包的本地 SQLite 测试链路**：迁移、注册/登录、可吊销会话、租户隔离、订单、配额账本、权益、退款回收、审计，以及显式 `sandbox` 支付回调。主应用尚未挂载，不能把这些测试称为真实进程已可达。
- **沙箱链路**：HMAC 签名的沙箱支付与邮件投递回执；响应必须带 `mode=sandbox`，不能计入真实收款或真实邮件送达。
- **尚未接通**：微信、支付宝、Stripe 商户交易；真实 SMTP 送达；PostgreSQL 实机迁移（无驱动/实例时只能标未验证）；正式域名解析与公网部署。
- 现有 `docs/design/2026-11-06-multitenant-quality-harness.md`、`docs/design/multitenant-v1.sql` 属于并行产出，本目录不覆盖其原文；是否及如何增量接入由 [10-decision-gate.md](10-decision-gate.md) 的拍板结果决定。
