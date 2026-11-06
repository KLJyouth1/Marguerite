# 2026-11-03 · OpenMausBot 与 Rakazo 源码研究

> 研究对象：`milind-soni/OpenMausBot`（README 自称 MausBot / 前身 OpenGrokBot）与 `elie222/rakazo`。
> 方法：GitHub API 核实元数据 → `--depth 1` 浅克隆到 E 盘 → 读实现 → 与本仓库真实文件逐项对照。
> 原则：只写读到的代码与跑到的输出；外部仓库**只读源码、未执行其测试**，本文所有外部行为结论均标注为「源码核对」，不是「运行验证」。

---

## 0. 结论（先看这 8 条）

1. **两个仓库真实存在，均为 Apache-2.0**。`milind-soni/OpenMausBot`：11,199 stars / 1,526 forks / 1,575 branches / 95 tags；`elie222/rakazo`：6,719 stars / 1,185 forks / 100 branches / 18 tags。许可证允许复用代码（需保留 LICENSE/NOTICE 与变更声明），但**本次一行外部代码都没有进入本仓库**。
2. **截图文案与仓库 README 有出入**：OpenMausBot 仓库 README 的定位是「your own team of AI bots, in a chat app」，不是「Your sales on autopilot」；`enterprise/README.md` 里只有一句配置示例 tagline `"Back office, on autopilot"`。**不要按截图文案理解它的实现**，它实际做的是「多 bot + 每 bot 一个电脑/引擎」。
3. **「主要是虚拟机怎么办」的答案：两家都不是「每轮开一台 VM」。**
   - OpenMausBot 有三层：每轮 CLI 进程用 **bubblewrap 命名空间**（仅 Linux Cloud home 默认开启）；bot 的「Local VM」实际是 **Docker/Podman 容器**（Apple container 才是轻量 VM）；「Cloud」才是 **Boat 云 VM**（按运行时长计费，8 小时自动停）。
   - Rakazo 默认是 **本机 Docker 容器**（`SANDBOX_PROVIDER` 未配置时默认 `docker`），远端可选 E2B/Daytona/Novita/CreateOS/Boat/Boxd/Railway/Kubernetes/Wuying；E2B 属于 microVM 类，但默认路径不是它。
   - **所以「VM」是产品话术，不是实现事实。** 真正要抄的是「可持久化的隔离环境 + 工作区快照/回滚」，不是「装个 VirtualBox」。
4. **我们现在最差的不是「没有 VM」，是 Windows 上没有内核级隔离**。[os_sandbox.rs](file:///D:/Downloads/Marguerite/core/src/security/os_sandbox.rs) 明确写 Windows 返回 `Unsupported`；实际执行只有命令正则护栏 + 工作区 cwd + 超时杀进程树（[exec.rs](file:///D:/Downloads/Marguerite/core/src/security/exec.rs)）。`computer_use` 直接操控**宿主机真实桌面**（[computer_use.rs](file:///D:/Downloads/Marguerite/core/src/tools/computer_use.rs)），不是隔离环境。
5. **定时任务是我们的真实短板**：`schedule` 模块有完整 CRUD 和 `due()`，但**只在每轮对话结束后触发**（[chat.rs#L276-L298](file:///D:/Downloads/Marguerite/core/src/gateway/chat.rs#L276-L298)）；`automation` 有 `tick()`（[automation/mod.rs#L239](file:///D:/Downloads/Marguerite/core/src/automation/mod.rs#L239)）但全仓找不到生产调用点。对比 Rakazo 的 Graphile Worker 持久队列 + `Run.wakeAt`、OpenMausBot 的 `startDueTimer`，我们目前**没有独立于对话的调度器**。
6. **中断恢复：长计划我们更好，聊天轮次我们更差**。我们有步骤级 checkpoint + append-only 账本（[plan/checkpoint.rs](file:///D:/Downloads/Marguerite/core/src/plan/checkpoint.rs)），但聊天回合没有「转录 + 待执行工具调用」的断点；Rakazo 的 `TurnCheckpoint` 正是补这个（`packages/adapters/src/turn-checkpoint.ts`）。
7. **审批：fail-closed 与审计我们更好，策略粒度与并发我们更差**。我们的 `ApprovalGate` 同一时刻只允许一个挂起审批（[guard/gateway.rs#L1-L6](file:///D:/Downloads/Marguerite/core/src/guard/gateway.rs#L1-L6)）；Rakazo 有按工具的审批矩阵、无人值守只读白名单、按 space 的规则表（`packages/core/src/action-approval.ts`）。
8. **Top 5 借鉴点按优先级**：① bot 作为一等实体；② 不依赖对话的持久调度；③ 回合级断点续跑；④ 沙箱 provider + 工作区快照；⑤ 审批策略矩阵。每条的首改文件与量化验收见 §4。

---

## 1. 仓库核实与许可证

### 1.1 GitHub API 元数据（2026-11-03 实测）

| 项 | OpenMausBot | Rakazo |
|---|---|---|
| 真实地址 | https://github.com/milind-soni/OpenMausBot | https://github.com/elie222/rakazo |
| 默认分支 | `main` | `main` |
| 语言 | TypeScript | TypeScript |
| Stars | 11,199 | 6,719 |
| Forks | 1,526 | 1,185 |
| Branches | 1,575（API 分页计数） | 100 |
| Tags | 95（与截图一致） | 18 |
| License | Apache-2.0（`LICENSE` sha `d645695…`） | Apache-2.0（`LICENSE` sha `35e6c9d…`） |
| 创建时间 | 2026-08-11 | 2026-08-13 |
| 最近推送 | 2026-11-02T20:29Z | 2026-11-02T23:25Z |
| 浅克隆 HEAD | `f52effc1a5871e4e54b3d2c699336a28c6cb1f97` | `28e1ba52cc7a368c3f00a46908cc2f0e221fe6e3` |

**核实命令（可复现）**

```powershell
Invoke-RestMethod "https://api.github.com/search/repositories?q=OpenMausBot" -Headers @{'User-Agent'='MargueriteResearch'}
Invoke-RestMethod "https://api.github.com/repos/milind-soni/OpenMausBot" -Headers @{'User-Agent'='MargueriteResearch'}
Invoke-RestMethod "https://api.github.com/repos/elie222/rakazo/license" -Headers @{'User-Agent'='MargueriteResearch'}
```

搜索证据：`OpenMausBot` 搜索结果第一条就是 `milind-soni/OpenMausBot`（11,199 stars，Apache-2.0）；`rakazo` 第一条是 `elie222/rakazo`（6,719 stars，Apache-2.0）。不存在组织 `OpenMausBot/OpenMausBot` 的主仓库；活跃地址就是作者名下这个。

### 1.2 许可证结论

- 两个仓库都是 **Apache-2.0**，不是 AGPL、不是无证。
- **可复用代码的条件**：保留 `LICENSE`/`NOTICE`、标注修改、不暗示背书。Apache-2.0 不要求衍生作品开源，但要求保留声明。
- 本文只做「读实现、借思路」，**未复制任何代码**；后续如要移植，按函数级重写并保留 NOTICE，不整文件搬运。

### 1.3 克隆与清理

```powershell
git -C E:\trae-research-20261103 clone --depth 1 --single-branch https://github.com/milind-soni/OpenMausBot.git OpenMausBot
git -C E:\trae-research-20261103 clone --depth 1 --single-branch https://github.com/elie222/rakazo.git rakazo
```

- OpenMausBot 6,599 个文件；Rakazo 4,005 个文件。
- 读完即删（见 §7.4 清理记录），仓库内无外部代码残留。

---

## 2. 七项实现逐条对照

> 每节格式：**它怎么做的（文件+函数）→ 为什么 → 什么条件下失效 → 我们现在的实现 → 判定（更好/更差/互有胜负）→ 改造成什么样**。

### 2.1 会话 / 记忆存储结构

#### OpenMausBot

**怎么做的**

- Bot 是一等记录：`BotRecord` 带 `resumeCursors`、`tasks`、`approvalGrant`、`assignedSkills`（`server/store.ts` L168-L191）。
- 每个 thread 一个消息文件：`messagesFile(threadId) = data/messages-<threadId>.json`（`server/store.ts` L206）；bot 注册表落 `bots.json`（L193-L195）。
- 每个 bot 有独立工作区 `data/workspaces/<bot>`，只把该 bot 的目录挂进沙箱；还有只读的 `bots/<bot>/SOUL.md` 作为长期人设（`server/bot-box/plan.ts` L7-L14、`server/bot-box/plan.ts` L166-L169）。
- 团队记忆单独一层：`TeamMemory` 按 section 存 `person/place/decision/term`，状态有 `proposed/accepted/superseded/deleted`，bot 提议、管理员裁决，写入前 `redactSecretsInText`（`server/team-memory.ts` L95-L127、`server/team-memory.ts` L189-L210）。
- 系统提示按段拼装，`SOUL.md` 是其中一段（`server/system-prompt.ts` L70）。

**为什么**

- 本地优先、可直接用 `claude/codex` CLI 登录态；用文件而不是数据库，便于用户备份/迁移/直接读。
- SOUL 只读 + 工作区可写，把「人设」和「产物」分开；团队记忆走「bot 提议、人审核」，防止 bot 互相污染事实。

**失效条件**

- 每个 thread 一个 JSON 文件，写入是整文件原子写；高并发多 bot 同时写同一 thread 会串行化/丢失更新（代码里靠单进程写锁，没有跨进程锁）。
- `TeamMemory` 用 `readFileSync` 全量读、全量写（L111-L138），条目多时 IO 放大；损坏时 `readable=false` 后写会抛错（这是有意的 fail-closed）。
- `propose` 只做了同 key 的 `replaces`，`resolve` 需人工；无人值守场景下 proposed 会堆积。

**我们现在的实现**

- 会话转录：`sessions.db` 的 `sessions` + `session_messages`，**按 `session_id` 主键，没有 agent/bot 归属列**（[persistence/session.rs#L170-L208](file:///D:/Downloads/Marguerite/core/src/persistence/session.rs#L170-L208)）。
- 上下文台账：每会话一个 JSON，含 4 层渐进压缩、预压缩快照可回滚（[context/session.rs#L1-L12](file:///D:/Downloads/Marguerite/core/src/context/session.rs#L1-L12)）。
- 记忆：8 层可开关（感知/短期/长期/召回/跨项目/行为/分层稀疏/经验），短期是 SQLite FTS5、长期是向量池、跨项目按项目目录（[memory/layers.rs#L1-L28](file:///D:/Downloads/Marguerite/core/src/memory/layers.rs#L1-L28)）。
- 智能体身份：`AgentRecord` 有 `tools/skills/system_prompt/workspace/agent_dir/model`（[agent/store.rs#L19-L44](file:///D:/Downloads/Marguerite/core/src/agent/store.rs#L19-L44)），但**没有「这个 agent 默认哪个 session / 哪些记忆 / 哪些定时任务」的归属字段**。
- 人设模块只负责 prompt 段拼接（[persona/mod.rs#L1-L9](file:///D:/Downloads/Marguerite/core/src/persona/mod.rs#L1-L9)）；对话时 `agent_personality_hint` 只注入 system prompt（[chat.rs#L1638](file:///D:/Downloads/Marguerite/core/src/gateway/chat.rs#L1638)），不改变记忆与调度归属。

**判定：互有胜负。**

- 我们更好：检索（FTS5 + 向量 + 8 层可关）、压缩（可回滚）、跨项目记忆。
- 我们更差：**per-bot 隔离/归属**。OpenMausBot 的 `workspaces/<bot>` + `SOUL.md` + 每 thread 消息文件，Rakazo 的 `Bot → Thread(@unique) → MemoryDocument(botId)`，都能回答「这条记忆/这段历史属于哪个 bot」；我们的 `sessions` 表回答不了。
- 凭据：我们的 sessions 表 L170-L178 没有 agent 列；`AgentRecord` 与 session 之间没有外键/指针。

**改造成什么样**

- 不推翻现有 session 模型。给 `sessions` 加 `agent_id`（可空，NULL = 普通会话）与 `agent_default`（同一 agent 的默认会话指针）；`AgentRecord` 暴露 `default_session_id`。
- 记忆召回按 `agent_id` 过滤：`memory::layers` 的 8 层开关保留，但每层查询加 scope；`botId=None` 表示共享，非空表示该 bot 私有。
- 定时任务同样加 `agent_id`（见 §2.2）。
- 团队子代理（`team::real_executor` 的 `session#node`）默认继承父 agent 的共享记忆，节点私有记忆写 `agent_id=<node>`，不污染主会话。

---

### 2.2 定时任务调度

#### OpenMausBot

**怎么做的**

- `Routine` + `RoutineRun` 是持久记录：`nextRunAt`、`retryAt`、`retried`、`status`、`timeoutMinutes`、`continuity`、`overlap: skip|queue`、`checks`、`runOnStartup`（`server/routines.ts` L49-L138）。
- `RoutineManager.start()` 启动 `startDueTimer`，`next()` 由 `schedulerDueOf(...)` 算出「下一次有活的时间」：routine 的 `nextRunAt`、queued run 的 `retryAt`、running run 的剩余超时（`server/routines.ts` L942-L946、`server/routine-due.ts` L45-L62）。
- `DueTimer` 不是固定轮询：只在 60 秒内的到期项上 arm `setTimeout`；`poke()` 在状态变化时重算；过去时间会按 `retryMs` 重试（`server/due-timer.ts` L43-L102）。
- 重启恢复：`runOnStartup` 的 routine 在启动时跑；`routine-recovery.ts` 把「重启时被切断」归为 `restarted` 并自动重试一次（`server/routine-recovery.ts` L73-L76）。
- 防止重复副作用：第二次启动的 prompt 里插入 `retryNote`，明确要求「先检查已做了什么，不要重复」（L143-L147）。
- 失败分类：`classifyRoutineFailure` 区分 `busy / cap / stalled / skipped / retry / owner / final`；owner 类（signed_out/credits/usage_limit/setup）只通知一次（L80-L99、L149-L187）。

**为什么**

- 桌面端会睡眠、进程会重启，所以不能只靠内存定时器；必须把 `nextRunAt/retryAt` 落盘，重启后重算。
- `wakeHoldOf` 还能让桌面保持唤醒（有 run 在跑或即将到期），Cloud home 则用 `CHECK_WAKE_MS` 每小时醒来检查（`server/routine-due.ts` L15-L33）。

**失效条件**

- 依赖单进程 scheduler；多进程/多实例下没有 lease，两个进程会各自跑同一 routine（对比 Rakazo 有 Postgres 行锁 + Graphile Worker）。
- `retryNote` 只是提示词，**不能防止重复副作用**；如果第一次已经发了邮件/下了单，第二次仍可能再做一次。
- `DueTimer` 的 60 秒时钟粒度意味着「秒级」不准；对 cron 级任务够用，对实时任务不够。

#### Rakazo

**怎么做的**

- `Routine` 表：`crons String[]`、`timezone`、`active`、`nextRunAt`、`accountFailures`、`watch`、`notify`（`packages/db/prisma/schema.prisma` L1147-L1183）。
- 调度不是进程内 timer，而是**持久 job 队列**：`routineWakeupJob(routineId, scheduledFor)` 入 Graphile Worker；worker 的 `"routine.wakeup"` handler 消费（`packages/adapter-kit/src/background-jobs.ts` L92-L96、`packages/adapters/src/background-job-handlers.ts` L160）。
- `Run` 表有 `wakeAt`（durable retry 时间）、`leaseOwner/leaseFence/leaseExpiresAt`（执行租约）、`clientNonce` 唯一（幂等），`retryOfRunId` 唯一（一个 run 最多重试一次）（`packages/db/prisma/schema.prisma` L928-L991）。
- 同一 routine 的多次到期会合并：`findPendingRoutineTick` 在行锁内保留最早一条未开始的 run，其余标 `cancelled` 并发 `run.cancelled` 事件（`packages/adapters/src/routine-coalescing.ts` L24-L127）。
- 模型账户失败会退避并重新入队：`routine-backoff.ts#L148`。
- 启动对账：worker 的 `createJobReconciler` 会补发 `nextRunAt` 已到但队列里没有的 wakeup（`packages/adapters/src/job-reconciler.ts` L420）。

**为什么**

- 多实例部署下，进程内 timer 会重复触发；持久队列 + 行锁 + lease 才能保证「一次到期只跑一次」。
- `wakeAt` 把重试也变成 durable 状态，进程崩溃后仍能续上。
- `clientNonce` 唯一把「重复投递」变成数据库层幂等，而不是提示词层自觉。

**失效条件**

- 需要 Postgres + Graphile Worker；本地单机也要跑 worker 进程，部署复杂度高。
- `crons` 支持 `@once` 与多表达式，`hasMixedOneShotSchedule` 明确拒绝 `@once` 与其他表达式混用（`packages/core/src/cron.ts` L16-L32）；复杂度高，普通用户容易配错。
- `findPendingRoutineTick` 的合并逻辑假定同 routine 同 thread；如果 routine 被改绑 bot/thread，历史 run 的 `clientNonce` 前缀仍按 routineId，可能出现「旧 bot 的未开始 run 挡新 bot」——代码用 `botId/threadId` 过滤规避，但改绑时的边界仍需测试。

#### 我们现在的实现

- `schedule` 模块：`ScheduleStore` 有 `register/list/due/cancel`，`due()` 是纯查询，`every` 重挂载不补跑（[schedule/mod.rs#L100-L190](file:///D:/Downloads/Marguerite/core/src/schedule/mod.rs#L100-L190)、[#L252-L291](file:///D:/Downloads/Marguerite/core/src/schedule/mod.rs#L252-L291)）。
- **唯一触发点**：`emit_due_schedule_reminders(session)` 在每轮对话结束后调用（[chat.rs#L276-L298](file:///D:/Downloads/Marguerite/core/src/gateway/chat.rs#L276-L298)）。没有对话 = 没有提醒。
- `automation` 模块有 `AutomationManager::tick()`（[automation/mod.rs#L239](file:///D:/Downloads/Marguerite/core/src/automation/mod.rs#L239)）和 cron 解析（最小 10 分钟间隔），但全仓 grep `.tick()` 只命中 `tokio::time::Interval::tick`，**没有生产调用点**；`register_automation` 只在测试里调用（[orchestration/mod.rs#L5020](file:///D:/Downloads/Marguerite/core/src/orchestration/mod.rs#L5020)）。
- `cron.*` RPC 已接 `ScheduleStore`（[gateway/methods.rs#L2316-L2330](file:///D:/Downloads/Marguerite/core/src/gateway/methods.rs#L2316-L2330)），所以「能建任务」是真的；「到点自己跑」不是。

**判定：我们明显更差。**

- 凭据：`chat.rs` 的触发点在对话回合内；`automation/mod.rs` 的 `tick` 无生产调用；`schedule` 没有 `next_due`/runner。
- 后果：用户设了「每天 9 点提醒」，如果 9 点后没有发消息，提醒不会出现。这不是「体验差一点」，是功能语义不成立。

**改造成什么样**

- 首改文件：`core/src/schedule/mod.rs`。
- 加 `next_due_at(now) -> Option<i64>` 与 `due_all(now)`（跨会话查询，不只是单 session）；加 `ScheduleRunner`（tokio interval，默认 30s，可配），启动时注册到 `gateway/server.rs`。
- 启动时先跑一次 `due_all`，把错过的 `at` 标 `missed`（不补跑，符合现有 `every` 语义），并发 `schedule.missed` 事件；`every` 推进到下一个未来锚点。
- 触发不再依赖 `chat.send`：`chat.rs` 里的 `emit_due_schedule_reminders` 删除或改为「只负责把当前会话的 due 附加到本轮上下文」，全局触发归 runner。
- 量化验收：① gateway 启动后 ≤30s，在**没有任何 chat 请求**的情况下，到期提醒产生 `schedule.due` 事件（1 用例）；② 重启后错过的 `at` 标 `missed`、`every` 只推进不补跑（1 用例）；③ `cron.list` 的 `next_run` 与 runner 实际触发时间误差 ≤ 1s（1 用例）。

---

### 2.3 沙盒 / 虚拟机隔离

#### OpenMausBot：三层，不是一层

**第一层：每轮进程 bubblewrap（仅 Linux Cloud home 默认开）**

- `detectBox`：默认只在 `OMB_CLOUD_ROLE=home|team` 时开启；非 Linux、无 bwrap、user namespace 被拒都返回 `off` 并带原因（`server/bot-box/detect.ts` L63-L72）。
- `planBox`：只读绑定 `/usr /etc /opt /var/lib` + 服务代码；HOME 可写但把 `data/` 用 tmpfs 盖掉（消息库、登录、其他 bot 目录不可见）；只放回本轮 cwd、`workspaces/<bot>`、`SOUL.md`（只读）；私有 `/proc /dev /tmp /run`；`--unshare-user/ipc/uts/cgroup/pid/net`（`server/bot-box/plan.ts` L118-L210）。
- 网络：`--unshare-net` 后只留 loopback，两个内部端口桥接到 unix socket：出网网关（egress gate）和 harness gate；环境变量强制 `HTTPS_PROXY=http://127.0.0.1:3128`（`server/bot-box/box.ts` L96-L106）。
- 凭证：`CredentialBroker` 把 API key 换成 per-process token，进程退出即 revoke（`server/bot-box/box.ts` L110-L123）。
- 还有 seccomp filter（`--seccomp FD`）与 `/proc` hidepid 检查（`server/bot-box/box.ts` L139-L159）。

**第二层：bot 的「Local VM」= 容器**

- 模式 `shared | per-bot | pool`，默认 `shared`，最多 8 个实例，空闲 480 分钟（`server/local-vm-settings.ts` L4-L27）。
- 座位池：thread 与 seat 有 30 分钟亲和，避免并发 thread 抢同一桌面（`server/local-vm-seat-pool.ts` L13-L115）。
- `containerRunArgs`：`--memory 4g --memory-swap 4g --cpus 2 --pids-limit --ipc private --cgroupns private --cap-drop ALL --cap-add SETUID/SETGID`，只把 workspace 绑定进去，VNC 端口绑 `127.0.0.1`（`server/container-computer.ts` L825-L909）。
- `dockerSecurityIsHardened` 检查 cap-drop、非 privileged、private pid/ipc/cgroup、无 devices、无 unconfined；**网络模式不在检查项里**（`server/container-computer.ts` L766-L797）。

**第三层：Cloud = Boat 云 VM**

- `cloud-computer-power.ts`：Boat 只在有人用/即将有 routine 时开机；空闲 10 分钟睡；routine 30 分钟内到期则保持开机；Boat 自己 8 小时自动停；**「Boat bills while a computer is on」**（`server/host/cloud-computer-power.ts` L1-L17）。
- 另有 BYO Linux VPS：SSH 到用户自己的 Docker daemon，每 bot 一个 Cua MCP 容器（`server/vps-computer.ts` L1）。

**为什么**

- 每轮 bwrap 解决「模型跑出的 CLI 不能读其他 bot 的消息/登录」；容器解决「bot 要有一个可看的桌面」；Boat 解决「用户没有本地 Linux/不想常开机器」。
- 默认不开 bwrap（非 Cloud）是为了兼容 macOS/Windows 的本地 CLI 登录态与路径。

**失效条件**

- bwrap 只在 Linux；Windows/macOS 本地默认 `off`，此时 bot 进程直接跑在宿主用户权限下。
- 容器网络默认 bridge，`dockerSecurityIsHardened` 不检查网络，出网没有强制门；容器逃逸（内核漏洞）仍是风险。
- Boat 计费与 8 小时自动停是外部服务行为，代码只能保证「空闲就睡」，不能保证成本上限。
- Local VM 的「Local」是相对云而言，仍然占用本机 4GB/2CPU；8 个实例就是 32GB/16CPU 的硬上限。

#### Rakazo：默认 Docker，可选远端

- 默认 `docker`；只有显式配 `SANDBOX_PROVIDER=e2b/daytona/...` 且有 key 才切远端；无 key 时降级 `none` 而不是崩（`packages/adapters/src/sandbox-provider-env.ts` L4-L41）。
- provider 列表：docker/e2b/novita/daytona/createos/boat/boxd/railway/kubernetes/wuying/desktop/fake（`packages/adapters/src/sandbox-factory.ts` L71-L110）。
- Docker 容器规格：`CapDrop ALL`、`no-new-privileges`、`Memory=MemorySwap`、`NanoCpus`、`PidsLimit 2048`、`NetworkMode` 默认 `bridge`（`infra/sandboxes/supervisor/src/computer-spec.ts` L600-L625、`infra/sandboxes/supervisor/src/computer-spec.ts` L170-L190）。
- 镜像内 uid 1000、无运行时安装工具、Chromium/XVFB/noVNC 预装（`infra/sandboxes/computer/Dockerfile` L16-L69）。
- 工作区持久化：停容器前 `checkpointComputerWorkspace` 把 home 导出到 data volume，按 revision 保存；下次启动 `restoreComputerWorkspace` 导入（`packages/adapters/src/computer-workspace.ts` L316-L385、`packages/adapters/src/computer-workspace.ts` L57-L66）。
- Docker provider 声明能力 `graphical/pty/snapshots/takeover/persistentHome/multiScreen`（`packages/adapters/src/docker-sandbox.ts` L101-L125）。

**失效条件**

- `snapshots: true` 是 provider 能力声明；Docker 路径的实际「快照」是**工作区文件导出/导入**，不是 VM 内存/进程快照。容器停掉后进程状态丢失。
- 默认 `bridge` 网络不是网络隔离；要隔离需配 `networkMode` 与 host iptables。
- 远端 provider 的隔离强度/计费完全取决于第三方（E2B microVM、Daytona 等），代码只做适配。

#### 我们现在的实现

- 策略层：`SandboxPolicy` 四档（DangerFullAccess/ReadOnly/WorkspaceWrite/ExternalSandbox），`meet()` 只收紧不放宽（[sandbox/policy.rs#L50-L73](file:///D:/Downloads/Marguerite/core/src/sandbox/policy.rs#L50-L73)、[#L161-L175](file:///D:/Downloads/Marguerite/core/src/sandbox/policy.rs#L161-L175)）。
- 内核隔离：Linux Landlock、macOS Seatbelt；**Windows 明确 `Unsupported`**，不伪造（[security/os_sandbox.rs#L5-L14](file:///D:/Downloads/Marguerite/core/src/security/os_sandbox.rs#L5-L14)）。
- 实际执行：`CommandGuard` 正则拦截 rm -rf/sudo/format/关机/force push 等（[security/command_guard.rs#L20-L51](file:///D:/Downloads/Marguerite/core/src/security/command_guard.rs#L20-L51)）；`exec` 限定 cwd、超时、杀进程树、输出上限（[security/exec.rs#L1-L14](file:///D:/Downloads/Marguerite/core/src/security/exec.rs#L1-L14)）。
- 桌面自动化：`computer_use` 直接操控宿主机（截图/键鼠/UIA），不是隔离环境（[tools/computer_use.rs#L1-L22](file:///D:/Downloads/Marguerite/core/src/tools/computer_use.rs#L1-L22)、[desktop_automation/mod.rs#L1-L28](file:///D:/Downloads/Marguerite/core/src/desktop_automation/mod.rs#L1-L28)）。
- 没有容器/VM provider；`sandbox/` 下只有策略、审计、白名单、RPC，没有 provision/exec/snapshot 的 provider 抽象。

**判定：Windows 上我们明显更差；Linux/macOS 上「策略」接近、「隔离」仍差一层。**

- 凭据：Windows 的 `IsolationLevel::Unsupported` 是代码写死的；`exec` 只做命令级拦截，没有命名空间/容器；`computer_use` 的注释写明「原生输入直接操控」。
- 但我们的**策略表达**（四档 + meet + deny_write_paths + 网络）不比它们差；缺的是执行后端。

**改造成什么样**

- 见 §3.3 最小实现。

---

### 2.4 中断恢复（checkpoint / resume）

#### Rakazo：回合级转录断点 + 租约

- `TurnCheckpoint` 存 `version/provider/model/systemPrompt/pendingToolCallId/messages/historyMessageIds/effectOccurrences/executionMode`（`packages/adapters/src/turn-checkpoint.ts` L5-L20）。
- 恢复时：丢掉尾部 `assistant` 且 `stopReason=aborted|error` 的消息；模型/provider 变了就去掉 thinking 签名；`unresolvedTurnCheckpointCalls` 找出还没拿到结果的 tool call（L26-L67）。
- 存/取在 `Run.checkpoint` 列：`saveRunTurnCheckpoint` 带 `workerId + fence` 做 CAS，stale worker 写不进（`packages/db/src/run-turn-checkpoint.ts`）。
- 恢复时把 `effectOccurrences` 也恢复，保证 pending call 复用同一个 effect 序号（`packages/adapters/src/run-context.ts` L400-L460）。
- 租约：`Run.leaseOwner/leaseFence/leaseExpiresAt`；worker 续租 5 分钟，失去 lease 就退出（`packages/adapters/src/run-lifecycle.ts` L85-L131）。
- 接管（takeover）恢复：`takeover` / `takeover-skipped` 两种 checkpoint，释放后按状态继续（`packages/adapters/src/takeover-resume.ts` L1-L73）。

**为什么**

- 一次 run 可能跨越「等人批准」「人接管屏幕」「worker 崩溃」；只有把转录 + 待执行调用 + 副作用序号存下来，恢复才不会重复调用工具。
- fence 解决「同一个 run 被两个 worker 同时恢复」的脑裂。

**失效条件**

- 只恢复 transcript 与 effect 序号，**不恢复进程/桌面状态**；如果工具已经在宿主上产生了副作用（发邮件、下单），恢复仍可能重复（他们用 `ExternalEffect` 表做 occurrence 去重，但只覆盖声明过的 effect）。
- checkpoint 只存最近一次 turn；更早的历史靠消息表，不靠 checkpoint。
- 依赖 Postgres 行锁与 worker 协议；单机无 DB 时不可用。

#### OpenMausBot

- 回合被预算/模型上限截断时，写 handoff Markdown 文件：原任务、工具调用顺序、最后文本、下一步指令（`server/turn-continuation.ts` L24-L78）。
- routine 失败后 `requeueOnce`：只重试一次，`retryNote` 提示「先检查已做了什么」（`server/routine-recovery.ts` L130-L147）。
- 运行记录 `RuntimeStore` 用 SQLite 存 `Assignment` JSON，每次读都过 zod schema；旧版本记录直接拒绝，不半读（`server/runtime/store.ts` L110-L170）。

**为什么**

- 不追求「精确恢复」，追求「人能看懂 + 下一个 agent 能接手」；handoff 文件是给人和下一个 turn 的，不是给进程的。
- 一次重试 + 提示词是成本最低的兜底；他们明确不承诺「副作用幂等」。

**失效条件**

- handoff 依赖模型遵守「不要重做」；没有数据库级幂等。
- 只对「预算截断」写 handoff；普通崩溃不写。
- routine 只重试一次，第二次失败就停；长任务可能永远差最后一步。

#### 我们现在的实现

- 长任务 checkpoint：每任务一 JSON，原子写，重启后列 `running/queued_for_replay`，支持 `abandon/mark_for_replay/finalize`；**一期 replay = 整任务重发**（[agent/task_checkpoint.rs#L1-L24](file:///D:/Downloads/Marguerite/core/src/agent/task_checkpoint.rs#L1-L24)、[#L42-L57](file:///D:/Downloads/Marguerite/core/src/agent/task_checkpoint.rs#L42-L57)、[#L150-L155](file:///D:/Downloads/Marguerite/core/src/agent/task_checkpoint.rs#L150-L155)）。
- 计划路径：步骤级 checkpoint，每步记录 `stepId/status/artifacts/elapsed/tokens`，恢复时只补标 completed，runner 跳过已完成步骤；同时 append 到 harness ledger，文件丢了也能从账本恢复（[plan/checkpoint.rs#L1-L12](file:///D:/Downloads/Marguerite/core/src/plan/checkpoint.rs#L1-L12)、[#L52-L80](file:///D:/Downloads/Marguerite/core/src/plan/checkpoint.rs#L52-L80)、[#L101-L114](file:///D:/Downloads/Marguerite/core/src/plan/checkpoint.rs#L101-L114)）。
- RPC：`tasks.checkpoint.list/abandon/replay` 本地实现，不依赖侧车（[gateway/checkpoint_rpc.rs#L1-L80](file:///D:/Downloads/Marguerite/core/src/gateway/checkpoint_rpc.rs#L1-L80)）。
- 会话 fork/resume/replay：`sessions.fork/forkThroughTurn/resume/replay` 有真实实现，父会话只读、失败带码（[session/fork.rs#L1-L15](file:///D:/Downloads/Marguerite/core/src/session/fork.rs#L1-L15)）。
- **缺**：聊天回合进行中（tool call 已发出、结果未回）时崩溃，没有「转录 + pending call」的断点；`turn_attempts` 只记录尝试元数据（[persistence/session.rs#L192-L208](file:///D:/Downloads/Marguerite/core/src/persistence/session.rs#L192-L208)）。

**判定：长计划我们更好；聊天回合我们更差。**

- 凭据：`plan/checkpoint` 有步骤级 + 账本双写，Rakazo 的 checkpoint 只到 turn 级；但我们的 `stream_loop` 没有落 turn checkpoint，Rakazo 有。
- 我们的 `task_checkpoint` 一期 replay 是整任务重发，不能算「从断点接着跑」；计划路径才补上了步骤级。

**改造成什么样**

- 首改文件：`core/src/agent/stream_loop.rs`。
- 在执行每个 tool call **之前**，把 `{version, provider, model, system_prompt, pending_tool_call_id, messages, effect_occurrences}` 序列化进 `sessions.db` 的新表 `turn_checkpoints(session_id, task_id, fence, json, updated_at)`；tool 结果返回后清空/推进。
- 恢复：会话启动时先查未完成 checkpoint，恢复消息与 pending call；若 provider/model 变了，去掉 thinking 签名（照抄 Rakazo 的 `withoutThinkingFrom` 思路，但自己实现）。
- 幂等：副作用工具（写文件/发消息/下单）在执行前写 `effect_occurrences`，恢复时复用同一序号；**不要**用提示词「不要重复」当幂等。
- 量化验收：① 在 tool 执行中 kill 进程，重启后恢复 `pending=1`、消息条数与 kill 前一致（1 用例）；② 恢复后同一副作用工具只执行一次（用计数桩，1 用例）；③ fence 过期/另一 worker 抢占时拒绝写入（1 用例）。

---

### 2.5 上下文管理

#### Rakazo

- `Thread` 存 `historyCompactedUpToSeq`、`historyCompactionSummary`、`historyCompactionGeneration`、`historyCompactionRetryAfterSeq`（`packages/db/prisma/schema.prisma` L842-L847）。
- 消息有 `seq` + `@@unique([threadId, seq])`、`clientNonce` 唯一（`packages/db/prisma/schema.prisma` L861-L888）。
- 压缩用 `seq` 水位线，不是「删消息」；摘要单独存，重试有 `retryAfterSeq`，避免摘要超限后无限重试。

**为什么**：多进程/多客户端下，用数据库序列和唯一约束保证「压缩到哪、摘要属于哪一段」可复现；不物理删除历史。

**失效条件**：摘要模型失败时只能等 `retryAfterSeq`；`historyCompactionSummary` 是单段文本，丢失结构化维度（目标/进展/决策/下一步）。

#### OpenMausBot

- 每 thread 消息 JSON；`resumeCursors` 记每个 thread 的恢复游标（`server/store.ts` L168-L191）。
- 预算截断写 handoff（见 §2.4），不是自动压缩摘要。

**失效条件**：JSON 文件全量读写；没有 token 级预算/压缩质量指标。

#### 我们

- 4 层渐进压缩：折叠超长工具结果 → 结构化摘要（LLM 优先、规则兜底）→ 保留最近 8 轮原文 → 预压缩快照可回滚（[context/session.rs#L1-L12](file:///D:/Downloads/Marguerite/core/src/context/session.rs#L1-L12)）。
- 质量指标：`compression_ratio`、`last_mode`、`snapshot_count`；预算 128K、80% 告警、85% 触发、92% 硬压缩（L29-L45）。
- 8 层记忆注入有楼层开关（[memory/layers.rs#L1-L28](file:///D:/Downloads/Marguerite/core/src/memory/layers.rs#L1-L28)）。

**判定：我们更好（质量与可回滚），但跨进程原子性不如 Rakazo 的 DB 水位线。**

- 凭据：我们有 `rollback` 与 4 层策略；Rakazo 只有单段摘要 + seq 水位线。反过来，Rakazo 的压缩状态在 DB 行里，多个 worker 不会各写各的 JSON。

**改造成什么样（可选，不进 Top5）**

- 给 `SessionContext` 加 `compacted_up_to_seq` 水位线（对齐 Rakazo），把「压缩到哪」从文件内计数变成可对账的序列；保留现有 4 层与 rollback。

---

### 2.6 工具注册

#### OpenMausBot

- 引擎驱动注册表 `ProviderRegistry`：每个 `claude/codex/grok/...` 是一个 driver，有 `create/defaultConfig/decodeConfig/install`，可自定义 CLI 路径（`server/harness/registry.ts` L104-L130）。
- 工具不是一张全局表，而是按 bot/thread 组装：`agents-*-tools.ts` 按能力分组（person/pages/research/helper/devs/usage/widget 等），mcp 工具按 bot 配置注入。
- 工具调用有审批卡 `chat-tool-approval.ts`、重复调用守卫 `chat-repeat-guard.ts`、工具数量上限 `agents-tool-limit.ts`。

**为什么**：不同引擎的登录态/工具面不同；按 bot 组装才能让「这个 bot 能连 Gmail，那个不能」。

**失效条件**：工具面靠代码拼装，新增工具要改多处；没有统一 schema 校验（部分工具用 zod，部分手写）。

#### Rakazo

- `builtin-tools.ts` 定义 `ConnectorTool[]`（name/description/inputSchema），`partitionTools` 把 builtin / connector / MCP 分开；每次 run 组装 `RunTools { offered, builtins, connector, disabled }`（`packages/adapters/src/run-context.ts` L227-L234）。
- 工具参数用 zod schema；工具按 bot 的 `disabledBuiltinTools` 过滤（schema L727）。

**为什么**：一个 run 只拿「这次真正可用的工具」，避免模型调用不存在的工具；disabled 列表让用户按 bot 关闭危险工具。

**失效条件**：`partitionTools` 与 approval 的 exempt 列表是两套名单，容易漂移（新增工具忘了加 approval 就会被默认拒绝或默认放行）。

#### 我们

- `ToolRegistry` + `scoped()` 硬隔离视图：子体只暴露策略允许的工具，执行前判「白名单 → 只读 → 领地」（[mcp/registry.rs#L422-L439](file:///D:/Downloads/Marguerite/core/src/mcp/registry.rs#L422-L439)）。
- 能力目录 `tool_catalog.rs` 把工具分组写进系统提示（文件/执行/浏览器/桌面/媒体/记忆/协作/技能），并列出真实内置表面（[tool_catalog.rs#L1-L22](file:///D:/Downloads/Marguerite/core/src/agent/tool_catalog.rs#L1-L22)）。
- AgentRecord 有 `tools/skills` 字段，但对话时没有看到按 agent 过滤 registry 的生产消费（`agent_personality_hint` 只注入 prompt）。

**判定：相当，互有胜负。**

- 我们更好：`scoped` 注册表是硬隔离（策略在执行前判定），Rakazo 的 `RunTools` 只是「这次给哪些工具」，没有领地/只读策略。
- 我们更差：没有「按 agent 的动态工具面」；`AgentRecord.tools` 目前更像配置展示，未证明会裁剪 registry。
- 凭据：`ToolRegistry::scoped` 有 `ToolAccessPolicy`；`AgentRecord` 字段存在但 grep 不到按它过滤 registry 的调用。

**改造成什么样**（不进 Top5）

- 在构造 subagent registry 时，用 `AgentRecord.tools` 生成 `ToolAccessPolicy` 白名单；没登记的 agent 走默认全量（保持兼容）。量化：新增 1 用例「agent.tools=['read_file'] 时 list_tools 只返回 read_file」。

---

### 2.7 权限审批

#### Rakazo

- 三层名单：`APPROVAL_EXEMPT_TOOLS`（**shell/write_file/computer_act 等直接免审批**）、`APPROVAL_REQUIRED_BUILTIN_TOOLS`（生成图/视频、删 bot、云 agent、用户电脑 shell 等必须审批）、`EXPLICIT_APPROVAL_BUILTIN_TOOLS`（安全边界变更，不可自动审核）（`packages/core/src/action-approval.ts` L3-L77）。
- Connector 工具按名字模式判：动作动词（send/create/delete/pay/...）必须审批；只读动词（get/list/search/find/read）可免；复合动作必须审批（L79-L113）。
- 无人值守（webhook 触发）另有白名单：只读/查询类可跑，其余必须有人批（L191-L202）。
- 按 space 的规则表：`ActionApprovalRule { effect, matchKind, matchValue }`，可 `deny/ask/allow`。
- 并行工具调用：第一个需要审批的卡先发，其余等待（`ApprovalState.request`）。

**为什么**：把「什么必须问人」变成可测试的策略，而不是散在各工具里；无人值守场景不能弹卡，所以用白名单而不是超时。

**失效条件**

- **exempt 名单包含 `shell`、`write_file`、`computer_act`**——这只有在「工具跑在隔离容器里」时才安全；如果直接照搬到宿主机，就是 RCE。
- 名单与工具注册容易漂移；新增工具默认走 `toolRequiresApproval` 的兜底（connector 才判，内置工具不在名单就不问）。
- 审批超时/无人应答的行为要依赖 run 的 pause/resume；没有租约时可能卡住。

#### OpenMausBot

- 审批等级 `APPROVAL_MODES`，`live-approval.ts` 在每个审批决策时读取「当前会话保存的等级」，不是 turn 开始时的快照（`server/host/live-approval.ts` L12-L16）。
- 审批卡由 `ask-cards.ts`/`computer-asks-host.ts` 等生成；routine 无人值守有 `routine-unattended-approval` 测试与 `unasked-stop` 守卫。

**为什么**：运行中改审批等级要立即生效；无人值守不能等人，必须提前决定。

**失效条件**：等级来自 bot/thread 配置，配置错了就整体过松/过严；没有「按工具」的细粒度规则。

#### 我们

- `ApprovalGate`：**同一时刻仅一个挂起审批**，超时按 DENY，非交互默认拒绝（[guard/gateway.rs#L1-L6](file:///D:/Downloads/Marguerite/core/src/guard/gateway.rs#L1-L6)、[#L121-L149](file:///D:/Downloads/Marguerite/core/src/guard/gateway.rs#L121-L149)）。
- 全局注册表 `ApprovalRegistry` 按 id 找 gate，支持 WebUI/exec RPC/TUI 多宿主裁决（[guard/approval_registry.rs#L1-L11](file:///D:/Downloads/Marguerite/core/src/guard/approval_registry.rs#L1-L11)）。
- REST 面合并 Rust 与侧车两侧队列，侧车离线时显示「N 条待同步」（[gateway/approvals.rs#L1-L33](file:///D:/Downloads/Marguerite/core/src/gateway/approvals.rs#L1-L33)）。
- 风险等级 `Low/Medium/High` + `ApprovalOrigin` 溯源（[guard/gateway.rs#L12-L48](file:///D:/Downloads/Marguerite/core/src/guard/gateway.rs#L12-L48)）。

**判定：策略粒度与并发我们更差；fail-closed 与审计我们更好。**

- 我们更差：一次只能挂一个审批；没有「按工具/按参数/按 space」的规则表；没有无人值守白名单（routine 跑起来要么全问、要么全不问，取决于调用方）。
- 我们更好：超时 DENY、非交互 DENY 是写死的；侧车离线计数是真实读 SQLite，不伪造空队列。
- 凭据：`ApprovalGate::request_with_origin` 在已有 pending 时返回 `None`（L135-L138）；`approvals_list` 合并两侧队列。

**改造成什么样**

- 首改文件：`core/src/guard/gateway.rs`。
- 把「一个 gate 一个 pending」改成「一个 gate 多个 pending（Vec/HashMap）」，保留现有 `ApprovalGate` 超时语义；`ApprovalRegistry` 已按 id 索引，天然支持多个。
- 加 `ToolApprovalPolicy`：按工具名 + 参数模式 + 风险等级 + `unattended` 标志决定 `allow/ask/deny`；默认 `ask`（保持现状），显式 allow 只对只读工具。
- 加「无人值守」判定：routine / webhook 触发的 run 默认 `ask` 转 `deny`（而不是等超时），只读工具走 allow 白名单。
- 量化验收：① 3 个工具同时请求审批，3 个都能挂起并按 id 裁决（1 用例）；② 无人值守只读工具 0 张卡、写工具 100% 卡（1 用例）；③ 超时仍 DENY，非交互仍 DENY（回归 1 用例）。

---

## 3. 「主要是虚拟机怎么办」——结论与最小实现

### 3.1 两家到底是什么

| 层 | OpenMausBot | Rakazo |
|---|---|---|
| 每轮进程隔离 | bubblewrap：user/ipc/uts/cgroup/pid/net 命名空间 + seccomp + 只读系统盘 + HOME 私有 + 出网网关 + 凭证 broker；**仅 Linux Cloud home 默认开** | 无「每轮进程」层；工具直接在电脑容器里跑 |
| bot 的电脑 | Local VM = Docker/Podman 容器；Apple container = 轻量 VM；VPS = 用户 Docker over SSH；Cloud = Boat VM | 默认 Docker 容器（supervisor 创建）；可选 E2B/Daytona/Novita/CreateOS/Boat/Boxd/Railway/K8s/Wuying |
| 持久化 | 工作区目录绑定到宿主机；容器可停/起；无 VM 内存快照 | home 导出到 data volume，按 revision 保存；停容器前 checkpoint，启动时 restore |
| 计费 | Local 容器用本机资源；Boat 按开机时长计费，8h 自动停 | Local Docker 用本机资源；远端按第三方计费 |
| 隔离强度 | bwrap（中）< 容器（中高，cap-drop/no-new-privileges）< Boat VM（高） | 容器（中高，cap-drop/no-new-privileges）< E2B microVM（高） |
| 网络 | bwrap 强制 egress proxy；容器默认 bridge，安全检查**不含网络** | 容器默认 bridge；可配 internal/isolated 网络与 host iptables |

**结论：没有一家「每轮开 VM」。** 「虚拟机」在产品里指「bot 的电脑」：默认是容器，云端才是 VM。评论区的真问题是「bot 要一个能持续存在、能回滚、能隔离的电脑，怎么办」——答案是 **provider 抽象 + 工作区持久化/快照**，不是「引入 VirtualBox」。

### 3.2 我们缺什么

- **缺持久隔离环境**：现在只有「命令在工作区跑 + 命令护栏」，没有容器/VM 边界；Windows 上连 Landlock/Seatbelt 都没有。
- **缺快照/回滚**：`task_checkpoint` 存的是任务步骤元数据，不是文件系统/环境状态；没有「跑之前拍一张、失败还原」。
- **缺能力诚实报告**：没有 provider 就应显示 `unsupported`，而不是让用户以为有沙箱。`os_sandbox` 已诚实，但 `exec` 层没有 provider 概念。

### 3.3 最小实现（不改现有工具语义，先加后端）

1. **新增 provider trait**：`core/src/sandbox/mod.rs` 里加
   `SandboxProvider { fn kind(&self)->&str; fn capabilities(&self)->SandboxCapabilities; async fn provision(...); async fn exec(...); async fn snapshot(...); async fn restore(...); async fn destroy(...); }`。
   `SandboxCapabilities { graphical, pty, snapshot, persistent_home, takeover }`。没有实现就返回 `Unsupported`，不伪造。
2. **第一个后端：Docker（Windows 用 Docker Desktop/WSL2）**：`core/src/sandbox/docker.rs`。
   - `docker run -d --name marg-<session> --cap-drop ALL --security-opt no-new-privileges --pids-limit 512 --memory 4g --memory-swap 4g --cpus 2 --network none`（需要出网时显式 `bridge` + 代理）。
   - 挂载：`<data_dir>/sandbox/<session>/workspace` → `/workspace`；`home` 用 named volume。
   - 快照：`docker commit` 只存镜像层（不含挂载卷）；工作区快照用 `tar` 导出到 `<data_dir>/sandbox/snapshots/<id>.tar.zst`，记录 `sha256`。
   - 恢复：新建容器 + 导入工作区 tar；`snapshot` 记录 `{id, kind, image, volume, sha256, bytes, created_at}`。
3. **接线**：`core/src/security/exec.rs` 增加 `exec_in_sandbox()`；当 provider 可用且会话开启 `sandbox: docker` 时，工具执行走容器 `docker exec`，否则走现有 `sandboxed_exec`。`computer_use` 先不接（桌面转发复杂），只接 shell/文件/浏览器工具；桌面仍走 host 并保留审批。
4. **快照策略**：每个 run 开始前 `snapshot_before_run`；失败/用户回滚时 `restore`；保留最近 3 个/每个会话，超过按时间淘汰。把 snapshot id 写进 `TaskCheckpoint` 新字段，便于 `tasks.checkpoint` 查询。
5. **量化验收**：① 容器内写 `C:\Windows` 或 `/etc/passwd` 被拒绝（3 条探针，100% 拒绝）；② 写文件 → 快照 → 删除 → 恢复 → `sha256` 与快照记录一致；③ 1GB 工作区恢复 ≤ 30s（实测记录，不预设）；④ Docker 不存在时 `capabilities.snapshot=false` 且 UI 显示 `unsupported`，不静默降级。
6. **成本**：本机 Docker = 0 额外费用；不引入云 VM 默认路径。需要云端时再把同一 provider 接 E2B/Boat，按第三方计费。

**当前机器的硬事实**：`docker` 不在 PATH；`wsl -l -q` 输出是 WSL 帮助（未安装发行版）。所以上述 Docker 路径**在本机无法验证**，本文标「未验证」。要实现，必须由用户安装 Docker Desktop 或 WSL2 + Docker Engine——这是需要外部操作的前置条件。

---

## 4. Top 5 可借鉴点（首改文件 + 量化指标）

> 排序原则：先补「功能语义不成立」的，再补「体验/安全」的。每条都写「它怎么做的 / 我们为什么需要 / 首改文件 / 验收指标 / 判定」。

### Top 1 · bot 作为一等实体（身份 → 会话 → 记忆 → 定时任务四件套）

- **它怎么做的**：Rakazo `Bot` 表有 `thread`（`Thread.botId @unique`）、`computerId`、`modelProvider/modelId`、`disabledBuiltinTools`、`memoryDocuments`、`routines`（`packages/db/prisma/schema.prisma` L693-L760）；OpenMausBot `BotRecord` + `workspaces/<bot>` + `SOUL.md` + routine `botId`（`server/store.ts` L168-L191、`server/bot-box/plan.ts` L166-L169）。
- **为什么**：没有归属，「多 bot」只是多个 system prompt；记忆会串、定时任务会跑错 bot、历史会混。
- **我们现状**：`AgentRecord` 有身份字段（[agent/store.rs#L19-L44](file:///D:/Downloads/Marguerite/core/src/agent/store.rs#L19-L44)），`sessions` 表没有 agent 列（[persistence/session.rs#L170-L208](file:///D:/Downloads/Marguerite/core/src/persistence/session.rs#L170-L208)），`ScheduleStore` 只按 session（[schedule/mod.rs#L108-L118](file:///D:/Downloads/Marguerite/core/src/schedule/mod.rs#L108-L118)）。
- **首改文件**：`core/src/persistence/session.rs`（sessions 表加 `agent_id`、`agent_default`；`session_messages` 不变）。
- **改造成什么样**：`AgentRecord` 增加 `default_session_id`；`memory` 查询按 `agent_id` 过滤；`schedule` 的 `Reminder` 增加 `agent_id`；`team::real_executor` 的 `session#node` 继承父 agent，私有记忆写节点 id。
- **量化指标**：① bot A 写记忆后 bot B 召回命中数 = 0（1 用例）；② bot A 的 routine 只写 bot A 的 session（1 用例）；③ 重启后 bot A 的 session/memory/routine 各恢复 1 条（1 用例）。
- **判定**：**我们更差**。凭据：sessions 表结构 + AgentRecord 无默认会话指针。

### Top 2 · 独立于对话的持久调度

- **它怎么做的**：Rakazo `routine.wakeup` 入 Graphile Worker + `Run.wakeAt` + `clientNonce` 唯一 + `findPendingRoutineTick` 合并（`packages/adapter-kit/src/background-jobs.ts` L92-L96、`packages/adapters/src/routine-coalescing.ts` L24-L127）；OpenMausBot `startDueTimer` + `schedulerDueOf` + 启动补跑（`server/routines.ts` L942-L946、`server/due-timer.ts` L43-L102）。
- **为什么**：定时任务的语义是「到点自己跑」，不能以「用户发消息」为触发条件。
- **我们现状**：只在 `chat.rs#L276-L298` 回合末触发；`automation::tick` 无生产调用。
- **首改文件**：`core/src/schedule/mod.rs`。
- **改造成什么样**：加 `next_due_at/due_all` + `ScheduleRunner`（tokio 30s interval，可配）；启动时补一次；`at` 错过标 `missed` 不补跑，`every` 推进到未来锚点；删掉 chat 回合末的全局触发。
- **量化指标**：① 启动后 ≤30s、无任何 chat 请求也能产生 `schedule.due`（1 用例）；② 重启后 `missed=1` 且不补跑（1 用例）；③ `cron.list.next_run` 与实际触发误差 ≤1s（1 用例）。
- **判定**：**我们明显更差**。凭据：唯一触发点在对话回合内。

### Top 3 · 回合级断点续跑（转录 + pending tool call + 副作用序号）

- **它怎么做的**：`TurnCheckpoint` + `Run.checkpoint` + `leaseOwner/leaseFence` + `effectOccurrences`（`packages/adapters/src/turn-checkpoint.ts` L5-L67、`packages/adapters/src/run-context.ts` L400-L460、`packages/adapters/src/run-lifecycle.ts` L85-L131）。
- **为什么**：tool call 已发出、结果未回时崩溃，重跑整轮会重复副作用；只重发任务又丢上下文。
- **我们现状**：`plan` 有步骤级 checkpoint；`stream_loop` 没有 turn checkpoint；`task_checkpoint` 一期 replay 整任务重发（[task_checkpoint.rs#L11-L18](file:///D:/Downloads/Marguerite/core/src/agent/task_checkpoint.rs#L11-L18)）。
- **首改文件**：`core/src/agent/stream_loop.rs`。
- **改造成什么样**：tool 执行前落 `turn_checkpoints`（session/task/fence/json），执行后清；恢复时重建消息 + pending call；副作用工具用 `effect_occurrences` 复用序号；不要用提示词当幂等。
- **量化指标**：① kill 在 tool 执行中，恢复 `pending=1`、消息条数一致（1 用例）；② 副作用工具只执行一次（计数桩，1 用例）；③ stale fence 写入被拒（1 用例）。
- **判定**：**聊天回合我们更差，长计划我们更好**。凭据：`plan/checkpoint` 有账本双写；`stream_loop` 无 turn checkpoint。

### Top 4 · 沙箱 provider + 工作区快照/回滚

- **它怎么做的**：Rakazo `SandboxProvider` 能力声明 + `checkpointComputerWorkspace` 导出/导入 + 停容器前保存（`packages/adapters/src/docker-sandbox.ts` L101-L125、`packages/adapters/src/computer-workspace.ts` L316-L385）；OpenMausBot bwrap + 容器 + Boat 三层（§2.3）。
- **为什么**：这是「虚拟机怎么办」的真正答案：隔离后端可替换，工作区可持久化/可回滚，能力要诚实。
- **我们现状**：Windows `Unsupported`；只有命令级护栏；没有 provider/快照。
- **首改文件**：`core/src/sandbox/mod.rs`。
- **改造成什么样**：见 §3.3（trait + Docker 后端 + snapshot/restore + `exec` 接线 + 能力诚实）。
- **量化指标**：① 容器外路径写入 100% 拒绝（3 探针）；② 快照→删除→恢复 `sha256` 一致；③ 1GB 恢复 ≤30s（实测）；④ Docker 缺失时 `snapshot=false` 且显示 `unsupported`。
- **判定**：**Windows 上明显更差；策略层不差，执行后端缺失**。

### Top 5 · 审批策略矩阵（按工具/参数/无人值守，而非单门 + 全问）

- **它怎么做的**：Rakazo 三层名单 + connector 动词模式 + 无人值守白名单 + space 规则（`packages/core/src/action-approval.ts` L3-L202）；OpenMausBot live approval level（`server/host/live-approval.ts` L12-L16）。
- **为什么**：全问会让 routine 卡死；全不问会放行破坏性操作。需要按「工具 + 触发来源」决定。
- **我们现状**：单 pending、无规则表、无无人值守白名单（[guard/gateway.rs#L1-L6](file:///D:/Downloads/Marguerite/core/src/guard/gateway.rs#L1-L6)）。
- **首改文件**：`core/src/guard/gateway.rs`。
- **改造成什么样**：多 pending + `ToolApprovalPolicy { allow/ask/deny }`（默认 ask；只读工具可 allow；无人值守写操作 deny 而非等超时）；保留 timeout/fail-closed。
- **量化指标**：① 3 个并行审批可同时挂起/裁决（1 用例）；② 无人值守只读 0 卡、写 100% 卡（1 用例）；③ 超时/非交互仍 DENY（回归 1 用例）。
- **判定**：**策略粒度我们更差；fail-closed/审计我们更好**。

---

## 5. 反例清单（不要照搬）

| # | 不要照搬 | 它为什么可以这样 | 我们为什么不行 |
|---|---|---|---|
| 1 | Rakazo 的 `APPROVAL_EXEMPT_TOOLS` 把 `shell`、`write_file`、`computer_act` 免审批（`packages/core/src/action-approval.ts` L3-L31） | 这些工具跑在隔离电脑容器里，容器本身是边界 | 我们的 `computer_use`/`exec` 直接跑在宿主机；照搬 = 宿主机 RCE |
| 2 | Rakazo 的 `MarkdownMemoryStore.search`：全表读出后 `content.toLowerCase().includes(q)`，`score` 恒为 1（`packages/memory/src/index.ts` L52-L72） | 数据量小、够用即可 | 我们有 SQLite FTS5 + 向量 + 8 层召回；换成全表 includes 是明显倒退 |
| 3 | Rakazo 的 `Thread.botId @unique`：一个 bot 只有一个 thread（`packages/db/prisma/schema.prisma` L832） | 产品定义「bot 就是一个联系人」，一个对话够了 | 我们的 session 支持多话题/分支（`session/fork`）；收窄成单 thread 会丢能力 |
| 4 | OpenMausBot 的每 thread 一个 JSON 消息文件（`server/store.ts` L206） | 单进程桌面应用，文件便于备份/迁移 | 我们是网关 + 多宿主 + 侧车，多进程并发写整文件会丢更新；我们已有 SQLite |
| 5 | OpenMausBot 的「重试前提示词 `retryNote`」当幂等（`server/routine-recovery.ts` L143-L147） | 一次重试 + 模型自觉，成本低 | 我们不能把副作用安全寄托在模型遵守提示；需要 effect ledger/幂等键 |
| 6 | OpenMausBot 的 bwrap 当「跨平台沙箱」 | 它只在 Linux Cloud home 默认开（`server/bot-box/detect.ts` L63-L72） | Windows/macOS 本地没有 bwrap；照搬会得到「看起来有沙箱、实际没有」 |
| 7 | Rakazo 的 `@once` + 多 cron + 不均匀间隔相位（`packages/core/src/cron.ts` L16-L32、`packages/core/src/cron.ts` L401-L431） | 产品要「一次性/每 N 天」的精细语义 | 我们先补「到点自己跑」；一上来支持这套自定义语义会把调度器复杂度翻倍，且容易配错 |
| 8 | Rakazo 容器默认 `NetworkMode: bridge` 当「网络隔离」（`infra/sandboxes/supervisor/src/computer-spec.ts` L623） | 它另有 `internal/isolated` 选项与 host iptables | 默认 bridge 仍可出网；不能把「容器」直接说成「断网沙箱」 |
| 9 | OpenMausBot 的 `dockerSecurityIsHardened` 不含网络检查（`server/container-computer.ts` L766-L797） | 网络由边界/上层负责 | 我们若照搬，会把「cap-drop 了」误当成「网络也隔离了」 |

---

## 6. 「多 bot 各自记忆/定时任务」映射到我们的模块

| 能力 | 映射模块（真实路径） | 现状 | 要补的字段/行为 |
|---|---|---|---|
| bot 身份 | [agent/store.rs](file:///D:/Downloads/Marguerite/core/src/agent/store.rs) `AgentRecord`；[persona/mod.rs](file:///D:/Downloads/Marguerite/core/src/persona/mod.rs) | 有 identity/system_prompt/skills/tools；无默认会话 | `default_session_id`、`memory_scope`、`routine_owner` |
| bot 历史 | [persistence/session.rs](file:///D:/Downloads/Marguerite/core/src/persistence/session.rs) `sessions/session_messages` | 按 session_id，无 agent 列 | `agent_id`、`agent_default`；默认会话指针 |
| bot 记忆 | [memory/layers.rs](file:///D:/Downloads/Marguerite/core/src/memory/layers.rs)、`memory::long_term`/`short_term` | 按会话/项目；8 层可关 | 每层查询加 `agent_id` scope；NULL=共享 |
| bot 定时任务 | [schedule/mod.rs](file:///D:/Downloads/Marguerite/core/src/schedule/mod.rs)、[automation/mod.rs](file:///D:/Downloads/Marguerite/core/src/automation/mod.rs) | Reminder 只有 session；automation tick 未接生产 | `Reminder.agent_id`；`ScheduleRunner`；`AutomationManager::tick` 接 gateway |
| bot 的电脑 | [sandbox/mod.rs](file:///D:/Downloads/Marguerite/core/src/sandbox/mod.rs)、[security/exec.rs](file:///D:/Downloads/Marguerite/core/src/security/exec.rs) | 策略 + 命令护栏，无 provider | `SandboxProvider` + per-agent `home/volume` + snapshot |
| bot 的工具面 | [mcp/registry.rs](file:///D:/Downloads/Marguerite/core/src/mcp/registry.rs) `scoped()` | 子体有 scoped policy；AgentRecord.tools 未接线 | 用 `AgentRecord.tools` 生成 `ToolAccessPolicy` |
| bot 的协作 | [team/formation.rs](file:///D:/Downloads/Marguerite/core/src/team/formation.rs) `MemoryScope`；[team/real_executor.rs](file:///D:/Downloads/Marguerite/core/src/team/real_executor.rs) `session#node` | Task/Shared 两档；子体 session 派生 | 子体继承父 agent 的共享记忆，节点私有写 `agent_id=<node>` |

**产品形态建议**：不新增页面。bot 身份/记忆/定时任务都通过现有对话 + 设置承载；左侧栏仍只有一个会话列表，bot 作为「会话的拥有者」显示在标题/设置里，而不是再开一个 bot 管理页。

---

## 7. 可运行证据与未验证清单

### 7.1 已运行（有输出）

**A. GitHub API 元数据 / 许可证**

```text
milind-soni/OpenMausBot  stars=11199 forks=1526 license=Apache-2.0 default=main
elie222/rakazo          stars=6719  forks=1185 license=Apache-2.0 default=main
OpenMausBot branches=1575 tags=95
rakazo        branches=100  tags=18
```

**B. 浅克隆**

```text
OpenMausBot clone exit=0, 6599 files, HEAD f52effc1a5871e4e54b3d2c699336a28c6cb1f97
rakazo       clone exit=0, 4005 files, HEAD 28e1ba52cc7a368c3f00a46908cc2f0e221fe6e3
```

**C. 本仓库模块测试（来自 2026-11-03 06:49 构建的预编译 lib test 二进制）**

```text
schedule::tests            18 passed; 0 failed; 5227 filtered out
agent::task_checkpoint::tests  5 passed; 0 failed
plan::checkpoint::tests        2 passed; 0 failed
sandbox::policy::tests        13 passed; 0 failed
```

命令：

```powershell
& 'D:\Downloads\Marguerite\target-verify-orch\debug\deps\marguerite_core-0ae49d33f69d8d89.exe' 'schedule::tests'
& ... 'agent::task_checkpoint::tests'
& ... 'plan::checkpoint::tests'
& ... 'sandbox::policy::tests'
```

**重要限定**：这不是一次新鲜编译。`cargo test -p marguerite-core --lib schedule::tests` 在当前工作区**编译失败**，失败点在 `core/src/tools/media_edit.rs:1264`（`E0502 cannot borrow project.intent as immutable because it is also borrowed as mutable`）以及其他 4 个错误；该文件 mtime 为 2026-11-03 07:53，属于并发会话的未提交改动，不是本次研究引入。上述测试二进制构建于 06:49，早于该文件改动；`schedule/mod.rs`、`task_checkpoint.rs`、`plan/checkpoint.rs`、`sandbox/policy.rs` 的 mtime 均早于 06:49，因此对这些模块的结果有效，但**不代表全仓当前源码可编译**。按仓库 §8，本次未运行 `scripts/verify.sh --clean --all`，不声称「全绿」。

### 7.2 已运行但失败（作为环境事实记录）

**Docker / WSL 不可用**

```text
docker --version  → 无法将“docker”项识别为 cmdlet/函数/脚本文件
wsl -l -q         → 只打印 WSL 帮助，未列出任何发行版
```

这就是 §3.3 的 Docker 后端在当前机器**无法验证**的原因。需要用户安装 Docker Desktop 或 WSL2 + Docker Engine；这是外部前置条件，不是我能在代码里补的。

### 7.3 未验证（明确标注）

- **外部仓库的测试一个都没跑**：没有 `pnpm install`，没有启动 Rakazo 的 Postgres/Docker，也没有跑 OpenMausBot 的 Node 测试。所有外部行为结论均为**源码核对**。
- **§3.3 的 Docker provider 未实现、未运行**：是设计，不是完成。
- **Top 1–5 的量化指标未执行**：是验收标准，不是已有结果。
- **OpenMausBot 的 95 tags / 1,575 branches**：来自 GitHub API 分页计数；`git ls-remote` 在第二次尝试时网络失败，所以没有用本地 ref 复核。clone 是单分支浅克隆，本地只有 `main`。

### 7.4 清理记录

```text
E:\trae-research-20261103\OpenMausBot  → 删除
E:\trae-research-20261103\rakazo       → 删除
E:\trae-research-20261103              → 删除空目录
```

清理后检查 `D:\Downloads\Marguerite` 下无 `OpenMausBot`/`rakazo` 文件残留（见最终 `git status` 与目录检查）。

---

## 8. 克隆后读过的关键文件

### OpenMausBot（HEAD `f52effc`）

- `server/bot-box/plan.ts`：`planBox`、`bwrapArgs`、`visibleInBox`
- `server/bot-box/box.ts`：`BoxRunner.wrap`、credential broker、seccomp、egress 代理
- `server/bot-box/detect.ts`：`detectBox`、`probeBwrap`
- `server/container-computer.ts`：`containerRunArgs`、`dockerSecurityIsHardened`
- `server/local-vm-settings.ts`、`server/local-vm-seat-pool.ts`
- `server/vps-computer.ts`：SSH Docker / VPS 容器
- `server/host/cloud-computer-power.ts`：Boat 计费/空闲/8h 自动停
- `server/routines.ts`、`server/routine-due.ts`、`server/due-timer.ts`
- `server/routine-recovery.ts`、`server/routine-execution.ts`
- `server/turn-continuation.ts`：handoff
- `server/team-memory.ts`：团队记忆 propose/accept
- `server/runtime/store.ts`：Assignment SQLite + zod
- `server/store.ts`：BotRecord / messages-<thread>.json
- `server/system-prompt.ts`、`server/harness/registry.ts`
- `server/drivers/builtIn.ts`、`server/drivers/agents-*-tools.ts`（抽样）
- `docs/` 下 VM/Boat/approval/self-hosting 相关文档（抽样）

### Rakazo（HEAD `28e1ba5`）

- `packages/db/prisma/schema.prisma`：Bot/Thread/Message/Run/Routine/MemoryDocument/Computer
- `packages/adapters/src/turn-checkpoint.ts`
- `packages/adapters/src/run-context.ts`：save/restore checkpoint effects
- `packages/adapters/src/run-lifecycle.ts`：lease/fence/wakeAt
- `packages/adapters/src/takeover-resume.ts`
- `packages/adapters/src/routine-coalescing.ts`、`routine-backoff.ts`
- `packages/adapters/src/docker-sandbox.ts`、`e2b-sandbox.ts`、`sandbox-factory.ts`、`sandbox-provider-env.ts`
- `packages/adapters/src/boat-sandbox.ts`
- `packages/adapters/src/computer-lifecycle.ts`、`computer-workspace.ts`
- `packages/memory/src/index.ts`
- `packages/core/src/cron.ts`、`action-approval.ts`
- `packages/adapter-kit/src/types.ts`：MemoryScope、BackgroundJob
- `apps/api/src/routines.ts`
- `apps/worker/src/index.ts`
- `infra/sandboxes/computer/Dockerfile`
- `infra/sandboxes/supervisor/src/computer-spec.ts`
- `packages/adapters/src/builtin-tools.ts`（抽样）

---

## 9. 一句话总结

**该抄的不是「虚拟机」，是「归属 + 调度 + 断点 + provider + 策略」五件事。**
其中前两件（bot 归属、独立调度）是我们现在**功能语义不成立**的缺口；后三件是安全与可靠性缺口。
沙盒的正确答案是「可替换的 provider + 工作区快照/回滚 + 能力诚实」，而不是把 VM 当卖点。
