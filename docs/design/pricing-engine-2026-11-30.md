# 通用计费算法引擎 + 管家截图定价 — 设计文档（2026-11-30）

> Noah 2026-11-30 19:57 下令：先做好一个非常好的基础算法模型——以后接的模型，输入/输出 token、缓存命中等、怎么收费、相关定价，会随不同模型和不同服务商变化；这个基础算法要能通用地算；到时候把定价截图给智能管家（大管家），由管家自己制定（从截图里提取定价、形成价格卡）。
>
> 本文档是设计 + 实现说明。实现：`server/app/pricing/`（引擎）+ `server/app/guardian/pricing_ingest.py`（截图定价）+ pytest。纯标准库。

## §0 已定口径（一个数字不许改）

以下口径来自已上桥的计费模型（提交 1498d4a，`docs/design/relay-credits-pricing-2026-11-30.md` + `pricing-calculator.py`），新引擎必须复现它们（回归见 §9）：

- 锚：**1 积分 = 0.0024 美元上游成本**；积分面值 0.02 元（40 元/2000 积分）；成本上限 0.0175 元/积分；利润下限 0.0025 元/积分（每包 5.00 元）；支付通道费率 0.6%；汇率默认 7.00 元/美元；期望情形峰时占比 60%。
- DeepSeek-V4.1-Flash（API 名 `deepseek-flash`）：输入未命中峰时 $0.30 / 低谷 $0.15，缓存命中峰时 $0.006 / 低谷 $0.003，输出峰时 $1.20 / 低谷 $0.60（美元/每百万 token）。峰时 = UTC 周一至周五 01:00–04:00 与 06:00–10:00（北京时间 09:00–12:00、14:00–18:00）；周末与中国节假日全天低谷；低谷恒为峰时 5 折。
- 换算率（1 积分 = 多少 token，按峰时参考价折算、向下取整到 2 位有效数字）：flash 8000/400000/2000；deepseek-v4-pro 1800/54000/600；qwen3.7-plus-sg 6000/30000/1500；qwen-max-intl 1500/7500/370。
- 扣费公式：`credits = max(1, ceil(in_miss/R_in_miss + in_hit/R_in_hit + out/R_out))`，整数、每请求最少 1 积分、失败请求 0 扣、预扣 + 宽限 −50 积分。
- 订阅与中转分开算（已定口径，2026-11-30，Noah 授权 Muse 定夺，见 §3）：**订阅额度先扣、超出走积分、账本分开记**；订阅与积分是两条收入线，绝不混记。
- 重定价：换算率调整须提前 7 天公告、绝不静默改、已购积分换算率锁定。
- 对外口径：“Marguerite 专属模型 · 极速版”即平台独家提供的模型服务，绝不声称自研/自训；上游映射只在内部文档。

## §1 价格卡 schema（`server/app/pricing/price_cards.py`）

一张卡是一条上游定价记录：某个 provider 的某个模型在某个版本下的单价。引擎的一切成本/换算都从卡上读价，绝不硬编码价格。

```json
{
  "provider": "deepseek",
  "model": "deepseek-flash",
  "currency": "USD",
  "unit": "per_million_tokens",
  "input_miss": {"peak": 0.30, "offpeak": 0.15},
  "input_hit": {"peak": 0.006, "offpeak": 0.003},
  "output": {"peak": 1.20, "offpeak": 0.60},
  "peak_timezone": "UTC",
  "peak_windows": [
    {"weekdays": [0, 1, 2, 3, 4], "start": "01:00", "end": "04:00"},
    {"weekdays": [0, 1, 2, 3, 4], "start": "06:00", "end": "10:00"}
  ],
  "weekend_offpeak": true,
  "holidays": ["2026-10-01"],
  "effective_from": "2026-11-30",
  "effective_to": null,
  "source": "https://api-docs.deepseek.com/quick_start/pricing/",
  "version": "v1",
  "fx": null
}
```

字段说明：

- 必填：`provider`、`model`、`input_miss`、`output`。`currency` 默认 `USD`，`unit` 默认 `per_million_tokens`。
- 价格形态：flat 卡用单个数字；峰谷卡用 `{"peak": x, "offpeak": y}`。三个方向须**同为 flat 或同为峰谷**（混写拒绝入库）。`input_hit` 缺失时按 hit = miss 算（无单独缓存价的模型）。
- `peak_timezone`：窗口所在的时区名，默认 `"UTC"`。`peak_windows`：每项 `{"weekdays": [0..6，周一=0], "start": "HH:MM", "end": "HH:MM"}`，左闭右开，不支持跨午夜窗口（end 须晚于 start）。`weekend_offpeak` 为 true 时周六、周日全天低谷。`holidays`：`YYYY-MM-DD` 列表，按卡声明时区的日期判定，当天全天低谷；中国节假日按此字段维护，须随官方放假安排更新（不编造日期）。
- `effective_from` / `effective_to`：版本生效起止；`effective_to` 为空表示长期有效。`source`：官方价目页 URL 或“截图”标注。`version`：`vN` 字符串。
- `fx`：**只在 currency 非 USD 时必填**，口径与 `fx.py` 一致：**1 美元 = fx 单位该货币**（如人民币卡 fx=7.00）；美元价 = 该货币价 / fx。USD 卡不填。

校验规则（构造即校验，非法卡建不出来，注册表也拒绝入库）：必填缺失、价格 ≤ 0、峰谷形态混写、非 USD 无 fx、effective_to 早于 effective_from、holidays/peak_windows 格式非法，一律拒绝。

### fx 口径统一（本次裁决）

实现中发现一处不一致，已按以下裁决统一：`price_cards.py` 原注释把 fx 写成“1 单位该货币 = ? 美元”，与 `fx.py` 的元/美元（`cny_to_usd` 除以 7.00）互为倒数；且引擎原先**根本没用 fx 参与计算**（非 USD 卡的价格会被当成美元价算错）。裁决：

- 口径统一为 fx.py：`fx` = 1 美元 = ? 单位该货币；美元价 = 该货币价 / fx。
- 引擎新增 `PriceCard.to_usd()`、`price_usd_for()`、`reference_price_usd()`；换算率（`rates_for_card`）与真实成本（`_true_cost_usd`）一律按美元价算；`cost_for_usage` 仍返回卡货币成本，美元成本为 `card.to_usd(result.cost)`。
- 管家截图定价（`pricing_ingest.py`）本来就是按 fx.py 口径写的（CNY 价除以 fx 得美元价），与裁决一致，无需改动。
- 测试钉死：人民币闪卡（价格 ×7、fx=7.00）与美元闪卡换算率、扣分、期望成本完全一致（pytest + selfcheck 各 2 项新断言）。

## §2 成本计算（`server/app/pricing/engine.py`）

- `tier_at(card, at)`：无峰谷的卡返回 `"flat"`；时间戳先换算到卡声明的时区（naive 按 UTC 理解）；周末与节假日按卡规则判低谷；否则看是否落在峰时窗口内（左闭右开）；有峰谷价却未声明任何窗口时，保守按峰时算。
- `cost_for_usage(card, *, input_miss_tokens, input_hit_tokens, output_tokens, at)`：按判定出的 tier 取价，返回成本（卡货币，6 位小数舍入）与 tier；token 数为负按 0 算。
- `tokens_per_credit(price_usd_per_m)`：`floor_sig(anchor / price × 1e6)`，先 `round(..., 6)` 消浮点误差，再向下取整到 2 位有效数字（与计算器逐行一致）。
- `rates_for_card(card)`：按参考价（峰时价/flat 价）折算的换算率——由此推导的换算率应与 `relay_credits.CREDIT_RATES` 对应行一致（自检对照）。

## §3 积分换算与扣费

- `credits_for_usage(card, *, input_miss_tokens, input_hit_tokens, output_tokens, failed=False)`：`max(1, ceil(in_miss/R_in_miss + in_hit/R_in_hit + out/R_out))`；`failed=True`（没有上游 usage）时 0 扣。换算率按参考价折算，用户侧积分价恒定，不随请求实际落在峰/谷而变，谷峰波动由内部边际吸收。
- 余额换算的保守口径与 P3 一致：账面 token 余额折算成积分展示时一律按最贵方向（输出）估值，只少不多。
- 预扣 + 宽限 −50、超支三档（409/429/降级 BYOK）、熔断（连续失败 → 暂停 relay）沿用 P3 `relay_credits.py` 的实现（见 §6），本引擎不重复造。

### 订阅内用量与中转调用分开算（已定口径，2026-11-30，Noah 授权 Muse 定夺）

- 口径：**订阅额度先扣、超出走积分、账本分开记**。一次中转调用先扣订阅内含额度
  （档位 `token_quota`），订阅额度用完的部分再按本引擎换算率（`rates_for_card`）
  走积分扣费；订阅与积分是两条收入线，绝不混记。本引擎只算“超出订阅额度后
  的积分部分”，不替订阅额度计价。
- 理由：订阅卖的是“便利 + 包含额度”，中转是按量付费的成本中心（40 元包必须守住
  5 元利润）；混算会让重度订阅用户无成本信号地烧中转容量，破坏定价模型；分开算
  账目才可审计。
- 与计费文档（`relay-credits-pricing-2026-11-30.md` §13.1）与用量接口约定
  （`commerce-usage-api-contract-2026-11-30.md` §6.1）同一口径。

## §4 多模型/多服务商 + 版本化

- 注册表（`PriceCardRegistry`）：按 `(provider, model)` 查卡；查不到抛 `UnknownModelError`——**绝不猜一个价**；未定价的模型即使在白名单里也拒绝（`RELAY_MODEL_NOT_PRICED` 口径不变）。
- 版本化：同一 `(provider, model)` 可有多张卡，以 `effective_from` 区分版本；查卡时按请求时间取当时有效的版本（`effective_from <= 当天 <= effective_to`，`effective_to` 为空表示长期有效）；多张同时有效时取 `effective_from` 最晚的一张；旧版本保留备查，不删除、不覆盖，供审计与历史请求重算使用。
- 版本权威约定（引擎与截图定价两侧）：**截图定价的摄入存储（`PricingCardStore`）是版本权威**——它在批准激活时分配版本号 `vN`（按旧版数 +1）并把 `effective_from` 写为激活时间；**引擎注册表是读侧**，按 `effective_from` 解析当时有效版。两侧不同时写卡；规范化后的候选卡可直接进引擎注册表（`PriceCard.from_dict`）。

## §5 缓冲池与重定价触发

- `pack_economics(cost_per_credit_cny)`：40 元包——上游 + 支付费（包价 × 0.6%）= 总成本 → 利润。
- `buffer_pool_deposit(expected_cost_per_credit_cny)`：`(锚成本 − 期望实际成本) × 2000`；期望成本 ≥ 锚成本时存 0。
- `repricing_review(card, *, fx, upstream_rise)`：每版卡重算 40 元包最坏/期望利润；任一条件即须复核并具名原因：
  - 最坏情形每包利润 < 5 元；
  - 上游涨价 > 10%；
  - 汇率 > 7.30 元/美元。
  - 说明：涨价 >10% 与汇率 >7.30 的触发线在最坏利润 <5 元面前是冗余的（涨价 +10% 时最坏利润已是 2.80 元），三条件任一触发即复核，测试按此口径写成。
- 复核本身不改任何换算率：换算率调整须提前 7 天公告（`relay_credits.validate_repricing_notice`）、绝不静默改、已购积分换算率锁定。

## §6 与既有计费模型/接线的关系

- 计费模型文档（1498d4a）与计算器是**口径源头**：数字只在那里定，本引擎只实现、不改口径；回归对照见 §9。
- P3 接线（`server/app/relay_credits.py`，已上桥 cdbeb37）：它是积分计费的纯计算层。关系：
  - `CREDIT_RATES` 应由价格卡推导：`rates_for_card(deepseek-flash-v1)` = flash 行（8000/400000/2000），以此类推；推导关系写进 `server/app/pricing/__init__.py` 模块文档。
  - 运行时扣费不调本引擎（2026-11-30 闭环审计 C-B2 定稿，二选一已定）：relay 只读 `relay_credits.CREDIT_RATES`，本引擎只用于成本分析、截图定价提案与自检对照。价格卡改了，扣费不变；改扣费须按重定价流程（提前 7 天公告）改表。两套换算率不得并存：`rates_for_card` 必须逐项等于 `CREDIT_RATES` 对应行，由 `server/app/pricing/selfcheck.py` §1 锁死（自检直接读 live 的 `CREDIT_RATES` 做对照，不是抄字面值）。之所以不选“运行时查价格卡推导”：`relay_credits.py` 必须保持只依赖标准库（`relay.py` 会按文件路径独立加载它），而价格卡注册表是纯内存、未做持久化，运行时无唯一事实来源可查。
  - 预检（`decide_precheck`）、熔断（`RelayCircuitBreaker`）、重定价公告校验（`validate_repricing_notice`）继续用 P3 的实现；本引擎的 `repricing_review` 只做“是否须复核”的判断，不重复实现公告机制。
  - 底层账本仍是 token（`mt_quota_balances` / `mt_metering_ledger`），积分只活在兑换层，不进底层账本（口径不变）。
- 汇率（`server/app/pricing/fx.py`）：只存数值 + 来源标注 + 截至日期；**不抓实时汇率**（Marguerite 不联网取价）；默认 7.00 元/美元，来源待定时诚实写清，不得编造“实时价”；换汇率时改配置重算即可。汇率源待定（见 §10）。

## §7 管家截图定价（`server/app/guardian/pricing_ingest.py`）

Noah 给定价截图 → 管家存档 → 调已配置的模型（视觉）按结构化提取提示词抽价格表 → 返回候选价格卡 JSON → schema 校验 → 与当前卡做 diff → 生成定价提案 → **Noah 批准后才生效** → 版本化激活 + 审计日志。流程缺一不可。

1. `store_screenshot(record)`：只做存档登记（截图 id、来源、收到时间、文件引用——只存引用不存图片本身、不存任何密钥）；截图本身只含公开定价数字；`data:` 内嵌图片与密钥类字段在登记时直接拒绝。
2. `extract_pricing(model_registry, *, screenshot_id, prompt=None)`：走管家已有的模型适配器层（`adapter_for` 拿适配器 + `ModelRequest`，vision+json_mode，角色依次取 pricing→general，能力未知按不满足处理）；**未配置模型时返回 `{"status": "pending_model_config", "reason": "待模型配置"}`，绝不伪造提取结果**；模型返回非 JSON / 缺字段 / 拒答 / 空完成时返回 `extract_failed`，不猜、不补。
3. `validate_card(candidate)`：按 §1 schema 逐项校验（必填、价格 > 0、货币/单位、峰谷窗口格式、日期格式），返回 `(ok, errors[])`；不合法的候选一律拒绝，不入库。
4. `diff_cards(current, candidate)`：与当前生效卡逐项 diff（新增模型 / 价格变动 / 峰谷规则变动 / 生效期变动），输出人类可读的 diff 列表。
5. `build_proposal(candidate, diff)`：生成定价提案（候选卡 + diff + 影响预估：按锚重算 40 元包最坏/期望利润；任一利润 < 5 元即 `warning=True` 并附标红警示）。说明：按锚的设计，最坏利润（锚口径）本身不随候选价水平变动，候选价变动体现在每积分 token 数与混合成本里；汇率变动直接推动最坏利润（fx=7.50 时最坏利润 3.76 元）。
6. `approve_and_activate(proposal, *, approver, audit_log)`：**只有 `approver == "noah"` 才能批准**，否则拒绝并记 denied 审计、不激活；批准后版本化激活（新版 `effective_from` 为激活时间），提案生成/批准/激活三步都写审计日志（用真实 `AuditLog` 的 `append` 接口）。
7. `ingest_manual_json(raw_json, *, source="manual")`：手动录入价格卡 JSON 作为后备（Noah 或管家直接贴数字），走同样的 validate → diff → proposal → 批准后激活流程；不走视觉提取。
8. 技能定义 `server/app/guardian/pricing_skill.json`：按 `tools.py` 的 `SkillRecord` 字段，`guardian-pricing-ingest`，风险 external、姿态 in_the_loop、调用者仅 guardian，`auto_activate: false`、`requires_approver: noah`（只读提取 + 提案，无自动激活权限）。

## §8 引擎与截图定价的 schema 一致性

两路实现时发现并处理的不一致（已统一，测试钉死互通）：

1. 版本号形态：引擎用 `vN` 字符串（如 `v1`），截图定价原先要求整数——已改：接受整数或 `vN`，激活统一编号为 `v1、v2…`。
2. `peak_windows` 形态：任务原文写 `days: [Mon..Sun]`，引擎是 `{weekdays: [0..6，周一=0], start, end}` 且 end 须晚于 start（不支持跨午夜）、时区在顶层 `peak_timezone`——以引擎形态为准，截图定价同时接受 days 字符串写法再规范化为 weekday 整数。
3. 三方向形态一致：引擎要求 input_miss/input_hit/output 同为 flat 或同为峰谷——已采纳进截图定价的校验。
4. currency 大小写：引擎会 upper——截图定价已改：大小写不敏感，规范化为大写。
5. fx 方向：见 §1 裁决（统一为 fx.py 口径：1 美元 = fx 单位该货币）。
6. 版本化模型差异：引擎按 `effective_from` 选当时有效版，截图定价按激活顺序编号 `vN` 并保留全历史；两者兼容（激活卡带 `version: vN` + `effective_from` = 激活时间），约定见 §4。

互通实测：引擎闪卡 `deepseek-flash-v1.json` → 截图定价校验 → 提案 → Noah 批准 → 激活 v1 → `PriceCard.from_dict` → `PriceCardRegistry.get` 全程跑通。

## §9 回归对照（与现有计算器逐项一致）

| 项目 | 计算器实跑值 | 新引擎 | 结果 |
|---|---|---|---|
| flash 换算率 in_miss / in_hit / out | 8000 / 400000 / 2000 | 8000 / 400000 / 2000 | 一致 |
| pro 换算率 | 1800 / 54000 / 600 | 1800 / 54000 / 600 | 一致 |
| qwen3.7-plus-sg 换算率 | 6000 / 30000 / 1500 | 6000 / 30000 / 1500 | 一致 |
| qwen-max-intl 换算率 | 1500 / 7500 / 370 | 1500 / 7500 / 370 | 一致 |
| 40 元包最坏情形（上游/支付费/总成本/利润） | 33.60 / 0.24 / 33.84 / 6.16 | 33.60 / 0.24 / 33.84 / 6.16 | 一致 |
| 40 元包期望情形（总成本/利润） | 20.97 / 19.03 | 20.97 / 19.03 | 一致 |
| 缓冲池每包 | 12.87 | 12.87 | 一致 |
| 任务画像扣分 chat/coding/video/office/bigcode | 1 / 3 / 1 / 7 / 9 | 1 / 3 / 1 / 7 / 9 | 一致 |
| 敏感性：涨价 +10% / +20% 最坏利润 | 2.80 / −0.56 | 2.80 / −0.56 | 一致 |

验证（独立重跑）：`python3 -m app.pricing.selfcheck` **46/46 通过**（含新增人民币卡 4 项）；pytest 两文件经本地垫片执行：`test_pricing_engine.py` **60/60**、`test_pricing_ingest.py` **50/50**（本机无 pytest，须在 Windows 本机/CI 重跑正式 pytest）；`py_compile` 全过；截图定价 Flash 卡重算：最坏利润 6.16 元、100% 峰时混合 13.85 元、期望 19.03 元、缓冲池 12.87 元，与计算器逐项一致。

## §10 遗留（诚实边界）

- **真实 pytest 待跑**：本机无 pytest 且禁下载，110 个用例只经本地垫片验证；须在 Windows 本机或 CI 上跑 `python3 -m pytest tests/test_pricing_engine.py tests/test_pricing_ingest.py -q`。
- **视觉提取待管家配置模型**：注册表里目前无 pricing/general 角色模型，`extract_pricing` 会诚实返回 `pending_model_config`；需 Noah 在后台配好带 vision + json_mode 能力的模型与凭证引用后才能真跑截图提取。
- **节假日表不完整**：参考卡 `holidays` 目前只含固定日期的法定节假日（2026-01-01、2026-05-01、2026-10-01），春节等农历节假日须随当年官方放假安排补全——此处不编造日期，已在卡内 `notes` 字段写明。
- **汇率源待定**：`fx.py` 只存配置值，不抓实时汇率；汇率来源（用哪家、多久更新一次、谁来改）待 Noah 定。
- **`PricingCardStore` 未做持久化**（与 guardian 注册表同款做法），部署方须决定落盘形态；审计日志用的是调用方传入的真实 `AuditLog`。
- 未在真机/Windows 上验证；未跑构建/出包；未下载模型权重；未改任何已定计费数字；未动 master；未改 API 契约。
