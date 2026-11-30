# 组织创建配额接线：注册即授 30 天试用

日期：2026-11-30
状态：已实现、备好待推（未推送）。头 77cea2c（P3、计费-2、文档修正均已上桥；本批基线文件在新头下复核一字未变）。

## 0. 一句话

新组织注册时，在同一事务内授 30 天试用（300,000 token/月），落成与付费组织
同形的四件套——`mt_trials` 行 + `$0` 试用订单 + `mt_entitlements` 行 + 当期
余额行——否则 P3 决定 2（未配置配额的组织调中转默认拦截
`ORG_QUOTA_NOT_CONFIGURED`，409）会把所有新组织挡在门外。

## 1. 为什么只调现成的 `trials.grant` 不够

判定点在 `server/app/relay.py` 预检：`metering.read_balance(org_id)` 返回
`None` 即拦截；`_LiveMetering.read_balance` 只读当期 `mt_quota_balances` 的
token 行，不调 `ensure_period`。

结算必调 `QuotaService.consume` → `QuotaService.ensure_period`
（`server/app/multitenant/quota.py:57`）**必须有 `mt_entitlements` 行**，
否则报 409 `QUOTA_NOT_CONFIGURED`。

`trials.grant` 只建 `mt_trials` 行 + 立即授额 + 授 features + 写审计，不建
entitlement、不建订单。结论（由代码强制得出）：只调现成的 `grant` 不够——
预检能过、结算必炸。试用必须同时有 `mt_trials` 行 + **$0 试用订单 +
`mt_entitlements` 行**，才算跟付费组织同形。

## 2. 落点

| 位置 | 内容 |
|---|---|
| `server/app/billing/migrate.py:329` | `TRIAL_PLAN` 常量：试用计划行定义（唯一真源） |
| `server/app/billing/migrate.py:469-483` | `prepare_subscription_catalog` 末尾播种试用计划行（`ON CONFLICT(code) DO NOTHING`） |
| `server/app/billing/trials.py:15-16` | `TRIAL_DAYS = 30`、`TRIAL_GRANTED_BY = "system:register"` |
| `server/app/billing/trials.py:19-46` | `ensure_trial_plan(connection)`：注册路径的幂等 ensure |
| `server/app/billing/trials.py:49-133` | `grant_at_registration(connection, *, org_id, user_id, base_url="", at_ms=None)` |
| `server/app/multitenant/auth.py:352-354` | `register` 在 membership 插入后、同一事务内调 `grant_at_registration`（函数内懒导入，与现有 `referrals` 风格一致） |
| `server/app/multitenant/auth.py:374` | `register` 返回里加 `trial` 字段（向后兼容的新增字段） |
| `server/app/billing/referrals.py:78-83` | `reward_on_first_paid` 的首单计数排除试用订单（`trial_id IS NULL`）——见 §6 |
| `server/app/multitenant/quota.py:94-114` | `ensure_period` 多权益叠加时把余额行上限对齐到总额度——见 §7 |
| `server/app/billing/quota_ledger.py:47-58` | `grant_plan` 授额后把 `hard_limit` 抬到至少覆盖已授总额度——见 §7 |
| `server/tests/multitenant/test_org_trial_quota.py` | 新测试 7 个（见 §9） |

### 2.1 试用计划行

code `trial`，version 1，name `试用`，price_minor 0，currency `CNY`，
token_quota **300000**，edg_quota 0，quota_period `month`，
token_soft_limit 300000，token_hard_limit 300000，token_overage_policy
`reject`，edg_soft/hard 0，edg_overage `reject`，active 1，tier_id NULL，
features_json `["workbench.chat"]`。

- `tier_id` 为空：不挂任何授权档。`features.grant_plan_features` 经
  `plan_feature_keys` 判定：有 tier_id 时读 `license_tiers.feature_keys_json`，
  无 tier_id 时退回本行 `features_json`。免费档
  （`website/license-tiers.json` 的 personal_noncommercial）的 feature_keys
  是 `["workbench.chat"]`，试用照抄这一档。
- 播种分两处：`prepare_subscription_catalog` 只在 008 迁移首次应用时跑，
  已应用过的库不再重跑，因此它只负责新库；已存在的库由注册路径的
  `ensure_trial_plan` 幂等补齐（`INSERT … ON CONFLICT(code) DO NOTHING`，
  与 `_seed_plans` 同款写法）。运营改过试用行时两处都原样保留，绝不覆盖。
  注册永不因计划行缺失而失败；计划行仍缺失时报 500 `TRIAL_PLAN_MISSING`。

### 2.2 注册时授试用（`grant_at_registration`，同一事务内）

1. `ensure_trial_plan` 保证计划行存在；
2. 插 `mt_trials` 行（days=30，granted_by=`system:register`，status active，
   ends=at+30 天）；
3. 插 $0 试用订单（provider `sandbox`，status 经 `order_state.transition`
   由 created → pending → paid——状态机白名单不允许 created 直跳 paid，
   paid_at_ms=at，amount/payable/discount/balance 均为 0，plan_snapshot_json
   照抄计划行、campaign_snapshot_json 为 `{}`，trial_id 指向试用行，
   idempotency_key 用 `f"trial:{org_id}"`）；
4. 插 `mt_entitlements` 行（source_order_id=试用订单，plan `trial`，
   starts=at，ends=at+30 天，照抄 `_mark_paid` 里
   `ON CONFLICT(source_order_id) DO NOTHING` 的写法，并同样校验回读行）；
5. 调一次 `quota_ledger.grant_plan`（source_type `period`，source_id
   `f"{order_id}:{period_start}"`，与 `_mark_paid` 同款——这是注册后立即
   能在当期余额里看到配额的保证）；
6. 授 features（source_type `trial`，source_id=trial_id，ends_at_ms=ends，
   与 `trials.grant` 同款）；
7. 写审计（沿用现有 action 名：`trial.grant`、`entitlement.grant`，
   actor 为 system / `system:register`）。

**绝不走 `PaymentService.create_order`**：它的自助 tier 门禁会挡 0 元档，且
`_mark_paid` 会触发 rewards/coupons/receipts/referrals，
`referrals.reward_on_first_paid` 绝不能对 $0 试用跑。本函数只写订单/权益/
额度/能力/审计五类行，不碰余额账本、不发奖励、不留优惠券。

### 2.3 立即授额与懒授额不会双倍

`quota_ledger.grant_plan` 与 `QuotaService.ensure_period` 用同一 source_id
（`f"{order_id}:{period_start}"`）。账本唯一键是
`(org_id, unit, period_start_ms, reason, source_type, source_id)`，两次写入
的 reason 都是 `grant`、source_type 都是 `period`，第二次命中唯一键后
`ON CONFLICT DO NOTHING`，只留一行 300_000。测试 ② 钉死这一点。

## 3. 试用数额与依据

试用 = 入门付费档 personal_commercial（39 元 / 3,000,000 token/月）的 1/10；
体验量约 37 次对话任务或约 12 次编程任务（计费文档任务画像：chat 1 积分、
coding 3 积分，1 积分 = 8000 输入 token）；成本上限：全按最贵输出价烧完 =
300,000 ÷ 2000 × $0.0024 = $0.36 ≈ ¥2.52/组织，期望混合约 ¥0.5–1；
免费档 token_quota 为 0（本地 BYOK，不含中转额度），所以试用必须 30 天到期，
到期后 expire_due 回收未用额度、ensure_period 不再授额，否则变相成为永久
免费中转档；试用期内按自然月授额，窗口跨月时最多授两个自然月，总量上限
60 万 token。

补充说明（实现口径）：

- “按自然月授额”是 `quota_period='month'` + `period_bounds` 按
  Asia/Shanghai 自然月切分。注册日在月末时，30 天窗口横跨两个自然月，
  `ensure_period` 在每个自然月各授一次 300_000（各月独立 source_id，
  各月独立 `mt_quota_balances` 行），总量上限 60 万 token。到期日一到，
  `expire_due` 关闭试用并按 `_revoke_quota` 只回收未用额度（已消耗部分
  无法追回，`granted` 永不小于 `consumed`）。
- 30 天到期是硬性的：`mt_trials.ends_at_ms` 与 `mt_entitlements.ends_at_ms`
  写的是同一个 ends；到期后 `ensure_period` 找不到有效权益，报
  `QUOTA_NOT_CONFIGURED`。后台手动续期只能走现有 `trials.grant` 再发一次
  （受 `TRIAL_ALREADY_ACTIVE` 409 保护，同一组织同时只能有一个进行中试用）。

## 4. 与 P3 决定 2 的关系

- 决定 2 把“未配置配额的组织调中转”从静默放行改为默认拦截
  （`ORG_QUOTA_NOT_CONFIGURED`，409）。本批是它的配套接线：没有本批，
  每一个新组织注册后第一次调中转就会被拦截——决定 2 的拦截本意是挡
  “没配额的组织”，不是挡“刚注册的组织”。
- 注册后当期 `mt_quota_balances` 行立即存在（granted=300_000），
  `_LiveMetering.read_balance` 非空，预检放行；结算 `consume` 走
  `ensure_period` 找到试用权益，正常扣减。
- 本批不改 `relay.py` 与 `relay_credits.py`（P3 批冻结中），不改 P3 的
  判定逻辑，只负责让新组织在判定点有合法余额。

## 5. 可见性（已核实，无需新接口）

- 后台组织详情：`server/app/billing/admin_api.py:379` 的 `trials` 列表
  直接调 `trials.list_for_org` 读 `mt_trials`，新组织的试用行天然可见；
  `GET /trials`（admin_api.py:1047）同理。
- 余额接口：`server/app/multitenant/api.py:796`
  `GET /orgs/{org_id}/quota/balances` 读最新 `mt_quota_balances` 行；
  注册后当期行已存在，返回 200（不再是 404 `QUOTA_BALANCE_NOT_FOUND`），
  `available` = granted − consumed。
- 另：后台总览的 `paid_orders` 计数（admin_api.py:301）会把 $0 试用订单
  也数进去（金额汇总不受影响，试用订单 amount 为 0）。这是展示口径的
  已知小瑕疵，未在本批改——若后续认为试用订单不应计入付费订单数，再
  单独改该处统计口径。

## 6. 设计之外的必要修复 ①：试用订单不得占用“首笔付费”名额

实现中发现的真缺陷（设计稿未提及，但测试 ⑥ 会直接撞上）：

`referrals.reward_on_first_paid` 按
`mt_orders WHERE org_id=? AND status IN ('paid','refunded')` 计数，
要求 paid_count 恰好等于 1 才发奖励。试用订单的 status 也是 `paid`，
于是被推荐组织注册（试用订单 paid）后第一次真付费时 paid_count=2，
推荐被误作废（`status='void'`），推荐人永远拿不到奖励——试用反而
罚了被推荐人。

修复（`server/app/billing/referrals.py:78-83`，一行 WHERE 条件）：
计数时加 `AND trial_id IS NULL`，只数真实付费订单。真实 $0 订单
（如全额优惠券）仍计入首单——只排除带 `trial_id` 的试用订单，口径最窄。
`mt_orders.trial_id` 列由 002 迁移（`prepare_billing`）保证存在。

## 7. 设计之外的必要修复 ②：多权益叠加时余额行上限必须覆盖总额度

实现中发现的真缺陷（设计稿未提及，既有测试直接变红）：

余额行的 `soft_limit` / `hard_limit` 由“先建行那条权益”决定，之后
只加 `granted` 不抬上限。注册试用先建行（hard_limit=300_000），同月
购买 cloud_starter 后 granted=3_300_000，但 `consume` 的放行条件含
`consumed + amount <= hard_limit`，于是该组织首月只能消费 300_000，
购买的 3_000_000 额度消费不到——付费后反而被 cap 住。
（`test_quota.py::test_concurrent_quota_debits_never_overspend` 实测
只成功 1 次即复现。）

修复（两处，只抬不降；单权益时与原来一字不差）：

- `QuotaService.ensure_period`（`quota.py:94-114`）：授额后把余额行
  上限对齐为各有效权益上限之和（soft 求和、hard 求和；overage_policy
  各权益一致时同步，不一致时保持原值）。单权益时求和结果就是该权益
  自身的上限，行为不变。
- `quota_ledger.grant_plan`（`quota_ledger.py:47-58`）：每次授额后若
  `hard_limit < granted`，把 `hard_limit` 抬到 `granted`。这是授额路
  径上的即时修正，保证余额接口在两次 `ensure_period` 之间也不会读到
  `granted > hard_limit` 的矛盾行。soft 上限只在 `ensure_period` 里
  对齐（soft 只影响 `soft_limit_exceeded` 标志位，不影响放行）。

此后试用与购买同月叠加：soft 2_700_000（300_000 + 2_400_000）、
hard 3_300_000（300_000 + 3_000_000），3_300_000 可全额消费（测试 ⑦）。

## 8. 不做的事

- 不改 `relay.py` / `relay_credits.py`（P3 批冻结中）。
- 不改 `~/workspace/p3-decisions/stage/` 里的任何文件。
- 不碰 `master` 分支；不推送（只备 staging + 清单 + 报告）。
- 不动 `PaymentService.create_order` 与 `_mark_paid`；试用订单不经过
  支付回调，不发奖励、不核销优惠券、不记收据、不动余额账本。
- 不改 011 迁移与财务文档（P3 批 / doc-fix 批的范围）。

## 9. 测试

新文件 `server/tests/multitenant/test_org_trial_quota.py`（沿用
`server/tests/multitenant/conftest.py` 的 `db` fixture 与 `register()`）：

| # | 用例 | 断言 |
|---|---|---|
| ① | `test_register_grants_trial_entitlement_order_and_balance` | 试用行 active、30 天、granted_by `system:register`；$0 订单 paid、provider sandbox、trial_id 指向试用行；权益行 active、ends 与试用一致；当期余额 granted=300_000；feature 只有 `workbench.chat`；`_LiveMetering.read_balance` 非空 |
| ② | `test_settle_consume_uses_trial_and_grant_is_not_doubled` | consume 走通；账本里同一 source_id 的 period 授额只有一行 300_000；余额 (300_000, 1_000) |
| ③ | `test_quota_exhausted_rejects_and_expired_trial_blocks_settle` | 耗尽 300_000 后再消费报 `QUOTA_EXCEEDED`；`expire_due` 后 consume 报 `QUOTA_NOT_CONFIGURED` |
| ④ | `test_expire_due_reclaims_unused_quota` | 消费 50_000 后到期，回收 250_000，余额剩 (50_000, 50_000)；feature 授权变为 revoked |
| ⑤ | `test_trial_plan_seed_is_idempotent` | 两个组织注册后 `mt_plans` 只有一行 `trial`；重复 ensure 不重复插 |
| ⑥ | `test_trial_order_does_not_consume_first_paid_referral` | 试用订单不触发奖励（推荐人账上无分录）；被推荐组织第一次真付费后推荐状态变为 rewarded、奖励分录落账 |
| ⑦ | `test_stacked_trial_and_purchase_caps_cover_total_grant` | 同月试用+购买后 soft 2_700_000 / hard 3_300_000；3_300_000 可全额消费，再消费报 `QUOTA_EXCEEDED` |

既有测试调整（只改断言数字与查询范围，行为口径见各处注释；原因都是
“注册即授试用”带来的叠加，见 §6/§7）：

- `test_quota.py`：并发扣减 15 次成功 → 16 次（总额 3_300_000），余额
  (3_000_000, 3_000_000) → (3_300_000, 3_200_000)，账本 (0, 16) →
  (100_000, 18)；跨月两周期各 (3_000_000, n) → (3_300_000, n)，
  period 授额行 2 → 4。
- `test_payments.py`：重复回调账本行增加试用授额一行；不同事件 period
  行 2 → 3；并发同幂等键订单计数改按 `plan_code='cloud_starter'`（排除
  试用订单）；坏签名断言改按该订单查权益（排除试用权益）；退款测试的
  余额/账本净额改按退款周期过滤，并加断言“试用余额 (300_000, 0) 原样保留”。
- `test_metering.py`：余额 (3_000_000, 0) → (3_300_000, 0)。
- `test_rewards_cross_tenant.py`：重置卡测试的余额断言改按
  `period_start_ms` 过滤到手工插的那行。

验证（本地 venv，`requirements.txt` 钉版依赖，真实 pytest 9.1.1）：

- 新测试 7/7 通过；`tests/multitenant` 全目录 31 passed（基线 24 passed），
  失败集与基线完全一致——仅 4 个 `mt_client` 夹具的 setup 错误（工作树
  缺 `app.marketplace` 等模块导致 `scripts/migrate.py` 导入失败，是本机
  部分拉取的缺口，与本批改动无关；Windows/CI 全量检出上应能跑）。
- `py_compile` 全过。真实 pytest 在 Windows/CI 上仍需重跑一次（按惯例
  诚实标注）。

## 10. 遗留（只记录，不修）

### 10.1 跨月预检误报（P3 决定 2 实现的缺口，修复属于 P3 那路）

`read_balance` 只读当期行，新周期未 consume 前预检会把有有效 entitlement
的组织也判成 `ORG_QUOTA_NOT_CONFIGURED`（付费组织同样受影响）。修复属于
P3 那路（预检应区分“无 entitlement”与“当期无余额行”，或在预检处 ensure
周期），不要在本批里动 `relay.py`。

补充：试用组织在跨月时同样受影响——30 天窗口横跨两个自然月时，新月份
第一次调中转前若未发生过 consume，预检会误报；一旦有一次 consume
（`ensure_period` 授额建行），当月即恢复正常。到期日之后则是真无权益，
拦截是正确的。

### 10.2 其他

- 后台 `paid_orders` 计数含 $0 试用订单（见 §5），展示口径待定。
- `mt_deferred_debts` 的 012 迁移文件已上桥（P3 批），但核查时发现
  `server/app/multitenant/db.py` 的 `MIGRATIONS` 元组在头 cdbeb37 仍
  未注册 012（只到 011）——012 是否由另一条迁移路径加载未核实，提请
  总协调员确认（与本批无关，本批不依赖该表）。
- 节假日与汇率等计费引擎遗留与本批无关，不复述。
