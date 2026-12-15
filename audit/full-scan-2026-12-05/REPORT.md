# Marguerite 全仓库分层审计报告

- 审计日期：2026-12-05（America/Los_Angeles）
- 代码快照：HEAD 55c28b78（2026-12-02），分支 muse-bridge，领先 origin/master 166 个提交、落后 0
- 工作树：527 modified + 180 untracked + 10 added；diff +44,858 / -15,703 行（审计期间仍有其他会话在写文件，见 §1）
- 审计性质：**只读**。未修改任何代码/配置/文档，未运行 cargo/npm/pytest/verify.sh/构建，未做 git 写操作，未 kill 进程
- 机器可核查清单：本目录 file-ledger.csv（14,848 行）、FINDINGS.csv（251 条）、findings-final.json、reports/（12 份分报告）

## 0. 结论摘要

**规模**：git 可见文件 14,848 个（13,470 tracked + 1,378 untracked），461.4 MB；文本 13,415 个、二进制 1,412 个、0 字节 114 个。另有 611 个文件在嵌套 git clone（skills/blender-skills）里，不在 git 清单中，已单独计入边界说明。

**分级**：P0 = 2（均已独立证伪确认）；P1 = 60；P2 = 119；P3 = 70。另有 buried-capability 报告的 A–H 对照表 57 条（未统一分级，单独列在 §6）。所有 P0/P1 的 路径:行号 证据在 FINDINGS.csv 与各分报告中。

**五条最该先处理的结论**

1. **进程可能被一个符号链接目录打断（P0）**：文件工具共用的 walk_files 跟随符号链接且无深度/数量上限（core/src/tools/builtin/helpers.rs:133-151）。工作区里一个 link -> . 就能让 find_files/grep/codebase_search 递归到栈溢出，Rust 栈溢出是进程级 abort，网关/CLI 一起没。
2. **TUI 进程的持久化写闸门是关着的（P0）**：marguerite-tui 入口不跑升级预检（tui/src/main.rs:15-37），进程停在 UNVERIFIED，write_json_atomic 首行就被拒绝（persistence/mod.rs:110-113）——约 33 个生产 JSON 落盘点失败且多数被 let _ 吞掉，表现为「对话正常、重启后记忆/配置回到旧值」。
3. **当前树没有可信的全量通过证据**：最近一次完整全绿是 2026-11-29 的 release 档（70 项，HEAD 406e4e4b、230 处未提交）；当前是 HEAD 55c28b78、715 处未提交。2026-12-04 22:12 的 --all --clean 未留下可核查的 SUMMARY（分项日志止于 22:57）；CI 只对 master/main 触发，muse-bridge 的 push 永不触发；--all 还漏了 4 个只在别的档位跑的守卫。
4. **长期运行会「越用越慢/越用越满」**：sessions.db 缺 session_id 索引且消息无 retention；usage_events 零索引且每轮全表扫描；schedule 每 tick 全表含已触发行；audit.db append-only 永久不可裁剪；memory 的遗忘/容量闸门零生产调用；TUI 的 terminal_lines/tools/problems 无上限；server.log 无轮转；上传文件无配额。
5. **大量「实现完但没人能用」的能力**：5 个 core 模块约 3,855 行零引用（含 team/group.rs 1,670 行）、genui 防注入只被测试调用、harness_evo 1,442 行从未编译、session_refs 10 个 RPC 未提交且无客户端、workbench drama/office 无路由、server script_batch/repo_wiki/harness/quality 非测试引用 0、VIDEO_PRICING 零调用方、桌面 keyring/device_control 未接线。

**一条被推翻的 P0（必须记录）**：core-tools 报的「terminal_input 绕过 L1/L2/L3」经独立复核为**误报**——session.write 在写 PTY 前统一过 security_check（terminal.rs:153-214/220-263）。剩下的是审批参数矩阵缺口（破坏性命令只匹配 command/cmd/code，不看 data），已降级为 P2，不应按 P0 修复。

**正面证据（避免只报坏消息）**：verify.sh 的语义是硬的（真实 rc、强制 test result 汇总、SKIP→UNVERIFIED→exit 1、NOT_RUN 阻断、四元戳记、单例锁）；core 生产代码 panic 面很小（剔除测试后 71 unwrap / 129 expect / 8 panic，且 8 处里多数是字符串或 OnceLock 不变量）；pyengine 306 条 RPC 方法全部有 handler、注册表 boot 后加锁；侧车有指数退避+崩溃熔断+健康探活；WS 有背压/上限；测试本身多为硬断言（精确错误码、重启恢复、授权矩阵），问题在「谁跑它们」。

## 1. 方法与快照

### 1.1 清单来源
- git ls-files（13,470）+ git ls-files --others --exclude-standard（1,378），用 core.quotepath=false 取真实中文路径。
- 机器过一遍每个文件：stat、扩展名、行数、0 字节、二进制、UTF-8 可解码性、TODO/FIXME/未实现标记、Rust todo!/unimplemented!/panic!/unwrap、Python NotImplementedError、TS @ts-ignore/any 等。
- 按目录切成 10 个互不重叠的 scope 交给 10 个只读子审计员；另加 1 个跨切面「被埋没能力」审计员与 1 个「P0 证伪」审计员。所有子审计员共享同一份 BRIEF（硬约束、报告格式、严重度定义）。

### 1.2 快照边界（重要）
审计期间仓库**仍在被其他会话写入**：审计开始时最新改动是 12/5 06:09-06:11（webui/src/studio/api.ts、pyengine/gateway/studio.py、server/multitenant/db.py 等）。因此本报告是「2026-12-05 06:00-08:30 PT 的工作树快照」，不是某个提交。所有发现都应按 路径:行号 在当前树上复核；若行号漂移，以分报告的证据描述为准。

### 1.3 三档覆盖定义
- deep：完整读过关键逻辑（逐行或接近逐行）
- medium：读过接口/结构/关键段
- scan-only：只做机器扫描/目录级判断，未读正文
- 未读：二进制/生成物/超出时间预算，明确列出

**禁止把 scan-only 说成「已逐文件审计」**。本报告的口径是：机器覆盖 100%，人工深/中读 1,174 个文件（约 7.9%）。

## 2. 逐文件覆盖统计

| scope | 文件数 | deep | medium | scan-only | 未读 |
|---|---:|---:|---:|---:|---:|
| core-runtime（gateway/agent/model/harness/...） | 313 | 8 | 22 | 283 | 0 |
| core-tools-safety（tools/sandbox/security/...） | 172 | 24 | 17 | 131 | 0 |
| core-state（persistence/memory/usage/schedule/...） | 233 | 13 | 50 | 170 | 0 |
| core-tests-examples（tests/examples/Cargo/tui 壳） | 35 | 35 | 0 | 0 | 0 |
| gui（Tauri 壳） | 134 | 19 | 8 | 107 | 0 |
| webui（Vue3 控制台） | 2,177 | 40 | 26 | 2,111 | 0 |
| pyengine（Python 侧车） | 3,155 | 15 | 41 | 3,099 | 0 |
| server-stack（server/workbench/mobile/deploy/...） | 726 | 53 | 41 | 563 | 69 二进制 |
| scripts-docs（scripts/.github/docs/根文档） | 3,177 | 9 | 16 | 2,614 | 538 |
| content-assets（skills/brand/website/bench/...） | 4,618 | 62 | 675 | 3,881 | 0 |
| **合计** | **14,740** | **278** | **896** | **12,959** | **607** |

- 逐文件台账：file-ledger.csv（path, area, ext, bytes, lines, scope, tracked, empty, flags）。
- 未计入 14,740 的 108 个散落文件（根目录日志、audit/、artifacts/ 等）由跨切面审计覆盖；完整 14,848 行仍在 file-ledger.csv 里。
- **清单外但磁盘上存在**：skills/blender-skills 611 个文件（内嵌 git clone，git 不显示）、third_party 176,794 个文件/13.5 GB、deliverables 5,668 个文件/678 MB、node_modules/target 等 ignored 目录。它们不属于「仓库文件」，但对打包/供应链有影响，已在 §8 声明。

## 3. P0（阻断级，2 条）

### P0-1（CTL-01）文件工具随符号链接递归，无深度/数量上限
- 位置：core/src/tools/builtin/helpers.rs:133-151（walk_files）；调用方 fs.rs:324/407/473、patch.rs:332；工具注册 builtin.rs:150-153。
- 证据：p.is_dir() / p.is_file() 会跟随符号链接（不是 DirEntry::file_type()），递归没有 max_depth / max_files，也没有 canonicalize 后比对工作区根。对照同仓 file_change.rs:565-582 用的是不跟随的 file_type() + 深度/2 万文件上限。
- 影响：工作区内一个 link -> . 即无限递归；Rust 栈溢出是 abort 整个进程，网关/CLI 一起退出。符号链接也能把 grep/codebase_search 带到工作区外读文件。
- 证伪结论：confirmed（p0-verification V1）。定级 P0 的前提是「工作区里已有 symlink」——恶意仓库、解压包、用户手动建链都满足。
- 修复方向：改用 symlink_metadata/file_type 不跟随；加 max_depth（如 32）与 max_files（如 50k）；对每个路径 check_read_multi/canonicalize 后仍在根内；补一个 link -> . 的回归用例。

### P0-2（CST-01）marguerite-tui 不跑升级预检，持久化写闸门恒只读
- 位置：tui/src/main.rs:15-37；core/src/persistence/upgrade_guard.rs:26,296-338；core/src/persistence/mod.rs:110-113。
- 证据：全仓 preflight 只被 core/src/main.rs:87-105 与 gui/src-tauri/src/lib.rs:6162 调用；PROCESS_MODE 初值 UNVERIFIED，mode() 把非 READY 判 ReadOnly，write_permit() 返回 Err，write_json_atomic 第一行失败。独立计数约 33 个生产落盘点（agent/store.rs:126、context/session.rs:612、model/registry.rs:745、guard/elevated.rs:202、plan/mod.rs:406 等），多数 let _ 吞错；测试态 TEST_MODE=READY 让单测永远看不到。
- 影响：TUI 里对话能继续，但会话台账/记忆/配置/审批状态写不进去；重启后「回到旧值」。长期使用等于半失忆，且无任何 UI 信号。
- 证伪结论：confirmed（p0-verification V3），需一次运行期实测确认触达面（报告给了最小步骤，未执行）。
- 修复方向：把预检抽成 upgrade_guard::ensure_ready()，所有 bin 入口（tui/serve/acp/未来 bin）统一调用；write_permit 失败至少限流 warn；加门禁：所有 main 必须出现 ensure_ready/startup_preflight。

## 4. P1 清单（60 条）

> 说明：同一问题若被两个 scope 独立发现，保留两条（例如 CA-03 与 SRV-01 都指向 wheels 对账），修复时按主题合并。完整证据见 FINDINGS.csv 与 reports/。

| ID | 类别 | 位置 | 证据/影响（截断） |
|---|---|---|---|
| CRT-01 | 超时/功能不可用 | `core/src/gateway/chat.rs:3030`、`3180-3181`、`4655-4656`；`core/src/agent/tool_c | 看门狗 `DEFAULT_TURN_STALL_SECS=90`，判定只认 `progress.idle_ms()`（`TurnProgress::idle_ms`，心跳显式排除）；而 `output()` 只在事件桥收 |
| CRT-02 | 并发/容量 | `core/src/gateway/server.rs:936-945`、`979`；`core/src/gateway/chat.rs:1012` | 慢方法专用 runtime 固定 `worker_threads(2)`；`spawn_slow_dispatch` 用它跑 dispatch；dispatch 内的 `tokio::spawn`（`chat.rs:10 |
| CRT-03 | 崩溃边界 | `core/src/gateway/server.rs:959-968`、`988-1008` | `spawn_slow_dispatch` 的 `task` 里 `_guard`（inflight 递减）在 panic 展开时会执行，但结尾的 `resp_tx.send(resp)` 不会；返回的 `JoinHan |
| CRT-04 | 数据正确性 | `core/src/model/llm.rs:2189-2196`（`chat_complete_stream`）、`2676-2682`（`chat_st | `let chunk_str = String::from_utf8_lossy(&bytes); buffer.push_str(&chunk_str);` —— 按字节 chunk做有损 UTF-8 解码，没有字节级 |
| CRT-05 | 超时/重试放大 | `core/src/gateway/methods.rs:5931`（`PROBE_TIMEOUT_SECS=3`）、`2499-2517`（`py_cal | 名称是 PROBE 的超时被当成全部 Python 代理调用的预算；`guard_retryable` 只为「只读」方法保留 `retryable:true`，而白名单按末段动词前缀匹配，含 `render / expo |
| CRT-06 | 被埋没的能力 | `core/src/context/recipe.rs`(1177 行)、`core/src/harness/decision_reuse.rs`(1132 | 5 个模块都已在 `mod.rs` 声明（`context/mod.rs:21` `pub mod recipe;`、`harness/mod.rs:30`、`agent/mod.rs:10`、`model/mod.rs |
| CRT-07 | 安全面 | `core/src/serve/acp/listener.rs:32-44`；`core/src/serve/acp/session.rs:261-329` | `marguerite serve` 用 `AcpSession::new_full(…, build_acp_tool_registry(config), …)` 起监听，默认端口 18181（固定）；`tools.i |
| CRT-08 | 进程生命周期 | `core/src/gateway/server.rs:500-515`；`core/src/gateway/auth.rs:155-159` | `axum::serve(listener, build_router(state)).await` 未挂 `with_graceful_shutdown`；全 `core/src` grep `ctrl_c |
| CRT-09 | 可用性 | `core/src/serve/acp/listener.rs:36` | `while let Ok((stream, _peer)) = listener.accept().await` —— `Err` 分支直接跳出 `while`，task 正常结束 |
| CRT-10 | 背压/事件完整性 | `core/src/events/bus.rs:93-128` | `try_send` 的 `Full` 分支：非终态帧直接 `dropped.fetch_add(1)` + `warn!`（`bus.rs:118-123`），而 `sessions.changed` 是非终态；终态帧 |
| CRT-11 | 写放大/磁盘 | `core/src/agent/stream_loop.rs:1206-1207`、`1239-1241`、`1632-1655`、`1762-1772`、 | `TurnCheckpointWriter::save` 每次把整段 history（`self.cp.messages = history.iter().map(Into::into)`，`stream_loop.rs |
| CRT-12 | 限流缺失 | `core/src/gateway/server.rs:1895-1897`、`1905-1914`、`704-707` | `rate_limit_applies` 只覆盖 `/api/*`（且 `/api/health` 豁免）；`/ws` 的 JSON-RPC 完全没有速率限制，只有 `MAX_INFLIGHT_PER_CONN=64`  |
| CTL-03 | 幻象防护/未接线 | core/src/sandbox/policy.rs:21-27、:255-257、:268；core/src/sandbox/policy_store.r | 两处文档都称"由 security::exec_policy 在每次 exec_with 前判定实际边界 / install_from_store 安装进执行链"；实测 core/src/security/ 下无 exe |
| CTL-04 | 挂死/泄漏 | core/src/security/exec.rs:357-365、:385 | 成功分支：spawned.wait() 返回后立刻 tree.disarm()（:359），随后 out_task.await / err_task.await（:360-365）没有任何超时。子进程退出但孙进程继承管道 |
| CTL-05 | 无界内存/超时失效 | core/src/tools/builtin/fs.rs:134-139、:427、:487 | read_file：std::fs::read_to_string(&abs) 整文件读入后才 lines().take(limit)，无大小上限；grep / codebase_search 对每个文件同样整体 rea |
| CTL-06 | 数据损坏 | core/src/tools/builtin/fs.rs:192、:247-251、:543-552 | write_file 用 std::fs::write（create-truncate 后写入，无 temp+rename、无 fsync）；edit_file 是 read_to_string → replace →  |
| CTL-07 | 数据销毁 | core/src/tools/builtin/file_ops.rs:181-187 | delete_file_permanent 只过 L3 路径裁决（工作区根 starts_with 自身 → Allow），然后对目录直接 std::fs::remove_dir_all(&abs)。对照 core/sr |
| CTL-08 | 恢复缺失 | core/src/automation/long_running.rs:555-569、:731-792、:439-441、:572-585 | restore_from_sqlite 末尾调 recover_unfinished_on_startup，把 Running 一律改 Interrupted（:557-569）；resume_from_checkpoi |
| CTL-09 | 死代码/半成品 | core/src/tools/media_workflow.rs:1-26、core/src/tools/layered.rs:1-18 | git grep 全仓反查：media_workflow 在 Rust 侧 0 调用方（仅 core/src/tools/mod.rs:32 的 pub mod 声明 + 自身；webui/src/studio/medi |
| CTL-10 | 安全 fail-open | core/src/tools/builtin/web.rs:401 | guarded_http_client 的 reqwest::Client::builder()…build().unwrap_or_else( |
| CTL-11 | 无界内存 | core/src/tools/builtin/utils.rs:25-38、core/src/tools/builtin/helpers.rs:154-16 | diff 工具把模型给的两段文本直接交给 diff_lines；后者建 vec![vec![0usize; m+1]; n+1]（O(n·m) usize），无任何长度上限 |
| CTL-12 | 性能/长期运行 | core/src/tools/builtin/web.rs:158-159、:206-207；core/src/tools/file_change.rs:5 | 每条 shell_exec 前后各做一次全工作区快照（snapshot_all_roots → 逐根 snapshot_workspace，深度 8、上限 2 万文件），只为登记产物差分 |
| CST-02 | 记忆生命周期未接线（无界增长） | `core/src/memory/curve.rs:281,328,397`；`core/src/memory/schema.rs:177-196` | `curve::candidates`/`sweep`/`enforce_capacity` 的外部引用只有两处测试（curve.rs:680、memstore.rs:2249）；`rg -n 'sweep |
| CST-03 | 被埋没的能力（未编译） | `core/src/harness_evo/mod.rs`（1084 行）、`core/src/harness_evo/tests.rs`（358 行） | `rg -n 'mod harness_evo' core/src` 零命中；`core/src/lib.rs` 模块表（1-136 行）与 `git show HEAD:core/src/lib.rs` 均无该模块；两 |
| CST-04 | 文档宣称 vs 未接线 | `core/src/lib.rs:48-50,128-131`；`core/src/genui/*`（1357 行） | lib.rs 写「渲染层只消费类型化 widget，且入渲染前必须过 `genui::validate`」；`rg -n 'genui' core/src --glob '!core/src/genui/'` 的生产命中 |
| CST-05 | 数据库索引缺失（热点路径） | `core/src/persistence/session.rs:222-234`（建表）、`386-389`（唯一索引）、`1264,1286,916,9 | `session_messages` 只有 `id INTEGER PRIMARY KEY`；额外索引是 `CREATE UNIQUE INDEX idx_session_messages_client_id ON se |
| CST-06 | 崩溃/掉电一致性（承诺过强） | `core/src/persistence/mod.rs:96-157`（尤其 138-149） | 实现是 `std::fs::write(&tmp, raw)` → `std::fs::rename(tmp, path)`，中间没有 `File::sync_all()`，也没有对父目录 fsync。模块头（:98-1 |
| CTE-01 | 门禁覆盖缺口（宣称 vs 事实） | `scripts/verify.sh:269-288`（`check_core_integration_tests`）、`scripts/verify.sh | 门禁只跑 `e2e plugin_manifest_gate plugin_patch_gate tui_model_panel`（:273）+ 条件性的 `third_party_integration`（:277-2 |
| CTE-02 | 半成品/未接线 + 未提交 | `core/tests/session_refs_v1.rs`（`??` 未跟踪）、`core/src/gateway/session_refs/*`（5  | 10 个 `session_refs.*` 方法同时出现在 `SUPPORTED_METHODS`（protocol.rs:112-121）、`RUST_FIRST_METHODS`（methods.rs:508-517 |
| CTE-03 | 声明了但前置未落地（待验证构建） | `core/Cargo.toml:196-200` | `real-embed = ["dep:fastembed"]`，但注释自述「必须额外写 `ort = { version = "=2.0.0-rc.13", optional = true, features = [" |
| GUI-01 | 窗口/契约 | `gui/src-tauri/src/mallow_pet.rs:34-40` | `fn mallow_pet_url() -> format!("http://localhost:{DEFAULT_PORT}/mallow-pet")`；而 `task_overlay_url()` / `conve |
| GUI-02 | 接线/ACL | `gui/src-tauri/build.rs:431-488`、`lib.rs:7011`、`capabilities/default.json:8-67 | 机械对账：handler 注册 110 条，AppManifest 43 条，67 条注册命令无 ACL；webui 侧 37 个 invoke 里只有 `upgrade_backup_info` 落在缺口内（其余 de |
| GUI-03 | 授权/交付 | `gui/src-tauri/entitlement-public-keys.json:2-5`、`licensing.rs:1030-1043`、`ser | 桌面信任根唯一记录 kid=`dev-marguerite-2026-11`；服务端默认 `LICENSE_KEY_ID="marguerite-2026-11"`，bootstrap 生成 `marguerite-<s |
| GUI-04 | 打包/授权 | `scripts/package_app.cmd:31`、`scripts/package_full.cmd:21`、`gui/src-tauri/src/ | 两处打包脚本 `if not defined MARGUERITE_SITE_BASE_URL set "...=http://127.0.0.1:8790"`；Rust 侧 `option_env!` 缺省也是回环。对 |
| GUI-05 | 未接线/半成品 | `gui/src-tauri/src/device_control.rs:1-39,53-69,541,577`、`lib.rs:10-19,6910-70 | 文件头第 3 行「staged，未推送，未编译，未真机验证」，第 34-39 行列出接线待办；lib.rs 的 `mod` 列表（:10-19）无 `mod device_control`，`generate_handl |
| WEB-01 | 未接线/静默缺失 | `webui/src/components/settings/SettingsDialog.vue:248-250` | 模板使用 `<RecentActivityPanel />`、`<BudgetPanel />`、`<TaskCostPanel />`；该文件 import 区（313-355）没有这三个 import，全仓也无 `a |
| WEB-02 | 未接线/演示壳 | `webui/src/components/marguerite/CodingWorkspace.vue:278,425-452`；`webui/src/c | `<TestResultsTable :summary="testSummary" />`（278）无 import（import 区 355-361 无该组件）；`defaultProjects()` 返回 3 个硬编 |
| WEB-03 | 能力门控失效 | `webui/src/composables/chat/useChatMetaDraftRecovery.ts:8,38`；`core/src/gatewa | 前端 `supportsMethod(META_DRAFTS_LIST_METHOD)` 用常量门控；SUPPORTED_METHODS 只有 `meta.drafts.discard`（757），没有 meta.dra |
| WEB-04 | 无界内存/订阅泄漏 | `webui/src/views/ChatView.vue:4132-4134,4288-4289,5349-5351,5566-5570`；`webui/ | 注释明说 globalRpcUnsub deliberately never torn down；onUnmounted 只 `void globalRpcUnsub`（5570）；KeepAlive :max="12" |
| PY-RT-01 | asyncio/阻塞 | `pyengine/src/opensquilla/gateway/studio.py:4737` | 异步路由 `project_assemble` 直接调用同步 `_ffmpeg_concat`（`studio.py:2085`，内部 `subprocess.run(..., timeout=600)` 于 `:210 |
| PY-TEST-01 | 门禁覆盖 | `scripts/verify.sh:1422,1453,1494` | pyengine 只有 3 条 pytest 调用：`tests/unit`(74 文件)、`tests/test_gateway`(218)、6 个契约目录(262) ≈ 554/1348 文件（41%）；`.gith |
| PY-RT-02 | asyncio/泄漏 | `pyengine/src/opensquilla/gateway/boot.py:4047,5002,2912` | `:4047` `create_background_task(emit_coro)`、`:5002` `create_background_task(preload_squilla_router_runtime(con |
| PY-BILL-01 | 被埋没能力 | `pyengine/src/opensquilla/engine/pricing.py:570-620` | 未提交新增 `VideoPrice`/`VIDEO_PRICING`/`video_price_per_second()`（16 条价目、按秒计价、`billing_on_failure` 语义），全仓 `rg` 只有  |
| PY-SUPPLY-01 | 供应链/半成品 | `pyengine/vendor/review-kit/` | `git status --porcelain -- pyengine` 显示 `?? pyengine/vendor/`；`pyengine/vendor/README.md:6-14,34` 自述为"作者本地项目逐字 |
| PY-API-01 | 网关/资源上限 | `pyengine/src/opensquilla/gateway/design.py:1399`、`gateway/memory_routes.py:37 | 三处 `raw = await request.body()` 无长度上限（同目录 `app.py:238+` 的 `request.json()` 亦无 Content-Length 预检）；上传路径 `uploads |
| SRV-01 | 部署阻断 | deploy/baota/requirements.txt:1-20、deploy/baota/install.sh:17、deploy/baota/whe | 逐条对账：fastapi 0.115.0→wheel 只有 0.159.1；starlette 0.38.6→1.9.0；pydantic 2.12.5→2.14.1；pydantic-core 2.41.5→2.50. |
| SRV-02 | 数据/迁移 | server/app/multitenant/db.py:386-411、migrations/005_quota_ledger_negative_cons | migrate() 只在 dialect=="sqlite" 时 PRAGMA foreign_key_check 并靠 BEGIN IMMEDIATE 回滚（db.py:386-411，注释 db.py:200-201 |
| SRV-03 | 可用性/可观测 | server/app/main.py:365-376、main.py:213-224、main.py:303-318、gateway/api.py:56-6 | health 仅 SELECT 1；PostgreSQL 分支只 logging.warning("站点层/市场层未迁移") 后 return（main.py:213-224）；auto_migrate=False 时  |
| SRV-04 | 连接/并发 | server/app/db.py:28-37、server/app/multitenant/db.py:309-320、main.py:510+535、ma | 每请求 connect() 新建 sqlite/PyMySQL 连接（无池）；每次建连执行 PRAGMA journal_mode=WAL（db.py:34、multitenant/db.py:319）。asset_do |
| SRV-05 | 备份/恢复 | deploy/baota/scripts/backup_db.py:16-24、deploy/baota/backup.sh:11、server/app/d | sqlite_path() 只接受 sqlite:/// 前缀，否则 ValueError("当前函数仅支持 sqlite:///绝对路径")；backup.sh 有 set -euo pipefail → 整条备份链失 |
| SRV-06 | 支付 | server/app/multitenant/wechat_pay.py:164-176、server/app/multitenant/payments.p | refund() 的 payload 只有 out_trade_no/amount/reason，没有微信 v3 必填的 out_refund_no（也不传 notify_url）；refund_via_channel  |
| SRV-07 | 配置/安全默认值 | deploy/baota/.env.example:1-33、server/app/config.py:61-67,94-97、deploy/portabl | 宝塔 .env.example 33 行里没有 MARGUERITE_ENV（portable 打包时才追加 MARGUERITE_ENV=staging）。production_mode() 只在显式 producti |
| SRV-08 | 安全/破坏性 | btpanel-mcp/btpanel_mcp/mcp_server.py:34-42,208-216,265-280、code_check.py:223- | baota_file_delete 只校验 path 非空就 api.delete_file(path)，无 confirm 门（对比 _h_exec 有 confirm_exec）；_is_exec_allowed 允 |
| SD-01 | 门禁可达性 / CI | `.github/workflows/ci.yml:31-34`、`ci.yml:54,120,209,298,351,423`、`ci.yml:409,4 | `on: push: branches: [master, main]` + `pull_request`；`git branch --show-current` = `muse-bridge`（`git branch  |
| SD-02 | 文档 vs 台账（数字漂移） | `README.md:14,118,388,412-415,426,428`；`scripts/gate-facts.json:56-81`；`script | 同一份 README：:14「the complete clean 50-check gate」、:118「dispatch has since grown to 50 checks」、:388「dispatches 6 |
| SD-03 | 门禁覆盖（完成档缺守卫） | `scripts/verify.sh:2338-2410`（--all）vs `:2214-2227`（--governance）、`:2283`（--co | `--all` 的调度表里没有 `check_build_disk`、`check_worktree_debt`、`check_cmd_line_endings`（这三个只在 `MODE_GOVERNANCE` 块 :2 |
| CA-01 | 供应链/可复现 | `skills/blender-skills/.git/config:6`、`skills/blender-skills/version.json:2` | `ls-files skills/blender-skills` = 0；目录是真 clone（remote `https://github.com/arjun988/blender-skills.git`），版本被本地 |
| CA-02 | 许可/合规 | `skills/codebuddy/`（170 目录）、根 `LICENSE:1-3` | 170 个技能目录中仅 6 个有 LICENSE（brand-guidelines/canvas-design/mcp-builder/skill-creator 为 Apache-2.0 LICENSE.txt，fbs |
| CA-03 | 供应链/依赖 | `deploy/baota/requirements.txt:1-20` 与 `deploy/baota/wheels/*.whl`（28 个，全部 tra | 20 条 pin 中 13 条无匹配 wheel：`fastapi==0.115.0`→仅有 0.159.1、`starlette==0.38.6`→1.9.0、`pydantic==2.12.5`→2.14.1、`py |
| CA-04 | 官网/发布面 | `website/download.html:59,72,85,105` | 四个绝对链接指向 `https://marguerite.gxggm.com/downloads/latest/`（Setup-x64.exe / x64.msi / MargueritePhone.apk / SHA2 |

### 4.1 P1 按主题归并（修复视角）

1. **构建/部署不可复现**：wheels 与 requirements 13 条版本不匹配 + sniffio 缺失（SRV-01/CA-03）；Download 页指向不存在的 downloads/latest（CA-04）；打包脚本默认把授权服务指向 127.0.0.1（GUI-04）；桌面信任根 kid 与服务端默认值不一致（GUI-03）；企业版桌面窗口 URL 缺 /control 前缀（GUI-01）。
2. **数据安全/一致性**：MySQL 迁移 DROP+重建非原子（SRV-02）；write_json_atomic 无 fsync（CST-06）；write_file/edit_file 非原子（CTL-06）；delete_file_permanent 缺根保护（CTL-07）；微信退款缺 out_refund_no 且在事务外调渠道（SRV-06）；MySQL 备份脚本直接失败（SRV-05）。
3. **可用性/稳定性**：90s 看门狗杀 600/900s 合法长工具（CRT-01，分报告原 CORE-CRT-01）；2 线程 runtime 承载全部对话（CRT-02）；RPC panic 无边界导致请求永不回包（CRT-03）；SSE 逐 chunk 有损 UTF-8 解码（CRT-04）；无 graceful shutdown（CRT-08）；ACP 无鉴权可直调工具（CRT-07）；pyengine studio 在 async 里同步跑 ffmpeg（PY-RT-01）；无上限 request.body（PY-API-01）；上传在事件循环里同步扫描 2GiB（SRV-10，P2）。
4. **门禁盲区**：core 集成测试 32/102（CTE-01）；pyengine 554/1348（PY-TEST-01）；CI 不覆盖 server 且 muse-bridge 不触发（SD-01）；--all 漏 4 个守卫（SD-03）；会话引用 17 例安全测试随未跟踪代码在门外（CTE-02）。
5. **无界增长/性能**：memory sweep 零调用（CST-02）；session_messages 无可用索引（CST-05）；usage_events 零索引（CST-07，P2）；schedule 全表 tick（CST-08，P2）；TUI 三处无上限（CTE-05，P2）；server.log 无轮转（SRV-11，P2）；uploads 无配额（SRV-19，P2）；compacted 表无 retention（PY-SES-01，P2）。
6. **半成品/未接线**：harness_evo（CST-03）、genui（CST-04）、session_refs（CTE-02）、team/group.rs 与 4 个零引用模块（BUR）、media_workflow/layered（CTL-09）、VIDEO_PRICING（PY-BILL-01）、workbench drama/office（SRV-13）、server 四块（SRV-12）、keyring（GUI 报告）、device_control（GUI-05）、webui 设置三面板缺 import（WEB-01）、编程模式演示壳（WEB-02）、草稿恢复常量门控（WEB-03）。
7. **供应链/许可**：codebuddy 3,453 文件无 SOURCE/NOTICE、根 LICENSE 为 MIT（CA-02）；blender-skills 611 文件是内嵌 clone 且被本地改版本（CA-01）；pyengine/vendor/review-kit 许可未确认且未跟踪（PY-SUPPLY-01）；real-embed 缺 ort 前置（CTE-03）。


## 5. 长期运行稳定性专项（按「跑三个月/一年会怎样」判）

| 风险类 | 结论 | 证据（ID/位置） | 说明 |
|---|---|---|---|
| 进程崩溃/abort | **有 P0** | CTL-01（helpers.rs:133）、CRT-03（server.rs:959）、CRT-04（llm.rs:2189） | 符号链接递归是进程级 abort；RPC panic 无边界会让单个请求永不回包；SSE 跨分片 UTF-8 可能让整轮终断。其余生产 panic 面很小。 |
| 卡死/超时失真 | **有 P1** | CRT-01（90s 看门狗 vs 600/900s 工具）、CRT-05（3s PROBE 超时用于全部 Python 代理）、CTL-04（disarm 后无超时等 EOF）、SRV-10（上传同步扫描）、PY-RT-01（async 里 ffmpeg 600s） | 长任务「在设计上活不过 90s」；一次拼接/上传即可冻结整个事件循环；伪超时 + 孤儿进程。 |
| 内存无界 | **有 P1/P2** | CST-02（memory sweep 零调用）、CTE-05（TUI terminal_lines/tools/problems）、WEB-04（ChatView 订阅不解除 + KeepAlive 12 < 23 key）、CTL-11（diff O(n·m)）、CRT-10（事件总线 dropped） | 会话越长越卡；24/7 桌面端累积订阅与消息闭包；记忆表只增不减。 |
| 磁盘无界 | **有 P1/P2** | PY-SES-01（sessions.db 0 VACUUM、compacted 无 retention）、CST-05（session_messages 无索引/无 retention）、CST-07（usage_events 零索引）、CST-08（schedule 全表）、SRV-11（server.log 无轮转）、SRV-19（uploads 无配额）、SRV-09（audit 90 天声明未实现） | 一年后备份/打开/查询线性退化；transcript 2GB 预算打满表现为「附件突然不可用」。 |
| 数据损坏 | **有 P1** | CST-06（write_json_atomic 无 fsync）、CTL-06（write_file/edit_file 非原子）、SRV-02（MySQL DROP+重建）、SRV-06（退款事务外） | 掉电可留 0 字节/半截；MySQL 迁移崩在窗口内站点永久起不来；退款可重复。 |
| 写闸门/持久化 | **有 P0** | CST-01（TUI 预检缺失，33 个落盘点失败且被吞） | 用户看到「一切正常」，重启回到旧值。 |
| 并发/锁 | **有 P1/P2** | CRT-02（2 线程 runtime）、SRV-04（每请求新连接 + 每次设 WAL）、CST-09（30 个 SQLite 打开点绕过写盘三件套，goal.db 无 busy_timeout、tiered_store 25ms）、PY-CTX-01（principal 默认 admin） | 多会话互相饿死；WAL pragma 争锁；busy_timeout=0 立即 SQLITE_BUSY；未来漏传 principal 即静默 admin。 |
| 恢复/重启 | **有 P1/P2** | CTL-08（Running→Interrupted，resume 只收 Paused）、SRV-03（health 只 SELECT 1）、SRV-05（MySQL 无备份）、CRT-08（无 graceful shutdown）、PY-RT-02（task 句柄丢弃） | 「7×24 续跑」实际不成立；监控被 200 骗过；重启/关机丢任务。 |
| 泄漏/资源 | **有 P1/P2** | PY-RT-02、WEB-04、CRT-08、GUI 托盘 Quit 绕过 drain（P2）、CTL-04 孤儿进程 | 长跑进程句柄/订阅/子进程累积。 |
| 安全默认值 | **有 P1** | SRV-07（生产默认不是 production）、SRV-08（btpanel delete/exec 可绕）、CTL-03（sandbox policy 模块不存在）、CTL-10（web client build 失败 fail-open）、GUI-03/04（授权 kid 不一致、release 可指本机） | 这些不是「理论漏洞」，是默认配置就能触发的运营风险。 |

**不属于缺陷的正面核实**（避免误报）：pyengine RPC 面完好（306 方法全有 handler）、WS 背压/上限、上传 MIME/sha256/限额、provider Retry-After/流→非流兜底、压缩先归档后删且行数不符即中止、迁移 ledger 回读、事件总线终态帧补送、侧车退避/熔断、CLI 22 路由三处同步（22==22）、webui 416 个 RPC 字面量 100% 命中 SUPPORTED_METHODS、64 路由/60 view 0 缺失组件。

## 6. 被埋没/半成品能力清单（「代码在，产品里没有」）

> 这一节是「漏做/做一半/被埋没」的核心证据。每条都给了「为什么说它没接线」的判据。

### 6.1 从未进入编译或从未被调用（最严重）
| 能力 | 规模 | 判据 | 影响 |
|---|---:|---|---|
| core/src/harness_evo/ | 1,442 行 | 全仓 rg "mod harness_evo" 零命中；lib.rs 无声明 | 演化闭环从未编译/测试，两份架构文档仍称真实路径 |
| core/src/genui/ | 1,357 行 | 生产引用仅注释；唯一实际引用是 cfg(test) 的 dsh_e2e | lib.rs 宣称「入渲染前必须过 genui::validate」不成立 |
| context/recipe.rs、harness/decision_reuse.rs、agent/capability_bench.rs、workflow/ralph.rs、model/omni_execution.rs | 3,855 行 | 主类型全仓 grep 只命中自身 | 已 pub mod、能编译、有单测，但零生产调用 |
| team/group.rs、cache/reconcile.rs、persona/love_cases.rs | 2,611 行 | 同上 | 群聊 6 条硬约束在真实 group.* RPC 上不生效 |
| tools/media_workflow.rs、tools/layered.rs | 1,706 行 | Rust 侧 0 调用方（media_workflow 仅 mod 声明） | 同一契约存在 Rust/TS/Python 三份平行实现，Rust 那份是死代码 |
| session_refs（5-6 文件 + 841 行测试 + 10 RPC） | ~1,500 行 | 全部未跟踪；webui/cli/gui/tui 零引用 | 干净 clone 没这能力；10 个 RPC 对任何客户端可达 = 纯攻击面 |
| pyengine engine/pricing.py VIDEO_PRICING | 16 条价目 | 全仓仅定义处 3 处命中 | 与 studio_budget 形成第三套价源，账单口径可能不一致 |

### 6.2 有实现但无入口/无路由/无面板
- server：script_batch(151)、repo_wiki(250)、harness(≈280)、multitenant/quality.py(96) 非测试引用 0，main.py 的 include_router 清单也没有（SRV-12）。
- workbench：drama/（794 行 + 227 行测试）、office/（4 模块 + 142 行测试）无 /api/drama /api/office 路由，SPA registry 14 个面板无对应项，却随包发布（SRV-13）。
- webui：SandboxView（362 行 + 4 测试）无路由；3 个 .vue 零引用；设置→高级三块 UI 因缺 import 永久空白（WEB-01）；编程模式 Run/Test 是演示壳（WEB-02）；草稿恢复用常量门控，永不触发（WEB-03）。
- gui：device_control.rs 1,225 行未编译未注册（GUI-05）；mcp_oauth_keyring 四命令骨架未接（L-06）；mallow_pet 窗口 URL 缺 /control（GUI-01）。
- pyengine：51 个网关方法在 Rust 网关下不可达（sandbox.tokens.*、plugin.approval.* 等）；MAIN cron 目标在 _resolve_session_key 抛 NotImplementedError（L-07）。
- core：插件原生通道 entry/activation/dispose/permissions 只有 schema 无执行器（21 份清单全 declarative-only）；collab/插件钩子/HitCache/task_queue/mcp::server 无生产入口（CST-10 P2）。
- 技能：12 份 SKILL.md 永久不可加载（缺 name/frontmatter）；96 个同名被静默丢弃（大量 .claude/.cursor 镜像）；12 个同名双份且内容不同（CA-05/06/07）。

### 6.3 文档宣称 vs 代码事实（抽样 30 条，选最硬的）
- README:338 宣称「是 MCP 服务器」，而 core/src/mcp/server.rs:1-7 明写「仅供测试、生产不启动、不能宣称」，McpServer::new 只在 cfg(test)。
- README:207 「expert (48 roles)」 vs expertise.rs:102 实际 20 条（2.4 倍虚高）。
- README 同页 50/57/63 三个门禁计数（gate-facts 单源=63）；38 vs 45 ignored；webui 5700/10/605 vs 7080/0/735 文件。
- docs/cli-reference.md 仍 v0.1.5，只覆盖 13/22 子命令；README 写 21 个子命令、清单只列 20（漏 ledger/mouse）。
- marguerite browser --help 打到 program.rs 的 _ 分支，打印「未知子命令」后 exit(0)——报错却成功退出；--help 总表却列着 browser。
- open-problem-board-2026-11-30 抽查 10 条：仍成立 2（P-14/P-23）、被代码推翻 5（P-15/P-18/P-19/P-20/P-35）、状态过期 2（P-03/P-37）、待验证 1（P-39）；文件 :22 写「30 项」实际 39 行。

## 7. 门禁、文档与仓库质量

### 7.1 门禁本身
- 正面：verify.sh 的 run_check 取真实退出码；run_tests 强制要求 test result: 汇总；SKIP→UNVERIFIED→exit 1；NOT_RUN 阻断；stamp 记录 MODE/STARTED/HEAD/WORKTREE_DIRTY + 逐项 rc；单例锁；--fast 明确写「只能支撑可提交」。
- **但完成档覆盖不全**：core 集成测试只跑 4 个（+1 条件），102 个 test 函数中 70 个从不执行（CTE-01）；pyengine 只跑 554/1348（41%）（PY-TEST-01）；--all 不含 build_disk/worktree_debt/cmd_line_endings/film_continuity（SD-03）；CI 不跑 server，且只对 master/main 触发（SD-01）。
- **当前树没有全量全绿证据**：11-29 release 全绿对应 HEAD 406e4e4b（230 处未提交）；当前树是 55c28b78（715 处未提交）；12-04 22:12 的 --all --clean 未留下 SUMMARY（分项日志止于 22:57）；verify-stamp 最新只是 workbench 档 3 项。
- **断言强度门禁只覆盖未提交改动**；allowlist 37 条由会话 lead 自批；测试基线只比 3 个整数（SD-02/P2）。
- 结论：门禁骨架可信，覆盖与执行不可信。不能把「verify.sh 全绿」当成「所有能力都没坏」。

### 7.2 仓库卫生（可量化）
- tracked 461.4 MB；1,032 个 tracked 生成物（767 个 docs/design benchmark 结果、90 个 bench 产物、85 WAL + 85 SHM、4 log、1 zip）；45 个 >1MB 文件共 181.6 MB，其中 ML 模型 71.7 MB（lgbm_main.bin 37.8MB、model.onnx 22.8MB、svd.pkl 7.6MB）。
- 28 个 wheel 随包入库、20 个 tracked 上传文件、根目录 20+ 个 verify-*.log / .zwork 脚本；114 个空文件里 1 个是真缺陷（bench/tasks/01-refactor.json 0 字节，bench/run.py:602 json.loads 会崩），其余是 __init__.py/空资源。
- docs/design 1,163 条未跟踪（占全仓 84%）；docs/audit 有 595/527 KB 单文件；55 份文档含作者本机路径 D:\Downloads\Marguerite。
- skills/blender-skills 611 个文件是内嵌 git clone（git ls-files=0），本地把版本改成 1.4.0-marguerite；skills/codebuddy 3,453 文件仅 6 个 LICENSE、0 个 SOURCE/NOTICE，根 LICENSE 是 MIT。
- 结论：仓库体积/许可/可复现性已经是运营问题，不只是洁癖。

### 7.3 已承认的问题台账
- docs/design/open-problem-board-2026-11-30.md 列了 39 条公开未完成项（P-01..P-39）+ 10 条不可公开类别；implementation-inventory 盘点 185 份设计稿：56 已实现、107 可实现、22 被外部条件卡住。
- 这是一份高质量的诚实资产，但基准是旧 HEAD e6b8157d；本次抽查显示约一半状态已过期或被代码推翻。建议把「当前版本 open-problem 台账」作为发布前必更文档。

## 8. 未覆盖边界（必须与结论一起读）

1. **机器覆盖 100%，人工深/中读仅 7.9%**：deep 278 + medium 896 = 1,174 / 14,848；其余 12,959 为 scan-only，607 为二进制/生成物未读。分项数字见 §2。
2. **未读的高风险区**（各分报告 §7 已逐项声明）：pyengine rpc_sessions.py（340KB）、engine agent 主循环、sandbox/backend/windows_default_*；server guardian/（约 6,700 行）；mobile 72 个 .kt（Net/Ws/Rpc/BridgeService）；installer 15 个 C#/XAML 的其余部分；workbench 31 个 tsx 的前端→后端路由；gui device_control.rs（未编译，只按文件头判断）；core TUI 10,060 行中约 900 行 medium。
3. **未执行任何验证**：没有跑 cargo/npm/pytest/verify.sh/e2e/构建/官网检查；所有「会影响运行」的判断是静态证据，P0-2/P1 的触达面需要按分报告的最小步骤实测。P0 证伪已做静态复核，但不等同于运行期复现。
4. **清单外资产**：third_party 176,794 文件/13.5 GB、deliverables 5,668 文件/678 MB、node_modules/target/ignored artifacts 未审计；skills/blender-skills 611 文件是清单发现后补记的，未逐个读。
5. **移动树**：审计期间有其他会话持续写（12/5 06:09-06:11 仍有新改动），行号可能漂移；所有结论对应 2026-12-05 06:00-08:30 PT 的快照。
6. **未做网络/真机/视觉判断**：官网链接只做静态扫描；品牌外观、安装包 UI、移动端真机行为未验证；CI 是否有历史运行记录无法从本地仓库证明。

## 9. 修复与验证路线（本阶段不改代码，按 ROI 排序）

### Phase 0 — 阻断项（先做，1-2 天）
1. CTL-01 walk_files：不跟随 symlink + max_depth/max_files + 根内校验 + link->. 回归用例。
2. CST-01 TUI 预检：所有 bin 统一 ensure_ready；write_permit 失败限流告警；加「所有 main 必须调预检」门禁。
3. 冻结快照：记录 HEAD + 工作树哈希 + 构建产物哈希（不要求 commit），后续修复都从这个快照可比对。

### Phase 1 — P1 中的「上线即炸」组（按依赖顺序）
1. 构建/部署：按 wheels 实际版本重写 deploy/baota/requirements.txt（或重新 pip download）；补 sniffio/segno/PyMySQL/tzdata；把 requirements↔wheels 对账脚本化进 gate（SRV-01/CA-03）。
2. 数据：MySQL 迁移改原子方案（禁 DROP+重建或影子表切换）+ 迁移前快照；MySQL 备份加 mysqldump 分支；health 加真实表/版本/磁盘检查（SRV-02/03/05）。
3. 支付：退款补 out_refund_no（唯一键）+ 先落「处理中」再调渠道（SRV-06）。
4. 配置默认值：宝塔 .env.example 写 MARGUERITE_ENV=production；公网域名 + 非 production 启动即 error/health 降级（SRV-07）。
5. 桌面：mallow_pet URL 加 /control；upgrade_backup_info 进 ACL；授权 kid 对齐；打包脚本禁止默认回环授权地址（GUI-01..04）。
6. 门禁：CI 加 muse-bridge/所有分支触发 + server job；把 cli_bench/read_only_cli/budget_ledger/auto_expand/capability_contract 接入 --all；--all 补 4 个守卫；pyengine 增 test_engine/test_session 门禁（CTE-01/PY-TEST-01/SD-01/03）。

### Phase 2 — 长跑稳定性
- 90s 看门狗改为「工具执行期间发心跳/续期」，或按工具声明的 timeout 动态放宽（CRT-01）。
- 单开对话 runtime 或把同步 SQLite/磁盘段移出 2 线程 runtime（CRT-02）；RPC 处理器加 catch_unwind + 一定回包（CRT-03）；SSE 改字节级缓冲再解码（CRT-04）；axum 挂 graceful shutdown + 信号处理（CRT-08）；/ws 加限流（CRT-12）；ACP 加鉴权/令牌（CRT-07）。
- pyengine：studio 全部 to_thread；request.body 加 MaxBodySize；上传先看 Content-Length；task 句柄集中持有（PY-RT-01/02/API-01）。
- 数据：session_messages 加 (session_id,id) 索引；usage_events 加索引；schedule 只查未触发；compacted_transcript 加 retention；sessions.db 开 auto_vacuum/incremental_vacuum；write_json_atomic 加 sync_all + 父目录 fsync（CST-05/06/07/08、PY-SES-01）。
- 前端：ChatView 订阅在驱逐/卸载时解除；TUI 三处加环形上限；终端/聊天面板改增量渲染（WEB-04、CTE-04/05）。

### Phase 3 — 未接线能力逐个裁决（wire or delete）
- 每个 §6 条目二选一：接线（补路由/面板/命令/测试并进门禁）或删除/移到 legacy 并在文档写明「未落地」。优先级：session_refs（安全面）> team/group（群聊约束）> genui（安全闸门）> harness_evo > media_workflow > workbench drama/office > server 四块 > VIDEO_PRICING > keyring/device_control。
- 同时修文档数字：README 50/57/63、expert 48 vs 20、MCP server 宣称、cli-reference 版本/命令数、open-problem 台账。

### 验证口令（修完后必须）
- bash scripts/verify.sh --clean --all（发版加 --release），保留输出与 stamp；任何 [FAIL]/[SKIP]/[NOT_RUN] 都不算全绿。
- 针对性回归：link->. 的 find_files；TUI 发一句话后检查 context 台账是否落盘；main-target cron；退款重复回调；MySQL 迁移中断恢复；上传 2GiB 不阻塞 health；24h 长跑内存/磁盘曲线。
- 本次审计**没有**产生任何修复，因而也**没有**任何「已修复/已完成」声明。

## 10. 附录：证据索引

- 分报告（12 份）：reports/core-runtime.md、core-tools-safety.md、core-state.md、core-tests-examples.md、gui.md、webui.md、pyengine.md、server-stack.md、scripts-docs.md、content-assets.md、buried-capability.md、p0-verification.md
- 机器台账：file-ledger.csv（14,848 行）、machine-pass.jsonl（每文件标记）、tracked.txt、untracked.txt
- 发现索引：FINDINGS.csv（251 条，含 area/orig_id/severity/location/evidence/verdict）、findings-final.json
- 方法与任务书：BRIEF.md、scopes/*.txt（每个审计员的精确文件清单）
- 原始证据：worktree.diff（审计时的 4.6 MB 未提交 diff，只读导出）
- 审计者独立核查记录：findings-lead.md（Lead 自己的 L-01..L-17；正文 §6.2 的 L-06/L-07 即出自这里）、p0-verification.md（V1..V8 verdict）

> 本报告的所有「已确认」均为**静态证据 + 独立复核**；任何需要运行期才能定的结论都标了「待验证」并给了最小验证步骤。不要把本报告的 P1 数量当成「必须一次修完」——按 §9 的依赖顺序做，先让树可构建、可验证，再谈收敛。
