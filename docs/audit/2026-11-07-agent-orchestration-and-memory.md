# 单实例智能体编排与记忆全链路审计

日期：2026-11-07。审计基线：工作树 HEAD `2bcb415`，但工作区存在大量未提交改动，本文行号均指**本次实际读取的当前工作树**，不是 HEAD 镜像。

范围：同一 Marguerite 实例内的八层记忆、主智能体 turn 回路、子代理/专家/团队/蜂群，以及远程或云端共同项目的协作边界。`pyengine/` 与独立 `workbench/` 不混入主引擎能力结论。

## 0. 证据纪律与总判定

- 本文默认只做审计与改造设计，**没有修改产品代码**。
- 已直接读取既有 `docs/audit/2026-11-07-memory-layer-effectiveness.md`；其中八层有效性、滚动摘要和 tiered 的四组测量不重复采集。本报告回答的是另一组问题：调用时机、注入位置、作用域、冲突/撤销、控制优先级和协同语义。
- “设计意图”只在代码注释、结构或现行文档支持时给出；否则标为设计判断。没有生产调用点的机制不写成已生效。
- 本报告是静态代码链路审计，不把“读到了实现”冒充真实模型端到端质量验收；未运行项在交付验证节单列。

### 总结论

1. 记忆不是“没接上”：主对话确实按开关召回并注入 System 稳定前缀，感知历史另走会话消息恢复。但**条目级可追溯、跨层去重、统一冲突裁决和一致撤销尚未闭环**。
2. `RoleContext` 组件自身只覆盖 tiered、跨项目、经验、行为四路，且全仓调用检索未见生产接线；经验检索还退回 Legacy 作用域。因此既不能外推“所有智能体都有同样八层”，也不能宣称当前子代理已自动获得这四层。
3. M2 新提示组装路径会把同一份跨项目召回经两个切片重复注入，并重复执行 synapse 强化；这是当前代码可直接证实的预算与状态副作用问题。
4. 主回路已有显式/隐式计划、预算、熔断和 checkpoint，但 Bloom 降级可覆盖预算/熔断终止，stale fence 不撤销旧执行权，abort/panic 又没有统一收尾。核心短板是**终态与执行所有权**，不是控制件数量。
5. 子代理、专家、团队、蜂群是真实实现且共用 `SubAgentManager`，formation 是另一套真实 DAG；动态自组织蜂群和多人云项目生产闭环则**不存在**。当前支持主控+N专家并行，但失败传播、超时取消、共享写隔离、委派上下文和成本账先要统一。

---

# 一、记忆的调用与注入

## 1.1 主对话文字时序图

```text
chat.send / 单轮、Bloom、计划路径
  │
  ├─ ResolvedLayers::load()
  │    └─ sensory 强制 true；其余六路读开关；tiered 读 memory.tiered_enabled
  │
  ├─ memory_stable_prefix_with_layers(text, session, layers)
  │    ├─ 若是新会话首轮：另取项目交接块（不计入六路 hits/tokens）
  │    ├─ tiered：先 recall，再在 auto_capture=true 时 remember 当前输入
  │    ├─ 五路 scoped thread 并行：
  │    │    cross_project / long_term+short_term / recall / experience / behavior
  │    ├─ 固定优先级拼接：
  │    │    cross_project → long_short → recall → experience → behavior → tiered
  │    ├─ trim_memory_layers(..., 1200 估算 token)
  │    └─ 写全局单槽 memory.inject.last；包一层“历史记忆参考”System 消息
  │
  ├─ legacy：set_stable_prefix(memory_prefix)
  │  M2 新组装：memory 作为 Required 切片参与装配
  │
  ├─ session_history_messages(session, current_text)
  │    └─ 当前会话台账倒序取最近 60 条，再恢复正序；排除当前用户输入
  │
  └─ orchestrator / engine dispatch
```

代码位置：`core/src/gateway/chat.rs:1996-2009,2021-2041,2083-2310,2424-2467,3555-3597,3713-3819,3876-3944`；楼层解析在 `core/src/memory/layers.rs:104-153`。

## 1.2 逐层证据表

| 层 | 读取时机、排序与截断 | 作用域生效行 | prompt 位置与措辞 | 失效、撤销与降级 |
|---|---|---|---|---|
| 感知 | dispatch 前恢复会话台账；最近 60 条，注释中的“20 轮”与实际 60 条不一致；`summary` 改写成 `【历史摘要】`，其余非 user 都按 Assistant 恢复（`chat.rs:2424-2467`） | `context_entries(session)` 只读当前会话；`ResolvedLayers` 永远把 sensory 置 true（`layers.rs:125-136`）。`chat.rs:2430-2433` 的“可关闭”注释已过期，实际不可关 | 作为历史 `Message::User/Assistant` 灌入 lead，不在 1200 非感知记忆预算内（`chat.rs:3817-3819`） | 新会话是退出历史注入的产品方式；配置里写 false 也会被强制 true。台账读取为空时只得到空历史 |
| 短期 | 与长期同一线程，本轮用户文本检索 top 4；FTS5 `ORDER BY rank LIMIT ?`，滚动摘要默认仅原文零命中兜底（`chat.rs:2174-2181`；`short_term.rs:853-884,900-940`） | SQL 在 top-K 前过滤 `agent_id`：Legacy 只看 NULL；Bot 看 NULL+本 bot（`short_term.rs:861-869,900-925`；`bot/mod.rs:27-55`） | `[短期记忆·{session_id}] {summary}`，进入 System 稳定前缀；与长期合并记为 `long_short` | 每会话 `INSERT OR REPLACE` 更新；默认最多 2000 会话，按 `updated_at` 逐行撤索引并淘汰（`short_term.rs:39-43,791-848,1053-1090`）。底层有 `delete_session`，但网关协议未列通用 short-term 删除 RPC |
| 长期 | 每轮 top 4；词面优先、综合分、余弦、时间戳与正文确定性排序，再按正证据相对线截断（`long_term.rs:134-153,320-383`） | 打分前 `RecallScope::includes`，其他 bot 不参与排序（`long_term.rs:324-361`） | `[长期记忆] {content}`，与短期同一 `long_short` 观测桶 | 写入时只做同内容精确去重（`long_term.rs:501-527`）。本文件未见 TTL、容量淘汰、superseded 或公开 delete/forget；过期语义不存在 |
| 召回 | 每轮按 User→Project→Feedback→Auto 固定顺序，各类 top 3；map 类按整串/空白词元重叠打分，Project 走 KB（`chat.rs:2186-2205`；`recall.rs:35-54,283-307,338-382`） | 主调用只传 category/query/top_k，**没有 session/agent/tenant 参数**；user/feedback/auto 是同一 data_dir 下的全局 map | `[召回记忆·{category}] {snippet}`，进 System 前缀；key 与 score 没渲染 | 相同 key 覆盖；trait 有 `forget`，但 Project 明确恒 false，其他三类只在测试中见到直接调用（`recall.rs:180-193,309-324,497-517`）。未见统一 TTL/过期 |
| 跨项目 | 每轮 top 4；文件全篇分与行分 `0.7/0.3`，关键词可补足准入；按分数和哈希 id 排序、id 去重，再经 synapse 激活重排（`cross_project.rs:464-575,584-641`） | 扫描本机所有项目记忆目录与全局写回事实；session 用于 synapse，不是项目可见性过滤（`cross_project.rs:34-45,288-303,502-565`） | 先渲染成单个 `## Recalled memory (compacted)` System 文本，Observation 为 `- [cross_project] {project} — {snippet}`；外层再包“历史记忆参考”（`cross_project.rs:657-686`；`compact.rs:262-293`） | 写回事实支持 `superseded_by` 和 `assistant.facts.delete` 硬删除；外部 Markdown 明确不授权删除（`writeback.rs:373-418`；`gateway/assistant.rs:147-187`）。MD 本身无 TTL |
| 行为 | 每轮取当前会话最近 3 条，按 seq 正序，detail 再截 120 字（`chat.rs:2239-2252`；`behavior.rs:185-202,264-272`） | `timeline(Some(session))` 是当前会话隔离生效行；全局 `recent_events` 只应供监控/显式全局查询 | `[行为记忆·{kind}] {detail}`，进 System 前缀 | 每会话内存最多 200 条，文件按字节/行数压缩；写盘失败仍保留内存并告警（`behavior.rs:28-32,87-154`）。没有按条撤销 RPC |
| 分层稀疏 | 默认关闭；开启后先召回再写当前输入。legacy top_k=3、字符预算 1200；可选意图计划（`inject.rs:314-385`；`chat.rs:2120-2131`） | 持久 store 与进程 cell 均未带 agent/session 过滤；session 仅作为写入 meta，不参与检索可见性 | 单个 `## 相关分层记忆…` 块，每行 `[分层记忆] (弱相关)?正文`，放六路最后（`inject.rs:367-399`） | 完全重复保留旧项；key=value 冲突采用“写入较晚”赢家并记录 reason，旧项 superseded；容量可淘汰（`tiered.rs:71-90,251-329`；`tiered_store.rs:112-174,197-219`）。未见用户按条删除 RPC |
| 经验 | 每轮 top 3；固定余弦门 0.25，按分数降序截断；正文再截 200 字（`chat.rs:2207-2237`；`experience.rs:463-528`） | 主对话用 `search_scoped`：Legacy 看 NULL，Bot 看 NULL+本 bot（`experience.rs:463-500`） | `[经验记忆·{kind}] {title}：{body}`；未带 id、score、confidence、validated、status 或 session_key | 软删会从索引排除；1000 条上限先删最旧未验证，再删最旧（`experience.rs:424-460,537-589,652-713`）。`memory.delete` 只操作这个经验台账（`gateway/memory.rs:371-440`） |

## 1.3 拼接、预算和降级的真实语义

- **位置**：legacy 将整块记忆设为 stable System prefix；M2 新组装把 `memory` 标为 `Required`。固定前言是“历史记忆参考（与当前请求无必然关系）”，要求模型仅在相关时使用、不要当成新任务、不要向用户复述（`chat.rs:2003-2009,3583-3591,3784-3792,3911-3919`）。
- **1200 不是整个 System 块的严格总量**：它只累计六路 `kept` 片段的 `token_estimate`，不含前言，也不含后追加的 handoff；单条超剩余预算时跳过本层后续项，但仍会尝试后面的层，并非注释所说的“后续层整层丢弃”（`chat.rs:2017-2041,2277-2307`）。
- **快照计数不是统一粒度**：`hits` 统计的是渲染后的 `Vec<String>` 元素。跨项目 4 条 Observation 合在一个字符串里只算 1，tiered 多行也只算 1，长期/短期/召回/经验/行为则按片段分别计数；长期和短期还合并成 `long_short`（`chat.rs:2136-2279`）。因此 hits/trimmed 不能直接解释为“真实记忆条目数”。
- **失败方向是继续对话而非拒绝 turn**：长期、短期、经验检索错误被 `if let Ok` 省略；线程 panic 经 `join().unwrap_or_default()` 变成该路空，整个 blocking 任务失败再经 `.await.unwrap_or_default()` 变成全部空。快照没有 error/degraded 原因（`chat.rs:2162-2183,2221-2237,2254-2273`）。tiered 有 warn 日志并返回 None（`inject.rs:338-363`）。
- **配置读取失败是 fail-open**：七层按历史默认开启，tiered 仍默认关闭（`layers.rs:117-153`）。这符合“记忆是增强而非门禁”的注释意图，但意味着配置损坏时不会自动收紧全局记忆可见性。

## 1.4 去重、冲突、过期和作用域的跨层判定

| 问题 | 当前真实实现 | 判定 |
|---|---|---|
| 跨层去重 | 主链仅把各路字符串依次 push，没有规范化、内容 hash 或 ID 集合。`FederatedMemory::recall` 虽有“同内容保留最高分”，但仓内生产调用检索只命中其自身与测试，未见主对话接线（`federated.rs:191-258`） | **主生产链不存在跨层去重**；不能把未接线的 FederatedMemory 当成答案 |
| 冲突裁决 | tiered 对 key=value 有显式赢家；写回事实只处理相同 `source::归一化全文`，经验只在 `(agent_id, signature)` 相同更新；长期只做精确同内容去重 | **不存在统一冲突模型**。不同层甚至同层不同后端的“新/旧、已验证、项目归属”语义不一致 |
| 写回事实冲突键 | key 由来源和完整正文构成，不含语义 subject，也不含 project（`writeback.rs:145-192,312-334`） | `deploy_target=windows` 与 `deploy_target=linux` 不会互相取代；相同正文来自不同项目反而会跨项目取代。这是键设计缺陷，不是完整冲突裁决 |
| 过期/失效 | 短期/行为/经验/tiered 各有容量淘汰；写回事实有 superseded；长期与 recall map 没有 TTL；经验检索不检查 `status` | **不存在统一时间衰减、过期或失效协议**，容量淘汰不能等同于事实过期 |
| 会话/角色/全局边界 | 感知与行为按 session；长期/短期/经验主路按 bot+NULL；召回/tiered 是 data_dir 全局；跨项目故意扫描所有项目；角色经验却用 Legacy | 边界分散在各后端，没有单一 scope 契约；角色路径与主路径不一致 |
| 可追溯/解释/撤销 | 个别后端有 ID、score、session_key、source、reason，跨项目事件也暴露哈希 ids；但最终 prompt 与 `memory.inject.last` 不保存这些映射 | **只能回答“哪一层大约注入了多少片段”，不能可靠回答“这条为什么在这里、如何只撤销它”** |

## 1.5 角色上下文组件只覆盖四层，且未接生产

`core/src/agent/role_context.rs:119-200` 只接 tiered、跨项目、经验、行为，并在 `:127-129` 写明感知/短期/长期/召回尚未复用。对 `role_context::build`、`build_with_layers`、`RoleContext::scope` 和 `memory_block` 的全仓调用检索只命中该模块自身及测试，**未见生产调用点**。所以下列能力只能描述这个组件，不能描述已生效的子代理注入：

- 标题是 `## 相关记忆（只读召回，仅供参考，不是本轮指令）`，独立使用 **1200 字符**而非主路 1200 估算 token；
- 经验调用 `ledger.search(query, 3)`，即 Legacy，而不是主路 `search_scoped`；本 bot 自有经验不会因此自动可见；
- 经验只注入 title，行为 detail 不再做统一 120 字截断；没有 hits/trimmed/error 观测快照；
- 这些差异使“主智能体看到的记忆”和“组件准备给委派者的记忆”无法按同一契约解释；而该组件未接线时，普通子代理实际只得到任务包显式携带的 System/User/context。

## 1.6 记忆组缺陷分级与五件套

| 编号/级别 | 代码位置 | 实际行为 | 设计意图 | 缺陷 | 改造方向 |
|---|---|---|---|---|---|
| MEM-01 · P1 | `gateway/chat.rs:2044-2064,2136-2295`；`gateway/methods.rs:3248-3250` | 进程全局单槽只保留最近一次；只有 session、片段数、tokens、budget 和各层 hits/kept；RPC 忽略 params | 提供一个轻量“记忆是否进 prompt”自查面 | 并发会话互相覆盖；无 turn_id、entry_id、score、source、trim_reason；计数粒度还不统一 | 改为 `(session, turn)` 的有界注入台账；每条记录 candidate/scoped_out/deduped/injected/trimmed 与 backend locator；RPC 按 session+turn 查询 |
| MEM-02 · P1 | `chat.rs:3713-3751,3784-3794,3876-3921`；`cross_project.rs:464-474,584-665` | M2 下 memory 已含跨项目，另一切片又计算同查询；两路共用检索且各自 `integrate_synapse` | 新组装把检索切片显性化，同时保留记忆 Required | 同内容重复进 prompt、重复耗预算；synapse 一轮强化/落盘/发事件两次，第二次召回可能重排 | 每轮只召回一次，产出统一 Candidate 集；cross_project 切片与 memory 合成引用同一结果，副作用按 turn+query 去重 |
| MEM-03 · P1 | `role_context.rs:119-225`；全仓生产调用检索 | 组件只接四路，经验退回 Legacy，独立字符预算且无注入台账；未见生产调用 | 先以只读公共入口给子任务补记忆，不新增写库 | 组件未兑现为生产委派能力；即使接线，主/从信息仍不对等，bot 经验也不可见 | 抽共享 `MemoryRecallService`，主/从传同一 Scope+Budget+TurnContext；在 spawn 前显式构造并携带，缺层必须显式标注 |
| MEM-04 · P1 | `experience.rs:463-528,537-589` | draft/active、confidence、validated、source、session_key 全被读出，但排序只看 scope+cosine | 经验有治理元数据和管理面 | 未验证 draft 与已验证经验同权注入；用户无法从 prompt 知道证据等级 | 注入前过滤 status/deleted，排序融合 validated/confidence/时间/反馈；渲染或台账保留治理原因 |
| MEM-05 · P1 | `writeback.rs:145-192,312-380` | 冲突键=source+全文，不含 project/subject；只保留未 superseded 项 | 同 key 留历史且只让一版进上下文 | 不同值不冲突、跨项目同文却互相取代，可能同时造成旧值并存和来源丢失 | 引入 `tenant/project/subject/predicate` 稳定键与 value 版本；冲突按显式时间/验证/用户裁决，保留全部 provenance |
| MEM-06 · P1 | `chat.rs:2162-2183,2221-2273` | 多路检索 Err/panic 静默变空；对话继续 | 记忆增强不能阻塞主对话 | “没有记忆”和“读取失败”对用户及快照完全相同，降级不可见 | 统一 `RecallStatus::{hit,empty,degraded}`；错误码进台账，UI 显示降级但不让增强故障终止 turn |
| MEM-07 · P2 | `recall.rs:180-193,309-324`；`long_term.rs`；`gateway/protocol.rs:174-187,708-710` | 各层撤销能力形状不同；Project forget 恒 false，长期无删除，经验软删，写回事实硬删 | 按后端能力逐步补治理 | 用户无法从一个注入证据跳到对应撤销动作，删除后也难以做重放验证 | 统一 `MemoryLocator + forget(tombstone/hard_delete)`；隐私遗忘用硬删，普通冲突用 tombstone；增加删除后 prompt 反例 |
| MEM-08 · P2 | `chat.rs:1996-2041,2101-2112,2277-2307` | 1200 只算六路 kept，不含 preamble/handoff；快照只记 kept tokens | 限制记忆增强不淹没当前任务 | 名为总预算但不是最终块总账，交接块还可额外放大 | 用统一 ContextLedger 对最终 System 块计量；handoff/preamble 同账，保留各类配额与借用记录 |

### 记忆组结论

当前最优先不是再增加楼层，而是先建立**统一 Candidate/Scope/Provenance/RecallStatus**。否则继续提高召回率只会放大重复、冲突、不可解释和无法精确撤销的问题。

---

# 二、主智能体运行回路

## 2.1 从用户输入到终态的文字时序

```text
chat.send
  ├─ 去重/拒绝同会话并发 → 持久化用户消息 → begin_turn 能量台账
  ├─ spawn turn；安装 SESSION、turn anchor、usage、heartbeat
  │
  ├─ 路由 A：should_auto_decompose → PlanRevision + 持久化分步执行
  ├─ 路由 B：Bloom / Omni → 对应编排入口
  └─ 路由 C：RealEngine → Orchestrator::dispatch
       └─ Solo + 事件总线 → runtime → chat_stream_with_tools
            │
            │  每个模型轮：
            ├─ record_step → EnergyBudget 裁决 → AdaptiveBudget 裁决
            ├─ StepStart
            ├─ 有 checkpoint pending 批次则恢复，否则发起模型流
            ├─ 无工具调用：写 Assistant → complete checkpoint → Done → return
            ├─ 同工具同参 3 次 / 审批后重试：执行前终止
            ├─ 权限/审批 → 按返回顺序串行执行工具
            ├─ 记录工具成功为“进展” → 熔断裁决
            ├─ thinking Assistant（如有）→ Tool 结果回灌历史 → 保存轮间断点
            └─ 下一轮
  │
  ├─ 最外层完成门禁与统一 Done 收据
  └─ Ok/Err 分支：finish_turn_attempt、能量 finish_turn、task checkpoint finalize
```

入口与路由证据：`core/src/gateway/chat.rs:767-777,823-876,3545-3547,3602-3615,3927-3969`；主流式回路在 `core/src/agent/stream_loop.rs:814-936,938-1149,1158-1223,1451-1667`。计划子步骤并非都走这条流式路径，不能把一个回路的阈值外推到所有 Plan/Bloom 分支。

## 2.2 计划、工具观察与正常终止

- **普通流式回路没有显式 Plan 对象**：它只有 history、当批 tool calls、budget/checkpoint；`TaskAnalysis/subtasks` 是编排路由分析，不是带步骤验收状态的执行计划。自动拆解路径才创建并发布 PlanRevision，默认 `auto_decompose=true`、`max_steps=12`、每步 checkpoint、执行前计划审批默认关闭（`plan/runner.rs:676-708`；`persistence/config.rs:273-331`）。
- **工具结果真实回灌**：工具按模型返回顺序串行执行；事件和持久化台账保留原文，进入下一轮模型的内容经过中间截断与不可信包装；thinking 在 Tool 前回灌（`stream_loop.rs:1575-1656`）。所以 plan→act→observe 是隐式循环，不是“只调工具不看结果”。
- **正常终止**：只有模型不再返回 tool calls 才写最终 Assistant、完成 checkpoint 并发 Done。其他终态包括预算耗尽、病态重复、审批后重试、熔断、最大轮数错误、网络/provider/工具错误和用户 abort。
- **最终 Done 有外层裁决**：网关中间 Done 不直接等于最终完成，最外层按 `completion_verdict` 发 succeeded/partial 并写回合尝试与 checkpoint（`gateway/chat.rs:878-943`）。

## 2.3 阈值与裁决优先级

| 控制项 | 当前默认/阈值 | 裁决点与超限动作 |
|---|---|---|
| 任务工具轮数 | Simple/Standard/Complex/Deep = **12/24/40/64**；工具数 ≥40 再加 8，硬顶 64（`budget_policy.rs:77-81,195-265`） | 作为 `max_rounds` 进入主工具回路；耗尽返回“未能收敛”错误 |
| Adaptive 步数/工具数 | Chat **20/40**、Coding **80/160**、LongRun **200/400**（`turn_budget.rs:62-69,170-190`） | 每轮开头判；有进展可扩容，否则停止 |
| Adaptive token/弹性 | 有效上下文窗口 **60%**；软上限 **80%**；最多扩容 **2 次至基线 3 倍**；显式绝对 env 覆盖会关闭扩容 | 硬顶内部顺序为 steps→tool_calls→tokens（`turn_budget.rs:474-545,613-645`） |
| 停滞/空转 | 无进展 **300 秒**；空转 **3 轮**；Adaptive 绝对时长 `max_secs=0` 默认关闭 | 每轮开头先 idle rounds，再 no-progress，再 wall-clock，再硬顶/软顶 |
| Energy | 工具 **800 EU**、步 **3000 EU**、墙钟 **40 EU/秒**、缓存 token 权重 **0.1**；无进展能量止损为基线 EU **20%**（`energy_budget.rs:150-195,597-650`） | **先于 Adaptive**；任一能量维度到顶，符合进展条件才扩容，否则停止 |
| Energy 墙钟与降级 | Chat/Coding/LongRun 安全顶 **1800/7200/14400 秒**；剩余 >50% Full、20–50% Lean、≤20% Minimal，对应切片 100%/70%/45%（`energy_budget.rs:119-147,228-260`） | 即使 Adaptive 绝对时长关闭仍有安全顶；降低 prompt 切片与后台配额 |
| 病态重复 | 同一工具+完全相同参数连续 **3 次** | 在执行该批工具前终止；旧“3 次提醒/5 次中止”对同类轨迹被先前守卫遮蔽（`stream_loop.rs:1158-1246`） |
| 审批后重试 | 拒绝/超时后的同签名在下一次出现即终止 | 执行前 `approval_retry` 停止 |
| 熔断 | 连续 **5 次**错误/超时；或 60 秒窗口至少 **8** 样本且错误率严格 **>15%**（`tool_cycle.rs:201-224,348-400`） | 工具批执行后暂停并写回滚点，返回 `circuit_tripped` |
| provider 读超时 | Simple/Standard/Complex/Deep = **120/240/360/480 秒**；默认 Standard 即 **240 秒**（`budget_policy.rs:195-212`；`model/llm.rs:190-209`） | 连续无字节判超时；不是整轮 wall-clock |
| 网络恢复 | 最多 **8 次**、总等待 **120 秒**；退避基数 250ms、上限 8 秒；仅 NETWORK/TIMEOUT/SERVER/RATE_LIMITED（`network_recovery.rs:18-26,57-121`） | 预算耗尽后转人工继续；鉴权/请求体/内容/额度错误不等待 |
| 工具超时 | 普通默认 **30 秒**；专用工具 **180–900 秒**；常见长 shell 命令 900 秒；显式 `timeout_sec` 加 30 秒收尾，封顶 **1800 秒**（`tool_cycle.rs:113-198`） | 单工具超时形成 ToolResult::Timeout；审批等待不计入工具执行超时 |

**优先级关键结论**：Energy → Adaptive → 模型/恢复批次 → 重复/审批守卫 → 工具执行 → 熔断 → 结果回灌，是单轮内的真实顺序。除 `chat.abort`、单工具/provider 自身超时和协作取消外，这些预算都只在**轮边界**评估，不能打断正在进行的模型流或当前工具批；当前批可以越过剩余额度。主流式路径消费了 `BudgetPolicy.tool_rounds`，但没有把其 `step_timeout/run_timeout` 当作整回路 watchdog（`orchestration/mod.rs:2513-2528`）。

## 2.4 checkpoint、中断与人类接管

- checkpoint 在模型请求前、工具执行前后和批次回灌后保存；恢复可跳过模型请求，从 pending 调用继续。非幂等外写只有账本明确 completed 才复用，started/unknown/无记录会转成 `TOOL_OUTCOME_UNKNOWN`，不静默重放（`stream_loop.rs:938-989,1357-1462,1658-1662`）。
- fence CAS 只保证旧 writer 不能覆盖新数据库状态。运行中遇到 `StaleFence` 后仅 `lost=true` 并停写；主循环不检查 lost，旧执行体仍可继续模型、工具和最终输出（`stream_loop.rs:495-550`）。初始 Claim::Stale 会在入口拒绝，但运行中失去所有权没有同等终止。
- `chat.abort` 直接 abort 主任务，并按会话取消编排成员、发布 aborted 和 idle（`gateway/chat.rs:1277-1326`）。但它不经过正常 Ok/Err 分支中的 `finish_turn_attempt`、`energy_budget::finish_turn` 和 task checkpoint finalize，状态一致性缺少统一收口。
- 生产 `pause/resume/interrupt` 方法标了 `#[cfg(test)]`，不能当生产接管 API（`runtime.rs:1782-1817`）。已有 checkpoint/retry 是恢复手段，不等于原地 pause/resume。
- steer 网关在 dispatch 前 drain 一次，运行后才到的插话只能回合末追加；并未在每个模型轮边界从网关队列重新 drain（`tui/workbench/mod.rs:342-351`；`gateway/chat.rs:3616-3633,3824-3839,3957-3990`）。
- `TurnRecovery/observe_turn` 的 panic 收尾实现存在，但生产调用检索只命中 `core/tests/chat_turn_panic.rs`；不能据此宣称 chat spawn 已有统一 panic 收口。心跳 RAII 和后台蜂群 watcher 只覆盖各自局部。

## 2.5 ensemble 与 decision_guard 的真实位置

- `ModeKind::Ensemble` 映射 MultiCandidate→至少 ExpertTeam，并不直接调用 `model::ensemble`（`gateway/mode_route.rs:64-95`）。
- `BloomOrchestrator` 在 Bloom 无工具或工具失败后的文本路径真实可达；但每次 `run_bloom_text` 都新建精确/语义缓存，单次 run 内又只有一次 get→put，所以跨回合决策复用不可达（`orchestration/mod.rs:2671-2724`；`model/ensemble.rs:241-295`）。
- `decision_guard::verify_guard` 文件头明确“NOT wired into any runtime path yet”，全仓未见生产 hook（`harness/decision_guard.rs:1-27`）。它是纯契约，不是当前生产裁决层。

## 2.6 主回路缺陷分级与五件套

| 编号/级别 | 代码位置 | 实际行为 | 设计意图 | 缺陷 | 改造方向 |
|---|---|---|---|---|---|
| LOOP-01 · P0 | `orchestration/mod.rs:2513-2553` | Bloom 对任何工具回路 Err 都 `run_bloom_text`，包括 budget_exhausted/circuit_tripped | 工具不可用时保留文本回答能力 | 预算/熔断终止被降级链覆盖，继续消耗模型并改变既定终态 | 先分类透传预算、熔断、取消、审批终态；只有明确可恢复基础设施故障允许文本降级 |
| LOOP-02 · P0 | `agent/stream_loop.rs:495-550,863-876` | 运行中 stale 只停写库，调用方不停止执行 | fence 防止旧 writer 覆盖新状态 | 旧执行体仍拥有模型/工具/外写能力，接管后状态与副作用不一致 | stale 后立即停止下一次派发并返回 `turn_checkpoint_stale`；Done 和外写前也校验执行所有权 |
| LOOP-03 · P0 | `gateway/chat.rs:878-1038,1277-1326`；`gateway/chat_turn_recovery.rs:151-168` | abort 绕过正常台账收口；TurnRecovery 未接生产 spawn | 停止应立即可见，panic 应统一清理 | UI 已停但 turn attempt/energy/checkpoint 可滞留，panic 也缺统一终态 | 所有退出经单一 `finalize_turn(reason)`；生产 spawn 接 observe_turn，abort/panic/Err/Ok 共用 |
| LOOP-04 · P1 | `agent/stream_loop.rs:884-935`；`agent/turn_budget.rs:753-800` | Energy 返回 `{"kind":"budget.energy.stop"}` 字符串错误；解析器期待 `budget.{kind,limit,used}` | 统一预算错误可展示 | Energy 停止显示成默认 0/0，且不走同一 BudgetExhausted 事件 | 复用 BudgetBreach::to_json 与统一事件出口，保留 energy 维度与真实用量 |
| LOOP-05 · P1 | `agent/stream_loop.rs:884-936`；`orchestration/mod.rs:2513-2528` | 预算只在轮边界检查，run_timeout/step_timeout 未作主流式 watchdog | 协作式长任务避免误杀 | 单批可越过 token/工具/时间上限，不能宣称硬实时防护 | 明确协作式语义；需要硬顶时引入可取消 deadline、批内额度预检与剩余量传递 |
| LOOP-06 · P1 | `tui/workbench/mod.rs:342-351`；`gateway/chat.rs:3957-3990`；`agent/runtime.rs:1782-1817` | steer 仅 dispatch 前 drain；生产 pause/resume/interrupt 是 test-only | 插话在工具间隙影响后续生成，支持接管 | 运行中补充不能进入后续模型轮，生产也没有暂停接管 API | 每轮模型请求前 drain steer；定义生产 pause/cancel/takeover 状态机与 fence 语义 |
| LOOP-07 · P2 | `agent/stream_loop.rs:47-62,1158-1246` | 新 3 次硬停遮蔽旧 3 次提醒/5 次硬停；同参熔断注释仍提 doom-loop 两档 | 保留多层失控防护 | 双轨常量与事件语义让阈值和归因难解释 | 选择唯一重复调用策略，保留非连续重复提示另立判据，更新熔断注释与事件 |
| LOOP-08 · P2 | `orchestration/mod.rs:2671-2724`；`harness/decision_guard.rs:25-27` | ensemble 缓存每轮新建；decision_guard 未接线 | 决策复用需有缓存与安全复核 | 跨回合复用不可达；不能把纯 guard 契约写成生产保护 | 缓存改为会话/进程有界实例；guard 在意图与参数 receipt 完整后再独立灰度接线 |

### 主回路结论

已有控制件不少，真正问题是**终态所有权不统一**：预算、熔断、abort、stale fence、panic 和 Bloom 降级各自决定一部分，缺少一个能同时约束“继续执行、停止外写、发布终态、落账”的裁决点。应先修这个，再讨论更复杂的多策略。

---

# 三、从属智能体、团队协同与远程共同项目

## 3.1 真实生产时序

```text
team.run / orchestrate.run(team|expert) / CLI
  │
  ├─ Orchestrator 选择 Team::run 或 Team::run_p2p
  │    ├─ run：全成员一次 spawn，等待全部
  │    └─ run_p2p：按 deps 分波；整波结束才广播与唤醒下一波
  │
  ├─ SubAgentManager::spawn_with_spec(task, context, role_prompt, intent, complexity)
  │    ├─ 新 System/User 消息，不复制父会话完整 history
  │    ├─ 默认并发 5，团队闸门可提高但受 env 上限约束，硬上限 64
  │    ├─ 传递 SESSION / meter session / TURN_EFFORT / CancelSignal
  │    └─ 每成员：默认模型工具回路 → 串行工具 → 状态与文本结果
  │
  ├─ 普通团队：成员文本拼接 → lead 模型综合/消歧 → finish_dispatch
  └─ gateway：同步或后台台账/事件终态

formation.run（另一套真实路径，不是简单别名）
  ├─ 编译静态 TeamPlan（角色、依赖、领地、read_only、memory_scope、budget_bp）
  ├─ 可选执行前辩论（双开关）→ DAG 调度 → 节点证据/独立复核 → 终态结算
  └─ 节点输出拼接；没有与普通团队相同的 lead 综合语义
```

证据：`core/src/agent/team.rs:23-38,289-491`；`core/src/agent/subagent.rs:404-435,493-648,720-897,1306-1498`；`core/src/gateway/team.rs:644-745,761-1007`；`core/src/team/bridge.rs:667-701`。普通团队与 formation 的失败、取消、成本和结果裁决不能混为一谈。

## 3.2 能力矩阵：真实实现、包装与不存在项

| 名称 | 当前真实实现 | 不应误称 |
|---|---|---|
| 子代理 | 真实 Tokio 任务、独立消息历史、模型与工具回路、信号量、单成员超时/状态/取消信号 | 不是轻量函数调用；也不是自动继承父记忆的克隆体 |
| 专家 | `TeamMember {role, system_prompt, task, intent, complexity, deps}`，最终仍走同一 `spawn_with_spec` | 不是独立专家运行时；角色规格不等于已验证专家能力 |
| 普通团队 | `Team::run` 并行扇出，`run_p2p` 依赖分波与中心 Mailbox，成员结果由 lead 综合 | Mailbox 广播不等于任意成员运行中自由 P2P；整波屏障不等于完成即调度 |
| 蜂群 | 复用团队/子代理执行，另有后台 long_running 台账与终态事件；编队可生成静态 swarm 节点 | 不存在运行时自组织、动态增删、自主选邻居的蜂群拓扑 |
| formation 编队 | 真实 `TeamPlan + DagScheduler/TeamRunner + evidence/review/settlement`，RPC 直接可达 | 与普通 Team 不是同一治理语义，不能拿编队证据替普通团队兜底 |
| 辩论 | `maybe_decide` 在双开关启用时做执行前角色/宽度裁决，可回退；证据强度而非人数（`team/debate.rs:605-675`） | 不是执行后多份技术结论的统一冲突裁决器 |
| 动态拓扑 | 启动前给定 members/deps/TeamPlan；`run_p2p` 只缩减 remaining，formation 按计划调度 | **不存在**运行中自主增删节点、改写依赖、版本化拓扑迁移 |
| 多人云项目 | 有本地 RBAC、presence、CRDT、事件回放、冲突检测等原语；生产 RPC 是 SSH list/add/remove/probe/exec | **不存在生产 Relay、跨进程共享会话、在线权限强制、云项目同步与多人协同编辑闭环** |

## 3.3 委派包、共享状态和成本

- **任务与上下文**：子代理收到新 System/User 与工具目录，父会话 history 不自动复制；普通团队主要传原始 goal/context。`RoleContext` 未见生产调用，formation 的 `memory_scope/knowledge_scopes` 在编译与测试中断言存在，但未进入子代理消息构造（`team/formation.rs:271-297,428-442,741-756`）。因此当前记忆委派主要是**显式文本传递**，不是统一八层注入。
- **文件与工具**：普通 Team 共享 Orchestrator 工作区与工具面，本调用链未见 `WorktreeManager`；formation 有 read_only、工具域和领地锁，但锁只比较相同字符串（`team/dag.rs:811-835`）。已有 worktree 合并能力不能自动证明普通团队隔离。
- **预算与模型**：任务文本经 `budget_policy` 决定工具轮数和超时；默认并发 5、硬上限 64（`budget_policy.rs:77-119`）。SESSION、meter 和 effort 有显式传递。带工具专家却调 `chat_with_tools` 默认客户端，只有无工具路径 `chat_for` 使用角色 intent/complexity；`SubAgentConfig.model` 仅被复制，未进入请求选择（`subagent.rs:511-515,695-699,1353-1358,1393-1405`；`model/router.rs:612-676`）。
- **结果与冲突**：普通路径把 `[role] result` 拼给 lead 模型综合；没有结构化 claim/evidence 冲突集。执行前辩论不解决执行后事实分歧。lead 可以弱化或掩盖成员错误文本。
- **成本**：usage 底座支持 run/member/call/step 归因（`usage/mod.rs:54-85,162-186`），但普通 `finish_dispatch` 把 `llm_call_count/total_elapsed_ms` 置 0（`orchestration/mod.rs:3271-3307`），formation 结算传 `CostMetrics::default()`（`team/bridge.rs:667-675`）。抽象 budget units 不能当真实 token/金额。
- **thinking 修复边界**：普通子代理已在 Tool 前插入承载 thinking 的 Assistant（`subagent.rs:1444-1458,1482-1495`），但多策略回路仍直接连续 push Tool（`multi_strategy.rs:320-394`）。所以“子代理路径有修复代码”成立，“所有多轮工具路径 400 已消除”不成立；本次未做真实供应商复测。

## 3.4 协调组缺陷分级与五件套

| 编号/级别 | 代码位置 | 实际行为 | 设计意图 | 缺陷 | 改造方向 |
|---|---|---|---|---|---|
| ORCH-01 · P0 | `agent/team.rs:395-480` | 不论结果为成功、失败、超时、spawn 失败，都广播并 `done.insert(i)` | 依赖完成后唤醒下游 | 失败被当成依赖成功，下游把错误文本当前置成果继续执行 | 依赖状态改三态；非成功前置默认 blocked，只有显式 `allow_failed_deps` 才可降级继续 |
| ORCH-02 · P0 | `gateway/team.rs:694-743,858-879`；`agent/subagent.rs:1007-1051` | 外层 timeout 只结束等待 future；cancel/cancel_all 只改状态，未保存 JoinHandle | 用看门狗防整轮挂死 | 已 spawn 成员可继续模型/工具与外写；管理器状态“取消”不等于执行停止 | run 级 CancelToken + JoinHandle/ supervise；timeout/Drop/panic 统一 cancel 并等待成员终态 |
| ORCH-03 · P0 | `gateway/team.rs:709-727`；`orchestration/mod.rs:3271-3307` | `Ok(out)` 固定 `ok:true`，不检查 `completion_verdict.allowed`；完成门禁只给正文附警告 | Solo 门禁可见但不硬阻断 | RPC 成功被误解为验收通过，执行完成与质量终态混为一谈 | 分离 `execution_status` 与 `verification_status`；blocked 时不得发 `run_completed` 或 `ok:true` 的完成语义 |
| ORCH-04 · P0（并行写） | `agent/team.rs:289-375`；`agent/subagent.rs:720-897`；`agent/worktree.rs:495-703` | 普通团队并行共享工作区，未接既有 worktree 合并 | 保持普通执行灵活 | 同文件写可互相覆盖，lead 文本综合无法恢复一致性 | 写成员默认独立 worktree，主控显式合并；至少先按规范化路径领地互斥并记录写冲突 |
| ORCH-05 · P1 | `role_context.rs:119-225`；`team/formation.rs:428-442`；`agent/subagent.rs:1306-1498` | 记忆组件未接生产；formation scope 是计划元数据；父 history 不继承 | 自包含任务包避免隐式串扰 | 委派者缺主对话记忆，结果差异无法解释；“memory=true”不等于有记忆 | 统一 `DelegationContext`，spawn 前按 Scope 召回并记录 locator；不复制无关父历史 |
| ORCH-06 · P1 | `agent/subagent.rs:511-515,695-699,1353-1405`；`model/router.rs:612-676,741-745` | 带工具路径走默认客户端；角色 intent/complexity 与 config.model 未完整生效 | 角色可按任务复杂度路由 | 多专家实际挤同一模型，配置表面与真实请求不一致 | 工具路径改 `chat_with_tools_route`；记录实际 provider/model，做不同角色请求体契约测试 |
| ORCH-07 · P1 | `orchestration/mod.rs:3032-3071,3271-3307`；`team/debate.rs:605-675` | 普通团队由 lead 文本消歧，辩论只管执行前编队冲突 | 兼顾可读综合与确定性计划裁决 | 执行后冲突无机器可审计裁决，失败可被综合措辞掩盖 | `MemberResult` 携带 claim/evidence/status；先机器过滤与证据裁决，lead 仅解释 |
| ORCH-08 · P1 | `orchestration/mod.rs:3298-3307`；`team/bridge.rs:667-675`；`usage/mod.rs:54-85` | 有真实 usage 归因底座，但编排汇总和编队结算写零/default | 同时提供调度权重与 FinOps | 成本归属断在汇总层，预算 units 易冒充真实成本 | 从 usage 派生 run/member/lead/debate 成本；units 仅标调度权重 |
| ORCH-09 · P1 | `team/dag.rs:811-835` | 写领地只做字符串相等互斥 | 同领地写串行 | `src` 与 `src/a` 可并行冲突；未提取路径统一 "." 又过度串行 | canonicalize 后按祖先/后代重叠检测；无路径写任务显式声明独占或只读 |
| ORCH-10 · P1 | `agent/multi_strategy.rs:320-394`；`agent/subagent.rs:1444-1495` | 子代理有 thinking 回传修复，多策略仍缺 Assistant thinking 轮 | 满足 DeepSeek 多轮 reasoning 契约 | 同类 400 风险仍在另一生产工具回路 | 抽唯一历史追加函数，所有回路共用；做两轮工具请求与真实供应商冒烟 |

## 3.5 远程/云端同一项目：不存在的生产闭环

本地代码确实有 `CollabAuth` 的 owner/maintainer/observer 权限判断（`collab/auth.rs:10-155`）、Yrs awareness 与 CRDT 编解码（`collab/presence.rs:14-81`、`collab/crdt.rs:11-72`）、2000 条事件缓冲（`collab/session.rs:11-83`）。但文件头自己注明网络/UI 留给后续；`CollabGateway::connect` 仅把布尔值置 true（`collab/gateway.rs:24-61`）。生产协议只列 SSH 方法（`gateway/protocol.rs:309-314,531-535`），实现是本地台账与真实 `ssh` 子进程（`gateway/collab.rs:100-327`）。

**结论：SSH 远程运维存在；多人实时共享会话、云端项目同步、在线 presence、远端 RBAC 强制、CRDT 网络传输、文件冲突协同处理均不存在生产闭环。** 依据不是“功能看起来不成熟”，而是没有网络 Relay、没有生产 RPC、没有权限强制点，且相关类型调用检索只命中自身/测试。

## 3.6 主智能体 + N 专家并行的瓶颈判定

代码已经能并行 spawn N 个规格，默认同时执行 5 个，其余排队；团队可受 `MARGUERITE_TEAM_MAX_CONCURRENT` 提升，但硬顶 64（`subagent.rs:404-435`）。普通 P2P 有整波屏障，成员内部工具串行，最终 lead 综合也是串行；共享工作区与默认模型进一步限制安全并发。

因此当前瓶颈是**执行编排与状态共享先于协议表达能力**：协议能描述 N 个角色和依赖，但失败传播、取消所有权、写隔离、记忆上下文与成本账本尚未统一。具体首要性能瓶颈（队列、provider 限流、工具或 lead）没有本次运行指标，不能凭空排序；应先采集 `queue_wait/active/model_latency/tool_latency/merge_latency`，再决定是否提高并发。

---

# 四、缺陷分级口径与按依赖排序的改造路线

## 4.1 分级口径

- **P0**：代码路径可导致继续外写、失败被当成功、预算/取消失效或并行覆盖；需要优先阻断错误语义。P0 是静态代码确证的风险路径，不表示本次已造成真实用户数据事故。
- **P1**：主要生产契约、上下文、可见性、成本或可解释性断裂；应在扩大使用面前修复。
- **P2**：双轨、过期注释、不可达优化或一致性问题；不优先于正确性根修。
- **不存在**：检索不到生产实现/调用点，单独写成能力缺口，不用推测补全，也不与 P0 缺陷混算。

## 4.2 改造路线

| 顺序/主题 | 依赖与改哪一层 | 动哪些文件 | 主要风险 | 可验证方式 |
|---|---|---|---|---|
| R0 · 统一终态协议 | **协议层先行**。定义 `execution_status`、`verification_status`、`stop_reason`；预算/熔断/取消/审批/失败不得被文本降级吞掉。覆盖 LOOP-01/03/04、ORCH-03 | `orchestration/mod.rs`、`agent/stream_loop.rs`、`agent/turn_budget.rs`、`agent/energy_budget.rs`、`gateway/chat.rs`、`gateway/team.rs` | 改 RPC/事件形状可能破坏前端；需兼容新增字段而非复用 ok 布尔猜测 | 同一 budget/circuit/cancel 故障在 Solo/Bloom/team 下均不得继续推理；`ok`、Done、turn_attempt、checkpoint 终态一致；Energy 用量不为 0/0 |
| R1 · 执行所有权与统一收尾 | 依赖 R0。让 fence、abort、panic、外层 timeout 都能撤销执行，而不只改显示状态。覆盖 LOOP-02/03、ORCH-02 | `agent/turn_checkpoint.rs`、`agent/stream_loop.rs`、`gateway/chat_turn_recovery.rs`、`gateway/chat.rs`、`gateway/team.rs`、`agent/subagent.rs`、`orchestration/cancel.rs` | 旧执行已产生的副作用无法撤销；不能假装事务回滚，必须标 unknown | stale 后下一次模型/工具/外写为零；abort/panic 都恰好 finalize 一次；团队 timeout 后成员无活动、无新 token/文件；非幂等恢复不重放 |
| R2 · 团队依赖与验收语义 | 依赖 R0/R1，避免失败继续扩散。普通 Team 对齐三态依赖与完成门禁。覆盖 ORCH-01/03 | `agent/team.rs`、`orchestration/mod.rs`、`gateway/team.rs`、相关 team e2e | 既有允许失败继续的工作流可能改变；如保留须显式 opt-in | 前置 failed/cancelled 默认 blocked，无关分支仍可完成；`allow_failed_deps` 才降级；完成门禁 blocked 时 RPC/事件不得报完成 |
| R3 · 并行写隔离 | 依赖 R1/R2，确保能停止并正确收集写成员。覆盖 ORCH-04/09 | `agent/team.rs`、`team/dag.rs`、`team/isolation.rs`、`agent/worktree.rs`、`harness/subagent.rs` | worktree 合并冲突、删除语义、用户未提交改动；禁止自动覆盖 | 两成员写同文件不会互相覆盖；`src` 与 `src/a` 互斥；冲突保留双方证据，删除不自动回流；普通与 formation 都有反例 |
| R4 · 统一记忆候选与台账 | 与 R0 可并行，但在 R7 委派前必须完成。定义 `Scope + MemoryCandidate + Provenance + RecallStatus + ContextLedger`。覆盖 MEM-01/06/08 | `memory/layers.rs`、`memory/federated.rs` 或新的共享召回服务、`gateway/chat.rs`、`gateway/methods.rs`、`agent/role_context.rs` | 不能强行把异构后端分数当同一单位；台账不得泄露正文/密钥 | 每个 candidate 记录 scope、backend locator、原始分数/证据、注入位置与 trimmed/degraded；两并发会话快照不互盖；最终块 token 对账 |
| R5 · 单轮一次召回与去重 | 依赖 R4 的统一 Candidate。覆盖 MEM-02 | `gateway/chat.rs`、`memory/cross_project.rs`、`model/prompt_contract.rs` | 去掉重复切片会改变 prompt bytes； synapse 去重不能削弱正常跨轮学习 | M2 on/off 同一查询只检索/强化一次；同一内容只注入一次；prefix diff 可解释；重复条目仍保留各来源 provenance |
| R6 · 冲突、治理与遗忘 | 依赖 R4 的 locator/scope。覆盖 MEM-04/05/07 | `memory/writeback.rs`、`memory/experience.rs`、`memory/recall.rs`、`memory/long_term.rs`、`memory/tiered*.rs`、`gateway/memory.rs`、`gateway/assistant.rs` | 旧数据迁移、语义 key 误判、隐私硬删与审计 tombstone 的区别 | 旧/新值只进一版；跨项目同文不互杀；draft 不冒充实证；删除后所有层 prompt 均不复活；坏迁移可回滚 |
| R7 · 统一委派上下文与模型路由 | 依赖 R4/R5，写成员还需 R3。把记忆、交接、预算、角色模型按值传入。覆盖 MEM-03、ORCH-05/06/10 | `agent/role_context.rs`、`agent/subagent.rs`、`agent/multi_strategy.rs`、`team/real_executor.rs`、`team/formation.rs`、`model/router.rs` | 上下文放大、跨 scope 泄漏、不同 provider 工具协议差异 | 主/从同一 scope 注入可重放；bot 经验可见而他 bot 不可见；不同角色实际请求不同模型；两轮 thinking 工具请求不再 400 |
| R8 · 结构化结果与真实成本 | 依赖 R1/R2/R7。覆盖 ORCH-07/08 | `agent/team.rs`、`team/bridge.rs`、`team/real_executor.rs`、`orchestration/mod.rs`、`usage/mod.rs` | 模型自报证据不能冒充外部证据；历史 usage 可能缺归因 | MemberResult 的 status/claim/evidence/artifacts 可独立复核；lead 不能改机器裁决；usage 合计=run=members+lead+debate；units 不进成本宣称 |
| R9 · 完成即调度与性能测量 | 依赖 R1–R3/R8，先有安全语义再提并发。覆盖 LOOP-07/08 与普通团队波次瓶颈 | `agent/team.rs`、`team/dag.rs`、`agent/subagent.rs`、`orchestration/mod.rs`、`model/ensemble.rs`、`agent/bloom_cache.rs` | provider 限流、缓存错误复用、慢成员尾延迟；动态拓扑不是默认需求 | 记录 queue/active/model/tool/merge 指标；依赖就绪即唤醒；同任务 N 专家吞吐/完成率/成本对照；缓存跨轮命中必须过身份与意图守卫 |
| R10 · 远程多人协作独立里程碑 | 依赖 R0–R3/R8；不是修几个本地原语就能完成 | `collab/*`、`gateway/collab.rs`、`gateway/protocol.rs`、新增明确 Relay 边界与 Web 会话入口 | 公网暴露、账号鉴权、越权写、重放、CRDT 与文件系统语义不一致；默认仍只回环 | 两个真实进程跨机加入同一项目；observer 写拒绝；断线按 seq 回放；presence/CRDT 收敛；文件冲突不覆盖；权限强制点在服务端而非仅 UI |

### 明确不应先做的事

1. 不先增加第 9、10 层记忆；先让现有八层可解释、可撤销。
2. 不先把并发从 5 提到 N；先解决失败传播、取消和共享写，再依据指标调节。
3. 不先做“自组织蜂群”宣传；当前静态 DAG 尚有多套语义，先统一执行契约。
4. 不先把 SSH exec 包装成多人云协作；Relay、鉴权、回放、同步与冲突闭环缺一不可。
5. 不在 `decision_guard` 未接生产、ensemble 缓存生命周期未修前宣称安全决策复用。

# 五、交付验证与未覆盖边界

## 5.1 本次实际执行

- 直接读取并交叉核对用户指定文件及其生产调用点；三组子研究结果中的 P0/P1 关键结论又由主会话回读源码复验。
- 已生成并回读 `docs/audit/2026-11-07-agent-orchestration-and-memory.md`，包含三条文字时序图、八层证据表、三组五件套缺陷表和 R0–R10 路线。
- `python scripts/check-doc-size.py`：退出码 0，`RESULT DOC_SIZE_GATE_OK`（该脚本检查 agents 分册与路径替换，不是对本报告全部事实的自动证明）。
- `git diff --check -- docs/audit/2026-11-07-agent-orchestration-and-memory.md`：退出码 0。
- `C:\Program Files\Git\bin\bash.exe scripts/assert-deliverables.sh docs/audit/2026-11-07-agent-orchestration-and-memory.md`：退出码 0；系统 PATH 中没有 bash，改用本机 Git Bash 绝对路径执行，未跳过落盘验证。
- `python scripts/check-doc-links.py`：退出码 0，最终复核为 `[PASS] 1407 relative links across 353 first-party docs all resolve`。
- `python scripts/check-capability-claims.py`：退出码 0；掩码、台账算术、机制宣称、F9/P11 自测及生产符号对账均 PASS。

## 5.2 没有执行、不能据此声称的事项

- 审计阶段未修改产品代码；随后 R0/R1 指定五项实施已落盘，见第六节。未 commit，未运行 `scripts/verify.sh --clean --all`；因此本报告**不声明全仓全绿或产品修复全部完成**。
- 未重新运行既有八层测量、team 全量测试或真实 provider/DeepSeek 多轮工具请求；thinking 修复状态仅按当前代码和已存在测试代码判断。
- 未做进程崩溃、并发接管、团队并行写、真实 SSH/多机协作实验；这些正是路线中必须补的反例，而非本次已验证项。
- 未测量主+N专家的吞吐、限流和首要性能瓶颈；报告只判定架构瓶颈所在层，不编造性能数字。

> 最终判定：当前系统具备可复用的记忆检索、主回路控制和多智能体执行底座，但还不是统一的“可解释记忆 + 可控主控 + 安全多专家 + 多人云协作”闭环。按 R0–R10 先修所有权和契约，比在现有三套语义上继续堆能力更能降低返工与假完成风险。

# 六、R0/R1 指定五项实施记录（2026-11-08）

> 本节只记录用户指定的五条，不把它们外推成 R0–R10 全部完成。当前树含多会话未提交改动；行号指本次回读的工作树。`plan/runner.rs` 与 `gateway/methods.rs` 未触碰。

| 条目/层 | 已落盘实现 | 主要行号 | 用例与当前自证 |
|---|---|---|---|
| 门禁真值 · 终态 | `allowed` 决定 `ok`；blocked 返回 `COMPLETION_GATE_BLOCKED` 与 `verificationStatus=blocked`；后台 blocked 不再 complete | `core/src/gateway/team.rs:721-753,921-999` | `gateway::team::terminal_tests::blocked_completion_verdict_is_not_returned_as_ok`：`GATE_TEST_EXIT=0`，1 passed / 0 failed（真实 team.run + CompletionGate） |
| 失败依赖 · 失败传播 | `done` 与 `succeeded` 分离；只有成功成员唤醒下游，失败沿依赖链转为“依赖失败、未执行” | `core/src/agent/team.rs:389-499` | `agent::team::tests::failed_dependency_blocks_downstream_execution`；结果待本次运行确认 |
| 外层超时 · 取消传播 | 无前端总线也注册取消；同步/后台超时都 `cancel_session` 并有界等待成员终态 | `core/src/gateway/team.rs:690-720,872-918`；`core/src/orchestration/mod.rs:770-773` | `gateway::team::terminal_tests::team_run_timeout_cancels_registered_members_and_closes_execution`；结果待本次运行确认 |
| stale fence · 执行所有权 | `save/complete` 返回 `Result`，stale 后以 `?` 终止旧回路；不进入下一模型轮或正常 Done | `core/src/agent/stream_loop.rs:495-544,1004-1005,1161-1162,1401-1402,1476-1477,1676-1677` | `agent::stream_loop::tests::stale_checkpoint_fence_stops_old_execution_before_next_model_round`；结果待本次运行确认 |
| abort/panic · 终态与资源 | 统一 `close_resources` 处理两类 checkpoint、turn attempt、能量与运行态；真实 `chat.send` 接 `observe_turn`，abort 复用同一收尾；不覆盖既有成功终态 | `core/src/gateway/chat_turn_recovery.rs:92-223`；`core/src/gateway/chat.rs:860-1119,1340-1440` | `core/tests/chat_turn_panic.rs::cancelled_turn_uses_the_same_resource_finalization_as_panic`；结果待本次运行确认 |

## 6.1 编译解阻记录

`core/src/model/capability_contract.rs` 由他人维护。授权解阻时回读发现三处已改为 `as_object_mut()`，本次没有对该文件新增修改：当前 `135-137`（thinking）、`142-144`（thinking_budget）、`176-178`（temperature）。若对方后续重写可能覆盖。本次没有修改 `core/src/model/` 或 `core/src/kb/store.rs`。

## 6.2 验证状态与 R2+ 边界

- 中断前 `cargo check -p marguerite-core --lib` 曾通过；恢复后再次检查通过，仅有既存 `core/src/gateway/elevated.rs:81` 警告。
- 五项测试已写入，但恢复后的逐项结果以本节后续更新为准；当前不预写“通过”。
- R0 尚未整体收口：Bloom 终止原因降级、Energy 错误协议、`run_completed` 事件真值仍属剩余项。
- R2：统一其余编排面的执行/验收终态及显式失败依赖策略。
- R3：并行写隔离与路径重叠锁未开始。
- R4–R10：统一记忆台账、委派上下文、结果/成本、调度性能和远程协作未开始。

## 6.3 第 4/6 段五项红绿补跑计划

| 顺序 | 当前证据 | 先前阻塞与现状 | 解除后的补跑动作 |
|---|---|---|---|
| ① 门禁真值（第 6 段） | **已绿**：`GATE_TEST_EXIT=0`，1 passed | 曾缺 `gateway::capability_refs`、KB 字段和 MCP 方法；当前测试目标已可编译运行 | 已执行真实 `team_run_with`，后续随团队测试簇回归即可 |
| ② 失败依赖（第 4 段） | 仅 lib 编译；未形成有效红/绿 | 同上，当前无已知独立阻塞 | 先跑 `agent::team::tests::failed_dependency_blocks_downstream_execution`，再跑既有 P2P 环/无依赖/同角色测试 |
| ④ stale fence（第 4 段） | 仅 lib 编译；未形成有效红/绿 | 同上；`stream_loop.rs` 并行工具热区未改 | 跑 `stale_checkpoint_fence_stops_old_execution_before_next_model_round`，再跑 checkpoint 恢复、非幂等外写和既有流式回路测试 |
| ⑤ abort/panic（第 4+6 段） | 仅 lib 编译；未形成有效红/绿 | 同上；生产 `observe_turn` 接线与 integration 用例都在盘上 | 跑 `chat_turn_panic::cancelled_turn_uses_the_same_resource_finalization_as_panic`，再跑该文件 panic/正常/业务错误/监督 abort 全部用例 |
| ③ 团队超时（第 4 段） | 仅 lib 编译；未形成有效红/绿 | 同上；用例含 30 秒看门狗与最多 5 秒取消收口，放最后避免拖慢快反馈 | 跑 `team_run_timeout_cancels_registered_members_and_closes_execution`，同时断言取消信号与挂起 provider 连接关闭，再跑 gateway/team 相关测试 |

补跑纪律：之前多次失败发生在**测试目标编译期**，不能记成红态；恢复后若用例直接绿，只能证明当前实现行为，不伪造“修复前已红”的历史证据。需要旧行为对照时，在不影响当前工作树的隔离副本中运行同一用例，不在热文件上反向修改来制造红。

# 七、统一七段执行链证据表（2026-11-08）

> 状态口径：**已有可用**=生产路径真实可达；**半程**=有真实实现但契约、覆盖或一致性不完整；**空壳**=只有结构未接生产；**未建**=没有实现证据。模型自行返回 `tool_calls` 不被算作独立调度器。本表先审计，第二阶段实现尚未开始。

| 段/状态 | 入口条件 | 真实产物 | 失败语义 | 可观测事件 | 代码证据 |
|---|---|---|---|---|---|
| 1 理解 · **已有可用（规则级）** | `chat.send` 收到消息；TaskKind 分类与 Orchestrator::analyze 分别判定思考档和编排意图 | ThinkingProfile、TaskAnalysis/subtasks、RouteDecision、turn/checkpoint | 无法分类回退 Chat；长任务标称窗口不等于模型实际窗口；低置信 needs_llm 未见主链消歧；DAG TaskState 仅测试未接生产 | router_decision（intent/complexity/rationale/effort）、narration、budget.energy、Done/Error | `model/thinking.rs:141-159,223-278`；`orchestration/mod.rs:1229-1248`；`gateway/chat.rs:4257-4287`；`orchestration/task_state.rs:74-185` |
| 2 装配上下文 · **半程** | 各记忆层开关、会话历史、显式 contextRefs/capabilityRefs；KB/use_skill 由模型工具调用进入 | System 固定/动态消息、历史消息、展开引用、技能正文、KB ToolResult、局部 token 计数 | 记忆失败为空并继续；引用丢失报结构化错误或跳过；上下文预算可 Reject/Compact；没有跨全部来源的统一 token 分配 | memory.inject.last、压缩 started/completed/failed/skipped、KB/use_skill ToolResult；无统一装配事件 | `gateway/chat.rs:2129-2175,2216-2442,2557-2600`；`agent/runtime.rs:822-877`；`gateway/context_refs.rs:393-475`；`tools/skill_tools.rs:167-198,485-523` |
| 3 选择能力 · **半程** | SessionToolFace/CapabilityRouter 有候选目录；显式引用可限定工具面；随后模型也可返回 tool_calls | 稀疏 RouteDecision：selected/excluded、relevance/usage/hit_rate/exploration 与 reason；实际 tool_calls | 低相关/top_k 淘汰；无候选时模型文本收敛；MCP/KB 没有统一源选择；成本不入选；没有跨全部能力的 pairwise“为何 A 不 B”事件 | capability.router.report/usage 可读决策与历史；ToolCall/ToolResult 证明实际执行；router_decision 只解释编排形态 | `agent/sparse_activation.rs:48-52,509-560,624-653,795-945`；`agent/runtime.rs:531-630,1205-1247`；`model/router.rs:665-689` |
| 4 执行 · **半程** | 策略/工具面/预算/checkpoint 就绪；团队成员依赖就绪后执行 | reply、subagent summaries、工具结果、文件副作用、turn/task checkpoint | 预算/熔断/工具错误按路径返回；②失败依赖已改阻断；③超时已改取消并等待成员；④stale 已改停止旧执行体；⑤abort/panic 已接统一资源收尾。Bloom 终止降级等路径仍未统一 | StepStart/Finish、ToolCall/Result、BudgetExhausted、Error/Done；run_started/member_*/run_completed/run_failed | `agent/stream_loop.rs:884-996,1280-1298,1601-1667`；`agent/team.rs:389-499`；`gateway/team.rs:690-720,872-918`；`gateway/chat_turn_recovery.rs:92-223` |
| 5 校验 · **半程** | 工具/命令/文件结果产生后；CompletionGate 或 task.receipt 机器验证入口 | passed/failed/unverified 三态、required artifact 检查、验证 checks、退出码证据 | 空判据不假绿；文件缺失/空文件/格式错误阻断；普通编排 required_artifacts 恒空；CompletionGate ShellRunner 丢失数值 exitCode 与完整原始证据 | ToolResult、门禁 narration、最终结构化 verdict；receipt verification.checks | `governance/completion_gate.rs:55-84,97-129,178-215,484-513,616-633`；`orchestration/mod.rs:3310-3326,3353-3388`；`gateway/task_receipt.rs:539-664` |
| 6 交付裁决 · **半程（receipt 本体已有可用）** | task.receipt 拉取会话工具/产物/验证/预算台账；主 chat Done 由 CompletionVerdict 决定 | delivery.status/reasons、artifacts+SHA256、verification+exitCode、budget、Done completion_allowed/completeness | delivered 必须产物台账+当前文件+哈希一致+证据未截断+verification passed+明确 exitCode=0；否则 not_delivered。①门禁 blocked 已改 ok:false 且独立用例 1 绿；⑤统一终态资源收尾已落盘。普通 Team run_completed 与 TaskBall 仍有假完成出口 | 富 Done；task.receipt 请求时只读聚合（无专用 receipt 事件）；RPC ok 只表示查询成功 | `gateway/task_receipt.rs:433-473,681-793`；`gateway/chat.rs:4328-4368`；`orchestration/mod.rs:1615-1632,3138-3153`；`gateway/task_ball.rs:270-301` |
| 7 记账与沉淀 · **半程** | Provider usage、工具结果、turn 终态到达；经验显式保存或记忆自动沉淀 | usage SQLite 行、cost_usd 估算、energy/quality、经验正文、capability_router_stats.json | 台账写入失败告警不阻断；成本是估算非账单；质量分是进程内文本探针；没有证据表明每个任务自动形成经验；任务验收/成本/经验治理字段不参与下一次选择 | session.event.usage、budget.energy、capability.router.report/usage；工具成败写 stats 后进入后续 relevance+usage+hit+UCB 路由 | `usage/mod.rs:598-639,1163-1209`；`agent/energy_budget.rs:307-346,806-847`；`agent/sparse_activation.rs:624-653,795-849,994-1005,1152-1158`；`memory/experience.rs:463-528` |

## 7.1 对第二阶段的直接约束

1. 不新建平行调度器：在现有 `CapabilityRouter::compute_decision / RouteDecision` 上补能力契约、成本证据和可解释选择输出。
2. 不把现有 `hit_rate` 说成任务成功率：它仅是工具执行 `successes/calls`；task.receipt 的验收/交付结果尚未回流。
3. 不把现有 reason 说成完整“为何 A 不 B”：已有 selected/excluded 理由和 low_relevance/top_k_cut，但成本、能力契约与跨源比较仍缺。
4. 交付裁决继续复用 `task.receipt::reconcile_delivery`，不另造一套 delivered 规则；需要修的是 run_completed、TaskBall 与普通编排的回执一致性。
5. 本表交付前没有新增产品代码；禁改的 `plan/runner.rs`、`gateway/methods.rs` 未触碰。

## 7.2 模型侧「谁是一等公民」判断：Allocation / 静态路由表 / candidate_chain（2026-11-09）

> 本节是**判断，不是实现**：未改任何路由代码，未运行测试；全部事实来自本次代码阅读，行号为本次实测。

### 7.2.1 结论先行

| 问题 | 判断 |
|---|---|
| `Allocation` 是不是一等公民 | **结构上公开、执行上不是**：`model/mod.rs:26` 只有 `pub mod pairing;`，`pairing::` 在 `core/src` 其它模块**零 import**；`resolve` 的调用点全在 `pairing.rs:566+` 的 `#[cfg(test)]` |
| 生产有几套选择面 | 不是两套，是**三套活 + 两套死**（7.2.2） |
| 谁应该是一等公民 | **执行侧继续是 `ModelRouter`（`resolve_model` + `primary_for_turn`）+ `LLMConfig`**；`Allocation` 降为「一次调用的决策快照」 |
| 补 `Allocation` 是不是第 3 段升级的必要条件 | **不是**。第 3 段缺的是「成本证据 + 跨源候选」，不是「模型分配驱动器」；但成本口径应复用 `CostTier`/`ReasonChain` 的词汇 |
| 不动它的后果 | 成本维继续缺席；且两套「档位」（质量档 / 成本档）同词不同义会继续在报表里串味 |

### 7.2.2 实际存在的是「三活两死」

| # | 机制 | 是否生产可达 | 入口与证据 |
|---|---|---|---|
| 1 | 意图 × 复杂度**静态规则表** | **活** | `default_routing_rules()`（`model/router.rs:1163`）读内嵌 `ROUTING_RULES_JSON`（`1046-1053`）；`resolve_model`（`538-566`）命中「priority 严格更高」，同 priority 保留表首；`select_model`（`586`）→ `chat_for`/`chat_for_capped`（`631/645`）；生产调用 `agent/runtime.rs:998-1006`、`agent/subagent.rs:1470`、`team/debate.rs:534` |
| 2 | 任务类型**自适应档** | **活** | `classify_task`（`852`）取**最后一条 User** 文本 → `profile_for`（`model/thinking.rs:246`）→ `with_adaptive_profile`（`model/llm.rs:803-818`）覆写 `max_tokens`/`thinking`，声明了 capability 时也覆写 `context_window`；入口 `chat_with_tools`（`669`）/`chat_stream_with_tools`（`802`）/`primary_for_turn`（`726`）；生产调用 `runtime.rs:1245,1823`、`subagent.rs:1318,1510`、`agent/multi_strategy.rs:341` |
| 3 | **故障转移链** | **活** | `default_failover_chain`（`379-405`）按 provider 静态档位派生，`candidate_chain`（`409-421`）按 `(base_url, model)` 去重；`chat_for`/`chat_stream` 走它，**工具回路显式不走**（`798-800`：tool_call id / schema 会漂移） |
| 4 | `HarnessRouter` / `RoutingPolicy` | **死** | 仅 `harness/mod.rs:150,204` 字段与测试构造（`441`），生产零构造；`explain()` 只是策略矩阵展示 |
| 5 | 档位治理 + Track A 路由版调用 | **死** | `with_tier_governance`（`459`）/`with_auto_tier`（`502`）生产零调用，`chain_for_call`（`520-526`）的 `Some` 分支不可达（`orchestration/mod.rs:598,4844` 注释自认）；`chat_for_route`/`chat_stream_route`/`chat_with_tools_route`（`751-794`）零调用点 |

> 纠一句口径：所谓「两套路由」并不对称——静态表只治理**非工具单发**的模型名，`candidate_chain` 只治理**故障转移顺序**；主工具回路的模型名根本不参与选择，`default_client` 即答案。

### 7.2.3 在什么条件下给出不同答案

| 条件 | 静态规则表（活） | 自适应档（活） | `Allocation`（测试） |
|---|---|---|---|
| 走工具回路 `chat*_with_tools` | 不参与 | 决定 model=`default_client`、`thinking`、`max_tokens`、`context_window` | 不参与 |
| 走非工具单发 `chat_for*` | 决定 model（规则 priority） | 不参与：`thinking` 停在配置默认 `Off`，`max_tokens` 停在配置默认 4096 | 不参与 |
| 「代码 + 复杂」 | 规则表可给 `deepseek-v4-pro`（视配置） | 只给 `Deep` + 大输出，模型仍是 `default_client` | 若接线：任务专用优先 → 成本升序 → 模型名（`pairing.rs:446-457`） |
| 故障转移顺序 | 无 fallback 概念 | 无 | `ResolvedAssignment.fallbacks` 有序，`degrade(cause)` 显式换（`205-235`） |
| 本地回环端点 | 整表被 `pin_active_model` 绕过（`540-542`） | 照旧自适应 | 无此概念 |
| 未声明 capability | 不影响 | **不**覆写 `context_window`（`llm.rs:812-816`） | 直接判候选不合格（`pairing.rs:337-349`） |

具名分歧：同一句「重构这个仓库的代码」，走工具回路得到 `default_client` + Code 档（Deep / 大输出），走单发得到规则表模型 + `Off` / 4096。两者都是生产路径，差异只来自入口。

### 7.2.4 把 `Allocation` 变成一等公民的代价（逐项契约缺口）

| 维度 | 缺口 | 具体证据 |
|---|---|---|
| 身份 | `ModelIdentity` 要求 provider/model/revision/quantization/context，`is_complete()` 拒绝空与 `unknown`/`unavailable`，revision 必须 `provider:` / `surrogate:` / `weights-sha256:`+64 hex | `harness/decision_guard.rs:57-96`；而 `LLMConfig`（`llm.rs:129-168`）与 `ModelProfile`（`model/registry.rs:273-336`）**都不存 revision/quantization** |
| 缓存 | `cache_identity` 是「模型+契约+agent 允许工具」的**声明身份**；生产缓存键是 `hash_text(build_request_body(messages))\|context_window\|expanded` 的**请求字节身份**，服务端命中另有 `PrefixCacheTracker` | `pairing.rs:356-387` vs `llm.rs:1902-1910`、`cache/mod.rs:522+` |
| 成本 | `CostTier` 是手写枚举；仓库没有单价表。`ModelProfile.tier` 是**质量档**（`registry.rs:309`），`tier_caps` 是能力向量，都不是成本 | `pairing.rs:21-37`、`registry.rs:306-322` |
| 工具/任务适配 | `ModelCandidate.tools` 空集 = 「未声明=不支持」（`73-74`），`evaluate_candidate` 又要求覆盖 `agent.allowed_tools` 全部（`319-329`）。当前没有任何模型侧工具能力声明 → 直接接线会把候选全排除 | `pairing.rs:73-74,319-329` |
| 排序语义 | `resolve` 是 task_specific 降序 → cost 升序 → model 名；静态表是 priority 降序 → 表首稳定。两者对同一请求可给不同模型 | `pairing.rs:446-457` vs `router.rs:538-566` |
| 默认值 | `AgentProfile.required_context_tokens/thinking/cost_budget` 生产无来源（无 per-agent 声明） | `pairing.rs:52-64` |

**代价口径**：`Allocation` 要当**驱动器**，得先补五类声明（revision/quantization、成本表、tools、tasks、agent 档案），并接受选型结果改变。这属于 R6+，不是第 3 段的前置。

### 7.2.5 不动它，成本维继续缺席的具体后果

1. 第 3 段永远答不出「为什么是 A 不是 B（成本侧）」：能力侧 score 只有 relevance/usage/hit_rate/UCB（`sparse_activation.rs` 头注释），模型侧只有 priority 规则与 provider 档位顺序。
2. `CostFirst` 是**假成本**：只把复杂度下调一档（`harness/routing.rs:142-145`），是代理量，不是成本。
3. 成本回归不可归因：failover 顺序由 provider 静态表决定，没有成本列；「变贵了」只能事后看 usage 总额，回不到「哪次选择换的」。
4. 两套「档位」继续串味：`ModelTier`（质量）与 `CostTier`（成本）同名不同义；报表/文案一混用，第 7 段台账与第 3 段理由就互相矛盾。
5. 档位治理无法开启：开之前必须能回答「这一档贵多少」，否则是拿准入线换成本不透明。

### 7.2.6 推荐：谁是一等公民

**执行侧继续是 `LLMClient`/`LLMConfig` + `ModelRouter` 的两次选择；`Allocation` 只做「决策快照」，不拿执行权。**

三步，先解释后驱动：

1. **同源快照（与本轮切片同源，不新增平行结构）**：从 `primary_for_turn` / `select_model` 的**实际结果**反向构造 `Allocation` 快照——model / thinking / context_window / max_output 取客户端真值；`cost_tier` 取声明表；`cache_identity` **不复刻**，改为引用 `cache_key_text` 的哈希与 `capability.cache.semantics`。此时 `Allocation` 只解释、不排序。
2. **词汇统一**：把 `CostTier` 与 `ReasonChain` 搬进 `RouteDecision`（第 3 段），让模型侧与能力侧共用「成本档位 + 排除理由」口径；模型侧的未命中规则同样进 `excluded`，理由写 priority 不足。
3. **可选接管（R6+）**：只有确实要「成本参与选型」时，才让 `resolve` 接管模型选择；前置条件是 7.2.4 的五类声明 + 可回退开关，验收标准是「开关关闭时与现行为逐字节一致」。

**不推荐把 `Allocation` 直接升为执行一等公民**：它要求的身份/工具/成本声明在生产里全缺，接上等于用未验证的声明面替换一个已被真实调用验证的运行面（`8768` 条消息 / `224` 条工具调用的既有基线）。

### 7.2.7 与第 3 段结论的对齐

- 第 3 段仍是**半程**，本判断不改变该状态，也不改变 `capability.selection` 切片的计划。
- **补 `Allocation` 不是第 3 段升级的必要条件**。第 3 段要的是：MCP/KB 同源候选、成本作为证据、A-vs-B 理由——三件都能在 `CapabilityRouter`/`RouteDecision` 上完成。
- 但若第 3 段的目标从「解释」升级为「决策」（成本真的影响选谁），则必须先有**声明成本表**；`Allocation` 只是这张表的一个可能载体，不是唯一载体。届时顺序：成本表 → 模型侧解释快照 → 再谈排序接管。

### 7.2.8 顺带确认的缺陷（仅登记，未修）

| 编号 | 事实 | 影响 |
|---|---|---|
| A1 | `chat_for_route`/`chat_stream_route`/`chat_with_tools_route` 零调用点 | Track A 的 `RouteDecision.thinking_effort` 从未影响生产请求 |
| A2 | `HarnessRouter` 生产零构造 | `RoutingPolicy` 只是展示矩阵 |
| A3 | `with_tier_governance`/`with_auto_tier` 生产零调用 | `tier.rs` 的准入校验等于装饰 |
| A4 | 工具回路无视 intent/complexity；单发无视 TaskKind 自适应 | 同一请求因入口不同得到不同 thinking/预算/模型 |
| A5 | `ModelTier`（质量）与 `CostTier`（成本）同词不同义 | 报表与理由链串味 |
| A6 | `ModelIdentity` 要求 revision/quantization，配置面不存在 | 一等公民化必须先补声明或显式 surrogate |
| A7 | `Allocation.cache_identity` 与 `cache_key_text` 是两套缓存真相 | 声明可自证成立，但与实际前缀稳定性无因果 |



