# Claude 型号能力的 Marguerite 承载边界

> 日期：2026-11-07  
> 范围：只回答「Marguerite 能不能承载」，不重复逐型号官方规格核实。  
> 规格来源：引用另一路已形成的官方表结论与本地模型档案；本路核的是 Rust 请求、响应、工具、缓存、预算与计价接缝。未发起真实 Anthropic 付费请求，未运行同模型 A/B。

## 1. 结论

**基础协议可以承载，逐型号全能力不能一概判定为已承载。**

- Messages API、流式响应、工具调用、显式缓存断点、cache read/write usage、输入/输出 token 单价与会话预算已有真实实现。
- 最大风险不是「没有 Anthropic provider」，而是**型号声明、思考 wire 类型、输出/思考预算与价格维度没有完全对齐**。
- 因此当前合理口径是：**Sonnet 类基础链路具备接入条件；Opus 的思考类型必须先做协议裁决；Haiku 的接入路径相同，但延迟目标与成本必须实测。任何型号都不得仅凭种子声明写成生产验收通过。**

## 2. 另一路规格结论与本地声明

另一路已记录的官方表结论为：Sonnet 4.6 / Opus 4.7 / Haiku 4.5 分别对应均衡、旗舰、轻量角色；规格表包含上下文、思考模式、视觉、相对延迟和输入/输出价格。该路特别提醒：**Opus 4.7 使用 Adaptive thinking，不能把 Adaptive 直接等同于 Extended thinking 的最高档。**本路不重新核实这些数值。[另一路记录](../../../docs/多模态模型训练改进与优化.md#L1441-L1452)

本地 `seed_models.json` 已把三者写成 `tier_caps_declared=true`，这意味着路由会消费这些声明；它不是本轮官方页面复核，也不是真实调用证据。

| 型号（本地档案） | 另一路/本地声明的边界 | 当前承载接缝 | 本路判定 |
|---|---|---|---|
| Claude Sonnet 4.6 | 声明 1M 上下文、图像、`Max`、每百万输入/输出 token 3/15 美元、流式稳定。 | Messages、工具、缓存 usage、`thinking.enabled`、四档思考预算均有代码路径。 | **具备接入条件，未完成真实验收。** 需验证指定模型 ID、1M 请求的账户/价格条件、思考档与工具组合；不能把声明窗口当有效工作长度。 |
| Claude Opus 4.7 | 声明 1M、图像、`Deep`、5/25 美元；另一路明确 Adaptive ≠ Extended。 | 名称命中 4 系后会发送 `thinking:{type:"enabled"}`，没有 adaptive 类型分支。 | **思考协议未裁决前，不得判全能力承载。** 普通 Messages/工具路径可复用；思考档需先由规格包给出精确 wire 合同，再做真实请求。 |
| Claude Haiku 4.5 | 声明 200k、图像、`Max`、1/5 美元、TTFT 目标 800ms。 | 与 Sonnet 共用 Messages、工具、缓存与思考实现；本地预算/路由有 Turbo 档。 | **具备接入条件，延迟与成本未实测。** 800ms 是档案阈值，不是实测 TTFT；低价档也要核算思考输出与缓存费用。 |

> 未出现在另一路已交付规格结论中的 Claude 型号，本页不补型号名、窗口、价格或思考档。新型号应通过同一规格包准入，而不是靠在模型名里包含 `claude` 或 `4` 自动放行。

## 3. 已具备的承载底座

### 3.1 Messages 与工具调用

- Anthropic 使用独立 Messages 形态，System 独立为 block；assistant/tool 回合可转换为 `tool_use/tool_result`。[llm.rs](../../../core/src/model/llm.rs#L1081-L1089)
- 流式 `stop_reason` 会把 `end_turn/max_tokens/tool_use/stop_sequence` 归一到内部 `stop/length/tool_calls`，避免工具终态无法被上层识别。[wire_api_tests.rs](../../../core/src/model/wire_api_tests.rs#L678-L697)
- `ModelCapabilityEntry` 能表达原生工具、并行工具、结构化输出、流式、多模态输入与推理模式；未声明的字段默认 Unknown，而非假装支持。[capability_matrix.rs](../../../core/src/model/capability_matrix.rs#L188-L224)

**边界**：模型一次返回多个工具调用，不等于 Marguerite 生产路径并行执行；既有 Harness 矩阵已确认生产流式回路仍以串行为主。承载 Claude 工具协议与提升并行 harness 是两个工作包。[Harness 矩阵 §1](../2026-11-07-harness-capability-matrix.md)

### 3.2 思考模式与输出预算

- UI/内部有 `Off/Normal/Deep/Max` 四档；Anthropic 当前映射为 1024/4096/8192 thinking budget，并保证 `max_tokens > budget_tokens`，开启思考后移除 temperature。[llm.rs](../../../core/src/model/llm.rs#L3471-L3500)、[测试](../../../core/src/model/wire_api_tests.rs#L700-L734)
- 但支持判断仅是名称启发式：Claude 3.7 或 4 系即视为支持；没有区分具体型号的 adaptive/extended、可用档位、预算上下限和工具组合约束。[llm.rs](../../../core/src/model/llm.rs#L3503-L3518)
- 本地能力矩阵的 `max_budget_tokens=0` 表示独立思考预算未声明；真实上限不能从 `max_reasoning` 反推。[capability_matrix.rs](../../../core/src/model/capability_matrix.rs#L294-L310)

**承载结论**：已有思考请求机制，但必须把「型号能力声明」与「wire 生成」从名称猜测升级为显式规格驱动。未通过协议反例与真实请求的档位，只能显示未验证，不能在 UI 上承诺等效。

### 3.3 上下文与缓存

- System、最后一个 tool、最后一条 user 可挂 `cache_control:{type:"ephemeral"}`；usage 能读取 cache read/write，并区分字段缺失与真实 0。[llm.rs](../../../core/src/model/llm.rs#L1288-L1356)、[TokenUsage](../../../core/src/model/llm.rs#L278-L295)
- 既有 Harness 已有压缩、工具输出折叠、原文 spool 与 turn checkpoint；这能承载长任务，但不证明 1M 标称窗口内的每一步都可靠。[Harness 矩阵 §4](../2026-11-07-harness-capability-matrix.md)
- 请求级缓存控制仍未统一映射到所有供应商能力；不能把本地 PrefixPin 或结构 SHA 当成 Anthropic 真实命中。

**承载结论**：协议字段具备，下一步是「按模型窗口做统一 ContextLedger + 缓存 usage 对账 + 任务保持率评测」，而不是单纯把窗口数字调大。

### 3.4 计价与预算

- `BillingBasis` 支持按百万输入/输出 token、按请求、免费，并区分 Declared、TierCeiling、Unverified、Free 价格来源。[capability_matrix.rs](../../../core/src/model/capability_matrix.rs#L109-L185)
- `UsageLedger` 用真实台账事件计算 token/美元已用和剩余比例，可驱动会话级预算快照。[usage/mod.rs](../../../core/src/usage/mod.rs#L852-L910)
- 当前价格结构没有独立的 cache read/write、长上下文价格档、时段价或订阅返利字段。另一路的基础输入/输出价可以录入，但无法据此自动算出所有场景的最终账单。

**承载结论**：可以做基础 token 成本估算与预算熔断；遇到未录入价格维度必须显示「未获取完整实时报价」，不能用基础价冒充最终应付金额。

## 4. 必须新增的型号规格包，而非新 provider

每个 Claude 型号进入生产目录前，至少需要一份机器可消费的规格包：

| 字段组 | 必需内容 | 失败时行为 |
|---|---|---|
| 身份与可用性 | 精确 model ID、API 路径、地区/账户前提、deprecated/retired 状态、规格来源与访问日期 | 未核实不进入可选目录，不用相似型号代替。 |
| 上下文与输出 | 标称窗口、最大输出、思考与正文是否共享、所需 headroom、长上下文价格前提 | 不可满足时明确拒绝/降档，不静默截当前输入。 |
| 思考协议 | adaptive/extended/off、允许档、wire type、budget 范围、与工具和 temperature 的组合约束 | 未知则不注入 thinking，UI 标未验证；不按名称猜。 |
| 工具与模态 | 工具、并行调用、结构化输出、图像/其他输入、流式事件与限制 | 不满足任务硬需求时换模型，不能降级成无工具仍宣称完成。 |
| 完整价格 | 输入、输出、cache read/write、长上下文档、时段或订阅差异、价格来源日期 | 维度缺失则成本显示未知，不计算虚假精确总价。 |
| 验收证据 | 请求/响应脱敏样本、usage、stop_reason、工具回环、缓存命中、错误码、真实产物 | 任一项未跑记 NOT_RUN，不以种子或单测替代生产验收。 |

## 5. 验收矩阵

以下是后续执行验收，不是本轮已跑结果：

| 场景 | 必须看到的证据 | 当前状态 |
|---|---|---|
| 普通流式对话 | 指定型号返回正文、真实 usage、stop_reason 归一，成本台账可对账。 | NOT_RUN |
| 每个思考档 | 请求 wire 与该型号官方合同一致；响应含可区分思考/正文；不超输出预算；UI 不把未知档显示成已生效。 | NOT_RUN |
| 工具单调用与多调用 | tool_use 参数完整、tool_result 回环正确、终态正确；多调用时生产调度策略符合预期。 | NOT_RUN |
| 图像输入 | 图像真实进入 Messages content，模型响应能引用图中信息；不支持时明确拒绝。 | NOT_RUN |
| 长上下文 | 实际请求长度、缓存 read/write、TTFT、总延迟、压缩边界与任务正确率同时记录。 | NOT_RUN |
| 价格与预算 | 完整价格维度来自 dated spec；台账计算与供应商账单样本对账；缺失项不估算。 | NOT_RUN |
| 故障与降级 | 401/403/429/500、断流、模型退役、窗口超限都有结构化错误；不自动换成更贵模型。 | NOT_RUN |

## 6. 对竞争站位的意义

Claude 等高能力闭源模型属于**必须借、且要保持可替换的上游能力**。Marguerite 的护城河不应写成「也接入了同一模型」，因为任何竞品都能采购同一 API；可自建的部分是：型号规格治理、上下文与缓存台账、工具执行可靠性、审批/恢复、跨模型配对验收与成本可见。这与既有长任务研究所强调的「模型—外壳贡献可归因」一致。

**不确定项**：另一路未交付的型号规格、各型号账户级 1M/价格条件、Adaptive thinking 的精确 wire 合同、真实 TTFT 与账单、长上下文有效工作长度。以上均保持未核实，不用估算补齐。
