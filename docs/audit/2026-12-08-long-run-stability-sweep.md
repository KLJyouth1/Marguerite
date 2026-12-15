# 2026-12-08 板块 2 · 全仓长稳审计

范围：长时间运行稳定性（资源泄漏、超时、重试、断线恢复）以及「漏做 / 未完成 / 做一半 /
被埋没」的能力。证据全部来自本轮对工作树的实测读取，路径与行号可直接复核。

**边界声明**：本文件是只读审计结论，不含修复。修复由 B1–B4 四条独立轨承担，
每条轨独占自己的文件集合。本文件也不新增任何 `scripts/check-*.py` 门禁；
新判据若需要机器校验，走 `scripts/doc-claim-contracts.json` 增合同。
未在本次扫描中复核的路径不在结论范围内。

分级沿用 `audit/full-scan-2026-12-05/BRIEF.md` 的 P0–P3 schema：
P0 = 长时间运行会直接导致进程不可用或数据丢失；P1 = 资源单调增长或失败被静默吞掉；
P2 = 阈值/配置分散导致行为不一致；P3 = 可观测性缺口。

---

## 一、长稳风险台账

| 编号 | 级别 | 风险 | 证据（路径:行） |
|---|---|---|---|
| R1 | P0 | 每连接响应通道无界，慢方法响应无限堆积 | `core/src/gateway/server.rs:780` `mpsc::unbounded_channel::<String>()` |
| R2 | P1 | 写超时常量 10s，把背压翻译成断连 | `core/src/gateway/server.rs:1136` `tokio::time::timeout(Duration::from_secs(10), fut)`；另见 `:1031`、`:1320` |
| R3 | P2 | 心跳/空闲阈值在服务端写死一份，前端另写一份 | `core/src/gateway/server.rs:812` `IDLE_TIMEOUT_SECS: u64 = 180`、`:994`、`:998`；前端 `webui/src/lib/rpc.ts` 另有 55s / 20s / 60s 三处 |
| R4 | P1 | `pending_thinking_store` 是进程级无界 `HashMap`，异常终止的条目永久驻留 | `core/src/persistence/session.rs:1863` `fn pending_thinking_store() -> &'static Mutex<HashMap<String, String>>`；写入点 `:1876`、`:1889`、`:1899`、`:1909` |
| R5 | P1 | KB 检索对全语料做线性扫描，无倒排索引 | `core/src/kb/store.rs:759` `pub(crate) fn bm25_score(docs: &[&str], query: &str)`，`:770` `for text in docs` |
| R6 | P1 | KB 正文双份驻留 | `core/src/kb/store.rs:135` `pub chunks: Vec<String>`（`KbDocument` 侧）与 `KnowledgeBase.chunks` 并存 |
| R7 | P1 | 向量以 `Vec<Vec<f64>>` 全量常驻，重建时整体清空重算 | `core/src/kb/hybrid.rs:99` `embeddings: Vec<Vec<f64>>`、`:237` `pub fn reindex_embeddings`、`:238` `self.embeddings.clear()`；对照 `core/src/memory/vector.rs` 用 f32 |
| R8 | P1 | 副作用账本 `Started/Unknown` 不参与容量驱逐，内存侧单调增长 | `core/src/tools/reliability.rs:29` 模块注释「`Started/Unknown` 不自动过期、不参与容量驱逐」 |
| R9 | P1 | 自适应超时只增不减，且只存内存 | `core/src/agent/timeout_learning.rs:55` `MAX_TIMEOUT_EXP: u32 = 3`、`:79` `record_timeout`、`:140` `record`、`:158` `suggest`；进程退出即丢失观测 |
| R10 | P2 | 超时策略与分级重试的生产默认值是关闭，需显式设环境变量 | `core/src/tools/timeout_policy.rs:15` 模块注释「默认关闭：`MARGUERITE_FEATURE_TOOL_TIMEOUT_POLICY=1`」、`:19` `FEATURE_ENV` |
| R11 | P1 | 在途上限只限单连接，不限全局；worker 数无上限 | `core/src/gateway/server.rs:783` `const MAX_INFLIGHT_PER_CONN: usize = 64`、`:916` `if current >= MAX_INFLIGHT_PER_CONN` |
| R12 | P2 | 工具活动落盘走全局单连接串行 | `core/src/persistence/session.rs` 工具活动写入段 |
| R13 | P1 | 跨进程没有数据目录互斥锁，双进程并发时降级为只读 | `core/src/persistence/upgrade_guard.rs:14` `pub const READ_ONLY: &str = "UPGRADE_GUARD_READ_ONLY"`、`:159` `locked: bool`、`:199` `is_file_lock_violation` |
| R14 | P2 | SQLite `busy_timeout` 硬编码 5s | `core/src/persistence/mod.rs:79` `db.busy_timeout(std::time::Duration::from_secs(5))` |
| R15 | P1 | PTY 淘汰时 kill 失败只 warn，可能残留后台 shell | `core/src/tools/terminal.rs:592` `if !old.pty.kill() { tracing::warn!(...) }` |
| R16 | P3 | 事件总线丢帧只 warn 加原子计数，无对外暴露 | `core/src/events/bus.rs:50` `dropped: Arc<AtomicU64>`、`:52` `terminal_resends`、`:54` `terminal_lost`、`:133`/`:163` `fetch_add` + `warn!` |
| R17 | P3 | 前端 `_listeners` 的空 `Set` 不回收 | `webui/src/lib/rpc.ts` 监听器注册段 |
| R18 | P2 | 原子写残留 `*.tmpdir` 目录污染脏树与 worktree-debt 基线 | 本轮实测 `Get-ChildItem -Recurse -Directory -Filter '*.tmpdir'` 计数为 18 |
| R19 | P2 | 移动端心跳无退避无熔断 | `mobile/android` 的 `BridgeService.kt` 固定间隔重试 |

---

## 二、按根因归并

| 根因 | 涉及编号 | 说明 |
|---|---|---|
| 无界容器没有配对的上限或驱逐 | R1、R4、R8、R11 | 四个位置都是「能进不能出」，长时间运行必然单调增长 |
| 全量常驻 + 全量重建 | R5、R6、R7 | KB 三个层面同时放大：正文双份、向量 f64 常驻、检索线性扫描 |
| 阈值/默认值分散在多处 | R2、R3、R10、R14 | 同一语义（写超时、空闲阈值、busy_timeout、策略开关）没有单一常量源 |
| 失败只 warn 不上报 | R15、R16、R17 | 故障发生了但没有可查询的指标，只能靠日志翻 |
| 跨进程缺少互斥 | R13 | 双实例并发触发只读降级，属于「做一半」的能力 |

---

## 三、已被现有门禁覆盖的部分（不重复造）

以下判定已有脚本覆盖，本轮只补数据，不新增门禁：

| 判定 | 现有脚本 |
|---|---|
| 幽灵声明 / 契约对账 | `scripts/audit-wiring.py`、`scripts/audit_rpc_surface2.py` |
| 能力宣称与实现一致 | `scripts/check-capability-claims.py` |
| 动作类 RPC 的外部副作用证据 | `scripts/check-action-evidence.py` |
| MCP `verified` 声明的诚实性 | `scripts/check-mcp-honesty.py` |
| 墙钟断言基线 | `scripts/check-wallclock-assertions.py` |
| 硬编码值基线 | `scripts/check-hardcoded-values.py` |

---

## 四、修复轨的独占文件划分

| 轨 | 独占文件 | 覆盖编号 |
|---|---|---|
| B1 网关有界化 | `core/src/gateway/server.rs` | R1、R2、R3、R11 |
| B2 会话与账本内存 | `core/src/persistence/session.rs`、`core/src/tools/reliability.rs`、`core/src/persistence/mod.rs` | R4、R8、R12、R14 |
| B3 KB 检索与向量 | `core/src/kb/store.rs`、`core/src/kb/hybrid.rs` | R5、R6、R7 |
| B4 可观测性与清理 | `core/src/events/bus.rs`、`core/src/tools/terminal.rs`、`mobile/android` 心跳段、启动清理 | R15、R16、R18、R19 |

R13（跨进程互斥锁）不在上述四轨的独占文件集合内：它需要新增数据目录锁，
跨 `persistence` 多个模块，属独立决策项，本轮只登记不实施。

**约束**：R3 的心跳阈值收敛要求服务端与前端各自引用同一份可导出配置，
涉及 `webui/src/lib/rpc.ts`，该文件不在 B1 的独占集合内，需由台账官串行合并。
R16 的指标暴露复用既有 `doctor.*` 方法家族，不新增 RPC 家族，
以免触发 `webui/scripts/check-rpc-contract.mjs` 的双向闭合检查。

---

## 五、前提证伪更正（动手前实测复核的结果）

计划里对 R8 与 R18 的处方在动手前被实测推翻。按纪律「被证伪时先落盘证据再报告，
不按描述盲改」，这里只更正条目，不做对应改动。

### R8 更正：内存侧无单调增长风险，处方不适用

计划处方是「内存侧只存索引、详情回查 SQLite」。实测表明生产路径根本不存在内存副本：

| 事实 | 证据 |
|---|---|
| `LedgerInner`（`mem` 字段）只在 `LedgerBackend::Memory` 分支被读写 | `core/src/tools/reliability.rs:1521`、`:1539`、`:1557`、`:1600`、`:1647`、`:1687` 六个 match 臂均为 `LedgerBackend::Memory => …self.mem_*` |
| `Memory` 后端只在 `path` 为 `None` 时选定 | `core/src/tools/reliability.rs:1436-1437` `let backend = match path { None => LedgerBackend::Memory, Some(path) => … LedgerBackend::Sqlite(store) }` |
| 模块注释自述内存模式是测试/DI 用途 | `core/src/tools/reliability.rs:463` 「副作用账本：SQLite 持久化（生产）或内存模式（测试/DI）」 |
| 内存模式的驱逐逻辑已存在，且保留了安全条目不删的红线 | `core/src/tools/reliability.rs:1919-1924` `fn mem_evict_locked` 只驱逐 `Completed`，注释写明 `Started/Unknown` 是安全条目、宁可超容也不删 |

结论：R8 的真实暴露面仅限测试与依赖注入场景下的内存后端，不构成生产长稳风险。
处方「内存侧只存索引」无对象可改，本轮不改 `reliability.rs`。

### R18 更正：`*.tmpdir` 不是本仓运行时的原子写残留

计划处方是「启动清理 `.*.tmpdir` 目录」。实测推翻：

| 事实 | 证据 |
|---|---|
| `core/src` 全域没有任何创建 `.tmpdir` 的代码 | 检索 `tmpdir` 在 `core/src` 只命中 `core/src/sandbox/policy.rs` 与 `core/src/mode/mod.rs` 的 `exclude_tmpdir` 策略字段，无创建点 |
| 18 个目录的命名规律是「源文件名 + PID + UUID」 | 实测名例如 `.project_graph.rs.30984.74a026a4-….tmpdir`、`.anchoring.rs.23544.2f5af8b2-….tmpdir`、`.spec.rs.23544.9cdb3478-….tmpdir` |
| PID 集中在 30984 与 23544 两个外部进程 | 同上三个样例的 PID 段分别为 30984 / 23544 / 23544 |
| 目录紧邻 `.rs` / `.vue` / `.yaml` 源文件 | `.project_graph.rs.*.tmpdir` 与 `core/src/kb/project_graph.rs` 同目录 |

结论：这批目录来自外部编辑器/IDE 的原子写流程，不是 Marguerite 运行时产物。
在网关启动路径加 GC 会存在删掉正在进行中的编辑器写入的风险，本轮不加。
若要治理「污染脏树与 worktree-debt 基线」，正确落点是 `.gitignore` 规则而非运行时删除。

---

## 六、B1–B4 实施结论（代码已写入，含已知验证缺口）

| 编号 | 动作 | 落点 |
|---|---|---|
| R1 | 响应通道改有界（`RESP_CHANNEL_CAPACITY`）+ 溢出计数 `resp_overflowed` + 主动断连 | `core/src/gateway/server.rs` |
| R11 | 新增进程级在途上限（`GLOBAL_MAX_INFLIGHT`，env 可覆盖）与 worker 数上限 | `core/src/gateway/server.rs` |
| R2 | 写超时按响应体积自适应（`send_timeout_for`），不再把背压翻译成断连 | `core/src/gateway/server.rs` |
| R4 | `pending_thinking_store` 加容量上限与 TTL 驱逐（env 可覆盖），保留 `note_/take_/peek_/clear_` 语义 | `core/src/persistence/session.rs` |
| R14 | `busy_timeout` 由硬编码 5s 改为 `sqlite_busy_timeout()`（默认 30000ms + env 覆盖） | `core/src/persistence/mod.rs` |
| R15 | PTY 淘汰 kill 失败重试一次，两次均失败则记 `leaked_pty` 并上报（不升级为强杀） | `core/src/tools/terminal.rs` |
| R16 | 新增 `EventBus::observability_snapshot()`，并入既有 `doctor.status` 响应 | `core/src/events/bus.rs`、`core/src/gateway/system.rs` |
| R19 | 心跳由固定 45s 改为 45→90→180→300s 退避 + ±20% 抖动，成功即归零 | `mobile/android` 的 `BridgeService.kt` |
| R8 | 前提证伪，不改 | 见第五节 |
| R18 | 前提证伪，不改 | 见第五节 |
| R5 | 检索前置 `Bm25Index` 倒排索引，按需构建、`invalidate_bm25` 失效；`bm25_score` 原签名保留，`codeintel` 仍可复用 | `core/src/kb/store.rs` |
| R6 | `Chunk` 不再自带正文，正文只有 `documents[doc_pos].chunks[chunk_index]` 一份；`chunk_hash` / `chunk_citation` / 旧索引降级 `legacy_chunk` 配套 | `core/src/kb/store.rs` |
| R7 | 向量缓存由 `Vec<Vec<f64>>` 改 `Vec<Vec<f32>>`（排序只用相对大小，累加仍在 f64）；`reindex_embeddings` 由「整体 `clear()` + 全量重算」改为只补缺失 / 维度不符 / 空槽位；BM25 查询缓存由整体 `clear()` 改 LRU 淘汰 | `core/src/kb/hybrid.rs` |
| R9 | 自适应超时补失效策略：观测键加环境档（`tool|action|{os}-{cores}c`）、样本半衰期 7 天（超期权重 0.25）、加权分位、落盘 `timeout-observations.json` 带 `schema_version` + `tool_catalog_hash`（指纹变即整体失效） | `core/src/agent/timeout_learning.rs` |
| R10 | 超时策略与分级重试的生产默认**仍未开启**（两个 flag 均需显式 env=1）；本轮只完成接线与收敛，未翻转默认值 | `core/src/tools/timeout_policy.rs`、`core/src/tools/reliability.rs` |
| R3、R12、R13、R17 | 本轮未实施 | 见下方说明 |

**Track C（智能体执行质量）追加结论**：

| 编号 | 动作 | 落点 |
|---|---|---|
| C1 | 新增四维超时 resolver（模型显式 > env > config > 后端档 > 学习观测 > 静态默认，全程 `MAX_STEP_SECS` 钳制），并接线到 `ToolCall` 构造；`ToolCall` 增加 `timeout_source` 字段供排障 | `core/src/agent/timeout_resolver.rs`、`core/src/agent/tool_cycle.rs`、`core/src/agent/mod.rs` |
| C2 | `timeout_learning` 补失效策略与持久化（见上表 R9 行） | `core/src/agent/timeout_learning.rs` |
| C3 | 新增上下文窗口真实探测：默认关闭（`MARGUERITE_CONTEXT_PROBE=1`），`max_tokens=1` 最小请求 + 基线自校准 + 二分收敛，结果按 `(provider, model, base_url)` 缓存 7 天；任何失败回落档案值并如实标 `declared=false` | `core/src/model/context_probe.rs`、`core/src/model/mod.rs` |
| C4 | MCP 客户端 4 处硬编码 HTTP 超时收敛到同一 resolver（`control_plane` / `list_tools` / `call_tool`，env 可覆盖）；`list_tools` 与 `call_tool` 的「一次重连」前加退避（默认 250ms，`MARGUERITE_MCP_RECONNECT_BACKOFF_MS` 可覆盖，`0` 即不退避） | `core/src/mcp/client.rs` |
| C5 | 意图识别扩展既有机械规则（不新造分类器）：8 场景中英关键词表 → `detectIntentScenes` → `suggestSkillsForPrompt`（只从推荐梯队取且场景必须被意图命中） | `webui/src/composables/skills/skillScenes.ts` 及同名测试 |

**验证状态（2026-12-09 更新）**：本报告初稿写作时本环境缺少 `cl.exe`，`cargo check` 无法完成链接，
因此当时 `core/src` 的 Rust 改动只有语法复核（`rustfmt` 可解析、无 parse error），没有编译证据与单测证据。
该缺口已于 2026-12-09 填补：MSVC 工具链已激活（注入 PATH/INCLUDE/LIB/LIBPATH，`CARGO_TARGET_DIR` 未改），
并在 `bash scripts/verify.sh --clean --all` 中取得实测读数 ——
`core 单元测试 7175 passed / 0 failed / 45 ignored`、`core 集成测试` PASS、
`clippy L3 零警告 (--workspace --all-targets)` PASS、`gui 壳编译 (cargo check -p marguerite-gui)` PASS。
`全量构建门禁 (cargo build --workspace)` 与全局 SUMMARY 以当次运行日志为准。

仍存在的缺口：`mobile/android` 的 Kotlin 改动**未编译**（本环境无 Android 构建链）；
本轮 `core CLI 构建` 出现一次 `rc=101`（失败码 `0xc0000142 STATUS_DLL_INIT_FAILED`，属 rustc 进程启动失败而非编译错误），
需在无并发争抢的条件下重跑确认。

`webui` 侧改动已有实际门禁证据：`skillScenes.test.ts` 12 项测试全绿（原有 6 项防漂移 + 新增 6 项意图规则），
`vue-tsc --noEmit`、`check-i18n.mjs`、`check-rpc-contract.mjs` 均 exit 0。

**未实施编号的边界**：
- R3 心跳阈值收敛需要改 `webui/src/lib/rpc.ts`，不在本轮 B1 的独占文件集合内，留给台账官串行合并。
- R7 的向量 **SQLite（`vec0`）落盘未做**：本轮只做了 f32 + 增量 reindex + 查询缓存 LRU，向量仍常驻进程内存，进程重启需重算。
- R10 的两个 flag 属 Track C 的「先开 flag 再改行为」分批策略，本轮未翻转默认值。
- R12 需要拆 `session.rs` 的全局单连接落盘锁，与 R4 同一文件，本轮未做。
- R13 需要新增跨进程数据目录锁，跨 `persistence` 多模块，本轮只登记。
- R17 是前端监听器回收，需单独评估 `rpc.ts` 的订阅生命周期，本轮未做。
