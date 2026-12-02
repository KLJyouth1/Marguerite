# 财务系统数据模型（2026-11-30）
- 日期：2026-11-30
- 状态：设计草案，未落地、未联调、未验证；只出设计，不改任何产品代码，不含构建与验证结果。配套：主文档《财务系统设计》（A 路并行编写）；计费模型文档《relay-credits-pricing-2026-11-30.md》（已推送，提交 1498d4a）；生态闭环设计 `ecosystem-closed-loop-2026-11-30.md` §5 / §5.7；MySQL 迁移设计 `docs/design/mysql-migration-2026-11-30.md`
- 依据（桥上原文，已读）：`server/app/account_api.py`（`GET /api/v1/account/usage`，只读 `mt_quota_balances` 台账）、`server/app/multitenant/migrations/001_init.sql`（`mt_users` / `mt_orgs` / `mt_memberships` / `mt_orders` / `mt_payment_events` / `mt_quota_balances` / `mt_quota_ledger` / `mt_metering_ledger` / `mt_audit_log` 等）、`server/app/multitenant/db.py`（append-only 表清单与迁移清单 001–010）

## 0. 总前提与设计原则
### 0.1 总前提（Noah 2026-11-30 00:32 定下，全稿以此为准）
公司不是大厂，没有模型、资源、冗余算力；生态必须自己活起来、自持造血，不能一直投入。算力零成本（本地优先 + BYOK，relay 可选项按量计费）、内容零成本、获客零成本、服务器能不买就不买。本数据模型不为任何“平台贴算力 / 官方量产内容 / 买量拉新”留表——没有补贴、赠金池、投放结算这类表，不是遗漏，是总前提要求。

### 0.2 账本选型结论（与主文档 §2 一致，A 路为准）
- **现金账本复式**（每笔现金变动至少两条分录，借贷相等，科目见 §2.2）；**积分账本单式流水 + 余额表**（积分流水只追加，余额是派生快照，余额 = 流水汇总，见 §3）。
- 若主文档 §2 的最终结论与本句有出入，以主文档为准，本稿随之修订；本稿不自创第二套选型。

### 0.3 全局命名与单位约定（沿用现有台账习惯）
| 约定 | 内容 | 来源 / 原因 |
|---|---|---|
| 表名前缀 | 新表一律 `mt_` 前缀 | 现有 `mt_orders`、`mt_quota_balances` 等 |
| 主键 | `id TEXT PRIMARY KEY`（应用层生成，`new_id` 风格的不透明 ID） | 与 `mt_orders.id`、`mt_quota_ledger.id` 一致 |
| 时间 | 一律 `*_ms BIGINT`（毫秒时间戳），业务时区 Asia/Shanghai（UTC+8，无夏令时） | `mt_quota_balances.period_start_ms` 与 `quota.py` 的 `BUSINESS_TZ` |
| 现金金额 | 一律 `*_minor BIGINT`，单位“分”，整数；币种 `currency TEXT`，默认 `'CNY'`（多币种预留见 §5） | 杜绝浮点误差；与 `mt_orders.amount_minor` / `mt_plans.price_minor` / `mt_orders.currency` 一致 |
| 积分 | 一律整数积分（`BIGINT`），无小数 | 同上；积分不是 token，不直接卖 token |
| 比例 / 系数 | 一律基点整数（`_bp INTEGER`，10000 = 100%）或千分比整数，禁用浮点 | 抽成 10–15% 记为 1000–1500 bp；时段系数同理 | <!-- WALL-CLAIM-OK: 基点换算/熔断阈值口径，非覆盖率断言 -->
| 状态 | `status TEXT CHECK (status IN (...))` 枚举，状态机见各表；一律不用 `DELETE`，用 `status`（如 `voided` / `cancelled`）+ 冲正流水 | 与 `mt_orders.status`、`mt_entitlements.status` 一致；财务记录只追加、只冲正、不抹除 |
| 组织归属 | 财务主体是组织（`org_id`），个人通过 `mt_memberships` 归属组织 | `account_api.py`：用量按 `mt_memberships` 读所属组织当期台账 |
### 0.4 本稿不写的东西
- 不写任何定价数字——除 Noah 已定的两项外：**40 元买 2000 积分**的算例、**集市抽成平台 10–15%** 的区间。其余价格、费率、门槛金额一律以字段 + 待填占位出现，不编数字。
- 不写迁移脚本、不写建表以外的代码（DDL 片段只在 §2 作“类型说明”，不是可直接执行的迁移文件，落地时按迁移设计稿的翻译层走，见 §5）；计费口径以并行的计费模型文档为准，本稿只预留计费快照字段，不定义算价公式。

## 1. 表清单总览
共 18 张表：复用 2 张，扩展 0 张（不改现有表结构，只新增），新建 16 张。现有表一个字段都不改——演进靠加新表，不动已跑在生产上的账。
| # | 表名 | 用途 | 与现有台账的关系 |
|---|---|---|---|
| 1 | `mt_credit_accounts` | 积分账户：余额、冻结额、累计充值/消耗 | 新建；与 `mt_quota_balances` 并存分工（见 §1.1） |
| 2 | `mt_credit_ledger` | 积分流水：只追加，充值/消耗/退款/冲正/赠送 | 新建；模式照搬 `mt_quota_ledger`（只追加 + 幂等唯一键） |
| 3 | `mt_cash_ledger` | 现金流水：复式分录（借贷方、科目） | 新建；与 002_billing 的 `mt_ledger_entries` 的关系见 §1.2 |
| 4 | `mt_chart_of_accounts` | 科目表：最小可用科目 | 新建 |
| 5 | `mt_credit_orders` | 积分充值订单 | 新建；订阅/套餐订单仍走现有 `mt_orders`，不混 |
| 6 | `mt_payments` | 支付记录：渠道、渠道单号、手续费、状态机 | 新建；回调事件仍走现有 `mt_payment_events`，不混 |
| 7 | `mt_refunds` | 退款单 | 新建 |
| 8 | `mt_revenue_share_rules` | 分成规则：按 Skill/模板、抽成比例可配 | 新建 |
| 9 | `mt_revenue_share_details` | 分成明细：每笔成交的分账 | 新建 |
| 10 | `mt_settlements` | 结算单：月结、创作者、应付、已付、状态 | 新建 |
| 11 | `mt_payouts` | 提现申请：门槛、手续费、实名、银行卡后四位、状态机 | 新建 |
| 12 | `mt_reconciliations` | 渠道对账单：日对账、长款/短款 | 新建 |
| 13 | `mt_exceptions` | 异常单：对账差异、支付异常、结算异常的工单 | 新建 |
| 14 | `mt_audit_log` | 审计日志：谁、何时、改了什么、改前改后值 | **复用已有表**（001_init.sql 已有，不改结构） |
| 15 | `mt_risk_events` | 风控事件：批量注册、异常消耗、退款套利的检测记录 | 新建；与 `mt_audit_log` 分工（见 §2.7） |
| 16 | `mt_subscriptions` | 订阅：Pro 订阅、周期、权益、自动续费状态 | 新建；权益发放复用现有 `mt_entitlements` |
| 17 | `mt_revenue_recognition` | 订阅收入确认：按月摊销 | 新建 |
| 18 | `mt_deferred_debts` | 递延欠账：任务跑完余额不足时记的债，可结算、可设上限 | 新建；与 `mt_credit_accounts` / `mt_credit_ledger` 分工（见 §2.1.3） |
### 1.1 `mt_credit_accounts` 与 `mt_quota_balances` 的关系：并存分工，不合并
- `mt_quota_balances`（已有）：**配额台账**，按组织 + 单位（`unit` = `token` / `edg_cache`）+ 周期记 `granted` / `consumed`；是“本周期能用多少 token”的额度账，由网关计量（`QuotaService.consume`）真实扣减写入；`GET /api/v1/account/usage` 只读它。
- `mt_credit_accounts`（新建）：**积分钱包**，按组织记积分余额，是“用户花钱买的积分还剩多少”的资金账，与 token 额度不是同一东西。一次 relay 消耗同时产生两条记录——`mt_quota_ledger` / `mt_metering_ledger` 记 token 计量（已有），`mt_credit_ledger` 记积分扣减（新建），后者带计费快照指向前者的 `source_id`；积分余额耗尽时 relay 拒绝新建任务（应用层判断，见 §3），不改 `mt_quota_balances` 的语义。

### 1.2 `mt_cash_ledger` 与 `mt_ledger_entries` 的关系：落地时二选一合并，以主文档 §2 为准
- `mt_ledger_entries` 已在 `db.py` 的 `APPEND_ONLY_TABLES` 清单里（002_billing 引入），是通用复式分录总账；本稿未在桥上读到它的完整字段定义，故不在此复述、不假装已核对。本稿的 `mt_cash_ledger` 按“现金流水复式分录表”给出完整字段（§2.2）：落地时若确认 `mt_ledger_entries` 已承担同一职责，两表**合并为一张**，字段按 §2.2 一一对应，不保留两套总账；若职责不同（如 `mt_ledger_entries` 只记订单维度分录），则 `mt_cash_ledger` 作为现金维度明细账并存，并在主文档 §2 写清对账关系。合并决策待 A 路主文档定夺，本稿不预设立场。

## 2. 逐表设计
每表字段类型写 SQLite 口径（默认库）；MySQL 口径按 §5 的翻译规则转换（`TEXT PK` → `VARCHAR(191)` 等），字段名与语义不变。`NOT NULL` 未标注即允许 NULL，允许 NULL 的字段一律写清“何时为空”。

### 2.1 积分账本
#### 2.1.1 `mt_credit_accounts`（积分账户表，新建）
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `org_id` | TEXT PK，FK → `mt_orgs(id)` | 积分账户按组织开户；个人用户通过 `mt_memberships` 归属组织，余额不按人拆 |
| `balance` | BIGINT NOT NULL，CHECK ≥ 0 | 可用积分余额（整数）。数据库层 CHECK 防负，应用层扣费前再校验（双重保护，见 §3） |
| `frozen` | BIGINT NOT NULL，CHECK ≥ 0 | 冻结额：已下单未结算 / 提现审核中 / 争议中的积分；冻结不等于消耗，解冻回余额 |
| `total_recharged` / `total_consumed` / `total_refunded` / `total_granted` | BIGINT NOT NULL，CHECK ≥ 0 | 累计充值 / 消耗 / 退款 / 赠送积分（各只增；退款走流水冲正，不改累计口径；赠送与充值分开记，防把赠送算成收入；四者不参与余额校验，余额校验只认流水汇总，见 §3） |
| `version` | INTEGER NOT NULL，CHECK ≥ 0 | 乐观锁版本号，每次余额变动 +1（见 §3） |
| `currency` | TEXT NOT NULL，默认 `'CNY'` | 账户币种（预留多币种，见 §5；积分本身无币种，此字段记“充值所用的结算币种”） |
| `created_at_ms` / `updated_at_ms` | BIGINT NOT NULL | 开户 / 最后变动时间 |
索引：主键即 `org_id`，无需另建。**为什么这样设计**：余额表是流水的派生快照，不是账本本身——账本是 §2.1.2 的流水；余额表只为“查余额要快、扣费要加锁”存在。`frozen` 单独一列而不是用负余额表示，是因为冻结与消耗的业务含义不同，混在一起对账时无法区分“钱去哪了”。累计字段全部只增，是为经营仪表盘提供“不依赖流水重算”的累计口径，但它们**不参与余额校验**，余额校验只认流水汇总（见 §3）。

#### 2.1.2 `mt_credit_ledger`（积分流水表，新建，只追加）
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `id` | TEXT PK | 流水 ID |
| `org_id` / `user_id` | TEXT NOT NULL，FK | 归属组织 / 操作人（谁触发的这笔流水：充值人 / 消耗任务的提交人 / 退款操作人） |
| `kind` | TEXT NOT NULL，CHECK IN (`recharge`, `consume`, `refund`, `reversal`, `grant`) | 充值 / 消耗 / 退款 / 冲正 / 赠送。冲正（`reversal`）是独立类型，不复用 `refund`：退款是“钱退回给用户”，冲正是“之前一笔记错了，红冲掉” |
| `delta` | BIGINT NOT NULL，CHECK ≠ 0 | 积分变动量：充值/赠送为正，消耗为负，退款/冲正按方向取正负。0 不允许入账（无变动不写流水） |
| `balance_after` | BIGINT NOT NULL，CHECK ≥ 0 | 写账后余额快照（便于逐笔对账，不用从头汇总） |
| `idempotency_key` | TEXT NOT NULL | 幂等键：调用方生成，同一键重复提交只记一笔 |
| `order_id` / `task_id` | TEXT NULL | 关联充值订单（`mt_credit_orders.id`，消耗/赠送时为空）/ 关联任务（relay 任务 ID，充值时为空） |
| `source_type` / `source_id` | TEXT NOT NULL | 关联来源：`order` / `task` / `refund` / `settlement` / `admin` + 对应 ID；与 `mt_quota_ledger.source_type/source_id` 同一习惯 |
| `billing_snapshot_json` | TEXT NULL | 计费快照（JSON，见下）；只有 `kind='consume'` 时必填，其余为空 |
| `reason` | TEXT NOT NULL | 人可读原因（如 `relay-按量计费`、`充值到账`、`重复扣费冲正`） |
| `created_at_ms` | BIGINT NOT NULL | 入账时间 |
计费快照 `billing_snapshot_json` 的字段（与计费模型文档对接，**计费口径以计费模型文档为准**，本稿只定快照结构）：`model`（模型名，如 `DeepSeek-V4.1-Flash`——对外称本项目专属模型是生态闭环的口径，本字段记真实上游模型名）、`input_tokens`（整数）、`output_tokens`（整数）、`period_factor_bp`（时段系数，基点整数，谷峰定价用）、`points_charged`（本次扣积分，整数）、`pricing_version`（计费模型版本号，算价规则变了就升版，旧快照不重算）。

索引与约束：`UNIQUE (org_id, idempotency_key)`（幂等，同一组织内键唯一）；`INDEX (org_id, created_at_ms)`（查流水翻页）；`INDEX (task_id)`（按任务追溯扣费）；`INDEX (order_id)`（按订单追溯）。**为什么这样设计**：只追加 + 幂等唯一键照搬 `mt_quota_ledger` 的已有模式（`UNIQUE (org_id,unit,period_start_ms,reason,source_type,source_id)` + append-only 触发器，见 `db.py` 的 `APPEND_ONLY_TABLES`）；新表落地时同样要进 append-only 清单，`UPDATE`/`DELETE` 由触发器拦截（SQLite 用 `RAISE(ABORT)`，MySQL 用 `SIGNAL SQLSTATE '45000'`，见迁移设计稿 §4）。`balance_after` 是冗余快照，换取“对账不用全表汇总”，写入时由同一事务内计算，错了就对不上账、能被 §3 的校验发现。

#### 2.1.3 `mt_deferred_debts`（递延欠账表，新建）

已定口径（2026-11-30，Noah 授权 Muse 定夺；与计费文档 `relay-credits-pricing-2026-11-30.md` §13.3 同一口径）：欠账是“用户欠平台的债”，余额是“用户已付的钱”，两者绝不混在一张表——混在一起会破坏“余额 = 流水加总”的不变量（见 §3 C2）。欠账单独建表，可审计、可结算、可设上限。

| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `id` | TEXT PK | 欠账记录 ID |
| `user_id` / `org_id` | `user_id` TEXT NOT NULL，`org_id` TEXT NULL（可空），FK | 欠账用户 / 归属组织；财务主体是组织（见 §0.3），`user_id` 记触发任务的提交人；`org_id` 可空——充值抵扣按 user 查，与组织无关 |
| `credits` | BIGINT NOT NULL，CHECK > 0 | 欠账积分（整数，**正数表示欠账**，不是负余额） |
| `source_task_id` | TEXT NOT NULL | 来源任务 ID（跑完余额不足的那次任务）；同一任务只记一笔欠账 |
| `created_at` | BIGINT NOT NULL | 记账时间（毫秒时间戳，按 §0.3 约定） |
| `settled_at` | BIGINT NULL | 结清时间（毫秒时间戳）；`status='open'` 时为空，结清/豁免时填 |
| `status` | TEXT NOT NULL，CHECK IN (`open`, `settled`, `waived`) | `open` 未结 / `settled` 已结清 / `waived` 已豁免（豁免须经人工审批，审批动作记入 `mt_audit_log`） |

规则：

- **何时记账**：任务跑完余额不足时，短缺部分记入本表（与计费文档 §8 预扣 + 宽限 −50 积分衔接：−50 是单次任务的放行尺度，500 积分是累计未结欠账的上限）。
- **上限**：单用户未结欠账上限 **500 积分**（`SUM(credits) WHERE user_id = ? AND status = 'open' ≤ 500`）；超限不再宽限，直接拦截新任务并提示充值（中转预检返回 409 `DEFERRED_DEBT_LIMIT_REACHED`）。
- **结算顺序**：下次充值先按创建时间顺序抵扣未结欠账，只整笔结清——剩余充值不够整笔结清下一笔时即停止，剩余部分记入余额，不拆笔、不跳过；抵扣完余额才增加（抵扣时对应行 `status` 置 `settled` 并填 `settled_at`，不删行、不改 `credits` 原值）。
- **账本关系**：账本流水仍只追加、不修改；欠账是负债表，不是余额表——欠账不写进 `mt_credit_accounts`（不以负余额出现），不写进 `mt_credit_ledger`（不产生一笔负的 `balance_after` 流水），余额校验 C2 只认流水汇总，不受欠账影响。
- **本节不改 §3.4 的 CHECK 约束**：`mt_credit_accounts.balance` 等 CHECK 口径的同步修正另路由负责，不在本节改动。

索引与约束：`UNIQUE (user_id, source_task_id)`（同一任务只记一笔，防重复记账）；`INDEX (user_id, status, created_at)`（查某用户未结欠账并按创建时间顺序抵扣）；`INDEX (org_id)`（按组织查未结欠账）；`INDEX (source_task_id)`（按任务追溯）。**为什么这样设计**：`credits` 用正数记债、状态机只前进（`open` → `settled` / `waived`，不回退、不删除），与本稿 §0.3 “财务记录只追加、只冲正、不抹除”同一习惯；结算只改 `status`/`settled_at` 两列，不改 `credits` 原值，事后仍可按 `source_task_id` 追溯到原任务与原扣费流水。

### 2.2 现金账本
#### 2.2.1 `mt_chart_of_accounts`（科目表，新建，最小可用）
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `code` | TEXT PK | 科目编码（如 `1001`）；编码即主键，稳定不改 |
| `name` | TEXT NOT NULL | 科目名 |
| `kind` | TEXT NOT NULL，CHECK IN (`asset`, `liability`, `income`, `cost`, `expense`) | 资产 / 负债 / 收入 / 成本 / 费用 |
| `parent_code` | TEXT NULL，FK → `mt_chart_of_accounts(code)` | 父科目（两级即可：大类 → 明细） |
| `active` | INTEGER NOT NULL，CHECK IN (0,1) | 停用科目不许新分录入账，历史分录不动 |
| `created_at_ms` / `updated_at_ms` | BIGINT NOT NULL | — |
最小可用科目表（编码、名称、类别；余额方向按会计惯例，借增贷减或反之由分录方向定，本表只定归属）：
| 编码 | 科目 | 类别 | 说明 |
|---|---|---|---|
| 1001 / 1002 | 渠道备付金（微信/支付宝待结算户）/ 银行存款 | 资产 | 渠道侧在途资金（未到账）/ 已到账可提现资金 |
| 2001 | 预收账款—订阅 | 负债 | 订阅费先收后摊，未确认的部分（配合 §2.8 收入确认） |
| 2002 | 预收账款—积分充值 | 负债 | 充值款先收后耗，未消耗的部分；积分消耗时转收入 |
| 2003 / 2004 | 应付分成—创作者 / 应付提现 | 负债 | 已成交未结算的创作者分成（与 `mt_settlements` 对应）/ 已批准未打款的提现 |
| 6001 | 主营业务收入—订阅 | 收入 | 按月摊销确认的订阅收入 |
| 6002 / 6003 | 主营业务收入—积分消耗 / 集市抽成 | 收入 | 积分被消耗时确认的收入 / 平台抽成部分 |
| 5001 | 主营业务成本—上游模型 | 成本 | relay 代付的上游账单 |
| 5002 / 5004 | 渠道手续费 / 提现手续费 | 成本 | 微信/支付宝/银行的手续费支出 / 提现打款的手续费支出 |
| 5003 | 分成成本—创作者 | 成本 | 付给创作者的分成（与 6003 对应的一笔成交的两面） |
**为什么这样设计**：科目是最小可用，不是全量会计科目——只覆盖“收订阅、收充值、卖积分消耗、抽集市、付上游、付渠道费、付创作者、付提现”这八件事，多一个科目都是未来的事。`2002 预收—积分充值`是关键：充值当时不算收入（钱收了、积分还没花），消耗时才从负债转收入，否则“充 40 元”当天就虚增收入。

#### 2.2.2 `mt_cash_ledger`（现金流水表，新建，复式）
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `id` | TEXT PK | 分录行 ID |
| `entry_id` / `org_id` | TEXT NOT NULL，FK | 一笔业务的凭证号（同一笔业务的借贷两行共享，借贷相等以它分组校验）/ 归属组织（平台账记平台组织下，创作者分成记创作者组织下，见 §3） |
| `account_code` | TEXT NOT NULL，FK → `mt_chart_of_accounts(code)` | 科目 |
| `direction` | TEXT NOT NULL，CHECK IN (`debit`, `credit`) | 借 / 贷 |
| `amount_minor` / `currency` | BIGINT NOT NULL，CHECK > 0 / TEXT NOT NULL，默认 `'CNY'` | 金额（分），正数；方向由 `direction` 表示，不用负数金额；币种（预留多币种，见 §5） |
| `source_type` / `source_id` / `order_id` | TEXT NOT NULL / TEXT NULL | 来源（`order` / `payment` / `refund` / `settlement` / `payout` / `recognition` + 对应 ID）/ 关联订单（`mt_orders.id` 或 `mt_credit_orders.id`，纯手续费分录可为空） |
| `created_at_ms` | BIGINT NOT NULL | 入账时间 |
索引与约束：`INDEX (entry_id)`（分组校验借贷相等）；`INDEX (org_id, account_code, created_at_ms)`（科目余额查询）；`INDEX (source_type, source_id)`（按来源追溯）。**为什么这样设计**：复式只用“借贷两行 + 共享凭证号”实现，不另建凭证头表——凭证头的信息（来源、订单、时间）已在每行上，少一张表就少一处不一致。金额只存正数、方向单独一列，是为 `SUM(CASE WHEN direction='debit' ...)` 的科目余额计算不被负号歧义污染。`CHECK (amount_minor > 0)` 拦住 0 元分录与负数分录（冲正用反向分录，不用负数）。

### 2.3 订单与支付
#### 2.3.1 `mt_credit_orders`（充值订单表，新建）
与现有 `mt_orders` 的分工：`mt_orders` 是订阅/套餐订单（`plan_code` + `plan_snapshot_json` + `campaign_snapshot_json`，状态 `created/pending/paid/failed/refunded`），继续走它；积分充值没有 `plan_code`，不硬塞进 `mt_orders`，单立一张充值订单表，字段照抄 `mt_orders` 的习惯。
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `id` | TEXT PK | 订单 ID（对外订单号即此 ID；渠道单号另记在 `mt_payments.provider_order_id`，不混） |
| `org_id` / `user_id` | TEXT NOT NULL，FK | 下单组织 / 下单人 |
| `idempotency_key` | TEXT NOT NULL | 幂等键；`UNIQUE (org_id,user_id,idempotency_key)`（照抄 `mt_orders`） |
| `points` | BIGINT NOT NULL，CHECK > 0 | 购买积分（整数；Noah 算例：40 元买 2000 积分——该算例是计费模型的设计输入，不是本表的默认值） |
| `amount_minor` | BIGINT NOT NULL，CHECK ≥ 0 | 应付金额（分） |
| `payable_minor` | BIGINT NOT NULL，CHECK ≥ 0 | 实付金额（分，扣优惠后）；无优惠时等于 `amount_minor` |
| `currency` | TEXT NOT NULL，默认 `'CNY'` | 币种 |
| `provider` | TEXT NOT NULL，CHECK IN (`sandbox`,`wechat`,`alipay`,`stripe`) | 支付渠道（照抄 `mt_orders.provider` 的枚举；`sandbox` 仅测试用） |
| `status` | TEXT NOT NULL，CHECK IN (`created`,`pending`,`paid`,`failed`,`cancelled`,`refunded`) | 状态机：待支付 → 已支付 →（退款时）已退款；`cancelled` 仅支付前 |
| `paid_at_ms` / `refunded_at_ms` | BIGINT NULL | 支付 / 退款完成时间（未发生为空） |
| `created_at_ms` / `updated_at_ms` | BIGINT NOT NULL | —；索引：`UNIQUE (org_id,user_id,idempotency_key)`，`INDEX (org_id, created_at_ms)`，`INDEX (status, created_at_ms)` |

#### 2.3.2 `mt_payments`（支付记录表，新建）
与现有 `mt_payment_events` 的分工：`mt_payment_events` 是渠道回调事件原样记录（`provider` + `event_id` 主键 + `payload_hash` + `event_type`），继续做“回调去重与存证”；`mt_payments` 是“这笔钱付到哪一步”的业务记录，一笔订单可有多条支付记录（重试、部分支付、分渠道）。
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `id` | TEXT PK | 支付记录 ID |
| `order_id` / `order_kind` / `org_id` | TEXT NOT NULL | 关联订单（`mt_orders.id` 或 `mt_credit_orders.id`）/ 订单类型（`plan` 订阅/套餐 / `credit` 积分充值）/ 归属组织 |
| `provider` | TEXT NOT NULL，CHECK IN (`sandbox`,`wechat`,`alipay`,`stripe`) | 渠道（同 `mt_orders.provider` 枚举） |
| `provider_order_id` | TEXT NULL | 渠道单号（渠道返回后填；**待填**：商户号未申请、渠道未接通前恒为空，见 §6） |
| `amount_minor` | BIGINT NOT NULL，CHECK > 0 | 支付金额（分） |
| `fee_minor` / `fee_confirmed` | BIGINT NOT NULL，CHECK ≥ 0 / INTEGER NOT NULL，CHECK IN (0,1) | 渠道手续费（分；渠道结算单返回后填，之前为 0）/ 是否已确认（对账后置 1） |
| `currency` | TEXT NOT NULL，默认 `'CNY'` | 币种 |
| `status` | TEXT NOT NULL，CHECK IN (`pending`,`paid`,`reconciled`,`anomaly`,`failed`) | 状态机：待支付 → 已支付 → 已对账 →（差异时）异常；`failed` 为终态 |
| `paid_at_ms` / `reconciled_at_ms` | BIGINT NULL | 支付 / 对账完成时间（未发生为空）；索引：`UNIQUE (provider, provider_order_id)`，`INDEX (order_id)`，`INDEX (status, created_at_ms)` |
| `created_at_ms` / `updated_at_ms` | BIGINT NOT NULL | — |

#### 2.3.3 `mt_refunds`（退款单表，新建）
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `id` | TEXT PK | 退款单 ID |
| `order_id` / `order_kind` / `payment_id` | TEXT NOT NULL / TEXT NULL | 同 `mt_payments`（`plan` / `credit`）/ 原支付记录（`mt_payments.id`，未查到时为空并进异常单） |
| `org_id` / `user_id` | TEXT NOT NULL，FK | 申请人组织 / 申请人 |
| `amount_minor` | BIGINT NOT NULL，CHECK > 0 | 退款金额（分）；≤ 原支付金额（应用层校验 + 对账校验，见 §3） |
| `points_returned` | BIGINT NOT NULL，CHECK ≥ 0 | 退回积分（充值订单退款时：已消耗的积分不退，只退未消耗部分；`0` 表示纯现金退款不涉及积分） |
| `reason` | TEXT NOT NULL | 退款原因（用户申请 / 支付异常 / 重复扣费） |
| `provider_refund_id` | TEXT NULL | 渠道退款单号（**待填**：渠道未接通前恒为空，见 §6） |
| `status` | TEXT NOT NULL，CHECK IN (`pending`,`approved`,`rejected`,`paid`,`failed`) | 申请 → 审批 → 打款；`rejected`/`failed` 为终态 |
| `reviewed_by` / `reviewed_at_ms` | TEXT / BIGINT NULL | 审批人 / 审批时间（未审批为空） |
| `paid_at_ms` | BIGINT NULL | 退款到账时间 |
| `created_at_ms` / `updated_at_ms` | BIGINT NOT NULL | —；索引：`INDEX (order_id)`，`INDEX (status, created_at_ms)` |

### 2.4 分成与结算
#### 2.4.1 `mt_revenue_share_rules`（分成规则表，新建）
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `id` | TEXT PK | 规则 ID |
| `scope_type` | TEXT NOT NULL，CHECK IN (`skill`,`template`,`all`) | 适用范围：单个 Skill / 单个模板 / 全站默认 |
| `scope_id` | TEXT NULL | Skill/模板 ID；`scope_type='all'` 时为空 |
| `platform_share_bp` / `creator_share_bp` | INTEGER NOT NULL | 平台抽成 / 创作者分成（基点）。平台区间是 Noah 定下的 10–15%（1000–1500 bp），超区间数据库层拒绝写入；`CHECK (platform_share_bp + creator_share_bp = 10000)`，两者之和恒为 100% | <!-- WALL-CLAIM-OK: 基点换算/熔断阈值口径，非覆盖率断言 -->
| `effective_from_ms` / `effective_to_ms` | BIGINT NOT NULL / BIGINT NULL | 生效起止；`effective_to_ms` 为空表示现行规则。规则变更不改旧行、只新增行并停用旧行（规则变更须提前通知并给过渡期，见生态闭环 §5.7 第 5 条） |
| `active` | INTEGER NOT NULL，CHECK IN (0,1) | 是否现行；同一 `(scope_type, scope_id)` 同时只能有一行 `active=1`（应用层保证，见 §3） |
| `created_by` / `created_at_ms` | TEXT NOT NULL / BIGINT NOT NULL | 制定人 / 制定时间 |
索引：`INDEX (scope_type, scope_id, active)`。**为什么这样设计**：比例用基点整数存，区间用 CHECK 锁死——10–15% 是 Noah 的决定，不是可随手改的配置；改区间要改 CHECK（即改迁移），不是改一行数据。规则行只增不改，历史成交永远按成交时的规则结算，翻旧账有据可查。

#### 2.4.2 `mt_revenue_share_details`（分成明细表，新建）
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `id` | TEXT PK | 明细 ID |
| `order_id` | TEXT NOT NULL | 成交订单（付费 Skill/模板的购买订单，`mt_orders.id` 或 `mt_credit_orders.id`，由 `order_kind` 区分） |
| `order_kind` | TEXT NOT NULL，CHECK IN (`plan`,`credit`) | 同 `mt_payments` |
| `seller_org_id` / `seller_user_id` | TEXT NOT NULL，FK | 创作者组织 / 创作者 |
| `scope_type` / `scope_id` | TEXT NOT NULL / TEXT NULL | 成交的 Skill/模板 |
| `gross_minor` | BIGINT NOT NULL，CHECK ≥ 0 | 成交总额（分） |
| `platform_minor` | BIGINT NOT NULL，CHECK ≥ 0 | 平台抽成（分） |
| `creator_minor` | BIGINT NOT NULL，CHECK ≥ 0 | 创作者应得（分）；`CHECK (platform_minor + creator_minor = gross_minor)` |
| `rule_id` | TEXT NOT NULL，FK → `mt_revenue_share_rules(id)` | 成交时适用的规则行快照（规则变了，旧明细不跟着变） |
| `platform_share_bp` / `creator_share_bp` | INTEGER NOT NULL | 成交时快照的比例（冗余进明细，结算时不用回查规则表）；索引：`INDEX (seller_org_id, created_at_ms)`，`INDEX (settlement_id)`，`INDEX (order_id)` |
| `settlement_id` | TEXT NULL，FK → `mt_settlements(id)` | 所属结算单；未结算为空，结算后回填 |
| `status` | TEXT NOT NULL，CHECK IN (`pending`,`settled`,`voided`) | 待结算 / 已结算 / 已作废（退款作废时走本状态，不删行） |
| `created_at_ms` | BIGINT NOT NULL | 成交时间 |

#### 2.4.3 `mt_settlements`（结算单表，新建，月结）
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `id` | TEXT PK | 结算单 ID |
| `seller_org_id` / `seller_user_id` | TEXT NOT NULL，FK | 创作者组织 / 创作者 |
| `period_start_ms` / `period_end_ms` | BIGINT NOT NULL | 结算周期（自然月，Asia/Shanghai 切分，与配额周期同一时区口径） |
| `gross_minor` | BIGINT NOT NULL，CHECK ≥ 0 | 本期成交总额（分）= 本期分成明细 `gross_minor` 之和（见 §3 校验） |
| `platform_minor` | BIGINT NOT NULL，CHECK ≥ 0 | 本期平台抽成合计（分） |
| `payable_minor` / `paid_minor` / `currency` | BIGINT NOT NULL，CHECK ≥ 0 / TEXT NOT NULL，默认 `'CNY'` | 应付创作者（分）= 本期分成明细 `creator_minor` 之和 / 已付金额（分，`CHECK (paid_minor <= payable_minor)`）/ 结算币种 |
| `status` | TEXT NOT NULL，CHECK IN (`draft`,`confirmed`,`paying`,`paid`,`disputed`) | 草稿 → 已确认 → 打款中 → 已付清 →（争议时）争议中 |
| `confirmed_by` / `confirmed_at_ms` | TEXT / BIGINT NULL | 确认人 / 确认时间 |
| `paid_at_ms` | BIGINT NULL | 付清时间 |
| `created_at_ms` / `updated_at_ms` | BIGINT NOT NULL | —；索引：`UNIQUE (seller_org_id, period_start_ms)`（同一创作者同一周期只出一张结算单），`INDEX (status, created_at_ms)` |

#### 2.4.4 `mt_payouts`（提现申请表，新建）
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `id` | TEXT PK | 提现申请 ID |
| `org_id` / `user_id` | TEXT NOT NULL，FK | 申请人组织 / 申请人（创作者本人） |
| `amount_minor` | BIGINT NOT NULL，CHECK > 0 | 提现金额（分）；≤ 可提余额（见 §3） |
| `fee_minor` / `net_minor` / `currency` | BIGINT NOT NULL，CHECK ≥ 0 / TEXT NOT NULL，默认 `'CNY'` | 提现手续费（分；打款渠道返回后填，之前为 0）/ 实到金额（分，`CHECK (net_minor = amount_minor - fee_minor)`）/ 币种 |
| `real_name_masked` | TEXT NULL | 实名（脱敏：只存“张*三”式掩码，**不存全名**；**待填**：实名认证未接通前恒为空，见 §6） |
| `bank_name` / `bank_account_last4` | TEXT NULL | 银行名（如“招商银行”）/ 银行卡后四位（只存后四位，**绝不存完整卡号**；均为**待填**，见 §6） |
| `min_threshold_minor` | BIGINT NOT NULL | 申请时适用的起提门槛（分，快照进申请行；门槛值本身待 Noah 定，不编数字） |
| `status` | TEXT NOT NULL，CHECK IN (`pending`,`approved`,`rejected`,`paying`,`paid`,`failed`) | 状态机：申请 → 审批 → 打款中 → 已到账；`rejected`/`failed` 为终态 |
| `reviewed_by` / `reviewed_at_ms` | TEXT / BIGINT NULL | 审批人 / 审批时间 |
| `paid_at_ms` | BIGINT NULL | 到账时间 |
| `created_at_ms` / `updated_at_ms` | BIGINT NOT NULL | — |
索引：`INDEX (org_id, created_at_ms)`；`INDEX (status, created_at_ms)`。**为什么这样设计**：敏感字段只存脱敏结果——后四位与掩码姓名是“能对上账、不能还原出卡”的最大信息量；完整卡号与身份证号**不在任何表里出现**，打款走成熟渠道时由渠道侧持有。`min_threshold_minor` 快照进申请行，是为门槛日后调整时，旧申请仍按申请时的门槛复核。

### 2.5 订阅
#### 2.5.1 `mt_subscriptions`（订阅表，新建）
与现有 `mt_entitlements` 的分工：`mt_entitlements` 是“权益已发放”的凭证（`source_order_id` 唯一、起止时间、active/revoked），继续做发放记录；`mt_subscriptions` 是“订阅关系本身”（周期、自动续费、权益快照），一订阅对多权益发放。
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `id` | TEXT PK | 订阅 ID |
| `org_id` / `user_id` | TEXT NOT NULL，FK | 订阅组织 / 订阅人 |
| `plan_code` / `plan_version` | TEXT NOT NULL，FK → `mt_plans(code)` / INTEGER NOT NULL | Pro 套餐编码（复用 `mt_plans`；Pro 卖便利不是算力，见生态闭环 §5.2，订阅权益里不含模型调用次数）/ 订阅时套餐版本 |
| `plan_snapshot_json` | TEXT NOT NULL | 订阅时套餐快照（权益清单：云同步、多端接力等；**未跑通的便利不许写进快照**，见 §6） |
| `order_id` / `renew_order_id` | TEXT NOT NULL，FK → `mt_orders(id)` / TEXT NULL | 首期订单 / 续费订单（未续费为空） |
| `period` | TEXT NOT NULL，CHECK IN (`month`,`year`) | 周期：月 / 年 |
| `starts_at_ms` / `ends_at_ms` | BIGINT NOT NULL | 本期起止（`CHECK (ends_at_ms > starts_at_ms)`） |
| `auto_renew` | INTEGER NOT NULL，CHECK IN (0,1) | 自动续费开关（用户可随时关） |
| `status` | TEXT NOT NULL，CHECK IN (`active`,`past_due`,`cancelled`,`expired`) | 生效中 / 逾期未付 / 已取消 / 已到期 |
| `cancelled_at_ms` | BIGINT NULL | 取消时间（取消后本期权益用到期满，不立即收回） |
| `created_at_ms` / `updated_at_ms` | BIGINT NOT NULL | —；索引：`INDEX (org_id, status)`，`INDEX (ends_at_ms)`（到期续费扫描） |

#### 2.5.2 `mt_revenue_recognition`（订阅收入确认表，新建，按月摊销）
收入确认规则：**订阅费在收款时全额记负债（`2001 预收账款—订阅`），按服务期逐月摊销转收入（`6001 主营业务收入—订阅`）**。每月确认额 = 订阅总价 ÷ 周期月数（整数分，尾差进最后一期）；提前取消且未到期的部分不确认、按退款规则处理；赠送期、试用期不确认收入（无对价）。
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `id` | TEXT PK | 确认记录 ID |
| `subscription_id` / `org_id` | TEXT NOT NULL，FK | 所属订阅 / 归属组织 |
| `period_start_ms` / `period_end_ms` | BIGINT NOT NULL | 本确认期（自然月） |
| `amount_minor` / `currency` | BIGINT NOT NULL，CHECK ≥ 0 / TEXT NOT NULL，默认 `'CNY'` | 本期确认收入（分）/ 币种 |
| `entry_id` | TEXT NOT NULL | 对应复式凭证号（`mt_cash_ledger.entry_id`：借 2001、贷 6001） |
| `status` | TEXT NOT NULL，CHECK IN (`scheduled`,`recognized`,`reversed`) | 待确认 / 已确认 / 已冲回 |
| `recognized_at_ms` | BIGINT NULL | 确认时间（未确认为空） |
| `created_at_ms` | BIGINT NOT NULL | —；索引：`UNIQUE (subscription_id, period_start_ms)`（同一订阅同一月只确认一次），`INDEX (status, period_start_ms)` |

### 2.6 对账与风控
#### 2.6.1 `mt_reconciliations`（渠道对账单表，新建，日对账）
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `id` | TEXT PK | 对账单 ID |
| `provider` | TEXT NOT NULL，CHECK IN (`sandbox`,`wechat`,`alipay`,`stripe`) | 渠道 |
| `recon_date` | TEXT NOT NULL | 对账日期（`YYYY-MM-DD`，Asia/Shanghai） |
| `channel_total_minor` | BIGINT NOT NULL，CHECK ≥ 0 | 渠道账单总额（分；渠道文件返回后填，**待填**：渠道未接通前无此文件，见 §6） |
| `platform_total_minor` / `diff_minor` | BIGINT NOT NULL | 平台侧当日已支付总额（分，由 `mt_payments` 汇总）/ 差额（分）= 渠道 − 平台，`CHECK (diff_minor = channel_total_minor - platform_total_minor)` |
| `long_count` / `short_count` | INTEGER NOT NULL，CHECK ≥ 0 | 长款 / 短款笔数（渠道多记 / 平台多记的笔数） |
| `fee_total_minor` | BIGINT NOT NULL，CHECK ≥ 0 | 当日渠道手续费合计（分；对账后回填 `mt_payments.fee_minor` 的依据） |
| `status` | TEXT NOT NULL，CHECK IN (`pending`,`matched`,`diff`,`resolved`) | 待对账 / 已平 / 有差异 / 差异已处理 |
| `resolved_by` / `resolved_at_ms` | TEXT / BIGINT NULL | 差异处理人 / 处理时间 |
| `created_at_ms` / `updated_at_ms` | BIGINT NOT NULL | —；索引：`UNIQUE (provider, recon_date)`（一渠道一日一单），`INDEX (status, recon_date)` |

#### 2.6.2 `mt_exceptions`（异常单表，新建）
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `id` | TEXT PK | 异常单 ID |
| `kind` | TEXT NOT NULL，CHECK IN (`recon_diff`,`payment_anomaly`,`settlement_dispute`,`refund_abuse`,`other`) | 对账差异 / 支付异常 / 结算争议 / 退款套利嫌疑 / 其他 |
| `source_type` / `source_id` / `org_id` / `amount_minor` | TEXT NOT NULL / TEXT NULL / BIGINT NULL | 来源（`reconciliation` / `payment` / `settlement` / `refund` / `risk_event` + 对应 ID）/ 涉及组织（平台级异常可为空）/ 涉及金额（分，无金额的异常为空） |
| `detail_json` | TEXT NOT NULL | 异常详情（JSON：差异明细、渠道返回、双方账面值） |
| `status` | TEXT NOT NULL，CHECK IN (`open`,`investigating`,`resolved`,`closed_no_action`) | 待处理 → 处理中 → 已解决 / 关闭（无需处理） |
| `assignee` / `resolved_by` | TEXT NULL | 处理人 / 解决人 |
| `resolution` | TEXT NULL | 处理结论（人写，不许为空就关单） |
| `created_at_ms` / `updated_at_ms` / `resolved_at_ms` | BIGINT NOT NULL / BIGINT NOT NULL / BIGINT NULL | — |
索引：`INDEX (kind, status)`；`INDEX (source_type, source_id)`。**为什么这样设计**：异常单是工单，不是日志——有状态、有负责人、有结论才能关；`resolution` 为空不许关单（应用层校验），防“点了关闭、没人知道怎么解决的”。

#### 2.6.3 `mt_audit_log`（审计日志表，复用已有，不改结构）
001_init.sql 已有：`id`、`org_id`、`actor_type`（`user/admin/system`）、`actor_id`、`action`、`object_type`、`object_id`、`request_id`、`before_json`、`after_json`、`result`、`created_at_ms`；且在 `APPEND_ONLY_TABLES` 清单里。财务侧的使用约定（不改表，只定写法）：

- 所有人工改账动作（审批退款、确认结算单、处理异常单、调整分成规则、手工冲正）必须写审计行，`before_json`/`after_json` 存改前改后完整值（敏感字段脱敏后存），`request_id` 串联同一次请求的全部审计行；系统自动动作（支付回调入账、月末摊销）以 `actor_type='system'` 写行，`actor_id` 为任务名（如 `recon-daily`）。审计日志只追加、不修改、不删除；查询只按 `object_type/object_id` 与时间范围，不做全文检索。

#### 2.6.4 `mt_risk_events`（风控事件表，新建）
与 `mt_audit_log` 的分工：审计日志记“发生了什么操作”，风控事件记“检测到了什么可疑模式”；一条风控事件可引用多条审计行（`detail_json` 里列 `audit_ids`），反之不然。
| 字段 | 类型 | 含义与约束 |
|---|---|---|
| `id` | TEXT PK | 事件 ID |
| `kind` / `severity` | TEXT NOT NULL，CHECK IN (`batch_register`,`abnormal_consume`,`refund_arbitrage`,`batch_payout`,`other`) / CHECK IN (`low`,`medium`,`high`) | 批量注册 / 异常消耗 / 退款套利 / 批量提现 / 其他 / 等级 |
| `org_id` / `user_id` | TEXT NULL，FK | 涉及组织 / 用户（未定位到人时为空） |
| `signal_json` | TEXT NOT NULL | 触发信号（JSON：规则名、阈值、命中值，如“1 小时 50 次充值退款”——阈值本身是风控规则配置，不在本表定值） |
| `action_taken` | TEXT NOT NULL，CHECK IN (`none`,`flagged`,`frozen`,`blocked`) | 已采取动作：仅标记 / 冻结相关款项 / 拦截后续操作；冻结与拦截必须能追溯到本行 |
| `status` | TEXT NOT NULL，CHECK IN (`open`,`reviewing`,`confirmed`,`false_positive`) | 待复核 → 复核中 → 确认违规 / 误报 |
| `reviewed_by` / `reviewed_at_ms` | TEXT / BIGINT NULL | 复核人 / 复核时间 |
| `created_at_ms` / `updated_at_ms` | BIGINT NOT NULL | — |
索引：`INDEX (kind, status)`；`INDEX (org_id, created_at_ms)`。**为什么这样设计**：检测与处置分离——检测只产生事件、不直接扣钱；冻结/拦截是 `action_taken` 里的显式动作，必须有人复核才能从 `flagged` 升级；误报有出口（`false_positive`），防风控把正常创作者的结算冻住后无处申诉。

## 3. 关键关系与约束
### 3.1 关系图（文字版）
`mt_users` → `mt_memberships` → `mt_orgs` → 各财务表：`mt_credit_accounts` → `mt_credit_ledger` → `mt_deferred_debts`（欠账，见 §2.1.3）；`mt_credit_orders` → `mt_payments` → `mt_refunds`；`mt_orders` → `mt_subscriptions` → `mt_revenue_recognition`（权益发放复用已有 `mt_entitlements`）；`mt_cash_ledger` → `mt_chart_of_accounts`；`mt_revenue_share_details` → `mt_settlements` → `mt_payouts`；`mt_reconciliations` → `mt_exceptions` → `mt_risk_events`；`mt_audit_log`（复用）记所有人工改账动作。

外键一律 `ON DELETE RESTRICT`（与现有表一致）：财务记录不随用户/组织删除而消失；组织注销时财务记录归档，不删行。

### 3.2 一致性规则（校验清单，落地时写成定时对账任务，不只靠应用层自觉）
| # | 规则 | 校验方式 |
|---|---|---|
| C1 | 积分流水只追加 | append-only 触发器拦截 `UPDATE`/`DELETE`（进 `APPEND_ONLY_TABLES` 清单）；冲正只能新增 `kind='reversal'` 的反向流水 |
| C2 | 积分余额 = 流水汇总 | `mt_credit_accounts.balance = SUM(delta) - frozen` 逐组织校验；`balance_after` 逐笔连续校验（上一笔的 `balance_after + delta = 本笔 balance_after`） |
| C3 | 现金复式借贷相等 | 同一 `entry_id` 下 `SUM(debit) = SUM(credit)`；单边分录（只有借没有贷）拒绝入账 |
| C4 | 结算单金额 = 分成明细汇总 | `mt_settlements.gross_minor / platform_minor / payable_minor` 分别等于本期该创作者 `status='settled'` 明细的对应列之和；结算单确认时锁表校验 |
| C5 | 提现金额 ≤ 可提余额 | 可提余额 = 已结算未提的 `creator_minor` 之和 − 已申请未到账的提现额；申请时校验，审批时再校验一次（两次校验防并发超提） |
| C6 | 退款金额 ≤ 原支付金额 | 同一订单累计退款 ≤ 原支付 `amount_minor`；充值订单退款时 `points_returned` ≤ 该订单未消耗积分 |
| C7 | 分成比例和为 100% | `platform_share_bp + creator_share_bp = 10000`（CHECK）；分成明细 `platform_minor + creator_minor = gross_minor`（CHECK） | <!-- WALL-CLAIM-OK: 基点换算/熔断阈值口径，非覆盖率断言 -->
| C8 | 订阅收入确认不超预收 | 同一订阅累计已确认 ≤ 该订阅实收金额；确认记录 `UNIQUE (subscription_id, period_start_ms)` 防重复确认 |
| C9 | 渠道单号唯一 | `UNIQUE (provider, provider_order_id)`（`mt_orders` 已有，`mt_payments` 同款）；回调重复投递时以 `mt_payment_events (provider, event_id)` 去重 |
| C10 | 同一组织同一周期一结算单 | `UNIQUE (seller_org_id, period_start_ms)`；同一规则同时只能有一行现行（`active=1` 唯一，应用层保证） |
| C11 | 递延欠账可结算、可设上限 | 单用户未结欠账 `SUM(credits) WHERE status='open' ≤ 500`；充值先按 `created_at` 顺序抵扣未结欠账（只整笔结清，见 §2.1.3），抵扣完余额才增加；欠账不计入 C2 的余额汇总 |
### 3.3 并发控制：乐观锁 + 幂等键，双保险
- **乐观锁**：`mt_credit_accounts.version` 每次余额变动 +1；扣费事务按“读余额与版本号 → 写流水 → 按版本号更新余额（`WHERE version = 旧值`）”执行，`rowcount = 0` 即有人并发改过，重试整事务（最多 3 次，之后报“系统繁忙请重试”，不静默重扣）。结算单确认、提现审批同理，各自在 `updated_at_ms` 旁用状态机 + 版本号防“两个人同时点通过”。
- **幂等键 + 状态机防重入**：充值下单、积分入账、支付回调、退款申请四处入口一律要求调用方传 `idempotency_key`，数据库层 `UNIQUE` 约束是最后一道防线——撞键时返回已存在的那笔记录，不新建、不重复扣费、不报 500；所有状态变更写成“按当前状态断言更新”（如 `UPDATE ... WHERE status='pending'`），`rowcount = 0` 说明已被别人处理过，直接返回当前状态，不重复执行副作用（不重复发积分、不重复打款）。

### 3.4 负余额保护：数据库层 + 应用层双重
- 数据库层：`balance ≥ 0`、`frozen ≥ 0`、`amount_minor ≥ 0` 等 CHECK 约束（SQLite 与 MySQL 均支持 CHECK，迁移时按迁移设计稿 §4 的做法处理旧 CHECK 的命名差异）；`CHECK (paid_minor <= payable_minor)`、`CHECK (net_minor = amount_minor - fee_minor)` 等跨列约束同理。
- 口径（2026-11-30 纠正，以代码为准）：宽限 −50 是**预检放行额度**——预检时余额不足 50 以内仍放行本次任务，不是余额下限；结算时余额扣到 0 为止，缺口记入 `mt_deferred_debts`（递延欠账），余额永不为负（代码 `server/app/relay.py` `_settle_overdraft`：`deferred_credits = max(0, credits - charged_credits)`）；欠账上限 500 只在 `mt_deferred_debts` 表里 enforcement（未结总额 ≤ 500，见 §2.1.3 与校验 C11），不以余额下限表达；与 §2.1.3 第 111 行“欠账不以负余额出现”一致。§2.1 的 `CHECK ≥ 0` 是对的，011 迁移已上桥，不需要新迁移。
- 应用层：扣费前读余额校验（可用余额 = `balance`，冻结额不动）；积分消耗、提现申请、退款三处入口各做一次“余额足够”判断；数据库层 CHECK 是兜底——应用层漏了，数据库层也必须拦住，且拦住时返回业务错误码（不是 500）。例外：本稿不碰 `mt_quota_balances`（不改其语义）；积分余额与 token 额度是两套账，各自的负值保护各自负责。

## 4. API 草图（最小集合）
风格沿用现有 `GET /api/v1/account/usage`（见 `account_api.py`）：只返回本人/本组织数据，不接受“查谁”的参数；未登录 → 401（登录提示）；接口未部署 → 404；缺失字段按格显示“接口未返回该字段”，不补 0、不编造。分页沿用 `account/orders` 的游标风格（`limit` 默认 50、最大 200，`cursor` 为 `created_at_ms:id`，多取一条判 `has_more`）。金额一律 `*_minor`（分），积分一律整数，时间一律毫秒时间戳。
| # | 方法与路径 | 关键入参 | 关键出参 | 说明 |
|---|---|---|---|---|
| 1 | `POST /api/v1/finance/credit-orders`（充值下单） | `points`（整数）、`provider`（`wechat/alipay/stripe/sandbox`）、`idempotency_key` | `id`（订单号）、`amount_minor`、`payable_minor`、`currency`、`status: created`、`provider_order_id`（未接通时接口未返回该字段） | 下单不扣费，只建单；支付成功后由回调入账 |
| 2 | `POST /api/v1/finance/payments/callback`（支付回调，渠道侧调用） | `provider`、`event_id`、`provider_order_id`、`amount_minor`、`event_type` | `status`（`paid/reconciled/anomaly`）、`order_id` | 回调先写 `mt_payment_events` 去重（`(provider,event_id)` 唯一），再更新订单与积分；重复投递返回原结果，不重复入账 |
| 3 | `GET /api/v1/finance/credit-balance`（查余额） | —（按会话取组织） | `balance`（整数积分）、`frozen`、`total_recharged`、`total_consumed`、`currency`；无账户时 `items: []` 风格，不补 0 | 对应 `mt_credit_accounts`；与 usage API 一样，没有记录就不返回汇总字段 |
| 4 | `GET /api/v1/finance/credit-ledger`（查积分流水） | `limit`、`cursor`、`kind`（可选过滤） | `items[]`：`id`、`kind`、`delta`、`balance_after`、`order_id`、`task_id`、`reason`、`created_at_ms`；消耗类带 `billing_snapshot`（`model`、`input_tokens`、`output_tokens`、`period_factor_bp`、`points_charged`；计费模型未定稿的字段接口未返回该字段） | 只追加流水的只读查询 |
| 5 | `GET /api/v1/finance/share-details`（分成明细） | `limit`、`cursor`、`scope_id`（可选） | `items[]`：`order_id`、`gross_minor`、`platform_minor`、`creator_minor`、`platform_share_bp`、`status`、`settlement_id`（未结算时接口未返回该字段） | 创作者查自己的分成；平台侧查全部走管理端接口（另定） |
| 6 | `GET /api/v1/finance/settlements`（结算单） | `limit`、`cursor`、`period_start_ms`（可选） | `items[]`：`id`、`period_start_ms`、`period_end_ms`、`gross_minor`、`payable_minor`、`paid_minor`、`status` | 月结单列表；`paid_minor` 未付清前如实返回已付额，不写“已结清” |
| 7 | `POST /api/v1/finance/payouts`（提现申请） | `amount_minor`、`bank_name`、`bank_account_last4`（只传后四位，不传完整卡号） | `id`、`amount_minor`、`fee_minor`、`net_minor`、`status: pending` | 申请时校验 C5（提现 ≤ 可提余额）；实名未认证时 422 + “实名信息待补” |
| 8 | `GET /api/v1/finance/reconciliations`（对账查询） | `provider`、`recon_date` | `provider`、`recon_date`、`channel_total_minor`、`platform_total_minor`、`diff_minor`、`long_count`、`short_count`、`status`；渠道未接通时 `channel_total_minor` 接口未返回该字段 | 日对账结果查询；有差异时附 `exception_id` |
| 9 | `GET /api/v1/finance/dashboard`（经营仪表盘） | `period_start_ms`、`period_end_ms`（可选，默认本月） | `recharge_minor`（充值收入）、`subscription_minor`（订阅收入）、`share_platform_minor`（平台抽成）、`creator_payable_minor`（应付创作者）、`upstream_cost_minor`（上游成本）、`pending_settlements`（待结算单数） | 全部数字来自真实汇总；任一口径无数据时该格显示“接口未返回该字段”，不补 0。敏感字段规则：银行卡只收、只存后四位（`bank_account_last4`），完整卡号、身份证号、支付密码**永不进入请求体与数据库**；实名只存掩码（`real_name_masked`）；管理端查看完整信息的接口不在本稿范围内（须另行设计权限与脱敏展示，不先承诺）。
| 10 | `GET /api/v1/finance/deferred-debts`（查递延欠账） | `status`（可选过滤，默认 `open`） | `items[]`：`id`、`credits`（正数欠账积分）、`source_task_id`、`status`、`created_at`；`settled_at` 未结清时接口未返回该字段 | 对应 `mt_deferred_debts`（见 §2.1.3）；只返回本人/本组织数据，充值抵扣顺序按 `created_at` 升序（只整笔结清） |

## 5. 迁移与演进
### 5.1 从 `mt_quota_balances` 起步的三步演进路径
| 步 | 做什么 | 表 | 前置条件 |
|---|---|---|---|
| 第 1 步 | 先加积分流水 | `mt_credit_accounts` + `mt_credit_ledger`（+ 计费快照字段）+ `mt_deferred_debts`（递延欠账，见 §2.1.3） | 计费模型文档定稿快照字段；`mt_credit_ledger` 进 `APPEND_ONLY_TABLES` 清单并装触发器 |
| 第 2 步 | 再加现金账本 | `mt_chart_of_accounts` + `mt_cash_ledger` + `mt_credit_orders` + `mt_payments` + `mt_refunds` | 支付渠道至少跑通一个（sandbox 先行，真实渠道后置，见 §6）；与 `mt_ledger_entries` 的合并决策（§1.2）先定 |
| 第 3 步 | 再加分成结算 | `mt_revenue_share_rules` + `mt_revenue_share_details` + `mt_settlements` + `mt_payouts` + `mt_reconciliations` + `mt_exceptions` + `mt_risk_events` + `mt_subscriptions` + `mt_revenue_recognition` | 集市有真实成交；结算流程与支付通道跑通；创作者协议定稿。三步顺序不可颠倒（无积分流水就没法对“扣了多少积分”负责，无现金账本就没法对“收了多少钱”负责）；每步落地后先跑 §3 的 C1–C11 校验，通过再进下一步 |

### 5.2 sqlite → mysql 切换注意点（沿用迁移设计稿的抽象层，不写新迁移脚本）
- **不写新迁移脚本**：切换走迁移设计稿的既定路线——同一份迁移文件、同一套业务代码，翻译只在 `app/sqlcompat.py` + `Connection.execute` 里发生（翻译层是闭集，未枚举形态抛 `ValueError`，不静默放过）；本稿新表的 DDL 按 SQLite 口径写，MySQL 口径由翻译层生成。
- **类型映射 / 唯一键 / 保留字**：`TEXT PRIMARY KEY` / 行内 `UNIQUE` 的 TEXT 列 → `VARCHAR(n)`（默认 128；`email` 320；`idempotency_key` / `provider_order_id` / `source_id` 191，复合键总长 ≤ 3072 字节）；`BIGINT`、`INTEGER`、`CHECK` 两边语义一致，但 MySQL 上旧 CHECK 有自动命名（如 `mt_orders_chk_1`），删改 CHECK 须按子句内容匹配，不可按名删（见迁移设计稿 §2 的 `prepare_billing` 教训）；MySQL 唯一键允许多个 NULL，与 SQLite 的部分唯一索引 `WHERE 列 IS NOT NULL` 语义一致；本稿无 `key` 这类保留字列名，新增字段先查保留字表，命中则反引号包裹。
- **append-only 触发器**：SQLite 的 `RAISE(ABORT)` 触发器在 MySQL 上由翻译层转 `SIGNAL SQLSTATE '45000'`（迁移设计稿 §4）；新表（`mt_credit_ledger`、`mt_cash_ledger`、`mt_audit_log` 已有）落地时同样进 `APPEND_ONLY_TABLES` 清单。
- **字符集与引擎**：新表建表默认 `ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci`（InnoDB 才有行锁与外键；排序规则使不写 `COLLATE` 的比较默认不区分大小写，与 SQLite 的 `COLLATE NOCASE` 口径对齐）。
- **校验**：切换后用 `scripts/migrate_mysql.py` 的 `verify` 子命令逐表校验行数与校验和；数据迁移是大表全读入内存的假设只适用于单机小库，量起来后须改成分批校验（迁移设计稿 §2 的 `migrate_mysql.py` 行）。

### 5.3 多币种预留字段（币种、汇率、汇率来源、结算币种）
| 预留位置 | 字段 | 说明 |
|---|---|---|
| 各金额表 / `mt_payments` / `mt_settlements` / `mt_payouts` | `currency TEXT`（已有，默认 `'CNY'`）/ `fx_rate_bp` + `fx_source` + `settlement_currency`（待加字段） | 每笔金额的币种（单币种阶段恒为 CNY）；汇率用整数基点存（落地时定分母），来源必填，不许用“不知道哪来的汇率”结算；结算币种与交易币种不同时，两笔金额（原币 + 结算币）同时存，不只存换算后的一笔 |
| 未来新增 | `mt_fx_rates`（汇率表，远期） | 日期 + 币种对 + 汇率 + 来源；结算时按结算日汇率快照进结算单，不事后重算 |
多币种现阶段**只预留字段、不实现换算**：单币种跑通之前，任何 `currency ≠ 'CNY'` 的写入应用层直接拒绝（422），不写半吊子换算逻辑。

## 6. 诚实边界：现在没有真实来源的字段（字段先预留、值以后填）
以下字段现在**没有真实来源**，表结构先留出来，值一律为空 / 0 + 未确认标记，不编造、不代填。支付通道未接通、合规未完成（生态闭环 §5.7），目前不能收费，本稿的商业部分只是方向。商户号、渠道密钥、回调验签密钥等凭据**绝不写进表与文档**，只走安全存储 / 环境变量，本稿连占位值都不给。
| 字段 | 所在表 | 为什么现在没有值 | 填值的前提 |
|---|---|---|---|
| `merchant_id`（商户号，待加字段） | `mt_payments`（待加） | 未申请微信/支付宝商户号 | 商户号申请通过并写入配置（不写进代码，见 §6 注） |
| `provider_order_id`（渠道单号） | `mt_payments`、`mt_credit_orders`（经支付表） | 渠道未接通，无渠道返回 | 支付通道跑通第一笔真实回调 |
| `provider_refund_id`（渠道退款单号） | `mt_refunds` | 同上 | 同上 |
| `channel_total_minor` / `fee_total_minor` | `mt_reconciliations` | 无渠道对账文件 | 渠道对账文件接入并跑通一日对账 |
| `fee_minor`（已确认手续费） | `mt_payments`、`mt_payouts` | 费率未谈、渠道未返回 | 对账后按渠道账单回填（`fee_confirmed=1`） |
| `real_name_masked` / `bank_name` / `bank_account_last4` | `mt_payouts` | 实名认证与银行卡绑定未接通 | 实名认证服务接入；完整卡号永不入库（见 §4） |
| `plan_snapshot_json` 中的云同步/多端权益 | `mt_subscriptions` | 云同步与多端接力未跑通（方舟落地计划阶段 3 待定项） | 两端数据同源方案跑通后才写进快照 |
| `billing_snapshot_json.model` 的对外名 | `mt_credit_ledger` | relay 计费未验证（未真实跑通过一笔账单） | 计费模型文档定稿 + 第一笔真实 relay 账单跑通 |
| `invoice_*`（发票信息，待加字段组） | 待加（`mt_invoices` 远期表，不在本稿 17 张内） | 未接入开票服务 | 开票服务接入后另立表，不往现有表里塞 |
| `min_threshold_minor` 的具体数值 | `mt_payouts` | 起提门槛待 Noah 定 | Noah 定数后写入规则配置，不编数字 |
## 附录：待确认 / 待填清单（汇总，交总协调员）
1. **A 路主文档 §2 的账本选型最终结论**——本稿暂按“现金复式、积分单式流水 + 余额表”写，若 A 路改结论，本稿 §0.2 与 §2.2 随之修订。（已核对：与主文档 §2 结论一致，无需修订。）
2. **`mt_cash_ledger` 与 `mt_ledger_entries` 合并还是并存**（§1.2）——须读 002_billing 的 `mt_ledger_entries` 完整字段定义后定。
3. **计费快照字段定稿**——`billing_snapshot_json` 的字段名以并行的计费模型文档为准；时段系数分母、定价版本号规则待计费模型路确认。
4. **起提门槛金额**（`mt_payouts.min_threshold_minor`）——待 Noah 定具体数字，本稿不编。
5. **订阅权益快照内容**——Pro 订阅含哪些便利（云同步/多端接力是否在内），待方舟落地计划阶段 3 的同源方案结论；未跑通的不写进快照。
6. **支付渠道、商户号与打款方式**——微信/支付宝二选一还是都接、商户号谁申请、费率多少，全部待定；渠道接通前所有渠道单号字段恒为空；月结已定（本稿按自然月写），打款走哪家银行/渠道、结算日是哪天，待支付通道跑通后定。
7. **风控阈值**——批量注册、异常消耗、退款套利的触发阈值（次数/时间窗）待风控规则另行定值，本稿只留 `signal_json` 结构。
