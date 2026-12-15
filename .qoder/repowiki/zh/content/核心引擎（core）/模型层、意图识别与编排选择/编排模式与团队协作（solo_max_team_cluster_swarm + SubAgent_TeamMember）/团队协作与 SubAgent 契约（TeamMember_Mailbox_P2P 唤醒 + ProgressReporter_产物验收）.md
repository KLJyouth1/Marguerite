# 团队协作与 SubAgent 契约（TeamMember/Mailbox/P2P 唤醒 + ProgressReporter/产物验收）

<cite>
**本文档引用的文件**
- [core/src/agent/team.rs](file://core/src/agent/team.rs)
- [core/src/agent/subagent.rs](file://core/src/agent/subagent.rs)
- [core/src/agent/budget_policy.rs](file://core/src/agent/budget_policy.rs)
- [core/src/agent/prefix_scope.rs](file://core/src/agent/prefix_scope.rs)
- [core/src/cache.rs](file://core/src/cache.rs)
- [core/src/model/prefetch.rs](file://core/src/model/prefetch.rs)
- [core/src/model/router.rs](file://core/src/model/router.rs)
- [core/src/orchestration/mod.rs](file://core/src/orchestration/mod.rs)
- [core/src/team/mod.rs](file://core/src/team/mod.rs)
- [core/src/team/executor.rs](file://core/src/team/executor.rs)
- [core/src/team/real_executor.rs](file://core/src/team/real_executor.rs)
- [core/src/gateway/formation.rs](file://core/src/gateway/formation.rs)
</cite>

## 目录

1. [引言](#引言)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [组件详细分析](#组件详细分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考量](#性能考量)
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)
10. [附录：字段与常量速查表](#附录字段与常量速查表)

## 引言

本文聚焦 `core/src/agent/team.rs` 与 `core/src/agent/subagent.rs` 两个文件所定义的**团队协作原语**，说明「一组角色专精的子 Agent」如何被并行派发、按依赖图串行唤醒、通过共享信箱互传消息，以及 SubAgent 的状态机、进度上报器（ProgressReporter）与产物验收机制。文档面向两类读者：一是希望理解 Team/SubAgent 调用约定的高级用户；二是需要排查 P2P 唤醒、进度分母缺失、产物指纹变化等问题的工程师。

- `Team` 只负责「给我一组成员，我帮你并行 spawn、收集、聚合」，不决定编排形态，与上层 `orchestration` 的自动决策正交。
- `SubAgentManager` 提供真实的子代理生命周期：并发闸门、超时预算、事件埋点、终态收口与重发参数登记。

## 项目结构

围绕团队与子代理的代码分布在 `core/src/agent` 之下，相关门面在 `core/src/team` 与 `core/src/gateway`：

```mermaid
graph TB
    subgraph "团队编排层"
        TEAM_RS["team.rs<br/>Team / TeamMember / Mailbox / TeamOutcome"]
        TEAM_MOD["team/mod.rs<br/>AsyncNodeExecutor 门面"]
        REAL_EXEC["real_executor.rs<br/>SubAgentNodeExecutor"]
        FAKE_EXEC["executor.rs<br/>FakeExecutor"]
        BRIDGE["bridge.rs<br/>execute_team"]
    end
    subgraph "子代理执行层"
        SUBAGENT["subagent.rs<br/>SubAgentManager / ProgressReporter / ProductDigest"]
        BUDGET["budget_policy.rs<br/>subagent_max_concurrent / subagent_timeout / subagent_tool_rounds"]
        PREFIX["prefix_scope.rs<br/>SharedPrefixCache"]
        CACHE["cache.rs<br/>PrefixCache"]
        PREFETCH["model/prefetch.rs<br/>PrefetchDedup"]
        ROUTER["model/router.rs<br/>IntentType / Complexity"]
    end
    subgraph "接入面"
        ORCH["orchestration/mod.rs<br/>try_team_kernel / dispatch"]
        GATEWAY["gateway/formation.rs<br/>SubAgentNodeExecutor 入口"]
    end
    TEAM_MOD --> REAL_EXEC
    TEAM_MOD --> FAKE_EXEC
    REAL_EXEC --> TEAM_RS
    SUBAGENT --> BUDGET
    TEAM_RS --> SUBAGENT
    TEAM_RS --> PREFIX
    TEAM_RS --> CACHE
    TEAM_RS --> PREFETCH
    TEAM_RS --> ROUTER
    TEAM_RS --> ORCH
    ORCH --> BRIDGE
    BRIDGE --> REAL_EXEC
    GATEWAY --> REAL_EXEC
```

**图表来源**
- [core/src/agent/team.rs:1-10](file://core/src/agent/team.rs#L1-L10)
- [core/src/agent/subagent.rs:859-920](file://core/src/agent/subagent.rs#L859-L920)
- [core/src/team/mod.rs:33-90](file://core/src/team/mod.rs#L33-L90)

**Section sources**
- [core/src/agent/team.rs:1-10](file://core/src/agent/team.rs#L1-L10)
- [core/src/agent/subagent.rs:859-920](file://core/src/agent/subagent.rs#L859-L920)
- [core/src/team/mod.rs:1-90](file://core/src/team/mod.rs#L1-L90)

## 核心组件

本节以数据流视角列出本次文档涉及的六大核心类型及其职责边界：

| 组件 | 定义位置 | 职责 |
| --- | --- | --- |
| `TeamMember` | team.rs | 成员规格：role/system_prompt/task/intent/complexity/deps，builder 风格 `new` + `depends_on` |
| `Mailbox` | team.rs | 团队共享信箱：send/send_to/drain_for/peek_for/broadcast/len/is_empty |
| `Team` | team.rs | 团队编排：members/prefix_cache/prefetch/session，run()/run_p2p() |
| `TeamOutcome` | team.rs | 结果：member_results 与 aggregated 拼接 |
| `SubAgentStatus` | subagent.rs | 状态机：Pending / Running / Completed{result} / Failed{error} / TimedOut |
| `SubAgentConfig` | subagent.rs | max_concurrent / default_timeout / model 继承父代理 |
| `SubAgentManager` | subagent.rs | 并发闸门 + 派发 + 等待 + 结果/状态查询 + 等待所有成员终态 |
| `ProgressReporter` | subagent.rs | 会话级可见性：emit/member_started/tool_call/tool_result/member_completed |
| `ProductDigest` / `DIGEST_ABSENT` | subagent.rs | 产物指纹账本与「验收时不存在」哨兵 |

**Section sources**
- [core/src/agent/team.rs:20-90](file://core/src/agent/team.rs#L20-L90)
- [core/src/agent/team.rs:110-170](file://core/src/agent/team.rs#L110-L170)
- [core/src/agent/subagent.rs:40-110](file://core/src/agent/subagent.rs#L40-L110)
- [core/src/agent/subagent.rs:110-260](file://core/src/agent/subagent.rs#L110-L260)

## 架构总览

### TeamMember → SubAgent → Task 的数据流转

```mermaid
flowchart LR
    A["TeamMember<br/>role/system_prompt/task/intent/complexity/deps"] --> B["Team::run 或 run_p2p<br/>构建上下文 + 前缀观测"]
    B --> C["SubAgentManager::spawn_with_spec<br/>budget 解析 + supervise_before_spawn"]
    C --> D["SubAgent::status=Running<br/>tokio::spawn 任务体"]
    D --> E["ToolCall 工具回路<br/>tool_rounds 控制"]
    E --> F{"轮数耗尽？"}
    F -->|"是"<| G["finish_exhausted_rounds<br/>有正文则截断交出"]
    F -->|"否"| H{"模型返回完成？"}
    H -->|"是"| I["SubAgentStatus::Completed"]
    H -->|"否"| J["Failed / TimedOut"]
    I --> K["TeamOutcome.member_results<br/>按 spawn 顺序"]
    J --> K
    G --> K
    K --> L["TeamOutcome.aggregated<br/>[角色] 结论 按换行拼接"]
```

**图表来源**
- [core/src/agent/team.rs:280-420](file://core/src/agent/team.rs#L280-L420)
- [core/src/agent/subagent.rs:1656-1760](file://core/src/agent/subagent.rs#L1656-L1760)
- [core/src/agent/subagent.rs:90-115](file://core/src/agent/subagent.rs#L90-L115)

### Team 默认行为与跨团队注入

`Team::default()` 会**默认注入团队内共享的前缀缓存作用域**（容量 16），使同一 team 内的成员共享同一个 `PrefixCache`：同 system 前缀的成员请求会自动复用服务端 KV 块，`prefix_hits` 上升（W-2）。跨团队共享必须显式调用 `with_prefix_cache` 把同一 `Arc<PrefixCache>` 传入；默认不注入 prefetch，以保证向后兼容、不改变 `run` 的网络行为。`session` 用于会话级预填充去重（无 TTL、跨会话互不影响）。

**Section sources**
- [core/src/agent/team.rs:205-235](file://core/src/agent/team.rs#L205-L235)

## 组件详细分析

### TeamMember 字段与 builder 风格构造

`TeamMember` 是「一个角色专精的子 Agent 规格」，字段含义如下：

| 字段 | 类型 | 含义 |
| --- | --- | --- |
| role | String | 角色名，用于聚合标签与事件 |
| system_prompt | String | 系统人设提示，作为成员的稳定前缀参与 KV 复用 |
| task | String | 具体子任务描述，传给 `spawn_with_spec` |
| intent | IntentType | 模型路由意图 |
| complexity | Complexity | 模型路由复杂度 |
| deps | Vec<String> | 依赖的其他成员角色名，用于 P2P 唤醒调度 |

构造与声明依赖有两种等价形式：

- `TeamMember::new(role, system_prompt, task, intent, complexity)`：deps 初始为空。
- `TeamMember::depends_on(self, role) -> Self`：在自身上追加一个依赖角色。

Team 侧提供了更贴近业务语义的 builder：

- `Team::member(...)`：追加无依赖成员。
- `Team::member_dep(role, ..., &[&str])`：追加带依赖成员，内部循环调用 `depends_on`。

**Section sources**
- [core/src/agent/team.rs:20-45](file://core/src/agent/team.rs#L20-L45)
- [core/src/agent/team.rs:110-150](file://core/src/agent/team.rs#L110-L150)

### Mailbox：成员间信箱与两条读取语义

`Mailbox` 是线程安全的团队共享信箱（底层为 `Vec<TeamMessage>`），关键方法语义如下：

| 方法 | 是否破坏性 | 语义 |
| --- | --- | --- |
| send(msg) | 写入 | 投递一条消息到 inbox |
| send_to(from, to, body) | 写入 | 构造 `TeamMessage::new` 后 send |
| broadcast(from, body) | 写入 | to 设为 `*`，广播给所有成员 |
| drain_for(role) | **清空** | 抽取所有 `to == role` 或 `to == "*"` 的消息，剩余保留到新向量 |
| peek_for(role) | **非破坏性** | 仅过滤并返回引用，不移除任何元素 |
| len / is_empty | 只读 | 可观测 |

两条读取语义的区别决定了 P2P 场景下的正确用法：

- `drain_for`：消费式——读一次即从信箱移除，适合「已决定要执行该成员」的分支。
- `peek_for`：观察式——不移除，适合 P2P 中先观察再决定是否构造 member_context，同时把消息留给后续同名角色的成员。

`TeamMessage` 的 `from`/`to`/`body`/`timestamp`（RFC3339）构成最小化的点对点消息协议，`to == "*"` 表示广播。

**Section sources**
- [core/src/agent/team.rs:45-110](file://core/src/agent/team.rs#L45-L110)
- [core/src/agent/team.rs:390-470](file://core/src/agent/team.rs#L390-L470)

### Team 派发路径：run() 与 run_p2p()

`Team::run` 实现「单波并行扇出」：

1. `ensure_concurrency(self.members.len())` 抬起并发闸门，避免「选了 8 人只跑 5 个」。
2. 遍历每个成员：若注入了 prefix_cache，对 `system_prompt` 做一次 observe；若注入了 prefetch，做 `warmup_once` 或 `warmup_once_for_session`。
3. 对每个成员调用 `spawn_with_spec(task, context, system_prompt, intent, complexity)`，收集索引与结果到 `spawned`。
4. `wait_for_member_ids` 只等待本团队的成员 ID，不被同 manager 的其他任务拖住。
5. 逐成员取结论：成功时 `get_result`，失败时回填 `Failed`/`TimedOut`/`Pending`/`Running` 的真实状态，不静默跳过。
6. `aggregated` 按 `[角色] 结论\n\n...` 拼接，供 lead 综合。

`run_p2p` 在 `run` 基础上增加依赖图调度与 P2P 直连消息：

- 用 `done`（已结束）与 `succeeded`（成功）两个集合区分状态。
- 每轮计算 `ready`：成员的全部依赖均已 `succeeded` 才可进入本轮。
- 失败前置传播：若某依赖已进入 `done` 但未进入 `succeeded`，则下游记「[依赖失败：...]」；若存在环依赖，记「[依赖环：...]」。
- 成员执行前先 `peek_for(role)` 组装 member_context（含「来自队友的消息」段落）；成功后 `broadcast` 通告自己的结论并标记 `succeeded`；失败也入 `done` 但不唤醒下游。
- `remaining.retain` 仅移除真实 spawn 并完成的成员，保证「同角色异依赖被静默丢弃」不再发生。

```mermaid
flowchart TD
    Start(["run_p2p 开始"]) --> WaveCheck{"是否有 ready 成员?"}
    WaveCheck -->|是| BuildReady["按 deps 筛选 ready 成员"]
    BuildReady --> PeekMsg["对每个 ready 成员 peek_for(role)"]
    PeekMsg --> SpawnAll["批量 spawn_with_spec"]
    SpawnAll --> WaitAll["wait_for_member_ids"]
    WaitAll --> CollectResult["collect_result: get_result/get_status 回填"]
    CollectResult --> MarkSucceeded{"成员 succeeded ?"}
    MarkSucceeded -->|是| Broadcast["mailbox.broadcast"] & IncSucceeded["succeeded.insert(i)"]
    MarkSucceeded -->|否| MarkDone["done.insert(i)"]
    IncSucceeded --> MarkDone
    MarkDone --> Retain["remaining.retain(!done)"]
    Retain --> WaveCheck
    WaveCheck -->|否| HasDepFail{"是否有依赖失败?"}
    HasDepFail -->|是| ReportDepFail["记录 [依赖失败: 前置角色未成功]"]
    HasDepFail -->|否| ReportRing["记录 [依赖环: 无法调度]"]
    ReportDepFail --> Agg
    ReportRing --> Agg
    Agg(["生成 TeamOutcome.aggregated"]) --> End(["结束"])
```

**图表来源**
- [core/src/agent/team.rs:360-520](file://core/src/agent/team.rs#L360-L520)

**Section sources**
- [core/src/agent/team.rs:280-420](file://core/src/agent/team.rs#L280-L420)
- [core/src/agent/team.rs:420-540](file://core/src/agent/team.rs#L420-L540)

### TeamOutcome：按 spawn 顺序与失败结论

`TeamOutcome` 包含：

- `member_results: Vec<(String, String)>`：按 spawn 顺序（即 `self.members` 下标顺序）保存 `(角色, 结论)`。
- `aggregated: String`：各成员产出按 `[角色] 结论` 换行拼接的结果。

重要约定：**失败成员的结论不会被丢弃**——`run` 与 `run_p2p` 都通过 `match r` 分支把 `Err(e)` 格式化成 `[成员 spawn 失败: ...]`，并把 `Failed`/`TimedOut`/`Pending`/`Running` 的真实状态回填到结果字符串中。这保证了看板上的每个成员都有落位，而不是「缺了一行」。

`is_empty()` 直接判断 `member_results.is_empty()`。

**Section sources**
- [core/src/agent/team.rs:152-175](file://core/src/agent/team.rs#L152-L175)
- [core/src/agent/team.rs:395-460](file://core/src/agent/team.rs#L395-L460)

### SubAgent 状态机与生命周期

```mermaid
stateDiagram-v2
    [*] --> Pending : "SubAgent::new"
    Pending --> Running : "spawn_supervised 创建 tokio 任务"
    Running --> Completed : "模型返回有效结果"
    Running --> Failed : "工具回路报错 / 契约审计拒绝"
    Running --> TimedOut : "超时报错"
    Completed --> [*]
    Failed --> [*]
    TimedOut --> [*]
```

**图表来源**
- [core/src/agent/subagent.rs:130-165](file://core/src/agent/subagent.rs#L130-L165)

`SubAgentStatus` 的五种取值对应生命周期节点：

| 状态 | 触发时机 |
| --- | --- |
| Pending | `SubAgent::new` 时 |
| Running | `spawn_supervised` 真正派发后 |
| Completed { result } | 工具回路正常收敛，携带最终字符串 |
| Failed { error } | 契约审计拒绝、工具报错、用户取消等 |
| TimedOut | 预算超时 |

`SubAgentConfig` 的默认值集中在 `budget_policy`，避免散落硬编码：

- `max_concurrent = budget_policy::subagent_max_concurrent()`
- `default_timeout = subagent_timeout()`（兜底 Standard 档约 30 分钟）
- `model: None` 表示**继承父代理**的模型

`subagent_tool_rounds()` 返回真实调用点由 `budget_policy::resolve` 按任务体量给出的轮数；其人类可读标签函数 `rounds_label` 会把 `UNLIMITED_TOOL_ROUNDS` 显示为「无上限」，避免打印 `18446744073709551615` 这类溢出值。

**Section sources**
- [core/src/agent/subagent.rs:40-115](file://core/src/agent/subagent.rs#L40-L115)
- [core/src/agent/subagent.rs:130-165](file://core/src/agent/subagent.rs#L130-L165)

### ProgressReporter：完整可见性设计

ProgressReporter 解决的核心问题是：蜂群/团队此前只上报 `agent.started` / `agent.stopped` 两条粗粒度事件，且 session 是子代理 id，前端按当前会话归因时全部丢弃——用户在对话页只能看到一个「已提交」toast 然后什么都没有。

现在子代理在**调用方会话**上按阶段发布 `session.event.progress`，字段包括 `member_started` / `tool_call` / `tool_result` / `member_completed`，前端据此渲染泳道、工具行与耗时。

#### emit 与首帧延迟策略

- `for_run(bus, session, run_id)`：编排级上报器，member_id 为空。
- `for_run_deferred(bus, session, run_id, form, goal, node_total)`：**延迟首帧**。首帧载荷包含 `form`、`goal`（裁剪到 400 字符）以及可选的 `nodeTotal`（注意这是**计划里的节点总数**，不是分母）。
- `commit_start(member_estimate)`：提交并发射延迟的 `run_started`（只发一次），随后补发延迟队列中的成员帧。当 `member_estimate` 为 `None` 时**省略 `memberEstimate` 键**（契约 §3.3：不可知用缺键，不得写 `null`）。
- `defer_member_frame(phase, payload)`：首帧未提交时把成员帧入队；返回 `Err(payload)` 表示无需排队。
- `flush_pending_start()`：异常早退时的兜底。
- `set_start_notice(notice)`：把派发决策提示挂到待发首帧的 `notice` 字段，成本闸拦下蜂群或退双领队时与「这次开 N 个」同一帧到达。

#### pending_start 与 deferred_frames 防抢占

`pending_start` 是一个 `Option<Arc<Mutex<Option<serde_json::Value>>>>`，`deferred_frames` 是 `Arc<Mutex<Vec<DeferredFrame>>>`（元素为 `(memberId, role, phase, payload)`）：

- 首帧发射前到达的成员帧会被入队，而不是抢占首帧。
- `defer_member_frame` 在持有 `pending_start` 锁时判断并提交入队，与 `take_pending_start` 的「取走首帧」**严格互斥**，因此不存在「刚判断完未提交、帧入队时提交刚好错过了 drain」的丢帧窗口。
- `drain_deferred_frames` 按 FIFO 补发，并为每条记录 `track_member_clock(&phase)`，保持时钟语义。

#### members 时钟表

`members: Arc<Mutex<BTreeMap<String, MemberClock>>>` 维护 member_id → `(role, started, completed)`：

- `register_member(member_id, role)` 在 `spawn_*` 返回 `Ok` 时登记。
- `dispatched_count()` 给出已登记（= 实际派发）的成员数，供首帧 `memberEstimate` 使用。
- 收口时用它给「已启动但没发 `member_completed`」的成员补终态耗时（取消 / 整体失败 / 网关中断都会留下这种成员），前端不必再用本地时差补算。

#### artifacts 与 WRITE_TOOLS 白名单

- `artifacts: Arc<Mutex<Vec<String>>>` 记录本成员通过写类工具产出的文件路径（首次写入顺序去重）。
- `WRITE_TOOLS` 白名单限制为带 `path` 参数的写类工具（`write_file`、`edit_file`、`apply_patch`、`str_replace`、`str_replace_editor`、`write`、`file.write`、`file.edit`、`artifact.create`），不含 `bash`/`python`——因为这两类能间接写文件但参数里没有可核的路径，硬猜会造出假产物。
- `MAX_MEMBER_ARTIFACTS = 32`：`artifacts_snapshot` 在上报时只取前 32 条并以 `truncated` 标注截断，登记阶段全收供内部分析。

#### run_products 验收账本

`run_products: Arc<Mutex<Option<ProductDigest>>>` 是 run 级产物验收账本：

- 每个成员的 `accept_products()` 对**完整**产物清单逐文件算 sha256（不走 `artifacts_snapshot` 的截断路径）。
- `merge_run_products(digest)` 合并进 run 账本；同路径取最新验收指纹。
- `run_product_digest()` 取出快照；产品都没验收过时返回 `None`（不拿空表冒充）。
- 验收通过时置 Done 前，`reverify()` 重算每个文件的 sha256，方向有三个：**内容变、验收后新增、验收后被删除**都算变。不一致则返回 `ProductReverify::Changed { files }`，由 `Orchestrator::finish_dispatch` 整单退回并列出变更文件。

#### DIGEST_ABSENT 哨兵

`DIGEST_ABSENT` 是「验收时不存在 / 不可读」的哨兵值，而非跳过。原因在于：验收时不存在、Done 前被创建出来的文件同样算「变了」，不能因为「验收时没这个文件」就当它从没出现过。

```mermaid
flowchart LR
    A["accept_products()<br/>完整清单算 sha256"] --> B["ProductDigest.accepted_at_ms / files"]
    B --> C["merge_run_products()<br/>run_products 账本"]
    C --> D["Done 前 reverify() 重算"]
    D --> E{"指纹一致?"}
    E -->|是| F["Unchanged → 置 Done"]
    E -->|否| G["Changed { files } → 整单退回并指明变更文件"]
```

**图表来源**
- [core/src/agent/subagent.rs:230-310](file://core/src/agent/subagent.rs#L230-L310)

**Section sources**
- [core/src/agent/subagent.rs:170-360](file://core/src/agent/subagent.rs#L170-L360)
- [core/src/agent/subagent.rs:360-600](file://core/src/agent/subagent.rs#L360-L600)

### finish_exhausted_rounds 的收敛策略

`finish_exhausted_rounds(last_content, rounds)` 是工具轮数耗尽时的统一收敛入口：

1. 先用 `rounds_label(rounds)` 把 `UNLIMITED_TOOL_ROUNDS` 转成「无上限」，防止打印 `18446744073709551615`。
2. 若 `last_content.trim().is_empty()`：**报错**，错误信息里写明限值与如何放宽 `MARGUERITE_SUBAGENT_TOOL_ROUNDS`（支持 `unlimited`，数值不再被 64 封顶）。
3. 否则：**有阶段性正文就交出去**，并在尾部追加一段提示文本标明「以上为阶段性结论」。

这条规则的直接收益是：无正文时明确失败以便重试，有正文时至少给用户一段可以消费的结论，而不是让轮数耗尽成为静默黑盒。

**Section sources**
- [core/src/agent/subagent.rs:90-115](file://core/src/agent/subagent.rs#L90-L115)

### SubAgentManager：并发闸门、派发与等待

`SubAgentManager` 的关键槽位：

| 槽位 | 类型 | 说明 |
| --- | --- | --- |
| agents | `Mutex<HashMap>` | 子代理集合 |
| completion_tx | `broadcast::Sender` | 完成信号广播 |
| concurrency_gate | `Semaphore` | 并发闸门（修复了此前 max_concurrent 未生效的问题） |
| concurrency_limit | `AtomicUsize` | 运行时可抬升的上限，避免重复 add_permits |
| session | `Option<String>` | 调用方会话键（P5：跨 spawn 需显式带入，否则 `current_session()` 为空） |
| progress | `RwLock<Option<ProgressReporter>>` | 编排级可见性上报器 |
| cancel | `RwLock<Option<CancelSignal>>` | 编排级取消信号（「停止」按钮） |
| timeout_cap | `Option<Duration>` | 单成员执行超时上限，**仅离线矩阵测试生效** |
| unattended | bool | 无人值守，只影响工具审批策略 |
| terminations | `Mutex<HashMap>` | #33：agent_id → 终止信号 |
| retry_specs | `Mutex<HashMap>` | 重发/续跑原始派发参数，终态清掉 |

核心派发接口：

- `spawn_with_spec(task, context, role_prompt, intent, complexity)`：按任务体量解析预算得到 `timeout`，然后交给 `spawn_spec_with_timeout`。
- `spawn_supervised(task, ..., timeout, detached_at_start)`：监管接口，依次执行 `supervise_before_spawn`（契约审计 → 登记 queued → 断点载荷 → 登记重试与终止信号）、插入 `agents`、埋点 A4、克隆所需资源后 `tokio::spawn` 执行任务体。
- `spawn_with_timeout` / `spawn_supervised` 均走同一套监督流水线。
- `get_status` / `get_result` / `wait_for` 提供查询能力；`wait_for` 内部用 `completion_tx` 广播等待。

`ensure_concurrency(n)` 在团队 `run`/`run_p2p` 入口处被调用，按成员数抬起闸门上限。

**Section sources**
- [core/src/agent/subagent.rs:859-980](file://core/src/agent/subagent.rs#L859-L980)
- [core/src/agent/subagent.rs:1656-1760](file://core/src/agent/subagent.rs#L1656-L1760)

### trellis_wait_all：并行等待与超时语义

`trellis_wait_all` 用于「并行等待多个成员终态」。其语义要点：

- 对全部待 wait 的 agent_id 发起 `wait_for`，并用 `futures_util::future::join_all` 并发等待。
- 任一等候返回 `Err(error)` 时**仅记录 warning**（`tracing::warn!`），不打断其它成员的等待；即「单个成员终态不可达」不会导致整个团队阻塞。
- 这与 `Team::run` 的「收集阶段逐个处理」形成互补：等待阶段容忍部分失败，收集阶段如实回填状态到 `member_results`。

**Section sources**
- [core/src/agent/team.rs:208-222](file://core/src/agent/team.rs#L208-L222)

### TeamKernelConfig 与 TeamKernel::compile 的门面语义

`TeamKernelConfig` 提供 `enabled` 与 `from_env` 两个能力开关：

- `from_env`：从环境变量读取并解析配置，形成幂等的初始化方式。
- `enabled`：标识是否启用团队内核。

`TeamKernel::compile` 的默认语义是**关闭**——即默认不进入编队代码路径，由上层（如 `orchestration/mod.rs` 的 `try_team_kernel`）依据灰度开关决定是否接管。文档层面这一「默认关闭」的意义在于：新引入的团队内核不会对既有 `ExpertTeam`/`Cluster` 分支产生回归影响；只有在配置开启后才会切入 `SubAgentNodeExecutor` 真实执行路径。

**Section sources**
- [core/src/team/mod.rs:1-35](file://core/src/team/mod.rs#L1-L35)

### real_executor::SubAgentNodeExecutor 与 FakeExecutor 的差异

两者都实现节点执行器 trait，用于支撑同一份团队编排逻辑在真实与测试之间切换：

| 维度 | SubAgentNodeExecutor | FakeExecutor |
| --- | --- | --- |
| 模块 | `real_executor.rs` | `executor.rs` |
| trait 实现 | `AsyncNodeExecutor` | `NodeExecutor` |
| 执行方式 | 异步，经由 `SubAgentManager` 真实派发子代理 | 同步，按节点 id 预置脚本 |
| 典型用途 | 生产网关/编排器，带回真实 token、cost units、运行结果 | 测试套件复用同一脚本 |
| 与 `TeamRunner` 的关系 | 通过桥接层 `execute_team` 接入 | 直接走 `TeamRunner::run` |
| 行为差异 | 受 `concurrency_gate`、`progress`、`cancel` 约束 | 不受真实调度约束 |

桥接层 `bridge.rs` 与 `gateway/formation.rs` 负责构造并传入 `SubAgentNodeExecutor`，形成 `dispatch → try_team_kernel → execute_team → TeamRunner::run_async` 的完整链路；结算则写回 `team_settlement`。

**Section sources**
- [core/src/team/mod.rs:33-90](file://core/src/team/mod.rs#L33-L90)
- [core/src/team/executor.rs:3-140](file://core/src/team/executor.rs#L3-L140)
- [core/src/team/real_executor.rs:65-90](file://core/src/team/real_executor.rs#L65-L90)
- [core/src/gateway/formation.rs:1-15](file://core/src/gateway/formation.rs#L1-L15)

## 依赖关系分析

```mermaid
graph LR
    TEAM_RS["team.rs"] -->|uses| SUBAGENT["subagent.rs"]
    TEAM_RS -->|uses| PREFIX["prefix_scope.rs"]
    TEAM_RS -->|uses| CACHE["cache.rs"]
    TEAM_RS -->|uses| PREFETCH["model/prefetch.rs"]
    TEAM_RS -->|uses| ROUTER["model/router.rs"]
    SUBAGENT -->|uses| BUDGET["budget_policy.rs"]
    SUBAGENT -->|uses| EVENTS["events.rs"]
    SUBAGENT -->|uses| TOOL_REG["mcp/registry.rs"]
    SUBAGENT -->|uses| TASK_CP["task_checkpoint.rs"]
    TEAM_RS -->|consumes by| ORCH["orchestration/mod.rs"]
    ORCH -->|invokes| BRIDGE["team/bridge.rs"]
    BRIDGE -->|instantiates| REAL_EXEC["team/real_executor.rs"]
    TEAM_MOD["team/mod.rs"] --> REAL_EXEC
    TEAM_MOD --> FAKE_EXEC["team/executor.rs"]
```

**图表来源**
- [core/src/agent/team.rs:1-12](file://core/src/agent/team.rs#L1-L12)
- [core/src/agent/subagent.rs:1-20](file://core/src/agent/subagent.rs#L1-L20)
- [core/src/team/mod.rs:74-90](file://core/src/team/mod.rs#L74-L90)

耦合关系要点：

- `Team` 对外只暴露 `run`/`run_p2p`/`member`/`member_dep`/`with_*`，不感知 `SubAgentManager` 的内部实现，但依赖其 `spawn_with_spec`、`wait_for`、`get_status`、`get_result` 四个抽象点。
- `SubAgentManager` 依赖 `budget_policy` 解析超时/轮数/并发，依赖 `events::EventBus` 输出 `session.event.progress`，依赖 `TaskCheckpoint` 完成断点续跑载荷。
- `team/mod.rs` 把 `AsyncNodeExecutor`/`NodeExecutor`/`FakeExecutor` 与 `SubAgentNodeExecutor` 一起重新导出，屏蔽真实/虚假执行器的差异。

**Section sources**
- [core/src/agent/team.rs:1-12](file://core/src/agent/team.rs#L1-L12)
- [core/src/agent/subagent.rs:1-20](file://core/src/agent/subagent.rs#L1-L20)
- [core/src/team/mod.rs:1-90](file://core/src/team/mod.rs#L1-L90)

## 性能考量

### KV 前缀缓存命中率

`Team::default()` 默认注入容量为 16 的 `PrefixCache` 作用域（`DEFAULT_TEAM_PREFIX_CAP`）。成员在 `run`/`run_p2p` 前对 `system_prompt` 做一次 `observe`，同 system 前缀的请求在服务端 KV 层复用，`prefix_hits` 上升。扩容阈值是 FIFO 淘汰最旧前缀，**不影响复用正确性**——这是「容量不足」与「语义错误」的边界。

### prefetch 去重窗口

`prefetch.warmup_once`（或 `warmup_once_for_session`）在成员 spawn 前对相同稳定前缀只预热一次，减少重复 prompt 与无效输出 token。注入 `session` 后去重按会话生命周期（无 TTL），天然隔离跨会话请求。

### max_concurrent 与 budget_policy 联动

`SubAgentConfig::default()` 的三个字段全部来自 `budget_policy`：

- `max_concurrent = subagent_max_concurrent()` —— 集中管理，避免散落硬编码。
- `default_timeout = subagent_timeout()` —— 兜底 Standard 档。
- `model = None` —— 继承父代理。

`SubAgentManager::new` 以 `config.max_concurrent.max(1)` 初始化 `Semaphore`，并通过 `concurrency_limit` 原子量记录上限；团队 `run`/`run_p2p` 调用 `ensure_concurrency(self.members.len())` 在运行时抬升。这样做的收益是：大团队不再被默认 5 并发卡住，而 `add_permits` 只会按成员数增一次。

### 通道与锁的开销

`Mailbox` 用 `Vec` + 全量扫描过滤，消息量大时每次 `drain_for` 都是 O(n)。对于典型团队规模（数个到数十个成员）这足够快，但若未来扩展到海量成员，应改为 `HashMap<String, Vec<TeamMessage>>`。`ProgressReporter` 的 `artifacts` 与 `members` 用互斥锁保护短临界区，`deferred_frames` 的入队/排干都持锁，避免丢帧窗。

[本节为通用指导，不直接分析具体源码行，故不提供 Section sources]

## 故障排查指南

### 子代理卡死

症状：`member_started` 出现但 `member_completed` 始终不到，看板进度条不动。

排查思路：

1. 确认 `budget_policy::resolve` 解析出的 `run_timeout` 是否符合预期；`timeout_cap` 仅在离线矩阵测试设置，不应误改。
2. 检查 `Session::session` 是否通过 `SubAgentManager` 的 `session` 槽位带入了 `spawn_supervised`；缺失时 `current_session()` 为空，`record_artifact` 会告警「回退到默认会话」，但这不会直接导致卡死，而是产物归属错位。
3. 用 `get_status(id)` 看是否停留在 `Pending`/`Running`；`wait_for_member_ids` 的 `Err` 只会 warn 不会中断。
4. 检查 `supervise_before_spawn` 的契约审计是否被 `enforce` 策略拒绝（此时不会留下 run 行，只有审计流水）。

### 轮数耗尽报 unlimited 或 1844… 溢出值

症状：错误信息里出现 `18446744073709551615` 这样的值。

原因：`usize::MAX` 被当作「无上限」哨兵使用，直接 `format!` 会把原始位模式打印出来。

解决：`rounds_label` 已经把 `UNLIMITED_TOOL_ROUNDS` 映射为「无上限」，确保所有对外的日志/错误信息都走该函数；如果仍然看到数字，说明有新路径绕过了 `rounds_label`，需要补齐覆盖。

另外注意 `subagent_tool_rounds` 的取值支持 `unlimited`（或 `0`/`-1`）表示无上限，且数值不再被 64 封顶。

### member_started 早于 run_started 导致分母缺键

症状：进度条分母为 `null` 或不一致。

原因：`member_started` 是在 `tokio::spawn` 出来的任务里发出的，早于派发循环结束后的 `commit_start` 几乎必然发生；此时派发数还不可知，强行发第一帧会造成分母偏大或恒缺键。

解决：`ProgressReporter::for_run_deferred` 把 `run_started` 推迟到 `commit_start` 发出；`defer_member_frame` 持有 `pending_start` 锁入队，与 `take_pending_start` 互斥，杜绝丢帧窗；`commit_start` 只在 `member_estimate` 为真值时才插入 `memberEstimate` 键，否则留缺键表示后端不声称知道分母。

### member_completed 缺失导致时钟未收口

症状：某个成员卡片没有耗时，或耗时为 0。

原因：该成员启动了但没有走到 `member_completed` 分支（例如被编排取消、网关中断），导致 `MemberClock.completed` 一直为 `false`，前端无法从 `member_completed` 拿到收口时间。

解决：`members` 时钟表的存在正是为了收口这类「已启动但没发 `member_completed`」的成员；确保收口路径调用 `track_member_clock` 并设置 `completed = true`。如果仍然没有终态耗时，检查是否遗漏了 `member_completed` 的发送路径。

### 产物 Done 后被改写仍带已验收标记

症状：用户看到的是「成功」但实际文件已被 lead 覆盖，呈现过期记录。

根因：验收只看验收那一刻的文件，之后被改写/删除/新建的文件若仍带着「已验收」一路走到 Done，就会欺骗用户。

防护机制：

- `accept_products()` 对**完整**产物清单算 sha256（不走 `artifacts_snapshot` 的 32 条上限）。
- `merge_run_products()` 合并进 run 级 `run_products` 账本，同路径取最新指纹。
- `ProductDigest::reverify()` 在置 Done 前**重算每个文件的 sha256**，内容变/新增/删除都视为 `Changed { files }`，由 `finish_dispatch` 整单退回并指出变更文件。
- `DIGEST_ABSENT` 哨兵保证「验收时不存在」也算作指纹对比的一环，不因缺少文件就跳过。

### 轮数耗尽却收到空结果

症状：报告轮数耗尽的错误，错误信息要求调整 `MARGUERITE_SUBAGENT_TOOL_ROUNDS`。

原因：`finish_exhausted_rounds` 在 `last_content.trim().is_empty()` 时返回错误。

解决：确实需要更多工具调用时提高 `MARGUERITE_SUBAGENT_TOOL_ROUNDS`（支持 `unlimited`，数值不再被 64 封顶）后重试；如果只是希望保留阶段性结论，请确保 `last_content` 非空，否则会走错误分支。

**Section sources**
- [core/src/agent/subagent.rs:90-115](file://core/src/agent/subagent.rs#L90-L115)
- [core/src/agent/subagent.rs:170-360](file://core/src/agent/subagent.rs#L170-L360)
- [core/src/agent/team.rs:208-222](file://core/src/agent/team.rs#L208-L222)

## 结论

本文梳理了 `team.rs` 与 `subagent.rs` 协作的原语层：

- `TeamMember` 通过 `role/system_prompt/task/intent/complexity/deps` 描述成员规格，`depends_on` 声明 P2P 唤醒依赖。
- `Mailbox` 以 `send/send_to/broadcast` 写入，以 `drain_for`（消耗清空）与 `peek_for`（非破坏性观察）两条语义满足「先观察再执行」的 P2P 需求。
- `Team::run` 提供单波并行扇出；`run_p2p` 增加依赖图分波调度与成员完成后的广播唤醒；失败与环依赖都如实落 `member_results`。
- `TeamOutcome` 按 spawn 顺序记录 `(角色, 结论)`，失败结论不被丢弃，`aggregated` 供 lead 综合。
- `SubAgentStatus` 表达 `Pending → Running → Completed/Failed/TimedOut` 的全生命周期；`SubAgentConfig` 的 `max_concurrent/default_timeout/model` 全部来自 `budget_policy`，`model=None` 继承父代理。
- `ProgressReporter` 在调用方会话上发布 `member_started/tool_call/tool_result/member_completed`，`pending_start` + `deferred_frames` 保证 `run_started` 不抢占、首帧 `memberEstimate` 精确等于实际派发人数、`memberEstimate` 可省略而不写 `null`。
- `WRITE_TOOLS` 白名单 + `MAX_MEMBER_ARTIFACTS = 32` + `DIGEST_ABSENT` 哨兵，配合 `ProductDigest::accept/reverify` 实现「验收通过 → 置 Done 前复核 → 不符即整单退回」的强一致性。
- `finish_exhausted_rounds` 对有阶段性正文标注截断交出，无正文才报错并提示 `MARGUERITE_SUBAGENT_TOOL_ROUNDS` 调整。
- `real_executor::SubAgentNodeExecutor` 与 `FakeExecutor` 分别承载真实与测试执行语义；`TeamKernelConfig` 的 `enabled/from_env` 与 `TeamKernel::compile` 默认关闭，保证新功能不回切既有编排路径。
- `trellis_wait_all` 的 `join_all` 并行等待与「个别失败仅 warn」的容忍语义，是团队鲁棒性的基础。

[本节为总结性内容，不直接分析具体源码行，故不提供 Section sources]

## 附录：字段与常量速查表

| 名称 | 所在文件 | 取值/默认值 | 说明 |
| --- | --- | --- | --- |
| `TeamMember.role` | team.rs | — | 角色名，聚合标签与事件 |
| `TeamMember.system_prompt` | team.rs | — | 系统人设提示，稳定前缀 |
| `TeamMember.task` | team.rs | — | 子任务描述 |
| `TeamMember.intent` | team.rs | `IntentType` | 模型路由意图 |
| `TeamMember.complexity` | team.rs | `Complexity` | 模型路由复杂度 |
| `TeamMember.deps` | team.rs | `Vec<String>` | P2P 唤醒依赖 |
| `DEFAULT_TEAM_PREFIX_CAP` | team.rs | 16 | 团队共享前缀缓存容量 |
| `SYCOPHANCY_COSINE_THRESHOLD` | team.rs | 0.85 | 论点余弦近似阈值 |
| `SYCOPHANCY_CITATION_JACCARD` | team.rs | 0.6 | 引用集合 Jaccard 阈值 |
| `SYCOPHANCY_CHAIN_THRESHOLD` | team.rs | 0.8 | 推理链近似阈值 |
| `SYCOPHANCY_PENALTY` | team.rs | 0.2 | 附和权重惩罚 |
| `ARGUMENT_WEIGHT` | team.rs | 1.0 | 独立论点权重 |
| `CONVERGENCE_MIN_SHARE` | team.rs | 0.5 | 收敛最低支持占比 |
| `WRITE_TOOLS` | subagent.rs | 9 个工具名 | 产物写类工具白名单 |
| `MAX_MEMBER_ARTIFACTS` | subagent.rs | 32 | 成员级产物上报上限 |
| `DIGEST_ABSENT` | subagent.rs | `<absent>` | 验收时产物不存在哨兵 |
| `rounds_label` | subagent.rs | 见代码 | 把 `UNLIMITED_TOOL_ROUNDS` 转成「无上限」 |
| `SubAgentStatus` | subagent.rs | 五种变体 | Pending/Running/Completed/Failed/TimedOut |
| `SubAgentConfig.model` | subagent.rs | `None` | 继承父代理模型 |

**Section sources**
- [core/src/agent/team.rs:20-100](file://core/src/agent/team.rs#L20-L100)
- [core/src/agent/team.rs:205-215](file://core/src/agent/team.rs#L205-L215)
- [core/src/agent/team.rs:300-360](file://core/src/agent/team.rs#L300-L360)
- [core/src/agent/subagent.rs:90-115](file://core/src/agent/subagent.rs#L90-L115)
- [core/src/agent/subagent.rs:130-200](file://core/src/agent/subagent.rs#L130-L200)
- [core/src/agent/subagent.rs:260-310](file://core/src/agent/subagent.rs#L260-L310)