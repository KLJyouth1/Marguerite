# HarnessMM 控制器设计：接入点、GDR 伪代码与 RSI 回流

> 日期：2026-11-06  
> 状态：**设计草案；未实现、未接入、未做运行时验证。**  
> 范围：基于当前工作树静态阅读，定义 EDG/GDR 控制器与原生工具链的衔接。本文不修改产品代码，不调用模型，不执行工具。  
> 配套存储：[`01-edg-schema.md`](01-edg-schema.md)。所有阈值默认值均标为 **D（本设计初始值）**，不是 Marguerite 实测，也不是论文报告值。

## 1. 先给结论：当前是多入口，做不到“全仓单点零侵入”

工具真正执行与“跳过一次 LLM 决策”不是同一件事。只拦 `ToolCycle` 时，模型请求已经发生，无法节省该次推理；只在模型前查询 EDG，又覆盖不了直接 RPC、链执行器和其他代理回路。

本设计采用两层：

1. **决策面**：在每个真实 LLM 工具回路的模型调用前查询 EDG。命中时构造带溯源的内部动作，未命中才调用原生模型。
2. **执行面**：复用各宿主已有的原生派发、审批、超时、事件和错误语义。高危规则在控制器和 `ReuseOrigin` 执行门各检查一次；不返回缓存的工具结果冒充真实执行。

**插件与 Skill 本体可以不改，但宿主回路必须增加接线。**对直调 RPC 没有“原生 LLM 推理”可跳过，EDG 不应伪装成能在这条路径上节省模型调用。v1 只自动复用只读、确定性、版本可核验的工具动作；任意写、删、执行、联网提交、支付、物理设备及未知外部工具不自动复用。

**EDG 只能替代重复推理，不能替代执行与校验。**节点声明的 `mandatory_steps` 与 `verification_plan` 在命中后照常经原生执行链运行。当前任务计划缺少任一必做/验证步骤，或计划尚未确定时，直接 miss 走完整推理；不得先调用 LLM 补计划再把该次调用包装成节省。

## 2. 当前代码接入点实证

以下行号来自 2026-11-06 当前工作树的静态阅读，不是运行时覆盖报告。

### 2.1 Rust 模型工具回路

| 回路 | 模型决策点 | 原生执行点 | 目标接法 |
|---|---|---|---|
| 真流式主回路 | [`agent/stream_loop.rs:1006`](../../../core/src/agent/stream_loop.rs#L1006) 调 `round_stream`；[`agent/stream_loop.rs:814-834`](../../../core/src/agent/stream_loop.rs#L814-L834) 构造 `ToolCycle` | [`agent/stream_loop.rs:1421-1442`](../../../core/src/agent/stream_loop.rs#L1421-L1442) 经 `execute_sequential` | 在新模型轮的 `round_stream` 前调用控制器。命中不进入 provider 流、网络恢复或 token usage；通过同一 `ToolCycle` 发真实工具事件。恢复 pending checkpoint 时先走原生恢复，禁止再用 EDG 重放已完成副作用。 |
| 非流式主回路 | [`agent/runtime.rs:1203-1212`](../../../core/src/agent/runtime.rs#L1203-L1212) 调 `chat_with_tools[_capped]` | [`agent/runtime.rs:1449-1452`](../../../core/src/agent/runtime.rs#L1449-L1452) | 在模型调用前接入；命中不调用模型、不累计 provider tokens，工具结果仍按原路径进入历史。 |
| 多策略回路 | [`agent/multi_strategy.rs:339-342`](../../../core/src/agent/multi_strategy.rs#L339-L342) | [`agent/multi_strategy.rs:345-350`](../../../core/src/agent/multi_strategy.rs#L345-L350) | 每个策略有独立消息与工具面，receipt 必须包含策略 ID 和工具面哈希，不能跨策略共享命中。 |
| 子代理普通/编队回路 | [`agent/subagent.rs:1198-1205`](../../../core/src/agent/subagent.rs#L1198-L1205)、[`agent/subagent.rs:1384-1405`](../../../core/src/agent/subagent.rs#L1384-L1405) | 两个回路均使用各自构造的 `ToolCycle`，见上述相邻行 | 在 `chat_with_tools` 前接入；receipt 包含 parent task、成员角色、unattended、审批门身份和工具面。子代理不能因为父任务命中而继承一个不同权限域的动作。 |

这些路径最终汇聚到 [`agent/tool_cycle.rs:704-860`](../../../core/src/agent/tool_cycle.rs#L704-L860) 的顺序/并行/单工具入口，再经 [`agent/tool_cycle.rs:957-1069`](../../../core/src/agent/tool_cycle.rs#L957-L1069) 的审批、缓存、超时与压缩，最后由 [`agent/tool_cycle.rs:892-916`](../../../core/src/agent/tool_cycle.rs#L892-L916) 调 `ToolExecutor::execute` 或 `ToolRegistry::execute_local_tool`。

**可复用的统一点**：命中的动作应进入 `ToolCycle`，而不是直接调工具本体。实现时可在 `DispatchContext` 增加仅供进程内使用的 `ReuseOrigin`，让 [`dispatch_cached`](../../../core/src/agent/tool_cycle.rs#L957-L1069) 对“来源为 EDG”的动作再拒绝高危工具。该改动属于宿主接线，不要求工具插件修改。

### 2.2 Rust 链、Skill、插件、MCP 与设备旁路

| 路径 | 当前事实 | EDG 边界 |
|---|---|---|
| ChainExecutor | [`chain/executor.rs:469-679`](../../../core/src/chain/executor.rs#L469-L679) 自有审批/重试/fallback；[`chain/executor.rs:734-819`](../../../core/src/chain/executor.rs#L734-L819) 直接分发 Tool/Skill/Expert/Guard，未经 `ToolCycle` | 这是已确定计划的执行器，本身没有每次模型推理可跳过。v1 不在此自动重放 EDG；若未来复用链级决策，必须在 `exec_prepared` 前另接控制器并复用同一审批，不得只拦 `exec_tool` 就宣称全链覆盖。 |
| Skill 作为工具 | [`tools/skill_tools.rs:117-187`](../../../core/src/tools/skill_tools.rs#L117-L187) 将 `list_skills/use_skill` 注册进 `ToolRegistry`；`use_skill` 加载并渲染专家 prompt | 注册工具路径可复用原生 `ToolCycle`，Skill 文件无需修改。但 `use_skill` 返回的是指引，不等于整项任务已完成；不能把 prompt 文本缓存冒充任务结果。 |
| Chain 的 Skill/Expert/Guard | [`chain/executor.rs:746-805`](../../../core/src/chain/executor.rs#L746-L805) 分别调用技能引擎、专家代理和护栏 | v1 **不支持这些类型的自动复用**。它们不是 `ToolRegistry` 的统一工具调用，需独立语义与后置条件。 |
| 直接插件 RPC | [`gateway/plugins_mcp_rpc.rs:238-267`](../../../core/src/gateway/plugins_mcp_rpc.rs#L238-L267) 的 `plugins.mcp.call` 到 [`plugins/mcp_launch.rs:315-325`](../../../core/src/plugins/mcp_launch.rs#L315-L325) 直接 `tools/call` | 绕过 `ToolCycle`，且调用方已明确给动作，没有 LLM 可跳过。不能宣称 EDG 对插件全入口零侵入；只允许注册到 ToolRegistry/MCP 工具面的插件经宿主回路复用。 |
| 入站 MCP `tools/call` | [`mcp/server.rs:304-352`](../../../core/src/mcp/server.rs#L304-L352) 直接 `registry.execute_local_tool` | 是外部客户端明确调用，不做决策复用。执行面可增加来源/策略检查，但不会因此产生模型节省。 |
| 远端 MCP 工具 | [`mcp/registry.rs:60-64`](../../../core/src/mcp/registry.rs#L60-L64)、[`mcp/registry.rs:101-119`](../../../core/src/mcp/registry.rs#L101-L119) 经 `McpToolExecutor` 到客户端；本地注册表执行见 [`mcp/registry.rs:813-850`](../../../core/src/mcp/registry.rs#L813-L850) | 经 ToolCycle 的 MCP 动作可保持客户端不变，但默认属于 `unknown_external`，禁止自动复用；逐工具审核版本、schema 和只读属性后才可形成候选。 |
| 设备 RPC | [`gateway/devices.rs:255-266`](../../../core/src/gateway/devices.rs#L255-L266) 直接 `call_service`，审批分支在 [`gateway/devices.rs:268-334`](../../../core/src/gateway/devices.rs#L268-L334) | 物理副作用且独立于 ToolCycle，永不自动复用；保留设备权限与审批，不接 EDG 快路径。 |

### 2.3 Python 侧车

| 路径 | 当前事实 | 目标接法 |
|---|---|---|
| 模型调用 | [`engine/agent.py:7464-7480`](../../../pyengine/src/opensquilla/engine/agent.py#L7464-L7480) 在记录请求并增加 `turn_llm_calls` 后，于 [`engine/agent.py:7516-7522`](../../../pyengine/src/opensquilla/engine/agent.py#L7516-L7522) 调 `provider.chat` | 在请求与工具面已经确定、但 `llm_request` 和 `turn_llm_calls += 1` 之前查询 EDG。命中不得生成 provider usage 或假请求日志。 |
| Agent 工具执行 | [`engine/agent.py:11482-11500`](../../../pyengine/src/opensquilla/engine/agent.py#L11482-L11500) 调 `_execute_tool`；[`engine/agent.py:17943-18020`](../../../pyengine/src/opensquilla/engine/agent.py#L17943-L18020) 做失败循环处理并调用 `tool_handler` | 命中仍走 `_execute_tool` 和原生 `tool_handler`，携带进程内 `ReuseOrigin`；高危在执行前再次拒绝。 |
| 注册表统一 handler | [`tools/dispatch.py:1456-1480`](../../../pyengine/src/opensquilla/tools/dispatch.py#L1456-L1480) 定义注入检查、策略、预算、hook、收尾；真正 handler 调用在 [`tools/dispatch.py:1710-1724`](../../../pyengine/src/opensquilla/tools/dispatch.py#L1710-L1724) | 这是 Python 工具的执行汇聚层，但拦在这里无法跳过之前的 provider 调用。只用作原生执行与二次安全门。 |
| TurnRunner 工具构建 | [`engine/turn_runner/provider_and_tools_stage.py:182-245`](../../../pyengine/src/opensquilla/engine/turn_runner/provider_and_tools_stage.py#L182-L245) 固定技能快照并构造 `tool_defs/tool_handler` | receipt 必须绑定同一技能快照和 tool schema 哈希，不能在命中后换一套工具面。 |
| Python MCP 注册 | [`mcp/discovery.py:85-124`](../../../pyengine/src/opensquilla/mcp/discovery.py#L85-L124) 把远端调用注册成普通 handler | 插件/MCP 本体不用改，但默认 `unknown_external` 禁复用；经审核后仍走 `build_tool_handler`。 |

### 2.4 多回路与多租户计量：哪些路径计不到，为什么

**保留前述结论：不存在一个能覆盖全部模型决策与工具执行的统一拦截点，必须逐模型回路接决策面。**因此配额统计也必须按回路覆盖情况报告，不能把“尚未接线”当成“没有发生”，更不能把直调工具当成 EDG miss 来抬高或压低命中率。

统一计量状态：

- `EVALUATED_HIT/MISS/BLOCKED/RECOMMEND`：只有真实执行了决策面查询与守卫，才进入 EDG lookup 和相应分母。
- `NOT_EVALUATED`：功能关闭、回路尚未接线或明确跳过 EDG；不进入命中率分母，单独报告覆盖缺口。
- `NATIVE_NO_DECISION`：调用方已经给出确定动作，没有 LLM 决策可省；不计 hit/miss/token_saved_est，只可进入独立的原生工具次数/时长配额。
- `UNMETERED`：宿主看不到插件/侧车内部的模型调用、网络费用或副作用；表示“未知”，不是 0，也不能纳入节省分子。
- `BENEFIT_ELIGIBLE`：仍须满足 mandatory/verification 全执行、质量配对且未回退；只发生命中或只少一次 provider 调用都不能直接计收益。

| 路径 | 能计什么 | 不能计什么及原因 |
|---|---|---|
| 已接线的 Rust 流式/非流式/多策略/子代理与 Python 工具回路 | 每次真实 EDG 查询、hit/miss/blocked/recommend、原生 provider usage、验证与质量、唯一 audit_id | 尚未覆盖到的其他回路不能借用这里的命中率；每条回路必须独立有审计证据 |
| 上述回路但尚未接入决策面 | 只能沿用既有 provider/token/工具台账，并标 `NOT_EVALUATED` | 不知道同一 receipt 是否会命中，不能估一个 lookup/hit/miss 或 token 节省 |
| ChainExecutor Tool/Skill/Expert/Guard | 原生步骤次数、审批、耗时、失败与重试 | 此层执行的是已确定计划，没有逐步 LLM 决策；只有上游规划器也接线时才能计上游 EDG 决策 |
| `use_skill` 与 Chain Skill/Expert/Guard | `use_skill` 的原生工具调用、prompt 加载结果 | prompt 加载不等于完成整个技能任务；v1 不支持链级自动复用，因此无 EDG 命中和节省 |
| 直接 `plugins.mcp.call`、入站 MCP `tools/call`、设备 RPC | 独立原生操作配额、审批与执行结果，标 `NATIVE_NO_DECISION` | 调用方已明确动作，没有 LLM 可跳过；不计 lookup/hit/miss/token_saved_est |
| 插件/MCP 进程内部自行调用 LLM、付费 API 或隐写副作用 | 只有插件自愿提供的验真 usage receipt 才能计量；否则标 `UNMETERED` | 宿主看不到真实调用与价格，不能填 0、不能估算成已节省，也不能声称租户总成本完整 |
| checkpoint/pending action 恢复 | 原执行 ID 的恢复状态、实际副作用与失败 | 恢复 pending 工具不是新的模型决策；不得再次记 hit 或重复计算同一次节省 |
| 无工具 `chat_stream`、直接模型问答 | 原生 provider usage，标 `NOT_EVALUATED` 或 `NATIVE_NO_DECISION`（按宿主语义） | 没有工具决策图查询，不应为凑覆盖率生成 EDG lookup/miss |
| 组织/社区快照下载、公共赛马 | 服务端独立赛马次数、下载次数、快照 ID 与签名结果 | 下载资产不是生产命中，赛马用量不能混入租户生产节省；本地后续真实命中才属于该用户 |

多租户聚合键至少为 `(tenant_id, actor_id, library_id, snapshot_id, decision_round_id, audit_id)`，同一 `audit_id` 只能计一次。配额账本分开保存 `provider_tokens`、`native_tool_calls`、`edg_lookups`、`edg_reused_actions`、`verification_cost` 和 `unmetered_count`，不能混成一个“缓存用量”。

命中率只以 `EVALUATED_*` 为分母，同时必须并列给出：各回路 instrumented rounds、NOT_EVALUATED 数、NATIVE_NO_DECISION 数、UNMETERED 数。覆盖率只能写成 `instrumented_model_tool_rounds / host_known_model_tool_rounds`，分母明确是**宿主已知**回路；插件内部不可见调用不能进入分母，也不能据此宣称全租户 100% 覆盖。

个人运行统计默认不上传。组织统计按成员与真实审计聚合，社区统计只信服务端赛马或明确 opt-in 的聚合事件；不能用下载量冒充命中量、用公共命中率替代某租户命中率，或用组织汇总掩盖某成员的 UNMETERED。token 收益只在 `BENEFIT_ELIGIBLE` 后入账，无质量对照或计量缺失时显示“收益未知”，不显示 0 节省。

## 3. 目标数据流与边界

```text
当前结构化观测
  → 构造 ReceiptMatchProjection + receipt_hash
  → 按快照和 receipt_hash 精确查候选
  → 高危硬拦 / 版本与统计资格 / 因果依赖 / 全部守卫
  ├─ miss / recommend / blocked
  │    → 写未命中审计
  │    → 原生 LLM（推荐最多作为不可信案例，不自动给动作）
  │    → 原生工具派发与审批
  │    → 真实结果回流，生成 unverified 草稿
  └─ hit
       → 写前审计意图（失败则放弃复用）
       → 执行前二次守卫 + ReuseOrigin 高危硬拦
       → 原生 ToolCycle / _execute_tool
       → mandatory steps 按原计划真实执行
       → verification plan 全部校验/测试/构建 + 后置条件
       → 同指标质量对照；回退则保留 regression_case
       → 审计、质量与收益资格同事务收尾
       → 新证据不满足下一节点时立即回到原生 LLM
```

v1 只复用**工具决策**，不复用最终自然语言答案，不伪造 thinking，不把缓存文本标记为模型输出。多节点 EDG 每执行一个动作都形成新 receipt；下一节点重新精确匹配。最后仍由原生 LLM 阅读真实工具结果并生成答案。

## 4. Receipt 与精确匹配规则

### 4.1 匹配投影

`receipt_hash = SHA256(JCS(ReceiptMatchProjection))`，投影定义如下：

```json
{
  "receipt_version": "edg-receipt/v1",
  "request": {
    "text_sha256": "sha256:<NFC-and-LF-normalized-user-request>",
    "structured_intent_sha256": "sha256:<optional-structured-intent>"
  },
  "action_constraint": {
    "name": "read_file 或 null",
    "params_schema_hash": "sha256:<schema 或 null>",
    "action_params_hash": "sha256:<explicit-params 或 null>"
  },
  "evidence": {
    "cursor": "sha256:<ordered-observation-ids-and-content-hashes>",
    "latest_observation_hash": "sha256:<latest-observation>",
    "new_branch_hash": "sha256:<logical-branch>"
  },
  "causal_state": {
    "completed_node_ids": ["node-a"],
    "effect_hashes": ["sha256:<verified-effect>"]
  },
  "environment": "<与节点 env_fingerprint 同结构>",
  "tool_surface": [
    { "name": "read_file", "source": "local", "version": "…", "schema_hash": "sha256:…" }
  ],
  "execution_policy": {
    "mode": "agent",
    "role": "main 或 subagent-role",
    "unattended": false
  },
  "task_plan": {
    "mandatory_step_hashes": ["sha256:<ordered-required-step>"],
    "verification_plan_hash": "sha256:<complete-current-verification-plan>"
  }
}
```

- 原始请求文本不进入 EDG，只存哈希。文本仅做 Unicode NFC 与 CRLF→LF 规范化；其余任何字符变化都会得到不同哈希。
- 随机 task/session/run ID、墙钟时间、耗时、随机 tool-use ID 不进入匹配投影，但完整值可留在私域审计引用中。
- evidence 按稳定 observation ID 排序并包含内容哈希。**出现新证据、新增分支、未知 observation producer 或 effect hash 变化，receipt 直接变化并 miss。**
- `action_constraint` 可以来自显式 RPC/调用方，也可以是 EDG 图内的已确定下一步。普通聊天首轮没有动作约束时，以 request + evidence + environment + tool surface 查唯一候选；不能先让 LLM 猜动作再声称节省了这次 LLM。
- 工具 schema 来源为 Rust `ToolExecutor::input_schema()` 和 Python 注册表同源定义，不用只含名称/描述的目录摘要替代。
- `task_plan` 必须来自宿主已经确定的计划，包含全部当前 mandatory step 定义 hash 与完整 verification plan hash。计划缺失返回 `PLAN_UNAVAILABLE`；复用前再与节点的 `mandatory_steps` 和 `verification_plan` 逐项比对，缺步骤、同名弱步骤或降低验证强度均 `PLAN_INCOMPLETE` miss。

### 4.2 匹配顺序

1. 读取 `CURRENT` 快照和 kill list；快照或内容根哈希无效则 miss。
2. 以 `receipt_hash` 在 personal → 当前 organization → public 顺序查询。每个域只取最新 `raced_passed` 且未 tombstone 的版本；同一内容重复按 `content_sha256` 去重。
3. 第一个有候选的域若给出多于一个不同候选，返回 `AMBIGUOUS_CANDIDATE`，不按相似度投票。
4. 若调用方已给动作约束，动作名、参数 schema hash、具体参数 hash 任一不同即 miss。没有显式动作约束时才使用节点存储的动作。
5. 高危/未知来源、非只读或不确定性工具直接 `HIGH_RISK_BLOCKED` / `TOOL_NOT_REUSABLE`，强制原生 LLM；成功率和人工资产声明不能覆盖。
6. `unverified` / `retired` 不可命中。统计低于阈值只返回 `LOW_CONFIDENCE`；质量样本不足、指标/基线缺失或 `output_quality_score < quality_baseline` 只返回 `QUALITY_BELOW_BASELINE` 案例推荐。
7. 因果前置必须在当前 run 中已成功执行且效果哈希一致；缺前置、成环、额外分支、新证据全部 miss。
8. 重新计算节点 `content_sha256`、`guard_hash`、环境指纹、工具/插件版本、schema 和前置条件。任何缺失、错误或不等都 miss。
9. 计划完整性校验：节点两类计划均不得为空，当前计划必须覆盖全部 `mandatory_steps` 与 `verification_plan`，每项定义 hash 一致；否则 miss。
10. 写前审计后、工具执行前再做一次环境、计划与快照检查；变化则撤销 ticket，不执行。

向量索引如未来用于案例列表，其结果只能进入独立的 `recommend` 通道，且必须标注“未校验案例”，永远不能转换成 `hit`。

## 5. 安全、预算与错误语义

| 配置 | 默认值 | 单位 | 来源 | 超限行为 |
|---|---:|---|---|---|
| `enabled` | `false` | 布尔 | D | 默认完全走原生路径；完成离线与真实链路验收后才按域开启 |
| `lookup_timeout` | 25 | ms/次 | D | `LOOKUP_TIMEOUT` miss，不等待全库扫描 |
| `guard_timeout` | 50 | ms/次 | D | `GUARD_TIMEOUT` miss |
| `audit_write_timeout` | 25 | ms/次 | D | 命中意图未提交则 `AUDIT_UNAVAILABLE`，放弃复用 |
| `decision_budget` | 100 | ms/轮，含查询/守卫/写前审计 | D | `DECISION_BUDGET_EXCEEDED`，走原生 LLM |
| `candidate_cap` | 4 | 个不同内容候选/域 | D | 超过即 `AMBIGUOUS_CANDIDATE`，不继续猜测 |
| `max_reused_actions_per_turn` | 8 | 个动作/turn | D | 回到原生 LLM，防缓存回路替代正常预算 |
| `case_recommendation_cap` | 1 | 个案例/轮 | D | 最多一个不可信短案例；不注入即无额外 token |
| `incident_retention` | 30 | days | D | 私域误复用证据包到期删除；审计哈希记录按既有审计策略保留 |
| `min_quality_samples` | 20 | 个同指标验证样本 | D | 不足时仅推荐，不自动复用；与 reuse attempts 阈值取较大者 |
| `regression_case_retention` | 365 | days | D | 质量回退样本私域保留，用于守卫收紧，不进入公共导出 |

其他错误规则：

- **审计故障**：命中必须先提交 write-ahead 记录；失败则不执行缓存动作，显示 `EDG_AUDIT_UNAVAILABLE` 并走原生 LLM。自动复用在该 writer 恢复前关闭。miss 审计若也失败，原生任务可继续，但界面必须显示审计降级；不能声称这段时间“每次都有审计”。
- **执行故障**：保留真实错误，不把失败改写为命中成功。将错误观测交给原生 LLM；不得自动重放同一动作。
- **后置条件失败**：记录 confirmed misuse；只读动作可在隔离沙箱回放核查，生产路径不自动再执行一次。
- **收尾统计故障**：工具结果已经发生时不能假装修复或回滚。节点立即隔离，返回真实工具结果并附加 `EDG_ACCOUNTING_DEGRADED`，由对账任务修复。
- **取消/超时**：沿用原生取消和工具超时。控制器预算只覆盖 EDG 自身，不能缩短原生工具/审批预算。
- **阻塞 I/O**：SQLite 与文件哈希不得在 Tokio/asyncio worker 上直接阻塞；使用有界 `spawn_blocking` / `to_thread`，超时后放弃复用。

## 6. Rust 伪代码

以下是目标类型与控制流，不是可直接编译的产品代码。`NativeHarness` 代表各宿主适配器；它的 `infer` 必须调用原有 `round_stream/chat_with_tools`，`dispatch` 必须走原有 ToolCycle 与审批。

```rust
#[derive(Clone)]
struct Receipt {
    task_id: String,
    run_id: String,
    receipt_ref: PrivateRef,
    match_projection: CanonicalJson,
    receipt_hash: Sha256,
    environment: EnvFingerprint,
    evidence_cursor: Sha256,
}

struct ReuseOrigin {                 // 仅进程内构造，外部 JSON 不能伪造
    audit_id: String,
    snapshot_id: String,
    node_id: String,
    node_content_sha256: Sha256,
    receipt_hash: Sha256,
}

enum ControllerDecision {
    Reuse { node: EdgNode, origin: ReuseOrigin },
    Native { reason: ReasonCode, recommendation: Option<CaseRecommendation> },
}

#[async_trait]
trait NativeHarness {
    async fn infer(&mut self, case: Option<CaseRecommendation>)
        -> Result<NativeStep, NativeError>;
    async fn infer_with_observation(&mut self, observation: ToolObservation)
        -> Result<NativeStep, NativeError>;
    async fn dispatch(&mut self, action: Action, origin: Option<ReuseOrigin>)
        -> Result<ToolResult, NativeError>;
    async fn execute_mandatory_steps(&mut self, plan: &MandatorySteps)
        -> Result<PlanExecutionReport, NativeError>;
    async fn execute_verification_plan(&mut self, plan: &VerificationPlan)
        -> Result<VerificationReport, NativeError>;
}

struct EdgController {
    repositories: DomainRepositories,  // personal RW；org/community 各自只读连接
    config: ControllerConfig,
    audit: AuditWriter,
    risk: HighRiskPolicy,
}

impl EdgController {
    async fn decide(&self, receipt: &Receipt) -> ControllerDecision {
        if !self.config.enabled {
            return native(ReasonCode::DISABLED);
        }

        let decision = timeout(self.config.decision_budget, async {
            let snapshot = self.repositories.current_snapshot().await?;
            snapshot.verify_root_and_kill_list()?;

            // spawn_blocking；SQL 永远带 snapshot_id + receipt_hash + status。
            let candidates = timeout(
                self.config.lookup_timeout,
                self.repositories.lookup_exact(snapshot.id, receipt.receipt_hash),
            ).await.map_err(|_| EdgError::LookupTimeout)??;
            let candidates = dedupe_by_content_hash(candidates);
            if candidates.is_empty() {
                return Ok(native(ReasonCode::NO_CANDIDATE));
            }
            if candidates.len() > 1 || candidates.len() > self.config.candidate_cap {
                return Ok(native(ReasonCode::AMBIGUOUS_CANDIDATE));
            }
            let node = candidates.into_exact_one()?;

            if let Err(rule) = self.risk.ensure_reusable(&node.action) {
                return Ok(native_with_audit(
                    ReasonCode::HIGH_RISK_BLOCKED,
                    Some(rule.audit_metadata()),
                ));
            }
            if node.verification_status != VerificationStatus::RacedPassed {
                return Ok(native(ReasonCode::NOT_VERIFIED));
            }
            if !self.statistics_eligible(&node) {
                return Ok(native_with_recommendation(
                    ReasonCode::LOW_CONFIDENCE,
                    node.as_untrusted_case(),
                ));
            }
            if !self.quality_eligible(&node) {
                // metric/baseline/score 缺失、样本不足或低于基线均只推荐。
                return Ok(native_with_recommendation(
                    ReasonCode::QUALITY_BELOW_BASELINE,
                    node.as_untrusted_case(),
                ));
            }

            let mut checks = GuardChecks::new();
            checks.push(check_action_constraint(&node, &receipt.match_projection)?);
            checks.push(check_causal_closure(&node, receipt).await?);
            checks.push(check_no_new_evidence_or_branch(&node, receipt)?);
            checks.push(check_plan_completeness(&node, &receipt.match_projection)?);
            checks.push(check_content_and_guard_hash(&node)?);
            checks.push(check_tools_plugins_schema(&node, receipt)?);
            checks.push(check_exact_action_params(&node, receipt)?);

            timeout(self.config.guard_timeout, async {
                checks.push(check_environment(&node, &receipt.environment).await?);
                checks.push(check_preconditions(&node, receipt).await?);
                Ok::<(), EdgError>(())
            }).await.map_err(|_| EdgError::GuardTimeout)??;

            if let Some(failed) = checks.first_failure() {
                return Ok(native_with_checks(failed.reason(), checks));
            }

            // 先落审计意图，再生成只能由本进程签发的 ReuseOrigin。
            let origin = ReuseOrigin::new(&snapshot, &node, receipt);
            self.audit.write_hit_intent(
                &origin, receipt, &node, checks, self.config.audit_write_timeout,
            ).await?; // 任何 Err 都放弃复用，不执行 action
            Ok(ControllerDecision::Reuse { node, origin })
        });

        match decision {
            Ok(value) => value,
            Err(error) => native_with_visible_warning(error.reason_code()),
        }
    }

    async fn revalidate_before_dispatch(
        &self,
        node: &EdgNode,
        origin: &ReuseOrigin,
        receipt: &Receipt,
    ) -> Result<(), EdgError> {
        self.risk.ensure_reusable(&node.action)?;
        self.repositories.ensure_snapshot_unchanged(origin.snapshot_id).await?;
        ensure!(origin.receipt_hash == receipt.receipt_hash, EdgError::ReceiptChanged);
        ensure!(node.content_sha256 == origin.node_content_sha256,
                EdgError::AssetChanged);
        check_environment(node, &current_environment().await?)?;
        check_no_new_evidence_or_branch(node, receipt)?;
        check_plan_completeness(node, &receipt.match_projection)?;
        Ok(())
    }

    async fn finalize_reuse(
        &self,
        origin: &ReuseOrigin,
        raw: &ToolResult,
        postcondition: PostconditionResult,
    ) -> Result<ReuseVerdict, AccountingError> {
        // 单个 SQLite 事务：终态审计 + counters + quality + benefit_eligible + tombstone。
        // postcondition 内含 mandatory/verification 完成度、同指标质量与基线。
        // 质量回退时同事务写入 regression_case；无质量对照则 benefit_eligible=false。
        // 失败会隔离节点并上报 EDG_ACCOUNTING_DEGRADED，不能静默略过。
        self.audit.commit_final_and_update_stats(origin, raw, postcondition).await
    }
}

async fn finish_native_step(
    controller: &EdgController,
    native: &mut impl NativeHarness,
    receipt: &Receipt,
    step: NativeStep,
) -> Result<RoundOutcome, NativeError> {
    match step {
        NativeStep::FinalText(text) => Ok(RoundOutcome::NativeFinalText(text)),
        NativeStep::Action(action) => {
            // 未命中后的模型动作仍走原生执行与审批，origin=None。
            let raw = native.dispatch(action, None).await?;
            // 只进入私域待验证回流队列；失败可见，不自动成为可复用资产。
            controller.audit.queue_native_evidence_best_effort(receipt, &raw).await;
            Ok(RoundOutcome::NativeTool { result: raw })
        }
    }
}

async fn run_one_round(
    controller: &EdgController,
    native: &mut impl NativeHarness,
    receipt: &Receipt,
) -> Result<RoundOutcome, NativeError> {
    match controller.decide(receipt).await {
        ControllerDecision::Native { reason, recommendation } => {
            // miss 审计失败不阻塞原生任务，但必须显示 degraded 并关闭后续复用。
            controller.audit.record_miss_best_effort(receipt, reason).await;
            let step = native.infer(recommendation).await?;
            finish_native_step(controller, native, receipt, step).await
        }
        ControllerDecision::Reuse { node, origin } => {
            if let Err(error) = controller
                .revalidate_before_dispatch(&node, &origin, receipt).await
            {
                controller.audit.abort_hit_intent(&origin, error.reason_code()).await;
                let step = native.infer(None).await?;
                return finish_native_step(controller, native, receipt, step).await;
            }

            // 执行门再次检查 origin；高危动作即使拿到伪造节点也不能执行。
            let raw = native.dispatch(node.action.clone(), Some(origin.clone())).await?;
            // 以下两组不走 EDG 跳过逻辑，而由原生计划执行器逐步运行并保留审批。
            // 依赖失败按原计划中止；未执行的剩余步骤不得标记为已完成。
            let mandatory = native.execute_mandatory_steps(&node.mandatory_steps).await?;
            let verification = native.execute_verification_plan(&node.verification_plan).await?;
            let quality = evaluate_quality(
                &node.quality_metric,
                node.quality_baseline,
                node.output_quality_score, // 更新前分数，供回归比较
                &verification,
            );
            let post = verify_postconditions(&node, &raw)
                .with_plan_reports(mandatory, verification)
                .with_quality(quality);
            let verdict = controller.finalize_reuse(&origin, &raw, post).await;

            match verdict {
                Ok(ReuseVerdict::Correct) => Ok(RoundOutcome::ReusedTool {
                    result: raw,
                    provenance: origin.public_provenance(),
                }),
                Ok(ReuseVerdict::ToolFailed)
                | Ok(ReuseVerdict::VerificationFailed)
                | Ok(ReuseVerdict::QualityRegressed)
                | Ok(ReuseVerdict::Misused) => {
                    // 把真实结果交还模型，不自动重放，不伪装成正确命中。
                    // QualityRegressed 已在 finalize 中留存 regression_case，且不计收益。
                    let step = native
                        .infer_with_observation(ToolObservation::from(raw))
                        .await?;
                    finish_native_step(controller, native, receipt, step).await
                }
                Err(accounting) => Ok(RoundOutcome::ToolWithVisibleDegradation {
                    result: raw,
                    warning: accounting.visible_code(),
                }),
            }
        }
    }
}

// 原生模型产生动作时 origin=None，现有审批、写盘、设备、插件与重试语义不变。
// 任务结束仅生成 unverified 草稿；action_params 只有在用户选择保留时写入。
```

接入真流式回路时，`RoundOutcome::ReusedTool` 被转换为真实工具调用/结果事件与历史记录，并标记 `reused=true`；不得生成假的 assistant thinking 或 provider stream chunk。接入 checkpoint 时，ticket、执行 ID 和结果状态要原子关联，崩溃恢复只续原生 pending action，不从 EDG 头部盲目重放。

## 7. Python 伪代码

Python 版保持同一判定表、错误码与统计口径。SQLite 查询、文件哈希和审计写入通过 `asyncio.to_thread`；`provider.chat` 只在 miss 时调用。命中不产生 `llm_request` 或 provider usage。

```python
@dataclass(frozen=True)
class ReuseOrigin:
    audit_id: str
    snapshot_id: str
    node_id: str
    node_content_sha256: str
    receipt_hash: str


class NativeHarness(Protocol):
    async def infer(self, recommendation: CaseRecommendation | None) -> NativeStep: ...
    async def infer_with_observation(self, observation: ToolObservation) -> NativeStep: ...
    async def dispatch(
        self, action: Action, origin: ReuseOrigin | None
    ) -> ToolResult: ...
    async def execute_mandatory_steps(self, plan: MandatorySteps) -> PlanExecutionReport: ...
    async def execute_verification_plan(self, plan: VerificationPlan) -> VerificationReport: ...


class EdgController:
    def __init__(
        self,
        repositories: DomainRepositories,
        audit: AuditWriter,
        risk: HighRiskPolicy,
        config: ControllerConfig,
    ) -> None:
        self.repositories = repositories
        self.audit = audit
        self.risk = risk
        self.config = config

    async def decide(self, receipt: Receipt) -> ControllerDecision:
        if not self.config.enabled:
            return NativeDecision(ReasonCode.DISABLED)

        async def bounded_decision() -> ControllerDecision:
            snapshot = await asyncio.to_thread(
                self.repositories.current_snapshot_verified
            )
            candidates = await asyncio.wait_for(
                asyncio.to_thread(
                    self.repositories.lookup_exact,
                    snapshot.snapshot_id,
                    receipt.receipt_hash,
                ),
                timeout=self.config.lookup_timeout_ms / 1000,
            )
            candidates = dedupe_by_content_hash(candidates)
            if not candidates:
                return NativeDecision(ReasonCode.NO_CANDIDATE)
            if len(candidates) > 1 or len(candidates) > self.config.candidate_cap:
                return NativeDecision(ReasonCode.AMBIGUOUS_CANDIDATE)
            node = candidates[0]

            try:
                self.risk.ensure_reusable(node.action)
            except HighRiskBlocked as blocked:
                return NativeDecision(
                    ReasonCode.HIGH_RISK_BLOCKED,
                    audit_metadata=blocked.safe_metadata(),
                )
            if node.verification_status != "raced_passed":
                return NativeDecision(ReasonCode.NOT_VERIFIED)
            if not self.statistics_eligible(node):
                return NativeDecision(
                    ReasonCode.LOW_CONFIDENCE,
                    recommendation=node.as_untrusted_case(),
                )
            if not self.quality_eligible(node):
                return NativeDecision(
                    ReasonCode.QUALITY_BELOW_BASELINE,
                    recommendation=node.as_untrusted_case(),
                )

            checks = GuardChecks()
            checks.add(check_action_constraint(node, receipt.match_projection))
            checks.add(check_causal_closure(node, receipt))
            checks.add(check_no_new_evidence_or_branch(node, receipt))
            checks.add(check_plan_completeness(node, receipt.match_projection))
            checks.add(check_content_and_guard_hash(node))
            checks.add(check_tools_plugins_schema(node, receipt))
            checks.add(check_exact_action_params(node, receipt))

            async def check_io_guards() -> None:
                checks.add(await asyncio.to_thread(check_environment, node, receipt))
                checks.add(await asyncio.to_thread(check_preconditions, node, receipt))

            await asyncio.wait_for(
                check_io_guards(), timeout=self.config.guard_timeout_ms / 1000
            )
            failed = checks.first_failure()
            if failed is not None:
                return NativeDecision(failed.reason_code, checks=checks)

            origin = ReuseOrigin.new(snapshot, node, receipt)
            await asyncio.wait_for(
                asyncio.to_thread(
                    self.audit.write_hit_intent,
                    origin,
                    receipt,
                    node,
                    checks,
                ),
                timeout=self.config.audit_write_timeout_ms / 1000,
            )
            return ReuseDecision(node=node, origin=origin)

        try:
            return await asyncio.wait_for(
                bounded_decision(), timeout=self.config.decision_budget_ms / 1000
            )
        except asyncio.CancelledError:
            raise
        except (asyncio.TimeoutError, EdgError, OSError, sqlite3.Error) as exc:
            # 可见、脱敏降级；原生模型错误不在此捕获。
            await self.audit.record_controller_error_safely(receipt, exc)
            return NativeDecision(reason_code_for(exc))

    async def revalidate_before_dispatch(
        self, node: EdgNode, origin: ReuseOrigin, receipt: Receipt
    ) -> None:
        self.risk.ensure_reusable(node.action)
        await asyncio.to_thread(
            self.repositories.ensure_snapshot_unchanged, origin.snapshot_id
        )
        if origin.receipt_hash != receipt.receipt_hash:
            raise EdgError(ReasonCode.RECEIPT_CHANGED)
        if origin.node_content_sha256 != node.content_sha256:
            raise EdgError(ReasonCode.ASSET_CHANGED)
        await asyncio.to_thread(check_environment, node, current_environment())
        check_no_new_evidence_or_branch(node, receipt)
        check_plan_completeness(node, receipt.match_projection)


async def finish_native_step(
    controller: EdgController,
    native: NativeHarness,
    receipt: Receipt,
    step: NativeStep,
) -> RoundOutcome:
    if step.kind == "final_text":
        return NativeFinalTextOutcome(step.text)
    raw = await native.dispatch(step.action, None)
    await controller.audit.queue_native_evidence_best_effort(receipt, raw)
    return NativeToolOutcome(raw)


async def run_one_round(
    controller: EdgController,
    native: NativeHarness,
    receipt: Receipt,
) -> RoundOutcome:
    decision = await controller.decide(receipt)
    if isinstance(decision, NativeDecision):
        await controller.audit.record_miss_best_effort(receipt, decision.reason)
        step = await native.infer(decision.recommendation)
        return await finish_native_step(controller, native, receipt, step)

    node, origin = decision.node, decision.origin
    try:
        await controller.revalidate_before_dispatch(node, origin, receipt)
    except (EdgError, HighRiskBlocked, OSError) as exc:
        await controller.audit.abort_hit_intent(origin, reason_code_for(exc))
        step = await native.infer(None)
        return await finish_native_step(controller, native, receipt, step)

    # _execute_tool 与 build_tool_handler 的注入、策略、预算、hook 均保持原生。
    raw = await native.dispatch(node.action, origin)
    # 必做与验证步骤仍由原生执行器完整执行，不走 EDG 跳过逻辑。
    mandatory = await native.execute_mandatory_steps(node.mandatory_steps)
    verification = await native.execute_verification_plan(node.verification_plan)
    quality = evaluate_quality(
        node.quality_metric,
        node.quality_baseline,
        node.output_quality_score,  # 更新前分数，供回归比较
        verification,
    )
    postcondition = (await verify_postconditions(node, raw))
    postcondition = postcondition.with_plan_reports(mandatory, verification)
    postcondition = postcondition.with_quality(quality)
    try:
        verdict = await asyncio.to_thread(
            controller.audit.commit_final_and_update_stats,
            origin,
            raw,
            postcondition,
        )
    except (OSError, sqlite3.Error, AccountingError) as accounting:
        await controller.repositories.quarantine(node, ReasonCode.ACCOUNTING_DEGRADED)
        return ToolWithVisibleDegradation(raw, accounting.visible_code)

    if verdict is ReuseVerdict.CORRECT:
        return ReusedToolOutcome(raw, origin.public_provenance())
    # ToolFailed、VerificationFailed、QualityRegressed 或 Misused：
    # 真实观测回灌，不自动重放同一动作；质量回退样本已保留且不计收益。
    step = await native.infer_with_observation(ToolObservation.from_result(raw))
    return await finish_native_step(controller, native, receipt, step)
```

`_execute_tool` 内的执行门必须识别进程内 `ReuseOrigin`：高危命中直接返回 `EDG_HIGH_RISK_BLOCKED`，普通原生调用 `origin=None` 完全沿用现有行为。不得把 origin 序列化进模型参数或接受模型自行声明 `reused=true`。

## 8. 可观测性与误复用复现

### 8.1 每次决策的审计内容

审计字段与 SQL 对齐，至少包括：

- `task_id/run_id`、私域 `receipt_ref`、`receipt_hash`；
- `snapshot_id/node_id/node_version/node_content_sha256/guard_hash`；
- 动作名、`params_schema_hash/action_params_hash`，默认不复制参数明文；
- `guard_checks[]`：每项 `code/expected_hash/actual_hash/pass/error`，错误信息脱敏；
- `decision=hit|miss|blocked|recommend` 与机器可读 `reason_code`；
- 查询、守卫、总耗时（ms）和 token 估算依据；
- `plan_completeness_hash/verification_plan_hash`、mandatory/verification 实际完成报告；
- `quality_metric/output_quality_score/previous_output_quality_score/quality_baseline/quality_paired_sample_count`；
- `verification_passed/benefit_eligible/regression_case`；无质量配对时 benefit 必须为 false；
- `previous_record_hash/record_hash`，便于发现审计链被改写。

统一 miss 原因至少覆盖：`NO_CANDIDATE`、`PARAMS_CHANGED`、`ENV_CHANGED`、`TOOL_VERSION_CHANGED`、`PRECONDITION_FAILED`、`NEW_EVIDENCE`、`CAUSAL_DEPENDENCY_MISSING`、`AMBIGUOUS_CANDIDATE`、`NOT_VERIFIED`、`LOW_CONFIDENCE`、`QUALITY_BELOW_BASELINE`、`PLAN_UNAVAILABLE`、`PLAN_INCOMPLETE`、`RETIRED`、`HIGH_RISK_BLOCKED`、`LOOKUP_TIMEOUT`、`GUARD_TIMEOUT`、`AUDIT_UNAVAILABLE`、`SNAPSHOT_CHANGED`。

### 8.2 复现一次误复用

1. 按 `task_id + audit_id` 找到终态记录，验证 `record_hash` 和前序链。
2. 读取 `snapshot_id`，核对清单 `content_root_hash` 与节点 `node_content_sha256`，防止用当前新版本替代当时版本。
3. 从私域 `receipt_ref` 读取当时的结构化观测，重算匹配投影与 `receipt_hash`；从该版本节点读取具体参数并重算参数 hash。
4. 在同一隔离 fixture 中逐项重跑守卫和**只读**动作，比较真实结果 hash 与后置条件；写类/高危动作只允许静态回放日志，不重新执行。
5. 输出首个分歧的 `guard_check`、实际结果、误判证据和修复版本。

检测到误复用时生成私域 incident bundle：匹配投影、参数、节点内容、快照清单、guard checks、结果 hash 和后置条件，不含原始聊天。默认保留 30 天（D）。若 `receipt_ref`、参数或快照已缺失，返回 `REPLAY_EVIDENCE_MISSING`，明确“无法完整复现”，不能用当前状态编一个相似结果。

### 8.3 token 与质量成对报告

- `output_quality_score` 必须和原生 `quality_baseline` 使用同一 `quality_metric`、同一 verification plan 与同一聚合口径。质量样本不足 20 次（D）、基线/分数缺失或指标不一致时仅推荐。
- `benefit_eligible = verification_passed && quality_paired && !regression_case && output_quality_score >= quality_baseline`。只有满足该式的审计才累计 `token_saved_est`。
- 每次收益输出必须同时包含 token 估算、质量指标、基线、当前分数和质量样本数。只有 token 数字而没有质量对照时标记 `UNPAIRED_NOT_BENEFIT`，不得进入收益报表。
- `output_quality_score < quality_baseline` 或低于 `previous_output_quality_score` 时写入 `regression_case`，保留私域样本、验证计划、前后质量与守卫收紧状态，默认 365 天（D）；跌破基线时仅推荐，其他下降也必须留样且不计当次收益，不能静默删除或包装成节省。

## 9. RSI 回流：统计、守卫裁剪、淘汰与回滚

### 9.1 热路径与后台职责分离

热路径只读当前快照并追加审计；RSI 作为任务结束后的后台事务运行，不在用户等待期间重写激活库。

```text
真实执行结果
  → 后置条件/用户纠正/确定性回放形成可信标签
  → 审计终态 + 统计计数同一事务
  → 达到降级或下架阈值则写 tombstone
  → 需要变更守卫时创建 parent_id 指向旧节点的新 unverified 版本
  → 隔离赛马 + 内容/隐私/许可/签名检查
  → 新不可变 snapshot（候选）
  → 原子切换 CURRENT
  → 保留 parent snapshot 与后续 kill list，支持安全回滚
```

统计标签优先级：确定性后置条件与回放 > 用户明确纠正 > 普通工具错误。模型自评不能单独把结果标为成功或误复用。`failure_count` 与 `misuse_count` 分开，避免把网络超时当成节点语义错误。

### 9.2 守卫裁剪的硬边界

- 工具/插件版本失效、关键文件条件永远不可能满足、因果前置已下架：将对应节点从下一快照剔除或标 `retired`，不是删掉条件让旧动作继续命中。
- 环境或 schema 变化：创建带新指纹的新版本，回到 `unverified`；旧版本保留供审计。
- 自动“放宽守卫”默认关闭（D）。只有能形式化证明某条件由其余条件完全蕴含，且新快照重新通过全部赛马，才可删除**冗余**条件；这一证明与赛马证据入 `source_trace_ref`。
- 不允许为了提高命中率自动删除参数、环境、版本、因果、新证据、mandatory steps 或 verification steps，不允许向量近似取代被裁掉的精确条件。
- 每个 `regression_case` 必须进入收紧队列：分析是哪个守卫未能阻止质量回退，创建更严格的新 `unverified` 版本并重跑完整赛马。原回退样本只读保留，不能删除后假装质量提升。

### 9.3 快照与回滚

`SnapshotManifest` 至少包含：

```json
{
  "snapshot_id": "edg-snapshot-…",
  "parent_snapshot_id": "edg-snapshot-… 或 null",
  "nodes": [{ "node_id": "…", "content_sha256": "sha256:…" }],
  "kill_list_hash": "sha256:…",
  "content_root_hash": "sha256:…",
  "created_at_ms": 0
}
```

- `nodes` 按 `node_id` 排序，`content_root_hash` 对完整规范化清单计算；激活前逐节点对账 SQL 内容。
- 候选快照先写同目录临时文件、flush、校验，再原子替换 `CURRENT`。读者固定一个 `snapshot_id`，不会在半代之间查询。
- 回滚是切回 parent manifest，并合并其后所有安全 tombstone；**不是把 retired 改回 raced_passed**。若 parent 节点内容 hash 对不上则回滚失败，保持当前快照并报错。
- 在途 `ReuseOrigin` 固定旧快照和内容 hash，执行前二次检查；快照切换后旧 ticket 不得继续执行。
- 统计修复不修改历史审计；追加补偿记录。资产回滚与统计纠错分开，避免用旧统计覆盖新观察。

## 10. 风险清单与工程对策

| 风险 | 失效方式 | 工程对策与剩余边界 |
|---|---|---|
| 状态漂移 | 文件、工具版本、分支、证据在存储后变化 | 环境/版本/schema/参数/effect 全哈希；执行前二次检查；新证据直接 miss。外部世界无法与 SQLite 形成全局原子事务，因此 v1 仅只读确定性工具。 |
| 缓存污染 | 用户上传恶意 EDG、公开包带指令或伪造成功率 | 三域分库；社区只读快照；白名单导出、签名、隔离赛马、独立复核；成功率只由本地真实审计计算，导入统计不参与本地资格。 |
| 高危绕过 | 删除/联网提交/支付经插件、shell、GUI 或设备别名执行 | 高危表 + 来源/可靠性未知默认拒绝 + 控制器与 ReuseOrigin 双门；shell/code/computer/devices/MCP 默认禁。直调 RPC 不走 EDG，保留原生审批。 |
| 参数微变误命中 | 可选键、数字类型、路径或值改变 | JCS 后具体参数 SHA-256；缺参数只推荐；任何差异 miss，禁止向量近似。 |
| 多入口漏接 | 只改 ToolCycle，Chain/Python/子代理/直调绕过 | 按 §2 逐回路适配并做覆盖测试；直调 RPC 不宣称模型节省；Skill/Expert/Guard v1 明确不支持。 |
| TOCTOU | 守卫后、执行前快照或文件变化 | write-ahead ticket 固定 snapshot/content/receipt，执行前二次环境检查；ticket 失效即零缓存副作用。 |
| 成本反增 | 查询、哈希、审计与案例注入超过节省 | 哈希索引、25/50/100ms 预算（D）、候选上限、低命中下架；记录 EDG 自身 ms 与推荐 token，效果以真实 usage 评估。 |
| 审计写失败 | 工具已执行但无记录，或统计丢失 | 命中先写意图；失败放弃复用；收尾失败节点隔离并显示 degraded；后台对账补偿，不吞错。 |
| 隐私泄露 | 参数、路径、任务引用、公开证明反推私有轨迹 | 默认不存参数和聊天；三域分文件；公共仅相对工作区约束与公开引用；两次确认绑定内容 hash；敏感扫描失败即拒绝。 |
| 审计无法复现 | 只留当前节点，旧版本或 receipt 已丢失 | 快照 + 内容 hash + 私域 receipt ref + incident bundle；缺证据显式返回不可复现，不伪造。 |
| RSI 越改越宽 | 为提高命中自动删守卫、旧风险版本复活 | 默认禁止自动放宽；任何内容变化新版本重赛马；回滚合并 kill list，retired 不复活。 |
| 命中少做步骤 | 为省 token 跳过 mandatory/verification 或降低验证强度 | 复用前计划完整性 miss；命中后原生计划完整执行；缺步骤或未执行均不计成功与收益。 |
| 质量回退 | token 下降但产物完整度、可运行性或 pass@1 下降 | 同指标质量基线对照；低于基线仅推荐、保留 regression_case 并收紧守卫；无质量对照不计收益。 |
| 统计/节省虚高 | 把工具 Ok 当成功、把估算当账单、重复计数 | 后置条件才算成功；usage 来源分级；显示估算样本覆盖；命中只由共享审计 writer 计数，不能多入口重复累加。 |
| 缓存死循环 | 多节点图成环或不断命中无进展 | 因果闭包检查、拒绝环、每 turn 最多 8 个复用动作（D）；仍受原生 doom-loop/预算约束。 |
| 降级造成重复副作用 | 缓存动作已执行，fallback 又重放 | v1 只读动作；失败后只把真实观测交给 LLM，不自动重放；写类和高危不进入复用。 |

## 11. 实施验收必须证伪的用例

以下是后续实施的最低测试设计，**本轮未运行**：

1. 同一 receipt 命中且只调用原生工具一次；provider 调用计数为 0，usage 不增加。
2. 参数任一值、类型、可选键变化均 miss；新增 observation/branch 也 miss。
3. 工具/插件/schema 任一版本变化 miss；多候选不投票，返回 ambiguous。
4. `delete_file`、支付、`http_request`、`shell_exec`、MCP 未知工具即使成功率满分也不执行缓存动作，原生 LLM 与审批仍在。
5. 低置信只产生最多一个不可信案例；没有自动动作，额外 prompt tokens 被计入成本。
6. Rust 流式/非流式/多策略/两个子代理回路及 Python 回路分别验证；直调插件 RPC 不被伪报为命中。
7. 审计意图写失败时底层工具调用次数为 0；统计收尾失败时节点被隔离且用户看到 degraded。
8. 快照在守卫后变化时 ticket 失效；回滚后 retired 节点仍不可命中。
9. 后置条件失败可凭 incident bundle 复现首个分歧；删除证据后返回 `REPLAY_EVIDENCE_MISSING`。
10. 当前计划缺少任一 mandatory/verification step 时 miss 且底层缓存动作未执行；计划完整时这些步骤与原生路径一样逐项执行，不能因命中减少调用。
11. 只有 token 数字而缺质量对照的命中 `benefit_eligible=false`；质量低于基线时保留 regression_case 并降级为仅推荐。
12. EDG 关闭时，Rust/Python 原有请求、工具结果、审批、checkpoint 与错误语义逐项等价。

## 12. 明确做不到或本期不承诺的项

- **做不到全仓单一拦截点、零宿主改动。**已有多模型回路和多个直接执行旁路；只能复用原生执行接口，逐个接决策面。
- **直调 RPC 没有 LLM 可跳过。**插件直调、入站 MCP、设备 RPC 不能凭 EDG 获得决策缓存收益。
- **Skill/Expert/Guard 链步骤不在 v1 自动复用范围。**Skill 作为 ToolRegistry 工具可不改本体，但不能把加载 prompt 当成整个技能任务已经执行。
- **公开包默认无具体参数，只能案例推荐。**二次确认并公开安全参数后才可能自动复用，仍须本地赛马与完整守卫。
- **不能保证所有外部状态与守卫检查原子一致。**因此 v1 排除写类、副作用和不确定工具，而不是声称 CCS 在所有场景无侵入成立。
- **没有确定的当前任务计划就不能自动复用。**需要 LLM 现场生成计划时走完整推理，不把计划成本隐藏到命中之后。
- **没有本项目命中率、token 节省率、质量提升或性能实测。**上述预算与阈值只是待验证的工程初值；任何后续 token 收益都必须带同口径质量对照。
