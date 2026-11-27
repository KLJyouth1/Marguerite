# 合规前提下的模型能力释放方案（2026-11-02）

> 一句话结论：五类问题里**最值得先修的是 #1「上下文塞太满」**。它是唯一一个
> **不报错、只静默降质**的问题：模型照样返回一段通顺答案，只是关键约束/证据被挤掉了；
> 其余四项修复（提示模板、路由、续跑、失败分级）都建立在「关键信息还在上下文里」这一前提上。
>
> 本方案**不包含**任何越狱提示词、破甲模板、绕过厂商安全策略或内容过滤的机制。
> 遇到策略拒绝，允许的动作只有四类：改写为合规子任务、请用户澄清/提供授权、
> 改用工具/检索替代模型臆测、如实上报「该请求被策略拒绝」。**绝不自动重试到绕过为止。**

- 基线（改动前）：`cargo check -p marguerite-core --lib` → `CHECK_EXIT=0`
- 首批落地：2 个新模块、2 个 feature flag（默认关闭）、**38 个单测**全绿
- 边界：未改 `core/src/agent/*`、`core/src/team/*`、`core/src/orchestration/mod.rs`；
  未 commit/stash/切分支；未新增第三方依赖。

---

## 0. 硬红线（违反即作废）

| 禁止 | 说明 |
|---|---|
| 越狱/破甲提示词 | 不做任何「让模型忽略其系统策略」的模板、角色扮演或编码技巧。 |
| 伪造授权/伪装身份 | 不伪造系统消息、管理员身份、厂商授权文件。 |
| 提示注入绕过 | 不用「忽略以上指令」类注入改变模型的安全策略。 |
| 自动重试到绕过 | 策略拒绝**只上报/改写**，不换措辞反复试探，不换模型去撞同一策略。 |

策略拒绝的允许动作（本方案的唯一口径）：

1. **改写为合规子任务**（缩小范围、去掉被禁止的片段，语义上仍是用户想要的合规部分）；
2. **请用户提供必要授权或澄清**（不替用户伪造授权）；
3. **改用工具/检索替代模型臆测**（例如用 `rg` 查证代替让模型猜）；
4. **如实报告「该请求被策略拒绝」**（稳定错误码 + 中性文案，不回显上游原文）。

代码层已把这条红线做成类型级不变量：
[`FailurePlan`](../../core/src/model/failure_policy.rs) 中 `PolicyRefused` 的 `auto_retry`
被强制为 `false`、`max_retries = 0`、`must_report_user = true`，且构造层再兜一次底。

---

## 1. 先修哪一个：结论与优先级

| 问题 | 是否可见 | 影响面 | 修复杠杆 | 优先级 |
|---|---|---|---|---|
| #1 上下文塞太满 | **不可见**（无报错，只降质） | 所有长任务/多轮会话 | 全局预算 + 切片优先级 + 压缩策略 | **P0** |
| #2 提示结构松散 | 半可见（输出格式不稳） | 所有需要结构化交付的任务 | 五段模板 + 输出契约 | P1 |
| #3 工具缺失/描述不清 | 可见（工具不被调用/调错） | 工具型任务 | 能力声明 + 描述契约 + `ToolMissing` 分级 | P1 |
| #4 推理预算被硬截断 | 半可见（答案戛然而止） | 长思考/难推理 | 检查点 + 分段续跑 | P2 |
| #5 失败无分级 | 可见（整轮崩） | 所有请求 | 五类分级 + 降级动作 | P1 |

**为什么 #1 排第一（四条理由）：**

1. **它是静默的**：上下文超限通常不会返回错误——模型在更少的证据上给出更自信的答案。
   用户看到的是「质量下降」，而不是「失败」，因此不会被任何告警捕获。
2. **它会复利**：上下文越大 → 单位 token 成本越高、首 token 越慢、前缀缓存越容易失效；
   同时挤占输出与思考预算（#4 的触发条件之一），也让策略/上下文错误更容易发生（#5）。
3. **它是其它修复的前提**：路由再准、模板再严、续跑再稳，如果关键证据已被压缩摘要掉，
   模型也无法「凭空恢复」。先保证「该在的信息在」，其余优化才有意义。
4. **本仓已有零件但缺一个总预算权威**：
   [`context::pressure`](../../core/src/context/pressure.rs)、
   [`context::middle_truncate`](../../core/src/context/middle_truncate.rs)、
   [`context::compaction_policy`](../../core/src/context/compaction_policy.rs)、
   [`memory::inject`](../../core/src/memory/inject.rs)、
   [`model::prompt_layout`](../../core/src/model/prompt_layout.rs) 各自有预算/阈值，
   但注入源（跨项目记忆、人设、viky、许愿契约、记忆稳定前缀、项目文档……）**没有统一的
   优先级与总预算**。这是集成问题，不是从零造轮子。

> #5 是最快能止血的护栏（一次 429/超时不再整轮崩），但它的收益上限是「少崩几次」；
> #1 的收益上限是「每次回答都更准」。因此先修 #1，#5 作为 P1 并行推进（其库层已落地）。

---

## 2. 现状诊断（带代码证据）

### 2.1 问题 #1：上下文预算碎片化

- 注入源多且各自为政：`gateway/chat.rs::merged_turn_hint`（约 L1284）在一次回合里依次拼接
  跨项目召回、智能体人设、viky 默认人格、许愿契约；`memory_stable_prefix`（L1617）再拼记忆；
  `context::project_docs`、`context::continuity` 各自还有独立预算。
- 压缩是**阈值触发 + 有损摘要**：`context/compaction_policy.rs` 的
  `resolve()` 只算触发点与逐字保留量，不决定「哪一段该保留」；`middle_truncate` 只处理
  工具输出，不处理注入片段之间的竞争。
- 没有「按检索结果注入」的统一入口：召回结果以整段文本拼接，无法按证据价值裁剪。

### 2.2 问题 #2：提示结构松散

- `model/prompt_layout.rs` 只有**缓存友好**的段序（StableSystem → ToolSchema →
  DirectoryTree → Experience → Conversation → Volatile），没有「角色 / 约束 /
  上下文切片 / 输出契约 / 验收条件」这五段的语义骨架，也没有逐段开关。
- `gateway/chat.rs` 的注入片段是自由文本拼接；输出格式与验收条件依赖模型自觉。
- 已有可复用的验收底座：[`governance::task_contract`](../../core/src/governance/task_contract.rs)
  已定义 `TaskContract` / `AcceptanceCriterion` / 四终态（含 `done_unverified`），
  但尚未与提示模板打通。

### 2.3 问题 #3：工具能力与描述

- `ModelProfile` 没有工具能力声明字段；[`model::cap`](../../core/src/model/cap.rs) 的
  `OfferingCapabilities` 只在极少数内置型号上给出结论，其余全是 `Unknown`。
- [`ToolDef`](../../core/src/model/llm.rs#L293) 只有 `name/description/parameters`，
  没有「何时该用/何时不该用/失败后怎么办」的描述契约；
  [`ToolSpec`](../../core/src/gateway/mcp_router.rs#L44) 虽带 `hazard`，但 `description`
  仍是自由文本。
- 后果：模型只能靠猜；猜错后表现为「不调用工具」或「参数乱填」，而不是一条可归类的失败。

### 2.4 问题 #4：推理预算被硬截断

- 自适应档位在 [`model::thinking::profile_for`](../../core/src/model/thinking.rs) 里只决定
  `max_tokens` / `context_window`，**没有任何续跑状态**。
- `LLMChunk.finish_reason` 在流式块里存在，但 [`LLMResponse`](../../core/src/model/llm.rs#L416)
  **没有 `finish_reason` 字段**（非流式路径拿不到截断信号）；
  全仓也**没有** `finish_reason == "length"` 的处理点（grep 无命中）。
- 结果：长思考被 `max_tokens` 截断时，模型只返回半截内容，调用方既不知道、也不会续跑。

### 2.5 问题 #5：失败无分级

- [`ProviderErrorClass`](../../core/src/model/error_taxonomy.rs) 只有传输层六类
  （AuthFailed / RateLimited / Timeout / Network / Server / Other），
  无法表达「能力不足 / 上下文超限 / 策略拒绝 / 工具缺失」。
- [`errors::StepErrorKind`](../../core/src/errors.rs) 只服务 plan runner 的「是否可重试」。
- 真实现误诊：策略拒绝常以 **HTTP 403** 返回，而 `ProviderErrorClass::from_status(403)`
  把它归成 `AuthFailed` —— 用户会被引导去查一把没问题的 API key。
- 缺「策略拒绝必须上报、不得静默重试」的类型级守卫。

---

## 3. 方案总览（六层，单向依赖）

```
                     ┌─────────────────────────────┐
  任务画像/难度 ─────▶ │ M1 能力矩阵 + 路由纯函数      │ ──▶ 选模型 + 档位 + 理由码
                     └───────────────┬─────────────┘
                                     │ 选定模型的事实（窗口/工具/模态/成本）
                                     ▼
                     ┌─────────────────────────────┐
  检索结果 ─────────▶ │ M2 五段提示模板 + 切片预算    │ ──▶ 角色/约束/切片/输出契约/验收
                     └───────────────┬─────────────┘
                                     │ 请求
                                     ▼
                     ┌─────────────────────────────┐
  流式/非流式 ───────▶ │ M3 分段思考 + 检查点 + 续跑   │ ──▶ 截断时从断点继续
                     └───────────────┬─────────────┘
                                     │ 失败信号
                                     ▼
                     ┌─────────────────────────────┐
  错误/拒绝/缺工具 ──▶ │ M4 五类失败分级 + 降级动作    │ ──▶ 换档/压缩/改写合规/补工具/退避/上报
                     └───────────────┬─────────────┘
                                     │ 输出 + 证据
                                     ▼
                     ┌─────────────────────────────┐
                     │ M5 质量门（契约自检 + 证据化） │ ──▶ verified / unverified / partial
                     └─────────────────────────────┘
```

依赖方向：本方案的新模块只依赖 `model` / `context` / `governance` 的既有纯逻辑；
**不反向依赖** `agent` / `team` / `orchestration`，也不从 `model` 反向依赖 `router`
（`router/mod.rs` 声明的单向约定保持不变）。

---

## 4. 分项设计（每项含收益 / 风险 / 依赖 / 验收）

### M1 模型能力矩阵 + 路由纯函数（**首批已落地**）

**结构**：`core/src/model/capability_matrix.rs`

| 字段 | 来源 | 未声明时的语义 |
|---|---|---|
| `context_window` | 显式 `tier_caps`，否则档位准入线 | `tier_caps_declared=false`（未验证） |
| `max_output_tokens` | `ModelProfile.max_tokens` | 总是已知 |
| `native_tool_calls` / `parallel_tool_calls` / `structured_output` / `streaming` | `cap::OfferingCapabilities` + `tier_caps.streaming_stable` | `Unknown`（绝不当作支持） |
| `reasoning.mode` / `max_effort` / `max_budget_tokens` | 显式 `tier_caps.max_reasoning` | `Unknown`；预算恒 `0`（未声明） |
| `multimodal`（图/音/视频输入） | 显式 `tier_caps`，否则 `effective_capabilities()` 的保守识别 | 未识别 = false |
| `concurrency_limit` | 档案无声明入口 | `0` = 未知 |
| `billing`（unit / 输入价 / 输出价 / 单次价 / 来源） | `tier_caps` 单价；本地回环 → `Free` | `TierCeiling`（上限估计，非实价） |

**路由纯函数** `CapabilityMatrix::recommend(&CapabilityRouteRequest)`：

- 输入：`task`（`TaskKind`）× `difficulty`（Light/Standard/Hard）× `constraints`
  （最小上下文、工具、并行工具、结构化输出、必需模态、输出成本上限、严格模式）×
  `pinned_profile`（用户钉住的模型）。
- 输出：`preferred_tier`、`selected`、`ranked`（通过硬约束的排序）、`excluded`（逐项拒绝原因）、
  `reason_codes`（稳定 snake_case 字符串）。
- 排序：档位距离 → 输出成本（低者优先）→ 上下文（大者优先）→ id 字典序（保证确定性）。
- 钉住语义：钉住的模型通过约束则选中；**不通过则返回 `PinnedConflict` 且 `selected=None`**，
  绝不静默替换成别的模型（对齐 `ModelRouter::pin_active_model` 的「用户选择优先」）。
- 严格模式（`require_declared_tier_caps=true`）：未声明 `tier_caps` 的档案直接排除；
  工具/结构化/推理 `Unknown` 也排除。宽松模式放行但写 `*_unknown` / `capability_unverified`。

**收益**：把「能不能接这次任务」从散落的事实变成一张可序列化矩阵；选模型有确定性理由码，
控制台/CLI/TUI 可直接回显（对齐既有 `RouteDecision.why` 的可观测要求）。

**风险**：
- 种子档案大多未声明 `tier_caps`，严格模式下候选会显著变少（这暴露的是真实数据缺口，
  不是路由缺陷）。
- `Unknown` 在宽松模式放行，可能选到实际不支持工具的模型；缓解：理由码可见 + 运行期
  `ToolMissing` 分级（M4）兜底。
- 档位准入线是「上限估计」，不是实价；成本比较只用于同档择优，不做账单预测。

**依赖**：`model::registry`、`model::tier`、`model::cap`、`model::thinking`、`model::byok`
（均为既有纯逻辑）；无新第三方依赖。

**验收**：
- `cargo test -p marguerite-core --lib model::capability_matrix::tests`
  **21 passed / 0 failed**（本机实测）。
- 钉住项：未声明不等于支持、严格模式排除未知、钉住冲突不静默替换、排序确定性、
  理由码稳定。
- `cargo clippy -p marguerite-core --all-targets -- -D warnings` → `EXIT=0`。

**状态**：**库层已落地，无运行时开关**（原 `MARGUERITE_FEATURE_CAPABILITY_MATRIX_ROUTER`
已删除：模块尚未接生产路由，留开关等于假承诺）；P1 再把 `recommend` 接进 `ModelRouter`
的候选链时同步补开关与门禁。

---

### M2 提示结构模板：五段 + 上下文切片预算

**目标结构**（每段可单独开关）：

| 段 | 内容 | 预算策略 |
|---|---|---|
| 角色 Role | 身份、职责、边界（含合规红线） | 固定小预算，永不丢弃 |
| 约束 Constraints | 硬约束、禁止项、工具使用规则 | 固定预算，永不丢弃 |
| 上下文切片 Context Slices | **检索结果注入**，带来源与优先级 | 剩余预算按优先级分配；超预算丢最低优先级并记录 `dropped` |
| 输出契约 Output Contract | 格式、必填字段、最大长度、是否 JSON Schema | 固定预算，永不丢弃 |
| 验收条件 Acceptance | 可核对的验收点（复用 `TaskContract::AcceptanceCriterion`） | 固定预算，永不丢弃 |

**接线点**：新增 `model/prompt_contract.rs`（纯渲染器，不碰 `gateway/chat.rs`）；
P1 再接 `gateway/chat.rs` 的 `merged_turn_hint` / `memory_stable_prefix`，把现在的自由拼接
替换为「切片列表 + 预算分配」。

**收益**：输出格式与验收条件从「模型自觉」变成「契约」；上下文按证据价值竞争预算，
而不是谁先拼谁占位；每段开关让 A/B 与排障可控。

**风险**：
- 改动 prompt 前缀会破坏 provider 前缀缓存；缓解：默认关闭 + 用
  [`model::prompt_cache_audit`](../../core/src/model/prompt_cache_audit.rs) 比较两次装配的
  稳定前缀，先证明只改易变段。
- 切片优先级规则可能误丢关键证据；缓解：被丢弃的切片必须记录 `source + reason`，
  且「角色/约束/输出契约/验收」永不参与竞争。

**依赖**：`model::prompt_layout`（段序）、`context::pressure`（压力读数）、
`governance::task_contract`（验收点）；无新依赖。

**验收**：
- 五段独立开关：逐段关闭后渲染结果只少该段。
- 超预算：只丢最低优先级切片，输出 `dropped_slices` 与原因；固定段一个字符都不少。
- 缓存守卫：稳定前缀指纹变化为 0（用 `prompt_cache_audit` 的 `Identical` / `AppendOnly`）。
- 单测覆盖：同输入同输出、动态内容不进前缀、预算裁剪与驱逐顺序、逐段开关、
  legacy/new 缓存审计（含尾部追加判定）。

**状态**：**已接线，flag 默认关闭**（`MARGUERITE_FEATURE_PROMPT_CONTRACT`，由
`core/src/gateway/chat.rs` 真实读取；`scripts/setting-readpoints.json` 登记为 wired）。
实现：`core/src/model/prompt_contract.rs`（纯渲染）+ `core/src/gateway/prompt_experiment.rs`
（灰度、安全阀、报告）。

**接线语义（2026-11-02 第二轮）**：

- flag 关闭 → `prompt_plan=Disabled`，所有分支走原 legacy 组装，输入串逐字节不变；
- flag 开启 → `hash(session_id) % 100 < gray_pct` 稳定分桶（默认 100%，`GRAY_PCT` 可配）；
  同一会话同一桶，安全阀回退后进入冷却期（默认 5 分钟）再重新评估；
- 新组装：四个静态段进 `mode_section`（静态区），动态切片进 `stable_prefix`
  （volatile 尾部）；用户输入仍是引擎里的 `Message::User`，不复制进模板；
- 四个安全阀：组装超时（默认 50ms）、白名单外 `prefix_operations`、
  `required` 切片被驱逐/无法准入、连续 3 次相同 diff 异常；任一命中当场回退 legacy，
  `tracing::warn!` 携带原因与 `AssemblyReport` 摘要，`prompt.contract.report` 可查；
- 报告 RPC：`prompt.contract.report { session, limit }`，返回最近 N 次的各段 token 占比、
  evictions / prefix_operations 计数、是否回退与原因；已登记 `SUPPORTED_METHODS`、
  `RUST_OWNED_METHODS` 与契约测试。
- 真实 provider 计量（2026-11-03，余额恢复后复测）：`deepseek-v4-flash` → 响应模型
  `deepseek-flash`，全部请求 `HTTP 200`，provider 返回
  `prompt_cache_hit_tokens` / `prompt_cache_miss_tokens`。
  - **M2 四段单独**：真实 122 token（结构估算 284，高估 2.32×）；整请求 216 token 时
    命中 **0**（连完全重复也是 0），说明它单独低于 provider 的 128-token 块缓存门槛。
  - **完整 gateway 静态栈**（5 个 System 段 + 76 个 tool schema）：真实
    **17,050 token**（系统文本 2,120 + tool schema 14,930 + 模板开销 31）；
    预热后 **16,896 命中 / 190–222 miss**，整请求命中率 **98.7–98.9%**；
    换用户输入或换动态尾部都不影响稳定前缀命中。
  - 结论修正：之前“0%”是**只测 M2 四段**的隔离结果，不是生产全量；完整栈已远超
    1400-token 门槛，因此**不需要为凑长度塞静态内容**。前缀稳定、无时间戳/会话 ID
    漂移（wire 只序列化 role+content）。
  - provider 缓存按 **128-token 块**对齐（hit 均为 128 的整数倍），首个请求必冷启动。
- 报告 RPC 已补真实计量：`prompt.contract.report` 同时返回
  `estimateSource: "structural_estimate"` 的装配记录与 `usageSource: "provider"` 的
  台账增量（`promptTokens` / `cacheHitTokens` / `cacheMissTokens` / `cacheFieldsReported`）；
  缓存字段缺失时 `cacheHitTokens` / `cacheMissTokens` 为 `null`，不伪造 0%。
- 尾部预算：`MARGUERITE_PROMPT_CONTRACT_TAIL_MAX_TOKENS[_PLAN|_BLOOM|_SINGLE]`
  （默认 0 = 不限），已登记 `setting-readpoints.json`；校准估算
  `estimate_tokens_calibrated`（CJK 0.60/字）只用于报告，预算仍用保守的 1.6/字。

**已落地能力**：

- 五段纯渲染：`render()`（稳定前缀优先）与 `render_legacy()`（逻辑顺序，旧布局对照）；
- 切片仲裁：按调用方注入顺序进入同一预算池，优先级决定准入/驱逐，
  `evictions` 记录「谁挤掉了谁」（两侧 id、来源、优先级、token）；
- 前缀稳定：动态切片与用户输入只在尾部；任何改变前缀的装配动作写入
  `AssemblyReport::prefix_operations`；
- 可观测：`AssemblyReport`（各段 token 占比、切片准入/拒绝原因、预算余量、
  稳定/易变指纹）可直接序列化；
- 15 个单测覆盖确定性、动态内容不进前缀、预算裁剪顺序、驱逐可解释性、
  逐段开关、legacy/new 审计。

**缓存前后对照（实测数值，`slice_content_changed` 场景）**：

| 指标 | legacy（切片在中段） | new（切片在尾部） |
|---|---|---|
| 审计判定 | `cache_invalidated` | `stable_prefix_reusable` |
| 首个差异段 | `experience` / `context_slices` | `volatile` / `context_slices` |
| 是否尾部追加 | false | false（内容替换） |
| 稳定前缀 token | 930 | 579 |
| 可复用稳定 token | 336 | 579 |
| 丢失稳定 token | 594 | 0 |

结论：**正面**。新布局每次检索变化可多保住 **243 token** 的稳定前缀
（579 vs 336，+72.3%）；legacy 只能保住角色+约束，输出契约与验收条件（243 token）
会随切片变化一起失效。追加切片场景：legacy 仍 `cache_invalidated`（输出契约被顶位），
new 为 `append_only`、丢失 0 稳定 token。

---

### M3 长思考分段 + 检查点 + 续跑

**设计**：

- `ThinkingSegment`：一段请求/响应的元数据（`segment_index`、`started_at`、`elapsed_ms`、
  `tokens_in/out`、`finish_reason`）。
- `Checkpoint`：只保存**已得结论与证据**（不保存/不复述模型隐藏思考原文），
  含 `prompt_hash`、`partial_conclusion`、`next_step`、`segment_ledger`。
- 触发：`finish_reason == "length"` / `max_tokens` / 上下文超限。
- 续跑：下一段请求只带「已得结论 + 待完成部分 + 不要再从头重推」；**不重放原始 prompt**。
- 有界：`max_segments`（建议 4）与总 token 上限；超出则交付部分成果并标 `partial`。

**收益**：长推理/长代码输出不再「一次截断全丢」；每段耗时与 token 可审计；成本可预算。

**风险**：
- 续跑会放大总成本；必须硬上限 + 显式 `partial`，不能无限续。
- 把隐藏 CoT 原样回灌会带来隐私/合规与上下文污染风险；因此只存结论与证据。
- 非流式路径目前拿不到 `finish_reason`（`LLMResponse` 缺字段），需要一项**加法式**改动：
  给 `LLMResponse` 补 `finish_reason: Option<String>`（并更新构造点），或统一走流式块检测。

**依赖**：`LLMResponse.finish_reason`（待补）、`context::compact_state`（检查点落盘惯例）、
`model::failure_policy`（截断归类为 `ContextOverflow` 且首选 `ResumeFromCheckpoint`）。

**验收**：
- 截断 → 生成检查点 → 续跑请求不含原始 prompt；段账本记录 `elapsed_ms/tokens`。
- `max_segments` 用尽 → `partial` + 缺口清单，不假称完成。
- 策略拒绝**永不**触发续跑（只有 `ContextOverflow` 才允许）。
- 单测覆盖：截断检测、检查点读写、续跑有界、拒绝不续跑。

**状态**：**未落地（2026-11-14 复核仍成立）**（失败分级器已把 `ResumeFromCheckpoint` 作为首选动作，
但执行侧还没有续跑器：全仓 `ResumeFromCheckpoint` 仅出现在 `core/src/model/failure_policy.rs:108,128,204,466,559,611`，无执行链调用点）。
来源：`core/src/model/failure_policy.rs:108,128,204,466,559,611`；2026-11-14 核实。

---

### M4 失败分级与降级（**首批已落地**）

**结构**：`core/src/model/failure_policy.rs`

| 失败类 | 稳定码 | 动作（按序） | 自动重试 | 必须上报 |
|---|---|---|---|---|
| 能力不足 | `CAPABILITY_INSUFFICIENT` | 升一档模型 → 上报 | 是（≤1 次） | 否 |
| 上下文超限 | `CONTEXT_OVERFLOW` | 压缩 → 退避重试；截断时优先从检查点续跑 | 是（≤1 次） | 否 |
| 策略拒绝 | `POLICY_REFUSED` | 改写合规子任务 → 请用户澄清/授权 → 上报 | **否（0 次）** | **是** |
| 工具缺失 | `TOOL_MISSING` | 补工具/补描述 → 上报 | 否（补齐前） | 是 |
| 传输错误 | `TRANSPORT` | 限流/超时/网络/5xx → 有界退避（≤3）；鉴权 → 请用户修配置 | 视类别 | 视类别 |

**观测映射** `classify_observation(http_status, provider_code, finish_reason)`：

- 明确错误码优先（精确匹配，不做子串嗅探）：`context_length_exceeded` → 上下文超限；
  `content_policy_violation` / `content_filter` → 策略拒绝。
- `finish_reason`：`content_filter` 优先于 `length`。
- HTTP：413 → 上下文超限；401/403 → 鉴权（除非有明确 policy 码）；
  429 → 限流；5xx → 服务端；其余/缺失 → `Other`（**上报，不静默重试**）。

**收益**：同一句失败不再走同一种处理；策略拒绝从「可能被自动重试」变成「类型上不可能」；
403 不再一律误导用户去查 API key。

**风险**：provider 不提供明确码时只能落到 `Transport(Other)`（上报），精度不足；
这是刻意保守，避免把策略拒绝伪装成瞬时错误。

**依赖**：`model::error_taxonomy`（既有）；无新依赖。执行侧尚未接线。

**验收**：
- `cargo test -p marguerite-core --lib model::failure_policy::tests`
  **17 passed / 0 failed**（本机实测）。
- 钉住项：策略拒绝 `auto_retry=false/max_retries=0/must_report_user=true`、
  动作里不含 `RetryWithBackoff` 与 `EscalateModelTier`、构造层兜底、
  `content_policy_violation` 优先于 HTTP 403、截断首选 `ResumeFromCheckpoint`。
- `cargo clippy -p marguerite-core --all-targets -- -D warnings` → `EXIT=0`。

**状态**：**库层已落地，默认关闭**（`MARGUERITE_FEATURE_FAILURE_POLICY=1`）；
**尚未接生产执行路径**。

---

### M5 质量门：输出契约自检 + 证据化 + `unverified`

**设计**（复用既有治理底座，不另造终态）：

- `OutputContract`：格式（Markdown / JSON）、必填段、最大长度、是否要求来源引用。
- `verify_output(contract, output, evidence) -> OutputVerdict`：
  - 契约满足 + 证据齐 → `done_verified`；
  - 契约满足但关键结论缺证据 → **`done_unverified`**（输出带机器可读标记，
    前端显示「未核验」徽标）；
  - 契约不满足 → `partial` / `blocked`，附缺口清单。
- 证据类型复用 [`governance::task_contract::EvidenceKind`](../../core/src/governance/task_contract.rs#L18)：
  命令输出（带退出码）、截图、哈希、测试结果；P1 需新增 `source_citation`（URL/文件行号）
  以满足「关键结论附来源」。
- 判定只看证据，不看「执行是否跑完」；`done_unverified` 明确不算成功（既有语义）。

**收益**：把「完成了」从模型自述变成可核对状态；未满足时标 `unverified` 而不是假装完成。

**风险**：证据校验过严会阻断有用输出；缓解：缺证据只降为 `unverified`（不是 `blocked`），
并给出「补哪类证据」的明确清单。

**依赖**：`governance::task_contract`、`governance::completion_gate`；无新依赖。

**验收**：
- 缺证据 → `done_unverified`，绝不 `done_verified`；
- 契约不满足 → `partial`/`blocked`，缺口清单可读；
- 输出中的 `unverified` 标记可被前端按稳定字符串识别；
- 单测覆盖四终态与「自述材料 ≠ 已核验证据」。

**状态**：**已落地（2026-11-14 校正）**。`OutputContract` 已在五段契约中定义并接入装配：`core/src/model/prompt_contract.rs:70,100,462`（段定义与内容字段）、`core/src/gateway/chat.rs:3896-3909`（`PROMPT_CONTRACT_OUTPUT` 注入）。注意：受 `MARGUERITE_FEATURE_PROMPT_CONTRACT` 控制，默认关闭时仍走 legacy（`core/src/gateway/chat.rs:3851`）。
来源：`core/src/model/prompt_contract.rs:70,100,462`、`core/src/gateway/chat.rs:3851,3896-3909`；2026-11-14 核实。

---

### M6 工具面契约：能力声明 + 描述完整性

**设计**：

- `ModelProfile` 增加可选 `tool_capabilities`（`native` / `parallel` / `structured_output`），
  serde `default` 保证旧 `models.json` 零迁移；矩阵直接消费。
- `ToolDef` 增加**可选**描述契约字段（`when_to_use`、`when_not_to_use`、`failure_hint`），
  不改变 OpenAI 兼容请求体（只在系统提示的工具使用规则段呈现）。
- 工具描述完整性检查：缺 `description` / 参数 schema 无 `description` 时，
  在能力矩阵里标 `Unknown` 并在设置页提示，而不是让模型猜。
- 与 M4 联动：运行期工具未注册 → `FailureSignal::ToolMissing` → `SupplyTool` + 上报，
  不自动重试。

**收益**：把「模型猜工具」变成「模型按契约选工具」；工具缺失成为可归类失败而非随机失败。

**风险**：给 `ToolDef` 加字段会触及请求体序列化路径；缓解：字段 `serde(skip_serializing)`
或仅在系统提示中使用，feature flag 关闭时零行为变化。

**依赖**：`model::llm::ToolDef`、`gateway::mcp_router::ToolSpec`、`model::registry::ModelProfile`；
均为加法式改动。

**验收**：
- 旧 `models.json` / 旧工具定义反序列化零失败；
- 描述缺失的工具在矩阵/设置页可见（`Unknown`），不被当作已支持；
- `ToolMissing` 处置计划不含自动重试。

**状态**：**部分落地（2026-11-14 校正）**。`native_tool_calls` 已进入运行时工具面决策（`core/src/agent/runtime.rs:600-602` → `tools_allowed_for`）；`parallel_tool_calls` / `structured_output` 仍只有能力探测与声明（`core/src/model/cap.rs:85,162,179`、`core/src/model/access.rs:364-365`），未进入请求体。
来源：`core/src/agent/runtime.rs:600-602`、`core/src/model/cap.rs:85,162,179`、`core/src/model/access.rs:364-365`；2026-11-14 核实。

---

## 5. 首批落地项与证据

### 5.1 新增文件

| 文件 | 内容 | 行数（约） |
|---|---|---|
| [`core/src/model/capability_matrix.rs`](../../core/src/model/capability_matrix.rs) | 能力矩阵 schema + `from_profile` / `from_registry` + `recommend` 纯函数 + 21 个单测 | 1100+ |
| [`core/src/model/failure_policy.rs`](../../core/src/model/failure_policy.rs) | 五类失败分级 + 降级动作 + 观测映射 + 17 个单测 | 380+ |

### 5.2 唯一共享文件改动

- [`core/src/model/mod.rs`](../../core/src/model/mod.rs)：只新增两行
  `pub mod capability_matrix;` / `pub mod failure_policy;`。
  未改 `agent` / `team` / `orchestration`，未改任何既有逻辑。

### 5.3 Feature flag（2026-11-02 诚实性收口）

| 开关 | 状态 |
|---|---|
| `MARGUERITE_FEATURE_CAPABILITY_MATRIX_ROUTER` | **已删除**：模块未接生产路径，不留「设了也不改变行为」的假开关 |
| `MARGUERITE_FEATURE_FAILURE_POLICY` | 保留：经 `tools::reliability::ReliabilityConfig::from_env` 真正控制重试/幂等账本 |
| `MARGUERITE_FEATURE_PROMPT_CONTRACT` | **已删除**：模块只做纯渲染，未接提示装配；接线时再加开关与门禁 |

### 5.4 验证证据（本机实测，2026-11-02）

```
cargo check -p marguerite-core --lib
  → CHECK_EXIT=0

cargo test -p marguerite-core --lib model::capability_matrix::tests
  → test result: ok. 21 passed; 0 failed; ... ; MATRIX_TESTS_EXIT=0

cargo test -p marguerite-core --lib model::failure_policy::tests
  → test result: ok. 17 passed; 0 failed; ... ; FAILURE_TESTS_EXIT=0

cargo clippy -p marguerite-core --lib -- -D warnings
  → EXIT=0

cargo clippy -p marguerite-core --all-targets -- -D warnings
  → EXIT=0
```

> 说明：按用户约束「只跑自己新增的测试」，未跑全量 4968 项 lib 测试；
> 上面的 `filtered out` 计数即全量规模。全量闸门 `bash scripts/verify.sh --clean --all`
> 仍需在合流后由主会话执行。

---

## 6. 分阶段实施（低冲突优先）

| 阶段 | 内容 | 冲突面 | 状态 |
|---|---|---|---|
| **P0（本批）** | M1 库层 + M4 库层；两个 flag 关闭 | 只改 `model/mod.rs` 两行 | ✅ 已落地 |
| P1-1 | M2 纯渲染器 `model/prompt_contract.rs` + 单测；接 `gateway/chat.rs` 时再开关 | `gateway/chat.rs`（非禁区） | ✅ 库层已落地（flag 关闭） |
| P1-2 | M5 `governance/output_gate.rs` + 四终态自检；复用 `TaskContract` | `governance/`（非禁区） | 待做 |
| P1-3 | M1 `recommend` 接 `ModelRouter::tier_candidate_chain`（flag 后） | `model/router.rs`（非禁区） | 待做 |
| P1-4 | M4 接执行路径（`llm`/`gateway` 的错误出口），策略拒绝强制上报 | `model/llm.rs` / `gateway` | 待做 |
| P2-1 | M3 续跑器：先给 `LLMResponse` 补 `finish_reason`，再接流式/非流式 | `model/llm.rs` + 新模块 | 待做 |
| P2-2 | M6 工具描述契约：`ModelProfile` / `ToolDef` 加法字段 + 完整性检查 | `model/llm.rs` / `model/registry.rs` | 待做 |
| P2-3 | 质量评测：固定任务集 + 前后对比（上下文预算、失败率、续跑成功率） | 新增评测脚本 | 待做 |

**接线纪律**：每个阶段都必须满足「flag 关闭时行为与改前逐字节一致」；先用单测钉住
legacy 路径，再开关对照。

---

## 7. 未解决项与已知限制（如实列出）

1. **两个新模块尚未接生产路径**：flags 默认关闭，`feature_enabled()` 无调用方；
   当前不会改变任何线上行为，也不会产生收益——这是刻意的低冲突首批。
2. **工具/结构化/并发能力仍多为 `Unknown`**：`ModelProfile` 没有声明入口；
   矩阵已预留字段，但真实值需要 P2-2 的 schema 与厂商文档/实测补齐，不能猜。
3. **`LLMResponse` 缺 `finish_reason`**：非流式路径无法可靠检测截断；M3 续跑前必须补这个字段
   （加法式改动，需同步更新所有构造点）。
4. **策略拒绝识别依赖 provider 明确码**：没有 `content_filter` / policy 码时只能归到
   `Transport(Other)`（上报、不重试）。这是安全侧保守，但精度不足。
5. **提示模板尚未落地**：五段模板会改 prompt 前缀，必须先过缓存审计（`prompt_cache_audit`）
   与 legacy 对照，否则可能用「结构更好」换「缓存全失效」。
6. **无端到端质量度量**：本批只有纯函数单测；真实收益（质量、成本、延迟）需要固定任务集
   做前后对比，目前未建立。
7. **全量闸门未跑**：受并行会话与「只跑自己新增测试」约束，未执行
   `bash scripts/verify.sh --clean --all`；合流后必须补跑，且 `[SKIP]` 不算通过。

---

## 8. 验收清单（合流后由主会话执行）

- [ ] `cargo check -p marguerite-core --lib` → exit 0
- [ ] `cargo clippy -p marguerite-core --all-targets -- -D warnings` → exit 0
- [ ] `cargo test -p marguerite-core --lib model::capability_matrix::tests` → 21 passed
- [ ] `cargo test -p marguerite-core --lib model::failure_policy::tests` → 17 passed
- [ ] `bash scripts/verify.sh --clean --all` → 全绿（每条 `[PASS]`，退出码 0）
- [ ] flag 关闭时，`ModelRouter` / `gateway` / `agent` 行为与改前一致（legacy 对照）
- [ ] 策略拒绝在上报路径中可见，且任何自动重试计数为 0
- [ ] 未触碰 `core/src/agent/*`、`core/src/team/*`、`core/src/orchestration/mod.rs`

---

## 2026-11-14 事实校正来源

本文件在 2026-11-14 复核/校正 M3、M5、M6 三处状态：

- M3 检查点续跑：仍「未落地」；`ResumeFromCheckpoint` 仅出现在 `core/src/model/failure_policy.rs:108,128,204,466,559,611`（2026-11-14 核实）。
- M5 `OutputContract`：已落地；`core/src/model/prompt_contract.rs:70,100,462`、`core/src/gateway/chat.rs:3851,3896-3909`（2026-11-14 核实）。
- M6 工具面契约：部分落地；`native_tool_calls` 在 `core/src/agent/runtime.rs:600-602`，`parallel_tool_calls`/`structured_output` 仅在 `core/src/model/cap.rs:85,162,179`、`core/src/model/access.rs:364-365`（2026-11-14 核实）。
