# 多租户配额账本 vs P3/P4 计费账本对照表

> 日期：2026-12-02 · 桥头 `65fcadec` · 批 5（EDG 去重后剩余）第 3 项
> 底本：`docs/design/multitenant/04-quota-ledger.md`、`docs/design/2026-11-06-multitenant-quality-harness.md`、
> `server/app/multitenant/quota.py`、`server/app/billing/quota_ledger.py`、
> `server/app/relay.py`、`server/app/relay_credits.py`、`server/app/finance_ledger.py`、
> `server/app/multitenant/migrations/001_init.sql`（169 行起）

## 结论先行：分开记账是设计，不是缺口

两套账本**故意不合并**。P3 决定 1（2026-11-30）定的是"订阅内用量与中转调用分开算，
订阅额度先扣、超出走积分、账本分开记"；04 文档定的是"两处'余额'不得混读"。
本批的对齐是文档层面的对照；`allocate_recharge_to_debts` 的单一来源化由第 3 批
做（见 §5），本批不改代码。

## §1 两套账本是什么

| | 多租户配额账本（quota ledger） | P3/P4 计费账本（billing ledger） |
|---|---|---|
| 回答的问题 | 这个组织/用户**还能用多少**（用量上限） | 这次调用**花了多少钱**（成本归属） |
| 计量单位 | **token** 与 `edg_cache` 两种，别无其他；没有兑换率，没有共享总量 | **积分（credit）**，只活在兑换层；锚点 1 积分 = 0.0024 美元 |
| 真值表（append-only） | `mt_quota_ledger`（`001_init.sql:184`） | `mt_metering_ledger`（`001_init.sql:203`）与 `mt_ledger_entries`（`server/app/billing/migrations/002_billing.sql`） |
| 快照表（同事务更新） | `mt_quota_balances`（`001_init.sql:169`，granted/consumed、软/硬上限） | 积分余额行（余额下限为 0；见 §3） |
| 写入入口 | `QuotaService.grant/consume/refund`（`server/app/multitenant/quota.py:52` 起） | `relay.py:744 record_usage_hook` → `QuotaService.consume`（token 扣减）→ 不足时 `relay.py:856 _settle_overdraft` 记递延 |
| 超限行为 | 409 `QUOTA_EXCEEDED` / 429 节流 / 降级（`quota.py:211,222`） | 余额扣到 0，缺口记递延欠账（`mt_deferred_debts`，上限 500） |
| 对账不变量 | `ledger_net == granted - consumed`；快照净值永不为负 | 余额下限 0；欠账总额 ≤ 500（`mt_deferred_debts` 表内 enforcement） |

## §2 重叠点（真实存在，但各有归属）

| 重叠点 | 配额账本的角色 | 计费账本的角色 | 归属 |
|---|---|---|---|
| `mt_quota_balances` 与积分余额行 | 组织/用户的 token 剩余额度快照 | 组织/用户的积分剩余额度快照 | 各记各的；**不得混读**（04 文档原话） |
| `mt_metering_ledger` | 计量四态之一的 METERED 才落账（仅 METERED 命中计费账本） | 计费的原始凭证 | 计量是计费的上游，不是同一账本 |
| `record_usage_hook`（`relay.py:744`） | 调 `QuotaService.consume` 扣 token | 扣到 0 后把积分缺口记递延 | 钩子是两账本唯一的交汇点；它先扣 token，再算积分缺口，顺序不可颠倒 |
| `allocate_recharge_to_debts` | —（配额账本不认充值抵扣） | 充值先按时间顺序整笔抵扣未结欠账（`relay.py:582-605` 的 `settle_deferred_debts_on_recharge` 调用它） | 计费账本；第 3 批已单一来源化（§5） |
| `mt_deferred_debts`（迁移 012） | 不认 | 递延欠账的唯一表；上限 500；`record_deferred_debt`（`relay.py:551`） | 计费账本 |

## §3 差异点（最容易读错的三处）

1. **单位不同，数字不可比。** 配额账本的数是 token（另有 `edg_cache`），计费账本
   的数是积分。`mt_quota_balances` 里剩 10,000 与积分余额剩 10,000 是两件完全不同
   的事；没有任何兑换率把它们连起来（04 文档：配额账本"没有兑换率，没有共享总量"）。
2. **余额下限不同，不要互相套用。** 积分余额下限是 **0**（`_settle_overdraft` 扣到 0
   为止，缺口记递延；−50 只是预检放行额度，不是余额下限；2026-11-30 21:46 已纠正，
   迁移 013）。配额账本快照净值"永不为负"是它自己的不变量。把 −50 套到配额账本上，
   或把"快照永不为负"理解成积分余额也能为负，都是错的。
3. **超限后的去向不同。** 配额超限是拒绝/节流/降级（请求不执行）；计费"超限"（余额
   不足）是先放行本次任务（宽限 −50 以内）、余额扣到 0、缺口变递延欠账（下次充值先
   抵扣）。前者是准入控制，后者是事后结算。

## §4 归属表：每个写账本的动作属于谁

| 动作 | 归属 | 代码位置 |
|---|---|---|
| 授配额（grant） | 配额账本 | `server/app/multitenant/quota.py` `QuotaService.grant`；`server/app/billing/quota_ledger.py` `grant_plan`（双单位同授，硬上限只抬不降） |
| 扣 token（consume） | 配额账本 | `QuotaService.consume`（`quota.py:141`） |
| 退 token（refund） | 配额账本 | `QuotaService.refund`（409 `QUOTA_REFUND_CONFLICT`） |
| 记一次调用的计量 | 计费账本 | `relay.py:744 record_usage_hook` |
| 余额扣到 0 + 缺口记递延 | 计费账本 | `relay.py:856 _settle_overdraft` |
| 充值抵扣未结欠账 | 计费账本 | `finance_ledger.allocate_recharge_to_debts`（唯一实现，§5；`relay_credits` 是其 re-export） |
| 订阅额度 vs 中转调用分账 | 计费账本 | P3 决定 1；订阅额度先扣、超出走积分、账本分开记 |

## §5 `allocate_recharge_to_debts` 单一来源化（第 3 批做，本批不改代码）

对照时发现的唯一真实重复：`finance_ledger.py:311` 与 `relay_credits.py:114` 的
`allocate_recharge_to_debts` 是**逐行相同的两份实现**（并行落地时留下的重复）。
在桥头 `65fcadec` 上，只有后者是活的——`relay.py:582-605` 的
`settle_deferred_debts_on_recharge` 调的是 `relay_credits` 那份；
`finance_ledger.py` 在生产调用方中是 0 个（2026-12-02 调研时）。

**最终定稿方向（第 3 批，`refactor(billing): allocate_recharge_to_debts 单源化`）：**
唯一实现留在 `finance_ledger.py:311`，`relay_credits.py` 删本地定义、改为三档回落
re-export（`app.finance_ledger` → `finance_ledger` → 同目录文件加载）；名字、
签名、文档语义、`__all__` 入口不变；只整笔结清的语义不变。`relay.py:605` 的调用
走模块属性，re-export 后照常工作，无需改 `relay.py`。

**本批并行时曾做的反向转发已撤回，不推：** 批 5 按桥头判断曾把
`finance_ledger.allocate_recharge_to_debts` 改为转发到 `relay_credits`（暂存区
曾有该版 `finance_ledger.py`，已从本批推送清单移除）。两个方向不能同时落地——
第 3 批先推后，`relay_credits` 已是 `finance_ledger` 的 re-export；若再推批 5 的
反向转发，会形成 `finance_ledger` → `relay_credits` → `finance_ledger` 的
循环转发，充值结算在运行时无限递归。批 5 的 8 组等价用例验证（整笔结清/恰好结清/
零充值/负充值/空欠账/零额与负额欠账过滤/单笔恰好结清，两条加载路径都跑通）是在
桥头底本上做的，作为"两份实现等价"的证据仍然有效；转发本身已被第 3 批的反向
单源化取代。

此后改口径只改 `finance_ledger.py` 一处；任何一处再出现第二份实现，都是回归。

## §6 不要做的事（对照表的反向结论）

- 不要把 `mt_quota_balances` 与积分余额行合并成一张"统一余额表"：单位、超限语义、
  对账不变量全都不同，合并只会制造混读。
- 不要给配额账本加积分兑换率，也不要给计费账本加 token 余额：两处"余额"不得混读。
- 不要把 `finance_ledger.py` 的其他函数也"顺手"合并：对照只发现了
  `allocate_recharge_to_debts` 这一处重复；其余函数（`post_credit`、`consume_points`
  等）与 `relay_credits` 不是同一口径，硬合会改语义。
- 不要把 `guard_specs`/`guard_audit`（`docs/design/guard-contract-v2.sql`）当成第
  三套账本：它是守卫审计，不是钱也不是用量；`token_saved` 是记账口径（被跳过的
  推理轮次的记账 token 之和），不是 provider 计量。
