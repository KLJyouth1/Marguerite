# Work 模式 → OPC（一人公司）演进设计

> 日期：2026-12-08
> 状态：**设计稿**。本文「目标」段落为规划；现有实现只按代码原文描述并逐条附路径。
> 范围：桌面端 Work 工作台（代码内 id `office`，见 §1）朝 OPC 方向演进。**不修改 `pyengine/`、不引入新的第三方运行时。**
> 关联：[三模式外壳 PRD](../prd/2026-11-23-workspace-shell-three-modes.md)、[Code/Work 双工作台设计](2026-11-25-code-work-modes.md)、[协作模型审计](../architecture/2026-11-07-collaboration-model.md)
> 外部证据：`artifacts/research-workmode/*.md`（本机工作记录，不随仓库发布）

## 0. 口径

- 【事实】= 静态读到代码正文，附仓库相对路径。
- 【推断】= 基于事实的判断，未运行验证。
- 【未核实】= 查不到、被登录墙挡住、或读数自相矛盾。
- 本文不写 benchmark 数字。所有「快 / 省 / 稳」只给**判据怎么测**。
- 外部星数一律取 GitHub REST API 实测值（2026-12-08），不取博客转述值。

## 1. 命名合并：Work 与 office 是同一个东西，坏在命名

### 1.1 事实

【事实】`webui/src/stores/workspaceMode.ts:1-39` 的 A-08 变更（2026-11-30）把两套并行的模式系统统一为一套：
`marguerite.workspaceMode.v1`（`megvideo|work|code`）→ `marguerite.modes.mode.v1`（`video|office|coding|home`），
映射 `megvideo→video` / `work→office` / `code→coding`。

该文件自己的注释写明：

> 「映射按工作台而非按名字：旧 Work 工作台（task / sessions / skills / cron / knowledge）在 `office` id 下保留它的路由与条目——**它是统一名字下的同一个面，不是 OfficeStudio 文档面**。」

同一注释也承认 follow-up 未做：「consumers 仍说旧 id……`WorkspaceModeSwitcher.vue`（硬编码 MODE_LABELS）、`WorkspaceModeRail.vue`（cta 分支）、`stores/workspaceMode.test.ts`（断言旧 id 与旧键）」，且「标签键本批故意留在旧值上，以免凭空发明 i18n 键」。

### 1.2 现在坏在三处

| # | 症状 | 证据 |
|---|---|---|
| 1 | `office` 一名两义 | `webui/src/locales/*.json` 的 `office` 命名空间 = 「Office 文档（PPT / Word / Excel）」能力包；外壳模式 id `office` = Work 工作台（落地 `/task`） |
| 2 | 展示名与语义相反 | `WorkspaceModeSwitcher.vue:33` 硬编码 `office: 'Office'`；而 `workspaceMode.ts` 里它的 `labelKey` 是 `workspace.mode.work` |
| 3 | 移动端同步 | `mobile/android/.../ui/Modes.kt:78` `OFFICE("office")`，prefs 键 `work_mode` 存同一值 |

### 1.3 决策：外壳模式 id 从 `office` 改回 `work`

理由：

1. OPC 的核心是「工作」——数字员工、遥控指挥、Bot 汇报、任务交付，没有一样是「办公文档」语义。
2. `office` 这个 id 现在必须靠注释解释「它不是 OfficeStudio」，这本身就是命名失败的信号。
3. A-08 把改名标为未做的 follow-up，现在正是做它的时候。

**不做的事**：不改 `OfficeStudio.vue`、不改 `office` 文档能力包、不改 `locales` 的 `office` 命名空间——那两个保持原名，与模式 id 彻底分名。

### 1.4 迁移面（可回滚）

| 位置 | 改动 |
|---|---|
| `webui/src/components/marguerite/tokens.ts:21` | `ModeId` 的 `'office'` → `'work'` |
| `webui/src/stores/workspaceMode.ts` | `LEGACY_MODE_MAP` 的 `work→office` 变恒等；新增 `office→work` 归一化（读新键时） |
| `webui/src/components/workspace/WorkspaceModeSwitcher.vue:33` | `office: 'Office'` → `work: 'Work'`（或改用 `labelKey`，消除硬编码） |
| `webui/src/components/workspace/WorkspaceModeRail.vue:57` | CTA 分支 `mode.value.id === 'office'` → `'work'` |
| `webui/src/composables/useMallowPet.ts:74` | `MALLOW_PET_MODES` 同步 |
| `webui/src/locales/{zh-Hans,en,ja,fr,es,de}.json` | `workspace.mode.work` / `workShort` 标签值统一为「工作台 / Work」（键名不变） |
| `mobile/android/.../ui/Modes.kt:78` | `OFFICE("office")` → `WORK("work")`；读 prefs 时接受旧值 `office` |
| `webui/e2e/pet.spec.ts:151`、`stores/workspaceMode.test.ts` | 断言同步 |

**兼容性判据**：旧键 `marguerite.workspaceMode.v1` 存 `work` 的用户迁移后仍是 `work`；新键存 `office` 的用户归一化为 `work`；手机 prefs 存 `office` 的用户读到 `work` 且不丢模式。三条各写一条断言。

---

## 2. 现状地基（已核验，全部为【事实】）

### 2.1 Bot / 岗位 / 记忆隔离

| 能力 | 位置 | 真实边界 |
|---|---|---|
| bot 一等实体 | `core/src/bot/mod.rs`（144 行） | `sessions` / `long_term_memory` / `short_term_sessions` / `experience_ledger` / `reminders` 全部带 `agent_id`；`RecallScope` 保证「bot 只看自己的 + NULL 旧数据」；工作区 `data_dir/workspaces/<bot>` 经 `safe_resolve` 组件级校验 |
| Agent 档案 | `core/src/agent/store.rs:22-46` `AgentRecord{id,name,description,tools,skills,system_prompt,workspace,agent_dir,enabled,is_builtin,model}` | **无 owner、无汇报对象、无排班、无状态机、无跨会话长期身份** |
| 岗位 | `core/src/agent/personas/*.md`、`core/src/agent/contracts/delivery_squad.json`、`core/src/agent/team_contract.rs:28-45`（`TeamContract`/`SeatContract`）、`core/src/agent/expertise.rs:26-45`（`ExpertProfile`）、`core/src/agent/role_context.rs`、`core/src/team/routing.rs:13-35`（`RoleKind = Lead/Worker/Reviewer/SwarmNode`）、`core/src/team/role_match.rs` | 角色已建模，但没有「员工」的生命周期 |

### 2.2 多 Bot 协作内核（默认关闭）

`core/src/team/mod.rs:1-40`：默认关闭，由 `MARGUERITE_TEAM_KERNEL` 稳定分桶灰度；关闭时**不进入任何编队代码**，原 dispatch 路径逐字节不变。

| 模块 | 能力 |
|---|---|
| `formation.rs` | 编队编译，同输入逐字节同输出；子体数/宽度由策略算 |
| `routing.rs` | 主控只规划/裁决/验收；子体按领地；蜂群只读 |
| `dag.rs` / `executor.rs` / `real_executor.rs` | 依赖、策略宽度、领地互斥、失败隔离、可取消 |
| `budget.rs` | 份额分配、闲置返还、`ExpansionPolicy` 扩容挂点 |
| `stop.rs` | 止损：同调用重复 3 次 / 连续 3 轮无变化 / 审批被拒重试 |
| `debate.rs`（977 行） | **裁决型辩论**：角色评分冲突、预算冲突；2 轮 / 256 token 每轮 / 768 总量 / 20s 墙钟；超限按既定优先级回退并写 `fallbackReason` |
| `group.rs` | 星型群聊 + `Handoff` 四件（目标/输出格式/工具边界/预算） |
| `audit.rs` | 每个决策产出结构化理由事件 |

**关键区分**：`debate` 是**裁决**（选角色 / 选并行宽度），不是**讨论**（多轮交换立场直到共识）。`group` 状态**仅进程内存，重启清空**（`core/src/gateway/group.rs:24`）。

### 2.3 编排 / 长任务 / 定时

| 能力 | 位置 |
|---|---|
| 编排 dispatcher | `core/src/orchestration/mod.rs`（9268 行），自动选 Solo / 双领队 / 专家团队 / 集群 |
| DAG + 检查点 | `core/src/orchestration/dag.rs`、`task_state.rs`（`blocked_on` / `parallel_batches()` 拓扑分层 / `save_checkpoint()` / `note_usage()`） |
| 成员看板 | `core/src/orchestration/member_registry.rs`：有界内存投影 + 结构性落盘 `activity/team-<session>.json`；逐帧 `tool_call` **不**写盘 |
| 子智能体 | `core/src/agent/subagent.rs`（4297 行）+ `core/src/harness/subagent.rs`：Semaphore 并发闸门、独立预算、sidechain 转录 |
| 工作流 | `core/src/workflow/mod.rs`、`ralph.rs` |
| 计划/步骤 | `core/src/plan/{mod,runner,checkpoint,approval}.rs`；RPC `plans.resume` / `plans.parallel.run` |
| 断点续跑 | 任务级 `agent/task_checkpoint.rs`（**`tasks.checkpoint.replay` 明确返回 `TASK_REPLAY_UNSUPPORTED`**，只存 session_id + 80 字标题）；回合级 `agent/turn_checkpoint.rs`（转录 + pending tool call + 副作用 fence CAS）；步骤级 `plan/checkpoint.rs` |
| 长任务台账 | `core/src/automation/long_running.rs`、`core/src/gateway/long_running.rs`、`core/src/harness/liveness.rs`（`run.liveness.*` / `run.control` retry·reassign·terminate / `run.selfcheck`） |
| 队列 | `core/src/persistence/task_queue.rs`、`core/src/automation/task_queue.rs`、`core/src/gateway/queue_rpc.rs` |
| 定时 | `core/src/automation/cron.rs`（5 段 cron，最小间隔 10 分钟）、`core/src/schedule/mod.rs`（after/at/every，SQLite，错过只补一次） |
| 事件触发 | **Rust 网关无入站 webhook**（全仓 `grep webhook core/src` 只命中注释与脱敏正则） |

### 2.4 通信 / 交接

| 能力 | 位置 | 边界 |
|---|---|---|
| 团队信箱 | `core/src/agent/team.rs:71-115` `Mailbox`（定向 + 广播 + `peek_for` / `drain_for`） | **单次 run 内的内存件**，不是跨任务黑板 |
| 结构化交接 | `core/src/team/group.rs:246-276` `Handoff` | 四件齐，但状态不落盘 |
| A2A 信封 | `core/src/gateway/a2a.rs:1-30` `A2aEnvelope{from,to,payload}`，拒自寻址 | **只有信封与校验，无传输**（头注释自述「传输由后续阶段接线」） |
| 事件总线 | `core/src/events/bus.rs`（含 history replay）、`core/src/events/envelope.rs`（`trace_id`） | 进程内 |
| 多人协作原语 | `core/src/collab/{auth,collab_session,conflict,crdt,gateway,presence,session,workspace}.rs` | 未接成跨机共享链路 |

### 2.5 审批

| 能力 | 位置 |
|---|---|
| 注册表 | `core/src/guard/approval_registry.rs:1-45`（`id → Arc<ApprovalGate>`，三条裁决链路） |
| REST | `core/src/gateway/approvals.rs`（`GET /api/approvals`、`POST /api/approvals/resolve`；`:575` `origin_allowed` 同源校验；`:694` 只接受回环同源） |
| 升级确认 | `core/src/gateway/escalation_rpc.rs`（`escalation.ack` / `escalation.pending`） |
| 危险分级 | `core/src/gateway/devices.rs`（L0 只读 / L1 安全写 / L2 需审批 / L3 物理动作，未批准 fail-closed） |
| 无人值守 | `core/src/agent/tool_cycle.rs:649,689`、`core/src/guard/approval_policy.rs:196` |
| 侧车 IM 远程审批 | `pyengine/src/opensquilla/channels/approval_prompt.py:1-35`（短 base32 码 + `/approve` `/deny` + 飞书卡片动作，code→approval_id 落 SQLite） |

**缺口**：**手机 App 侧无审批通道**。

### 2.6 远程 / 移动端

| 能力 | 位置 | 状态 |
|---|---|---|
| 配对码 | `core/src/node/mod.rs` | 6 位，字母表刻意去掉 `I O 0 1`；5 分钟 TTL；一次性；`MAX_PENDING_PAIRINGS=8`；`MAX_DEVICES=16` |
| 设备令牌 | 同上 | 只存 SHA-256，明文仅兑换当场返回一次 |
| 作用域 | `core/src/node/mod.rs:63-73` | `Observe ⊂ Interact ⊂ Command`，`DEFAULT_SCOPES=[Observe]` |
| 作用域升级 | `NodeRegistry::upgrade()` `:469` | **域逻辑完整、测试齐全，但生产代码零调用，且无对应 RPC** |
| 局域网闸门 | `decide_bind()` `:580` | **三重与（显式 opt-in ∧ 有未撤销设备 ∧ RFC1918）写好了，零生产调用** |
| 网关绑定 | `core/src/gateway/server.rs:510` | `TcpListener::bind(("127.0.0.1", port))`，仅回环 |
| 手机 REST | `core/src/gateway/phone.rs` | `POST /api/phone/redeem|progress|revoke` + `GET /phone`；只收 `Authorization: Bearer`；主令牌**不能**驱动 |
| 桌面 RPC | `core/src/gateway/methods.rs:1210-1212` | `node.pairing.issue` / `node.devices.list` / `node.device.revoke` |
| `/ws` 鉴权 | `core/src/gateway/server.rs:1283-1290` | **只校验网关主令牌**；设备令牌发起连接预期 UNAUTHORIZED |
| 手机端自述 | `mobile/android/.../Rpc.kt:9-22` | 「设备令牌只在 `/api/phone/` 前缀有效……预期收到 UNAUTHORIZED——这不是 bug，是要如实展示的服务端缺口」 |
| 通知 | `core/src/gateway/task_ball.rs` | 进程内 `Mutex<Vec<Notification>>`，**无外发**；手机靠 `/api/phone/progress` 轮询 |

### 2.7 可观测性

| 能力 | 位置 |
|---|---|
| 审计 | `core/src/audit_store/mod.rs`（append-only SQLite + SHA-256 哈希链，`GENESIS_HASH`）；`export.rs`；`airgap.rs` |
| 运行台账 | `core/src/harness/ledger.rs`（`session_id → run_id → item`，trigger 拒 UPDATE/DELETE，`replay_digest` 确定性回放摘要） |
| 工具副作用账本 | `core/src/tools/reliability`、`core/src/gateway/ledger.rs` |
| 事件/轨迹 | `core/src/events/envelope.rs`（`EventType` 全量 + `trace_id`）；`core/src/events/bus.rs` |
| 回放 | `sessions.replay`、`harness.ledger.replay`、`core/src/tactics/replay.rs` |
| 脱敏 | `core/src/observability/redact.rs` |

**缺口**：无 `trajectory` 模块；`docs/architecture/2026-11-07-collaboration-model.md` 自述「审计只能部分还原」，缺 `trace_id/run_id` 串起人/设备/Agent/任务/工具/审批/产物的统一视图。

### 2.8 现成但未接线的资产

- **`workbench/backend/marguerite_workbench/task_board.py:1-30`**：智能体协作看板「提交 → 领取 → 交付 → 验收」四态 + 独占领取 + 派专家 + 跑 agentloop，JSON 落盘。**未接 Rust 网关与桌面壳**——这是多 Bot 协作最现成的领域模型。
- **`core/src/gateway/team.rs:95-130` `EXPERT_ROSTERS`**：已把 workbench 的 8 个专家团镜像进 Rust，说明两边本就在往一起走。

### 2.9 前端现状

| 视图 | 状态 |
|---|---|
| `/team-board`（`TeamBoardView.vue` + `useTeamBoard.ts` + `teamBoardKanban.ts`） | **已接线**，`team.members` 的唯一消费点，grid/kanban 双视图 |
| `/task`（`TaskWorkspaceView.vue`） | 只显示步骤与交付物；`2026-11-25-code-work-modes.md` 自述「不显示谁在做、做到哪」 |
| `features/formation/`（FormationView / FormationDock / GroupPanel） | 单次 run 的只读投影，不能发起多轮讨论、不能插话、不能看议题 |

---

## 3. 目标架构：OPC 工作台

### 3.1 一句话

**Work 模式从「一个人的交付面」变成「一个人的公司」：Bot 有身份、有岗位、有汇报线、有预算；Bot 之间先讨论出书面共识再开工；实现者不得自验；人通过手机遥控指挥与拍板；Bot 主动汇报但只推两类消息。**

### 3.2 分层

```text
┌─────────────────────────────────────────────────────────────┐
│ 控制面（人）                                                  │
│  桌面：持久 review 面（汇报三车道 / 讨论议题 / 验收台）          │
│  手机：通知 + 审批 + 派工 + 停止（不做功能对等）                 │
└───────────────┬─────────────────────────┬───────────────────┘
                │ 设备令牌 + NodeScope      │ 主令牌
┌───────────────▼─────────────────────────▼───────────────────┐
│ 治理面（协议层强制，不靠 prompt 请求）                          │
│  审批注册表（状态存服务侧）· 预算账本 · 止损 · 审计哈希链         │
│  独立验收（实现者 ≠ 验收者）· 无证据不得通过 · 外部动作需审批      │
└───────────────┬─────────────────────────────────────────────┘
┌───────────────▼─────────────────────────────────────────────┐
│ 协作面                                                       │
│  讨论（持久议题 → consensus brief → 派工）                     │
│  黑板（跨任务持久）· 交接（Handoff 四件）· A2A 委派             │
└───────────────┬─────────────────────────────────────────────┘
┌───────────────▼─────────────────────────────────────────────┐
│ 执行面（Bot）                                                │
│  生命周期状态机 · 岗位 · 排班 · 记忆隔离 · 工作区隔离            │
│  编队内核（formation/routing/dag/executor/budget/stop）       │
└─────────────────────────────────────────────────────────────┘
```

### 3.3 数据模型增量

#### 3.3.1 Bot 生命周期（扩 `AgentRecord`）

```rust
// core/src/bot/lifecycle.rs（新增）
pub enum BotState {
    Draft,        // 已创建未上岗
    OnDuty,      // 在岗待命
    Working,     // 执行中
    Reporting,   // 汇报中（产出 digest）
    Suspended,   // 被人工暂停
    Retired,     // 下岗（保留历史与记忆）
}

pub struct BotLedger {
    bot_id: String,
    state: BotState,
    reports_to: Option<String>,   // 汇报对象（另一个 bot 或人）
    seat: Option<String>,          // SeatContract id
    schedule: Option<String>,      // cron 表达式
    budget_monthly_tokens: Option<u64>,
    spent_monthly_tokens: u64,
    last_state_change_ms: i64,
}
```

**纪律**：
- 状态迁移必须写审计事件（`bot.state.changed`，带 from/to/reason）。
- 预算撞顶即停，且写 `bot.budget.exhausted`；**不得**静默降级或继续。
- `Retired` 的 Bot 保留记忆与审计，不再接受派工。
- `AgentRecord` 现有字段一个不删；新增字段全部可空，旧数据零迁移成本。

#### 3.3.2 讨论与共识

```rust
// core/src/team/discussion.rs（新增）
pub struct Discussion {
    id: String,
    topic: String,
    participants: Vec<String>,     // bot_id
    state: DiscussionState,        // Open | Converged | Escalated | Abandoned
    rounds: Vec<DiscussionRound>,  // 每轮：发言者 + 立场 + 依据
    brief: Option<ConsensusBrief>, // 收敛后才有
}

pub struct ConsensusBrief {
    goal: String,
    boundaries: Vec<String>,      // 不做什么
    inputs: Vec<String>,
    deliverables: Vec<String>,
    acceptance: Vec<String>,      // 验收标准
    file_ownership: Vec<(String, String)>, // (路径模式, bot_id)
    report_format: String,
    approved_by: Option<String>,  // 人或上级 bot；未批准不得派工
}
```

**纪律**：
- **无 `approved_by` 的 brief 不得派工**（协议层拦截，不是 prompt 请求）。
- 讨论状态**必须落库**（当前 `group` 只在内存，重启即丢）。
- 升级条件：谈不拢或触碰硬限制 → `Escalated`，交人拍板。

#### 3.3.3 黑板

```rust
// core/src/team/blackboard.rs（新增）
pub struct BlackboardEntry {
    id: String,
    key: String,
    value: Value,
    author_bot: String,
    scope: BlackboardScope,   // Team | Bot(String) | Run(String)
    supersedes: Option<String>, // 显式取代，不是覆盖
    created_ms: i64,
}
```

**纪律**：
- 沿用仓库既有纪律「supersession 显式取代而不是覆盖」（与 `docs/prd/2026-11-23-workspace-shell-three-modes.md` §2.3 的编译式知识同一条）。
- 黑板是 `Mailbox` 的**持久**对应物：Mailbox 管单次 run 内的唤醒，黑板管跨 run 的共享事实。
- 检索顺序：先按 key 精确取，再 BM25，最后才让模型读——不为每次读取花 token。

#### 3.3.4 汇报

```rust
// core/src/automation/report.rs（扩展）
pub struct Digest {
    id: String,
    bot_id: String,
    lane: DigestLane,   // Now | Next | Ambient
    title: String,
    body: String,
    recommended_action: Option<String>, // 卡片必须带推荐动作
    reasoning: String,                   // 以及为什么
    requires_decision: bool,             // true 才触发推送
    created_ms: i64,
    read_at_ms: Option<i64>,
}
```

**纪律**：
- `Now` 车道**最多一条**（唯一最需注意的事）。
- 只有两类触发推送：`requires_decision = true`（需要你拍板）、长任务完成。**全部进度推送 = 全部噪音**。
- 桌面是持久 review 面；手机是通知与审批通道，**不做功能对等**。

### 3.4 接口面增量

| RPC / 端点 | 用途 | 鉴权 |
|---|---|---|
| `node.device.upgrade` | 升级/降级设备作用域（`upgrade()` 的生产入口） | 主令牌 |
| `bots.list` / `bots.get` / `bots.set_state` | 花名册与生命周期 | 主令牌 |
| `bots.budget.set` | 月度预算 | 主令牌 |
| `discussion.create` / `.turn` / `.converge` / `.approve` | 讨论与共识 | 主令牌 |
| `blackboard.get` / `.put` / `.supersede` | 持久黑板 | 主令牌 |
| `digest.list` / `.ack` | 汇报三车道 | 主令牌 + `Command` 设备令牌（只读 ack） |
| `POST /api/phone/command` | 手机派工（受限动作白名单） | 设备令牌 + `Command` |
| `POST /api/phone/approve` | 手机审批（HTTP 202 + review URL + 轮询） | 设备令牌 + `Interact` |
| `GET /api/phone/digests` | 手机看汇报 | 设备令牌 + `Observe` |
| `GET /api/phone/health` | 链路健康（**失败给真实原因，不做假「在线」**） | 设备令牌 + `Observe` |

**`/ws` 设备令牌路径**：`server.rs` 握手在主令牌校验失败后，再查 `node::load_registry().authorize(token, need, now)`；按方法名映射所需作用域（`Observe` 只读方法 / `Interact` 审批与插话 / `Command` 派工与停止）。**作用域缺失返回 403 且写 `AccessDenied::ScopeMissing` 事件**，不返回 401（401 会让手机端清令牌，语义错误）。

### 3.5 遥控链路（把「活着」当需要主动维持的东西）

| 要求 | 落地 |
|---|---|
| 链路健康检查 | `GET /api/phone/health` 返回真实状态；手机端定期探测 |
| 主动重连 | 手机端指数退避 + 晨检式主动重连 |
| 断连主动告警 | 桌面端检测到设备 `last_seen_ms` 超阈值 → 写事件 + 在汇报 `Now` 车道出卡片 |
| 升级不静默断链 | 网关重启/升级前写 `gateway.draining` 事件并让手机端看到「正在重启」而非「已断开」 |
| 配对带校验 | 地址校验 + token 一致性校验 + 设备审批步骤；失败给**真实可操作原因** |
| 角色分级 | viewer / operator；**权限模式不允许从手机选 bypass** |
| 硬边界明示 | 密码 / 登录 / 付款 / 系统确认框 / 扫码登录 **必须人来** |
| 局域网监听 | `decide_bind()` 接第二监听器：opt-in ∧ 有未撤销设备 ∧ RFC1918；`0.0.0.0` 与公网 IP 一律拒 |

**通知通道**（回环网关 vs 公网回调冲突，见 §4）：优先 Telegram 长轮询（唯一免公网 HTTPS），备选自建出网桥接（cloudflared / Tailscale）与邮件通道。**无论选哪条，都必须自建发送队列 + 限流器 + 统计日志**（IM 有 20 条/分钟硬顶，付费买不到）。

---

## 4. 外部证据与设计取舍

> 三份调研报告已全部回收，均在 `artifacts/research-workmode/`（该目录被 `.gitignore` 整目录忽略、不随仓库发布，本节因此把关键证据连同来源链接内联，不让读者依赖一个 clone 后不存在的文件）：
>
> | 报告 | 字节 / 行 | 覆盖 | 来源链接数 |
> |---|---|---|---|
> | `qoderwake.md` | 97,911 / 676 | QoderWake 本体 + 官方论坛一手抱怨 + 品类竞品 | 71 |
> | `highstar-multiagent.md` | 109,570 / 1,254 | 52 个高星仓库 GitHub API 实测 + 16 个深挖 | — |
> | `lowstar-and-competitors.md` | 108 KB / 901 | 低星新锐 + 遥控/汇报竞品 + A2A/MCP 协议 | 150 |
>
> **证据分级**：本节每条取舍都标 `【外部事实】`（附来源）或 `【推论】`（我的判断，非事实）。星数均为 **2026-12-08 GitHub API 单点实测**；报告内部存在的数据冲突与未核实项在 §4.6 如实列出，不做静默取舍。

### 4.1 采用什么

#### 4.1.1 遥控与设备权限

| 采用 | 依据 | 落到本设计的哪一处 |
|---|---|---|
| **手机 = 控制面、机器 = 执行面，且必须是同一个进程** | 【外部事实】`h4dex/opc-nexus`（244★ / MIT）为每个项目起回环端口 + 短期租约，调度与治理分离；该形态经竞品行为实测验证（低星报告 §D2） | §3.5 遥控链路；P0 不引入独立"遥控服务"进程 |
| **viewer / operator 两档角色 + 一次性配对码** | 【外部事实】`opc-nexus` 一次性配对码 + viewer/operator（低星报告 §A4）；QoderWake 官方移动端遥控 5 项能力 + 硬限制（[docs.qoder.cn/mobile/app/remote-control](https://docs.qoder.cn/mobile/app/remote-control)） | P0 设备角色；沿用现有 6 位配对码（字母表剔除 `I O 0 1`） |
| **手机端不允许选 bypass 权限模式** | 【外部事实】Claude Code 官方对移动端遥控的限制（低星报告 §E5） | §6 不做什么；`mobile/` DOM 不得出现 bypass 入口 |
| **"活着"是需要主动维持的东西：链路健康检查 + 主动重连 + 断连告警 + 升级不静默断链** | 【外部事实】断连是头号坑——某团队因桌面端自动升级静默切断链路，两天零产出（低星报告 §D3） | §3.5；P0 健康端点必须回**真实原因**而非 `online` |
| **配对失败给出真实可操作原因，不做假"在线"** | 【外部事实】`opc-nexus` 的 check failures 展示真实原因（低星报告 §A4）；"扫码即完成"式配对是 OpenClaw（2.2★）社区前三阻塞（token 不匹配 / 缺审批） | P0 判据：手机健康端点返回真实原因 |
| **移动端硬限制给具体数字** | 【外部事实】QoderWake 官方：输入 10 MiB / 5 文件、产物 100 MiB、同步 30 天 / 500 条（[同上](https://docs.qoder.cn/mobile/app/remote-control)） | P2 汇报面附件上限必须写死，不做"看起来能用但传不了" |

#### 4.1.2 汇报

| 采用 | 依据 | 落到本设计的哪一处 |
|---|---|---|
| **now / next / ambient 三车道 + 卡片附推荐动作与推理** | 【外部事实】`tomismeta/paperclip-aperture`（58★ / MIT），是"Bot 主动汇报"最成熟的开源设计（低星报告 §E2） | §3.3 digest；P2 |
| **推送只推两类：长任务完成、需要你拍板** | 【外部事实】Claude Code 官方口径（低星报告 §D2）；全部进度推送 = 全部噪音 | P2 推送触发条件 |
| **"漏跑"与"失败"必须同级可见** | 【外部事实】QoderWake 官方更新日志 0.3.5 把"定时任务到期未触发"的静默漏跑修成"到期补跑 + 生成可见失败记录"（[changelog.qoder.cn/qoderwake](https://changelog.qoder.cn/qoderwake)） | P2 定时任务；`digest` 必须能表达"该跑没跑" |
| **空闲 Bot 主动产出改进 / 机会 / 风险 / 教训** | 【外部事实】AgentPulse 的 Idea center「没有闲着的员工」；AgentPulse 是 PolyForm Noncommercial，**只借鉴交互形态，不复用代码**（低星报告 §E2、§E8） | P3 排班空闲态 |

#### 4.1.3 讨论与协作

| 采用 | 依据 | 落到本设计的哪一处 |
|---|---|---|
| **先讨论出书面 consensus brief，老板确认后才开工** | 【外部事实】AgentPulse 群聊质疑模糊需求 → 书面 brief → 一键确认（低星报告 §E3）；`claude-codex-handoff` 的 `PROTOCOL.md §12`：两 agent 先内部协商，谈不拢或触碰硬限制才升级给人 | P3 讨论议题 → consensus brief 闸门 |
| **并行隔离调研（broadcast 语义）：每个 Bot 独立产出、互不可见，防先发言者定调** | 【外部事实】AgentScope broadcast 模式（高星报告 §2.9）；`google-research/paper-orchestra`（2026 新项目）五专家分工、步骤 2/3 并行 | P3 讨论第一阶段强制 broadcast |
| **对抗角色 + 有权裁决者 + 记录分歧（不是意见平均）** | 【外部事实】`TauricResearch/TradingAgents`（125,754★）：并行调研 → 看涨/看跌对抗 → 研究经理裁决 → 三立场风控 → 组合经理批准。核心洞察是**拆对抗角色是为了规避 LLM 的调和倾向，价值来自硬流程约束而非换 persona prompt** | P3 讨论骨架；与现有 `team/debate.rs` 的关系见 §4.2.3 |
| **讨论轮数必须是显式配置项，默认不能是 1** | 【外部事实】TradingAgents `max_debate_rounds` **出厂默认 = 1**，每人只开一次口——宣传语里的"激烈辩论"出厂状态只够每人说一句话（高星报告 §6.3） | P3 讨论配置；默认 `rounds ≥ 2` |
| **收敛判据：动态停止，而不是跑满轮数** | 【外部事实】NeurIPS 2025 自适应收敛检测（Beta-Binomial + KS 检验）（高星报告 §5.1） | P3 收敛判据；复用 `team/stop.rs` 的止损思路 |
| **实现者不得自验 / 不得无证据通过 / 不得无审批执行外部动作** | 【外部事实】`3338902669-ops/agent-orchestra`（93★ / Apache-2.0）权限矩阵；核心论断是**协议层强制 > prompt 请求**（低星报告 §E3） | §3.2 治理面；P3 独立验收 |
| **独立验收员工（实现者 ≠ 验收者）** | 【外部事实】`opc-nexus` 的独立验收角色（低星报告 §A4） | P3 `verification` 角色 |

#### 4.1.4 审批

| 采用 | 依据 | 落到本设计的哪一处 |
|---|---|---|
| **审批状态存服务侧，不存 agent 上下文** | 【外部事实】`rotorstar/hitl-protocol`（13★ / Apache-2.0，spec v0.9）核心洞察：**prompt 指令会被压缩、淹没或遗忘**（低星报告 §E4） | §3.2 审批注册表；P2 |
| **最小协议：HTTP 202 + review URL + 轮询**（无需 SDK） | 【外部事实】同上；简单决策走 IM 原生按钮，复杂决策走网页 | P2 审批接口面 |
| **服务端自存 pending 审批表；APP 只拿不透明 ID；工具名/参数按不可信内容转义渲染** | 【外部事实】`openai/openai-agents-python`（31,089★）官方：`RunState.from_json()` / `from_string()` **不认证快照，也不认证提交者**——这是 APP 远程控制最大的洞（高星报告 §6.6） | P2；客户端不得回传工具调用/参数/序列化状态 |
| **审阅者身份从 session 取，绝不从请求 body 取；持有 run ID ≠ 授权** | 【外部事实】同上（高星报告 §6.6） | P0/P2 授权判定 |
| **审批 ≠ exactly-once；结果不确定记 `unknown`，`unknown` 不自动重放** | 【外部事实】OpenAI Agents SDK 官方原文「Approval permits a tool call to execute; it does not guarantee exactly-once execution.」+「读可能滞后」；AutoGen 侧同结论（高星报告 §6.5） | P2 审批结果三态；审计台账新增 `unknown` |
| **审批通道做成可插拔抽象（桌面通知 / 手机推送 / CLI / Webhook），业务代码零改动** | 【外部事实】`humanlayer/humanlayer` 的审批通道依赖倒置 + 三档 stakes（高危：代我对外沟通、改/毁数据；中危：读私有数据；低危：读公开数据） | P2 通道抽象 + stakes 分级 |
| **远程批准 / 暂停 / 取消都会审计** | 【外部事实】`opc-nexus`（低星报告 §E4） | P2 审计事件 |
| **三档监督强度 + 结构化 override（diff + rationale + tag）+ 防篡改审计链** | 【外部事实】`BrightbeamAI/chap`（123★ / Apache-2.0）：shadow / trial / production 监督层级（低星报告 §D1） | P3；`team/audit.rs` 事件加 `rationale` |

#### 4.1.5 治理与成本

| 采用 | 依据 | 落到本设计的哪一处 |
|---|---|---|
| **"心跳即入职"：能收到心跳就能上岗** | 【外部事实】`paperclipai/paperclip`（120,300★ / MIT / 2026-03 建仓）「If it can receive a heartbeat, it's hired」——与 work 模式重合度最高（高星报告 §2.1） | P1 Bot 生命周期；`bot.heartbeat` |
| **组织树即权限边界 + 目标祖先链（Bot 拿到"为什么"而非只有标题）** | 【外部事实】同上 | P1 岗位树；`task.goalChain` |
| **原子 checkout 防多 Bot 抢同一任务** | 【外部事实】同上；与 `workbench/task_board.py` 已有的独占领取语义一致（§2.8） | P3 派工；复用 task_board 四态 |
| **per-agent 月度预算 + 撞上限即停；告警阈值远低于硬停线** | 【外部事实】paperclip 做法；**官方同时承认**「Enforcement uses recorded spend; usage reporting and in-flight work can delay a stop.」（高星报告 §6.9） | P1 预算账本；UI 明示"在飞工作可能超出预算" |
| **唤醒前先跑零成本确定性前置判断** | 【外部事实】`claude-codex-handoff` 的 `poll-gate.py`（deterministic wake/idle pre-gate, no model call）（低星报告 §E7） | P1 排班；不花 token 的 pre-gate |
| **依赖雷达同时显示 star 与最近推送日期，`archived` 一票否决** | 【外部事实】本次实测 52 仓库中 star 前 40 名有 3 个已归档（AutoGen 61,977★ 于 2026-11-20 归档、Roo Code 24,225★、open_deep_research 12,677★）、6 个停滞 7 个月以上（MetaGPT 71,592★ 且有未修复 RCE）；AutoGen 从"不加新功能"到"不建议生产使用"到归档只用了 13 个月（高星报告 §6.1） | 依赖引入评审纪律；§8 开工纪律 |
| **Bot 数量不是越多越好；事件总线内置消息量监控** | 【外部事实】AgentScope 官方承认过度拆分会引发 Message Storm——一份文档上传可触发 20 条消息（高星报告 §6.11） | P3；`events/bus.rs` 加量监控 |
| **provider 准入把"是否原生支持 function calling"作为硬检查项** | 【外部事实】`block/goose`（57,422★，唯一高星 Rust 内核）的教训：接一个无 tool calling 的模型 → 所有 extension 全废（高星报告 §6.12） | P1 模型路由准入 |

#### 4.1.6 协议

| 采用 | 依据 | 落到本设计的哪一处 |
|---|---|---|
| **A2A 直接用官方 [`a2a-rs`](https://github.com/a2aproject/a2a-rs)**（129★ / Apache-2.0 / 活跃） | 【外部事实】低星报告 §E6 | P4；不自己造 A2A 实现 |
| **发现层建在 MCP 之上：用 Agent Registry MCP Server 暴露 Agent Card** | 【外部事实】同上；发现链路与工具调用链路同源 | P4 |
| **Agent Card 走 `/.well-known/agent-card.json`，同时提供 `agent.json` 兼容旧客户端** | 【外部事实】A2A 规范 §14.3 Well-Known URI（低星报告 §C1） | P4 |
| **A2A Task 状态必须落库（跨小时 / 跨天协作），不能只放内存** | 【外部事实】低星报告 §E6；与 `team/group.rs` 当前"进程内存、重启即清"形成直接对照（§2.4） | P3 黑板 / P4 A2A |
| **权限按层切：MCP 管"哪个 agent 能访问哪个 server"，A2A 管"哪个 agent 能委派给哪个 agent"** | 【外部事实】低星报告 §E6 | P4 |

### 4.2 不采用什么，以及为什么

#### 4.2.1 不采用：把 IM 当成遥控主通道

【外部事实】QoderWake 的遥控面是 **IM**（钉钉 / 飞书 / 企微 / 微信 / QQ），手机 App 属 Qoder 移动端（[docs.qoder.cn/qoderwake/im-configuration](https://docs.qoder.cn/qoderwake/im-configuration)）。
【外部事实】钉钉 / 企微有 **20 条/分钟硬顶，且买不到**；社区实测案例是"以为一分钟一两条，实际打了两百多次"（低星报告 §D3、§B4）。
【外部事实】钉钉 / 飞书 / 企微的接入前提是**公网回调**，而 Marguerite 网关绑 `127.0.0.1:18790`、不开放公网；**A2A 规范 §13.2 明确要求拒绝 `127.0.0.0/8` 与 localhost 的 webhook URL**（低星报告 §E1）。

**不采用的结论**：不做"IM 是主遥控面"。IM 在本设计里只能是**通知 / 审批出口之一**，且必须自带发送队列 + 限流器 + 统计日志。
【推论】这不是口味偏好，而是三条硬约束的交集：回环网关 ≠ 公网回调、A2A 规范明文拒绝 localhost webhook、IM 限流不可购买。

**保留的三条出口**（均有实证，低星报告 §E1）：

1. **Telegram 长轮询**（`getUpdates`）—— 唯一不需要公网 HTTPS 的选项；代价是延迟，且不能与 `setWebhook` 同时用。
2. **自建出网桥接**（cloudflared quick tunnel / Tailscale Serve + wss）—— **严禁把 `18789`/`18790` 裸映射公网**（OpenClaw 社区明确警告）。
3. **邮件作为异步 + 审批通道** —— `open-agent-email`（40★ / Apache-2.0）提供 agent 收件箱 + REST/MCP + SMTP + 人类审批工作流，绕开 IM 20 条/分钟硬顶。

#### 4.2.2 不采用：把遥控授权建在"持有令牌"上

【外部事实】OpenAI Agents SDK 官方四条：① 经 session/middleware 认证审阅者（绝不从 body 取身份）；② 授权审阅者对该 run 与 pending call 的操作权（**持有 ID ≠ 授权**）；③ 用服务端 pending 列表校验 decision ID（绝不接受客户端传来的工具调用 / 参数 / 审批记录 / 序列化状态）；④ 原子性 owner 校验转移，防并发 / 重放恢复同一快照两次（高星报告 §6.6）。

**不采用的结论**：不做"手机拿到设备令牌就能调任意 RPC"。【事实（本仓已核）】现有 `NodeRegistry::authorize()` 已有 `ScopeMissing` 分支，但**生产调用点只有 `phone::progress` 一处**（§2.6），`/ws` 握手只验主网关令牌（`core/src/gateway/server.rs:1270-1300`）。P0 必须把 `NodeScope` 接到 `/ws` 的方法级判定上，且判据写死为 **403 + `ScopeMissing` 事件，而不是 401**——401 会让手机端误判成"令牌失效"从而引导用户重新配对。

#### 4.2.3 不采用：把现有 `team/debate.rs` 当成"多 Bot 讨论"

【事实（本仓已核）】`core/src/team/debate.rs`（977 行）是**裁决型**而非讨论型：触发条件只有两类（候选角色分数差 < `score_margin` 默认 0.15 → 选角色；并行成本 2 vs 串行成本 1 差 > `budget_ratio` 默认 0.20 → 选并行宽度），第三类"专家意见分歧"**明确未接线**（注释写明 "no fake triggering"）。硬上限 `max_rounds=2` / `max_tokens_per_round=256` / `max_total_tokens=768` / `timeout_ms=20000`；回退优先级为"更低估计成本 > 更高自评分 > 参与者 id 字典序"，并写 `fallbackReason`。
【外部事实】TradingAgents 把"辩论"做成硬流程的价值在于**规避 LLM 的调和倾向**，不在 persona；ACL 2026 实证**表达分歧 ≠ 改变立场**——没有裁决者和收敛判据的多 Bot 讨论就是合唱（高星报告 §6.2、§5.2）。

**不采用的结论**：不把 `debate.rs` 改名成"讨论"了事。它是**讨论流程里的"裁决者"那一格**，本身不是讨论。P3 的讨论是新的持久议题对象，`debate.rs` 作为其第 ③ 步被调用。
【推论】这条如果不写清楚，实现阶段最可能出现的错误就是"把 debate 的 2 轮当成讨论已完成"，然后声称多 Bot 讨论已实现。

#### 4.2.4 不采用：把审批当会话内的对话轮次

【外部事实】`hitl-protocol` 核心洞察是 prompt 指令会被压缩 / 淹没 / 遗忘（低星报告 §E4）；OpenAI Agents SDK 警告**粘性审批按工具名与类型匹配、不按所属 Agent**——共享审批状态时，一次 `always_approve=True` 可能在 handoff 后套用到另一个 Agent 的同名同类型工具上，即使它们的执行权限不同（高星报告 §6.7）。
【外部事实】QoderWake 的"本任务内始终允许"是降低打断的有效设计（[docs.qoder.cn/qoderwake/overview](https://docs.qoder.cn/qoderwake/overview)）。

**不采用的结论**：不做"在会话里问一句'可以吗'"式的审批，也不做只按工具名的粘性放行。
**采用替代**：审批落服务侧注册表 + review URL；**粘性键必须是（Agent 身份, 工具名, 执行上下文）三元组**。这条在多 Bot 协作场景下是必然会被触发的 bug，不是理论风险。

#### 4.2.5 不采用：Handoffs 拓扑做多领域并行

【外部事实】LangGraph 量化数据：多领域任务下 **Handoffs 要 7+ 次调用 / 14K+ tokens 且无法并行**，而 **Subagents 与 Router 是 5 次 / 9K tokens（最优）**（高星报告 §2.3、§6.8）。
【外部事实】Agno 官方：「The leader and members make separate model calls. This adds latency, token usage, and coordination state.」（高星报告 §2.10）

**不采用的结论**：多领域并行不用 handoff 链；leader + member 拓扑在算成本前不作为默认。P3 派工前必须先算成本再选拓扑。

#### 4.2.6 不采用：步进式 checkpoint 存盘

【外部事实】LangGraph 官方铁律：`interrupt()` 之前的副作用**必须幂等**，因为**恢复时节点从头重跑**，子图同理（高星报告 §6.4、§2.3）。
【外部事实】CrewAI 的做法是**按 `task_completed` 里程碑存 checkpoint**（而非步进式）+ `max_checkpoints=5` 保留策略（高星报告 §2.8）。

**不采用的结论**：恢复点不用步进式存盘。
**采用替代**：里程碑式存盘（对齐 `core/src/orchestration/task_state.rs` 现有的 `save_checkpoint`），且任何"暂停前已发生的外部副作用"必须带**稳定幂等键**。

#### 4.2.7 不采用：QoderWake 的六条自主度设计

| 不采用 | QoderWake 的做法（【外部事实】） | 为什么不用 |
|---|---|---|
| 自动回滚 | **没有自动回滚**；"终止"不撤销已写入的文件、已发送的消息、已完成的外部操作（[wakerflow](https://docs.qoder.cn/qoderwake/wakerflow)） | 【推论】本设计不做自动回滚——它在有外部副作用时本身不可靠。正确形态是**每个副作用节点声明 `rollback` 方案或显式声明 `irreversible`**，做成必填字段而非上线检查清单里的一句话 |
| 重试复用已完成节点 | 重试"可能复用已完成节点"，改过输入 / 脚本 / 节点配置后必须重新发起（同上） | 【推论】重试必须显式区分"从失败节点继续"与"整流程重跑"，**后者是默认值** |
| Waker 级写权限 | "多个 Waker 使用同一目录时，明确一个主要修改者"（同上） | 【推论】写权限应是**任务级独占资源**，不是 Bot 级配置；与 §4.1.5 的原子 checkout 是同一件事的两面 |
| API 触发无幂等键 | `wakeSessionUniqueId` 官方明说"不是幂等键，调用方仍需自行设计重试和去重"（[automated-tasks](https://docs.qoder.cn/qoderwake/automated-tasks)） | 【推论】本地优先的遥控入口应**自带幂等键 + 去重窗口**，不把这件事推给调用方 |
| 用量后置统计 | 官方论坛最高频抱怨类型：单次 7h44min 扣 413.64 Credits 无明细（[forum 14578](https://forum.qoder.com/t/7h44min-413-64-credits/14578)）、消耗统计 Bug（[forum 14453](https://forum.qoder.com/t/bug/14453)） | 【推论】每个任务必须能回溯"这一步花了多少"，且**超预算前主动停** |
| 状态以 UI 播报为准 | 官方修过至少 5 类"显示已完成但仍在跑 / 显示运行中但已失败 / 中断后仍播报"（[changelog](https://changelog.qoder.cn/qoderwake)） | 【推论】状态以**执行侧事件**为准，UI 只做投影，并显式标注"缓存可能过期" |

#### 4.2.8 不采用：把"已完成"当成功终态

【外部事实】QoderWake 有独立的**「已完成·含 N 个失败」**状态；不显式 return 时结果可能是 `null`；官方文档明说"配置摘要不是完整输入，业务日志也不是完整输出"（[wakerflow](https://docs.qoder.cn/qoderwake/wakerflow)、[automated-tasks](https://docs.qoder.cn/qoderwake/automated-tasks)）。qoderwake.md §4.4 把"假绿"列为本品类最关键的一节。

**不采用的结论**：状态机不设"引擎结束即成功"。
**采用替代**：必须有一个**「引擎结束但业务未验收」的中间态，且默认不当作成功**。本仓已有的四件证据模型（产物非空 / 容器真实 / 验证真跑过 / 完成非自声明，见 `docs/design/2026-11-25-code-work-modes.md` §4.1）正好是这个中间态的判据，直接复用。

#### 4.2.9 不采用：竞品的"多 Agent 上下文交接"现状

【外部事实】竞品普遍没解决跨 Agent 上下文交接：Coze"各干各的"、Manus"需手工配工作流 + 人工校验"、Dify"无原生多 Agent 调度"（[smzdm 实测](https://post.m.smzdm.com/p/aww9vr5p/)）。
**不采用的结论**：不把"各干各的"当可接受基线。这条在 §4.3 转为差异化空位。

### 4.3 差异化空位（竞品没做 / 查不到）

> 每条先说"竞品侧的证据是什么"，再说"因此空位在哪"。**未找到可靠来源 ≠ 不存在**，措辞按此严格区分。

| 空位 | 竞品侧证据 | 本设计的动作 |
|---|---|---|
| **出站通知** | 【外部事实】QoderWake **未找到出站邮件 / 出站 Webhook 的可靠来源**（qoderwake.md §9 明确留白） | P2 汇报出口；这是"Bot 主动汇报"最明确的空位 |
| **本地优先的数据边界** | 【外部事实】QoderWake 也有"记忆本地存储、不上传云端""敏感凭据不迁移""令牌留在拥有凭证的设备上"（[skills-and-integrations](https://docs.qoder.cn/qoderwake/skills-and-integrations)）；Coze 的短板被点为"数据在云端""不能私有化"（[CSDN 169071031](https://blog.csdn.net/dql5251/article/details/169071031)） | 【推论】**优势不能只靠"本地"两个字**，要靠可验证的数据边界：P0 起所有设备令牌只存 SHA-256、所有审批留服务侧、所有外部动作留审计 |
| **跨 Agent 上下文交接的通用解法** | 【外部事实】见 §4.2.9 | P3 交接四件 + 持久黑板；品类级差异化 |
| **可 diff 的记忆** | 【外部事实】QoderWake 记忆分六层 + 落成可版本化文件 + 整份回滚；`MEMORY.md` 有时间线与版本，"自动沉淀内容需人工抽查"（[memory](https://docs.qoder.cn/qoderwake/memory)） | 【推论】对本地优先的 Marguerite，"记忆是一个可 diff 的文件"比"记忆是一个向量库"更可审计。现有 `bot` 模块的 `RecallScope`（Legacy / Bot）已是雏形，P1 补版本化 |
| **把"岗位"而不是"Bot"作为一等公民** | 【外部事实】QoderWake 的 Waker 由八项配置共同决定（角色 / 环境 / 记忆 / Skills / 连接器 / 知识库 / 项目 / 权限），且官方明确"资源越多不代表效果越好"（[overview](https://docs.qoder.cn/qoderwake/overview)） | P1 岗位定义收敛；不追求"能力清单越长越好" |
| **触发层与编排层彻底解耦** | 【外部事实】QoderWake 自主工作只管"何时启动 / 用什么输入 / 运行到何时"，WakerFlow 只管"启动后按哪些阶段和分工执行"（[automated-tasks](https://docs.qoder.cn/qoderwake/automated-tasks)） | P1/P3：改触发不必动流程，改流程不必动触发；与现有 `cron` / `team/dag` 的边界对齐 |
| **IM 群内身份下沉到 MCP 调用层** | 【外部事实】QoderWake 群内共用一个 Bot、按提问者做业务鉴权，鉴权责任在 MCP 服务端；"不回退到共享账号或管理员权限"；且明确"身份头不是签名凭据"（[skills-and-integrations](https://docs.qoder.cn/qoderwake/skills-and-integrations)） | P2/P4：一人公司 + 多 Bot 在群里的安全设计 |
| **配置变更不 retroactive 的显式提示** | 【外部事实】QoderWake："修改角色、资源、目录或权限后，新建任务验证；旧聊天可能仍带有修改前的上下文"（[overview](https://docs.qoder.cn/qoderwake/overview)） | P1 UI 提示；省掉大量"我改了为什么没生效" |
| **验收做成产品内一等流程** | 【外部事实】真实用户两天实测："花在检查它干活上的时间比配置它的时间多三倍"（[B 站实测](https://m.bilibili.com/opus/1248239292957851656)） | P3 验收台（产物 diff / 验收清单 / 可回放），不让用户自己翻日志 |

### 4.4 必须写进实现的硬约束（十二条）

> 这十二条是三份报告的交集。**任何一条被实现阶段省掉，都会在某个已知场景下失效**，因此每条附失效场景，不是抽象原则。

1. **审批粘性键 =（Agent 身份, 工具名, 执行上下文）**，不是工具名。失效场景：handoff 后 `always_approve` 套用到另一个 Bot 的同名工具（高星 §6.7）。
2. **恢复时节点从头重放 → 前置副作用必须带稳定幂等键**。失效场景：LangGraph 式 interrupt 恢复把已发的消息再发一遍（高星 §6.4）。
3. **审批 ≠ exactly-once；结果不确定记 `unknown`，`unknown` 不自动重放**。失效场景：读滞后导致"没查到结果"被当成可安全重试（高星 §6.5）。
4. **网关自存 pending 审批表；APP 只拿不透明 ID；工具名/参数按不可信内容转义**。失效场景：客户端回传序列化状态伪造审批（高星 §6.6）。
5. **持有 run ID / decision ID ≠ 授权；审阅者身份从 session 取，绝不从 body 取**。失效场景：拿到 ID 的第三方代替本人批准（高星 §6.6）。
6. **预算告警阈值远低于硬停线；UI 明示"在飞工作可能超出预算"**。失效场景：paperclip 官方承认的"用量上报滞后导致停不下来"（高星 §6.9）。
7. **配置 / 技能加载即代码执行 → 加载边界做来源信任检查**。失效场景：CrewAI 官方警告 `custom:<name>` 与 `{"python": "module.attribute"}` 在 crew 加载时执行本地 Python。**本仓直接相关**：`core/src/agent/tool_catalog.rs` 的 `resolve_shipped_skills_dir()` + `scan_skills()` 是运行时加载 `skills/` 的，信任检查必须写进 `automation/audit.rs` 的审计范围（高星 §6.10）。
8. **遥控授权按 `NodeScope` 判到方法级，缺权限回 403 + `ScopeMissing`，不回 401**。失效场景：401 被手机端读成"令牌失效"→ 引导重新配对（§4.2.2）。
9. **状态以执行侧事件为准，UI 只做投影并标注"缓存可能过期"**。失效场景：QoderWake 官方修过的 5 类状态不同步（§4.2.7）。
10. **「引擎结束但业务未验收」是独立状态，默认不当作成功**。失效场景：QoderWake 的 `null` 返回与"已完成·含 N 个失败"（§4.2.8）。
11. **发送队列 + 限流器 + 统计日志必须自建**。失效场景：企微社区"以为一分钟一两条，实际打了两百多次"（§4.2.1）。
12. **能力边界写进编排层，不只写在 system prompt**。失效场景：ACL 2026 实证"表达分歧 ≠ 改变立场"，prompt 级人格设定不改变行为（高星 §6.2）。

### 4.5 许可证边界

| 类别 | 项目 | 本设计的处理 |
|---|---|---|
| **可复用代码**（Apache-2.0 / MIT） | `opc-nexus`(MIT)、`agent-orchestra`(Apache-2.0)、`hitl-protocol`(Apache-2.0)、`paperclip-aperture`(MIT)、`chap`(Apache-2.0)、`a2a-rs`(Apache-2.0)、`paperclip`(MIT)、`claude-codex-handoff`、`agentgate`、`hol-cigar` | 可参考实现；引入时须在 `licenses/` 登记并保留版权声明 |
| **不可复用代码** | `AgentPulse`（PolyForm Noncommercial）、`cordum`（BUSL-1.1）、`grove`（AGPL-3.0）、`ReadyAgent`（AGPL-3.0）、`dsh-lark-bot`（AGPL-3.0） | 只借鉴**交互形态与流程设计**，不复制代码 |
| **无 license（默认保留所有权利）** | `GYO-AGENTS`、`NovaStudio`、`Synapse`、`quorum-cli`、`hangar`、`ferryx`、`superharness`、`hermes-agentmesh`、`kaeru`、`omem` | 只读文档与行为，**不得复用任何代码** |

【外部事实】来源：低星报告 §E8。**无 license 不等于开源**——GitHub 默认保留所有权利。

### 4.6 未核实与数据冲突（诚实披露）

**未核实**（不做推测，不写进判据）：

- QoderWake 本体是否开源 / 仓库地址 / star / 许可证 —— **未找到可靠来源**（qoderwake.md §9）
- QoderWake 的 Slack 集成、出站邮件、出站 Webhook、单任务硬时长上限、专用 SDK —— **未找到可靠来源**
- QoderWake 群组成员上限、Qoder Bot "最多 20 个 Bot"上限 —— **未找到可靠来源**（官方只说"设有较高的每日合理使用上限……以产品内实际限制为准"）
- Devin 手机端形态 —— 未查证
- Agentforce 是否官方建模"上下班 / 汇报线 / 绩效" —— 未查证
- `PAP（Personal Agent Protocol）` 规范状态 —— 未查证
- `modelcontextprotocol.io` 两次 WebFetch 均 fetch failed → MCP 2026-07-28 方向来自**官方 GitHub 仓库实测 + 三个独立第三方来源交叉验证**，未从官方站点直接核验
- MetaGPT 的六字段全部未深挖（因不建议使用）

**数据冲突**（保留双值，不做静默取舍）：

- `microsoft/agent-framework` star：API 214 vs 第三方 ~14,600
- `block/goose` 仓库标识：`block/goose` vs `aaif-goose/goose`
- `sst/opencode`：仓库标识 `sst/opencode` vs `anomalyco/opencode`；技术栈 TypeScript vs "已用 Go 重写"
- `TauricResearch/TradingAgents` 主要语言：API 报 TypeScript，与"Python + LangGraph"常见描述冲突
- `camel-ai/owl` license：API 返回空
- QoderWake 1.0 发布日期：官方更新日志 2026-09-02 vs 二手来源 2026-09-08 —— **以更新日志为准**
- 官方文档自相矛盾：`/qoderwake/im-configuration` 的 IM 支持表与官方更新日志不一致（企微 / 飞书 / 微信 / QQ 已在日志中确认接入）；`help.aliyun.com` 的"Windows 敬请期待"与更新日志 0.1.2 矛盾 —— **以更新日志为真源**

**星数口径提示**（本节所有星数均为 2026-12-08 GitHub API 实测）：

- A2A：多篇 2026 文章写 22K，**实测 26,876**
- Orca：博客转述 79,627 / 94.8k，**实测 164,214**
- Paperclip：**实测 120,300**
- star 增长极快的项目（t3code、paperclip）数日内即可能变化。

**采集局限**：GitHub API 未认证限流 60 次/小时**已用尽**，无法再做增量复核；`pushed_at` 是任一分支的最后推送，不等于 `master` 的最后 commit。

**QoderWake 官方未打开的文档页**（可能含本设计未覆盖的细节）：`/task-board`、`/conversation-tasks`、`/troubleshooting`、`/settings`、`/knowledge-base`、`/projects`、`/manage-wakers`、`/personal-avatar`、`/recording-learning`、`/waker-assistant`、`/installation`、`/cloud-computer`。

---

## 5. 分期与验收判据

> 每期判据必须**本机可复现**，且必须有**负例**（红例）。判据里出现的「通过」一律指跑出该读数，不是读代码推断。

### P0 — 打通遥控链路（最高优先）

**为什么最先做**：当前手机**完全不能遥控**（设备令牌无法过 `/ws`），而外部证据显示「断连是头号杀手」，团队曾因桌面端自动升级静默断链两天零产出。链路不通，后面所有能力都是空转。

**作用域分档的落点（实现口径，2026-12-08 定案）**：`chat.send` 落在 **`Interact`** 而不是 `Observe`。
理由：`NodeScope::Interact` 的原注释（「能投喂 / 回应搭话，不开起任务的口子」）就是为它写的；把对话塞进只读档会让 `Interact` 这一档形同虚设。代价是**刚配对的手机不能直接对话**，必须在桌面显式升档 —— 这与 `opc-nexus` 的 viewer / operator 两档一致，是有意保留的一道闸。

| 交付 | 判据（正例 + 负例） | 状态 |
|---|---|---|
| `NodeScope` 消费路径 | 设备令牌握手成功（`hello.ok=true`）；`Observe` 档调 `skills.list` 200；**同一令牌在 `Observe` 下调 `chat.send` 返回 `SCOPE_MISSING`（不是 `UNAUTHORIZED`）** | ✅ 已跑通 |
| 未登记方法 fail-closed | 设备令牌调未登记方法返回 `DEVICE_METHOD_NOT_ALLOWED`，**不回落最低作用域**（负例） | ✅ 已跑通 |
| 治理面不开放 | 设备令牌调 `node.device.upgrade` 被拒（负例：一台 `Observe` 设备不能自升 `Command`） | ✅ 已跑通 |
| `node.device.upgrade` | 桌面主令牌升级到 `operator` 后**同一条连接**立刻放行（判定每次重读台账，不依赖握手快照）；撤销后同一令牌**握手 401**（负例） | ✅ 已跑通 |
| 参数校验 | `role` 与 `scopes` 同时给 → `INVALID_REQUEST`；未知 role / 未知 scope → `INVALID_REQUEST`；升级不存在的设备 → `upgraded:false`（如实上报，不造幂等假象） | ✅ 已跑通 |
| `decide_bind` 接监听器 | opt-in + 有设备 + RFC1918 → 绑定成功；`0.0.0.0` 与公网 IP → **拒绝**；opt-in 但零设备 → **拒绝**（三条负例）；拒绝时**回落回环并告警**，不拒绝启动 | ✅ 已跑通（2026-12-11：`cargo test -p marguerite-core --lib p0_` 10 通过 0 失败，含 `p0_decide_bind_rejects_public_and_unopted_and_deviceless` 与 `p0_bind_error_reasons_are_human_readable`） |
| 手机角色分级 | viewer / collaborator / operator 三档预设；viewer 调派工接口 403；operator 调派工接口 200 | 🟡 服务端已就绪；2026-12-11 已修「设备令牌复用本地 owner hello」缺陷（`hello_frame_with_principal`，设备回 `kind=device` + `scopes`），手机端「设备」页新增「本机档位」行（仅读握手回报的 scopes）；真机截图待补 |
| 链路健康 | 杀掉网关后手机端 `health` 返回**真实原因**，不是 `online` | ✅ 代码已实现（2026-12-11：`BridgeCtl.lastBeat` 仅成功心跳推进，新增 `lastAttempt`/`lastBeatOk`/`lastFailKind`；失败原因区分 refused/timeout/dns/tls；真机截图待补） |
| 不允许 bypass | 手机端不存在任何可把权限模式改成 bypass 的入口（DOM 断言） | ✅ 静态扫描通过（2026-12-11：`grep -rni bypass mobile/android/src/main/java` 零命中，且手机端无权限模式枚举/开关）；Compose 版 UI 断言留待测试轮 |

**机械载体**：`core/src/gateway/phone.rs` 的 `p0_device_token_scope_enforced_over_ws`（10 步，含 5 条负例）与 `p0_pairing_and_upgrade_reject_ambiguous_or_unknown_scope_args`；作用域表在 `core/src/node/scope_map.rs`（含 6 条单测）。

### P1 — Bot 成为员工

| 交付 | 判据 |
|---|---|
| 生命周期状态机 | 每次迁移有 `bot.state.changed` 审计事件；`Retired` 后派工被拒（负例） |
| 汇报线 + 岗位 | 花名册视图的 `reports_to` 与台账一致；`SeatContract` 缺失的 Bot 不显示岗位而非显示空字符串 |
| 预算 | 预算撞顶后**立即停**并写 `bot.budget.exhausted`；**不得**静默继续（负例） |
| 记忆隔离 | A 的 bot 检索不到 B 的记忆；无 bot 上下文的检索结果与迁移前逐条一致 |

### P2 — 汇报与审批

| 交付 | 判据 |
|---|---|
| Digest 三车道 | `Now` 车道最多一条；超限时新条目降级到 `Next` 而非挤掉旧条目 |
| 推送收敛 | 只有 `requires_decision=true` 与「长任务完成」触发推送；普通进度**不推**（负例：用 10 条进度事件验证零推送） |
| 审批存服务侧 | 网关重启后 pending 审批仍在且可 resolve；**把审批只存 agent 上下文的实现必须判红**（负例） |
| 远程审批 | 手机端 `POST /api/phone/approve` 返回 **202 + review URL**；轮询 `/api/approvals` 拿到终态 |
| 发送队列 + 限流 | 20 条/分钟上限下排队不丢；超限写统计日志 |
| 手机不做功能对等 | 手机端无终端、无编辑器入口（DOM 断言） |

### P3 — 多 Bot 讨论与协作

| 交付 | 判据 |
|---|---|
| 讨论落库 | 网关重启后讨论历史可续（`discussion.get` 返回全部轮次） |
| consensus brief 闸门 | **无 `approved_by` 的 brief 派工被拒**（负例）；批准后派工成功 |
| 持久黑板 | 跨 run 写入可读；`supersede` 后旧值仍可追溯（不是覆盖） |
| 独立验收 | 验收者 bot_id ≠ 实现者 bot_id，否则**判红**；无证据的「已完成」判 `unverified` |
| 空闲主动产出 | 空闲 bot 产出改进/机会/风险/教训类条目，且进 `Ambient` 车道不推送 |

### P4 — 跨机协作与协议

| 交付 | 判据 |
|---|---|
| A2A 落库 | A2A Task 跨重启可续；`a2a-rs` 官方实现，Apache-2.0 |
| Agent Card | `/.well-known/agent-card.json` 可被外部发现；同时提供 `agent.json` 兼容旧客户端 |
| 权限分层 | MCP 层管「哪个 agent 能访问哪个 server」；A2A 层管「哪个 agent 能委派给哪个 agent」；越权判红 |
| 不押 MCP sampling | agent-to-agent 逻辑不依赖 MCP Sampling/Roots/Logging（2026-07-28 起被有意弱化） |

---

## 6. 不做什么

- **不做手机功能对等**：手机是控制面，不做终端、不做编辑器、不做文件树。
- **不做假「在线」**：任何健康/连通检查失败必须显示真实原因。
- **不让 Bot 自验**：实现者 ≠ 验收者；无证据不得通过。
- **不把审批只存 agent 上下文**：prompt 指令会被压缩淹没遗忘，状态必须存服务侧。
- **不把 18790 裸映射公网**：局域网只走 `decide_bind` 的三重与。
- **不押 MCP sampling 做 agent-to-agent**。
- **不抄 PolyForm Noncommercial / BUSL / AGPL 代码**：只借鉴设计，许可不兼容的一律自己重写。
- **桌宠不做数字员工账号**：`docs/design/mallow-pet-design-2026-11-30.md:35` 的边界保持——Mallow 不代发消息、不替用户操作别的软件。
- **不引入 Python 图运行时到 Rust 主链**（`2026-11-25-code-work-modes.md` §9 已定）。
- **不把聊天当交付物**：没有 `artifacts` + `task.receipt` 的回合不算 Work 完成。

---

## 7. 风险与未核实

| 项 | 状态 |
|---|---|
| `MARGUERITE_TEAM_KERNEL` 灰度比例与真实执行路径的行为 | 【未核实】本文只读了 `team/mod.rs` 与 `bridge` 的注释，未跑一次真实编队 |
| `workbench/task_board.py` 的四态语义是否与 `orchestration/task_state.rs` 的 DAG 语义可对齐 | 【推断】两边都做「领取/交付/验收」，但字段与状态名不同，接线前需逐字段对表 |
| 手机端 `BridgeService` 心跳在系统省电策略下的存活率 | 【未核实】需真机实测 |
| Telegram 长轮询在受限网络下的可用性 | 【未核实】需实测；备选桥接方案同样未实测 |
| 跨 Bot 文件冲突检测 | 【事实】当前不存在；`team/isolation.rs` 有领地互斥，但是否覆盖同文件并发写**未核实** |
| `tasks.checkpoint.replay` 何时支持 | 【事实】当前明确 `TASK_REPLAY_UNSUPPORTED`；P0–P3 均不依赖它 |

---

## 8. 开工纪律

- 本设计任何「已实现/已通过」声明，必须先过 `bash scripts/verify.sh --clean --all` 全绿（每条 `[PASS]` + exit 0）；`[SKIP]` 永远不算通过。
- 退出码不得经管道取：`> D:/temp/x.log 2>&1; echo NAME_EXIT=$?`。
- 批次推进：P0–P4 连续实现，**末尾统一跑一次门禁**，不逐片跑。
- 子智能体派单必须写死文件所有权、禁止 `cargo`/`verify.sh`/`git commit`；回收后主代理逐条复核 `path:line` 断言。
- 工作区长期有未提交改动：`git checkout` / `restore` / `stash` 一律禁止。
