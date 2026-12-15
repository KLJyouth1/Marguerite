# core-state 审计报告（core/src 状态与长跑子系统）

> 范围文件：`audit/full-scan-2026-12-05/scopes/core-state.txt`（233 个文件）
> 审计对象：core/src 下的持久化 / 记忆 / 缓存 / 知识库 / 可观测性 / 事件 / 团队协作 / 调度 / 目标 / 工作台 / pyengine 桥 / mcp / 插件 / 技能 / assistant / genui / miniapp / bot / games / domain / platform / research / harness_evo / tests / tui / cli / usage。
> 只读审计：未修改任何仓库代码/配置/文档；未运行 cargo/npm/pytest/verify.sh；未执行任何 git 写操作；本文件是本次唯一写入。

## 1. 范围与方法

- scope 文件数 **233**；代码行 **141,008**（逐文件 `Get-Content` 行数，含空行；早期 `Measure-Object -Line` 会漏算空行故不采用）。
- 审计深度：**deep 13 / medium 50 / scan-only 170 / 未读 0**（逐文件分档见附录 A）。
- 目录归属：30 个顶层模块目录，覆盖 scope 内 233 个文件；磁盘上同目录仅多出 1 个残留临时目录文件（见 CORE-ST-24）。
- 使用手法：
  1. **批量机器扫描**：对 30 个目录跑 `rg -c` 统计 `unwrap()/expect()/panic!/unreachable!/todo!/unimplemented!/TODO|FIXME|stub|placeholder`、`spawn`、`sleep`、`Mutex/RwLock`、`unsafe`；
  2. **生产/测试切分**：按「文件内首个顶层 `#[cfg(test)]` 之前的行」重算 panic 类调用，避免把测试代码算成生产风险（这一步把最初的 2320 处 unwrap 归约到 **34 个文件 / 244 处**，其中 159 处位于测试专用文件）；
  3. **模块外部引用普查**：对 30 个模块统计 `crate::<module>` 在模块目录之外的引用数与文件数，定位「有模块无入口」；
  4. **精读**：逐行读 persistence/mod、migrations、activity_store、audit_store/mod、observability/rotation、goal/runner_guard、schedule/runner、persistence/session（schema 与热点查询）、usage（schema 与 record 路径）、memory/curve（闸门实现）、memory/migrate（M2 导入）、memory/schema；
  5. **只读取证**：`git status --porcelain`/`git diff --numstat`/`git show HEAD:core/src/lib.rs`（未改动工作区）。
- 已如实区分：附录 A 中标 `scan-only` 的文件**只做过机器扫描/目录级判断**，不等于逐行审计。

## 2. 结论摘要（按严重度）

1. **P0（唯一一条）**：独立 bin `marguerite-tui`（`tui/src/main.rs`）**从不执行 upgrade 预检**，而 `persistence::write_json_atomic` 的写闸门在「未验证」态下恒判只读 —— 该进程内 **33 个生产 JSON 落盘调用点（全仓 39 个，含 6 处测试）全部失败**，且绝大多数调用方 `let _ =` 吞错，表现为「一切正常、重启回到原点」。证据链完整，需一次运行期实测确认（方法见表内）。
2. **P1**：记忆生命周期（遗忘曲线 sweep + 容量闸门）实现完整、单测齐全，但**零生产调用点** → `memory.db` 主表与 append-only 的 `memory_ledger` 无界增长；`enforce_capacity` 只出现在测试里。
3. **P1**：`core/src/harness_evo/`（1442 行）**没有 `mod` 声明，从不参与编译与测试**；两份架构文档仍把它列为「真实路径」。这是本次最大的「被埋没能力」。
4. **P1**：`genui`（1357 行，lib.rs 明写「入渲染前必须过 `genui::validate`」）**只被 `cfg(test)` 的 e2e 用例引用**，生产渲染路径未接线 —— 文档宣称的防注入闸门不存在。
5. **P1**：`sessions.db` 的 `session_messages` 表**没有可用的 session_id 索引**（唯一的复合索引是 `client_message_id IS NOT NULL` 的**部分索引**，只按 session_id 过滤的查询用不上它），而消息永久保留无 retention → 会话打开/搜索会随库增长线性退化。
6. **P1**：`write_json_atomic` 用「写 .tmp → rename」但**从不 fsync**，掉电/强杀可留下 0 字节或半截目标文件；模块文档承诺的「崩溃后不会半截」只对进程崩溃成立，对掉电不成立。
7. **P2 群**：`usage.db` 的 `usage_events` **零索引**且每轮 LLM 调用触发两次全表扫描；`schedule.db` 每 tick `SELECT * FROM reminders`（含已 fired）且无 retention；`audit.db` append-only + 禁 DELETE，**永久不可裁剪**且无归档；约 30 个 SQLite 打开点绕过仓库自定的写盘三件套（含 `goal.db` 无 busy_timeout、`tiered_store` 仅 25ms）。
8. **P2**：团队回合超时后**回退到普通 dispatch 重跑同一请求**（orchestration/mod.rs:1904-1915 的 `return None` 语义），已写过文件的节点可能被重复执行。
9. **P2**：协作（`collab` CRDT/presence/conflict）、插件钩子运行时、`HitCache`、`persistence::task_queue`、`mcp::server` 均为「实现存在但无生产入口」；其中 `mcp::server` 自述仅测试，属诚实标注，其余多数没有等价说明。
10. **正向**：事件总线/侧车监管/迁移执行器/审计链/调度幂等（CAS + delivery_key）设计质量高于仓库平均水平；生产代码 panic 面很小（34 文件 244 处，其中 159 处在测试文件），无 `todo!/unimplemented!`，全仓 TODO/FIXME 仅 2 处且都在测试串里。

## 3. 发现清单

| ID | 严重度 | 类别 | 位置 | 证据 | 对长期运行的影响 | 建议修复 |
|---|---|---|---|---|---|---|
| CORE-ST-01 | **P0** | 持久化写闸门/入口缺失 | `tui/src/main.rs:15-37`；`core/src/persistence/upgrade_guard.rs:26,296-324,326-338,2804-2826`；`core/src/persistence/mod.rs:110-113` | `marguerite-tui` 的 `main` 只做 `Config::load()` + `WorkbenchApp::from_config`（tui/src/main.rs:30-36），全仓 `preflight` 只被 `core/src/main.rs:87-105` 与 `gui/src-tauri/src/lib.rs:6162` 调用；`PROCESS_MODE` 初值 `UNVERIFIED`(2)，`mode()` 把一切非 `READY` 判为 `ReadOnly`（:318-324），`write_permit()` 随之返回 Err（:326-338），`write_json_atomic` 第一行就取这个许可（persistence/mod.rs:112-113）。测试态另有 `TEST_MODE` 默认 `READY`（:28-30），所以单测**永远看不到**该失败 | 该进程内 memory/agents/context ledger/cache/elevation/plan/trash 等 **33 个生产调用点**（全仓 39 含 6 处测试）JSON 落盘全部失败（agent/store.rs:126、context/session.rs:612、model/access.rs:436、model/registry.rs:745、guard/elevated.rs:202、plan/mod.rs:406 等），多数调用方 `let _ =`；用户看到的是「对话正常、重启后记忆与配置全回到旧值」，且无任何 UI 信号 | ① 把预检抽成 `upgrade_guard::ensure_ready()` 并在 **所有 bin 入口**（tui/src/main.rs、serve/acp、任何 future bin）调用；② `write_permit` 失败必须 warn 一次（限流）而不是静默；③ 加一条门禁用例：`rg -L 'startup_preflight|ensure_ready' ` 覆盖所有 bin main。**运行期验证方法**：`RUST_LOG=marguerite_core=warn cargo run -p marguerite-tui`，发一句话后看是否出现「会话台账落盘失败 … UPGRADE_GUARD_READ_ONLY」，并检查 `~/.marguerite/context/` 是否仍为空 |。**边界说明**：闸门是进程级的，故「这 33 处在 TUI 进程内一旦被调用必失败」成立；但 TUI 实际触达哪几条取决于运行路径（`workbench/pet.rs:132`、`agent/store.rs:126`、`guard/elevated.rs:202`、`model/registry.rs:745` 均在其能力面内），需按行尾方法实测确认
| CORE-ST-02 | P1 | 记忆生命周期未接线（无界增长） | `core/src/memory/curve.rs:281,328,397`；`core/src/memory/schema.rs:177-196` | `curve::candidates`/`sweep`/`enforce_capacity` 的外部引用**只有两处测试**（curve.rs:680、memstore.rs:2249）；`rg -n 'sweep|enforce_capacity' core/src` 无生产调用者；`memory_ledger` 由 trigger 禁 UPDATE/DELETE（schema.rs:187-196），每次 add/forget 追加一行 | 设计册 C1–C7（遗忘曲线 / 容量闸门 / tombstone）已实现且可单测通过，但**永不运行**：`memory` 表只增不减，`memory_ledger` 永久增长；`set_capacity`（memstore.rs:973）写进去的 `capacity` 是个没人读的数字，面板/健康检查会显示「有容量策略」而实际无上限 | 在 sleep-time/空闲 tick（如 schedule runner 或 gateway 的定时任务）挂一次 `sweep(limit)` + `enforce_capacity(capacity)`，并把结果落 `lifecycle.*` 台账；同时给 `memory_ledger` 设计归档（导出后重建表，保留链式摘要） |
| CORE-ST-03 | P1 | 被埋没的能力（未编译） | `core/src/harness_evo/mod.rs`（1084 行）、`core/src/harness_evo/tests.rs`（358 行） | `rg -n 'mod harness_evo' core/src` **零命中**；`core/src/lib.rs` 模块表（1-136 行）与 `git show HEAD:core/src/lib.rs` 均无该模块；两文件却被 `git ls-tree` 跟踪。文档仍称其为真实路径：`docs/agents/02-build-and-test.md:45`、`docs/architecture/2026-11-08-eleven-layer-architecture.md:111,288` | 「Harness² 演化闭环」（确定性提案/隔离探针/判优/预算/回滚）1442 行代码从未进入任何构建，clippy/测试/门禁都覆盖不到；文档读者会以为能力存在。且该目录已在上游审计中被记为 `dead_code`（`docs/audit/2026-11-03-clippy-53.md:71-77`），说明「曾有声明后又丢失」或「从未声明」 | 二选一：① 加 `pub mod harness_evo;` 恢复编译并补入口/RPC；② 移到 `docs/legacy/` 并在两份文档里改为「未落地」。无论哪条，先修文档漂移 |
| CORE-ST-04 | P1 | 文档宣称 vs 未接线 | `core/src/lib.rs:48-50,128-131`；`core/src/genui/*`（1357 行） | lib.rs 写「渲染层只消费类型化 widget，且入渲染前必须过 `genui::validate`」；`rg -n 'genui' core/src --glob '!core/src/genui/**'` 的生产命中仅为注释，唯一实际引用是 `core/src/tests/dsh_e2e.rs:66-67`（`#[cfg(test)]`） | 生成式 UI 的 XSS/注入闸门只存在于测试里；任何「widget/卡片」渲染路径（TUI/webui 由前端自渲染）都没有走该闸门，lib.rs 的安全宣称不成立 | 在真实渲染边界（TUI 卡片渲染 / 网关下发 widget 前）调用 `genui::validate`，或用门禁脚本禁止「宣称 + 零生产引用」的组合 |
| CORE-ST-05 | P1 | 数据库索引缺失（热点路径） | `core/src/persistence/session.rs:222-234`（建表）、`386-389`（唯一索引）、`1264,1286,916,979`（按 session_id 查询） | `session_messages` 只有 `id INTEGER PRIMARY KEY`；额外索引是 `CREATE UNIQUE INDEX idx_session_messages_client_id ON session_messages(session_id, client_message_id) WHERE client_message_id IS NOT NULL`（部分索引）。按 `WHERE session_id = ?` 过滤的查询不蕴含该 WHERE 条件，SQLite **不能**使用部分索引 → 全表扫描。而 `session_messages` 无任何 retention（`rg 'retention|prune'` 在 session.rs 只命中注释） | 长跑一年后 `sessions.db` 只增不减：每次打开会话（`get_messages`）、搜索、`message_count` 子查询都全表扫描整库历史 —— 从「毫秒」退化到「秒级」，且随历史线性变差 | 加 `CREATE INDEX IF NOT EXISTS idx_session_messages_session ON session_messages(session_id, id)`；同时定 `retention`（如归档会话的正文转冷存） |
| CORE-ST-06 | P1 | 崩溃/掉电一致性（承诺过强） | `core/src/persistence/mod.rs:96-157`（尤其 138-149） | 实现是 `std::fs::write(&tmp, raw)` → `std::fs::rename(tmp, path)`，中间**没有 `File::sync_all()`**，也没有对父目录 fsync。模块头（:98-107）宣称「进程在写入中途被杀会留半截文件，rename 是原子的，所以不会」—— 该结论只覆盖 **进程崩溃**（页缓存仍在），不覆盖 **掉电/硬复位**（rename 可能先落元数据） | 掉电时可能出现「目标文件存在但 0 字节/半截」，而全套读者在解析失败时按「空」兜底（文档 :101-102 自述）→ 整份 agents.json / 记忆库 / 上下文台账静默清零，且「内置数据会重新 seed，看起来只是重置了」 | 在 `write` 成功后加 `f.sync_all()?;`（tmp 句柄），rename 后按需 fsync 父目录；把「掉电安全」与「进程崩溃安全」在文档里分开写清 |
| CORE-ST-07 | P2 | 无界增长 + 每轮全表扫描 | `core/src/usage/mod.rs:84-99`（schema，无任何 CREATE INDEX）、`743-764`（每轮 record 后 check_fire_budget）、`807-814`（session_cost_locked） | `rg -n 'CREATE INDEX' core/src/usage/` **零命中**；`record_attributed_with_latency`（:188-227）每写一条就调 `check_fire_budget`，后者 `SELECT ... FROM budget_meta WHERE session=?`（有 PK，OK）后调 `session_cost_locked` → `SELECT ... FROM usage_events WHERE session=? GROUP BY model` **全表扫描**；`status/daily/query` 同样按 session/created_ms 过滤 | 每轮 LLM 调用固定做 1–2 次 `usage_events` 全表扫描；台账只增不减（无 retention/VACUUM），10 万行后每轮多出几十毫秒并持续变差，热路径上的「越用越慢」 | `CREATE INDEX idx_usage_session ON usage_events(session, created_ms)` + `idx_usage_created ON usage_events(created_ms)`；`check_fire_budget` 改为按 session 预聚合列或缓存；加按月滚动/归档 |
| CORE-ST-08 | P2 | 调度扫描成本 + 无界表 | `core/src/schedule/mod.rs:140-160`（建表，无 retention）、`325-339`（all() 全表）、`417-422`（claim_due_at 先 all()）；`core/src/schedule/runner.rs:213-221,246-247` | 每 tick 都执行 `SELECT ... FROM reminders ORDER BY next_fire_ms`（含 `fired=1` 的历史行）；`next_wake_at` 又调一次 `next_due_at()` → 再全表。`reminders` 的一次性提醒触发后只置 `fired=1` 不删；`schedule_runs` 每次投递一行且无清理（:150-160） | 每天几十个 routine 时一年后 `reminders` 上万行、`schedule_runs` 十万级：每 50ms–30s 一次的 tick 变成持续全表读，磁盘与 CPU 常驻消耗，且随使用严格单调变差 | `all()` 加 `WHERE fired=0`（或分开 `pending_all()`）；一次性提醒投递后归档/删除；`schedule_runs` 加 N 天 retention；`next_due_at` 用 `SELECT MIN(next_fire_ms) WHERE fired=0` 单行查询 |
| CORE-ST-09 | P2 | 绕过仓库自定持久化不变量 | `core/src/persistence/mod.rs:28-47`（不变量条文）vs `core/src/goal/mod.rs:310-330`、`core/src/schedule/mod.rs:113-129`、`core/src/memory/tiered_store.rs:36-40`、`core/src/collab/collab_session.rs:40-45`、`core/src/memory/sensory.rs:35-37`、`core/src/persistence/task_queue.rs:119` | 全仓 42 个文件 `Connection::open(`，仅 9 个调用 `apply_sqlite_write_pragmas`/`tune_connection`（脚本统计）。其中：`goal.db` **连 busy_timeout 都没有**（:310-330 直接 open+建表）；`schedule.db` 只设 busy_timeout（:126）无 WAL；`tiered_store` 只给 **25ms** busy_timeout（:37，仓库标准是 5s）；`collab_session`/`sensory`/未编译的 `harness_evo` 直接 open | 多入口（CLI / TUI / 网关 / 调度）并发写同一库时，默认 `busy_timeout=0` 会立刻 `SQLITE_BUSY`：`GoalRegistry::commit` 会回滚内存并报错（用户看到裸的 "database is locked"），`tiered_store` 25ms 也会频繁失败；同时 DELETE+FULL 写放大（仓库自己在 :31-35 记过「8279 条后全量重写 49.5s」的教训） | 把「新库一律走 `apply_sqlite_write_pragmas`」做成门禁脚本（扫 `Connection::open` 是否同一函数体内出现该调用）；`goal.db` 先补 busy_timeout |
| CORE-ST-10 | P2 | 审计库无 retention 且不可裁剪 | `core/src/audit_store/mod.rs:86-104`（禁 UPDATE/DELETE 触发器）、`122-148`（append）、`162-196`（verify_chain 要求 id 从 1 连续） | 审计库 append-only 由 trigger 强制（:97-104），全仓无任何 prune/rotate/VACUUM/归档路径（`rg 'wal_checkpoint\|VACUUM\|prune' core/src` 只命中 upgrade_guard 的预检）；`io_report.rs:255` 只上报 `audit.db` 的字节数，不给建议/动作 | 长期运营下 `audit.db` 无界增长（每拒绝/每安全动作一行 + `synchronous=FULL`）；且因为 trigger 禁删 + `verify_chain` 要求 id 连续，**运维侧没有任何合法手段回收空间**（连手工 VACUUM 都救不了已删除场景，因为根本删不了） | 明确「审计保留策略」：按年分库（`audit-YYYY.db`）+ 老库只读封存，并在 `verify_chain` 里支持分库边界；至少给 `audit.db` 加 `page_count/freelist` 与增长趋势上报 |
| CORE-ST-11 | P2 | 日志无界（长跑单进程） | `core/src/observability/rotation.rs:57-70,85-116` | 轮转/目录封顶**只在 `open_rotating`（spawn 时刻）** 执行（:64-68）；文件头注释自述「轮转只在 open_rotating 被调用（即 spawn 时刻）发生」（:19-23）。`MAX_LOG_BYTES=10MB`（:32）因此只对「下一次启动」有效 | 一个长时间存活、日志偏多的侧车进程（长会话 + verbose）可以把单个 `sidecar-*.log` 写到任意大小，直到进程重启才触发轮转；崩溃循环场景有保护，长跑场景没有 | 在写日志的句柄上做「每 N 字节检查一次 size 并自行轮转」，或加一个低频（如 60s）的巡检任务调用 `rotate_if_oversized` |
| CORE-ST-12 | P2 | 审计写入并发丢失 | `core/src/gateway/security_seam.rs:239-243`；`core/src/gateway/server.rs:1435-1444`；`core/src/audit_store/mod.rs:122-148` | `append` 用 DEFERRED 事务先读 `MAX(id)`/上一行 hash 再插入（:127-148）；每次 `open_default()` 都是**新连接**（server.rs:1435、plan/mod.rs:600），网关进程内同时存在 `events::product` 的静态 store、`security_seam` 的 store、按需 open 的临时 store。写冲突只 `tracing::error!/warn!`（security_seam.rs:241、server.rs:1440），操作照常放行 | 并发写时后到者可能拿到 `SQLITE_BUSY`/`BUSY_SNAPSHOT`（DEFERRED 读→写升级不重试），该条审计记录**永久缺失**而调用方只当成功；链本身不错（id PK 保证），但「有操作无审计」正是审计最怕的缺口，且只有日志能发现 | `append` 改用 `transaction_with_behavior(Immediate)` 并加重试（3 次退避）；把失败计数暴露到 `system.health`；长期改为单写连接（进程内单例 store） |
| CORE-ST-13 | P2 | 追加写非原子（并发交错） | `core/src/persistence/activity_store.rs:89-108` | `append_file_change` 对同一文件做两次 `write_all`（正文 + `\n`，:99-100），且每条记录含可能的 `before/after` 大体量正文；两个并发工具调用同时追加时，POSIX/Windows 的文件追加语义只在单次 write 内保证原子，正文大于一次写缓冲就会交错 | 交错后两条记录都变成坏行：读取端「坏行跳过」（:141-143）→ 改动历史**静默少条**；评审视图/交付回执依赖这份台账 | 单次 `write_all` 拼好整行（含换行）再写；或每条记录一行独立文件；至少加文件级锁/单写线程 |
| CORE-ST-14 | P2 | 超时后重复执行 | `core/src/orchestration/mod.rs:1902-1915`（经 `team::execute_team` 进入 team 子域） | 团队回合被 `tokio::time::timeout(ctx.turn_timeout_secs, execution)` 包裹（:1904），超时分支 `ctx.cancel.cancel()` 后 `return None`（:1905-1915）—— 调用方把 `None` 解释为「未使用编队」，于是**同一请求按原 dispatch 再跑一遍**（注释自述「将按原 dispatch 执行」） | 180s 超时后重跑：已执行完并**已写文件**的节点会二次写入，token 双倍消耗；若第一次的写入不是幂等的（追加日志、生成文件、发消息），会出现重复产物/重复副作用。协作式取消（cancel）也无法回滚已完成的写 | 超时后不要盲目重跑：区分「零节点完成」（可回退）与「部分节点完成」（回退前先产出回执/清理），或给节点写操作加幂等键（与 schedule 的 delivery_key 同思路） |
| CORE-ST-15 | P2 | 协作能力未接线 | `core/src/collab/`（9 文件 ≈1100 行）；外部引用仅 `core/src/tui/workbench/mod.rs:43,669,683` | `rg -n 'crate::collab' core/src --glob '!core/src/collab/**'` 只命中 TUI（`CollabSession` 字段）与 SSH 的 `gateway::collab`（**另一个**模块）；`gateway/protocol.rs`/`methods.rs` 的 `collab.*` 全是 SSH 方法，没有 CRDT/presence/conflict 的 RPC | `crdt.rs`/`presence.rs`/`conflict.rs`/`workspace.rs`/`auth.rs` 实现的多端协作在 WebUI/网关侧**不可达**：多人实时同看只在 TUI 单进程内有效，跨端协作能力等于不存在 | 要么在网关开 `collab.join/broadcast/replay` 并把 `CollabSession` 提到网关状态，要么把这几个文件标注为实验并移出 `pub mod` |
| CORE-ST-16 | P2 | 无 debounce 的事件风暴 | `core/src/tui/workbench/workspace_watcher.rs:62-88` | notify 回调里 `tx.blocking_send(res)`（:65）进 1024 容量通道，`run` 循环逐事件发布 `Status(workspace.changed)`（:78-95），**没有任何 debounce/合并/节流**；忽略名单只有 4 个目录名（:31-36） | `git checkout`/`cargo build`/`npm i` 触达上万文件时产生上万条事件：总线订阅者 1024 缓冲被打满 → `dropped` 计数上升（bus.rs:118-122）+ TUI 重绘风暴；回调线程被 `blocking_send` 阻塞还可能丢底层事件。长期使用下这是「偶发卡顿/侧栏不刷新」的来源 | 在 watcher 内做 100–300ms 合并（按路径去重）+ 只对「与当前会话相关的路径」发布；把忽略名单扩展为 target/node_modules/.git/dist + 可配置 |
| CORE-ST-17 | P2 | 配置/状态表无 retention | `core/src/goal/mod.rs:310-330,337-360`；`core/src/schedule/mod.rs:140-160`；`core/src/persistence/session.rs:213-251` | `goals` 表 upsert 按 id，创建新目标就多一行，永不删除（无 `DELETE FROM goals`）；`reminders`/`schedule_runs` 同上；`sessions`/`session_messages`/`turn_attempts` 只有用户显式删除才减少 | 都是「小行 × 长期」的无界表；单表不致命，但四张表叠加 + 上面几项的**全表扫描**才构成长期退化。属于「没有 retention 纪律」的系统性缺口 | 统一在 `observability::io_report` 之外增加一份「表行数/保留策略」清单，并对 4 张表各定一条保留规则（如 goal 只留最近 50 条终态） |
| CORE-ST-18 | P2 | 被埋没的能力（未接线） | `core/src/plugins/mod.rs:91-116`、`core/src/plugins/manifest.rs:1054-1082`、`core/src/plugins/patch.rs:320-325` | `rg -n 'register_manifests|build_hook_registry|HookRegistry' core/src --glob '!core/src/plugins/**'` **零命中**；生产侧只用 `PluginManifest::load_dir_reporting` 做面板展示（gateway/plugin_status.rs:141）与 `plugins::di`。`patch` 声明的槽位一律注册 `UnimplementedExecutor`，调用即 Err（patch.rs:320-325,387） | 插件体系的「生命周期钩子 / 能力路由 / 槽位执行」在运行时不存在：插件清单能显示、能被校验，但**不会被执行**；patch 层永远只会报「尚未实现」。对外容易被理解成「支持插件」 | 把 `HookRegistry` 接到真实 hook 点（会话开始/工具前后），或把这条能力从文档与 UI 的「已支持」表述里降级 |
| CORE-ST-19 | P3 | 假实现（stub） | `core/src/skills/loader.rs:967-996` | `load_from_url` 注释写「当前实现仅设置 Remote 标记，不执行实际 HTTP 请求」，函数体确实只拼一个 `Skill{name, description, version:"0.0.0", prompt_template:""}`（:978-993）就返回 Ok；真实下载在 `download_and_register`（:1002-1034）。当前只有测试调用 `load_from_url`（:1649-1657） | 现在无害（未被调用），但任何未来调用方拿到的是「名字对、内容空」的幻影技能，且返回 `Ok` —— 典型的「假成功」接口，容易被后续接线误用 | 直接删掉，或改成 `bail!("请使用 download_and_register")` |
| CORE-ST-20 | P3 | 重复实现 + 死代码 | `core/src/persistence/task_queue.rs:119`（`expect("open task queue db")`）；`core/src/persistence/mod.rs:26`（`pub use`）；vs `core/src/automation/task_queue.rs:103` | `TaskQueue::new(path, handler)`（persistence 版）**全仓零调用**；所有 `TaskQueue::new()` 命中都是 `automation::task_queue` 的无参版本（queue_rpc.rs:7 明确 `use crate::automation::task_queue`）。persistence 版仍被 `pub use` 导出且被编译 | 两套同名同责实现并存（一套在用、一套死），读者/新人极易改错文件；死的那套含生产 `expect`（一旦被接线就是 P0 级 panic） | 删除 `persistence/task_queue.rs` 与 `pub use`，或补 `#[deprecated]` 说明 |
| CORE-ST-21 | P3 | 死代码 | `core/src/cache/hitcache.rs`（260 行） | `rg -n 'HitCache' core/src` 只命中该文件自身与其内部测试；无外部构造点 | 260 行「带 TTL 的命中缓存」不参与任何路径；且它**没有容量上限**（只有 TTL），若未来被接线就会成为一个无界 Map | 删除或明确标注为未接线；若保留，补容量上限 |
| CORE-ST-22 | P3 | 诚实但暴露的测试专用能力 | `core/src/mcp/server.rs:1-7,34-37`；`core/src/mcp/mod.rs:15` | 模块头自述「**仅供测试**，当前无生产入口」；`McpServer::new` 只在本文件 `#[cfg(test)]` 出现；`resources/read` 返回 `-32601 not implemented`（:369），`resources/list` 返回空（:360-363）—— 协议层**自洽**（不宣称有资源） | 无运行风险；风险在「`pub use server::McpServer`（mod.rs:15）让外部以为可作为 MCP server 被接入」。这是全仓**唯一**主动写清「不能宣称」的埋没能力，值得作为其余几项的整改模板 | 把 `pub use` 收进 `#[cfg(test)]`，或在 README/文档里显式写「本仓不是 MCP server」 |
| CORE-ST-23 | P3 | 清理策略边界 | `core/src/observability/rotation.rs:177-194` | `prune_dir_matching_to_budget` 永不删除「mtime 最新」的那一份（:186-188，注释 :126-128 明示）；若该文件自身就超过 budget，循环会删光其他文件后仍然超预算 | 极端情况（单个日志被写到 >200MB 且进程不重启）目录封顶失效——与 CORE-ST-11 同源，修 11 即可缓解 | 与 11 一起修；或对「活跃文件」也允许在超过 budget 时截断（保留尾部） |
| CORE-ST-24 | P3 | 仓库卫生 | `core/src/kb/.project_graph.rs.30984.74a026a4-303f-44f0-8872-bc1b345f3c72.tmpdir/project_graph.rs.tmp` | 该目录在 scope 目录内、不在 scope 清单内（ONDISK=234 vs INSCOPE=233），是编辑器/换行工具留下的**未跟踪临时目录**，内含 `project_graph.rs.tmp` | 不影响运行；但会被 `git status`/`git add -A` 误带进仓库，且说明曾有写文件工具在此目录中断 | 删除该临时目录；`.gitignore` 补 `*.tmpdir/` |
| CORE-ST-25 | P3 | 文档漂移（引用已死代码） | `docs/agents/02-build-and-test.md:45`；`docs/architecture/2026-11-08-eleven-layer-architecture.md:111,288`；`docs/audit/2026-11-04-closeout-prep.md:47-48` | 三处都把 `core/src/harness_evo/` 当作有 `mod` 声明的真实模块（closeout-prep 甚至写 `lib.rs:58:pub mod harness_evo;`，而 lib.rs:58 实际是 `pub mod harness;`） | 与 CORE-ST-03 同源：文档给出「能力存在」的错觉，且 closeout-prep 的「缺 mod 声明数 = 0」结论在**当天就可能已不成立** | 修文档；并把「文档里出现的 `core/src/*` 路径必须有 mod 声明」做成门禁 |
| CORE-ST-26 | P3 | 配置项语义不清（非缺陷，需确认） | `core/src/schedule/runner.rs:284` | `spawn_default` 里 `let (_tx, rx) = watch::channel(false);` 后 `run_loop(..., rx).await`：发送端 `_tx` 一直活到 block 结束，`shutdown.changed()` 永远不会触发 | 生产态「优雅停机」分支是死路径（进程退出靠 OS 杀）；不影响正确性，但会误导维护者以为有停机握手 | 要么把 `_tx` 存到状态里由信号处理器置 true，要么删掉 shutdown 分支并注明「进程级退出」 |
| CORE-ST-27 | P3 | 门禁可绕过（统计口径） | `docs/agents/02-build-and-test.md:45` + `scripts/check-*`（未读，超范围） | 本次实测：`rg -n 'mod harness_evo' core/src` 为 0，而三份文档均断言其有声明 —— 说明「文件存在 + 文档声称」曾被当成通过 | 文档类门禁若只校验「文件是否存在」，会漏掉「是否被编译/引用」这一层；本报告 P1 里 3 条（harness_evo/genui/collab）都属于这一类 | 增加「模块可达性」门禁：对每个 `pub mod` 统计外部引用，对 `core/src/**/mod.rs` 统计是否被声明 |

> 说明：表中 27 条 = **1 条 P0 + 5 条 P1 + 12 条 P2 + 9 条 P3**；同一根因（如无界增长）不重复计数，已在「对长期运行的影响」列合并表述。

## 4. 半成品 / 未接线清单

| 能力 | 位置 | 现状 | 判定依据 |
|---|---|---|---|
| Harness² 演化闭环 | `core/src/harness_evo/`（1442 行） | **未编译**（无 `mod` 声明） | `rg 'mod harness_evo' core/src` = 0；lib.rs 与 HEAD:lib.rs 均无 |
| 生成式 UI 契约/校验 | `core/src/genui/*`（1357 行） | 仅测试引用 | 生产引用只有注释；唯一代码引用 `tests/dsh_e2e.rs:66-67` |
| 多人协作（CRDT/presence/conflict） | `core/src/collab/*`（9 文件） | 仅 TUI 单进程 | 外部引用仅 `tui/workbench/mod.rs:43,669,683`；网关 `collab.*` 全是 SSH |
| 记忆遗忘曲线 / 容量闸门 | `core/src/memory/curve.rs`（677 行） | 只被测试调用 | 外部引用仅 curve.rs:680、memstore.rs:2249 |
| 插件生命周期钩子 / 能力路由 | `core/src/plugins/{mod,manifest,slot,patch}.rs` | 未接线；patch 槽位恒 Err | `register_manifests/build_hook_registry/HookRegistry` 生产零引用 |
| 远程技能安装（URL 直读） | `core/src/skills/loader.rs:967-996` | 假实现（不发请求） | 函数体只拼结构体；注释自认 |
| 任务队列（persistence 版） | `core/src/persistence/task_queue.rs`（406 行） | 死代码 + 生产 `expect` | 零调用；实际用 `automation::task_queue` |
| 命中缓存 | `core/src/cache/hitcache.rs`（260 行） | 死代码 | 零外部引用 |
| MCP 服务器 | `core/src/mcp/server.rs`（719 行） | 测试专用（**已诚实标注**） | 模块头 :1-7；`McpServer::new` 仅在 `#[cfg(test)]` |
| 小程序/平台/研究/自学习 | `miniapp`(3 refs) / `platform`(3) / `research`(3) / `e`(3) | 各只有 1 个外部落点 | 模块引用普查（见 §1 手法 3） |
| 审计链校验 | `audit_store/mod.rs:162-196` | `verify_chain` 仅测试调用 | `rg 'verify_chain' core/src` 生产 0 命中（governance::decisions 是另一条链） |

## 5. 长期运行稳定性专项

| 维度 | 结论 | 证据 |
|---|---|---|
| panic（生产） | **风险低**：34 个文件 244 处 panic 类调用，其中 159 处在测试专用文件；真实生产点集中在 `memory/recall_probe.rs`(11 expect)、`observability/redact.rs`(7 expect)、`research/mod.rs`(5 unwrap)、`plugins/di.rs`(5)、`mcp/host.rs`(2)、`persistence/task_queue.rs:119`(死代码里的 expect) | 按「首个顶层 `#[cfg(test)]` 之前」重算；`todo!/unimplemented!` = 0；全仓 TODO/FIXME 仅 2 处且都在测试字符串里（`memory/short_term.rs:238,359`） |
| 内存无界 | **有风险（记忆域）**：`memory` 表无淘汰、`memory_ledger` 禁删 | CORE-ST-02 |
| 磁盘无界 | **有风险**：`audit.db` 不可裁剪、`usage_events`/`reminders`/`schedule_runs`/`goals`/`session_messages` 无 retention、侧车长跑日志无轮转 | CORE-ST-07/08/10/11/17 |
| 阻塞调用 | **未见问题（关键路径）**：LLM 客户端用 `connect_timeout`+`read_timeout`（model/llm.rs:763-778），MCP 30s 读超时（mcp/client.rs:18、host.rs:33），侧车探活/排水都有 `timeout`（sidecar.rs:1801-1810、2033-2042），团队回合有 `turn_timeout_secs` 包裹（orchestration/mod.rs:1902） | 全仓 `tokio::time::timeout` 119 处 |
| 超时/重试/退避 | **已缓解但有一处反模式**：侧车指数退避 0.5s→30s + 崩溃循环熔断（sidecar.rs:1327,1456-1491）；`skills::download_and_register` 30s（loader.rs:1006）。反模式 = 团队超时后重跑（CORE-ST-14） | 同上 |
| 并发/锁 | **基本可靠**：审计/调度/会话都有 busy_timeout 或 CAS；`EventBus` 有界 + 终态帧补送 + 僵尸订阅者摘除（events/bus.rs:86-130）；**例外** = goal.db 无 busy_timeout、tiered_store 25ms（CORE-ST-09） | — |
| 崩溃恢复 | **两条真实缺口**：① TUI 进程写闸门恒只读（CORE-ST-01）；② 原子写无 fsync（CORE-ST-06）；③ 迁移执行器本身设计良好（M0 预检失败拒绝启动、按步台账、禁 DROP 旧表、回滚无 down 即报错），M2 导入用 legacy 唯一索引幂等（memory/schema.rs:102-103 + migrate.rs:399-405） | migrations.rs 全文、migrate.rs:1000-1100 |
| 幂等 | **调度域良好**：`delivery_key = {id}@{旧 next_fire_ms}` + CAS + `INSERT OR IGNORE`（schedule/mod.rs:417-498），启动补跑「补一次不补全部」（runner.rs:9-26）；会话消息落库同样以 delivery_key 去重（runner.rs:105-113） | — |
| 时钟/时区 | **未见问题**：存储一律 UTC epoch ms，展示走 `chrono::Local`（runner.rs:66-75）；`daily` 用 UTC 日边界且天数 clamp 1..=90（usage/mod.rs:602-613） | — |
| 事件/任务泄漏 | **风险低**：`tokio::spawn` 全 scope 仅 38 处；`EventBus` 订阅者缓冲有界、断开即摘除；TUI 历史有 500 条上限（tui/workbench/history.rs:11,78-80） | — |

## 6. 测试与门禁缺口

1. **测试态掩盖生产态**：`upgrade_guard` 在 `#[cfg(test)]` 下用 `TEST_MODE=READY`（upgrade_guard.rs:28-30），而生产初值是 `UNVERIFIED`。**任何单测都无法发现 CORE-ST-01**。建议加一条「进程级」用例或直接把 `mode()` 在未初始化时改为 `Ready` 并靠入口显式阻塞。
2. **「文件存在」≠「被编译」**：`harness_evo` 三份文档断言有 `mod` 声明而实测为 0（CORE-ST-03/25）。建议门禁增加「每个 `core/src/*/mod.rs` 必须在某处被声明」与「每个 `pub mod` 至少 1 个外部引用（或显式 `#[allow(unused)]` 标注）」。
3. **模块级零引用无告警**：`curve::sweep/enforce_capacity`、`HookRegistry`、`HitCache`、`verify_chain` 都是「`pub fn` 零生产调用」；`clippy` 对 `pub` 项不会报 dead_code。建议用 `cargo doc`/自写脚本统计 `pub fn` 外部引用并出白名单。
4. **索引/保留策略无门禁**：`usage_events`、`session_messages` 两处缺索引是「功能全绿、长期变慢」的典型，现有测试无法发现。建议加一条「热点表必须有 (fk, 时间) 索引」的静态检查（解析 `CREATE TABLE`/`CREATE INDEX`）。
5. **无 retention 的台账缺少对账**：`io_report` 只上报 `audit.db` 大小（io_report.rs:253-255），不上报行数与增长率，无法在门禁里设阈值。
6. **scope 内测试覆盖不均**：`persistence/session.rs`（3305 行）有 5 个测试模块、覆盖较全；`usage/mod.rs` 有契约测试；但 `plugins/manifest.rs` 以夹具为主、`kb/*` 与 `team/*` 在本次 scope 里几乎没有端到端用例（`core/src/tests/team_kernel_e2e.rs` 是唯一 e2e，且 1352 行里 74 处 expect/panic 说明它偏「断言密集」而非「故障注入」）。

## 7. 未覆盖边界

- **170 个 scan-only 文件**（附录 A）：只做了模式扫描 + 行数 + 引用普查，**没有逐行读**。其中体量最大且只扫过的：`cli/program.rs`(5275 行)、`persistence/upgrade_guard.rs`(4064)、`pyengine/sidecar.rs`(2919)、`memory/short_term.rs`(2747)、`usage/mod.rs`(2347)、`kb/gateway.rs`(2264)、`mcp/registry.rs`(2035)、`tui/workbench/mod.rs`(1835)、`memory/experience.rs`(1804)、`plugins/manifest.rs`(1752)、`assistant/proactive.rs`(1737)、`skills/loader.rs`(1726)、`cache/mod.rs`(1665)、`persistence/config.rs`(1691)、`team/group.rs`(1567)。风险：这些文件里的 `unwrap` 之外的逻辑缺陷（错误吞掉、半实现分支）本次**未逐条核**。
- **未深读的子域**：`assistant/*`（proactive 的 `trim_to_cap` 只看签名）、`bot/*`、`games/*`、`domain/*`、`miniapp/*`、`research/*`、`platform/*`、`harness_evo/*`（未编译，按死代码处理不深读）、`audit_store/{airgap,export}`、`observability/{bundle,redact,io_report}`（仅接口级）、`mcp/{activation,catalog,registry}`（仅超时与引用）、`kb/*`（仅 store 的 32MB 上限与 rebuild 的 checkpoint 存在性）、`team/*`（执行器仅看 join_all 段）、`collab/*`（仅看 session.rs）。
- **运行期证据为零**：按 BRIEF 硬约束未运行任何构建/测试/二进制，因此 CORE-ST-01 的**运行期表现**、CORE-ST-07/08 的**实际耗时**、CORE-ST-12 的**并发失败率**均为静态推断（每条已给验证方法）。
- **python/GUI/webui 侧未在本 scope**：`pyengine/`（Python 源码）、`gui/src-tauri`、`webui/` 不在清单内，因此「TUI 写闸门」只覆盖 Rust bin，不覆盖 GUI 的 Tauri 侧（已确认 GUI 自己跑 `startup_preflight_with_progress`，gui/src-tauri/src/lib.rs:6162）。

## 8. 建议的下一步（按 ROI 排序）

1. **修 CORE-ST-01**：给 `marguerite-tui`（及任何独立 bin）加入口预检；同时把 `write_permit` 失败改为一次性可见告警 + 健康面板红点。（改动极小、影响最大）
2. **补两条索引**：`session_messages(session_id,id)` 与 `usage_events(session,created_ms)/(created_ms)`（纯 DDL，零风险，直接消掉两处长期退化）。
3. **给 memory 生命周期接线**：在空闲 tick 调 `sweep` + `enforce_capacity`，并把结果落 `lifecycle.*` 台账（设计已完成，只差入口）。
4. **修 `write_json_atomic` 的 fsync**，并把「掉电安全」与「进程崩溃安全」写进同一段文档。
5. **统一 SQLite 打开口径**：至少补 `goal.db` 的 busy_timeout；把 `tiered_store` 的 25ms 改 5s；加静态门禁。
6. **处理「未编译/未接线」清单**：`harness_evo` 二选一（恢复声明或归档），`genui` 接渲染边界，`collab` 接网关或降级文档。
7. **审计库保留策略**：按年分库 + 只读封存；`append` 改 Immediate + 重试并暴露失败计数。
8. **调度表瘦身**：`all()` 加 `fired=0`；一次性提醒归档；`schedule_runs` 加 retention。
9. **侧车日志**：把轮转从「spawn 时」改成「写侧周期检查」。
10. **加三条门禁**：模块可达性、热点表索引、`write_permit` 失败计数 —— 三条都是「功能全绿但长期坏」的类别，只有门禁能守住。

## 附录 A：逐文件覆盖表（233 行，含类型/行数/深度）

| 文件 | 行数 | 类型 | 审计深度 |
|---|---|---|---|
| `core/src/assistant/brief.rs` | 817 | Rust | scan-only |
| `core/src/assistant/companion.rs` | 973 | Rust | scan-only |
| `core/src/assistant/mod.rs` | 48 | Rust | scan-only |
| `core/src/assistant/proactive.rs` | 1853 | Rust | scan-only |
| `core/src/assistant/profile.rs` | 280 | Rust | scan-only |
| `core/src/assistant/projection.rs` | 475 | Rust | scan-only |
| `core/src/assistant/scope.rs` | 192 | Rust | scan-only |
| `core/src/audit_store/airgap.rs` | 225 | Rust | medium |
| `core/src/audit_store/export.rs` | 123 | Rust | medium |
| `core/src/audit_store/mod.rs` | 233 | Rust | deep |
| `core/src/audit_store/tests.rs` | 91 | Rust（测试专用） | scan-only |
| `core/src/bot/migration.rs` | 624 | Rust | scan-only |
| `core/src/bot/mod.rs` | 144 | Rust | scan-only |
| `core/src/bot/workspace.rs` | 163 | Rust | scan-only |
| `core/src/cache/capability.rs` | 841 | Rust | medium |
| `core/src/cache/hitcache.rs` | 291 | Rust | medium |
| `core/src/cache/liveness_tests.rs` | 229 | Rust（测试专用） | scan-only |
| `core/src/cache/mod.rs` | 1792 | Rust | medium |
| `core/src/cache/reconcile.rs` | 860 | Rust | medium |
| `core/src/cache/selfcheck.rs` | 202 | Rust | scan-only |
| `core/src/cache/semantic.rs` | 1463 | Rust | medium |
| `core/src/cli/approval_host.rs` | 314 | Rust | scan-only |
| `core/src/cli/argv.rs` | 1163 | Rust | scan-only |
| `core/src/cli/dslash.rs` | 921 | Rust | scan-only |
| `core/src/cli/mod.rs` | 25 | Rust | scan-only |
| `core/src/cli/output.rs` | 181 | Rust | scan-only |
| `core/src/cli/pipe_input.rs` | 484 | Rust | medium |
| `core/src/cli/preview.rs` | 280 | Rust | scan-only |
| `core/src/cli/program.rs` | 5565 | Rust | medium |
| `core/src/cli/repl.rs` | 1236 | Rust | medium |
| `core/src/cli/route.rs` | 144 | Rust | scan-only |
| `core/src/collab/auth.rs` | 264 | Rust | scan-only |
| `core/src/collab/collab_session.rs` | 165 | Rust | scan-only |
| `core/src/collab/conflict.rs` | 120 | Rust | scan-only |
| `core/src/collab/crdt.rs` | 156 | Rust | scan-only |
| `core/src/collab/gateway.rs` | 104 | Rust | scan-only |
| `core/src/collab/mod.rs` | 14 | Rust | scan-only |
| `core/src/collab/presence.rs` | 149 | Rust | scan-only |
| `core/src/collab/session.rs` | 144 | Rust | medium |
| `core/src/collab/workspace.rs` | 68 | Rust | scan-only |
| `core/src/domain/capabilities.rs` | 528 | Rust | scan-only |
| `core/src/domain/mod.rs` | 400 | Rust | scan-only |
| `core/src/e/context_budget.rs` | 142 | Rust | scan-only |
| `core/src/e/learning.rs` | 97 | Rust | scan-only |
| `core/src/e/mod.rs` | 21 | Rust | scan-only |
| `core/src/e/nlp.rs` | 123 | Rust | scan-only |
| `core/src/e/recall.rs` | 135 | Rust | scan-only |
| `core/src/events/bus.rs` | 458 | Rust | medium |
| `core/src/events/envelope.rs` | 1142 | Rust | medium |
| `core/src/events/mod.rs` | 55 | Rust | scan-only |
| `core/src/events/product.rs` | 544 | Rust | medium |
| `core/src/games/game2048.rs` | 294 | Rust | scan-only |
| `core/src/games/mod.rs` | 154 | Rust | scan-only |
| `core/src/games/snake.rs` | 225 | Rust | scan-only |
| `core/src/games/tictactoe.rs` | 274 | Rust | scan-only |
| `core/src/genui/action.rs` | 100 | Rust | scan-only |
| `core/src/genui/contract.rs` | 206 | Rust | scan-only |
| `core/src/genui/mod.rs` | 88 | Rust | scan-only |
| `core/src/genui/render.rs` | 409 | Rust | scan-only |
| `core/src/genui/validate.rs` | 342 | Rust | scan-only |
| `core/src/genui/widget.rs` | 325 | Rust | scan-only |
| `core/src/goal/mod.rs` | 714 | Rust | medium |
| `core/src/goal/runner_guard.rs` | 297 | Rust | deep |
| `core/src/harness_evo/mod.rs` | 1181 | Rust | scan-only |
| `core/src/harness_evo/tests.rs` | 385 | Rust（测试专用） | scan-only |
| `core/src/kb/compiler.rs` | 257 | Rust | scan-only |
| `core/src/kb/denoiser.rs` | 174 | Rust | scan-only |
| `core/src/kb/fusion.rs` | 212 | Rust | scan-only |
| `core/src/kb/gateway.rs` | 2383 | Rust | medium |
| `core/src/kb/graph.rs` | 821 | Rust | scan-only |
| `core/src/kb/hybrid.rs` | 942 | Rust | scan-only |
| `core/src/kb/integrity.rs` | 251 | Rust | scan-only |
| `core/src/kb/knowledge_card.rs` | 518 | Rust | scan-only |
| `core/src/kb/mod.rs` | 98 | Rust | scan-only |
| `core/src/kb/project_graph.rs` | 578 | Rust | scan-only |
| `core/src/kb/rebuild.rs` | 812 | Rust | medium |
| `core/src/kb/store.rs` | 1202 | Rust | medium |
| `core/src/kb/wiki.rs` | 349 | Rust | scan-only |
| `core/src/mcp/activation.rs` | 658 | Rust | medium |
| `core/src/mcp/catalog.rs` | 860 | Rust | medium |
| `core/src/mcp/client.rs` | 1201 | Rust | medium |
| `core/src/mcp/host.rs` | 833 | Rust | medium |
| `core/src/mcp/mod.rs` | 15 | Rust | scan-only |
| `core/src/mcp/registry.rs` | 2224 | Rust | medium |
| `core/src/mcp/server.rs` | 816 | Rust | medium |
| `core/src/memory/behavior.rs` | 620 | Rust | scan-only |
| `core/src/memory/bench27a.rs` | 588 | Rust | scan-only |
| `core/src/memory/candidate.rs` | 683 | Rust | scan-only |
| `core/src/memory/compact.rs` | 591 | Rust | scan-only |
| `core/src/memory/cross_project.rs` | 929 | Rust | scan-only |
| `core/src/memory/curve.rs` | 713 | Rust | deep |
| `core/src/memory/embedding.rs` | 155 | Rust | scan-only |
| `core/src/memory/embedding_real.rs` | 81 | Rust | scan-only |
| `core/src/memory/experience.rs` | 1896 | Rust | scan-only |
| `core/src/memory/federated.rs` | 708 | Rust | scan-only |
| `core/src/memory/fixtures/recall_probe.json` | 396 | JSON 夹具（夹具/生成物） | scan-only |
| `core/src/memory/flyhash.rs` | 498 | Rust | scan-only |
| `core/src/memory/gateway.rs` | 549 | Rust | scan-only |
| `core/src/memory/governance.rs` | 794 | Rust | scan-only |
| `core/src/memory/home_memory.rs` | 118 | Rust | scan-only |
| `core/src/memory/hooks.rs` | 363 | Rust | scan-only |
| `core/src/memory/importance.rs` | 491 | Rust | scan-only |
| `core/src/memory/inject.rs` | 917 | Rust | scan-only |
| `core/src/memory/layers.rs` | 511 | Rust | scan-only |
| `core/src/memory/lexical.rs` | 212 | Rust | scan-only |
| `core/src/memory/long_term.rs` | 1004 | Rust | scan-only |
| `core/src/memory/memstore.rs` | 2268 | Rust | medium |
| `core/src/memory/migrate.rs` | 1726 | Rust | medium |
| `core/src/memory/mod.rs` | 154 | Rust | scan-only |
| `core/src/memory/pages.rs` | 295 | Rust | scan-only |
| `core/src/memory/projection.rs` | 582 | Rust | scan-only |
| `core/src/memory/promote.rs` | 499 | Rust | scan-only |
| `core/src/memory/recall.rs` | 608 | Rust | scan-only |
| `core/src/memory/recall_probe.rs` | 1754 | Rust | scan-only |
| `core/src/memory/retrieval.rs` | 1439 | Rust | scan-only |
| `core/src/memory/retrieval_intent.rs` | 556 | Rust | scan-only |
| `core/src/memory/schema.rs` | 695 | Rust | medium |
| `core/src/memory/scoring.rs` | 366 | Rust | scan-only |
| `core/src/memory/segment.rs` | 496 | Rust | scan-only |
| `core/src/memory/sensory.rs` | 497 | Rust | scan-only |
| `core/src/memory/short_term.rs` | 2931 | Rust | medium |
| `core/src/memory/synapse.rs` | 711 | Rust | scan-only |
| `core/src/memory/temporal.rs` | 498 | Rust | scan-only |
| `core/src/memory/tiered.rs` | 943 | Rust | scan-only |
| `core/src/memory/tiered_store.rs` | 630 | Rust | scan-only |
| `core/src/memory/vector.rs` | 955 | Rust | scan-only |
| `core/src/memory/writeback.rs` | 750 | Rust | scan-only |
| `core/src/miniapp/diagnose.rs` | 871 | Rust | scan-only |
| `core/src/miniapp/mod.rs` | 31 | Rust | scan-only |
| `core/src/miniapp/scaffold.rs` | 548 | Rust | scan-only |
| `core/src/observability/bundle.rs` | 640 | Rust | medium |
| `core/src/observability/io_report.rs` | 502 | Rust | medium |
| `core/src/observability/mod.rs` | 21 | Rust | deep |
| `core/src/observability/redact.rs` | 498 | Rust | medium |
| `core/src/observability/rotation.rs` | 384 | Rust | deep |
| `core/src/persistence/activity_store.rs` | 362 | Rust | deep |
| `core/src/persistence/config.rs` | 1846 | Rust | medium |
| `core/src/persistence/fault_inject.rs` | 104 | Rust | scan-only |
| `core/src/persistence/migrations.rs` | 526 | Rust | deep |
| `core/src/persistence/mod.rs` | 336 | Rust | deep |
| `core/src/persistence/safe_mode.rs` | 190 | Rust | medium |
| `core/src/persistence/session.rs` | 3305 | Rust | deep |
| `core/src/persistence/task_queue.rs` | 444 | Rust | deep |
| `core/src/persistence/upgrade_guard.rs` | 4345 | Rust | medium |
| `core/src/platform/mod.rs` | 2 | Rust | scan-only |
| `core/src/platform/registry.rs` | 703 | Rust | scan-only |
| `core/src/plugins/adaptation.rs` | 439 | Rust | scan-only |
| `core/src/plugins/di.rs` | 1196 | Rust | medium |
| `core/src/plugins/manifest.rs` | 1880 | Rust | medium |
| `core/src/plugins/mcp_launch.rs` | 596 | Rust | scan-only |
| `core/src/plugins/mod.rs` | 314 | Rust | medium |
| `core/src/plugins/patch.rs` | 809 | Rust | medium |
| `core/src/plugins/slot.rs` | 517 | Rust | medium |
| `core/src/pyengine/auth.rs` | 46 | Rust | scan-only |
| `core/src/pyengine/client.rs` | 826 | Rust | medium |
| `core/src/pyengine/event_bridge.rs` | 173 | Rust | scan-only |
| `core/src/pyengine/memfence.rs` | 235 | Rust | scan-only |
| `core/src/pyengine/mod.rs` | 22 | Rust | scan-only |
| `core/src/pyengine/sidecar.rs` | 3109 | Rust | medium |
| `core/src/research/mod.rs` | 167 | Rust | scan-only |
| `core/src/research/pipeline.rs` | 608 | Rust | scan-only |
| `core/src/schedule/mod.rs` | 1401 | Rust | deep |
| `core/src/schedule/runner.rs` | 522 | Rust | deep |
| `core/src/skills/engine.rs` | 992 | Rust | medium |
| `core/src/skills/invocation_policy.rs` | 532 | Rust | scan-only |
| `core/src/skills/loader.rs` | 1893 | Rust | medium |
| `core/src/skills/mod.rs` | 17 | Rust | scan-only |
| `core/src/skills/plugin_bridge.rs` | 857 | Rust | scan-only |
| `core/src/skills/registry.rs` | 664 | Rust | medium |
| `core/src/team/audit.rs` | 256 | Rust | scan-only |
| `core/src/team/bridge.rs` | 874 | Rust | scan-only |
| `core/src/team/budget.rs` | 504 | Rust | medium |
| `core/src/team/dag.rs` | 1256 | Rust | scan-only |
| `core/src/team/debate.rs` | 977 | Rust | scan-only |
| `core/src/team/executor.rs` | 1478 | Rust | medium |
| `core/src/team/formation.rs` | 771 | Rust | scan-only |
| `core/src/team/group.rs` | 1669 | Rust | medium |
| `core/src/team/isolation.rs` | 185 | Rust | scan-only |
| `core/src/team/mod.rs` | 178 | Rust | scan-only |
| `core/src/team/real_executor.rs` | 599 | Rust | scan-only |
| `core/src/team/role_match.rs` | 843 | Rust | scan-only |
| `core/src/team/routing.rs` | 371 | Rust | scan-only |
| `core/src/team/stop.rs` | 265 | Rust | scan-only |
| `core/src/tests/dsh_e2e.rs` | 173 | Rust（测试专用） | scan-only |
| `core/src/tests/joint_call.rs` | 266 | Rust（测试专用） | scan-only |
| `core/src/tests/mock_http.rs` | 273 | Rust（测试专用） | scan-only |
| `core/src/tests/team_kernel_e2e.rs` | 1400 | Rust（测试专用） | scan-only |
| `core/src/tests/test_serialization.rs` | 122 | Rust（测试专用） | scan-only |
| `core/src/tui/app.rs` | 586 | Rust | scan-only |
| `core/src/tui/bloom/capabilities.rs` | 142 | Rust | scan-only |
| `core/src/tui/bloom/mod.rs` | 22 | Rust | scan-only |
| `core/src/tui/bloom/particles.rs` | 213 | Rust | scan-only |
| `core/src/tui/bloom/spectral.rs` | 265 | Rust | scan-only |
| `core/src/tui/bloom/theme.rs` | 139 | Rust | scan-only |
| `core/src/tui/bloom/widget.rs` | 231 | Rust | scan-only |
| `core/src/tui/chat.rs` | 329 | Rust | scan-only |
| `core/src/tui/glyph.rs` | 51 | Rust | scan-only |
| `core/src/tui/input.rs` | 524 | Rust | scan-only |
| `core/src/tui/mod.rs` | 17 | Rust | scan-only |
| `core/src/tui/status.rs` | 139 | Rust | scan-only |
| `core/src/tui/workbench/command.rs` | 845 | Rust | scan-only |
| `core/src/tui/workbench/dsh_slots.rs` | 448 | Rust | scan-only |
| `core/src/tui/workbench/history.rs` | 298 | Rust | medium |
| `core/src/tui/workbench/input.rs` | 205 | Rust | scan-only |
| `core/src/tui/workbench/layout.rs` | 184 | Rust | scan-only |
| `core/src/tui/workbench/mod.rs` | 1932 | Rust | medium |
| `core/src/tui/workbench/palette_audit.rs` | 29 | Rust | scan-only |
| `core/src/tui/workbench/region/activity.rs` | 63 | Rust | scan-only |
| `core/src/tui/workbench/region/main.rs` | 152 | Rust | scan-only |
| `core/src/tui/workbench/region/mod.rs` | 8 | Rust | scan-only |
| `core/src/tui/workbench/region/rail.rs` | 419 | Rust | scan-only |
| `core/src/tui/workbench/region/sidebar.rs` | 115 | Rust | scan-only |
| `core/src/tui/workbench/region/status.rs` | 71 | Rust | scan-only |
| `core/src/tui/workbench/region/topbar.rs` | 69 | Rust | scan-only |
| `core/src/tui/workbench/registry.rs` | 17 | Rust | scan-only |
| `core/src/tui/workbench/shortcut.rs` | 240 | Rust | scan-only |
| `core/src/tui/workbench/slot.rs` | 205 | Rust | scan-only |
| `core/src/tui/workbench/state.rs` | 1668 | Rust | scan-only |
| `core/src/tui/workbench/theme.rs` | 254 | Rust | scan-only |
| `core/src/tui/workbench/workspace_watcher.rs` | 180 | Rust | medium |
| `core/src/usage/attribution.rs` | 170 | Rust | scan-only |
| `core/src/usage/attribution_tests.rs` | 147 | Rust（测试专用） | scan-only |
| `core/src/usage/live_counters.rs` | 525 | Rust | scan-only |
| `core/src/usage/mod.rs` | 2477 | Rust | deep |
| `core/src/usage/query_service.rs` | 714 | Rust | scan-only |
| `core/src/workbench/agent.rs` | 113 | Rust | scan-only |
| `core/src/workbench/mod.rs` | 39 | Rust | scan-only |
| `core/src/workbench/panel.rs` | 357 | Rust | scan-only |
| `core/src/workbench/pet.rs` | 355 | Rust | scan-only |
| `core/src/workbench/pet_v2.rs` | 400 | Rust | scan-only |
| `core/src/workbench/tests_data/sample_catalog.json` | 62 | JSON 夹具（测试专用） | scan-only |
| `core/src/workbench/theme.rs` | 133 | Rust | scan-only |
| `core/src/workbench/usage.rs` | 94 | Rust | scan-only |

## 附录 B：证据复现命令（只读，均可直接跑）

```powershell
# 1) harness_evo 是否有 mod 声明（期望：0 行）
rg -n 'mod harness_evo' core/src

# 2) genui 的生产引用（期望：只有注释与 lib.rs）
rg -n 'genui' core/src --glob '!core/src/genui/**'

# 3) 记忆生命周期是否有生产调用者（期望：只有测试）
rg -n 'enforce_capacity|curve::sweep|curve::candidates' core/src

# 4) TUI 入口是否跑预检（期望：无 preflight）
rg -n 'preflight|upgrade_guard' tui/ core/src/tui

# 5) 哪些 bin 跑了预检（期望：只有 core/src/main.rs 与 gui）
rg -n 'startup_preflight' core/src gui/src-tauri/src

# 6) usage / session_messages 的索引（期望：usage 无 CREATE INDEX；session 只有部分索引）
rg -n 'CREATE INDEX' core/src/usage
rg -n 'CREATE (UNIQUE )?INDEX IF NOT EXISTS .*session_messages' core/src

# 7) 哪些库绕过写盘三件套（42 个 open，9 个带 helper）
rg -l 'Connection::open\(' core/src
```
