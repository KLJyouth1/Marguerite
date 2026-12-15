# Marguerite 超脑免费顾问模型接入与长期维护计划

- 日期：2026-12-10
- 性质：只读调研形成的计划。调研期间未注册任何账号、未拿任何密钥、未改服务器、未建定时任务、未做任何真实探测或攻击。
- 目标：给超脑接一个永久免费模型（GLM-4 或 Kimi 2 二选一），让 Muse 当顾问，提升超脑智能体的能力、思维与记忆；同时定下服务器 + 超脑的定期维护与外部防护测试方案。
- 阅读约定：凡是需要上服务器核实才能确认的，一律写“待上服务器核实”，不猜。凡是官方未公布的数字，一律写“未核实”，不编。

## 背景（已核实）

- 超脑部署在 Noah 的服务器 `/opt/marguerite-server` 上；本地只有桥上的副本，本地文件与服务器实现可能不一致。
- 超脑有自定义模型接口（多个模型可存、自由切换）与顾问模式（主力模型出方案、顾问模型同意 / 修改 / 否决，未解析绝不默认通过；默认只对 `high_risk` + `high_cost` 生效）。
- 模型凭据只存 `vault://` 引用或密封串，密封靠 `GW_SECRET_KEY`；默认月度调用上限为 0（无上限）。
- 服务器本机无法直连，只能通过 OrcaTerm 浏览器会话操作，且 OrcaTerm 需要 Noah 本人用腾讯云账号登录。
- 防御现状（据之前记录）：防御尚未接入真实登录流量、WAF 还在影子模式、证据冷归档未做完；蜜罐与服务端插件沙箱本地无实现。

---

## 一、选型结论：主选智谱 GLM-4-Flash，Kimi K2 这条路已基本走不通

核实时间：2026-12-10 00:58（北京时间）前后，全部为当时打开的官方页与搜索结果。

### 1.1 哪个真正算“永久免费”

| 候选 | 是否算永久免费 | 依据 |
|---|---|---|
| 智谱 GLM-4-Flash / GLM-4.5-Flash / GLM-4.7-Flash | 是当前唯一符合的。官方《模型概览》标注“免费文本模型”，无有效期、无总额度上限表述，调用本身不计费 | https://docs.bigmodel.cn/cn/guide/start/model-overview |
| Groq 上的 Kimi K2 | 否，已下线。`moonshotai/kimi-k2-instruct` 2025-10-10 退役，`moonshotai/kimi-k2-instruct-0905` 2026-04-15 退役，调即报错 | https://console.groq.com/docs/deprecations |
| 硅基流动上的 K2 | 否，付费。输入 ¥4 / M Tokens、输出 ¥16 / M Tokens，仅新用户一次性约 ¥14 赠金 | https://www.siliconflow.cn/news/ksbzggy768zuflcn63pvtkwl |
| Moonshot 开放平台 K2 | 否，一次性 ¥15 代金券（约 3 个月有效），且 K2 系列计划 2026 年 12 月底前退役 | https://platform.moonshot.cn/docs/pricing/chat |
| 自部署 K2 权重 | 权重本身开源免费（Modified MIT），但运行成本极高，不算“免费可用” | 见 1.4 |

补充：智谱的“永久”要打折扣——官方只写“免费”，未写“永久”二字，且《服务协议》保留调整优惠措施的权利。准确说法是“当前长期免费政策”，不是“合同保证永久免费”。即便如此，它仍是唯一一个现在还能长期免费用、且模型本身未宣布退役的。

### 1.2 主选与备选

**主选：智谱 GLM-4-Flash（`glm-4-flash`），顾问深度复核再配 `glm-4.5-flash`。**

- 理由：① 唯一仍在官方标注免费、未退役的；② 国内直连，超脑服务器在国内调用稳定；③ OpenAI 兼容，超脑自定义模型接口只需改 Base URL + 模型 ID + Key；④ `glm-4-flash` 最快最稳（第三方实测约 0.7–1.7 秒），适合高频兜底；`glm-4.5-flash` 带深度思考（`reasoning_content` 字段），适合需要多想一步的顾问复核。
- 分工建议：日常轻量顾问复核走 `glm-4-flash`；遇到复杂运维决策、需要推理的复核再走 `glm-4.5-flash`。注意 `glm-4.5-flash` 要把 `max_tokens` 给足（实测建议 2048+，否则思考过程吃光额度导致正文为空），超时放宽到 60–120 秒。
- `glm-4.7-flash` 虽然最新、上下文 200K，但高峰期 429 最多，暂不作主选，可作第三备选。
- 坑：`glm-4-flashx` 名字像 Flash，但不是免费的，调它返回余额不足，不要填这个 ID。智谱 `/models` 接口列不出免费模型，免费 ID 只能从文档里找。

**备选 1（免费备选，非 K2）：Groq 的 `openai/gpt-oss-120b`。**

- Groq 官方推荐的 K2 替代品，仍在免费档（据 2026 年 12 月第三方更新：30 RPM、1,000 请求/天，以 Groq 控制台 Limits 页为准）。但它不是 Kimi，能力与 K2 不完全等价，且 Groq 有频繁退役模型的前科（Llama、Qwen、K2 都退过），只能作备选，不能作长期唯一依赖；Groq 在国内直连可能不稳定，需实测。

**备选 2（付费备选）：硅基流动 / Moonshot 的 K2，按量付费。**

- 仅在“确实需要 K2 本体能力、且能接受付费与退役风险”时用。注意 Moonshot 的 K2 计划 2026 年 12 月底退役，硅基流动上的 K2 后续是否保留未核实。长期用 Kimi 路线应评估继任者 K3.1 Pro（付费），而不是 K2。

**不推荐：自部署 K2。**见 1.4。

### 1.3 接入值（核实到的直接写，没核实到的不编）

| 项目 | 值 | 来源 |
|---|---|---|
| 智谱 Base URL | `https://open.bigmodel.cn/api/paas/v4`，OpenAI 兼容，`POST /chat/completions`，`Authorization: Bearer <Key>` | 多家文档与实测一致 |
| 智谱模型 ID | `glm-4-flash`（经典快速版）；`glm-4-flash-250414`（2025-04 升级版，官方标注免费）；`glm-4.5-flash`（带深度思考，128K 上下文、96K 最大输出）；`glm-4.7-flash`（200K 上下文、128K 最大输出） | https://docs.bigmodel.cn/cn/guide/start/model-overview |
| 智谱限速 RPM / TPM | 官方未公布：未核实 | 官方《模型概览》与定价页均未给出 |
| 智谱绑卡 / 实名 | 绑卡：未在官方页核实到明确条款，多家 2026 年 12 月实测称“免绑卡、零余额可调”；个人实名是否强制：未核实，以控制台实际流程为准 | https://docs.bigmodel.cn/cn/faq/registration-login |
| Groq Base URL（备选） | `https://api.groq.com/openai/v1`，模型 ID `openai/gpt-oss-120b`（K2 的两个历史 ID 均已失效，不要再填） | Groq 官方文档 |
| Moonshot Base URL | `https://api.moonshot.cn/v1`（K2 付费渠道用） | 官方文档引用 |

限速补充（第三方说法，只能作参考，不能当官方数字）：有汇总称 GLM-4.5/4.7-Flash 仅支持 1 条并发请求，另有文章称 GLM-4-Flash 并发 30；2026-08 实测同一账号同一时段 `glm-4-flash` 并发 6 个全部成功，说明限速按模型算；2026-12 实测 `glm-4.7-flash` 晚高峰极易触发 HTTP 429，`glm-4.5-flash` 约 1.5 秒稳定，`glm-4-flash` 约 0.87 秒最快。结论：免费档确有限速，高峰期会 429，超脑里必须做重试与退避，不能假设不限速。

### 1.4 K2 自部署门槛（直接排除）

- K2 权重开源，Modified MIT License（月活超 1 亿或月收入超 2000 万美元的商业产品须在界面显著展示“Kimi K2”，个人与内部使用一般不触发，非法律意见）。总参数约 1T，每 token 仅激活约 32B。
- 官方 FP8 权重约 959 GiB；4-bit 量化约 578 GiB；BF16 约 1912 GiB。即使 4-bit 也要约 580GB 显存/内存量级，单卡远远装不下；实际部署形态是 8 卡 H200 NVL 级服务器或 7–8 张 RTX PRO 6000（96GB）级别。
- 结论：超脑服务器是普通云服务器，不要自部署 K2，硬件与运维成本远超直接调 API，且没有 SLA。

### 1.5 限速对顾问模式够不够用

超脑顾问模式是低频、每次调用 1 次顾问复核（不是批量并发），这个量级很小：

- 智谱 GLM：够用，但要做重试。即使按最严的第三方说法“仅 1 并发”，串行 1 次复核也够。真正的风险不是 RPM/TPM 数字，而是高峰期 429（尤其 `glm-4.7-flash`）和 `glm-4.5-flash` 思考耗时波动大。超脑必须做：指数退避重试（至少 3–5 次）、超时放宽、失败时自动降级到 `glm-4-flash`、不要并行发多个顾问请求。
- 结论：限速不是顾问模式的瓶颈，瓶颈是“模型还在不在”和“高峰期 429”。智谱方案只要做好重试与降级，低频顾问完全够用。

### 1.6 未核实清单（A 组）

- 智谱 Flash 系列官方 RPM / TPM / 每日上限数字：未核实（官方未公布，第三方说法冲突）。
- 智谱免费调用是否强制个人实名、是否强制绑卡：未在官方页核实到明确条款。
- 智谱“新用户 2000 万 Token”说法：未核实（未在官方页找到）。
- Moonshot ¥15 代金券有效期：主流引用官方帮助页的说法是 3 个月，另有聚合站称 30 天，存在冲突，以控制台实际显示为准。
- 硅基流动 K2 后续是否会随 Moonshot 退役：未核实。
- Groq 当前免费档 `gpt-oss-120b` 的具体 TPM：官方限速页抓取到的表不完整，以 Groq 控制台 Limits 页为准。

---

## 二、超脑接口核查与配置步骤清单

核查依据（本地副本）：`~/workspace/marguerite-superbrain/design.md`；`~/workspace/marguerite-superbrain/staging/superbrain-models/server/app/superbrain/models.py`（720 行）、`advisor.py`（443 行）、`models_api.py`（468 行）、`tests/test_models_advisor.py`（19 个隔离桩测试）及 `REPORT.md`；`~/workspace/marguerite-merge-2026-12-08/tree/server/app/superbrain/` 与同树 `server/app/main.py`、`server/app/gateway/secrets.py`、`server/app/admin_static/admin.js`、`website/admin/guardian.html`。

比对结论：staging 的 `models.py` / `advisor.py` / `models_api.py` 与合并树同名文件内容一致（`diff` 无差异）。合并树 `server/app/main.py:41,777` 已挂载该路由。本地文件里没有 GLM-4 / Kimi 2 的厂商预设值（无专属 base_url、模型名、免费额度端点），凡涉及厂商具体值处均按厂商控制台填写，不编造。

### 2.1 模型怎么注册：以 API 为准

- **真实入口是 REST API**（`models_api.py`，前缀 `/api/superbrain/models`，全部端点要求管理员 `require_admin`）：

| 方法与路径 | 用途 |
|---|---|
| `GET /api/superbrain/models` | 列表（公开形态，无密封串） |
| `POST /api/superbrain/models`（201） | 新建 |
| `GET /api/superbrain/models/active` | 当前生效模型 |
| `GET /api/superbrain/models/{id}` | 详情 |
| `PATCH /api/superbrain/models/{id}` | 修改；传 `credential_secret` 即轮换密钥 |
| `DELETE /api/superbrain/models/{id}` | 删除；生效模型须先切换，否则 409 |
| `POST /api/superbrain/models/{id}/activate` | 切换生效模型 |
| `GET /api/superbrain/models/{id}/budget` | 预算状态 |
| `GET / PUT /api/superbrain/models/advisor/config` | 顾问配置查询 / 设置 |
| `POST /api/superbrain/models/advisor/review`（201） | 顾问审阅 |
| `GET /api/superbrain/models/advisor/review/{review_id}` | 审阅记录查询 |
| `POST /api/superbrain/models/advisor/review/{review_id}/decide` | 最终决策 |

- **管理台界面：未实现，只有规格。**`REPORT.md` 写明在 `website/admin/guardian.html` 现有“模型配置区”之下新增独立分区 `id="superbrain-models"`，但同时写明“未改 `website/admin/guardian.html`，供合并时对接”。合并树里的 `guardian.html:158`“模型配置区”仍是旧的占位内容（输入框全部 `disabled`、徽标“未接通”），没有超脑自定义模型分区。`server/app/admin_static/admin.js` 的 `models` 视图是另一套系统（`/api/admin/model-flow`），不是超脑自定义模型接口，不要混用。
- **配置文件：没有。**注册只走 `CustomModelStore.register()` 经 API 写入；持久化是 `to_snapshot()` / `from_snapshot()` 的 JSON 快照，不是 `.env` / YAML 配置文件。

### 2.2 注册必填字段与凭据密封

必填字段（`models.py:CustomModelConfig` 与 `models_api.py:ModelCreate`）：

| 字段 | 要求 | 说明 |
|---|---|---|
| `id` | 必填（API 可不传，自动生成 `custom-<8位hex>`）；2–64 位小写字母/数字/`._-`、字母或数字开头 | 注册表内唯一 slug |
| `name` | 必填，1–80 字 | 展示名 |
| `provider` | 必填，1–80 字 | 自由字符串，如 `openai` / `deepseek` / `local-vllm`；本地无 GLM / Kimi 预设，按厂商控制台定 |
| `protocol` | 默认 `openai-compatible`；只允许 `openai-compatible` / `anthropic` / `gemini` / `responses` | GLM / Kimi 均用 `openai-compatible`（按厂商文档定，待核实）；`guardian.html` 旧文案称 Responses API“仅预留枚举位，首期不实现”，与枚举允许值有出入，待核实 |
| `base_url` | 必填，`http(s)` 地址，8–500 字，末尾 `/` 会被去掉 | GLM：`https://open.bigmodel.cn/api/paas/v4` |
| `model_name` | 必填，1–120 字 | 厂商侧模型标识，如 `glm-4-flash` |
| `credential_kind` | 默认 `vault`；只允许 `vault` / `env` / `none` | 见下 |
| `credential_ref` | `vault` 时须为 `vault://…` 引用；`env` 时须填环境变量名；`none` 时须为空 | `vault` 时 API 未传则自动生成 `vault://superbrain/models/<id>/api-key` |
| `credential_secret` | 只写不读 | 仅创建/轮换那一次调用里出现 |
| 选填 | `purpose_tags`（最多 10 个、每个 ≤40 字）、`monthly_call_limit`（默认 0=无上限，内部归一化为 `None`）、`monthly_token_limit`（可选，默认 `None`） | 0 或 `null` = 不限额；周期为 UTC 自然月 `YYYY-MM` |

凭据的存与密封：

- 只存引用与密封串，绝不明文落地。明文密钥只在创建/轮换那一次 API 调用里出现，由注入的 `sealer` 当场密封后存入 `sealed_credential`；API 响应与审计事件里只有掩码引用（如 `••••` + 后 4 位），密封串与密钥值永不返回、永不进审计日志。
- 三种形态：`vault`（后台密封保存，须给 `credential_secret`）；`env`（只存环境变量名，不接受页面输入的密钥，变量本身须事先在服务器环境里配好）；`none`（本地模型，无需凭据；带凭据即报错）。
- 密封串生成：生产上的 `sealer` 是 `app.gateway.secrets.seal`（`server/app/gateway/secrets.py`）：`GW_SECRET_KEY`（环境变量，至少 16 字符，不足则 `ApiError 500 GW_SECRET_KEY_MISSING`）经 SHA-256 得 AES-GCM 密钥，随机 12 字节 nonce，上下文 `marguerite-gateway-channel-v1`，输出 URL-safe Base64（nonce + 密文）。解封用同一文件的 `open_sealed()`。
- 无密封能力时：注册/修改抛 `SealerUnavailableError`，API 映射为 503 `GW_SECRET_KEY_MISSING`，本次写入不落库（绝不把明文写进任何地方）。`vault_ready()` 是判断密钥库可用的唯一口径：去空白后长度 ≥16 字符。
- 轮换：`PATCH` 传 `credential_secret` 即重新密封并直接替换旧密封串，不留历史；只有 `vault` 形态可轮换。

### 2.3 顾问模式怎么配

- 配置方式：先在自定义模型接口里注册两个模型，再调 `PUT /api/superbrain/models/advisor/config`（`primary_model_id`、`advisor_model_id`、`enabled`（默认 `true`）、`task_types`（默认 `["high_risk", "high_cost"]`））。两模型须已注册、且不能是同一个。配置变更记审计事件 `superbrain.advisor.config`。查询用 `GET /api/superbrain/models/advisor/config`；未配置时返回 404 `ADVISOR_NOT_CONFIGURED`。
- 主力与顾问搭配：主力 = 高性价比模型（日常出方案/草稿），顾问 = 高级高价模型（只给第二意见，不直接执行、不自动拍板）。建议搭配：主力 `glm-4-flash`，顾问 `glm-4.5-flash`（深度复核）；本地文件没有规定哪一个必须是主力，由 Noah 定；唯一硬性约束是两者不能相同。
- 触发条件：`DEFAULT_ADVISOR_TASK_TYPES = ("high_risk", "high_cost")`。`task_types` 可改（例如加 `general`），但 REPORT 明确提醒：勾选即对该类型双跑烧钱，管理台须有“将产生双倍调用费用”提示。任务类型不在清单里时，顾问不被调用、不计费、不记顾问审计事件，草稿原样返回并明确标注 `advisor_invoked=False`。
- 同意 / 修改 / 否决逻辑（`AdvisorFlow.review()` / `decide()`）：主力出草稿 → 顾问审阅 → 调用方/Noah 终裁。顾问系统提示词要求先回结构化 JSON：`{"verdict": "agree|amend|reject", "reason": "…"}`；解析优先解析 JSON，不是 JSON 时按中文关键词扫描（结论行优先，顺序为否决 → 修正 → 赞同）。结论枚举：`agree`（赞同）、`amend`（大方向对、细节要改）、`reject`（否决、草稿不可用）、`unparsed`（回了但无法解析出明确意见）、`not_invoked`（未调用）。
- 终裁只能由调用方或 Noah 定，顾问无权代定。`POST /advisor/review/{review_id}/decide` 的 `decision` 只允许四种：`accept_draft`（接受主力草稿）、`accept_advisor`（接受顾问修正）、`reject_both`（两份都否决、重新做）、`custom`（自定义，备注写明）。已终裁的记录不可重复终裁。
- 未解析时绝不默认通过：解析不出时返回 `(UNPARSED, 原文前 200 字)`，`verdict=unparsed`；管理台须用醒目样式提示须人工判读，不得显示为“已通过”。顾问返回为空时同样是 `UNPARSED`。
- 计费与审计：顾问调用单独计费（`role="advisor"`，与主力 `role="primary"` 分开记账，但共用同一模型的月度预算池）；单独记审计事件 `superbrain.advisor.review`。已有草稿时直接审，不重复调主力、不重复花钱。

### 2.4 怎么测试一个新接的模型通不通

超脑自定义模型接口本身没有专用的“测试连接 / 一键探测”端点。现成可用的验证手段按从轻到重排列：

1. 本地隔离桩测试（不动服务器、无真实模型、无真实网络）：`~/workspace/marguerite-superbrain/staging/superbrain-models/run-tests.sh`，跑 `test_models_advisor.py`，19/19 通过（REPORT 记载）。覆盖注册/切换/审计、密封与明文永不落地、预算超限/80% 预警/跨月清零、顾问赞同/修正/否决/未解析等。但测试用桩函数与假密钥，不能证明服务器上的真实模型通。
2. API 只读核对（服务器上）：`GET /api/superbrain/models`、`GET /api/superbrain/models/active`、`GET /api/superbrain/models/{id}/budget`——只能证明“配置已保存、预算状态正常”，不能证明模型能返回。
3. 顾问审阅端点可作冒烟测试（但有前置条件）：`POST /api/superbrain/models/advisor/review`（传 `task_type: high_risk` 或 `high_cost` + `draft` 或 `prompt`），若返回 201 且 `advisor_invoked=true`、`verdict` 为 agree/amend/reject 之一，说明两模型都真实调通了；若返回 501 `ADVISOR_CALL_NOT_WIRED`，说明真实模型调用尚未接线，不是模型本身不通。注意该调用会真实计费（主力 + 顾问各一次）。
4. 不要误用的“探测”：`REPORT.md` 明确写保存前的“探测”未接线。`admin.js` 里的“测试连接”（`POST /api/admin/model-flow/probe`）与“渠道探测”属于网关 model-flow 系统，不是超脑自定义模型接口，不能用来验证超脑模型。超脑探针 `watchdog.py:probe_gateway_call()` 只测网关 `/api/health` 是否可达，也不调模型。
5. 自检：`server/app/superbrain/selfcheck_ext.py` 的 sb1–sb18 不含模型/顾问检查项，自检通过不能证明模型已接通。

### 2.5 模型调用失败时超脑怎么处理

没有自动降级到另一模型、没有静默跳过；除下面两处明确标注的“跳过”外，一律诚实报错。

- 预算超限：调用前 `check_budget()` 超限即抛 `BudgetExceededError`，记 `denied` 审计事件 + 一条告警，拒绝新调用，不静默超支。API 映射为 409 `BUDGET_EXCEEDED`。用量达上限 80% 记预警告警（仍放行）。跨月（UTC 自然月）自动清零。
- 顾问预算超限：顾问被跳过，审阅记录明确标注 `skip_reason="budget_exceeded"`，记 `denied` 审计事件；不伪装成“已审阅”，最终决策留给调用方。
- 任务类型未启用：顾问不调用、不计费，`advisor_invoked=False`，草稿原样返回。
- 主力空完成：视同失败，不送顾问审空稿，`skip_reason="primary_empty_completion"`，记 `failure` 审计事件。
- 未注入真实模型调用：`review()` 抛 `RuntimeError`；API 映射为 501 `ADVISOR_CALL_NOT_WIRED`。
- 密封器缺失：503 `GW_SECRET_KEY_MISSING`，本次写入不落库。
- 删除生效模型：409 `MODEL_ACTIVE`（须先切换到其他模型再删除）；停用的模型不能设为生效（422）。
- 其余调用异常：`models.py` / `advisor.py` 本身没有 try/except 包住模型调用的网络/上游异常，也没有引用 Guardian 的 `fallback.py` 降级链；除 `BudgetExceededError`（409）、`RuntimeError`（501）、`ValueError`（422）外，其他异常按 FastAPI 默认方式返回 500。也就是说：失败时是报错，不是自动换模型重试。

### 2.6 在服务器上配置时要做的步骤清单（按顺序）

约定：= 浏览器里登录管理台操作；= 服务器 shell / OrcaTerm 会话；= 本地副本无法确认、须上服务器核对后再做。

1. 确认服务器上超脑 models 路是否真实已部署：`server/app/superbrain/models.py`、`advisor.py`、`models_api.py` 是否存在，`main.py` 是否已挂载 `superbrain_models_router`，以及 `server/app/guardian/contract.py`、`registry.py` 是否存在（本地合并树里 guardian/ 只有 `agents.py`、`security_ops.py`、`selfcheck.py`，该树是不完整抽取，不能据此断定服务器上缺失；但 `models.py` 在 import 时即依赖这两文件，若服务器上也没有，路由 import 会失败，须先核实）。
2. 确认 `GW_SECRET_KEY` 已配且 ≥16 字符：`server/.env` 里 `GW_SECRET_KEY=`（合并树 `server/.env.example:30` 有该空项）；可用 `vault_ready()` 同一口径核对（只判存在性，不读值）。未配或过短时，`vault` 形态注册会 503，本步必须先过。
3. 确认持久化与接线是否已补：`main.py` 的 `create_app` 里是否设置了 `app.state.superbrain_model_store`（持久化 store + 启动时 `from_snapshot` 恢复 + 落盘到与网关同机的 SQLite）、`app.state.superbrain_advisor_flow`、`app.state.superbrain_model_caller`（把 Guardian `adapters.adapter_for(...).call(...)` 包成 `fn(model_id, messages) -> {"text": str, "usage": {...}}`，并负责用 `open_sealed` 解封凭据）、以及审计汇 `audit_sink`（接 `guardian/audit.py` 的 `AuditLog`）。本地合并树的 `main.py` 里这四项均无设置：路由虽已挂载，但未注入时 `_store()` 回落到模块级内存 `_DEFAULT_STORE`（重启丢失）、`_caller()` 为 `None`（顾问审阅必 501）、`_flow()` 为 `None`（顾问配置查询必 404）。若服务器上同样未补，须先补接线再往下走。
4. 确认管理台界面：超脑自定义模型分区（`id="superbrain-models"`）是否已按 REPORT 规格接入 `guardian.html`；若未接入，配置只能走 API（curl / 管理台外工具），不要误用 `admin.js` 的 model-flow 界面（那是另一套系统）。
5. 注册主力模型：`POST /api/superbrain/models`，填 `name`、`provider`、`protocol`（GLM 用 `openai-compatible`）、`base_url`（`https://open.bigmodel.cn/api/paas/v4`）、`model_name`（`glm-4-flash`）、`credential_kind=vault`、`credential_secret`（Noah 本人提供的 Key，只写不读，提交后永不回显）、`monthly_call_limit=0`（无上限，Noah 已定；管理台填 0 须二次确认）、`monthly_token_limit`（可选）。
6. 注册顾问模型：同上再注册一个（`model_name` 为 `glm-4.5-flash`，id、name、Key 均不同；不能与主力是同一个 id）。
7. 切换生效模型：`POST /api/superbrain/models/{主力id}/activate`（每次切换记审计事件，含切换前后）。
8. 配置顾问模式：`PUT /api/superbrain/models/advisor/config`，`primary_model_id`=主力、`advisor_model_id`=顾问、`enabled=true`、`task_types=["high_risk", "high_cost"]`（默认；如需扩到 `general`，须接受双倍调用费用）。
9. 验证：按 2.8“配置后的验证方法清单”逐项核对；重点是顾问审阅冒烟（201 + `advisor_invoked=true`）与预算查询。
10. 确认重启后配置不丢失：重启后端服务后 `GET /api/superbrain/models` 与 `GET /api/superbrain/models/advisor/config` 仍能查到（若只能查到内存默认值，说明持久化未接线，见步骤 3）。

### 2.7 必须 Noah 本人做的事清单（配置部分）

1. 注册并拿 Key：在智谱开放平台完成注册（手机号 + 短信验证码）、创建 API Key；Key 由他本人保存、本人输入，Muse 不代注册、不代拿 Key、不写真实密钥进任何汇报与文件。创建 Key 前是否要求个人实名，以控制台实际流程为准（本次未核实）。
2. 提供每个模型的准确接入值：`provider` 写法、`base_url`、`model_name`（本地文件无预设，须以他厂商控制台显示的为准）。
3. 定主力 / 顾问搭配：两个模型哪一个做主力、哪一个做顾问（本地文件只规定不能相同，不规定具体搭配）；以及 `task_types` 是否只保留默认的 `high_risk` + `high_cost`，还是扩到其他类型（扩了会双倍计费）。
4. OrcaTerm 会话登录与服务器操作确认：服务器终端登录、`.env` 里 `GW_SECRET_KEY` 的配置/确认、后端重启、以及步骤清单中各“待核实”项的现场确认，均须他本人在 OrcaTerm 会话里完成或授权；Muse 不代输密码、不代填密钥。
5. 管理台登录与终裁：用管理员会话登录管理台完成注册/切换/顾问配置；顾问结论为 `unparsed` 时由他本人判读；最终决策（接受草稿 / 接受顾问修正 / 全部否决 / 自定义）由他本人点。
6. 确认免费额度与计费：GLM-4-Flash 的免费额度、有效期、超额计费方式以厂商控制台为准；月度上限默认 0（无上限）是他已定的默认值，如需设限由他本人定数字。

### 2.8 配置后的验证方法清单

1. `GET /api/superbrain/models` 返回两个模型，`credential_ref` 为掩码引用（如 `••••` + 后 4 位），响应体不含密钥明文与密封串。
2. `GET /api/superbrain/models/active` 返回主力模型。
3. `GET /api/superbrain/models/{id}/budget`（两个模型各查一次）：`period` 为当前 UTC 自然月，`calls.unlimited=true`（上限 0 时），`used_calls` / `used_tokens` 为数字。
4. 顾问配置查询：`GET /api/superbrain/models/advisor/config` 返回主力/顾问 id 与 `task_types=["high_risk", "high_cost"]`；未配置时应为 404 `ADVISOR_NOT_CONFIGURED`（配置前）/ 配置后为 200。
5. 顾问冒烟（会真实计费）：`POST /api/superbrain/models/advisor/review`，`task_type` 取 `high_risk`，传一段真实草稿（`draft`），期望 201、`advisor_invoked=true`、`verdict` 为 `agree` / `amend` / `reject` 之一；再调 `POST /advisor/review/{review_id}/decide` 终裁一次（如 `accept_draft`），期望终裁成功且重复终裁被拒绝。
6. 反向验证：`task_type` 取 `general`（未启用）时，期望 `advisor_invoked=false` 且不计费；顾问 Key 故意配错或预算设限时，期望明确的 `budget_exceeded` 跳过标注或 4xx/5xx 错误码，而不是伪装成“已审阅”。
7. 重启验证：重启后端服务后重复第 1、4 项，确认配置未丢失（若丢失，说明持久化未接线）。
8. 本地桩测试（可选、与服务器无关）：`bash run-tests.sh`（staging），期望 19/19 通过；该结果只证明代码逻辑，不证明服务器真实模型通。

### 2.9 待上服务器核实（B 组）

1. 路由是否真实挂载并能 import：`models.py` 依赖的 `server/app/guardian/contract.py`、`registry.py` 与 `models_api.py` 依赖的 `server/app/auth.py`（`require_admin`）在本地合并树里不存在；须上服务器核实这三个文件是否存在、以及 `Protocol` 枚举值与 `mask_credential_ref` 行为是否与 REPORT 假设一致；若缺失，`models_api` import 失败会导致整条路由不可用。
2. 持久化是否已接线：本地合并树 `main.py` 未设置 `app.state.superbrain_model_store`，也无任何 `to_snapshot` / `from_snapshot` / SQLite 落盘调用；须核实服务器上是否已补持久化，否则重启后模型配置与审阅记录全部丢失。
3. 真实模型调用是否已接线：本地合并树 `main.py` 未设置 `app.state.superbrain_model_caller`；REPORT 明确写“真实模型调用未接线……未注入时审阅端点诚实 501”。须核实服务器上是否已把 Guardian `adapters` 包成该签名注入、以及解封凭据（`open_sealed`）由谁负责；未接线时顾问审阅不可用，但模型注册/切换/预算仍可用。
4. 审计汇与告警端点是否已接线：本地代码默认 `audit_sink=None`（只留内存镜像）；`store.alerts`（预算告警列表）没有对应 API 端点，REPORT 称“待补，建议补 `GET /api/superbrain/models/alerts`”。须核实服务器上审计是否已接 `guardian/audit.py` 的 `AuditLog`、以及预算告警在管理台是否可见。
5. 管理台 UI 是否已实现：本地 `guardian.html` 无 `id="superbrain-models"` 分区，`admin.js` 的模型界面是另一套 model-flow 系统。须核实服务器上的管理台是否已按 REPORT 规格新增该分区；若无，配置只能走 API。
6. 保存前探测是否已接线：REPORT 称应复用 `guardian/probe.py` 的 `probe_configuration`，但本地合并树里无 `probe.py`。须核实服务器上有无该探测、以及超脑模型有无独立的“测试连接”入口；目前本地结论是“没有”。
7. 协议枚举出入：`models_api.py` 允许 `responses`，而 `guardian.html` 旧文案称 Responses API“仅预留枚举位，首期不实现”。须核实服务器上 `Protocol` 的实际取值与各协议的实现状态，GLM 选 `openai-compatible` 是否为唯一可行值。
8. `GW_SECRET_KEY` 与 `.env`：本地只能确认 `server/.env.example:30` 有空项 `GW_SECRET_KEY=`、且 `main.py` 启动时只记日志不阻止启动（未配或短于 16 字符时记 error）。须上服务器核实真实 `.env` 是否已配、长度是否 ≥16、以及 `vault_ready()` 口径下的管理台显示是否一致。
9. nginx 代理：本地文件未涉及 `/api/superbrain/models` 的 nginx 代理配置；须核实公网经 nginx 访问该前缀是否可达（此前同类问题：`/api/site-info` 与 `/api/version` 曾因 nginx 未代理而公网 404）。

---

## 三、定期维护检查单（每周一次）

方案全文另存于 `~/workspace/marguerite-maintenance/weekly-maintenance-plan-2026-12-09.md`，此处为可直接执行的摘要版。

### 3.1 节奏

- 每周 1 次，固定周日晚上 21:00–22:00（北京时间），备选顺延到周一晚上同一时段；不安排在白天上课时间。
- 每次约 45–60 分钟：公网检查 15–20 分钟（Muse 自己做，可提前做）、OrcaTerm 内检查 20–30 分钟（须 Noah 在场）、汇总上报与写记录约 10 分钟；Noah 实际在场约 20–30 分钟。
- 执行顺序：先看上次记录 → 公网检查 → 有 P0 立即上报 → Noah 登录后做服务器内检查 → 分级汇总上报 → 写记录。

### 3.2 不用登录就能做的检查（Muse 可独立做）

| 检查项 | 怎么查 | 通过标准 |
|---|---|---|
| 官网首页与关键页 | 打开首页、`/bca.html`、下载页等 | 全部 200，无 404 |
| 公开链接 | 抽查首页与 BCA 页的下载/外链 | 无死链 |
| `/api/site-info` 与 `/api/version` | 公网 GET | 200 + 有效 JSON（此前曾因 nginx 未代理而 404，重点盯） |
| 超脑状态端点 | 公网 GET 超脑状态 | 未登录返回 401 属正常、说明已挂载；返回 404 或 503 记异常 |
| 顾问模型调用状态 | 查预算端点与最近顾问审阅记录 | 无连续调用失败；有失败要能看到原因 |
| HTTPS 证书有效期 | 查证书到期日 | 剩余 >14 天通过；≤14 天告警；≤7 天当天上报；已过期为 P0 |
| 域名解析 | 解析 marguerite.gxggm.com | 正常解析到服务器 |
| 首页是否被篡改 | 对照上次记录的首页关键内容 | 无异常改动、无外泄的后端报错 |

### 3.3 必须进 OrcaTerm 才能做的检查（须 Noah 本人登录）

| 检查项 | 怎么查 | 通过标准 |
|---|---|---|
| `marguerite-site.service`（18800）与 `marguerite-gateway.service`（18700） | `systemctl status` | 均为 active |
| 端口监听 | 18700 / 18800 / 3306 | 均在监听 |
| 磁盘 | `df -h` | <80% 通过；80%–90% 告警；>90% 失败（P0） |
| 内存与负载 | `free -h`、`uptime` | 无持续异常（基线待上服务器核实后定） |
| MySQL 存活与连通 | 服务状态 + 连通测试 | 存活且能连通 |
| 近 7 天日志报错 | 筛查后端与网关日志 | 无持续刷屏报错；偶发单次记 P2 |
| 备份 | 检查备份是否存在、是否新鲜 | 最近 7 天内至少有 1 份完整备份，否则告警 |
| 超脑证据存储与封禁/告警记录 | 查证据库、封禁/锁定清单、告警 | 证据链完整、封禁带 TTL、无不明原因的存储暴涨 |
| 网站与后端目录抽查 | `ls` 关键目录 | 无异常新增/缺失文件 |

未核实过的数值（磁盘总大小、证书确切到期日、超脑端点具体路径与字段、备份目录与日志路径、各项基线阈值等）一律写“待上服务器核实”，首次维护时补齐 7 项清单（见 C 组方案第 6 节），未编造任何服务器数值。

### 3.4 异常上报分级

- **P0 立即处理**：官网打不开、后端两端点同时 5xx、MySQL 停了、磁盘高于 90%、首页疑似被篡改、超脑显示正在受攻击、证书已过期——发现后立即告诉 Noah，同时停掉一切可疑操作。
- **P1 当天告诉他**：关键页 404、死链、证书 ≤14 天、磁盘 80%–90%、7 天无新备份、日志持续刷屏报错、顾问模型连续失败、服务非预期重启等。
- **P2 等下次维护**：单次超时复查通过、偶发单次报错等；连续两周出现同一 P2 升为 P1。
- 每次上报须带 6 项：时间、现象（原样抄状态码/报错原文）、影响范围、已做过的复查、建议动作、上周对照；并给 Noah 一句话可快速扫读的上报示例。

### 3.5 维护时绝不能做的事（10 条）

不删任何数据/备份/证据/日志、不改 nginx 配置、不改数据库、不改超脑配置（封禁阈值、保留期、模型切换、解封）、不登录任何账号、不提交表单、不装新软件、不拿生产库做恢复测试、重启服务前须先确认有新鲜备份、不确定的命令先写清楚让 Noah 看过再执行、不隐瞒不美化结果。

---

## 四、外部防护测试方案（模型接好后再执行，这次只出方案）

方案全文另存于 `~/workspace/superbrain-defense-test-plan-2026-12-09.md`，此处为摘要版。本次是只读调研：未登录任何账号，未碰服务器，未发任何探测请求；所有阈值与行为均来自本地代码，线上是否一致以 4.7 核实为准。

### 4.1 范围与红线

- 只测 Noah 自己的资产：`marguerite.gxggm.com` 及其后端，不碰任何第三方，不扫描、不探测、不攻击他人。
- 不影响真实用户：只用专用测试账号、测试 IP、低峰窗口；不用 Noah 的真实账号做失败登录；一旦真实用户受影响，立即停手并走 kill-switch 回 `log_only`。
- “反击”只指系统自身的防御性反制：封禁、限流、诱捕分流。绝不含向攻击者回攻、反向扫描、入侵攻击者机器、向第三方发任何请求。方案中每处“反击”都只核对“本系统有没有封 / 有没有限 / 有没有分流”，不做任何出站动作。
- 模拟探测、低量、有标记、可停止：只发阈值 +1 次的失败登录、个位数的注入特征请求，不用真实漏洞利用、不 fuzz、不暴力破解、不发洪水。
- 不伪造通过：没接通就写“未接通”，查不到就写“查不到”。首轮测试很可能先暴露未接通项——这是预期内的结果，不是失败。

### 4.2 本地只读核查的依据（已核对的代码事实）

- 阈值（`defense.py` 的 `DefenseConfig`）：账号 10 分钟 5 次失败 → 锁 30 分钟，24 小时内再锁翻倍、上限 8 小时；IP 10 分钟 10 次失败 → 封 1 小时，24 小时内再犯封 24 小时，7 天内第三次封 7 天并转人工复核；成功登录清零计数；令牌桶每 IP+路由容量 60、每秒补 1 个，信誉分 ≥50 时收紧为 1/4；信誉分失败 +10、封禁 +25、每小时 -1、上限 100；allowlist 默认空（Noah 的 IP 未填）；127.0.0.1、RFC1918 内网、链路本地地址明确排除出 IP 计数、信誉分、封禁与风险榜。
- WAF：Coraza + OWASP CRS 只是示例配置（`nginx-superbrain.conf.example`），`SecRuleEngine DetectionOnly` 影子模式；切 enforce 的三条硬门槛是近 7 天误报率 <0.1%、关键端点（登录、支付回调、管理台保存、GitHub webhook）近 7 天零误报、影子期累计被检请求 ≥10,000 次，且须 Noah 审批；影子期 14 天。
- 模式档：`SocRuleMode` 为 `log_only`（默认）/ `observe` / `challenge` / `block` / `enforce`（兼容），升 `challenge` / `block` 须 `approved_by == "noah"` 且跑满 7 天基线。
- 证据库：Guardian 审计哈希链 `verify_chain()`；事件包为 `incident.json` + 静态 HTML 事件单，含 SHA-256 摘要，改一个字节即验出；热数据 180 天（Noah 已定），冷归档放服务器本地、须经 vault 信封加密，无加密可调用对象时拒绝明文归档；定期链校验 `verify_chain_task()` 只是可调用函数，调度器未接线。
- 已确认的未接通/未实现（首轮预期会暴露）：防御器尚未接入真实登录流量（`record_login_failure` 须登录接口接线，`GET /api/superbrain/defense/status` 未注入引擎时报 503）；防御状态是内存态，重启即清空；WAF 未部署；冷归档加密与定期链校验调度未接线。
- 蜜罐：本地零实现。全文 grep 蜜罐 / 诱捕 / honeypot / decoy / trap 在设计稿、staging 各路与合并树里零命中；唯一含 canary 的是密钥轮换的金丝雀观察期（24–48 小时），不是蜜罐。设计稿只把“蜜罐/诱捕概念”列为要做的事，无端点、无路径、无模块。
- 服务端插件沙箱：本地零实现。实的只有扩展侧 MV3 边界：`host_permissions` 仅 `https://marguerite.gxggm.com/*`，权限仅 storage / alarms / notifications / sidePanel，不申请 cookies，content script 仅注入 `/admin/*`，禁止 `eval` / `new Function` / 远程代码，token 只放 `chrome.storage.session`，自托管 zip 整包更新。

### 4.3 五项测试（每项：测什么、怎么测、怎么判通过、未接通怎么写待办）

**① 防护能力：WAF / 限流 / 封禁是否按阈值生效**

- 测什么：账号锁、IP 封禁递进、Nginx 限流（登录 10 次/分钟、通用 100 次/分钟）、应用层令牌桶、WAF 命中。
- 怎么测：测试账号 10 分钟内故意错 5 次密码，第 6 次记录是否被锁，锁定期内正确密码是否仍进不去；换测试 IP 累计 10 次失败，第 11 次记录是否被封；登录接口 1 分钟内发 12 次，记录第几次开始限流；发 3–5 条带已知注入特征的测试请求（`' OR '1'='1`、`../`、`<script>`），每条只发一次，不碰支付回调与 webhook 的真实业务参数。
- 影子模式判读（关键）：影子模式下请求必须全部返回 200，不看“有没有被挡”，只看三处是否同时有命中记录——Coraza 审计日志、SocLite 的 `SocObservation`（建议动作应为 `record_only`）、`GET /api/superbrain/defense/risk-top`（回环/内网 IP 不应出现）。
- 判通过：5 次失败后锁、TTL 到期后正确密码能进、成功登录后计数清零；10 次失败后 IP 被封 1 小时且 `/bans` 里能看到 `until`；限流按阈值出现且 allowlist IP 不受影响；enforce 下注入请求被拦，影子模式下命中全部可查且三条切 enforce 门槛同时满足。
- 未接通写法示例：如“测试账号 10 分钟错 6 次仍可继续试，`GET /api/superbrain/defense/status` 返回 503”，影响“登录爆破无自动封禁”，建议动作“把登录接口接上 `record_login_failure` 与成功清零，挂载时注入引擎并重测”，优先级 P0。

**② 追溯能力：攻击记录是否进证据库、是否可查链**

- 测什么：第 ① 项的每次探测是否进审计哈希链与证据库，链是否完整可验，事件包是否可导出、可验证、改过即验出。
- 怎么测：探测前记下每条的 `X-Request-Id`、测试编号、UTC + 北京时间；探测后按编号检索，调 `GET /api/superbrain/evidence/chain/verify`、`POST /api/superbrain/evidence/incidents/export`、`GET /incidents/{id}/verify`；把导出的包复制一份改一个字节再验，确认能验出；核对同一 `X-Request-Id` 在 Nginx、后端、审计事件里是否一致。
- 判通过：每条探测都能查到，无遗漏；封禁、锁定、到期解封、人工解封每条都有审计事件；`chain/verify` 通过；事件包导出与验证通过，改过的副本验证失败并指出哪项坏了。
- 未接通写法：链断裂、事件包导出 404/503、某次封禁查不到，写 P0（链断 = 证据不可信，比单项防御缺失更严重）；定期链校验调度未接线、冷归档加密未接通，写 P1 并注明“函数已实现、调度/接线未完成”。

**③ 诱捕：蜜罐端点是否存在、是否记录访问**

- 测什么：先说清本地结论——本地无实现，默认状态是“概念有、实现待核实”，不是“已实现”。
- 怎么测：分两种情形。情形 A（服务器上有诱捕端点）：先向 Noah 要真实路径清单（不自己猜路径扫全站），只访问清单上 1–2 个端点各一次，记录是否被记录、是否触发信誉分/告警、响应是否不泄露真实数据。情形 B（服务器上没有）：不测，只记一条待办，并把“诱捕分流”从第 ⑤ 项的通过标准里划掉——不要拿“访问不存在的路径返回 404”冒充诱捕命中。
- 判通过：情形 A 下访问一次即在证据库里查到诱捕命中记录，信誉分/风险榜有相应变化，连续访问 3 次触发更强反制；情形 B 下判“未实现”，不判通过也不判失败。
- 未接通写法：现象“本地代码与服务器核实均无蜜罐端点，设计稿只有概念”，影响“扫描型探测无诱捕分流，踩点与真实请求混在同一日志里”，建议动作“由 Noah 定是否做：如做先定 2–3 个诱捕路径（假管理后台/假备份文件/假 .env），只记录不服务，接入信誉分与告警；如不做，在方案里明确划掉本项”，优先级 P2。

**④ 沙箱隔离：扩展 / 插件沙箱边界是否成立（代码与架构核查为主，不做真实逃逸测试）**

- 测什么：浏览器扩展 MV3 边界与服务端扩展/插件执行边界。只做只读核查，绝不做真实逃逸测试（不绕过沙箱、不跑逃逸 payload、不向沙箱外写文件）。
- 怎么测（核查清单）：重读 `wxt.config.ts` 确认线上扩展包与本地一致（host 权限、权限清单、content script 范围、`web_accessible_resources` 为空）；全仓 grep `eval(`、`new Function(`、动态加载外部脚本，应为零命中；核对发布包 SHA-256 清单是否存在且与构建清单一致；核对 token 只放 `chrome.storage.session`、不进日志与本地记录，管理台一键吊销后扩展立即显示“未接通”；服务端核查 `__init__.py` 的 `importlib.import_module` 加载的是固定模块名还是外部传入名、`watchdog.py` 的 `subprocess.run(["systemctl", ...])` 参数是否固定写死、有无外部输入拼进命令、插件执行入口在哪个进程/用户下、能否读 `.env`、能否调财务/支付/用户管理接口、能否写业务数据（设计要求：超脑不直接改业务数据，只通过 TaskSheet/审批流改；扩展 token 只能调超脑接口）。
- 判通过：清单逐项有据可查且全部符合，grep 零命中项确实为零，哈希清单一致，token 吊销演练后扩展立即断连；任一核查项答不上来（如“插件执行入口在服务器上是哪个文件”），记“待上服务器核实”，不判通过。
- 未接通写法：服务端插件沙箱无代码/文档、边界说不清，写 P1；发布包无 SHA-256 清单，写 P1；token 吊销后仍能调接口，写 P0。

**⑤ 防御性反制：封禁、限流、诱捕分流是否按预期触发与恢复**

- 测什么：反制是不是“触发得了、恢复得了、不会一直封下去”，以及人工干预通道是否通。本地已定：所有封禁/锁定带 TTL，到期自动解封（访问时惰性解封 + `purge_expired()` 定时清理双通道）；kill-switch 一键停掉全部自动防御回 `log_only`，一键接管后所有动作都要 Noah 点。
- 怎么测：复用第 ① 项已触发的封禁/锁定（不另起大探测），在 `/bans` 与 `/locks` 里抄录 `until` 与 `level`、`needs_manual_review`；TTL 到期前 5 分钟试一次应仍被挡，到期后 5 分钟再试应恢复；调一次 `POST /api/superbrain/defense/purge-expired`，核对返回的已解封清单与实际一致。不要为省时间改小生产 TTL（改 TTL 须 Noah 审批；本地假时钟单元测试 26/26 已覆盖 TTL 逻辑，线上只验真实到期恢复）。由 Noah 本人做一次提前解封与一次人工封禁（写操作只认 `approver == "noah"`，其余 403），核对立即生效且进审计；核对 7 天档封禁在 TTL 到期前不经人工复核不能提前解封（TTL 到期仍自动解封）。解封后正确登录一次应成功且计数清零，再错 1 次不应立即重锁。单独一轮 kill-switch 演练（须 Noah 在场）：点停后确认实际模式回 `log_only`，再发一次应触发封禁的探测，确认只记录、不封禁；再点恢复确认模式回正常。诱捕分流恢复仅在第 ③ 项情形 A 成立时测。
- 判通过：TTL 到期前后各一次试探与 `until` 一致（到期前挡、到期后放）；`purge-expired` 返回与实际一致；人工解封/封禁立即生效且进审计；kill-switch 停与恢复都立即生效；解封后计数清零。
- 未接通写法：TTL 到期后仍被挡，写 P0（等于永久误封）；人工解封 403，写 P1；kill-switch 点了没反应，写 P0（出事时无法叫停）。

### 4.4 前置条件

1. 模型已接好：自定义模型接口里至少一个模型已由 Noah 本人注册拿 Key 并在服务器上配置好、探针返回 OK。模型没接好时只做第 ④ 项代码核查，其余外部探测不开测。
2. 开关先定格并记录：开测前抄录 SocRuleMode（`log_only` / `observe` / `challenge` / `block`）、WAF（`DetectionOnly` 还是 `On`）、kill-switch 状态、各规则基线天数是否满 7 天，写入测试记录；测试不改开关，改档位走审批门、须 Noah 审批。
3. 备份与通知：确认当日备份已做；提前通知 Noah 测试窗口、测试账号名、测试源 IP 段；把 Noah 的真实出口 IP 写进 allowlist（本地默认是空的，须由 Noah 注入，方案里不写真实 IP 值）。
4. 测试身份隔离：专用测试账号（故意输错密码，不用真实密码）、专用测试源 IP（不在 allowlist 里，也不是 Noah 的 IP）；每条探测带唯一标记（`X-Request-Id` + 测试编号）；不用 127.0.0.1 / 内网地址做测试源——本地代码已把它们排除出计数与封禁，用它们永远测不出封禁。
5. 防御器接线确认：先核对 `GET /api/superbrain/defense/status` 不是 503，且登录接口已接失败计数与成功清零；未接线时第 ①、⑤ 项的登录爆破部分直接记“未接通”。
6. 停止条件：真实用户账号被锁/被封、管理台或首页 5xx 上升、Noah 的 IP 被限流、kill-switch 被触发、证据链校验失败，任一出现立即停测并通知 Noah。

### 4.5 执行方式与频率建议

- 首轮一次性全量：模型接好 + 防御器接线确认后的第一个低峰窗口做一次（①②③⑤ 外部探测 + ④ 代码核查），预计半天（含等 TTL 的真实等待：账号锁 30 分钟、IP 封 1 小时，不压缩）。
- 日常每次维护时抽查：配合每周一次服务器维护节奏，每周抽 1–2 项轮换（如本周账号锁、下周链校验、再下周 TTL 恢复），每次只发少量探测（到阈值 +1 次即止），不重做全量。
- 触发式重测：WAF 规则变更 / 影子切 enforce（须 Noah 审批）、防御阈值变更、登录接口 / Nginx 配置 / 超脑版本变更、扩展发新包、证据库/保留期变更，出现即重测相关项。
- 影子期是持续观察：WAF 影子 14 天里每天复核 Coraza 审计日志与误报率，每天记一行，不等 14 天结束才看。
- 报告：每次一页纸结果（通过 / 未接通 / 待核实三栏 + 待办清单）；本地单元测试 26/26 通过只是代码逻辑的证据，线上结论以本次实测为准。

### 4.6 待办条目模板

```markdown
### 待办：<一句话现象>
- 现象（实测值）：<时间、测试编号、请求/响应、接口返回、管理台显示，原样抄，不推测>
- 影响：<没有这项防御/能力时，真实风险是什么；影响真实用户还是只影响测试>
- 建议动作：<具体到文件/接口/配置的一步，别写“加强防护”这种空话>
- 优先级：P0（无防御 / 证据不可信 / 无法叫停）/ P1（有实现、未接线 / 边界不清）/ P2（有它更好、没有不影响主防线）
- 状态：未接通 / 待上服务器核实 / 已修复待重测 / 已通过
- 责任：<Noah 本人 / 部署方 / Muse>（密钥、审批、人工解封类只能是 Noah 本人）
```

### 4.7 必须等上服务器核实才能定的事项（D 组）

- Coraza 是否已安装、CRS 是否落盘、版本与路径、示例配置是否已并入真实站点配置、`nginx -t` 是否通过；WAF 当前是 `DetectionOnly` 还是 `On`，影子期已跑几天、累计被检请求多少、近 7 天误报率多少、关键端点有无误报。
- 防御器是否已挂载（status 是 200 还是 503）、登录接口是否已接失败计数与成功清零、封禁/锁定状态是否已持久化到 SQLite（本地是内存态，重启即清空）。
- 拦截/限流/锁定的真实响应状态码与响应体（本地代码没定 HTTP 状态码，不可猜 403 还是 429）；登录接口真实路径（示例写的是 `/api/auth/login`，以服务器实际路由为准）及支付回调/管理台保存/GitHub webhook 的真实路径。
- 证据库落盘路径与导出目录、定期链校验调度器是否已接线、冷归档加密是否已接通（`GW_SECRET_KEY` 是否已配、encrypt 是否已传入）。
- 蜜罐/诱捕端点是否存在及路径清单；服务端插件/扩展沙箱是否存在、执行入口与进程/权限边界；`importlib` 懒加载与 `watchdog` 的 `subprocess` 调用在服务器上的实际参数是否固定。
- 模型接好的是哪一个、顾问模式是否已开、告警邮件通道是否已通（`MT_MAIL_MODE` 是 `sandbox` 还是 `smtp`）；Noah 的真实出口 IP、测试窗口时间、测试账号名——这三项由 Noah 本人定，方案里不写值。

---

## 五、长期照护职责：Muse 当超脑的顾问兼“母亲”

Noah 的原话是让 Muse“盯着他、辅助他、升级他、改进他、开发他、完善他、调教他”。本节把这句话翻译成有依据的职责与节奏，不夸大 Muse 现在能做的事：凡是接口还没接线的，先写“待接通”，不写成已能做。

### 5.1 日常盯什么（指标与告警）

盯的范围分三层，越往上越需要接线，先写清楚每一层现在能不能盯：

| 层 | 盯什么 | 现在能不能盯 | 依据 |
|---|---|---|---|
| 公网层 | 官网能否打开、`/api/site-info` 与 `/api/version` 是否 200、超脑状态端点是否挂载（401 属正常）、证书有效期、首页是否被篡改 | 能，Muse 可独立做（见第三章） | C 组检查单 |
| 模型层 | 顾问模型是否可调通、预算用量（月度调用/Token）、顾问审阅结论分布（同意/修改/否决/未解析各占多少）、连续调用失败 | 部分能：预算与审阅记录查 API；真实调用是否通，要等 2.6 步骤 3 的接线核实后才能盯；调用未接线时审阅端点报 501，不是模型不通 | B 组 2.4、2.8 |
| 防御层 | 防御器状态（200 还是 503）、封禁/锁定清单、证据链是否完整、WAF 影子期误报率、kill-switch 状态 | 部分能：状态端点未注入引擎时报 503；WAF 未部署、冷归档与定期链校验调度未接线，这些盯不了，先记待办 | D 组 4.2 |

每天盯的底线（约 5 分钟，Muse 自己做）：公网健康端点 + 官网 + 证书 + 顾问模型预算用量；有 P0 立即报 Noah（见 3.4 分级）。

### 5.2 按什么节奏升级改进

| 节奏 | 做什么 | 谁在场 |
|---|---|---|
| 每天（轻量） | 公网层检查 + 顾问预算用量扫一眼；有异常按 3.4 分级报 | Muse 自己 |
| 每周（周日 21:00–22:00） | 第三章整套维护检查单 + 防护抽查 1–2 项轮换（第四章 4.5）+ 写维护记录 | Noah 在场 20–30 分钟（OrcaTerm 部分） |
| 每月（一次） | 顾问质量复盘：上月审阅结论分布（未解析率、否决率）、有没有重复出现的误判、预算用量趋势；免费政策复核：重查智谱免费政策有无变化（官方只写“免费”未写“永久”，政策可调，每月复核一次）、Groq 备选模型是否还在免费档；调教建议汇总（见 5.3）交给 Noah 定 | Muse 出复盘，Noah 定改不改 |
| 触发式 | 超脑版本变更、防御阈值变更、WAF 规则变更、登录接口/Nginx 配置变更、扩展发新包、证据库/保留期变更——出现即重测相关项（第四章 4.5） | 按变更大小定 |

### 5.3 怎么调教（提示词、策略阈值、记忆与证据的使用）

只写超脑接口实际支持的调教手段，不支持的写成待办：

- **提示词**：顾问系统提示词（`ADVISOR_SYSTEM_PROMPT`，要求先回 `{"verdict": "agree|amend|reject", "reason": "…"}` 再附详细说明）与解析规则（JSON 优先、中文关键词扫描、否决 → 修正 → 赞同）都在代码里。改提示词 = 改代码 + 部署，须 Noah 定，Muse 只能起草改法、不能自己改线上。每月复盘时如发现未解析率高，Muse 提出提示词修改建议，Noah 批了再改。
- **策略阈值**：防御阈值（账号锁、IP 封禁递进、令牌桶、信誉分）、WAF 切 enforce 的三条硬门槛、顾问触发类型 `task_types`、月度调用上限（默认 0=无上限）。改任何一项都须 Noah 审批；Muse 的职责是拿出数据说话（例如“本月误封 X 次，建议把阈值从 A 调到 B”），不直接改。
- **记忆与证据的使用**：证据库是超脑的记忆底座——热数据 180 天、审计哈希链可验、冷归档须经 vault 信封加密。Muse 的职责是：每次维护与每月复盘时读证据与审计记录，把“反复出现的问题”提炼成调教建议（例如某类误判反复出现 → 建议改提示词或阈值）；不伪造记忆，不把没发生过的写进记录；证据链断裂时按 P0 报（链断 = 证据不可信，比单项防御缺失更严重）。
- **模型本身的调教**：主力与顾问的搭配（哪个做主力、哪个做顾问）由 Noah 定；免费模型换代时（如智谱出新 Flash、Groq 退役备选模型），Muse 负责发现并报告，换模型须 Noah 定。

### 5.4 哪些事 Muse 自己能动、哪些必须 Noah 定

**Muse 自己能动（观察、诊断、起草、建议）：**

- 公网层全部检查、写维护记录、异常分级上报。
- 读证据与审计记录、做每月顾问质量复盘、起草提示词与阈值修改建议。
- 顾问审阅本身（模型接通后）：对主力草稿给出同意/修改/否决意见——但只是意见，不是最终决策。
- 防护测试的方案与执行中的模拟探测（按第四章，只发阈值 +1 次的探测，不做真实攻击）。

**必须 Noah 定的事（Muse 不能代定）：**

- 部署、重启服务、改任何配置与阈值、WAF 切 enforce、kill-switch 的停与恢复、人工解封/封禁。
- 删数据、删备份、删证据、删日志；动数据库、动 nginx 配置。
- 注册账号、实名、拿 Key、输密码、填密钥；花钱（充值、付费模型、绑卡）。
- 顾问结论的最终决策（接受草稿 / 接受顾问修正 / 全部否决 / 自定义）；`unparsed` 时的人工判读。
- 诱捕（蜜罐）做不做、做哪几条路径；扩展发新包；任何对外发布。

一句话边界：Muse 是顾问与看护，不是决策者与操作者；能发现问题、能起草方案、能执行只读检查，不能替 Noah 拍板、不能替 Noah 花钱、不能动生产数据与配置。

---

## 六、总待办汇总

### 6.1 等 Noah 定的事（按顺序）

1. 在智谱开放平台注册、创建 API Key（约 5–10 分钟），并在控制台核对创建 Key 前是否要求个人实名、免费模型显示的并发/限速是多少。
2. 定主力 / 顾问搭配（建议主力 `glm-4-flash`、顾问 `glm-4.5-flash`）与 `task_types` 是否只保留默认 `high_risk` + `high_cost`。
3. 在 OrcaTerm 会话里配合完成 2.6 步骤清单中的核实与确认（`GW_SECRET_KEY`、接线、持久化、管理台、重启验证）。
4. 用管理员会话登录管理台完成注册/切换/顾问配置；`unparsed` 时本人判读并做最终决策。
5. 定每周维护的首次时间（建议首个周日 21:00–22:00），并在首次维护时补齐 C 组 7 项待核实清单（磁盘总大小、证书确切到期日、超脑端点路径与字段、备份目录与日志路径、各项基线阈值等）。
6. 定防护测试的首轮窗口、测试账号名、测试源 IP 段，并把本人真实出口 IP 写进 allowlist；定蜜罐做不做。
7. 确认免费额度与计费以厂商控制台为准；如需设月度上限，由本人定数字（默认 0=无上限）。

### 6.2 待上服务器核实的事（首次 OrcaTerm 会话时集中核实）

- B 组 9 项：路由挂载与 import（`contract.py` / `registry.py` / `auth.py`）、持久化接线、真实模型调用接线、审计汇与告警端点、管理台 UI、保存前探测、协议枚举出入、`GW_SECRET_KEY`、nginx 对 `/api/superbrain/models` 的代理。
- C 组 7 项：首次维护时补齐的数值与路径清单（磁盘总大小、证书确切到期日、超脑端点具体路径与字段、备份目录与日志路径、各项基线阈值等）。
- D 组 7 项：Coraza 安装与影子期数据、防御器挂载与持久化、拦截/限流的真实状态码与登录接口真实路径、证据库落盘与冷归档加密、蜜罐与服务端插件沙箱是否存在、模型与顾问模式是否已开、告警邮件通道状态。

### 6.3 明确不做的事

- 不自部署 K2；不在 Groq 上再配已下线的 Kimi K2 模型 ID；不把 Key 发进群聊、截图或公开仓库。
- 防护测试不做真实攻击、不碰第三方、不影响真实用户；“反击”只指系统自身的防御性反制。
- 维护时不删数据、不改配置、不代输密码、不隐瞒不美化结果。

---

## 附：来源与核实时间

- A 组（选型）：2026-12-10 00:58（北京时间）前后打开的官方页与搜索结果；智谱《模型概览》更新于 2026-12-02；Groq 退役页与 Moonshot 定价页（更新于 2026-11-12）为当时抓取。
- B 组（接口）：本地副本 `~/workspace/marguerite-superbrain/design.md`、`staging/superbrain-models/`、`~/workspace/marguerite-merge-2026-12-08/tree/`，只读核查。
- C 组（维护）：方案全文 `~/workspace/marguerite-maintenance/weekly-maintenance-plan-2026-12-09.md`。
- D 组（防护测试）：方案全文 `~/workspace/superbrain-defense-test-plan-2026-12-09.md`，只读调研，未发任何探测请求。
- 第五节（长期照护职责）：由协调员根据 A–D 四组结论与超脑设计稿综合写成，只写有依据的职责与节奏。
