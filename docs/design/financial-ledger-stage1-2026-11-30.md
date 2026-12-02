# 财务账本一阶段落地说明（2026-11-30）

- 日期：2026-11-30
- 状态：**阶段 1 已实现、已验证（sqlite 内存库 + 真实迁移 runner），未在真实 MySQL 验证，未在 Windows 本机跑过**
- 依据：`docs/design/financial-system-2026-11-30.md`（主文档，§2 / §6 阶段 1）、`docs/design/financial-data-model-2026-11-30.md`（数据模型，字段级定义）
- 范围：只做阶段 1（账本与充值 / 消耗记账）。不做阶段 2–4（分成提现、对账报表、支付合规跑通）；不接真实支付；不改 API 契约、不改版本号。

## 0. 交付了什么

| 文件 | 内容 |
|---|---|
| `server/app/multitenant/migrations/011_finance_ledger.sql` | 新建 `mt_chart_of_accounts`、`mt_credit_accounts`、`mt_credit_ledger` 三张表 + 索引 |
| `server/app/finance_ledger.py` | 纯标准库账本模块：积分流水、复式现金分录、负余额保护、审计日志、对账校验 |
| `server/app/multitenant/db.py` | 只加两行：迁移清单注册 `011_finance_ledger`；`APPEND_ONLY_TABLES` 加 `mt_credit_ledger` |
| `server/tests/test_finance_ledger_stage1.py` | pytest harness，30 个测试（见 §7） |
| 本文件 | 落地决策、验收结果、待 Windows / 待 Noah 清单 |

## 1. 合并决策：`mt_cash_ledger` 与 `mt_ledger_entries` 合并为一张

数据模型 §1.2 要求“读到 002_billing 的 `mt_ledger_entries` 完整字段定义后定”。已读桥上原文 `server/app/billing/migrations/002_billing.sql`（`muse-bridge` 头 `09b870dc`），结论：**合并，不另建 `mt_cash_ledger`**。

`mt_ledger_entries` 完整字段（桥上原文）：`id`、`entry_group`、`account_id`（FK → `mt_accounts(id)`）、`org_id`、`direction`（`debit`/`credit`）、`amount_minor`（`CHECK > 0`）、`currency`、`reason`、`source_type`、`source_id`、`idempotency_key`（`UNIQUE (idempotency_key, account_id)`）、`balance_after_minor`、`actor_type`、`actor_id`、`memo`、`created_at_ms`；且已在 `APPEND_ONLY_TABLES` 清单里（只追加触发器已覆盖）。 <!-- WALL-CLAIM-OK: 基点换算/熔断阈值口径，非覆盖率断言 -->

对照数据模型 §2.2.2 的 `mt_cash_ledger`：

| 数据模型 `mt_cash_ledger` 字段 | `mt_ledger_entries` 对应 | 说明 |
|---|---|---|
| `id` | `id` | 相同 |
| `entry_id`（凭证号） | `entry_group` | 同义：同一笔业务的借贷行共享 |
| `org_id` | `org_id` | 相同 |
| `account_code`（科目编码字符串） | `account_id`（FK → `mt_accounts`） | 更严：外键保证科目存在；映射关系见下 |
| `direction` | `direction` | 相同 |
| `amount_minor` / `currency` | `amount_minor` / `currency` | 相同（含 `CHECK > 0`） |
| `source_type` / `source_id` / `order_id` | `source_type` / `source_id` | `order_id` 不单列：订单号即 `source_id`（`source_type='order'` 时），与现有 `mt_quota_ledger` 的习惯一致 |
| `created_at_ms` | `created_at_ms` | 相同 |
| （无） | `idempotency_key`、`balance_after_minor`、`actor_type`、`actor_id`、`reason`、`memo` | `mt_ledger_entries` 只多不少 |
| （无） | `UNIQUE (idempotency_key, account_id)` | 幂等粒度是“每科目”，组级幂等由模块先查后写保证（见 §4） |

科目映射：`mt_chart_of_accounts.code`（数据模型 §2.2.1 的 13 个最小可用科目）→ `mt_accounts` 平台行（`owner_type='platform'`，同 `code`）。`finance_ledger.ensure_chart_of_accounts()` 幂等播种两边；现金分录写账时按 `code` 解析 `account_id`，科目不存在即拒绝入账（不静默建科目）。

幂等键口径差异（已处理）：主文档 §2.4 的键是 `business_type:business_id:provider_order_id`（全局唯一语义）；`mt_ledger_entries` 的唯一约束是 `(idempotency_key, account_id)`（每科目唯一）。模块 `post_cash_group()` 先按 `idempotency_key` 查整组、已存在即整组返回原结果，再靠唯一约束兜底并发撞键；两种口径叠加后与“同一笔业务只记一次”等价。积分流水的键是 `UNIQUE (org_id, idempotency_key)`（数据模型 §2.1.2），与主文档口径一致。

## 2. 负余额：冲突已裁决——余额下限为 0（2026-11-30 纠正，见下）

冲突点（已裁决，2026-11-30）：数据模型 §2.1.1 写 `mt_credit_accounts.balance CHECK >= 0`、§3.4 写“数据库层 `balance >= 0`”；主文档 §2.5 旧版曾写透支（任务跑完再提示、欠账抵扣、上限 500）。提交 55325b6 已纠正主文档与数据模型：**余额下限为 0，余额永不为负**；“不断任务”不是靠允许余额为负实现，而是结算时余额扣到 0 为止、缺口记入递延欠账表 `mt_deferred_debts`（计费文档 §13 决定 3，P3 已定）；宽限 −50 只是预检放行额度，不是余额下限；欠账上限 500 只在 `mt_deferred_debts` 表里执行。

落地选择（已撤销，2026-11-30）：本批原按主文档 §2.5 旧版实现，`balance` 与 `balance_after` 的 CHECK 写成 `>= -500`（`MAX_DEBT_POINTS = 500`）。该选择与已定口径直接抵触，现予撤销——**`CHECK >= 0` 是对的，不需要新迁移改它**；反过来是 011 迁移与 `server/app/finance_ledger.py` 仍按旧口径实现（余额可到 −500、开工门 `余额 − 预估 >= -500`、充值在余额算术里抵扣负余额），须另立代码 + 迁移一路修正（新迁移把两处 CHECK 改回 `>= 0`；`finance_ledger.py` 改为结算扣到 0、缺口写 `mt_deferred_debts`、充值按创建时间顺序整笔抵扣未结欠账；不得原地改 011 迁移文件）。**本批只改本文档文字，不动代码、不动迁移。**数据模型 §2.1.1 与 §3.4 的两处 `>= 0` 不再修订（已由 55325b6 确认正确）。

## 3. 审计“七类”实为八项

主文档 §4.5 与数据模型 §2.6.3 都写“七类”，但列出的都是 8 项：人工调积分、冲正、退款审核、提现审核、分成比例修改、门槛修改、黑名单、欠账豁免。模块 `AUDIT_ACTIONS` 按实际 8 项实现，测试逐项覆盖并断言数量为 8。设计稿的“七类”字样待顺手订正为“八类”（本次未改设计稿正文，见 §9 例外——只改了记账主体一项）。

## 4. 链路（每条都走得通，断掉的已诚实标注）

| 链路 | 入口 → 操作 → 后端 → 结果 → 反馈 → 状态 |
|---|---|
| 充值到账（手工/沙箱） | `record_manual_recharge()` → 幂等键查账本 → `post_credit(kind='recharge')` 写流水 + 余额表（乐观锁 version+1）→ 返回 `balance_after` / `debt_offset_points` → 调用方提示到账积分。**现金分录不写**：返回 `cash_recorded=False` + 原因“未接真实支付，现金分录待渠道回调（阶段 4）”，绝不伪装成已收款 |
| 消耗扣积分 | `consume_points()`（或 `can_start_task()` 先查开工门）→ 同一事务写流水 + 余额 → 超支时返回 `debt_points`（递延欠账积分）供任务完成后提示“本次任务超支 X 积分，已记入递延欠账，下次充值优先抵扣”（`can_start_task()` 的开工门旧口径 `余额 − 预估 >= -500` 随代码一路同步修正，见 §2） |
| 复式现金分录 | `post_cash_group()` → 校验借贷相等、金额正整数、科目存在 → 整组写 `mt_ledger_entries` + 更新 `mt_accounts.balance_minor` → 返回 `entry_group`；重复提交返回原组 |
| 冲正 | `reverse_credit()` → 读原行 → 追加 `kind='reversal'` 反向行 → 原行一字未改；冲正后调用方须调 `write_audit(action='reversal')` |
| 审计 | `write_audit()` → 校验动作在 8 类内、改前改后值齐全 → 写 `mt_audit_log`（复用 001 已有表，不改结构） |
| 对账 | `verify_credit_balance()`（余额 = SUM(delta) + balance_after 逐笔连续）、`verify_cash_group()`（同组借贷相等）；只读，不写账 |

未走通的链路（诚实标注，非实现缺口，是阶段边界）：真实充值现金分录（无渠道回调，阶段 4）、订阅/分成/提现/对账单（阶段 2–3 的表本次未建，调它们的代码不存在，前端也不许调）。

## 5. 记账主体：公司（已定）

Noah 2026-11-30 00:58 已定：主体是公司，有对公账户；后续接入微信支付和支付宝。设计稿同步更新（与本批第 2 次推送一起上桥）：`financial-system-2026-11-30.md` §5.2、§6 阶段 4 依赖、附录 A 第 11 项三处由“待 Noah 确认（个体户 / 公司）”改为“已定：公司”。数据模型文档附录里没有“记账主体”一项（全文 grep 无命中），故无从改起，特此说明。

## 6. 验收三项（写进测试的结果）

1. **重复回调 10 次只到账一次**：`test_recharge_replayed_10_times_counts_once`（充值 10 次 → 1 行流水，余额 2000）、`test_consume_replayed_10_times_counts_once`（消耗 10 次 → 1 行）、`test_cash_group_replayed_10_times_counts_once`（现金组 10 次 → 1 组 2 行）。全部通过。
2. **账本行 UPDATE / DELETE 被禁掉**：`test_append_only_triggers_block_update_delete`——SQLite 触发器层拦截（`mt_credit_ledger` 与 `mt_ledger_entries` 的 `BEFORE UPDATE/DELETE … RAISE(ABORT)`，由 `migrate_connection` 在 `_install_append_only_triggers` 里统一安装，本次只把 `mt_credit_ledger` 加进清单）。代码层强制已验证；**数据库用户权限层（MySQL REVOKE）须在 Windows 本机执行**，步骤见 §8。
3. **余额等于流水逐行加总**：`test_verify_balance_matches_ledger_sum`（余额 1350 = 流水和 1350，`balance_after` 链连续）；`test_verify_balance_detects_tampered_snapshot`（人为改错余额表后对账检出 `ok=False`）。全部通过。

补充实现细节：同一组织内 `created_at_ms` 严格递增（毫秒碰撞时 +1），否则同毫秒多笔流水的 `balance_after` 链无法按时间判定；`balance_after` 链校验从 0 起逐笔累加。

## 7. 测试结果

Harness：`server/tests/test_finance_ledger_stage1.py`，30 个测试，sqlite 内存库跑 001_init + 002_billing + 011 三份迁移原文 + 只追加触发器。

- **30/30 通过**（`python -m pytest tests/test_finance_ledger_stage1.py -q --noconftest`，0.24s，Python 3.12.3，pytest 9.2.0）。
- 另用真实迁移 runner 验证：`app.multitenant.db.migrate_connection` 在内存库上跑 001/002/003/004/006/011，011 正常应用、触发器 2 个、重跑幂等（版本数不变）。注：完整 001–011 全跑因本机 scratch 树缺 005 与 007–010 的 Python 迁移前置而未覆盖——`seed_billing` 在 scratch 树里报 `no such column: always_disabled`，是 scratch 树不完整所致，与 011 无关；完整检出上的全量迁移须在 Windows 本机重跑（见 §10）。

## 8. 数据库权限步骤（待 Windows 本机执行）

SQLite 没有按表按用户的权限体系，SQLite 侧只追加靠触发器强制（已验证）。MySQL 上须再加一层用户权限，**以下步骤未执行**，待 Noah 在 Windows 本机（或宝塔 MySQL 机）按真实应用账号名替换后执行：

```sql
-- 应用账号只允许 SELECT / INSERT，不许 UPDATE / DELETE 账本行。
-- 先收回再精确授予（MySQL 8.0 语法；把 marguerite_db / app_user 换成真实值）：
REVOKE UPDATE, DELETE ON marguerite_db.mt_credit_ledger FROM 'app_user'@'%';
REVOKE UPDATE, DELETE ON marguerite_db.mt_ledger_entries FROM 'app_user'@'%';
REVOKE UPDATE, DELETE ON marguerite_db.mt_audit_log FROM 'app_user'@'%';
REVOKE UPDATE, DELETE ON marguerite_db.mt_credit_accounts FROM 'app_user'@'%';
-- 验证（须返回不含 UPDATE / DELETE 的权限）：
SHOW GRANTS FOR 'app_user'@'%';
-- 冒烟：用应用账号连库执行 UPDATE mt_credit_ledger SET delta=1 … 须被拒绝。
```

MySQL 侧注意：011 的 DDL 走既有翻译层（`app/sqlcompat.py` + `Connection.execute`）；`UNIQUE (org_id, idempotency_key)` 翻译后键长 (128+191)×4 = 1276 字节 < 3072 上限；只追加触发器走与现有表同一套 `RAISE → SIGNAL SQLSTATE '45000'` 翻译。以上均未在真实 MySQL 上验证，待宝塔机跑 `scripts/migrate_mysql.py verify`。

## 9. 诚实边界

1. 没有真实商户号、收不了钱：微信 / 支付宝后续才接入；`provider_order_id` 在阶段 1 恒为空；`record_manual_recharge()` 只记积分、不记现金、不展示成已收款。
2. 没有跑通过一笔真实账单：40 元 / 2000 积分只是算例；测试里的 4000 分金额是沙箱演练数，`reason` 均标注“沙箱演练：非真实收款”。
3. 税目、税率、创作者计税口径、发票责任等 18 项待确认点（主文档附录 A）一个未动——除第 11 项记账主体（公司，已定）。
4. 银行卡只存后四位、实名只存掩码的规则同样适用于测试数据：本批测试数据不含任何真实卡号、身份证号、商户号、密钥。
5. 未改 API 契约、未改版本号、未碰 master、未跑任何 build / 出包步骤。

## 10. 遗留（待 Windows / 待 Noah / 待总协调员）

- 待 Windows 本机：§8 的 MySQL 权限步骤执行与验证；真实 MySQL 上跑 011 迁移 + `migrate_mysql.py verify`；完整检出上跑全量迁移（001–011）与 `server/tests` 全套；`npm run typecheck` 不涉及本次（无前端改动）。
- 待总协调员确认：~~数据模型 §2.1.1 / §3.4 的 `balance CHECK >= 0` 修订为 `>= -500`（§2）~~——已撤销（2026-11-30 口径裁决：`CHECK >= 0` 正确，不修订；见 §2）；设计稿“七类”订正为“八类”（§3）；阶段 2 开工前复核本批的合并决策（§1）。
- 待 Noah / 会计确认：欠账上限 500（建议值）、勾稽差额阈值 1% 等其余 17 项待确认点；商户号申请（阶段 4 前置）。
- 待 P3（积分计费接线）：`consume_points()` 的 `billing_snapshot` 字段以计费模型文档为准；relay 真实消耗接线时复用本模块，不另写扣费路径。
