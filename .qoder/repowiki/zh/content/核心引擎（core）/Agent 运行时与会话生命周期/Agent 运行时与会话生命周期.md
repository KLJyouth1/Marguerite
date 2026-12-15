# Agent 运行时与会话生命周期

<cite>
**本文引用的文件**
- [core/src/agent/mod.rs](file://core/src/agent/mod.rs)
- [core/src/agent/runtime.rs](file://core/src/agent/runtime.rs)
- [core/src/agent/stream_loop.rs](file://core/src/agent/stream_loop.rs)
- [core/src/agent/tool_cycle.rs](file://core/src/agent/tool_cycle.rs)
- [core/src/agent/task_checkpoint.rs](file://core/src/agent/task_checkpoint.rs)
- [core/src/agent/network_recovery.rs](file://core/src/agent/network_recovery.rs)
- [core/src/agent/budget_policy.rs](file://core/src/agent/budget_policy.rs)
- [core/src/agent/retry_guard.rs](file://core/src/agent/retry_guard.rs)
- [core/src/agent/profile.rs](file://core/src/agent/profile.rs)
- [core/src/agent/obs.rs](file://core/src/agent/obs.rs)
- [core/src/agent/prefix_scope.rs](file://core/src/agent/prefix_scope.rs)
- [core/src/agent/trellis.rs](file://core/src/agent/trellis.rs)
</cite>

## 目录
1. [引言](#引言)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考虑](#性能考虑)
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)

## 引言

Agent 运行时子系统负责把一条用户消息翻译成一系列「模型思考—工具调用—结果收敛」的真实动作，并把过程通过事件流对外暴露。它不是单一模块，而是一组职责清晰的协作件：`runtime` 管状态机与会话，`stream_loop` 把模型输出压成带类型的事件，`tool_cycle` 调度并约束工具执行，`task_checkpoint` 提供断点持久化，`network_recovery` 处理瞬时网络故障，`budget_policy` / `retry_guard` 做预算与重试边界控制，`profile` / `obs` / `prefix_scope` / `trellis` 分别提供画像、观测、前缀缓存共享与多通道等待。

本文面向两类读者：希望理解「一条消息到产物」完整路径的产品/运维人员，以及需要定位具体实现细节的工程师。所有图示都严格对应仓库中的真实文件。

## 项目结构

Agent 相关源码集中在 `core/src/agent/` 下，由 `mod.rs` 统一再导出公共 API（见下方类图）。其中关键文件的角色可归纳为：

```mermaid
graph TB
    subgraph "会话层"
        RT["runtime.rs<br/>AgentRuntime / AgentState / SessionContext"]
        SC["stream_loop.rs<br/>StreamAggregator / AgentEvent / DOOM_LOOP_*"]
    end
    subgraph "工具层"
        TC["tool_cycle.rs<br/>ToolCall / ToolResult / CircuitBreaker"]
        TCS["tool_cache.rs / tool_compress.rs"]
    end
    subgraph "保障层"
        CP["task_checkpoint.rs<br/>TaskCheckpointStore"]
        NR["network_recovery.rs<br/>NetworkRecovery"]
        BP["budget_policy.rs<br/>BudgetPolicy / TaskScale"]
        RG["retry_guard.rs<br/>RoundRetry"]
    end
    subgraph "能力与可观测性"
        PR["profile.rs<br/>Persona"]
        OB["obs.rs<br/>CompressionReport"]
        PS["prefix_scope.rs<br/>SharedPrefixCache"]
        TR["trellis.rs<br/>TrellisDone / trellis_wait_all"]
    end
    RT --> SC
    SC --> TC
    SC --> CP
    SC --> BP
    SC --> NR
    RT --> PR
    RT --> PS
    RT --> OB
    TR --> RT
```

**图源**
- [core/src/agent/mod.rs:1-74](file://core/src/agent/mod.rs#L1-L74)
- [core/src/agent/runtime.rs:1-40](file://core/src/agent/runtime.rs#L1-L40)

**小节来源**
- [core/src/agent/mod.rs:1-74](file://core/src/agent/mod.rs#L1-L74)

## 核心组件

本节聚焦四个必须首先掌握的构件：状态机、事件流、工具循环、断点。

### AgentState 状态机

`AgentState` 是运行时的显式 FSM，取值包括 `Init` → `Ready` → `Running` → `Paused` → `Done` / `Error`。注意文档目标中提到的 `pending`/`planning` 在当前代码里并不存在——实际枚举只有上述六个值，`Ready` 承担「就绪等输入」语义，规划逻辑在外部驱动进入 `Running`。状态转换遵循「非终态只能从相邻态进入，错误态只进不出」的设计约定，错误分支携带原因字符串。

`SessionContext` 承载一次会话的全部可见事实：`session_id`、`messages`、当前 `state`、创建/更新时间戳与 `metadata`。它提供 `add_message` 与内部 `set_state`，后者会自动刷新 `updated_at`。`last_assistant_text` 是本轮副作用兜底文案的唯一来源：它在工具回路两端被复用，避免两侧各写一份长文案导致行为不一致。

**小节来源**
- [core/src/agent/runtime.rs:1-200](file://core/src/agent/runtime.rs#L1-L200)

### AgentEvent 与 StreamAggregator

`AgentEvent` 是真正的契约型事件枚举，按真实时序产出：`StepStart` → (`TextDelta` | `Thinking`)× → `StepFinish` → (`ToolCall` → `ToolResult`)× → … → `Done`。新增的 `BudgetExhausted` / `BudgetUpdate` / `OutputSuppressed` / `DoomLoop` 都是显式事件而非静默行为。

`StreamAggregator` 只做「收到即转发 + 行级退化重复抑制」。它维护 `content`、`thinking`、`pending_line`、`last_line`、`repeat_run`、`repeat_threshold`、`suppressed`、`suppressed_line`。`push` 对 `LLMChunk` 逐字符推进 `scan_lines`；空行跳过判定，整行完全相同达到阈值才置 `suppressed` 并记录触发行。关键点：**不攒批、不改写正文**，因此 CLI/TUI 渲染顺序等于真实时间顺序。

`DOOM_LOOP_THRESHOLD = 3` 用于注入纠正提示，`DOOM_LOOP_ABORT = 5` 为硬中止阈值。二者区分正是为了修复 v0.2.10 的缺陷：单工具锚定面下连续调用是正常轨迹，不应直接炸掉整轮。

**小节来源**
- [core/src/agent/stream_loop.rs:1-250](file://core/src/agent/stream_loop.rs#L1-L250)

### ToolCall → ToolResult 双向契约

`ToolCall` 是一次请求的最小描述：`name`、`arguments`、`timeout`，外加两个排障字段 `timeout_explicit`（是否调用方显式指定）与 `timeout_source`（最终由哪一层决定）。`ToolCall::new_with_backend` 会解析 `timeout_sec`、构造 `TimeoutOverrides`、调用 resolver 得出最终超时，并在被 `MAX_STEP_SECS` 钳制时告警。

`ToolResult` 是三路归一结果：`Success { data, metadata }`、`Error { message, code }`、`Timeout { tool_name, duration }`，并提供 `is_success` / `is_error` / `is_timeout` / `data` 四件套。超时分类与默认预算集中在 `default_timeout_for`（`media`=600s、`blender`=900s、`office_automation`=180s、`image_generate`=300s、`video_generate`=600s 等），长命令通过 `backend_tier_timeout` 上调到 900s，MCP 档下限 60s，`computer_use` 的 `app_cli` 动作给 300s。

**小节来源**
- [core/src/agent/tool_cycle.rs:1-260](file://core/src/agent/tool_cycle.rs#L1-L260)

### turn_checkpoint 断点持久化

`TaskCheckpoint` 字段与 Python 侧对齐：`task_id`、`session_id`、`title`、`status`、`completed_steps`、`side_effects`、`total_steps`、`updated_at`。`CheckpointStore` 使用 `<task_id>.json.tmp` + `rename` 保证原子写；`get` 失败返回 `None`（损坏不得阻塞恢复），`list_all` 跳过坏文件并排序。中断态白名单 `INTERRUPTED_STATUSES = ["running", "queued_for_replay"]`，熔断暂停专用常量 `PAUSED_FOR_ROLLBACK`。

一期不做重放：checkpoint 仅存 `session_id` / `title`（用户消息前 80 字已截断），没有可重发的原始输入，因此 `mark_for_replay` 已删除，`tasks.checkpoint.replay` 如实回 `TASK_REPLAY_UNSUPPORTED`。计划路径已改用步骤级续跑，`plan::checkpoint` 复用本模块 `CheckpointStore` 只做存储。

**小节来源**
- [core/src/agent/task_checkpoint.rs:1-200](file://core/src/agent/task_checkpoint.rs#L1-L200)

### network_recovery 网络中断检测与自动重连

`NetworkRecoveryPolicy` 以环境变量覆盖默认值：`MARGUERITE_NETWORK_RECOVERY_MAX_ATTEMPTS`(8)、`MAX_WAIT_MS`、`BASE_MS`(250)、`MAX_DELAY_MS`(8000)。`next_delay` 执行指数退避（`1 << attempts` 封顶 shift=20），并叠加 0–20% 确定性抖动（基于 `network-recovery:{round}:{attempts}` 的 hash），总时长受 `max_wait` 钳制，超出后返回 `None` 交上层转人工继续。`is_retryable_provider_error` 只放行 `NETWORK` / `TIMEOUT` / `SERVER` / `RATE_LIMITED`，鉴权/额度/策略拒绝立即失败。`probe_provider` 发 HEAD 验证连通，任何 HTTP 状态都算成功。

**小节来源**
- [core/src/agent/network_recovery.rs:1-200](file://core/src/agent/network_recovery.rs#L1-L200)

### budget_policy 自适应预算

`TaskScale` 为 `Simple` / `Standard` / `Complex` / `Deep`，可由任务文本内的 `[[budget:...]]` / `[budget:...|complex]` 解析出（`declared_scale`），再由信号打分器补充（长度、关键词命中、成员数、工具面规模），最终被硬护栏钳制：轮数 ≤ 64、单步 ≤ 30 分钟（`MAX_STEP_SECS`）、整轮 ≤ 2 小时（`MAX_RUN_SECS`）、重试 ≤ 5 次（`MAX_RETRIES`）。

并发闸门默认 8、硬上限 64（`DEFAULT_MAX_CONCURRENCY` / `MAX_SUBAGENT_MAX_CONCURRENT`），子代理并发通过 `subagent_max_concurrent()` 读取 `MARGUERITE_SUBAGENT_MAX_CONCURRENT` 后 clamp 到 [1, 64]。团队整轮超时按波数放大并受 `MAX_TEAM_RUN_SECS = 4h` 限制。

**小节来源**
- [core/src/agent/budget_policy.rs:1-200](file://core/src/agent/budget_policy.rs#L1-L200)

### retry_guard 副作用安全边界的重试裁决

`RoundRetry` 是纯函数裁决：只要 `executed_results > 0` 一律 `BlockedByExecutedResults`；否则只要 `parsed_calls > 0` 则 `BlockedByParsedCalls`；两者皆 0 才 `Allowed`。这样「已有执行结果的回合不可重试」被固化为一处可回归不变量，旧判据 `tool_calls.is_empty()` 的遗漏被彻底封死。

**小节来源**
- [core/src/agent/retry_guard.rs:1-84](file://core/src/agent/retry_guard.rs#L1-L84)

### profile、obs、prefix_scope、trellis 四种横向能力

- **profile**：`Persona` 包含 `role` / `tone` / `expertise` / `overrides`，`neutral()` 给出中性默认；抽取纯靠词法统计，不调 LLM，信号不足绝不编造；`system_prompt()` 渲染可注入 `store` 的人设文案；`resolve_effort` 唯一权威地组合人设覆盖与会话档位。
- **obs**：`CompressionReport` 是「省 token 机制」的统一汇出口，字段全是 `Option`，`to_json` 不输出未上报项，因此全空序列化为 `{}` 而非一堆 0。内置 `from_tool_cache`、`with_doom_repeats`、`with_truncated_chars`、`with_spooled`、`with_read_stubs` 五个构造器。
- **prefix_scope**：`SharedPrefixCache` 把 team / 同 agent 多轮的稳定前缀 KV 命中变成可观测数据。`stable_prefix_key` 只看 System 段（`stable_prefix_text`），volatile 变化不影响键；`observe` 调用 `cache.note_prefix(key, tokens)` 并返回是否命中。
- **trellis**：`TrellisDone { subagent_id, ok, summary, status }` 表达一次完成；`trellis_wait_all` / `wait_any` 支持事件驱动路径（订阅 `**.tool_result`，用 HashSet 维护待等待集合 + 初始快照 + 历史回放，永不 sleep、永不重新遍历 HashMap），若未注入 EventBus 则回退到 `SubAgentManager.wait_for` 广播路径。

**小节来源**
- [core/src/agent/profile.rs:1-200](file://core/src/agent/profile.rs#L1-L200)
- [core/src/agent/obs.rs:1-184](file://core/src/agent/obs.rs#L1-L184)
- [core/src/agent/prefix_scope.rs:1-148](file://core/src/agent/prefix_scope.rs#L1-L148)
- [core/src/agent/trellis.rs:1-200](file://core/src/agent/trellis.rs#L1-L200)

## 架构总览

下图展示从入口到产物的完整拓扑。Gateway、Memory、Governance、Sidecar 作为外部协作者出现，Agent 运行时本身不负责它们的网络栈与持久化。

```mermaid
graph TB
    GW["Gateway<br/>接收用户消息、鉴权与配额校验"]
    MEM["Memory<br/>知识库检索与经验召回"]
    GOV["Governance<br/>内容策略与权限审批"]
    SIDECAR["Sidecar<br/>进程/沙箱隔离的执行环境"]

    subgraph "Agent 运行时"
        RT["AgentRuntime<br/>状态机与会话上下文"]
        SL["StreamLoop<br/>run_tool_loop_streaming"]
        SA["StreamAggregator<br/>增量聚合 + 重复抑制"]
        TL["ToolCycle<br/>并发/超时/熔断"]
        CP["CheckpointStore<br/>断点持久化"]
        NR["NetworkRecovery<br/>指数退避重连"]
        BP["BudgetPolicy<br/>自适应轮数/超时/重试"]
        RB["RetryGuard<br/>副作用安全裁决"]
    end

    GWM["Model Router / LLM<br/>模型分发与流式接收器"]
    TR["Tool Registry<br/>MCP 与内建工具注册表"]

    GW --> RT
    RT --> MEM
    RT --> GOV
    RT --> NR
    RT --> BP
    RT --> SL
    SL --> SA
    SL --> TL
    SL --> CP
    TL --> TR
    TL --> SIDECAR
    SL --> GWM
    RT --> GW
```

**图源**
- [core/src/agent/runtime.rs:1-200](file://core/src/agent/runtime.rs#L1-L200)
- [core/src/agent/stream_loop.rs:1-120](file://core/src/agent/stream_loop.rs#L1-L120)
- [core/src/agent/tool_cycle.rs:1-60](file://core/src/agent/tool_cycle.rs#L1-L60)
- [core/src/agent/network_recovery.rs:1-60](file://core/src/agent/network_recovery.rs#L1-L60)

## 详细组件分析

### 状态机设计与流转

#### 状态类图

```mermaid
classDiagram
    class AgentState {
        +Init
        +Ready
        +Running
        +Paused
        +Done
        +Error(message)
        +Display() string
    }

    class SessionContext {
        +String session_id
        +Vec~Message~ messages
        +AgentState state
        +DateTime created_at
        +DateTime updated_at
        +HashMap~String,String~ metadata
        +new() SessionContext
        +add_message(message) void
        +set_state(state) void
    }

    class AgentRuntime {
        -SessionContext context
        +handle_input() Result
        +turn() Result
        +complete() void
    }

    SessionContext --> AgentState : "持有"
    AgentRuntime --> SessionContext : "管理"
```

**图源**
- [core/src/agent/runtime.rs:1-200](file://core/src/agent/runtime.rs#L1-L200)

#### 时序：从用户消息到任务产物

```mermaid
sequenceDiagram
    participant Client as "客户端/Gateway"
    participant Runtime as "AgentRuntime"
    participant Session as "SessionContext"
    participant Stream as "StreamLoop"
    participant Agg as "StreamAggregator"
    participant Cycle as "ToolCycle"
    participant Store as "CheckpointStore"
    participant Model as "Model Router/LLM"

    Client->>Runtime: 提交用户消息
    Runtime->>Session: add_message(user)
    Runtime->>Runtime: set_state(Running)
    Runtime->>Stream: run_tool_loop_streaming(stream_fn)
    Stream->>Model: 发送首轮请求
    Model-->>Stream: LLMChunk
    Stream->>Agg: push(chunk)
    Agg-->>Stream: Option~String~
    Stream-->>Client: StepStart / TextDelta / Thinking
    Model-->>Stream: ToolCall(解析)
    Stream-->>Client: ToolCall(id,name,args,approval)
    Stream->>Cycle: execute(tool_call)
    Cycle->>Store: append_step(task, step)
    Cycle-->>Stream: ToolResult(data,ok,metadata)
    Stream-->>Client: ToolResult(id,name,output,ok,metadata)
    Model-->>Stream: Done(text,truncated)
    Stream-->>Client: Done / BudgetExhausted
    Stream-->>Runtime: 回合结束
    Runtime->>Session: set_state(Done|Error)
```

**图源**
- [core/src/agent/stream_loop.rs:1-250](file://core/src/agent/stream_loop.rs#L1-L250)
- [core/src/agent/tool_cycle.rs:1-260](file://core/src/agent/tool_cycle.rs#L1-L260)
- [core/src/agent/task_checkpoint.rs:1-200](file://core/src/agent/task_checkpoint.rs#L1-L200)

#### doo m-loop 检测流程图

```mermaid
flowchart TD
    Start(["开始"]) --> Init["初始化重复计数 repeat_run=0"]
    Init --> Scan["逐字符扫描 LLMChunk"]
    Scan --> IsNewline{"是否为换行?"}
    IsNewline -->|否| Append["追加到 pending_line"] --> Scan
    IsNewline -->|是| Trim["去掉尾部空白"]
    Trim --> Empty{"空行?"}
    Empty -->|是| Scan
    Empty -->|否| EqCheck{"与 last_line 相同?"}
    EqCheck -->|是| Inc["repeat_run += 1"]
    EqCheck -->|否| Reset["last_line=新行; repeat_run=1"]
    Inc --> Threshold{"repeat_run >= threshold?"}
    Reset --> Threshold
    Threshold -->|是| Suppress["置 suppressed=true，记录 suppressed_line"]
    Threshold -->|否| NextScan["继续扫描"]
    Suppress --> NextScan
    NextScan --> End(["本轮汇总结束"])
```

**图源**
- [core/src/agent/stream_loop.rs:150-250](file://core/src/agent/stream_loop.rs#L150-L250)

### 工具调度循环与并发上限

`ToolCycle` 负责一次 turn 内全部工具调用的编排：解析模型声明 → 计算超时 → 并发限速（`Semaphore`）→ 逐条执行 → 聚合结果。`ToolCall::new_with_backend` 的超时解析链是「模型声明 > env > 配置 > 后端档 > 观测 > 静态默认」，且显式声明时必须真正生效，否则会出现「模型要 300s 却被外层 30s 掐死」的问题。

并发上限来自 `DEFAULT_MAX_CONCURRENCY = 8`，硬上限 `MAX_SUBAGENT_MAX_CONCURRENT = 64`。超时方面，`model_declared_timeout` 在模型声明基础上加 30s 收尾余量，并用 `min(MAX_SECS=1800)` 钳制；长命令通过 `backend_tier_timeout` 上调至 900s；MCP 冷启动地板 60s。

```mermaid
flowchart TD
    Enter(["进入工具循环"]) --> Resolve["解析 ToolCall<br/>name/arguments/timeout"]
    Resolve --> Explicit{"timeout_explicit?"}
    Explicit -->|是| Hard["外层不再加余量"]
    Explicit -->|否| Fallback["外层+余量防挂起"]
    Hard --> Sem["通过 Semaphore 并发闸门"]
    Fallback --> Sem
    Sem --> Exec["执行工具"]
    Exec --> Ok{"是否成功?"}
    Ok -->|是| Success["ToolResult::Success"]
    Ok -->|否| ErrCheck{"是否超时?"}
    ErrCheck -->|是| Timeout["ToolResult::Timeout"]
    ErrCheck -->|否| Error["ToolResult::Error"]
    Success --> Collect["收集结果"]
    Timeout --> Collect
    Error --> Collect
    Collect --> Done(["本轮完成"])
```

**图源**
- [core/src/agent/tool_cycle.rs:60-260](file://core/src/agent/tool_cycle.rs#L60-L260)

**小节来源**
- [core/src/agent/tool_cycle.rs:1-260](file://core/src/agent/tool_cycle.rs#L1-L260)

### 费用预算控制与断路器行为

`budget_policy` 的决策三要素是「模型声明」>「任务信号」>「硬护栏」。`declared_scale` 从 `[[budget:...]]` / `[budget:...]` / `[budget=...]` 中提取档位；`score_task` 做确定性的加分（文本长度每 400 字符 +1、深度关键词、编码类信号 +2、成员数 +1/+1、工具面 ≥40 +1）；`scale_from_score` 映射回档位。所有结果被 `MAX_TOOL_ROUNDS`、`MAX_STEP_SECS`、`MAX_RUN_SECS`、`MAX_RETRIES` 钳制。

断路器的概念体现在 `tool_cycle` 的 `CircuitBreaker` 与 `CircuitReason` / `CircuitVerdict` 三个导出上，结合 `StreamAggregator` 的退化抑制与 `DOOM_LOOP_*` 阈值，形成「重复次数达阈值 → 注入纠正提示 → 仍重复则中止」的两档防护。

`retry_guard` 的 `model_round_retry(parsed_calls, executed_results)` 是副作用安全裁决的唯一入口，保证了「只要有执行结果就绝不重发」。

**小节来源**
- [core/src/agent/budget_policy.rs:1-200](file://core/src/agent/budget_policy.rs#L1-L200)
- [core/src/agent/retry_guard.rs:1-84](file://core/src/agent/retry_guard.rs#L1-L84)

### turn_checkpoint 的 `--continue` / `--resume` 恢复流程

```mermaid
flowchart TD
    Boot(["服务启动或 --resume 参数到达"]) --> List["CheckpointStore.list_interrupted()"]
    List --> Filter["过滤 status ∈ running / queued_for_replay"]
    Filter --> Present{"是否有中断 checkpoint?"}
    Present -->|否| Normal["按正常流程走 Running"]
    Present -->|是| Read["读取最新 JSON 快照"]
    Read --> Rebuild["重建 Turn 已完成步骤列表"]
    Rebuild --> Resume["恢复后继续下一轮"]
    Resume --> Record["record()/append_step() 原子写入"]
    Record --> Finalize["abandon()/finalize(status) 收尾"]
    Finalize --> Done(["恢复完成"])
```

**图源**
- [core/src/agent/task_checkpoint.rs:100-200](file://core/src/agent/task_checkpoint.rs#L100-L200)

`CheckpointStore::open` 创建根目录，`path_for` 用 `safe_name` 生成 `<safe>.json`，`record` 先写 `.json.tmp` 再 `rename` 实现原子更新，`append_step` 拉取—追加—重写。`list_interrupted` 基于 `INTERRUPTED_STATUSES` 白名单筛选。注意 `paused_for_rollback` 仅在 checkpoint 已存在时才返回 `Some`，不存在时返回 `None`，杜绝伪造回滚点。

**小节来源**
- [core/src/agent/task_checkpoint.rs:1-200](file://core/src/agent/task_checkpoint.rs#L1-L200)

### store.rs 的增量写入与 WAL 行为

`store` 模块由 `mod.rs` 导出 persona 相关能力。结合 `task_checkpoint.rs` 的实现，增量写入策略是：以任务为单位一个 JSON 文件，每次变更通过 `record` 的全量序列化 + `rename` 原子替换，`append_step` 内部做 read‑modify‑write 三步。WAL 语义体现在临时文件名 `.json.tmp` 上：崩溃不会留下半份文件，重启 `get` 失败返回 `None`，`list_all` 也跳过损坏条目，因此**损坏不等于恢复阻塞**。`--continue` / `--resume` 走的是「列出中断项 → 重建状态 → 继续执行」而非重放。

**小节来源**
- [core/src/agent/task_checkpoint.rs:1-200](file://core/src/agent/task_checkpoint.rs#L1-L200)

### 资源画像、可观测埋点、前缀作用域与 trellis

- **资源画像**：`profile::auto_profile` / `apply_auto_profile` / `Persona` 从对话/代码风格历史做纯词法统计抽取 `role`/`tone`/`expertise`，调用 `detect_role` 对比 ROLE_SIGNALS、`detect_tone` 统计礼貌词/感叹号/句长分布、专长领域匹配 EXPERTISE_SIGNALS。
- **可观测埋点**：`obs::CompressionReport` 把 `ToolCacheStats`、doom-loop 命中次数、`truncated_chars`、`spooled`、`read_stubs` 汇聚一处；`is_empty` 判断有无上报，`to_json` 只输出有值的键。
- **前缀作用域**：`prefix_scope::SharedPrefixCache::observe(messages, family)` 先算 `stable_prefix_key(messages)` 再查/注 `PrefixCache`，同 agent 多轮与 team 内成员天然共享命中。
- **trellis**：`trellis_wait_all` / `trellis_wait_any` 以 EventBus 订阅 `**.tool_result`，配合初始快照与 `bus.history_all()` 回放，保证「subscribe 前后事件已完成」的窗口不被丢失；无 Bus 时回退到 `SubAgentManager.wait_for` 广播路径。

```mermaid
flowchart LR
    Hist["对话/代码历史"] --> Profile["profile.auto_profile"]
    Profile --> Persona["Persona(role,tone,expertise)"]
    Persona --> Prompt["系统提示词注入"]

    Cache["ToolCacheStats"] --> Obs["CompressionReport.to_json"]
    Doom["Doom-loop 命中"] --> Obs
    Trunc["中间截断"] --> Obs
    Spool["落盘留底"] --> Obs
    Stub["read_file 存根"] --> Obs

    Msg["System 段消息"] --> Key["stable_prefix_key"]
    Key --> Prefix["PrefixCache.note_prefix"]

    EventBus["EventBus 订阅 **.tool_result"] --> Wait["trellis_wait_all/wait_any"]
    Manager["SubAgentManager"] --> Wait
```

**图源**
- [core/src/agent/profile.rs:1-200](file://core/src/agent/profile.rs#L1-L200)
- [core/src/agent/obs.rs:1-184](file://core/src/agent/obs.rs#L1-L184)
- [core/src/agent/prefix_scope.rs:1-148](file://core/src/agent/prefix_scope.rs#L1-L148)
- [core/src/agent/trellis.rs:1-200](file://core/src/agent/trellis.rs#L1-L200)

## 依赖关系分析

`mod.rs` 是唯一的对外门面，集中 re-export：`AgentRuntime`、`AgentState`、`SessionContext`、`Message`、`StreamAggregator`、`AgentEvent`、`ToolCall`、`ToolCycle`、`ToolResult`、`CircuitBreaker`、`SubAgent`、`TeamMember`、`SubAgentStatus`、`Treli sDone` 等。这意味着任意上层都只能通过这条窄口获得 Agent 能力，便于版本治理与审计。

模块间的直接依赖如下：

```mermaid
graph LR
    runtime["runtime.rs"] --> stream_loop["stream_loop.rs"]
    runtime --> tool_cycle["tool_cycle.rs"]
    stream_loop --> tool_cycle
    stream_loop --> task_checkpoint["task_checkpoint.rs"]
    stream_loop --> budget_policy["budget_policy.rs"]
    stream_loop --> retry_guard["retry_guard.rs"]
    runtime --> prefix_scope["prefix_scope.rs"]
    runtime --> obs["obs.rs"]
    runtime --> profile["profile.rs"]
    trellis["trellis.rs"] --> runtime
    trellis --> subagent["subagent.rs"]
    tool_cycle --> timeout_resolver["timeout_resolver.rs"]
    tool_cycle --> tool_cache["tool_cache.rs"]
    tool_cycle --> tool_compress["tool_compress.rs"]
    network_recovery["network_recovery.rs"] --> model_error["model/error_taxonomy"]
```

**图源**
- [core/src/agent/mod.rs:1-74](file://core/src/agent/mod.rs#L1-L74)
- [core/src/agent/runtime.rs:1-60](file://core/src/agent/runtime.rs#L1-L60)
- [core/src/agent/stream_loop.rs:1-60](file://core/src/agent/stream_loop.rs#L1-L60)

**小节来源**
- [core/src/agent/mod.rs:1-74](file://core/src/agent/mod.rs#L1-L74)

## 性能考虑

- **KV 前缀复用**：`prefix_scope` 让 system 段相同的 team 成员与同 agent 多轮请求共享 `PrefixCache`，`prefix_hits` 单调上升，块级复用显著降低首包延迟。
- **真流式零缓冲**：`StreamAggregator::push` 对正文「收到即转发」，不加队列、不改写；`Thinking` 与正文分离，避免污染输出。
- **O(1) 完成判定**：`trellis` 用 `HashSet` + 原子计数器，完成一次就 remove，不再 `O(N)` 扫描；`EventBus` 历史回放作为双保险。
- **确定性去重**：`compression_report` 只做汇总，命中率派生自 `hit_rate()`；重复判定只在完整行级别进行，空行不参与，避免段落间误杀。
- **并发闸门**：默认 8、上限 64，不足并发时拆波执行但整轮超时按波数放大，防止长任务误判超时。

[本节为通用性能指导，不直接分析具体文件]

## 故障排查指南

### 事件丢失

现象：前端收不到 `StepFinish` 或 `ToolResult` 与 `ToolCall` 无法精确配对。

排查要点：
1. `AgentEvent::ToolResult.id` 应与对应 `ToolCall.id` 一致，不要再用「工具名 + 时钟」猜测身份。检查上游是否在 `ToolCall` 阶段已经拿到 id（`id: Option<String>`）。
2. 确认 `StreamAggregator::push` 没有把正文误写入 thinking：thinking 只进 `thinking`，正文走 `content`；若 `chunk.thinking` 与 `content` 同时存在，二者并行累积。
3. 若事件在 `Done` 之前消失，优先看 `Truncated::omitted_chars` 与 `CompressionReport.truncated_chars`，确认是否是中间截断导致的“看起来丢失”。

**小节来源**
- [core/src/agent/stream_loop.rs:120-250](file://core/src/agent/stream_loop.rs#L120-L250)
- [core/src/agent/obs.rs:1-184](file://core/src/agent/obs.rs#L1-L184)

### 预算耗尽

现象：链路提前终止，抛出 `BudgetExhausted` 而非 `Done`。

排查要点：
1. 查看事件中的 `kind` / `limit` / `used` / `remaining` / `reason` / `can_continue`，前者决定是否允许点「继续执行」。
2. 核对 `MAX_TOOL_ROUNDS`、`MAX_STEP_SECS`、`MAX_RUN_SECS`、`MAX_RETRIES` 是否被 `MARGUERITE_SUBAGENT_MAX_CONCURRENT`、`MARGUERITE_TEAM_RUN_TIMEOUT_SECS` 覆盖。
3. 若轮数未到但单步超时频繁，检查 `timeout_explicit` 与 `timeout_source` 日志，确认是否被 `MAX_STEP_SECS` 钳制或模型声明未被尊重。

**小节来源**
- [core/src/agent/budget_policy.rs:1-200](file://core/src/agent/budget_policy.rs#L1-L200)
- [core/src/agent/tool_cycle.rs:60-180](file://core/src/agent/tool_cycle.rs#L60-L180)

### 工具死锁

现象：同一工具反复调用、输出停滞。

排查要点：
1. 先看 `DoomLoop { tool, repeats }`，阈值是 3；若已到 `DOOM_LOOP_ABORT = 5` 则会中止回路。
2. 检查 `output_suppressed` 的 `repeated_line` 与 `suppressed_line`，这是退化输出的确凿证据。
3. 若是 MCP 工具冷启动慢，确认 `backend_tier_timeout` 的下限已应用到 60s；长命令应命中 900s。
4. 若是同一编辑工具连续调用 3 次是预期轨迹（单工具锚定面），属于已知场景，不应被误杀。

**小节来源**
- [core/src/agent/stream_loop.rs:60-140](file://core/src/agent/stream_loop.rs#L60-L140)
- [core/src/agent/tool_cycle.rs:120-260](file://core/src/agent/tool_cycle.rs#L120-L260)

### checkpoint 恢复异常

现象：`--continue` / `--resume` 后状态不符或报 `TASK_REPLAY_UNSUPPORTED`。

排查要点：
1. `checkpoints/` 目录下文件是否为 `<safe_name>.json`，是否存在同名 `.tmp` 残留（未完成的重命名说明上次崩溃）。
2. 读取失败时 `get` 返回 `None` 而非抛错，因此「损坏 ≠ 卡住」——若整体恢复失败，请检查磁盘权限与路径是否正确落到 `Config::data_dir().join("checkpoints")`。
3. 一期**不支持重放**，`queued_for_replay` 仍在 `INTERRUPTED_STATUSES` 里表示「仍在飞」，不会产生可重发的原始输入；恢复只能靠 `abandon` 放弃后重新开始。
4. 熔断暂停态 `paused_for_rollback` 在 checkpoint 不存在时返回 `None`，不要把它当成已存在的中断任务。

**小节来源**
- [core/src/agent/task_checkpoint.rs:1-200](file://core/src/agent/task_checkpoint.rs#L1-L200)

### 预算耗尽与重试冲突

现象：网络抖动后整轮被重复请求，却出现工具已执行过的副作用。

排查要点：
1. 确保所有重试路径都经过 `retry_guard::model_round_retry`；只要 `executed_results > 0` 即返回 `BlockedByExecutedResults`。
2. 若看到 `tool_calls_parsed` 阻止重试，说明本轮已经解析出调用但未执行，重发会造成 id/参数漂移。
3. 网络类错误才走 `network_recovery` 的指数退避，`AUTH_FAILED` / `Quota` / `RefusedByPolicy` 必须立刻失败，否则会无限等待。

**小节来源**
- [core/src/agent/retry_guard.rs:1-84](file://core/src/agent/retry_guard.rs#L1-L84)
- [core/src/agent/network_recovery.rs:1-200](file://core/src/agent/network_recovery.rs#L1-L200)

### 观察指标速查

| 指标 | 位置 | 含义 |
|---|---|---|
| `tool_cache.lookups/hits/misses/puts` | `obs::CompressionReport::tool_cache` | 工具结果复命情况 |
| `doom_repeats` | `obs::CompressionReport::doom_repeats` | 同参重复被识别的次数 |
| `truncated_chars` | `obs::CompressionReport::truncated_chars` | 中间截断累计省掉的字符数 |
| `spooled` | `obs::CompressionReport::spooled` | 大输出落盘留底的条数 |
| `read_stubs` | `obs::CompressionReport::read_stubs` | `read_file` 未改动存根次数 |
| `prefix_hits` | `prefix_scope::SharedPrefixCache` | 稳定前缀 KV 命中数 |
| `timeout_source` | `tool_cycle::ToolCall` | 最终由哪一层决定超时，排障必填 |
| `approval` | `stream_loop::AgentEvent` | 直驱高自主工具的审批裁决 |

[本节为操作层面指引，不直接分析具体文件]

## 结论

Agent 运行时子系统以「状态机 + 事件流 + 工具循环 + 断点」为主线，把原本散落的超时、预算、重试、KV 复用、观测口径收拢为可回归的不变量：

- 状态机只有 6 个显式值，`Ready` 承担等待输入的职责，`pending`/`planning` 并非当前枚举成员。
- `AgentEvent` 是契约型事件，`ToolResult.id` 与 `ToolCall.id` 精确配对，`Done.truncated` 如实标记协议终止缺失。
- `ToolCall` 的超时解析链优先级明确且被日志标注来源，`Timeout` 与 `Error` 分离，`ToolCycle` 用 `Semaphore` 收敛并发。
- `CheckpointStore` 用 tmp+rename 保证原子性，`INTERRUPTED_STATUSES` 定义「仍在飞」，`queued_for_replay` 不等同可重放。
- `NetworkRecovery` 只做传输层瞬时故障的指数退避，其它错误立即失败；`RetryGuard` 以纯函数固定副作用安全边界的重试条件。
- `CompressionReport` / `SharedPrefixCache` / `Persona` / `TrellisDone` 共同补齐画像、观测、缓存复用与高效等待四类横切能力。

对于使用者而言，最关键的一行原则是：**一切不可预期的行为都应变成可观测的事件或可查询的字段**（`code`、`timeout_source`、`approval`、`reason`、`partial_text`），而不是静默吞掉。这既是排查的第一抓手，也是后续持续演进的最小成本基础。