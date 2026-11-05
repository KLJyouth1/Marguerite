# 长驻进程健康面审计（只读）

- 日期：2026-11-04（Asia/Shanghai）
- 代码口径：当前工作树，`marguerite-core` 版本为 0.2.20（`core/Cargo.toml:1-4`）；工作树有大量未提交改动，本报告只描述本次读取到的内容。
- 范围：内存泄漏面、18790/侧车端口与自愈、panic 隔离与恢复。只读检索、读文件、`git status` 和既有日志；**未修改源码，未启动服务，未跑构建、测试或长跑压测**。
- 证据分级：「代码」=本次读到实现；「测试代码」=仓库有对应测试，但本次未运行；「既有执行证据」=读取到此前真实执行日志。三者不互相冒充。
- 严重度：P0=单个故障即可使核心服务或会话长期不可用；P1=明确增长/恢复缺口，需人工介入或造成显著降级；P2=局部缺口、验证缺口或低风险改进。

## 1. 一句话结论

**内存泄漏面：半；端口占用与自愈：半；panic 自恢复：半。** 多块缓存已有上限/清理，健康网关附着、Python 侧车监督、后台蜂群监工和断点续跑也真实存在，但仍有按会话无界增长的 Map、僵死/外部 18790 占用无自愈，以及普通聊天回合与 GUI 网关缺少 panic 收尾闭环；**P0 共 2 条**（GUI 网关无监督、普通聊天回合 panic 无收口）。

## 2. 内存泄漏面

| 问题 | 证据（文件:行号） | 影响 | 严重度 | 最小改法 |
|---|---|---|---|---|
| `session_workspaces` 随会话键无限驻留，删除会话也不清理 | `core/src/gateway/chat.rs:2399-2403` 为进程级 `HashMap`；`chat.rs:2424-2429` 只插入/覆盖；`core/src/gateway/sessions.rs:759-763` 删除只停任务、清台账和 DB。仅有去重测试 `chat.rs:4810-4847`，无容量测试 | 每个曾绑定工作区的会话永久保留 key 与路径字符串；长期创建/删除会话持续增长 | P1 | 改为有上限 LRU（建议 1024）并在删除/清空会话时移除；未命中可沿用现有台账/DB 回退（`chat.rs:2483-2495`） |
| `prompt_experiment` 按会话无限保留状态；即使 flag 关闭，provider 用量也会建条目 | `core/src/gateway/prompt_experiment.rs:279-293` 为进程级 `HashMap`；`prompt_experiment.rs:320-321`、`366-367` 自动建条目；`448` 保存上一份完整 assembly；`586-592` 每回合写用量且无删除；生产调用位于 `core/src/gateway/chat.rs:3271-3287`。flag 默认关闭见 `65-70`，但 `note_turn_usage` 不检查 flag | 会话数无界增长；开启实验时还额外保留最近 prompt assembly。每会话 deque 虽有 20 条上限，**会话数本身无上限** | P1 | 同一套按最近使用淘汰的会话状态上限；删除会话时清理；flag 关闭且无记录可报告时不新建状态 |
| 工具入参缓存依赖收到结果才删除，缺结果/panic/删会话会留下全文 | `core/src/gateway/chat.rs:2719-2737` 每次调用最多写两个 key 并复制 input；仅 `chat.rs:2748-2755` 在结果落盘时移除；未见按 turn/session 的清理 | 工具结果丢失时，参数全文及其副本永久驻留；与 panic 缺口叠加 | P1 | 以 turn 为所有者，回合结束/中止/删除统一清理；加全局条数/字节上限和 TTL |
| `chat.history` 缓存有 8 会话 LRU、每会话 3000 条，但没有字节上限，且读写都 JSON 深拷贝 | `webui/src/composables/chat/chatHistoryCache.ts:15-17` 仅数量上限；`19-20` 深拷贝；`48-61` 仅按消息数拒绝/淘汰。消息附件可含 base64/data URL：`webui/src/types/chat.ts:19-34`、`451-464` | 不随会话数无限增长，但 8×3000 条及大附件可占很高堆；切换时还有临时双份拷贝。现有缓存测试 `useChatHistory.cache.test.ts:62-183` 未覆盖容量/字节 | P1 | 增加每会话与全局序列化字节预算；附件改存引用/下载 URL，不把 base64 放进历史快照；避免每次读取完整深拷贝 |
| 图片预览只限制 full-size URL 数量为 8，单个 Blob 默认无字节上限 | `webui/src/composables/chat/useArtifactPreview.ts:37-39` 未传 `maxBytes` 时为 Infinity；`45-46`、`72-92` 仅并发和数量限制；`webui/src/components/chat/ArtifactImageLightbox.vue:214-225` 未传 `maxBytes` | 单张超大图仍可造成明显瞬时内存；不属于随会话数无限追加 | P2 | 给图片/缩略图调用点补明确 `maxBytes` 与总字节预算，超限走下载而非预览 |
| 路由滚动位置 Map 只增不减 | `webui/src/router/scrollMemory.ts:9-20` 按 `fullPath` 写入；文件内无淘汰，检索到的调用只在路由离开记录 | 大量不同查询参数/会话路由会留下小对象；单体小但属于长期增长 | P2 | 限制最近 200 个路由，超出 LRU 淘汰 |
| **良性反例：虚拟行高缓存并非只增不减** | `webui/src/composables/useDynamicWindow.ts:44` 为 Map；`165-180` 删除不在当前 keys 的测量和元素；`219-225` scope 销毁时断观察并清元素。测试 `useDynamicWindow.test.ts:95-120` 覆盖旧 key 高度不复活 | 当前消息集合变化会清理，未发现跨会话累积 | P2（观察） | 无需改实现；保留反复切换后的 Map/observer 计数断言 |
| **良性反例：RPC 订阅有幂等订阅与退订，未见随切换累积** | `webui/src/composables/chat/useChatRpcSubscriptions.ts:72-75` 订阅前先退旧；`118-121` 清空；`webui/src/lib/rpc.ts:472-475` 每个 handler 返回删除函数；会话列表 `useSessionListSubscription.ts:91-150` 同样防重并清理。测试 `useSessionListSubscription.test.ts:110-151` 覆盖 cleanup | 常驻全局订阅是有意设计，不代表累积；本次未见真机 100 次切换证据 | P2（观察） | 保留现状；补真机监听器计数回归即可 |
| **良性反例：工具结果 spool 是磁盘有界淘汰，不是无限内存/磁盘追加** | `core/src/context/spool.rs:25-30` 单文件 4MiB、256 文件、总 64MiB；`148-171` 按 mtime 淘汰；测试 `219-231`、`263-286` | 有界；但淘汰依赖写入触发，停止写入后不会主动再清理 | P2（观察） | 无需为内存修改；如需严格回收可补启动时一次 `evict_in` |

补充事实：会话列表每次请求 `limit:200`（`webui/src/composables/useSessions.ts:938-949`），缺失行连续两次成功刷新才移除（`905-928`），不是无限历史快照；附件草稿有 10 个/60MiB 上限（`useChatAttachments.ts:6-18`、`349-368`）。能量预算会话表另有 64 上限（`core/src/agent/energy_budget.rs:86-89`、`807-824`）。这些不能抵消上面列出的无界 Map。

## 3. 端口占用与自愈

实际绑定面：统一网关默认 18790（`core/src/gateway/mod.rs:113-114`），由 `tokio::net::TcpListener::bind(("127.0.0.1", port))` 绑定（`core/src/gateway/server.rs:404-414`）。Python 侧车不是固定 18791/18792，而是 `127.0.0.1:0` 选临时空闲端口（`core/src/pyengine/sidecar.rs:168-186`、`358-362`），注释中的 18792 只是示例（`sidecar.rs:1156-1159`）。

| 问题 | 证据（文件:行号） | 影响 | 严重度 | 最小改法 |
|---|---|---|---|---|
| 外部进程或失健康的残留进程占住 18790 时，桌面端直接退出；**此分支无自愈** | `gui/src-tauri/src/lib.rs:4658-4676` 探测失败归为 Foreign；`4913-4929` Foreign 调 `alert_fatal`；`4486-4492` 弹窗后 `process::exit(1)`。僵死但仍在监听的进程若不能返回健康体，也走 Foreign | 常开残留可让新实例始终无法启动；只能手动查 PID/结束进程 | P1 | 仅对启动竞态做 3 次有界退避；健康归属不明时保持窗口并给重试/诊断，不直接杀进程。只有在 PID、可执行文件身份和实例所有权都核实后才允许回收残留 |
| 探测为 Free 后真正 bind 被抢的竞态也直接退出，不重试 | `gui/src-tauri/src/lib.rs:4660-4662` 先 bind 探测并立即释放；`5130-5143` 实际 `gateway::run` 返回错误后 `alert_fatal` | TOCTOU 小窗口仍需用户手动重启 | P1 | 将 bind/启动放进同一条最多 3 次的监督循环，退避 250/500/1000ms；不得在固定 URL 下静默换端口 |
| CLI 网关 bind 失败直接向上返回，**无换端口、无重试、无附着** | `core/src/cli/program.rs:1625-1626` 选择端口；`1649-1655` `gateway::run(...).await?`；实际 `?` 位于 `core/src/gateway/server.rs:404` | 服务式常驻时一次冲突即终止 | P2 | 增加显式 `--attach`/有界启动重试；保留 `--port` 作为显式人工改口，不默认漂移 |
| `orphan_locks` 启动时没有自动清理；默认只诊断，清理需双显式确认 | `core/src/doctor/orphan_locks.rs:368-374` 生产入口只读；`400-428` 清理要求总开关+逐项路径；`445-467` 活锁/不确定/未确认均拒绝 | 安全边界正确，但不能算“残留锁自愈”；需用户走 doctor/确认清理 | P2 | 启动仅自动清理“我方+PID 确认死亡+白名单路径”的孤儿记录；cargo/git/活锁继续只报不清 |
| **已有半自愈：健康既有网关可附着复用，但只有分类单测，未见端到端附着证明** | `gui/src-tauri/src/lib.rs:4930-4949` 选择附着；`4977-4985` 跳过内嵌启动；健康体含版本于 `core/src/gateway/server.rs:421-431`。分类测试在 `gui/src-tauri/src/lib.rs:5704-5750` | 健康残留 core 不再阻塞桌面启动；版本不同仅提示仍复用。未证明完整启动链 | P2（验证） | 补真实子进程：旧 PID 不变、第二个 bind 次数为 0、控制台 200 的端到端测试 |
| **已有延迟恢复，但不是进程/端口 supervisor** | `gui/src-tauri/src/lib.rs:4711-4753` 20s 后再探 90s 并自动导航；`5177-5179` 首轮 20s | 只处理“网关迟到”，不能重启死网关或解决 Foreign | P2（观察） | 保留；与真正的网关健康监督分开命名，避免把导航恢复当成进程恢复 |
| **侧车有监督代码，但“重启后健康”缺直接测试证据** | `core/src/pyengine/sidecar.rs:1313-1492` 2s 判活、退避重启、崩溃熔断；附着侧车死亡后接管见 `1343-1369`；重启只 kill 自有 Child 见 `1474-1480`。真实 kill 测试 `2781-2880` 只断言退出证据，不断言新侧车 ready | 代码可覆盖侧车崩溃；实际 respawn/健康接管本次不可判定 | P2（验证） | 用可注入假侧车做死亡→respawn→ready 测试，并断言外部进程不被杀 |

未发现桌面端自动“杀别的实例”的行为：外部占用只给出手动 `taskkill` 指引（`gui/src-tauri/src/lib.rs:4922-4925`）；监督循环实际 kill 的是自己持有的 Child（`core/src/pyengine/sidecar.rs:1474-1478`）。这条结论仅限本次读取的启动/监督链。

## 4. panic 自恢复

0.2.19 的 exit 101 是 updater 配置缺 `pubkey` 的启动 panic（`CHANGELOG.md:279-291`），当前配置已含 `pubkey`（`gui/src-tauri/tauri.conf.json:72-81`）。这是配置修复证据，**不是通用 panic 自恢复，也不是本次重新跑安装包得到的证据**。

| 问题 | 证据（文件:行号） | 影响 | 严重度 | 最小改法 |
|---|---|---|---|---|
| GUI 内嵌网关没有 supervisor；网关线程 panic 时 `Err` 分支不会执行 | `gui/src-tauri/src/lib.rs:4977-4998`  detached `std::thread::spawn`；`5130-5144` 只处理 `gateway::run` 返回 `Err`。GUI 未检索到 panic hook/JoinHandle 监工；延迟恢复只探测导航（`4711-4753`） | 按默认 unwind 语义，网关所在线程死亡，GUI 进程可活着但 18790 服务消失，无自动重启；若 panic 在 Tauri 主线程则进程退出，同样无 supervisor | **P0** | 用受监督网关任务持有 JoinHandle，区分 Err/panic/退出；退避重启并做崩溃熔断，健康后重导航。不要只靠 panic hook |
| 普通聊天回合 panic 没有 JoinError 收口，会留下假 running、无终态事件和未收口 checkpoint | `core/src/gateway/chat.rs:798-835` spawn 回合；`836-1007` 成功/普通错误才发终态；`1010-1018` 清理在 await 之后，panic 会跳过。`1215-1221` `is_session_running` 只查 key 存在；`737-743` 前置 busy 检查直接拒绝；`1173-1185` 虽有 finished 替换逻辑，但到不了该替换路径 | 单回合 panic 不必然杀进程，但用户收不到 Error/Done，会话可长期显示运行并拒绝后续发送；需 abort/重启 | **P0** | 外层监督 `JoinHandle`，所有退出统一 `finally`：移除任务、发结构化 Error+sessions.changed、收口 attempt/checkpoint；允许 `chat.retry` 从 running 断点恢复 |
| 慢 RPC dispatch panic 没有错误帧，JoinHandle 被丢弃 | `core/src/gateway/server.rs:766-795` 任务只处理 `dispatch` 的 Ok/Err，生产直接 `slow_runtime().spawn(task)`；`774-782` 没有 panic 分支。InflightGuard 只负责计数（`774-776`） | 进程通常不死，但该 RPC 无响应，只能等客户端超时；长期表现像卡住 | P1 | 持有并观察 JoinHandle；panic 时向同 id 回 `INTERNAL_ERROR/PANIC_ISOLATED`，复用 inflight guard |
| 子代理成员 panic 不标 Failed、也不发 completion；等待方只能靠外层总超时 | `core/src/agent/subagent.rs:719-859` spawn 内正常/超时/取消才更新状态并发送；`879-903` `wait_all` 等所有终态；`910-931` `wait_for` 同样等终态。团队总超时位于 `core/src/gateway/team.rs:613-627` | 单成员 panic 可使整组等待到团队总超时，而非单成员快速失败；其他入口无统一逐成员监工 | P1 | 每个成员 spawn 返回受监督 JoinHandle；panic/abort 统一写 `Failed`、发 completion 和成员终态事件，wait_all/wait_for 再加硬超时 |
| 并行工具 panic 已转为 `JOIN_ERROR`，但缺真实 panic 注入证明 | `core/src/agent/tool_cycle.rs:765-795` `handle.await` 的 JoinError 转工具错误 | 代码语义是单工具失败而非进程退出；本次未找到对应 panic 测试 | P2（验证） | 注册一个会 panic 的测试工具，断言 `JOIN_ERROR`、后续工具可跑、进程健康 |
| 后台蜂群已有 JoinHandle 监工，但只有名册/问卷测试，未见 panic 监工测试 | `core/src/gateway/team.rs:756-855` 执行体；`856-888` 监工捕获异常、发 `run_failed` 并 fail 台账；现有测试 `1019-1175` 不覆盖该路径 | 这是已实现的局部恢复，不能外推到普通回合/子代理 | P2（验证） | 注入后台 panic，断言 run_failed、台账 failed、心跳停止、下轮可启动 |
| 断点能覆盖“进程死亡后恢复”，但不等于 panic 自动恢复；工具半写只保证不盲重放，不能保证文件完整 | `core/src/agent/turn_checkpoint.rs:187-229` running/Resumed；`338-397` claim；启动仅警告不自动重放见 `core/src/gateway/server.rs:367-377`。强杀恢复测试 `core/tests/process_turn_resume.rs:199-340`；工具中断测试 `core/src/agent/stream_loop.rs:2290-2440` 使用 abort，不是 panic。账本重启 Started→Unknown 测试 `core/src/tools/reliability.rs:3577-3631` | 用户消息已先落盘（`core/src/gateway/chat.rs:639-668`），running 断点可在人工 `chat.retry` 后续跑；在飞写被标 Unknown 防重复副作用，但半成品文件需外部核验，不能自动修复 | P1 | 保留 fail-closed；增加 panic 注入与人工恢复入口，UI 明确“结局未知/需核验”，不要把 running 自动标成功 |

已有执行证据（本次只读、未复跑）：`E:\agent-work\network-resume\process-resume-final-2.log:25-34` 记录强杀后 checkpoint 仍 running、第二进程 `chat.retry` 成功、1 passed。它证明的是**进程强杀后的断点恢复**，不是 panic 注入，也不是自动重启。

## 5. 怎么测（方案与数值判据，未执行）

### 5.1 内存：短程注入替代数月长跑

1. **Rust 后端矩阵**：隔离 `MARGUERITE_CONFIG_DIR/DATA_DIR`，用本地 mock provider；每批创建 2000 个会话，各 1 回合、4 个工具调用并绑定 workspace，随后删除全部会话，跑 5 批。另保留 100 个会话开启 prompt experiment，验证 previous assembly 淘汰。
2. **WebUI 矩阵**：准备 32 个会话，每会话 500 条 1KiB 消息和 2 个 256KiB base64 附件；顺序切换全部会话为 1 轮，共 20 轮。每轮结束回到空会话并主动 GC；另顺序打开 32 张 8MiB 图片。
3. **采集**：Windows PrivateBytes/RSS、CDP `Performance.getMetrics` 的 JSHeapUsedSize（或 `performance.measureUserAgentSpecificMemory`）、测试专用 Map 计数、RPC listener 数、ResizeObserver 数、spool 文件数/字节。没有堆/计数数据时结果写“不可判定”，不能仅凭 RSS 判通过。
4. **判据**：先跑 2 轮预热，以第 2 轮 GC 后为基线；第 5 轮 GC 后 JS heap 增量 **≤16MiB**，删除并空闲 30s 后进程 RSS 增量 **≤64MiB**，且第 3/4/5 轮不得连续单调增长。删除后 per-session Map 计数应回 **0**（若选择 LRU 保留策略则不得超过 1024），RPC listener/observer 回基线，history 缓存 **≤8 会话且符合新增字节预算**，spool **≤256 文件且 ≤64MiB**。RSS 只作辅助，分配器保留内存不能单独判泄漏。

### 5.2 端口：临时端口 + 子进程，不占真实 18790

1. 把端口作为测试参数注入，使用 `127.0.0.1:0` 分配测试口和隔离 home；分别放置：健康 Rust 网关、返回非 Rust 健康体的外部服务、只监听不响应的 socket、关闭后留下 TIME_WAIT 的 socket。
2. **健康附着**：新实例 **≤2s** 就绪，原 PID 不变，第二次 bind 次数 **0**，`/control/` 为 200。
3. **外部/僵死占用**：外部进程全程存活、kill 调用 **0**；当前行为应记录 exit 1。修复后的判据为最多 **3 次**探测、总退避 **≤1.75s**，随后可附着、可重试或给出明确错误，绝不能静默换口或杀活进程。
4. **TIME_WAIT**：启动/关闭 10 次，**10/10** 能重新绑定，单次启动 **≤1s**；不把 TIME_WAIT 当成存活实例。
5. **侧车**：使用 10ms 退避和 2s 测试健康超时，杀掉子进程后 **≤5s** 新 sidecar ready 且只有 1 个替代进程；连续 5 次崩溃进入熔断，不再无限重启。
6. **锁**：植入我方死 PID 锁、活 PID 锁、无 PID 锁和 git/cargo 锁。仅第一类可自动清理；其余 3 类必须仍在且零删除调用。

### 5.3 panic：逐点注入，每个点都要终态

1. 在测试构建增加一次性 `panic!("health-probe")` 注入点：GUI 网关启动/服务循环、慢 dispatch、聊天 `run_turn`、子代理执行体、并行工具、后台蜂群。用独立子进程和隔离配置运行，不在开发者 GUI 内注入。
2. **判据**：每点重复 20 次；**20/20** 在 **2s** 内出现对应终态，**0** 次无响应等待到客户端默认超时，**0** 次整个 GUI 意外退出（主线程启动 panic 的单独用例除外）。网关监督应在 **5s** 内恢复健康且仅一个 listener。
3. **聊天**：panic 后 **1s** 内 Error+sessions.changed、tasks 无该 session、checkpoint 可查询；`chat.retry` 成功且用户消息不重复。子代理应在 **1s** 内成员 Failed+completion，不再等团队总超时。
4. **工具半写**：在真实写工具开始后 panic/强杀；恢复时 pending=1、账本 Started→Unknown、同幂等键实际重放次数 **0**、UI 显示需外部核验。不得断言半成品文件已修复；人工核验/resolve 后才允许新写。
5. **反例**：同时保留普通 Err 与正常返回，确认监督不会把可预期业务错误误标成 panic，也不会重复发 Done/Error。

## 6. 不确定项（不可判定）

- 数月真实运行的 RSS/堆斜率、WebView2 实际 GC 后保留量：**不可判定**；本次没有长跑或注入压测，仓库既有证据中也未找到对应长期数据。
- 当前安装包是否被额外 `RUSTFLAGS`/构建配置改成 `panic=abort`：**不可判定**；仓库 Cargo 配置未见显式设置，上文线程级分析按默认 unwind 语义。
- Python 侧车真实 respawn 后能否通过完整 WS 能力握手：**不可判定**；Rust 有监督代码，现有真实 kill 测试只证明退出证据落盘。
- 0.2.19 修复后的安装包本次是否仍能启动：**不可判定**；本次只确认配置与历史记录，未重跑安装包。
- 具体工具在 panic 时已经写入多少字节：**不可判定且因工具而异**；现有账本保证不盲目重放，不保证外部产物完整。

## 优先建议

若只能修一件，先修 **普通聊天回合的 JoinHandle/统一收尾**：它是主交互路径，单个 panic 就会让会话无终态并长期假 running；同一处收尾可同时恢复后续发送、checkpoint/retry 和可观测性，改动面比重写网关 supervisor 小。
