# core-runtime 审计报告

> scope：`audit/full-scan-2026-12-05/scopes/core-runtime.txt`（313 个文件：gateway / agent / model / harness / orchestration / router / workflow / plan / intent / context / session / mode / serve-acp / chain / node / projection / recovery / rules / lib+main）
> 审计方式：只读。未运行任何构建/测试/校验命令；未修改任何仓库文件（本报告除外）。
> 仓库事实校正：BRIEF 写 HEAD=`55c28b78`（2026-11-09），实测 `git log -1` = **55c28b78 2026-12-02 05:07:45 -0800**（`chore(gate): 改动归属清单复核并记录全量验证结果`）。分支 `muse-bridge`。

---

## 1. 范围与方法

### 1.1 覆盖数字

| 口径 | 数字 |
|---|---|
| scope 文件数 | **313**（.rs 302 / .json 2 / .yaml 5 / .md 2 + `routing_rules.json``seed_models.json``tier_rules.json` 合计 3 json） |
| 总行数（CSV 实测） | **238,093** 行 |
| `deep`（完整读关键逻辑/生产段全读） | **8** |
| `medium`（读过接口/结构/关键段） | **22** |
| `scan-only`（机器扫描 + 目录级判断） | **283** |
| 未读 | **0**（313 个文件全部存在、全部至少分类计数；无 `MISSING`） |
| 纯测试文件（`*tests.rs`/`*_tests.rs`/`*bench.rs`） | **10** |

deep（8）：`gateway/protocol.rs`(1378)、`gateway/server.rs`(生产段 1–2041 全读，测试段略)、`gateway/auth.rs`(生产段)、`gateway/rate_limit.rs`(生产段)、`events/bus.rs`(生产段 1–220)、`gateway/chat_turn_recovery.rs`(全文 382)、`orchestration/cancel.rs`(生产段)、`serve/acp/listener.rs`(全文 109)。

medium（22）：`gateway/methods.rs`(关键 400/5735)、`gateway/chat.rs`(关键 700/8955)、`agent/stream_loop.rs`(关键 950/4024)、`model/llm.rs`(关键 350/6572)、`agent/tool_cycle.rs`(关键 120/3374)、`agent/network_recovery.rs`(130/234)、`agent/turn_checkpoint.rs`(检索级)、`serve/acp/session.rs`(200/939)、`context/recipe.rs`(头 60 + 公开面)、`workflow/ralph.rs`(结构)、`plan/runner.rs`(结构+取消路径)、`gateway/local_models.rs`(进程生命周期)、`gateway/sidecar_proxy.rs`(超时档位)、`model/router.rs`、`model/registry.rs`、`agent/subagent.rs`(panic 点)、`orchestration/mod.rs`(取消/并发)、`gateway/sessions.rs`、`mode/spec.rs`、`chain/executor.rs`、`harness/*`(抽查 liveness/ledger/decision_reuse)、`gateway/market_install/tests.rs`(排除)。

### 1.2 手法

1. 批量行数/字节统计（PowerShell 内联，不落仓库）。
2. panic 面统计：**先切 `#[cfg(test)] mod tests` 边界，只统计生产段**；再单独统计 10 个纯测试文件，避免把 2900+ 测试 unwrap 误报成运行风险。
3. `grep` 定点核查：`stub|panic|unwrap|expect|TODO|未实现|注册|dispatch|timeout|spawn|kill|retention|prune`。
4. `git status --porcelain` / `git diff --numstat`（只读）看半成品规模。
5. 方法注册表对账：脚本抽取 `SUPPORTED_METHODS`（596 条） vs `methods.rs|goal.rs|ops_dispatch.rs` 的 `"x" =>` 字面臂（519 条），差集 84 条逐条追到 Rust `if` 分支或 `pyengine` 实现。
6. 死模块判定：对可疑类型名全 `core/src` grep，命中文件数=1（仅自身）即判未接线。

### 1.3 未提交改动规模（只读）

`git status --porcelain -- core/src` = **82 条**（49 `M` + 33 `??`）；tracked 改动 **+8475 / −1525** 行。改动最集中的正是本 scope 的咽喉文件：`harness/ledger.rs`(+1236/−35)、`agent/subagent.rs`(+700/−22)、`gateway/run_registry.rs`(+668/−20)、`model/llm.rs`(+331/−192)、`agent/stream_loop.rs`(+251/−201)、`gateway/chat.rs`(+294/−146)。33 个未跟踪文件里 **5 个是本 scope 内已实现但零调用的模块**（见 CORE-RT-06），这是「未提交代码里有半成品」的最实在证据。

---

## 2. 结论摘要（≤10 条）

1. **P0 = 0 条**。本 scope 没有找到可确定触发的崩溃、持久数据损坏或安全事故；生产段 panic 面异常干净（全 scope 生产代码仅 81 处 unwrap/expect/panic 级调用点，其中 52 是 `expect` 且绝大多数带不变量注释）。
2. 但有 **2 条「一步之遥」的运行期缺陷**排在最前：`CORE-RT-01`（90s 卡死看门狗会杀掉一切合法的长工具）与 `CORE-RT-02`（**全部对话回合共享一个 2 线程 tokio runtime**）。
3. `CORE-RT-01` 是内部自相矛盾：工具超时表允许 `blender=900s / media=600s / image_generate=300s`，而回合看门狗在 **90s 无总线输出**时就判 `TURN_STALLED` 并 abort 回合——长任务在这套代码里从设计上就活不过 90s。
4. `CORE-RT-03`：`spawn_slow_dispatch` 的 dispatch 任务**没有 panic 边界**。任一 RPC 处理器 panic → 该 `req` 永不回包（静默挂死），且 JoinHandle 被丢弃、无人记录归因。
5. `CORE-RT-04`：SSE 流式解析用 `String::from_utf8_lossy` **逐 chunk** 解码，多字节字符（中文）跨 chunk 边界会变成 U+FFFD 或让 JSON 解析失败整轮终止。
6. `CORE-RT-05`：Python 侧车**全部**代理调用共用 3s 超时（`PROBE_TIMEOUT_SECS`），长方法必然假超时；且「只读白名单」把 `render/export/load/preview` 判成可重试 → 前端自动重放非幂等操作。
7. `CORE-RT-06`：**5 个已完整实现、零调用的模块共 ~3,855 行**（`context/recipe.rs` 1177、`harness/decision_reuse.rs` 1132、`agent/capability_bench.rs` 911、`workflow/ralph.rs` 413、`model/omni_execution.rs` 222）。这是本 scope 最大的「被埋没能力」。
8. `CORE-RT-08`：**没有 graceful shutdown**。`axum::serve` 未挂 `with_graceful_shutdown`、全 `core/src` 无信号处理；`server.rs:501-514` 的退出收尾（回收插件 MCP 子进程）在 Ctrl+C 下永不执行；`auth::remove_instance_pointer` 全仓 0 调用。
9. `CORE-RT-09/14`：ACP 薄壳（`marguerite serve`，默认 127.0.0.1:18181）无鉴权、无连接上限、无行长度上限、无读超时；accept 循环遇任一错误即静默永久停服。
10. 好的一面（应保留）：回合级断点（`turn_checkpoint`）、panic 观察器（`observe_turn`）、卡死看门狗、非幂等重试闸（`retry_guard` + `guard_retryable`）、协作式取消（`cancel.rs` 无丢唤醒）、按请求形态分档的侧车代理超时、`read_timeout` 而非整包超时、事件总线有界订阅者 + 终态帧不丢。这些是本仓区别于「demo 级网关」的地方。

---

## 3. 发现清单

> 排序：P0 > P1 > P2 > P3。所有行号以 2026-12-05 工作区实测为准。**P0：0 条**。

| ID | 严重度 | 类别 | 位置 | 证据 | 对长期运行的影响 | 建议修复 |
|---|---|---|---|---|---|---|
| CORE-RT-01 | P1（接近 P0） | 超时/功能不可用 | `core/src/gateway/chat.rs:3030`、`3180-3181`、`4655-4656`；`core/src/agent/tool_cycle.rs:186-209`；`core/src/agent/stream_loop.rs:1567`、`2024` | 看门狗 `DEFAULT_TURN_STALL_SECS=90`，判定只认 `progress.idle_ms()`（`TurnProgress::idle_ms`，心跳显式排除）；而 `output()` 只在事件桥收到非 `RunHeartbeat` 事件时刷新（`chat.rs:4655-4656`）。工具回路只在**执行前**发 `ToolCall`（`stream_loop.rs:1561-1574`）、**整批跑完**才发 `ToolResult`（`stream_loop.rs:2023-2041`），中间零事件。工具默认超时却是 `media=600s / blender=900s / image_generate=300s / video_generate=600s / manim_video=900s / office_automation=180s`（`tool_cycle.rs:186-209`） | 任何单次耗时 >90s 的合法工具（媒体转码、3D 渲染、Office 批处理、生图/生视频、长 `shell_exec`）都会被判「卡死」并 abort 回合；用户看到 `TURN_STALLED`「本轮已 90 秒没有任何输出」，而工具其实在正常工作。被 abort 的 future 连同子进程归属一起丢失，用户重试 = 第二次启动同一条重量级流水线（重复执行 + 潜在同文件双写） | 三选一：① 工具执行期间由执行器周期性 `progress.output()`（`tool_cycle` 已有心跳/超时学习钩子，落点现成）；② 看门狗把「当前在跑的工具 + 其剩余预算」计入判据；③ 读取 `default_timeout_for` 作为该轮下限（`max(90s, tool_timeout + 30s)`）。并补一条「600s 工具不被看门狗误杀」的集成测试 |
| CORE-RT-02 | P1 | 并发/容量 | `core/src/gateway/server.rs:936-945`、`979`；`core/src/gateway/chat.rs:1012` | 慢方法专用 runtime 固定 `worker_threads(2)`；`spawn_slow_dispatch` 用它跑 dispatch；dispatch 内的 `tokio::spawn`（`chat.rs:1012` 的回合任务）**继承同一 runtime**。注释自承「其内部有同步磁盘 IO、rusqlite、以及可能的长同步段」（`server.rs:923-931`） | 全进程的对话回合、计划实施、skills.install、ACP 无关的重活都挤在 2 个 worker 上。两个并发会话各自进入同步段（SQLite 写/读盘）就占满线程，第三个会话的回合**排队等待**；表现是多标签页/TUI+Web 并用时「有时候一句话发出去半分钟才开始流」。这不是慢，是线程池容量写死 | 把 worker 数改为可配（默认 `max(4, cores)`），或让「回合执行」与「慢 RPC」分成两个 runtime；至少把纯同步 IO 全部 `spawn_blocking`，并为线程池饱和加一条 `tracing::warn` |
| CORE-RT-03 | P1 | 崩溃边界 | `core/src/gateway/server.rs:959-968`、`988-1008` | `spawn_slow_dispatch` 的 `task` 里 `_guard`（inflight 递减）在 panic 展开时会执行，但结尾的 `resp_tx.send(resp)` 不会；返回的 `JoinHandle` 被直接丢弃（`slow_runtime().spawn(task)` 返回值未绑定）。全 `core/src` 无 `catch_unwind` 包裹 dispatch（仅 `memory/short_term.rs:2264`、`terminal/pty.rs:249` 有） | 任一 RPC 处理器 panic（见 CORE-RT-25 的可达点清单）→ 客户端永远收不到该 `id` 的 `res`，前端那个调用挂到天荒地老（流式判死 630s 只覆盖事件，不覆盖 req/res）。日志里只有 tokio 的 panic 摘要，**没有方法名**，排障等于盲猜 | 用 `AssertUnwindSafe` 包住 `dispatch`，panic 时回 `RpcError::internal("PANIC")` 并 `tracing::error!` 带上 method/id；同时保留 JoinHandle 便于观测 |
| CORE-RT-04 | P1 | 数据正确性 | `core/src/model/llm.rs:2189-2196`（`chat_complete_stream`）、`2676-2682`（`chat_stream_with_tools`，第二份同构实现） | `let chunk_str = String::from_utf8_lossy(&bytes); buffer.push_str(&chunk_str);` —— 按**字节 chunk**做有损 UTF-8 解码，没有字节级重组。行内 `Err(e)` 分支直接把流打断（`llm.rs:2310-2313`、`2331-2333`） | 中文/emoji 在 TCP 分片边界被切断时：① 落在字符串中间 → JSON 仍合法，用户看到 `出\u{FFFD}\u{FFFD}现` 这类乱码，**无任何告警**；② 落在结构位置 → JSON 解析失败 → 整个模型 round 以错误终止（并可能被 `retry_guard` 判为不可重试 → 回合失败）。对中文优先的产品这是持续性的输出质量缺陷 | 改成 `Vec<u8>` 缓冲 + 只对 `\n` 切片做 `std::str::from_utf8`（不完整尾字节留到下一 chunk）；两处实现合并成一个 `SseLineDecoder` 并加「chunk 边界切在多字节字符中间」的单测 |
| CORE-RT-05 | P1 | 超时/重试放大 | `core/src/gateway/methods.rs:5931`（`PROBE_TIMEOUT_SECS=3`）、`2499-2517`（`py_call_timeout`）、`890-944`（`is_read_only_method`）、`1667-1683`（代理兜底） | 名称是 PROBE 的超时被当成**全部** Python 代理调用的预算；`guard_retryable` 只为「只读」方法保留 `retryable:true`，而白名单按末段动词前缀匹配，含 `render / export / load / preview / probe / hydrate / subscribe` | 任何 >3s 的侧车方法（`sessions.search` 大库、`logs.tail` 大文件、`migration.sources.preview`、模型发现、`artifact.acceptance.check` 的 Playwright）都会**假超时**；而超时只是 drop 了客户端 future，Python 侧仍在跑 → 前端按 `retryable` 自动重放 → 同一份重活跑两遍。`render/export` 被判只读更是直接放大成重复落盘 | 超时按方法族分档（读/写/长任务），常量改名；白名单收紧为「确实无副作用」的动词，`render/export/load` 移出；超时错误体带上「上游可能仍在执行」的语义 |
| CORE-RT-06 | P1 | 被埋没的能力 | `core/src/context/recipe.rs`(1177 行)、`core/src/harness/decision_reuse.rs`(1132)、`core/src/agent/capability_bench.rs`(911)、`core/src/workflow/ralph.rs`(413)、`core/src/model/omni_execution.rs`(222) | 5 个模块都已在 `mod.rs` 声明（`context/mod.rs:21` `pub mod recipe;`、`harness/mod.rs:30`、`agent/mod.rs:10`、`model/mod.rs:27`），但全 `core/src` grep 主类型只命中自身：`ContextRecipe`=11 命中/1 文件、`DecisionReuseController`=8/1、`BenchReport`=4/1、`RalphRunner`=11/1、`OmniExecution`=27/1 | ~3,855 行代码从未在运行时执行过：既没有 RPC、没有 CLI 入口，也没有被 chat/runtime 装配点调用。`recipe.rs` 自己的模块头（`recipe.rs:40-44`）承认「真正按配方裁剪消息的装配点在 gateway/chat.rs / agent/runtime.rs，本轨落的是配方表…」——即**只做了表，没做消费者**。这五块是最容易在后续迭代里被误当「已有能力」的坑 | 要么接线（`recipe` 接 `chat.rs` 组装、`ralph` 接一个 `workflow.ralph` RPC），要么删除/移入 `docs/legacy` 并在路线图里销账；禁止 `pub mod` 但零消费者的状态长期存在（本仓已有 `check_wiring_claims` 门禁，可加一条「零引用模块」守卫） |
| CORE-RT-07 | P1 | 安全面 | `core/src/serve/acp/listener.rs:32-44`；`core/src/serve/acp/session.rs:261-329`、`342-356`；`core/src/cli/program.rs:1716`、`1758-1764` | `marguerite serve` 用 `AcpSession::new_full(…, build_acp_tool_registry(config), …)` 起监听，默认端口 **18181**（固定）；`tools.invoke` 直接 `tool.execute(&args).await` / `reg.execute_local_tool`，**不经过** `guard::permission_matrix::decide_tool`、不登记 `tools::reliability` 账本；监听层无 token、无 Origin、无鉴权 | 本机任意进程（含被降权的子进程若 ACL 允许）可零凭据执行本进程工具集中的任意工具（含 `shell_exec`/写文件），**绕过网关 token 与审批矩阵**；网关那侧的整套鉴权在 ACP 面完全不成立。作者在 `permissions.list` 里诚实声明 `external_auth:false`（`session.rs:346`），但启动横幅只写「仅回环」 | ACP 面至少二选一：① 复用 `gateway-token`（同一份 bearer），② 只暴露只读方法（`tools.list`/`session.info`），`tools.invoke` 走审批门。并在 `serve` 启动横幅与 `docs/mcp.md` 显式写明「本面无鉴权」 |
| CORE-RT-08 | P1 | 进程生命周期 | `core/src/gateway/server.rs:500-515`；`core/src/gateway/auth.rs:155-159` | `axum::serve(listener, build_router(state)).await` **未挂** `with_graceful_shutdown`；全 `core/src` grep `ctrl_c|tokio::signal|graceful_shutdown` = **0 命中**（只有 TUI 一个测试名）。其后的 `stop_all()` 回收插件 MCP 子进程与告警只在 serve **正常返回**时执行。`remove_instance_pointer` 定义在 `auth.rs:155`，全仓 0 调用 | Ctrl+C / 关窗 = 硬杀：① 插件 MCP 子进程变孤儿（`plugins/mcp_launch` 的 `PROCS` 是 `OnceLock`，不会自然 drop）；② 实例指针文件残留（靠下次启动 `sweep_stale_instance_pointers` 自愈，但会误导外部脚本读到死 pid 的 token 路径）；③ 在途回合的 SQLite 写被截断（WAL 保证不坏，但 `turn_attempts` 留下 `running` 行，见 CORE-RT-18） | `serve(...).with_graceful_shutdown(shutdown_signal())`，在 `shutdown_signal` 里 `remove_instance_pointer` + `stop_all()` + 给在途回合 3–5s 收口窗口；Windows 用 `tokio::signal::ctrl_c()` |
| CORE-RT-09 | P1 | 可用性 | `core/src/serve/acp/listener.rs:36` | `while let Ok((stream, _peer)) = listener.accept().await` —— `Err` 分支直接跳出 `while`，task 正常结束 | 一次瞬时 accept 错误（Windows 上 `WSAECONNRESET` 在 accept 上并不罕见；或 FD 耗尽 `EMFILE`）就让 ACP 服务**永久静默停止**，而进程还活着、`serve` 还打印着「已启动」。用户侧表现为编辑器插件突然连不上且不自愈 | `loop { match accept().await { Ok(..) => .., Err(e) => { warn!; sleep(50ms); continue } } }`，并对连续失败计数 |
| CORE-RT-10 | P1 | 背压/事件完整性 | `core/src/events/bus.rs:93-128` | `try_send` 的 `Full` 分支：非终态帧直接 `dropped.fetch_add(1)` + `warn!`（`bus.rs:118-123`），而 `sessions.changed` 是**非终态**；终态帧（Error/Done）改为 `handle.spawn(async move { tx.send(..).await })`（`bus.rs:100-117`），**无任务数上限、无顺序保证** | 慢消费者（WS `send_text` 卡在 10s 写超时、或前端读窗口满）超过 1024 条缓冲后，UI 依赖的 `sessions.changed` 被静默丢弃 → 会话列表/running 态与后端漂移，直到用户手动刷新。终态补送任务在极端场景（多会话同时失败）会形成一批无序 await 任务，Done 可能晚于下一轮的 Text 到达 | 给「状态类事件」（`sessions.changed`/`Status`）单独定性为终态或走「合并队列（每会话只保留最新一条）」；终态补送加 `Semaphore` 上限 + 每连接串行化；把 `dropped_events` 暴露到 `health`/`runtime.status` |
| CORE-RT-11 | P1 | 写放大/磁盘 | `core/src/agent/stream_loop.rs:1206-1207`、`1239-1241`、`1632-1655`、`1762-1772`、`1837-1846`；`core/src/agent/turn_checkpoint.rs:354-357` | `TurnCheckpointWriter::save` 每次把**整段 history**（`self.cp.messages = history.iter().map(Into::into)`，`stream_loop.rs:551`）序列化进 `turn-checkpoints.db`；一次 round 至少 3 处 save（模型请求前 / 每个工具执行前 / 每个工具执行后 / 批次后）。有 7 天清理（`turn_checkpoint.rs:354-357`） | 长回合写放大是 O(轮数 × 工具数 × 历史长度)：50 轮 × 3 工具 = 200 次全量 JSON 写，每次随历史线性增长 → 单回合数百 MB 级写入与明显 IO 抖动（尤其 Windows + HDD）。7 天清理只限制「保留多久」，不限制「写多少」 | save 改增量（只追加 `round`/`batch`/`effects` 变更 + 周期性全量快照）；或在无 pending 工具时只写 `round`+游标，不重写 messages |
| CORE-RT-12 | P1 | 限流缺失 | `core/src/gateway/server.rs:1895-1897`、`1905-1914`、`704-707` | `rate_limit_applies` 只覆盖 `/api/*`（且 `/api/health` 豁免）；`/ws` 的 JSON-RPC **完全没有速率限制**，只有 `MAX_INFLIGHT_PER_CONN=64` 的在途上限 | 单个连接可以以任意 QPS 提交 RPC：64 个在途 × 每个都可能是 `sessions.list`/`kb.search` 这类重查询，直接压满 CORE-RT-02 的 2 线程池，把正常会话饿死。多标签页或一个坏掉的重连循环（历史上出现过 23.9 万次未授权握手，见 `protocol.rs:903-906`）就能做到 | 在 `handle_ws` 的 `req` 分支加令牌桶（与 `rate_limit::RateLimiter` 复用，键=连接 id），超限回 `OVERLOADED/RATE_LIMITED` 而不是静默排队 |
| CORE-RT-13 | P2 | 取消语义 | `core/src/orchestration/cancel.rs:10-11` vs `core/src/orchestration/mod.rs:2175`、`3893`、`3993` | 模块头声称「成员任务在 `select!` 里等这个信号，命中后立刻收口」；实际成员侧只有阶段边界的 `if self.is_cancelled() { … }` 轮询 | 「停止」在一个长模型调用（可达 `read_timeout` 默认 180s）或长工具期间不生效，用户点了停止还得等当前调用返回；期间 UI 已显示停止 → 状态不一致 | 要么把 `select!` 真接进成员的关键 await 点，要么把文档改成「阶段边界协作取消」并让 UI 显示「正在收口」 |
| CORE-RT-14 | P2 | 无界输入 | `core/src/serve/acp/listener.rs:47-52` | `BufReader::new(read_half).lines()` 逐行读，**没有行长上限**、**没有读超时**、**没有连接数上限**（`start_listener` 每个 accept 直接 `tokio::spawn`） | 一个不会发 `\n` 的客户端（或坏掉的插件）让该连接缓冲无限增长；大量半开连接累积 FD 与内存；无读超时意味着僵尸连接永久占用 | 换成 `read_until(b'\n')` + 手动长度上限（如 1 MiB）+ `tokio::time::timeout` + `Semaphore` 连接上限 |
| CORE-RT-15 | P2 | 线程/资源 | `core/src/gateway/chat.rs:3161-3176` | 每个在跑回合起一个**独立 OS 线程**，`loop { sleep(250ms); if abort.is_finished() { return } … }` | 10 个并发会话 = 10 个常驻线程 × 4 次/秒唤醒；线程栈（默认 2MB 虚拟）与调度开销随并发线性增长。用线程是对的（要绕过 runtime 饿死），但缺「多回合共享一个 ticker」的实现 | 单个全局 ticker（1 线程）扫描一个 `HashMap<task_id, WatchEntry>`；或按 250ms 全局扫描所有活跃 `TurnProgress` |
| CORE-RT-16 | P2 | 无界缓冲/CPU | `core/src/model/llm.rs:2190-2195`、`2677-2681` | `buffer.push_str(&chunk_str)` 后 `buffer = buffer[line_end+1..].to_string()` —— 每行都整段重建（O(n²)），且 `buffer` 在出现 `\n` 前无上限 | 单行超长（模型把整个 JSON 塞一行、或上游保持连接只发半个事件）时内存随流长度增长；大流量下字符串重建吃掉 CPU | `Vec<u8>` + 游标 + `drain(..=pos)`，并给单行加硬上限（如 8 MiB）后报错 |
| CORE-RT-17 | P2 | 子进程泄漏 | `core/src/gateway/local_models.rs:1421-1433`、`1510-1530` | `spawn_ollama_pull` 用 `Command::spawn()`，未设 `kill_on_drop`；拉起的守护线程只等待退出码。网关退出时无人 kill | 用户点「下载模型」→ 网关被关/崩 → `ollama pull` 继续在后台下载（占用带宽/磁盘），下次启动 `models.local.status` 读到的是台账里的旧 pid | 记录 pid 到台账（已有 `pid` 字段）并在启动时 `kill_pid` 孤儿；或 `Group`/`kill_on_drop(true)`（tokio 进程） |
| CORE-RT-18 | P2 | 状态残留 | `core/src/gateway/chat.rs:1407-1425`（仅 `chat.retry` 收口 `STALE_RUNNING`） | 进程重启后在 `turn_attempts` 里留下的 `running` 行，只有在用户点「重试」时才会被标 `failed`；新发消息路径不检查 | 「上次崩在一半」的会话在复盘/用量页可能长期显示 running；`turn_checkpoints` 的 `running` 行同理（启动只做诊断告警，`server.rs:438-454`） | 启动时统一收口：把 `turn_attempts`/`turn_checkpoints` 里 `running` 且进程已不存在的行标 `interrupted`（`chat_turn_recovery::interrupt_turn_checkpoint` 已是现成函数） |
| CORE-RT-19 | P2 | panic（低频） | `core/src/model/llm.rs:794` | `let built = builder.build().unwrap_or_default();` —— reqwest `Client` 的 `Default` 实现是 `Client::new()`，其内部 `expect` 在 TLS 后端初始化失败时 panic | 在无可用 TLS 后端的机器上（部分精简 Windows 镜像 / 冷门 OpenSSL 组合），第一发请求就 panic 在 provider 路径上；叠加 CORE-RT-03 就是「无回包挂死」 | `match build() { Ok(c) => c, Err(e) => { error!(...); 返回明确错误 } }` —— 不要用 `unwrap_or_default` |
| CORE-RT-20 | P2 | 重连补齐缺口 | `core/src/events/bus.rs:152-170`；`core/src/gateway/protocol.rs:848-858` | 总线有 `history(since)`/`history_all()` 回放缓冲（2000 条），但协议层没有「按 seq 续传」的方法：`SUPPORTED_EVENTS` 只有 tick/sessions.changed/artifact.updated/desktop.action_done/session.event.*，`SUPPORTED_METHODS` 无 `events.replay`/`sessions.events.since`。消费方仅 `orchestration.status`(`gateway/orchestrate.rs:204`)、`sessions.timeline` 等内部用途 | WS 断线重连后，断线期间发布的 `session.event.*` **无法补齐**：前端只能重新拉 snapshot，流式正文/思考的中间片段永久丢失。对「长任务跑着、用户切网/休眠」是常态场景 | 加一个 `session.event.since { sessionKey, sinceSeq }` 或让 `connect` 接受 `resumeSeq`，命中时从 history 补发（seq 已在 `handle_ws` 单调递增，改造面很小） |
| CORE-RT-21 | P2 | 超时常量碎片化 | `chat.rs:3030`(90s)、`chat.rs:5930`(`IDLE_TIMEOUT_SECS=900`)、`methods.rs:5931`(3s)、`server.rs:728`(180s idle)、`server.rs:994`(10s write)、`tool_cycle.rs:186-209`(30–900s)、`timeouts.rs` | 6 个互不引用、语义重叠的超时散落在 4 个文件，其中 3 个靠环境变量覆盖（`MARGUERITE_TURN_STALL_TIMEOUT_SECS`、`MARGUERITE_NETWORK_RECOVERY_*`、`MARGUERITE_LLM_MAX_RETRIES`） | 调参时无法判断「调哪个才生效」；CORE-RT-01 这类矛盾正是碎片化的产物。运维侧也没法一次性看到当前生效值 | 收敛到一个 `RuntimeTimeouts` 结构（可序列化、可打印），`runtime.status` 里回显 |
| CORE-RT-22 | P2 | 测试/生产路径分叉 | `core/src/gateway/server.rs:976-979` | `#[cfg(test)] tokio::spawn(task)` / `#[cfg(not(test))] slow_runtime().spawn(task)` | 单测永远跑不到生产用的独立 runtime 路径——CORE-RT-02（2 线程池）与「慢任务是否会卡住 WS 循环」这两类问题在测试里**结构上不可能暴露**。注释已说明原因（thread_local 配置隔离），但代价是核心并发语义无测试覆盖 | 把 runtime 句柄做成可注入（`Arc<RuntimeHandle>`），测试注入 current-thread runtime，生产注入 2 线程池；或用 `MARGUERITE_TEST_SLOW_RUNTIME=inline` 让生产代码可在测试里选路径 |
| CORE-RT-23 | P2 | 队头阻塞 | `core/src/serve/acp/listener.rs:47-66` | `handle_conn` 在 `while` 里 `session.handle(line).await` 后才读下一行 | 一个 `agent.invoke`（可能跑几分钟）期间，同连接上的 `ping`/`health` 全部排队 → 客户端健康探测超时 → 判定服务已死并重连 | 读循环与执行解耦（每连接一个有序执行队列 + 支持 `cancel` 通知），或至少把 `ping`/`health`/`session.info` 走快路径 |
| CORE-RT-24 | P2 | 取消后副作用 | `core/src/gateway/chat.rs:1601-1603`、`core/src/gateway/chat_turn_recovery.rs:240-246`；`core/src/agent/tool_cycle.rs:1122-1164` | abort 只 abort 外层 handle；内层靠 `AbortOnDrop` 间接 abort；工具执行本身是 `tokio::time::timeout(t, exec_tool)`，future 被 drop 后**子进程/HTTP 连接是否终止取决于各工具实现**（未逐一核验，待验证） | 点「停止」后 `ffmpeg`/`blender`/`curl` 可能仍在跑，输出写向已被判定失败的任务；用户重试 → 双写同一产物 | 待验证：抽查 `tools/media.rs`、`tools/shell` 是否用 `tokio::process::Command`（`kill_on_drop(true)`）或显式 `Child::kill`；建议统一提供 `CancellationGuard` 给所有长工具 |
| CORE-RT-25 | P2 | panic 可达点 | `gateway/chat.rs:294`、`model/router.rs:620``901`、`model/registry.rs:783`、`agent/subagent.rs:678``704`、`plan/mod.rs:1532`、`plan/runner.rs:2436`、`gateway/sessions.rs:1919`、`agent/runtime.rs:1309` | 生产段 81 处标记中最「离请求近」的 10 处（见 §5.1）。其中 `router.rs:620`/`901` 是 `Mutex::lock().unwrap()`（中毒永久化），其余多为「不变量已保证」的 expect | 单点触发概率都低，但**叠加 CORE-RT-03（无 panic 边界）**后后果被放大成「客户端无回包」。`router.rs` 的中毒语义尤其危险：一次 panic 会让**之后所有**模型调用继续 panic，直到重启 | 见 §5.1 表格的逐条建议；最低成本是把 `router.rs` 两处改成 `unwrap_or_else(|e| e.into_inner())`（全仓已有这个惯用法，仅这 2 处漏了） |
| CORE-RT-26 | P3 | 文档/代码漂移 | `core/src/gateway/protocol.rs:306-307` | 注释写「Goal Round Driver（通过 gateway::goal 适配器；methods.rs dispatch 接入待后续）」，实际 `methods.rs:1161-1162` 与 `4234-4235` 都已接入，且有 `goal.rs` 的 `dispatch_sync` 测试 | 后来者会以为 goal.* 未接线而重复实现或误删 | 删掉「待后续」四个字 |
| CORE-RT-27 | P3 | 代码质量 | `core/src/agent/runtime.rs:1294-1313` | 注释自承「使用 unsafe 来延长生命周期…这里使用一个技巧」，实现是往 `session.metadata` 塞 `_last_response` 再 `.unwrap()` 取回（`runtime.rs:1309`） | 无实际 UB，但这是「用全局可变状态模拟借用」的坏范式，且 `_last_response` 会永久占用 metadata 一份正文副本；改动时极易漏掉 | 直接返回 `String`（调用方 `orchestration/mod.rs:2125` 与 `cli/program.rs:378` 都在 `.to_string()`，改签名成本极低） |
| CORE-RT-28 | P3 | 死代码 | `core/src/gateway/auth.rs:155-159` | `remove_instance_pointer` 全仓 0 调用（grep 确认） | 与 CORE-RT-08 同源：本意是正常退出删指针，实际永不执行 | 接线到 graceful shutdown，或删掉 |
| CORE-RT-29 | P3 | 代码质量 | `core/src/gateway/chat_turn_recovery.rs:321-323` | `use crate::timeouts::BUSY_TIMEOUT_SECS;` 出现在文件**尾部**（第 323 行，测试模块之前），且夹在注释与 `#[cfg(test)]` 之间 | 合法但反常，容易在重构时被误删/误移 | 上移到文件头部 use 区 |
| CORE-RT-30 | P3 | 审计噪声 | scope 清单内的 10 个纯测试文件 | `gateway/{market_install/tests.rs, loopback_tests.rs, loopback_event_tests.rs, security_seam_tests.rs, capability_refs_tests.rs, session_load_bench.rs}`、`model/wire_api_tests.rs`、`orchestration/mcp_activation_tests.rs`、`router/tests.rs` | 它们贡献了 184 个 panic 标记（占「非测试模块」统计的全部噪声），让「按文件数算风险」完全失真 | 下次生成 scope 时把它们单列一档（`test-only`），或从 scope 里剔除并在 `core-tests-examples` scope 里覆盖 |
| CORE-RT-31 | P3 | 契约守卫缺口 | `core/src/gateway/protocol.rs:1300-1377`；`methods.rs` 596 声明 vs 519 字面臂 | 只有「dispatch 臂 ⊆ SUPPORTED_METHODS」一个方向的自动守卫；反方向（声明 ⊆ 可分派）依赖 `webui/scripts/check-rpc-contract.mjs` 与人工。实测差集 84 条：抽查 30 条全部可追溯到 Rust `if` 分支（如 `session_refs.*` `selfevolve.*` `packs.execute` `mcp.servers.setEnabled`）或 `pyengine` 实现（`channels.*` `onboarding.*` `exec.proposals.*` `logs.*` `meta.*`），**未发现真幽灵方法**；但 `artifact.acceptance.*`/`router.feedback.submit` 等仅在 `pyengine` 命中，纯 Rust 模式下必失败 | 每次新增方法都要人肉判断是否「只在侧车存在」；一旦侧车某方法被删就是静默的 100% 失败 | 在 Rust 侧维护一张「仅侧车实现」的显式白名单（带 `pyengine` 路径引用），CI 校验白名单条目在 `pyengine` 里仍存在 |

---

## 4. 半成品 / 未接线清单

### 4.1 已实现、零调用（本轮最硬的「被埋没能力」）

| 模块 | 行数 | 证据（全 `core/src` grep 命中文件数） | 缺的那一段 |
|---|---|---|---|
| `core/src/context/recipe.rs` | 1177 | `ContextRecipe` 11 命中 / **1 文件** | 消费者：`gateway/chat.rs` 组装点未调 `compose()`/`allocate()`（模块头 `recipe.rs:40-44` 自承） |
| `core/src/harness/decision_reuse.rs` | 1132 | `DecisionReuseController` 8 / **1** | `harness/dispatch.rs` 未接复用控制器 |
| `core/src/agent/capability_bench.rs` | 911 | `BenchReport` 4 / **1**、`tasks()`/`evaluate()` 仅自引用 | 无 RPC（`capabilities.*` 里没有 bench）、无 CLI |
| `core/src/workflow/ralph.rs` | 413 | `RalphRunner` 11 / **1** | 无 `workflow.ralph` RPC、无 CLI 子命令 |
| `core/src/model/omni_execution.rs` | 222 | `OmniExecution` 27 / **1** | `model/omni.rs` 未调用它（`omni.rs` 有 +119/−17 未提交改动） |

> 合计 **3,855 行**。已排除误报：`core/src/persona/love_cases.rs` 是 `#[cfg(test)] mod love_cases;`（`persona/mod.rs:15-16`），属测试资产，不算死代码。

### 4.2 写了但永不执行

- `gateway/server.rs:501-514` 的退出收尾（插件 MCP 子进程回收）：无 graceful shutdown → 永不执行（CORE-RT-08）。
- `gateway/auth.rs:155` `remove_instance_pointer`：零调用（CORE-RT-28）。
- `events/bus.rs:100-117` 的终态补送：**会**执行，但无上限、无顺序保证（CORE-RT-10）。

### 4.3 已接线但只在窄条件下可用

- `goal.*`（8 个方法）：`methods.rs:1161`/`4234` 已接，但 `protocol.rs:306` 注释仍说「待后续」。
- `sessions.promptCacheKeepalive.*`、`migration.sources.preview`、`artifact.acceptance.*`、`router.feedback.submit`：仅 `pyengine` 实现，纯 Rust 模式（侧车未起）下必失败——而 `supportsMethod()` 会回 true，UI 入口可见（CORE-RT-31）。

---

## 5. 长期运行稳定性专项

### 5.1 panic / unwrap 分布（问题 5）

**全 scope 原始计数（含测试）**：`.unwrap()` **2907**、`.expect(` **1304**、`panic!(` **153**、`todo!/unimplemented!` **0**、`unsafe` **12**、`TODO/FIXME/未实现` 注释 **75**。

**按 `#[cfg(test)] mod tests` 切边界后的生产段**：总计 **81** 处 —— `.unwrap()` **23**、`.expect(` **52**、`panic!/unreachable!` **6**；10 个纯测试文件另有 184 处。即 **96% 的 panic 面在测试代码里**，这在 238k 行 Rust 里属于相当克制的水平；全仓 `todo!/unimplemented!` = 0 说明没有「留空实现」的传统。

**最危险的 10 处（按「请求路径可达性 × 后果」排序）**：

| # | 位置 | 形态 | 可达性 | 后果 | 处置 |
|---|---|---|---|---|---|
| 1 | `model/router.rs:620` | `self.clients.lock().unwrap()` | 每次 `client_for`/`select_model`（即每次模型调用） | **Mutex 中毒永久化**：一次 panic 后所有模型调用继续 panic，直到重启 | 改 `unwrap_or_else(|e| e.into_inner())` |
| 2 | `model/router.rs:901` | `self.clients.lock().unwrap().clone()`（`Clone` impl） | 每次 `ModelRouter::clone` | 同上 | 同上 |
| 3 | `gateway/chat.rs:294` | `ProjectionStore::open(None).expect("内存投影库必可用")` | `chat.send` 首次投影（请求路径） | SQLite 内存库创建失败（OOM/FD 耗尽）→ panic → 叠加 CORE-RT-03 = 无回包 | 降级为「投影禁用 + warn」 |
| 4 | `model/registry.rs:783` | `self.profiles.remove(id).unwrap()` | `models.profiles.remove` | 有 `contains_key` 前置（777），实际不可达；但同函数的 `deterministic_active_fallback` 若返回空则下一步可能空指针式逻辑错 | 改 `if let Some(r) = remove`（零成本） |
| 5 | `gateway/sessions.rs:1919` | `ThinkingEffort::from_key(raw).expect("档位已在写入前校验")` | `session.thinking.get/set` | **持久化数据不可信**：老版本写入的档位、或用户手改配置，会让读路径 panic | 未知值回落默认 + warn |
| 6 | `plan/mod.rs:1532` | `hits[hit_idx.expect("advance 判定必然带命中下标")]` | `plans.run.advance` | 索引越界 panic（不变量跨函数维护，易漂移） | 改 `get()` + 早退 |
| 7 | `plan/runner.rs:2436` | `.expect("并行任务必须登记步骤身份")` | `plans.parallel.run` | 并行分支 panic → 该 run 的 JoinSet 收口被打断 | 改 `let Some(..) else { break }` |
| 8 | `agent/subagent.rs:678`/`704` | `payload.as_object_mut().expect("工具 trace 字段必须是对象")` | 子代理每次工具调用 | `tool_trace_fields` 一旦改返回类型就 panic（两处重复） | 改 `if let Some(obj)` |
| 9 | `agent/runtime.rs:1309` | `metadata.get("_last_response").unwrap()` | `process_input`（CLI/orchestration 在用） | 紧接 `insert`（1301）故当下安全；但 `metadata` 是 `HashMap<String,String>`，任何清理逻辑都会让它炸 | 见 CORE-RT-27（返回值改 `String`） |
| 10 | `gateway/server.rs:943` | `.expect("慢方法 runtime 应可构建")` | 首次 `spawn_slow_dispatch`（**启动后第一条慢 RPC**） | **启动期可接受，但时机不是启动期**：线程预算耗尽/FD 耗尽时会在运行期 panic，且发生在「第一个用户请求」上 | 改成返回 `Result`，失败时回 `INTERNAL` 而不是 panic |

> 结论：本 scope **不存在「满屏 unwrap 的请求路径」**，风险集中在「极少数裸 `lock().unwrap()`」与「无 panic 边界」这两件事上；后者（CORE-RT-03）比前者重要一个数量级。

### 5.2 崩溃恢复（问题 1）

| 子问题 | 结论 | 证据 |
|---|---|---|
| LLM 超时 | **已缓解**。`read_timeout` 而非整包超时（`llm.rs:768-778`），默认 180s（`llm.rs:188-197`）；超时按 `is_retryable_error(None)` 重试（`llm.rs:497-505`） | 不会因「长推理」被整包掐断 |
| 断流 | **已缓解**。`finish_reason` 缺失 → `stream_truncated=true` 并如实上报 `Done{truncated}`（`stream_loop.rs:1397-1446`）；网络类错误走 `network_recovery`（8 次 / 120s 预算 / 指数退避 + 20% 确定性抖动，`network_recovery.rs:18-26`、`103-121`） | 有界、可分类、不无限等待 |
| 工具 panic | **部分缓解**。回合任务被 `observe_turn` 观察（`chat.rs:1303-1305` → `chat_turn_recovery.rs:263-286`），`JoinError::is_panic` → 发布 `TURN_PANIC` 终态 + 回合 checkpoint 标 `interrupted` + 清运行表；**但只覆盖 chat 回合**。其它 spawn（`team.run`、`plans.implement`、`orchestrate.run`）若 panic 无人观察 | 见 CORE-RT-03 |
| 取消 | **已实现但粒度粗**。`chat.abort` 摘句柄 + `AbortOnDrop` 间接中止内层（`chat_turn_recovery.rs:240-246`）；orchestration 取消只在阶段边界轮询（CORE-RT-13） | 不会永久卡死，但有延迟窗口 |
| 永久卡死 | **已缓解（有兜底）**。90s 看门狗（`chat.rs:3161-3262`）在「无输出」时发 `TURN_STALLED` 并 abort；等用户（审批/澄清）时显式豁免（`chat.rs:3145-3154`、`3185-3208`） | 代价见 CORE-RT-01 |
| 重复执行 | **已缓解（做得很细）**。`retry_guard::model_round_retry(已解析调用数, 已执行结果数)` 在「本轮已有工具进度」时**拒绝重发模型请求**（`stream_loop.rs:1229-1267`、`1289-1327`）；回合断点用幂等键把「已登记外写但结局未知」标 `OUTCOME_UNKNOWN` 而不重放（`stream_loop.rs:1741-1790`）；`guard_retryable` 把非幂等写的 `retryable` 强制为 false（`methods.rs:946-959`） | 本 scope 最值得保留的机制 |
| 状态不一致 | **部分**。`turn_attempts` 的 `running` 残留只在 retry 路径收口（CORE-RT-18）；`sessions.changed` 可能被总线丢弃（CORE-RT-10） | 需要上面两条修完 |
| 进程崩溃后 | **半自动**。重启后 `TurnCheckpointStore::list_running()` 只做告警（`server.rs:438-454`），真正的续跑要用户重发同一回合（`turn-<n>` 键相同）；`TaskCheckpoint` 标注「操作员可 abandon / 重放」（`chat.rs:1016-1025`） | 设计上选择「不自动重放」（避免重复副作用），可接受但需在 UI 明示 |

### 5.3 长连接（问题 2）

| 项 | 结论 | 证据 |
|---|---|---|
| 断线重连 | 客户端驱动；服务端无「按 seq 续传」入口（CORE-RT-20） | `protocol.rs:848-858`、`bus.rs:152-170` |
| 半开连接 | **已处理**。180s 无入站帧即主动断开（`server.rs:728`、`874-883`）；WS ping 立即回 pong 且 `select!` 用 `biased` 保证入站优先（`server.rs:743-748`） | 这是修过真事故的代码（注释有现场数据） |
| 缓冲无界增长 | **WS 侧有界**（订阅者 1024、在途 64、写 10s 超时）；**ACP 侧无界**（CORE-RT-14）；**SSE 行缓冲无界**（CORE-RT-16） | `bus.rs:21`、`server.rs:707`、`server.rs:994` |
| 慢消费者 | **有反压但与客户端续传能力不匹配**：非终态帧直接丢（CORE-RT-10） | `bus.rs:118-123` |
| 单连接内存上限 | WS：≈`64 在途响应 + 1024 事件信封`（信封含 payload，实测单条可达数十 KB → 极端 10–50 MB/连接）；**无显式上限，只有这些间接界定**。outbound 帧大小无校验（HelloOk 声明 `max_frame_bytes: 16MB`（`protocol.rs:1039`）但**没有任何代码执行它**） | 建议：`send_text` 前按声明值校验并报错 |

### 5.4 并发（问题 3）

| 项 | 结论 | 证据 |
|---|---|---|
| 全局锁 | 有，但都很短（registry/history/subs/rate_limiter/chat 运行表）。全 scope **只有 4 处** `lock()/read()/write() + unwrap/expect`（`router.rs:620,901`、`chain/executor.rs:453`、`harness/edg.rs:491`），其余统一用 `unwrap_or_else(|e| e.into_inner())` 抗中毒 | 良好 |
| `RwLock` 跨 await | 未发现明显案例；`GatewayContext`/`CURRENT_CTX`（`methods.rs:329-342`）是短暂读 | — |
| tokio task 泄漏 | **两处风险**：① 慢方法任务 `JoinHandle` 被丢弃（CORE-RT-03）；② 事件总线终态补送无上限 spawn（CORE-RT-10）。另有 `chat.rs:4647` 的私有总线转发 task（随 `private_bus` 生命周期结束，正常）；`plan/runner.rs:429-529` 的 `LedgerTap` 有 `Drop` abort（良好） | 见 ID |
| channel 无界 | **1 处** `server.rs:704` `mpsc::unbounded_channel::<String>()`。实际由 `MAX_INFLIGHT_PER_CONN=64` 间接封顶（响应在任务结束前写入，guard 在任务结束时才 -1），**不是无界，但依赖两个不变量同时成立**，脆弱 | 建议换 `channel(64)` 并显式处理满 |
| 背压缺失 | ACP 每连接无上限（CORE-RT-14）；WS 有 64 在途上限（良好） | — |
| 线程池容量 | **写死 2 线程**（CORE-RT-02） | `server.rs:939` |
| 并发上限一致性 | `orchestration/mod.rs:8558` `max_concurrent: 64` 与 `ModSubAgentConfig` 的 5 片推导（`mod.rs:5418`）并存；前者是子代理并发默认值，对 2 线程 runtime 明显过量 | 建议按 runtime worker 数推导 |

### 5.5 超时 / 重试 / 退避（问题 4）

- **硬编码无限等待**：未发现 `loop { await }` 型无界等待。三处「看起来会无限」的地方都有预算：`network_recovery`（8 次/120s）、`wait_for_provider_network`（回环端点 1.25s 预算，`stream_loop.rs:928-939`）、`turn_watchdog`（90s）。`ACP handle_conn`（`listener.rs:50`）例外——它 **没有任何读超时**，等价于「无限等待下一行」（CORE-RT-14）。
- **重试放大副作用**：机制层面已封（`retry_guard` + `guard_retryable` + 幂等键），但有 2 个漏口：① `is_read_only_method` 把 `render/export/load` 判只读（CORE-RT-05）；② 侧车 3s 超时后 Python 侧仍在执行，重试 = 双份负载（CORE-RT-05）。
- **退避**：LLM 1s 基数（`llm.rs:500`）、网络 250ms 指数 + 20% 抖动（`network_recovery.rs:103-121`）、侧车 800ms 建议（`methods.rs:5932`）。均有上界。

### 5.6 进程生命周期（问题 6）

| 项 | 结论 | 证据 |
|---|---|---|
| 后台任务可取消 | 回合：可（`chat.abort`）；心跳：`HeartbeatStop::drop` abort（`chat.rs:2981-2993`）；计划：`LedgerTap::drop` abort（`plan/runner.rs:429`）；编排：协作式（CORE-RT-13） | 良好 |
| shutdown 是否 graceful | **否**（CORE-RT-08） | `server.rs:500` |
| 临时文件清理 | 上下文台账目录有预算裁剪（`context/session.rs:294-301`、`381`）；worktree 有 `prune`（`agent/worktree.rs:377-402`）；`turn-checkpoints.db` 7 天清理（`turn_checkpoint.rs:354-357`）；插件 MCP 子进程回收**不可达**（CORE-RT-08）；`ollama pull` 子进程无回收（CORE-RT-17） | 三条真实缺口 |
| 实例指针 | 写：启动时（`server.rs:491`）；删：**从不**（CORE-RT-08/28）；自愈：下次启动 sweep（`auth.rs:144-152`） | 可接受但应接 graceful |

### 5.7 注册/实现一致性（问题 7）

- **596** 个 `SUPPORTED_METHODS`，**519** 个 `"method" =>` 字面臂，差集 **84**：抽查 30 条，**30/30 可追溯**（Rust `if method.starts_with(..)` 分支 12 条、`pyengine` 实现 16 条、`ops_dispatch` 适配器 2 条）。**未发现「声明了但任何一侧都没有实现」的真幽灵方法**。
- 反方向：**7 个臂未在声明表里**，其中 6 个是匹配噪声（`agent.exists/not_found/builtin_immutable` 是错误码字面量，`after/at/every` 是调度触发字符串），第 7 个 `sandbox.path.create-directory` 是我抽取脚本漏了 `-` 字符，实际已在 `protocol.rs:332` 声明。**0 个真实漏声明**。
- 结论：方法注册表面（声明 ↔ 分派臂）是干净的；真正的不一致在「声明 ↔ 侧车是否存在」这一维，且目前只靠 `webui/scripts/check-rpc-contract.mjs` 守（CORE-RT-31）。
- agent 能力面：`tools.catalog` 与 `dispatch` 有一致性测试（`methods.rs` 注释 1314 行「目录有、方法无 → 前端调用必 NOT_IMPLEMENTED」）；`ASYNC_ONLY_METHODS` 有「列入 + sync 路径显式拒绝」的双向测试（`methods.rs:5400-5532`）。这块做得比 RPC 声明面更严。

---

## 6. 测试与门禁缺口

| # | 缺口 | 证据 | 风险 |
|---|---|---|---|
| 1 | 没有「长工具 + 卡死看门狗」的集成测试 | 全 scope 无 >90s 工具 + 看门狗的用例（`chat.rs` 测试用小阈值覆盖了看门狗本身，但没有与 `tool_cycle::default_timeout_for` 对账） | CORE-RT-01 这类内部矛盾无人拦 |
| 2 | 没有「dispatch panic → 客户端仍收到 res」的用例 | `server.rs` 测试段无相关用例 | CORE-RT-03 长期不可见 |
| 3 | `#[cfg(test)] spawn` / `#[cfg(not(test))] slow_runtime().spawn` 分叉 | `server.rs:976-979` | 生产并发语义在测试里结构性不可达（CORE-RT-22） |
| 4 | 没有 SSE「多字节字符跨 chunk」的用例 | `llm.rs` 测试段所有 stream 用例都是整块 ASCII 或整块 UTF-8 | CORE-RT-04 |
| 5 | 侧车代理超时只有一个硬编码档位，无「按方法族」的测试 | `methods.rs:2499-2517` | CORE-RT-05 |
| 6 | 「零引用模块」无守卫 | 5 个死模块（CORE-RT-06）都通过了全部门禁 | 未接线代码可无限累积 |
| 7 | 反方向契约守卫缺失（声明 ⊆ 可分派） | `protocol.rs:1340-1344` 注释自承该测试**已被删除** | CORE-RT-31 |
| 8 | ACP 面零鉴权/零限流无测试与文档约束 | `serve/acp/*` 仅 2 个端到端用例（`listener.rs:82`、`session.rs` 内） | CORE-RT-07/09/14 |
| 9 | 10 个纯测试文件在 scope 清单内 | 见 CORE-RT-30 | 风险统计失真（本次已人工校正） |

---

## 7. 未覆盖边界

| 未深读 | 原因 | 风险 |
|---|---|---|
| `orchestration/mod.rs`（8,797 行，仅读 ~120 行） | 单文件过大；只核了取消/并发/spawn 面 | **高**：这是第二个"网关级"复杂度中心，蜂群/专家团/formation 的执行语义、预算、失败传播未审 |
| `gateway/chat.rs`（8,955 行，读 ~700） | 同上；读了 spawn/看门狗/abort/retry/事件桥 | 中高：内存钩子、上下文装配、附件注入、路由决策未审 |
| `plan/mod.rs`(5,243)+`plan/runner.rs`(4,145) | 只读了取消与并行收口面 | 中：计划修订、回滚、checkpoint 恢复语义未审 |
| `agent/subagent.rs`(4,029)、`agent/runtime.rs`(3,966) | 只读 panic 点与结构 | 中高：子代理预算/超时/回收未审 |
| `harness/*`（ledger 2,291、liveness 3,230、meta 2,122 等） | 只读 `decision_reuse` 与 `liveness` 的引用面 | 中：台账增长与回放语义未审 |
| `context/session.rs`(3,913)、`context/compaction.rs` | 只读裁剪/预算面 | 中：压缩算法正确性与 token 记账未审 |
| `gateway/local_models.rs`(3,342)、`gateway/sidecar_proxy.rs`(≈700) | 只读进程/超时面 | 低-中：下载/安装/模型目录逻辑未审 |
| `model/llm.rs` 解析器族（`parse_*_stream_chunk` 等 ~2,000 行） | 只读流式主路径 | 中：Anthropic/Responses 协议解析细节未逐行核 |
| `gateway/methods.rs`（5,735 行，读 ~400） | 只读 dispatch 主干/代理/超时 | 中高：600+ 分支的具体实现未逐条核 |
| JSON/YAML/MD 资产（11 个） | 仅分类（`delivery_squad.json`、`modes/*.yaml` ×5、`personas/*.md` ×2、`routing_rules.json`、`seed_models.json`、`tier_rules.json`） | 低 |
| 跨 scope：`pyengine/`（18,317 个 .py） | 只做了「方法名是否存在」的比对 | 中：侧车侧的并发/重试/资源语义不在本报告范围 |

> 说明：以上文件全部**读过结构或关键段**（medium/scan-only），不存在「未读却下结论」的条目；表中「风险」是按「若出问题的影响面 × 本次读到的深度」估的。

---

## 8. 建议的下一步（按 ROI 排序，≤10 条）

1. **修 `CORE-RT-01`（90s 看门狗 vs 600-900s 工具超时）**。这是唯一一条「功能在设计上不可能成功」的缺陷，改动小（工具执行期喂 `progress.output()` 或按工具预算抬阈值），收益最大。
2. **给 `spawn_slow_dispatch` 加 panic 边界 + 日志带 method/id（`CORE-RT-03`）**。~20 行，消灭「RPC 无回包挂死」这一整类现象，并把线上 panic 从「无名」变成「可归因」。
3. **把 `slow_runtime` 的 2 线程改成可配 + 把回合执行与慢 RPC 分池（`CORE-RT-02`）**。这是并发体验的天花板。
4. **修 SSE 解码为字节级重组（`CORE-RT-04`）并合并两份重复实现**。中文产品的输出正确性问题，附带消灭 O(n²)。
5. **`py_call_timeout` 按方法族分档 + 收紧只读白名单（`CORE-RT-05`）**。消除假超时与重放放大。
6. **补 graceful shutdown（`CORE-RT-08`）**：`with_graceful_shutdown` + 收口 `stop_all`/`remove_instance_pointer`/`running` 行。一次改动解决 3 条 P1/P2。
7. **给 5 个死模块做决定：接线或删除（`CORE-RT-06`）**，并在 `verify.sh` 加一条「`pub mod` 零引用」守卫（可用 `cargo udeps` 或自写 grep 守卫）。
8. **WS 侧加连接级令牌桶（`CORE-RT-12`）+ 终态/状态事件的合并队列（`CORE-RT-10`）**。多会话/坏客户端下的稳定性。
9. **ACP 面决定安全模型（`CORE-RT-07`）**：复用网关 token，或把 `tools.invoke` 收进审批门；同时修 `accept` 循环与行长/连接上限（`CORE-RT-09/14`）。
10. **加两条测试**：①「dispatch panic 仍回错误帧」；②「>90s 工具不被看门狗误杀」。这两条是上面 1/2 的回归锁。

---

### 附：本报告使用的一次性核对命令（只读，可复跑）

```powershell
# 1) 生产段 panic 面（切 #[cfg(test)] 边界，排除 10 个纯测试文件）
# 2) 方法注册表对账（SUPPORTED_METHODS vs "x" => 字面臂）
# 3) 死模块判定：grep 主类型名，命中文件数 == 1 即未接线
#    例：ContextRecipe / RalphRunner / DecisionReuseController / BenchReport / OmniExecution
# 4) 未提交规模：git status --porcelain -- core/src ; git diff --numstat -- core/src
```

（全部命令均未写入仓库任何路径；临时产物只落在 `$env:TEMP`。）
