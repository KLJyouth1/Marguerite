# PlanRun 终态假成功诊断

- 日期：2026-11-06
- 范围：Rust `PlanRun`、自动/手动/并行三条 runner、相关网关 RPC、长时任务与计划 checkpoint。
- 证据基线：当前工作树（含其他会话的未提交改动）；另用 `git diff` 核对了「修订不存在」与完成门禁附近的 HEAD → 工作树变化。
- 验证边界：按任务约束，未执行 `cargo build/test/clippy`、前端构建或真实 RPC。本文给出的是逐行静态证据与确定性复现路径，不把静态推导写成「运行时已复现」。

## 1. 根因判断

**代码层面是三个可独立修复的缺陷；架构层面共享一个根因：已接收、步骤执行结束、完成门禁通过被当成同一件事，且没有单一终态裁决与统一提交点。**

1. **永久 `running` 是生命周期收尾缺口。** 后台执行体提前返回 `Err` 时，网关只丢弃或记录错误，没有保证 `PlanRun` 进入终态。当前并行路径可直接证实；串行「修订不存在」这一特定分支在当前工作树已补上失败收尾，不能再列为现行未修缺陷。
2. **顶层 `executed:true` 是 RPC 契约错误。** 它写出时只完成了 `tokio::spawn`，不证明目标校验、步骤派发、结果回填、终态落盘或完成门禁中的任何一项已经完成。
3. **完成门禁后的状态分叉是终态写入顺序错误。** 自动计划路径先写 `PlanRun`、长时任务、计划 checkpoint 的终态，再做完成门禁。当前工作树只在门禁失败后补写长时任务为失败，尚未纠正 `PlanRun=completed` 与 `checkpoint=succeeded`。

因此：

- 给后台错误补收尾，**不能**让提前返回的 `executed:true` 变诚实。
- 把 `executed:true` 改成接收标记，**不能**让已创建的 run 自动进入终态。
- 只修长时任务，**不能**让计划快照与 checkpoint 跟随完成门禁。
- 三项都需要修，但应共用同一个最终裁决结果，而不是继续各写各的状态。

## 2. 状态机与代码位置

### 2.1 `PlanRun` 状态机与存储

| 项目 | 位置 | 判据 |
|---|---|---|
| `RunStatus` 定义 | `core/src/plan/mod.rs:87-140` | 非终态含 `queued/running/paused/blocked`；`completed/cancelled/superseded/partial/failed` 由 `is_terminal()` 判为终态。 |
| `PlanRun` 字段 | `core/src/plan/mod.rs:300-344` | 真相字段为 `status/state_revision/current_step_id/steps/finished_at/terminal_reason`。 |
| 创建运行 | `core/src/plan/mod.rs:1151-1209` | `start_run_for` 在 1190 行直接写入 `RunStatus::Running`，1208 行保存；此后任何早退都必须有人收尾。 |
| 步骤推进 | `core/src/plan/mod.rs:1241-1276` | 当前步骤完成后调用 `settle_run_status`，并广播前的快照已经可以是从步骤计数得到的 `completed`。 |
| 单步失败 | `core/src/plan/mod.rs:1281-1308` | 标失败、阻塞下游，再由 `settle_run_status` 决定继续、`partial` 或 `failed`。 |
| 唯一按步骤计数收口函数 | `core/src/plan/mod.rs:2442-2485` | 只要仍有 `pending/in_progress`，2451-2463 行就保持/恢复 `running`；没有可运行步骤时才按 completed/failed/blocked 计数写终态。 |
| runner 兜底收口入口 | `core/src/plan/mod.rs:3475-3485` | `settle_run` 只重复上述步骤计数裁决；它不能把「步骤全完成但完成门禁失败」改成 `partial`。 |
| 启动前失败收尾 | `core/src/plan/mod.rs:3487-3514` | 当前工作树新增 `fail_run_before_start`：非终态 run 改为 `failed`，未启动步骤改 `blocked`，写 `terminal_reason`、递增状态版本并保存。 |
| 计划快照位置 | `core/src/plan/mod.rs:448-468,609-613,660-662,899-955` | 进程内单例 `PlanStore`；按会话异步写入 `Config::data_dir()/plans/<session>.json`。 |
| 对外运行视图 | `core/src/plan/mod.rs:2750-2778` | RPC/事件中的 `status/stateRevision/terminalReason/finishedAt` 均直接来自 `PlanRun`。 |

### 2.2 网关入口与 runner

| 路径 | 网关入口 | 执行体与返回方式 |
|---|---|---|
| 聊天自动拆解 | `core/src/gateway/chat.rs:3595-3608` | `run_turn` 内 `await run_autonomous`，不是 fire-and-forget；runner 位于 `core/src/plan/runner.rs:647-1447`。 |
| `plans.run` | 方法登记于 `core/src/gateway/methods.rs:545-550`；实现于 `core/src/plan/mod.rs:3173-3203` | 只创建 `running` 实例并返回快照，不负责执行。 |
| `plans.implement` | `core/src/gateway/methods.rs:1371-1485` | 1418-1425 行创建/恢复 run；1470-1480 行后台 spawn `run_plan_revision_steps`，错误被 `let _ = ...await` 丢弃；1481-1485 行立即返回运行中快照。 |
| `plans.resume` | `core/src/gateway/methods.rs:1493-1565` | 1550-1560 行同样后台 spawn 并丢弃 `Err`，随后立即返回。 |
| `plans.parallel.run` | `core/src/gateway/methods.rs:1623-1688` | 1656-1668 行后台 spawn，错误只记日志；1672 行立即返回顶层 `executed:true`。 |
| 手动串行执行体 | `core/src/plan/runner.rs:1487-1813` | 按既有修订逐步执行，1758-1797 行收尾。 |
| 并行执行体 | `core/src/plan/runner.rs:1995-2243` | 2016-2027 行做执行前校验，2135-2217 行执行，2220-2242 行回填、收口、广播。 |

## 3. 缺陷一：哪些路径会留下永久 `running`

### 3.1 现行可确定触发：并行执行前校验失败

**最小复现输入**：已有 `running` 的 run、配置了模型 Key、调用 `plans.parallel.run` 时传一个不存在的 `stepId`。

触发路径：

1. `core/src/gateway/methods.rs:1650-1656`：只检查 Key 非空，然后 spawn。
2. `core/src/gateway/methods.rs:1669-1672`：读取到 run 快照后立即返回 `{run, executed:true}`。
3. 后台进入 `core/src/plan/runner.rs:2016-2017` 的 `parallel_snapshot(...)?`。
4. `core/src/plan/mod.rs:1963-1976`：未知步骤在 1969-1976 行生成 `PLAN_STEP_NOT_FOUND` 错误。
5. `core/src/plan/runner.rs:2016-2017` 的 `?` 让执行体在结果回填前直接返回 `Err`；因此到不了 2220 行 `parallel_apply`、2223-2235 行终态处理和 2236-2241 行终态事件。
6. `core/src/gateway/methods.rs:1665-1667`：网关只执行 `tracing::warn!`，不写 `PlanRun`、不发布失败事件。
7. 创建时写入的 `running`（`core/src/plan/mod.rs:1190`）没有其他 writer 收口，且 `settle_run` 即便被调用也会因仍有 `pending/in_progress` 而保持 `running`（`core/src/plan/mod.rs:2451-2463`）。

同一类早退还包括：

- 没有待并行步骤：`core/src/plan/runner.rs:2018-2020` 的 `bail!`。
- 依赖未满足：错误由 `core/src/plan/mod.rs:1978-1990` 或 2067-2078 产生，同样在 `runner.rs:2016-2017` 提前返回。
- 隐式依赖审计失败：`core/src/plan/runner.rs:2021-2027` 提前返回。

**结论：这是当前工作树中「后台 Err 被网关消化、run 无终态」的直接证据，不依赖任何猜测。**

### 3.2 「修订不存在就 bail!」：HEAD 中有缺陷，当前工作树已补但未验证

当前代码路径已经变为：

1. `core/src/plan/runner.rs:1495-1497`：找不到修订时先调用 `fail_run_before_start(run_id, "revision_not_found")`。
2. `core/src/plan/mod.rs:3492-3513`：把 run 收为 `failed`，未启动步骤收为 `blocked`，保存并递增状态版本。
3. `core/src/plan/runner.rs:1498-1505`：广播 `PlanRun=failed`。
4. `core/src/plan/runner.rs:1506-1517`：发布 `PLAN_REVISION_NOT_FOUND` 错误后才 `bail!`。
5. 虽然 `core/src/gateway/methods.rs:1470-1480` 和 1550-1560 仍丢弃后台 `Err`，但这条特定路径在返回错误前已完成 `PlanRun` 收尾，不再因该 `bail!` 留下 `running`。

`git diff` 证实 HEAD 此处原来只有直接 `bail!`，当前失败收尾与回归测试都是未提交新增内容。测试位于 `core/src/plan/runner.rs:2584-2630`，断言错误返回、`failed` 终态、终态事件、无剩余可运行步骤。**按本轮约束未运行该测试，所以只能称「代码与回归用例已存在」，不能称「测试已通过」。**

### 3.3 现行另一触发：手动串行 Goal 护栏停止只 `break`

`run_plan_revision_steps` 与自动 runner 的护栏收尾不对称：

- 自动 runner 在 `core/src/plan/runner.rs:891-900` 遇到 `GoalGuardDecision::Stopped` 时会调用 `cancel_and_broadcast`。
- 手动串行 runner 在 `core/src/plan/runner.rs:1554-1562` 遇到相同决策时只设置 `stopped_reason` 并 `break`，没有取消 run。
- 停止原因包括 `missing_goal/stale_revision/paused/blocked/complete/not_armed/max_goal_rounds`，见 `core/src/goal/runner_guard.rs:8-31,80-141`。
- 手动 runner 随后调用 `settle_run`（`core/src/plan/runner.rs:1758-1766`）；若步骤仍为 `pending/in_progress`，`core/src/plan/mod.rs:2451-2463` 会保持 `running`。
- 由于此时 `stopped_reason` 不是 `completed`，`runner.rs:1765` 的「running 且原本 completed → failed」条件也不命中。
- 最终长时任务在 `runner.rs:1773-1777` 被写为失败，checkpoint 在 1782-1790 行被写为 `cancelled`，但 1791-1797 行广播的 `PlanRun` 仍是 `running`。

这条路径同时证明：三套状态不只在完成门禁后会分叉，护栏停止时也会分叉。

### 3.4 现行另一机制：手动串行 dispatch 无墙钟上限

- 手动串行路径在 `core/src/plan/runner.rs:1611-1615` 直接 `await orch.dispatch(...)`，没有 `tokio::time::timeout`。
- 自动路径在 `core/src/plan/runner.rs:1002-1022` 有总预算与 `timeout`。
- 并行路径在 `core/src/plan/runner.rs:1873-1897` 也有总预算与 `timeout`。

若手动路径的 dispatch future 永不完成，执行体就永远到不了 1758 行收尾，run 会一直 `running`。这里能由代码确认的是**无界等待机制**；未用真实卡死 provider 做运行时复现。

## 4. 缺陷二：`executed:true` 在哪写出，离真正完成还差什么

### 4.1 写出点与真实含义

写出点是 `core/src/gateway/methods.rs:1672`：

- 前置条件只有：Key 非空（1651 行）、已调用 `tokio::spawn`（1656-1668 行）、当前能读到 run 快照（1670-1672 行）。
- 因而它的真实含义至多是「后台任务已受理/已调度」，不是「已经执行」，更不是「已经成功完成」。

真正执行还必须经过：

1. 目标选择与依赖校验：`core/src/plan/runner.rs:2016-2020`。
2. 隐式依赖审计：2021-2027 行。
3. 各波次 spawn 与 join：2135-2217 行。
4. 每步真实 dispatch：1842-1961 行。
5. 聚合结果回填：`core/src/plan/runner.rs:2219-2222` → `core/src/plan/mod.rs:2197-2245`。
6. 步骤状态、运行终态、清单、状态版本与快照保存：`core/src/plan/mod.rs:2206-2244`。
7. 终态 checkpoint（仅当 run 已终态）与终态事件：`core/src/plan/runner.rs:2223-2241`。

该并行执行体只有步骤级产物核验（`core/src/plan/runner.rs:1900-1917`），没有自动路径 1304-1408 行那样的整体 `CompletionGate::evaluate`；所以顶层 `executed:true` 也不可能代表整体完成门禁通过。

### 4.2 不要混淆两个 `executed`

- RPC 顶层 `executed:true`：`core/src/gateway/methods.rs:1672`，在后台工作前返回，是缺陷。
- `run.parallelBatch.executed:true`：`core/src/plan/mod.rs:2220-2227`，在拿到逐步结果并回填时写出，表示「这些结果来自真实 Orchestrator，而非离线 simulated」，不是同一字段，也不能反证顶层写法合理。

## 5. 缺陷三：三套状态在哪里，谁是真相源，何时分叉

### 5.1 三套状态及各自权威范围

| 状态 | 存储与位置 | 当前权威范围 |
|---|---|---|
| `PlanRun.status` | 进程内 `PlanStore` + `data_dir/plans/<session>.json`；`core/src/plan/mod.rs:300-344,448-468,899-955` | 计划卡片、步骤与 `plans.checklist/list` 的计划运行事实；runner 在门禁前把它当终态真相源。 |
| `LongRunningTask.status` | 进程内 `LongRunningScheduler` + `long_running.db`；`core/src/automation/long_running.rs:53-85,98-121,360-368,440-480` | 后台长任务面板与心跳/恢复语义；由 `complete/fail` 分别写 `completed/failed`（276-296 行）。 |
| 计划 `TaskCheckpoint.status` | `data_dir/checkpoints/<run_id>.json`；`core/src/agent/task_checkpoint.rs:41-80,101-117,182-203` | 崩溃恢复、步骤续跑与在飞任务判定；`plan::checkpoint::finalize` 只是转发到该 store，见 `core/src/plan/checkpoint.rs:182-188`。 |

**没有覆盖三者并包含完成门禁的全局真相源。** 自动 runner 在门禁前读 `PlanStore`（`core/src/plan/runner.rs:1247-1254`），门禁后外层聊天又改以 `CompletionVerdict.allowed` 为准：

- `core/src/gateway/chat.rs:879-883`：回合尝试按 verdict 写 `succeeded/partial`。
- `core/src/gateway/chat.rs:4135-4159`：Done 按 verdict 写 `reason=completed/partial`。

所以实际还存在第四份「外层回合投影」。它与三套计划内部状态口径不一致时，用户会同时看到互相矛盾的成功/部分完成信息。

### 5.2 完成门禁失败时的确定分叉序列

以「所有步骤都执行完，但必需产物缺失/验收否决」为例：

1. 最后一步推进时，`core/src/plan/runner.rs:1167-1178` 已可广播 `PlanRun=completed`；其依据是 `core/src/plan/mod.rs:2477-2479` 的步骤计数。
2. `core/src/plan/runner.rs:1247` 再次 `settle_run`，结论仍是 `completed`。
3. `core/src/plan/runner.rs:1258-1267`：因 `stopped_reason=="completed"`，长时任务先写 `completed`。
4. `core/src/plan/runner.rs:1273-1281`：计划 checkpoint 先写 `succeeded`。
5. `core/src/plan/runner.rs:1282-1288`：再次广播 `PlanRun=completed`。
6. 直到 `core/src/plan/runner.rs:1304-1408` 才执行完成门禁；若否决，`completion_verdict.allowed=false`。
7. 当前工作树在 `core/src/plan/runner.rs:1410-1418` 只把长时任务补写为 `failed`。
8. `PlanRun` 没有后续状态改写，checkpoint 也没有再次 `finalize`；最终即为：
   - `PlanRun=completed`
   - `LongRunningTask=failed`
   - 计划 checkpoint=`succeeded`
   - 外层 Done/turn attempt=`partial`（`core/src/gateway/chat.rs:879-883,4135-4140`）。

**仅把 `stopped_reason` 改为 `partial` 不足以修复。** `settle_run_status` 只看步骤计数（`core/src/plan/mod.rs:2446-2484`），全部步骤 completed 时会再次算出 `completed`；必须有一个显式的「门禁否决后的运行终态」写入点。

## 6. 最小修复方案

以下是修复设计，不是本轮已实施的改动。

### 6.1 给所有后台早退一个幂等、保留真实完成度的兜底

位置：`core/src/plan/mod.rs:3475-3514` 附近，以及三个 spawn 点 `core/src/gateway/methods.rs:1470-1480,1550-1560,1656-1668`。

1. 在 `fail_run_before_start` 附近新增供 runner 使用的通用失败收尾函数，而不是复用现有「一律 failed」函数：
   - 已是终态则不改写，保证取消/完成不会被晚到错误覆盖。
   - 当前 `in_progress` 步骤标 `failed`，其余 `pending` 标 `blocked`，写入原始原因。
   - 调用 `settle_run_status`：已有完成步骤则为 `partial`，完全没有完成步骤则为 `failed`。
   - 写 `terminal_reason`、递增 `state_revision`、保存，返回「本次是否发生了非终态 → 终态迁移」供调用方决定是否广播。
2. 三个后台 spawn 都在 `Err` 分支调用该兜底，并在确有状态迁移时发布最终 `PlanRun` 与结构化 Error；保留 `tracing::warn!`，不得再把错误静默赋值给 `_`。
3. 当前「修订不存在」已在 runner 内收尾并广播；外层兜底检测到已有终态就不重复改写/重复广播，避免双事件。

这样不会掩盖真错误：原错误仍进日志和错误事件；已经完成的步骤保持 completed；失败原因进入步骤与 run；早退前没有任何产出的 run 不会被包装成 partial 成功。

### 6.2 修正并行 RPC 的接受/完成语义

位置：`core/src/gateway/methods.rs:1669-1673`。

- 保留异步立即返回，但改为 `{accepted:true, run}` 并移除顶层 `executed`，由 `run.status` 与后续事件表达进度。不要机械换成无条件 `executed:false`：后台可能极快完成，那会成为另一种竞态误报。
- `parallelBatch.executed:true` 继续只在 `parallel_apply` 拿到真实结果后写入（`core/src/plan/mod.rs:2220-2227`），不要提前复制到 RPC 接受响应。
- 对 6.1 中可在后台校验出的错误，调用方先收到的是「已接受」，随后必须能收到失败终态；不能接受响应之后既无结果也无终态。

不建议为了保留 `executed:true` 而直接 `await` 整个并行批：那会把长任务重新塞回 RPC 等待生命周期，并把断线、超时与后台执行耦合在一起。

### 6.3 补齐手动串行护栏与超时

- 在 `core/src/plan/runner.rs:1557-1562` 的 `Stopped` 分支调用与自动路径 895-899 行相同的 `cancel_and_broadcast` 后再 `break`。`settle_run_status` 在 `core/src/plan/mod.rs:2447-2449` 会保留 cancelled，不会被后续步骤计数覆盖。
- 在 `core/src/plan/runner.rs:1611-1615` 用现有 `plan_step_budget` 和 `tokio::time::timeout` 包裹 dispatch；超时转换为本步真实错误，进入现有 `record_step_failure` 与终态收尾，不得直接改成成功或静默跳过。

### 6.4 让完成门禁成为最终终态输入，再统一写三套状态

位置：自动路径 `core/src/plan/runner.rs:1244-1418`，辅助状态函数放在 `core/src/plan/mod.rs:3475-3514` 附近。

1. 将 1258-1281 行的长时任务与 checkpoint 终态写入移到 1304-1408 行完成门禁之后。
2. 门禁否决且当前仅因「步骤全完成」而处于 `completed` 时：
   - 把 `stopped_reason` 改为 `partial`。
   - 用一个显式 store 迁移把 `PlanRun: completed → partial`，写 `terminal_reason=completion_gate_blocked`、递增 `state_revision` 并保存；不要把真实完成的步骤伪改成 failed。
   - 再广播这个更高状态版本的最终 `PlanRun`，覆盖门禁前的 provisional completed 快照。
3. 门禁后只根据同一最终结果写一次：
   - 放行：`PlanRun=completed`、长时任务 `completed`、checkpoint `succeeded`。
   - 否决：`PlanRun=partial`、长时任务 `failed`（其枚举没有 partial）、checkpoint `partial`。
4. 删除 1410-1418 行只对长时任务补丁式纠错的逻辑，避免继续形成第二套终态裁决。
5. 保留门禁警告与 `PLAN_COMPLETION_BLOCKED` 错误事件；Done/turn attempt 继续由同一个 `completion_verdict` 得出 partial。

这是「最终状态一致」的最小修复。若产品要求**门禁结束前连一瞬间的 completed 都不可见**，还必须在 1167-1178 行暂缓发布最终 completed，并引入「待验收」持有态；仅做最终纠错不能保证没有短暂成功闪烁。不要把这一加强项误当成已经完成。

## 7. 修复后的可观察行为与回归断言

### 7.1 并行未知步骤

复现输入同 3.1。修复后应观察到：

- 立即响应是 `accepted:true`，不包含顶层 `executed`；完成事实只读真实 run 快照与终态事件。
- 后台返回 `PLAN_STEP_NOT_FOUND` 的同时，最终 `PlanRun` 变为 `failed`，有明确 `terminalReason`，不再停留 `running`。
- 最终事件中的步骤不含 `pending/in_progress`；错误帧仍可查到原始未知 stepId。
- 没有真实执行时不存在伪造的 `parallelBatch.executed:true`。

### 7.2 后台执行到一半后异常

- 预置一步 completed、下一步执行体异常退出。
- 最终 run 应为 `partial` 而非 `failed/completed`；已完成步骤与结果原样保留。
- 原始错误可观测，晚到错误不得把已存在的 `cancelled` 等外部终态覆盖掉。

### 7.3 修订不存在

现有测试 `core/src/plan/runner.rs:2584-2630` 已覆盖核心断言：返回 Err、`PlanRun=failed`、广播失败终态、步骤无 pending/in_progress。后续只需在隔离 target 下实际运行并保留退出码；本轮未运行。

### 7.4 Goal 护栏停止与 dispatch 卡死

- 护栏在 run 尚有 pending 步骤时返回 `Stopped`：最终 PlanRun 事件必须是既定取消终态，长时任务不得为 completed，checkpoint 不得为 succeeded，三者不能出现 running/failed/cancelled 的互相矛盾组合。
- 用永不 resolving 的测试 dispatch 替身触发预算超时：必须在配置预算附近返回，步骤记为真实失败，run 最终 `failed/partial`，不得永久等待。

### 7.5 完成门禁否决与放行各一组

门禁否决（所有步骤 completed、必需产物缺失）：

- 最终 `PlanRun=partial` 且 `terminalReason=completion_gate_blocked`；若之前发出过 provisional completed，最终事件的 `stateRevision` 必须更大并能纠正前端。
- 长时任务为 `failed`，计划 checkpoint 为 `partial`，不得残留 `succeeded`。
- Done `reason=partial`、turn attempt=`partial`，门禁警告和 `PLAN_COMPLETION_BLOCKED` 仍存在。
- 步骤的真实 completed 记录不被伪造为 failed。

门禁放行：

- `PlanRun=completed`、长时任务 `completed`、checkpoint `succeeded`、Done `reason=completed`，外层 turn attempt=`succeeded`。
- 三份持久化重读后与最终事件一致，而不只是内存视图暂时一致。

## 8. 未证实与未执行事项

- 未执行编译、测试、clippy、前端构建；当前工作树新增代码与既有回归测试的可编译性、通过率均标记为**未验证**。
- 未发起真实 RPC、未制造真实 provider 卡死、未检查用户实际 plans/checkpoint/SQLite 数据；文中的复现步骤由确定分支与写入顺序得出。
- 未证实后台任务 panic/abort 的现网发生频率；通用兜底应覆盖可返回的 `Err`，panic/cancel 需要额外的 JoinError/取消守卫设计，不能借本诊断声称已覆盖。
- `webui/src` 检索到的 `executed` 消费集中在 `parallelBatch`，未审计所有外部 RPC 客户端；修改顶层接受响应时仍应保留 `accepted` 并记录契约变化。

## 9. 在途改动覆盖度分析（2026-11-07，只读追加）

证据范围：本轮重新读取 `core/src/plan/runner.rs`、`core/src/plan/mod.rs` 与 `core/src/gateway/methods.rs` 的当前未提交 diff，并复读对应当前代码。`methods.rs` 只有 `@@ -385`、`@@ -1317`、`@@ -2240` 三个 hunk，内容均为 `models.local.deploy` 路由，不含 `plans_parallel_run_dispatch`。本节只判定覆盖度，未运行测试。

汇总：

| 待修项 | 判定 | 核心原因 |
|---|---|---|
| 1. 未知 `stepId` 提前 Err 后无人收尾 | **未覆盖** | 在途改动让未知步骤明确返回 Err，但没有把该 Err 转成 run 终态。 |
| 2. 顶层 `executed:true` 语义 | **未覆盖** | RPC 函数没有在途 hunk，仍在 spawn 后立即返回该字段。 |
| 3. 门禁后四态分叉 | **部分覆盖** | 只补了长时任务在门禁失败后的 fail 回写；PlanRun 与 checkpoint 仍在门禁前写成功。 |
| 4. 手动串行 Goal 只 break | **未覆盖** | Goal 分支没有新增取消调用，仍直接 break。 |
| 5. 手动串行 dispatch 无超时 | **未覆盖** | 该 await 仍无 timeout；新增超时只在并行步骤路径。 |

### 9.1 未知 `stepId`：错误识别已加，生命周期收尾未加

对应 hunk 与当前行号：

- `mod.rs @@ -1779,53 +1904,248`：把 `parallel_targets` 改为返回 `Result`，当前 `mod.rs:1963-1976` 对未知步骤生成 `PLAN_STEP_NOT_FOUND`。
- `mod.rs @@ -3873,10 +4233,131`：当前 `mod.rs:4353-4361` 新增测试，只断言 `parallel_targets` 返回错误码、requested 与 unknown；没有断言 run 终态。
- `runner.rs @@ -1934,15 +1998,33`：当前 `runner.rs:2016-2017` 以 `?` 传播该错误，2018-2027 行的空批与审计失败也直接提前返回。
- `mod.rs @@ -3159,6 +3484,35` 虽新增 `fail_run_before_start`（当前 3492-3514 行），但其唯一生产调用点是缺失修订分支 `runner.rs:1495-1497`；并行早退路径没有调用。
- `methods.rs` 没有在途 hunk 覆盖 `plans_parallel_run_dispatch`；当前 `methods.rs:1656-1668` 仍只记录后台 Err，1672 行已先返回成功响应。

**判据：整体未覆盖。** 「不再把未知步骤当空批成功」与「已创建 run 必须进入终态」是两个不同断言；在途测试只覆盖前者。当前代码在 `parallel_apply` 之前返回，永远不会到达 `runner.rs:2220-2241` 的回填、终态 checkpoint 与终态事件。

**方向不一致/合并风险：**

- 严格返回未知步骤错误与目标修法不冲突，属于可保留的输入校验。
- `fail_run_before_start` 是专用的「任何步骤启动前一律 failed」函数，不能被误当成通用后台 Err 裁决点。若直接复用到已有完成步骤的异常路径，会把本应 `partial` 的 run 写成 `failed`。
- 现有测试名 `parallel_explicit_unknown_step_is_not_a_silent_success` 只证明 RPC/选择层不静默成功，不能据此勾选「永久 running 已修」。

**回归断言（文字清单）：**

1. 通过真实 `plans_parallel_run_dispatch` 入口创建一个 running run，并传不存在的 stepId；不能只单测 `parallel_targets`。
2. 修复前红在：`plan::run_status(run_id)` 仍为 `running`，没有最终 `PlanRun=failed` 事件，步骤仍有 pending/in_progress。
3. 修复后绿在：后台 Err 仍可观察，错误码保留 `PLAN_STEP_NOT_FOUND`；最终 run 为 failed，terminalReason 非空且能关联未知 stepId，最终事件无 pending/in_progress，未生成伪造的 `parallelBatch.executed=true`。
4. 另补一个「已有一步 completed 后后台异常」用例：修复后必须为 partial，已完成步骤及结果不变，防止用一律 failed 的 helper 掩盖真实完成度。

### 9.2 顶层 `executed:true`：在途改动未触及对外 RPC

对应 hunk 与当前行号：

- `methods.rs` 的三个在途 hunk均位于模型部署路由；`plans_parallel_run_dispatch` 当前 1623-1689 行无差异。
- 当前 `methods.rs:1656-1668` 仅 spawn 后台任务，1670-1672 行读取当前快照并立即返回顶层 `executed:true`。
- `mod.rs:2220-2227` 的 `parallelBatch.executed:true` 是在真实结果回填时写入的嵌套字段；它与 RPC 顶层字段不是同一契约，不能覆盖本项。

**判据：未覆盖。** 顶层字段仍只证明「有 Key、spawn 已调用、run 快照存在」，不证明目标校验或任何一步真实 dispatch 已发生。

**方向不一致/合并风险：** 未发现与「顶层改为 accepted、完成事实由终态快照表达」直接相反的 hunk。风险是把嵌套 `parallelBatch.executed` 的正确新增/保留误记成顶层问题已解决；两者必须分别写回归断言。

**回归断言（文字清单）：**

1. 用受控阻塞的 dispatch，使 RPC 返回时步骤尚未完成。
2. 修复前红在：立即响应包含顶层 `executed:true`，且没有独立的 accepted 语义。
3. 修复后绿在：立即响应为 `accepted:true`，不包含顶层 `executed`；不能改成无条件 `executed:false`，避免后台极快完成时产生另一种竞态误报。
4. 放行真实步骤后，最终 run/事件才表达终态；只有结果真实回填后才出现 `parallelBatch.executed:true`。失败执行不得借该字段表示整体成功。

### 9.3 门禁后四态：只覆盖长时任务，统一裁决尚未形成

对应 hunk 与当前行号：

- `runner.rs @@ -1239,27 +1241,35`：当前 1244-1288 行先 `settle_run`，再写长时任务 complete/fail、checkpoint finalize，并发布 PlanRun；这些仍全部位于 1304-1408 行完成门禁之前。
- `runner.rs @@ -1397,6 +1407,16`：当前 1410-1418 行新增门禁否决后的 `g.fail(&lrt_id)`，只回写长时任务。
- 当前 `runner.rs:1282-1288` 在门禁前发布 PlanRun；门禁后没有对应的 PlanRun completed → partial 状态迁移与再次发布。
- 当前 `runner.rs:1273-1281` 在门禁前把 checkpoint 写成 succeeded/partial/failed/cancelled；门禁后没有第二次 finalize。
- 外层 Done 仍由 `gateway/chat.rs:879-883,896-902` 使用同一个 `completion_verdict` 写 succeeded/partial，因此它与 PlanRun/checkpoint 的分叉继续存在。

**判据：部分覆盖。** 在途 hunk 实质消除了「长时任务在门禁否决后仍保持 completed」这一单项问题，但没有满足「PlanRun、长时任务、checkpoint、Done 由同一个裁决点写出」。门禁否决时仍能确定得到 PlanRun=completed、长时任务=failed、checkpoint=succeeded、Done=partial。

**方向不一致/合并风险：本项存在明确方向冲突。** 当前在途修法是「先各自写终态，门禁否决后单独补回长时任务」；目标修法是「门禁结果先成为最终裁决，再统一提交四种投影」。后续若只叠加更多单 Store 补丁，会把 1410-1418 行的临时方向固化，仍然不能形成单一裁决点。应把这段在途补救视为待整合代码，而不是最终设计。

**回归断言（文字清单）：**

1. 必须走自动计划 → 完成门禁 → 外层 Done 的完整链路，使所有步骤 completed、必需产物缺失，强制 `completion_verdict.allowed=false`。
2. 修复前红在：PlanRun=completed、checkpoint=succeeded，与长时任务=failed、Done=partial 并存。
3. 修复后绿在：最终 PlanRun=partial 且 terminalReason=completion_gate_blocked，长时任务=failed，checkpoint=partial，Done reason=partial，外层 turn attempt=partial。
4. 最终 PlanRun 事件的 stateRevision 必须高于门禁前的 provisional completed；真实完成的步骤保持 completed，不得伪改成 failed；门禁警告与 PLAN_COMPLETION_BLOCKED 仍必须存在。
5. 补门禁放行对照组：PlanRun=completed、长时任务=completed、checkpoint=succeeded、Done=completed，重读三份持久化后仍一致。
6. 现有 `runner.rs:3233` 的 gate 单元测试只验证 verdict 本身，不覆盖四态，不得拿它替代上述链路用例。

### 9.4 手动串行 Goal：下游 cancelled 映射不等于上游取消

对应 hunk 与当前行号：

- 当前 `runner.rs:1557-1562` 的 Goal Stopped 分支仍只设置 stopped_reason 并 break，没有 `cancel_and_broadcast`。
- `runner.rs @@ -1707,21 +1755,30` 新增当前 1763 行的 `Some("cancelled") => stopped_reason = "cancelled"` 与 1768-1781 行长时任务 complete/fail 映射；它没有修改 1557-1562 行的上游分支。
- 对照自动路径 `runner.rs:891-900`，同一 Goal Stopped 决策明确调用 `cancel_and_broadcast` 后才 break。

**判据：未覆盖。** 只要停止时仍有 pending/in_progress，`settle_run` 在 `mod.rs:2451-2463` 就保持 running；后续补一个 cancelled 字符串映射不会让 PlanRun 自动变成 cancelled。

**方向不一致/合并风险：** 没有发现反向取消语义的 hunk；风险是把新增的下游 cancelled 匹配误认为 Goal 问题已修。真正缺的是上游状态迁移与终态事件，不能靠下游映射替代。

**回归断言（文字清单）：**

1. 在手动串行 run 尚有 pending/in_progress 步骤时，让已武装 Goal 在下一轮前进入 paused/stale/blocked 等 Stopped 状态。
2. 修复前红在：最终 PlanRun=running，而长时任务=failed、checkpoint=cancelled。
3. 修复后绿在：最终 PlanRun 事件=cancelled，finishedAt 非空；pending 步骤按取消语义 skipped、当前 in_progress 步骤 blocked；长时任务不得 completed，checkpoint=cancelled。
4. 断言最终状态不会被后续 `settle_run` 覆盖回 running/partial/failed，并保留 Goal 原始停止原因的可观测记录。

### 9.5 手动串行 dispatch：并行有超时，本路径仍无界 await

对应 hunk 与当前行号：

- `runner.rs @@ -1555,10 +1596,12` 只把手动路径构造器改为 `Orchestrator::new_with_workspace`；当前 `runner.rs:1614` 仍是 `with_step_scope(... orch.dispatch(...)).await`，无 `tokio::time::timeout`。
- `runner.rs @@ -1791,17 +1848,26` 及其后续 hunk在并行 `spawn_step` 中形成当前 1873-1897 行的预算与 timeout；自动路径当前 1002-1022 行也已有 timeout。
- 没有任何在途 hunk把手动路径的超时错误送入 1715-1754 行失败处理及 1758-1797 行终态收尾。

**判据：未覆盖。** 并行路径增加超时不能限制手动串行路径的 future；手动 dispatch 不完成时，执行体仍永远到不了终态代码。

**方向不一致/合并风险：** 并行超时实现与目标方向一致，可复用其预算口径；未发现反向 hunk。风险是只凭文件里已经存在 `tokio::time::timeout` 就误判所有 dispatch 都有上限，回归必须点名手动 `run_plan_revision_steps`。

**回归断言（文字清单）：**

1. 为手动 `run_plan_revision_steps` 注入永不 resolving 的 dispatch 替身，并把单步预算设为测试可用的短值；测试外层再包一个有限 watchdog，防止修复前整个测试进程挂住。
2. 修复前红在：外层 watchdog 先到期，runner 未返回，PlanRun 仍 running。
3. 修复后绿在：runner 在单步预算加少量调度余量内返回；失败步骤 reason/结构化错误明确包含超时与 stepId，最终 PlanRun=failed（已有完成步骤时=partial），长时任务=failed，checkpoint 与最终事件跟随同一失败/部分完成结果。
4. 超时不得被当成 completed/skipped，也不得只写日志而保留 running；真实 dispatch Err 的既有错误正文不得被超时包装吞掉。

### 9.6 后续最小改动面结论

区域空出来后，实际只需继续收敛以下点，不需要重写在途的依赖校验、并行波次或存储结构：

1. 给并行执行体的提前 Err 增加一个终态兜底，并让网关 Err 分支调用它、广播它；专用 `fail_run_before_start` 不可直接泛用。
2. 只改 `plans_parallel_run_dispatch` 的立即响应字段，保留异步调用方语义。
3. 把自动路径的四态写入收敛到完成门禁之后的一次最终提交；整合而非累加当前 `g.fail` 补丁。
4. 在手动 Goal Stopped 分支复用自动路径已有的取消函数。
5. 只给手动 dispatch 包现有预算/timeout，并复用现有失败收尾。

上述结论全部来自当前 hunk 与调用点；尚未验证这些在途改动的编译和测试结果。
