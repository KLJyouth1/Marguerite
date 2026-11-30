# 积分计费接线（P3）：实现记录

> 状态：**已实现，未部署实测**。分支 `muse-bridge`。
> 口径文档：`docs/design/relay-credits-pricing-2026-11-30.md`（模型与计算器）；
> 本文件只记录接线做了什么、没做什么、以及接线时发现的事实。
> 数字以 `docs/design/pricing-calculator.py` 为准（自检 4/4 通过，2026-11-30 实跑）。

## §0 结论先行

- `record_usage_hook` 占位已改真接线：调 `QuotaService.consume`，按上游
  usage 的实际 token 数扣账；`usage_id = relay:<request-id>` 每请求唯一，
  幂等（重复同一金额只扣一次，不同金额报 409，不重复扣）。
- 扣费时点：白名单校验后、发请求前做余额预检（只读账面，不写账）；
  响应后按上游 usage 实际结算；失败请求（无 usage）0 扣。
- 预算门禁已升级：实时账面余额 + 超支三档（reject 409 / throttle 429 /
  degrade 降级走 BYOK）+ 宽限 −50 积分 + 熔断（上游连续失败 → 暂停 relay，
  新请求走 BYOK 回退，已在跑的任务不受影响）。
- 用量接口与前端只显示积分：`GET /api/v1/account/usage` 新增 `credits` 块，
  官网用量页有积分块时只显示积分；locale 补 `credits` 键（en / zh-Hans 定稿），
  `failureCredits` 改名避让（6 个 locale + 2 个 Vue 消费方同步改）。
- 换算表与锚**一个数字没改**：锚 1 积分 = 0.0024 美元；Flash 8000 / 400000 /
  2000；40 元 / 2000 积分 / 赚 5 元 / 成本 35 元的目标口径不变。

## §1 改了哪些文件

| 文件 | 改动 |
|---|---|
| `server/app/relay_credits.py`（新增） | 纯标准库计算层：换算表、扣积分公式、预估、预检三档、熔断器、重定价公告校验；不 import 仓库模块，可独立测试 |
| `server/app/relay.py` | 真接线：预检、结算、宽限递延、熔断、billing 响应头、状态接口 credits 块；`DECISION.md` 引用改指设计稿（见 §5） |
| `server/app/account_api.py` | 用量接口新增 `credits` 块与分项 `credits` 子对象 |
| `server/tests/test_relay_credits.py`（新增） | 30 个测试：换算、预检、熔断、重定价、结算、handler 闭环 |
| `server/tests/test_relay.py` | 熔断复位进 fixture（原有 15 个测试行为不变） |
| `server/tests/test_relay_obfuscation.py` | 熔断复位进 fixture（原有 21 个测试行为不变） |
| `server/tests/test_account_usage.py` | 新增积分块测试 + 无 token 行时无积分块的断言 |
| `website/usage.js` | 有 `credits` 块时只显示积分；无积分块（旧后端）时保持原有 token 展示 |
| `webui/src/locales/en.json`、`zh-Hans.json` | `failureCredits` → `failureUpstreamCredits`；新增顶层 `credits` 14 键（定稿） |
| `webui/src/locales/ja.json`、`fr.json`、`de.json`、`es.json` | 只改名 `failureCredits` → `failureUpstreamCredits`（文案一字未动）；`credits` 新键未加，待翻译（见 §6） |
| `webui/src/components/setup/SetupProviderPanel.vue`、`SetupProviderCredentialCard.vue` | 消费方同步改名（各 1 处） |
| `docs/design/relay-credits-pricing-2026-11-30.md` | §12 两处过时注记更新（见 §5） |
| `docs/design/commerce-usage-api-contract-2026-11-30.md` | 状态更新 + `credits` 块约定（见 §4） |

## §2 接线设计（为什么这样做）

### 2.1 底层账本仍是 token，积分只活在兑换层

定价文档 §1.2 已定：`mt_quota_balances` / `mt_metering_ledger` 继续记 token。
`QuotaService.consume` 的 `unit` 参数只接受 `token` / `edg_cache`
（`quota.py` 校验），且余额 `granted` 来自档位 `token_quota`——
把积分直接扣进 token 账本会把账算错。因此：

- **结算**：`record_usage_hook` 按上游 usage 的实际 token 数调
  `consume(user_id, org_id, "token", total_tokens, usage_id)`。
  积分只用于三处：预检口径（预估积分 vs 余额积分）、billing 响应头
  （本次扣多少积分、递延多少积分）、用量接口的 `credits` 展示块。
- **换算**：`relay_credits.credits_for_usage` 按 §3.3 公式
  `max(1, ceil(in_miss/R_in_miss + in_hit/R_in_hit + out/R_out))`。
  余额 token 折算成积分展示时一律按最贵方向（输出，2000 token/积分）
  估值：已用向上取整（支出只多不少），剩余/额度向下取整（余额只少不多）。
  这是保守口径，不是精确口径——账面 token 本来就没有方向信息，
  精确折算做不到，文档里写明了这一点。

### 2.2 预检（发请求前）与结算（响应后）

预检在白名单校验之后、发请求之前，只读当期 `mt_quota_balances` 的
token 行，不调 `ensure_period`（读操作不触发额度授予，与 account_api
同一立场）。预估积分按 `prompt_chars / 4` 估输入、按 `max_tokens`
（未指定按 1024）估输出——预估只是门禁依据，结算永远按实际 usage。

- 预估 ≤ 余额 → 放行。
- 缺口 ≤ 50 积分（余额 > 0，或余额 = 0 且本周期未用过宽限）→ 宽限放行。
- 否则按账面 `overage_policy`：`reject` → 409 `QUOTA_EXCEEDED`；
  `throttle` → 429 `RELAY_QUOTA_THROTTLED`（带 `retry_after_ms`）；
  `degrade` 与其他 → 503 `RELAY_DEGRADED_USE_BYOK`（带 `fallback: "byok"`）。
- 预检被跳过的情况（计量不可用：独立测试、无组织、无数据库、
  无当期账面行）：转发照常进行，结算时如实记原因。这是有意的——
  relay 原有行为只靠 `monthly_token_limit` 预算门禁，P3 不把“必须有
  权益”变成硬性前置；未配置配额的组织用量只审计不扣费，
  上线前须为组织配置权益（见 §6）。

结算在响应后：上游 2xx 或报错体里带 usage 时调一次 consume；
上游报错且无 usage 时不调（0 扣）。结算绝不让用户响应失败——
`record_usage_hook` 内部兜底所有计费异常，只记入返回的 `reason`。

### 2.3 宽限与递延（余额不足先做完当前任务再提示）

宽限 −50 积分是**预检门限**（按预估算），不是事后追回机制：
任务一旦发出就一定做完。结算时 `consume` 报 `QUOTA_EXCEEDED`
（实际用量超出预估，或并发导致余额变化），处理是：

1. 按账面剩余 token（`min(granted, hard_limit) − consumed`）封顶扣一次，
   余额扣到 0；
2. 余额内部分的积分按输出口径折算（`ceil(剩余 token / 2000)`，取与
   全部积分的较小值），超出部分的积分全部记 `deferred_credits`；
3. 写宽限标记：零金额 `adjustment` 行记入 `mt_quota_ledger`
   （`source_id = relay:grace:<org_id>:<period_start_ms>`），
   不改变 `granted` / `consumed`，仅作为“本周期已用宽限 / 有递延欠账”
   的持久化标记；新周期 `period_start_ms` 不同，标记自然失效；
4. 响应里 `X-Marguerite-Billing` 头如实写 `billed: "partial"`、
   `charged_credits`、`deferred_credits` 与余额提醒；
   下次请求预检时余额为 0 且宽限已用 → 按策略拦截。

递延欠账的**金额只记在审计日志与响应 billing 头里，不进账本**——
持久化欠账表（下次充值优先抵扣、单用户欠账上限）由财务账本一阶段
（P4，`financial-data-model`）落，P3 不自造账本表。

### 2.4 熔断：降级走 BYOK，不停服务

`RelayCircuitBreaker`（进程内记忆，重启后复位）：上游 5xx / 超时 /
不可达连续失败达阈值（默认 5 次，环境变量可调）即打开，冷却期内
（默认 60 秒）新请求直接返回 503 `RELAY_CIRCUIT_OPEN`
（带 `fallback: "byok"` 与 `retry_after_ms`），上游不再被调；
成功一次即清零关闭。4xx 不计入熔断（那是请求问题，不是上游故障）。
熔断只拦 relay 新请求：已在跑的任务不受影响，用户的自带 key
（BYOK）路径 relay 从不碰。

### 2.5 未定价的模型不得放行

白名单只放行定价过的模型（定价文档 §8）：计量接通时，模型不在
`CREDIT_RATES` 里 → 503 `RELAY_MODEL_NOT_PRICED`，上游一次也不调。
换模型须改配置 + 公告；绝不为省成本中途偷换更便宜的模型。
（计量未接通的独立测试环境跳过此校验，原有 `pilot-model-a`
测试行为不变。）

### 2.6 重定价公告位

换算率调整须提前 7 天公告，绝不静默改。机制：
部署方把公告写进环境变量 `MARGUERITE_RELAY_REPRICING_NOTICE`
（JSON：`announced_at` / `effective_from` / `summary`），
`validate_repricing_notice` 校验生效日 − 公告日 ≥ 7 天，
不足 7 天的公告无效（状态接口 `credits.repricing_notice_error`
公示原因），不生效、不静默。状态接口同时公示生效中的公告。
已购积分的换算率锁定（买入时锁定）由账本实现（P4），
本模块只保证“未公告满 7 天不承认新换算率”。

### 2.7 结算信息怎么给客户端

上游响应体原样透传（状态码与响应体不改写）；结算信息只走响应头
`X-Marguerite-Billing`（JSON）：`billed`（true / false / "partial"）、
`credits`（本次应扣积分）、`charged_credits`、`deferred_credits`、
`reason`、`balance_credits`（结算后重读的余额积分）、`reminder`
（`low-balance` ≤ 200 积分 / `exhausted` 余额归零）。
头里只有积分与余额数字，不含提示词、输出、密钥、价格、上游名。
审计日志同样只追加积分数字与 billed 状态，不记金额。

## §3 验证

### 3.1 本环境实跑（pytest，mock 上游，零真实请求）

| 套件 | 结果 |
|---|---|
| `server/tests/test_relay.py`（原有 15 个） | 15/15 通过 |
| `server/tests/test_relay_obfuscation.py`（原有 21 个） | 21/21 通过 |
| `server/tests/test_relay_credits.py`（新增 30 个） | 30/30 通过 |
| 合计 | **66/66 通过** |

新增 30 个覆盖：换算表精确值（Flash 8000/400000/2000 等 4 模型）、
§4 任务画像扣积分（对话 1 / 编程 3 / 视频 1 / 办公 7 / 大上下文 9）、
缓存命中两种字段、预估、展示取整、预检六种判定、三档策略、
熔断（阈值/冷却/成功清零）、重定价 7 天规则、结算（实际 token 扣账、
幂等一次、不同金额 409、失败 0 扣、无计量如实记、未配置权益、
超支封顶 + 递延 + 宽限标记、零余额全递延）、handler 闭环
（成功 billing 头、预检三档拦截且上游 0 调用、宽限全流程含下次拦截、
上游 500 无 usage 0 扣、上游 429 带 usage 结算一次、未定价模型拒绝、
熔断 BYOK 回退、状态接口 credits 块与重定价公告）。

### 3.2 计算器重算

`python3 docs/design/pricing-calculator.py` 实跑：自检 4/4 通过
（最坏利润 6.16 元、锚成本 0.0168 ≤ 0.0175、期望利润 19.03 > 6.16、
期望成本 20.97 < 35），退出码 0。换算表数字与计算器一致。

### 3.3 未在本环境跑的

- `server/tests/test_account_usage.py`（新增积分块测试）：
  未在本环境跑通——它需要完整 `server/` 检出 + 全量依赖
  （`app.db` / `app.ecosystem` / `conftest.py` 的 `client` 夹具），
  本环境只有独立加载的 relay 测试 venv。改动本身已做 `py_compile`
  校验；待完整检出（Windows / CI）上跑
  `pytest server/tests/test_account_usage.py -q`。
- `vue-tsc` / 前端类型检查：未跑（本环境无 node 依赖安装；
  locale 改动已做 `json.load` 全量校验，Vue 改动各 1 行键名替换，
  须在完整检出上跑 `npm run typecheck`）。
- 官网用量页未在真机浏览器看过（`usage.js` 已做 `node --check`）。
- 未用真实上游验证（mock 而已）；未在真机/部署环境验证。

## §4 用量接口与前端

- `GET /api/v1/account/usage` 在 token 汇总之外新增 `credits` 块：
  `{used, limit, remaining, unit: "credits", basis: "按公布换算表折算，仅供展示"}`。
  折算：已用向上取整、额度与剩余向下取整（1 积分 = 2000 token，输出口径）。
  没有 token 账面行时不返回 `credits`（与 `totals` 同规则，不用 0 冒充）。
  分项里 token 行带 `credits` 子对象，edg_cache 行不带。
  `credits` 里只有积分数字与单位，没有金额、价格、换算率、上游名、谷峰。
  `totals` 与顶层 `unit` 保持 `"tokens"` 不变（定价文档 §1.2）。
- `website/usage.js`：接口给了 `credits` 块就只显示积分（汇总与分项），
  不显示 token；接口没给（旧后端）时保持原有 token 展示，不编造积分。
  前端不算、不写换算率。`usage.html` 未动。
- 桌面端 locale：新增顶层 `credits` 14 键（en / zh-Hans 定稿；
  英文模型名 `Marguerite Dedicated Model · Express` 是中文定稿
  “Marguerite 专属模型 · 极速版”的英文 rendering）。
  桌面端目前没有用量视图消费这些键（约定稿已核实），键先落位、
  视图接入时使用，不伪装成“已有视图”。
- `setup.provider.failureCredits` 改名 `failureUpstreamCredits`：
  它指的是用户在**上游服务商**那边的账户余额，与 Marguerite 自己的
  积分撞车，定价文档 §1.2 点名要改。6 个 locale + 2 个 Vue 消费方
  （`SetupProviderPanel.vue:454`、`SetupProviderCredentialCard.vue:160`）
  同步改名，文案一字未动；两份面板测试文件不引用该键，无需改。

## §5 接线时核实的两个遗留

1. **`mt_quota_balances` 的 CREATE TABLE 已定位**：
   在 `server/app/multitenant/migrations/001_init.sql:169`
   （`unit CHECK (unit IN ('token','edg_cache'))` 等完整定义，
   另有 `mt_quota_ledger:184`、`mt_metering_ledger:203`）。
   定价文档 §12 的“未定位”注记已过时，本批已更新该文档。
   顺带结论：账本 `unit` 只有 `token` / `edg_cache` 两种，
   积分不能作为新 unit 写进账本而不改迁移——这正是 §2.1
   “底层账本仍是 token”的 schema 依据。
2. **`model-forwarding/DECISION.md` 在桥上确实不存在**（2026-11-30
   核实，`get_file_contents` 返回不存在）：
   `relay.py` 原有 8 处引用已全部改指已上桥的设计稿
   `docs/design/model-forwarding-design-2026-11-30.md`
   （§7 裁决摘要与各处 [2026-11-30 修订] 承载了裁决内容；
   §6 → 设计稿 §3，§11/§12 → §3/§7，遗留风险 R3 → §4/§7）。
   没有另造一份“裁决原文”——原文从未上桥，造一份就是伪造。
   残留：设计稿本身另有约 10 处 `DECISION.md` 引用未改，
   那是转发设计稿自己的断链，留给设计稿纠错（P7）处理，
   不属于 P3 范围。定价文档 §10 第 7 步的相应注记已更新。

## §6 遗留与待确认

- **待 Windows / 完整检出**：`pytest server/tests/test_account_usage.py`、
  `npm run typecheck`（locale + Vue 改名）、官网用量页真机目视、
  `server/tests` 全量回归。
- **待部署验证**：真实上游 mock 之外的联调（须 Noah 提供联调凭证与
  真实模型 key，不在本批做）；熔断冷却、宽限标记在真实 SQLite/MySQL
  上的行为（本批只在 FakeMetering 上验证逻辑，`_LiveMetering` 的 SQL
  与 `QuotaService.consume` 的真实联动须 staging 验证）。
- **待 Noah / 后端定夺**：订阅内用量与中转调用是否分开算
  （定价文档 §10 第 1 步、§11——本批按“中转调用走 relay 结算、
  档位配额不动”实现，分开算的口径由财务系统定）；
  未配置配额的组织默认放行（§2.2）是否符合上线策略；
  递延欠账的持久化表与抵扣顺序（P4）。
- **locale**：`credits` 新键的 ja / fr / de / es 翻译未加
  （只加了 en / zh-Hans 定稿；按任务要求，未加就不假装已审过）。
  `license.status` 的 ja / fr / de / es 缺键仍是已知缺口（P7 范畴）。
- **诚实边界**：5 元下限只在现行价格与汇率 7.29 以内有硬保证
  （定价文档 §7）；价格变了须重跑计算器，换算率调整须提前 7 天公告。
- 宽限标记依赖 `mt_quota_ledger` 的 `adjustment` + `admin` 取值
  （schema 已有，无需新迁移）；熔断状态是进程内记忆，重启后复位。
