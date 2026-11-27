<!-- 2026-11-10 墙钟断言存量台账。
     为什么单独成文：这 10 条不是「一条条改完」的待办，而是「棘轮放行但必须持续可见」的存量。
     只把它们塞进 scripts/wallclock-baseline.json 会让沉默合法化，故逐条给出性质、依据与处置方向；
     脚本每次运行也会打印 [STOCK] 行（见 check-wallclock-assertions.py）。 -->

# 墙钟断言存量台账（2026-11-10）

> **先记一条纠错（本轮最重要）**：此前判定「`check-wallclock-assertions.py` 从未存在」是**错的**。
> 事实是：脚本存在（18 KB），但**判据太窄**——只认同行 `assert!(...elapsed...)`，把 rustfmt 折行的
> `assert!(\n  t0.elapsed().as_millis() < 200,\n ...)` 整类漏掉。教训一句话：
> **有脚本 ≠ 有门禁，判据窄的门禁会骗人。** 后续任何「这个门禁在守」的判断，都要先证明它咬得住已知问题。

## 判定口径

| 分类 | 判据 | 允许的处置 |
|---|---|---|
| **量具坏** | 断言把**真实墙钟读数**与阈值比较；失败可能来自调度饿死/机器负载，而非产品缺陷 | 改断言形式（功能不变量 / 注入时钟 / `tokio::time::pause()` 虚拟时间） |
| **真 SLO** | 阈值本身是产品承诺（如多端同步 200ms），但**单元测试不是度量它的正确量具** | 改到外部压测/基准测量；单测只锁功能不变量 |
| 不算违规 | `Duration::from_*` 配置值断言、`Instant::now()` 当入参 | 不处置 |

**明令禁止**：靠调低阈值（如 200ms→2s）或删除断言来变绿。阈值是 SLO 的一部分，不是测试的旋钮。

## 总览（9 个文件 / 12 处 → 已处置 2，存量 7 文件 / 10 处）

| # | 文件:行 | 断言原文 | 性质 | 处置 | 状态 |
|---|---|---|---|---|---|
| 1 | `core/src/guard/escalation.rs:480` | `t0.elapsed().as_millis() < 200`（`"发布→订阅延迟应 <200ms，实际 {}ms"`） | 量具坏（与 T01 同型） | 删墙钟断言，留 500ms 防挂死守卫；断言改功能不变量 | **已处置** |
| 2 | `core/src/pyengine/sidecar.rs:2381` | `started.elapsed() < Duration::from_secs(5)` | 量具坏（启动/杀进程时序最易被饿死） | 30s 防挂死守卫 + 功能不变量（子进程已退出且非成功） | **已处置** |
| 3 | `core/src/automation/audit.rs:1007` | `started.elapsed() < Duration::from_secs(10)` | 量具坏 | 建议改功能不变量（审计条目已落盘/可读）或注入时钟 | 存量 |
| 4 | `core/src/cli/pipe_input.rs:237` | `sw.elapsed() < Duration::from_secs(2)` | 量具坏 | 建议断言管道输出内容，而非消耗时长 | 存量 |
| 5 | `core/src/desktop_automation/uia_driver.rs:1446` | `start.elapsed() >= Duration::from_millis(120)` | 量具坏（预算下限，抖动双向误判） | 建议注入时钟/虚拟时间 | 存量 |
| 6 | `core/src/desktop_automation/uia_driver.rs:1450` | `assert!(start.elapsed() < Duration::from_secs(3))` | 量具坏 | 同上，改为「在预算内返回」的功能断言 | 存量 |
| 7 | `core/src/desktop_automation/uia_driver.rs:1475` | `assert!(start.elapsed() < Duration::from_secs(3), "必须在预算附近返回")` | 量具坏 | 同上 | 存量 |
| 8 | `core/src/gateway/chat.rs:6484` | `tokio::time::Instant::now() < deadline` | 真 SLO（重试/超时窗口） | 建议 `pause()`/注入时钟，或改成「deadline 前给出可读错误」的功能断言 | 存量 |
| 9 | `core/src/gateway/chat.rs:6748` | `std::time::Instant::now() < deadline` | 真 SLO（同上） | 同上 | 存量 |
| 10 | `core/src/pyengine/client.rs:739` | `started.elapsed() < Duration::from_millis(500)` | 量具坏 | 建议功能不变量（响应已返回/错误可读） | 存量 |
| 11 | `core/src/sandbox/provider.rs:495` | `started.elapsed() < Duration::from_secs(30)` | 量具坏 | 建议功能不变量（沙箱启动成功或失败原因可读） | 存量 |
| 12 | `core/src/harness/dsh_plugin_host.rs:442` | `started.elapsed() < Duration::from_secs(5)` | 量具坏（宿主启动时序） | 建议功能不变量（插件宿主已就绪/错误可读） | 存量 |

> 注：脚本按「文件」计数，故 `uia_driver.rs` 记 3 处、`chat.rs` 记 2 处，合计 10 处存量。
> `[STOCK]` 行每次运行都会打印这 10 个 `file:line`。
> 行号以 2026-11-10 主树实测为准：`chat.rs` 的两处在合并前的台账里记为 6392/6656，是旧树读数，主树实际在 6484/6748。
> **行号会随源码变动而漂**（插一行就全错位）：本册所有 `file:line` 在复核时一律以 `git grep -n '<断言原文>'` 的命中为准，不拿台账行号当锚点。

## 已处置两条的验证证据

### 1. `core/src/guard/escalation.rs`

- 改动：删除 `let t0 = Instant::now()` 与 `<200ms` 断言；保留 `tokio::time::timeout(500ms, rx.recv())` 仅作防挂死守卫；断言改为事件送达 + `EventType::Escalation` + payload 路由字段，并**补强**原「长度 ≥16」为真正的**全局唯一性**断言（`HashSet` 去重）。
- 改名：`c4_four_scenarios_publish_over_real_bus_under_200ms` → `c4_four_scenarios_publish_over_real_bus`（原名已名不副实）。
- 证据（**主树**复跑，2026-11-10 合并当次）：`cargo test -p marguerite-core --lib c4_four_scenarios_publish_over_real_bus` → `running 1 test` / `1 passed; 0 failed` / 退出码 **0**。

### 2. `core/src/pyengine/sidecar.rs`

- 改动：删除 `started.elapsed() < 5s`；把 `drain_or_kill(&mut child, 200ms)` 包进 `tokio::time::timeout(30s, …)` 防挂死守卫；断言改为功能不变量：睡眠 30s 的子进程 `try_wait()` 必须为 `Some`（已被硬杀）且 `!success()`。
- 证据（**主树**复跑）：`cargo test -p marguerite-core --lib drain_or_kill_kills_after_budget` → `1 passed; 0 failed` / 退出码 **0**。

### 3. `core/src/plan/runner.rs`（本次合并新增的两条）

- 改动：`c3_plan_run_event_reaches_subscriber` 与 `c3_cancel_broadcasts_terminal_plan_run_event` 删除 `<200ms` 墙钟断言，500ms `timeout` 降级为防挂死守卫；各补一条**路由完整性**断言（收到的 `runId` 必须是被发布/被取消的那个 run）。
- 证据（**主树**复跑）：两条各自 `1 passed; 0 failed`，退出码均 **0**。
- 主树与 worktree 的差别必须实测：合并当次 `cargo test --lib` 共编译出 5994 个用例（`5993 filtered out`），说明主树 265 个脏文件下**库与全部测试代码可编译**——worktree 绿不能替代这一步。

## 132→126 的三笔账（判据变精确，不是代码变干净）

> **谁只看总数从 132 降到 126 就以为「赚了 6 条」，是把账记反。**
> 这个差值是三笔方向不同的账相抵的结果，其中**最大的一笔是减法（判据纠错），不是修复**。

| 账 | 增减 | 文件与原因 |
|---|---|---|
| ① 旧判据假阳 | **−13** | 旧正则只认「`assert!(` 与 `elapsed(` 同一行」，于是把**不参与比较**的取值也当墙钟断言：`agent/budget_policy.rs` −3（`as_secs()` 配置值）、`tools/media.rs` −3、`tools/video_gen.rs` −3（序列化字符串里的 `duration` 字段）、`agent/turn_budget.rs` −2、`agent/subagent.rs` −1、`tools/macros.rs` −1。这些文件在新判据下**命中归零**，随之从 `files` 里移除 |
| ② 同调用体重复计数 | **−1** | `agent/tool_cycle.rs` 4→3：旧判据按「行」累加，同一个 `assert!` 调用体里出现两次墙钟读数会被记两次；新判据以括号配平后的**整个调用体**为单位，`seen` 去重 |
| ③ 折行真命中 | **+12** | 旧判据的扫描盲区，真实存在但此前看不见：`automation/audit.rs:1007`、`cli/pipe_input.rs:237`、`desktop_automation/uia_driver.rs:1446`、`gateway/chat.rs:6484`/`:6748`、`harness/dsh_plugin_host.rs:442`、`plan/runner.rs:2566`/`:2695`、`guard/escalation.rs:480`、`pyengine/sidecar.rs:2381`、`pyengine/client.rs:739`、`sandbox/provider.rs:495` |
| ④ 本次代码修复 | **−4** | `guard/escalation.rs` −1、`plan/runner.rs` −2、`pyengine/sidecar.rs` −1 —— 这 4 条随 `wallclock-code-fixes.patch` 改成「防挂死守卫 + 功能不变量」而真实消失 |

**对账**：`132 − 13 − 1 + 12 − 4 = 126`；文件数 `42 − 6（归零）+ 6（新露出的文件）= 42`。
四笔里只有第 ④ 笔是「代码变干净」（4 处）；第 ③ 笔是**把原先漏掉的 12 处债入账**（总量其实变多），
第 ①② 笔是**尺子纠错**（原先多记了 14 处）。净差 −6 只是这四笔相抵后的残值，
所以正确表述是「判据变精确了，同时真修掉 4 处」，而不是「修好了 6 处」。

## 与棘轮基线的联动

- `scripts/wallclock-baseline.json` 的 `files` 计数已登记上述 7 文件 / 10 处（存量也计入 `files`，因此棘轮对存量同样生效），构成**棘轮**：任何**新增**墙钟断言（超出登记计数）即判红。
- 同文件的 `stock` 数组逐条登记这 10 个 `file:line`，脚本**每次运行**打印 `[STOCK] …`；若某条消失则打印 `[STOCK-STALE]` 提示从 stock 删除，避免存量账本与代码漂移。
- **负控一（会咬人）**：在 `core/src/automation/audit.rs` 的存量断言后临时插入一条 `assert!(started.elapsed().as_millis() < 200, "负控…")` → 退出码 **1**，`[FAIL] core/src/automation/audit.rs: 2 处（基线 1）`，并点名 `L1012`；还原后退出码 **0**（`Get-FileHash` 与快照一致）。
- **负控二（存量账本是活的）**：从 `stock` 摘掉 `core/src/sandbox/provider.rs` 一条 → 读数由 `[STOCK] 10 处` 变为 `[STOCK] 9 处`（**计数变化**；注意 stock 只是可见性账本，不参与棘轮判红，摘掉不会让门禁变红）；还原后回到 10 处、退出码 0。

