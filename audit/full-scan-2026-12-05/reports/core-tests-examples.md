# core/tests · core/examples · core/Cargo.toml · tui/ 审计报告

> 审计范围文件：`audit/full-scan-2026-12-05/scopes/core-tests-examples.txt`（35 条）
> 审计方式：只读。未运行 cargo/npm/pytest/verify.sh，未改任何仓库文件（本报告除外），未 kill 进程。
> 实测时间：2026-12-05；分支 `muse-bridge`，HEAD `55c28b78`。

## 1. 范围与方法

### 1.1 规模与覆盖档位

| 档位 | 文件数 | 说明 |
|---|---|---|
| **deep**（逐行读完） | **35 / 35** | scope 内每个文件都完整读过（含 4 个 Node 夹具） |
| medium（读结构/关键段） | 0（scope 内） | 越界补充阅读见 §1.3 |
| scan-only（仅机器扫描） | 0（scope 内） | — |
| 未读 | 0 | — |

- 行数合计 **6,110 行**（wc -l 口径逐文件实测）：core/tests 20 个测试文件 **4,815 行**、core/examples 8 个示例 **977 行**、core/tests/fixtures 4 个 Node 夹具 **72 行**、core/Cargo.toml 200 行、tui/Cargo.toml 8 行、tui/src/main.rs 38 行。
- 口径校正：BRIEF 写「core/tests（24 个集成测试）」，实测为 **20 个集成测试二进制 / 102 个 test 函数**（含 6 个 `#[ignore]`）。本报告按实测计数。
- 类型分布：19 个 Rust 集成测试 + 1 个未跟踪新测试；8 个 example（可执行）；2 个 Cargo.toml；tui 仅 46 行（真正 TUI 在 `core/src/tui`，10,060 行）。

### 1.2 检索手法

1. 逐行 `read` 全部 35 个 scope 文件（无抽样）。
2. `grep`（ripgrep 全盘，含未跟踪文件）查 `#[ignore]`/`should_panic`/`unwrap`/`expect`/`panic!`/`spawn_blocking`/`Config::config_dir()`/`session_refs`/`entry`/`jieba`/`sqlite_vec`。
3. `git ls-files` / `git status --porcelain --untracked-files=all` / `git diff` / `git log`（只读）核对跟踪状态与未提交改动。
4. 交叉验证门禁：`scripts/verify.sh`（145-320、2240-2400 行）里测试/示例/clippy 的真实执行行。
5. 用 `Measure-Object`/`Select-String` 统计 test/ignore 属性（精确到行首属性，避免把注释里的 `#[ignore]` 计入）。

### 1.3 越界补充阅读（为回答「tui 专项」，不计入 scope 覆盖）

medium：`core/src/tui/workbench/mod.rs`（主循环/装配 700-870）、`core/src/tui/workbench/state.rs`（320-560、940-1190）、`core/src/tui/chat.rs`（20-220）、`core/src/tui/workbench/region/main.rs`、`core/src/tui/workbench/history.rs`（1-45）、`scripts/verify.sh`、`core/src/persistence/config.rs`（890-990）、`core/src/guard/elevated.rs`（1-58、60-150、200-259）、`core/src/gateway/{methods.rs,protocol.rs,chat_turn_recovery.rs,chat_memory_hooks.rs}`、`core/src/model/{selector.rs,registry.rs}`、`core/src/sandbox/mod.rs`、`core/src/plugins/manifest.rs`（局部）。
`core/src/tui` 共 10,060 行，只读了运行期关键路径（约 900 行），**不声称逐行审计**。

### 1.4 scope 未提交改动（只读实测）

`git status --porcelain --untracked-files=all -- core/Cargo.toml core/examples core/tests core/src/gateway/session_refs tui`：

- `M core/Cargo.toml`（+14 行：新增 `jieba-rs`、`sqlite-vec` 两个依赖，`git diff` 实测）
- `M Cargo.lock`（202,514 → 208,886 字节；`.gitattributes` 里 `Cargo.lock -diff` 使 diff 不可见）
- `?? core/tests/session_refs_v1.rs`（841 行，**未跟踪**）
- `?? core/src/gateway/session_refs/{mod,model,parser/mod,rpc,store}.rs`（5 个**未跟踪**模块）
- `M core/src/gateway/methods.rs`、`M core/src/gateway/protocol.rs`（session_refs 的 10 个方法注册在这两个跟踪文件里）
- `M core/src/memory/mod.rs`、`?? core/src/memory/{bench27a,curve,importance,memstore,migrate,retrieval,schema,segment,vector}.rs`（依赖的消费方，属 memory scope，此处仅作依赖存在性证据）

---

## 2. 结论摘要（≤10 条）

1. **本 scope 无 P0**。测试代码本身没有能直接造成崩溃/数据损坏/安全事故的缺陷；风险集中在「验证不执行」与「示例/长跑副作用」。
2. **P1 共 3 条**，核心是门禁覆盖与「未提交的安全能力」：
   - 统一门禁 `verify.sh` 的 `core 集成测试` 只跑 **4 个**（+1 条件）测试二进制，**102 个 test 函数中 70 个从不执行**（其中 64 个是"可执行但没人跑"，6 个 `#[ignore]`）。整个 CLI JSON 契约套件（13 例）、进程重启恢复套件、会话引用安全套件、能力选择套件都不在门禁内。
   - `session_refs`（10 个 RPC 方法 + 5 个新模块 + 841 行安全测试）**整块未跟踪**：干净 clone 没有它，CI 永远看不到这 17 个用例；同时 `webui/`、`core/src/cli/`、`gui/` 对它**零引用**（无任何客户端），属"实现完但没人能用"。
   - `real-embed` feature 的前置依赖（`ort` + `tls-rustls`）只写在注释里，Cargo.toml 里没有；开启该 feature 的构建不可信，而默认路径静默走哈希嵌入。
3. **测试质量本身是双峰的**：写出来的用例大多很硬（精确错误码、篡改检测、授权矩阵、进程级重启、panic/abort 收口都真断言）；问题在**执行覆盖**（谁跑它们）与少数伪测试（`e2e_dual_model_plan` 什么都没验）。
4. **TUI 有两个可累积的长跑问题**：状态里 `terminal_lines`/`tools`/`problems` 无上限，且聊天面板与终端面板**每帧全量重建/克隆**（主循环最少 5 帧/秒、空闲也重绘）→ 会话越长帧成本越高、内存只增不减。
5. **examples 是可运行风险面**：`nl_drive` 中途失败会把 `bypass` 提权**持久化**在 `elevated-mode.json` 且不清除；`media_edit_demo` 的用法注释让人把 `CARGO_TARGET_DIR` 指到 E 盘（与本仓 drive-policy 守卫直接冲突）；两个 example 自述「跑完即删/验证后可删」却仍在版本库。
6. **6 个 `#[ignore]` 真实端到端测试（生视频/Manim/录放/11k KB/repo map）没有任何脚本会带 `--ignored` 运行**；`animation_pipelines_e2e` 还在缺依赖时 `return`（跳过即绿），"真出片"声明无自动证据。
7. **插件系统的原生通道（entry/activation/dispose/permissions）只有 schema 与校验，没有执行点**；21 份清单全部 declarative-only，测试把这一事实钉死（`plugin_manifest_gate.rs:151`）。
8. **测试隔离靠 thread-local 的 `Config` 覆盖**，而网关有 35 处 `spawn_blocking` + 53 处 `Config::config_dir()`；闭包内取目录即逃逸到真实 `~/.marguerite`（作者已在 `chat.rs:2590` 注明该机制）。
9. **tui/ 是空壳**（46 行），真正 10,060 行 TUI 全在 `core/`，`marguerite-core` 因此无条件携带 ratatui/crossterm/ab_glyph —— CLI 二进制与 TUI 无法分离。
10. 文档漂移若干：`third_party_integration.rs` 说"4/5 技能是 0 字节桩"（实际 5 个全非空）、`plugin_patch_gate.rs` 说"仓库无 patch 文件"（实际已有 1 个）、`tui_frame.rs` 说"不读真实状态目录"（实际读 models.json/history）。

---

## 3. 发现清单

> 按 P0 > P1 > P2 > P3 排序；同一问题不重复计数。P0 = 0 条。

| ID | 严重度 | 类别 | 位置 | 证据 | 对长期运行的影响 | 建议修复 |
|---|---|---|---|---|---|---|
| CORE-TE-01 | **P1** | 门禁覆盖缺口（宣称 vs 事实） | `scripts/verify.sh:269-288`（`check_core_integration_tests`）、`scripts/verify.sh:239` | 门禁只跑 `e2e plugin_manifest_gate plugin_patch_gate tui_model_panel`（:273）+ 条件性的 `third_party_integration`（:277-287）；`--lib` 只跑单元测试（:239）。实测 20 个集成测试二进制、102 个 test 函数，门禁可达 32 个；**70 个从不执行**（含 6 个 `#[ignore]`）。被排除的包括 `cli_bench`（13 例 CLI JSON 契约）、`read_only_cli`（5 例"不写预检文件"）、`chat_turn_panic`（5 例 panic/abort 收口）、`process_turn_resume`（3 例进程级重启恢复）、`capability_selection`（1 例真实 `chat.send`+MCP 装配）、`session_refs_v1`（17 例安全）、`auto_expand`/`budget_ledger`/`capability_contract` 等 | `bash scripts/verify.sh --clean --all` 全绿也不代表 CLI 契约、网关、重启恢复、安全边界没坏；单次重构就能静默打断这些能力而不被任何门禁发现 | 至少把 `cli_bench`+`read_only_cli`+`budget_ledger`+`auto_expand`+`capability_contract` 接入（都是离线、确定性、秒级）；`chat_turn_panic` 与 `process_turn_resume` 用独立 target 名接入并标注耗时；`session_refs_v1` 随代码提交后再接 |
| CORE-TE-02 | **P1** | 半成品/未接线 + 未提交 | `core/tests/session_refs_v1.rs`（`??` 未跟踪）、`core/src/gateway/session_refs/*`（5 文件 `??`）、`core/src/gateway/protocol.rs:112-121`、`methods.rs:508-517 / 979-980 / 3075-3076 / 4173-4174` | 10 个 `session_refs.*` 方法同时出现在 `SUPPORTED_METHODS`（protocol.rs:112-121）、`RUST_FIRST_METHODS`（methods.rs:508-517）与三处 dispatch 臂；实现与测试全部未跟踪（需提交才进 CI）。客户端侧：`webui` 0 命中、`core/src/cli` 0 命中、`gui` 0 命中 | 干净 clone / CI 完全没有这个能力与该 17 例安全测试；本机"全绿"与可发布状态脱节。功能无人调用 = 纯维护成本 + 攻击面（10 个 RPC 方法对任何 RPC 客户端可达） | 二选一：① 提交模块+测试并补一个真实客户端（webui 面板或 CLI 子命令）；② 移出工作树，明确"仅 RPC 预留"。在此之前不要把它算进"已实现" |
| CORE-TE-03 | **P1** | 声明了但前置未落地（待验证构建） | `core/Cargo.toml:196-200` | `real-embed = ["dep:fastembed"]`，但注释自述「必须额外写 `ort = { version = "=2.0.0-rc.13", optional = true, features = ["tls-rustls"] }` 并在 real-embed 里加 `dep:ort`（见交付说明）」；全文无 `ort` 依赖行（`git grep "\bort\b" -- core/Cargo.toml` 只命中注释） | 开启 `--features real-embed` 的构建/运行不可信；默认关闭时 `EmbeddingProvider` 静默走哈希向量，用户以为在用语义检索。属"文档宣称但代码没有" | 补 `ort` 依赖与 `dep:ort`，或把该 feature 从 Cargo.toml 删除并写明"未实现"；验证方法：干净 target 下 `cargo build -p marguerite-core --features real-embed`（本审计禁跑） |
| CORE-TE-04 | **P2** | 长跑性能（每帧 O(n) 全量重建） | `core/src/tui/chat.rs:124-178,193-196,201`、`core/src/tui/workbench/region/main.rs:149`、`core/src/tui/workbench/mod.rs:786-812` | 主循环无条件下每轮 `terminal.draw`（mod.rs:793），空闲时靠 `event::poll(200ms)` 保活 → ≥5 FPS 永久重绘（mod.rs:795）；聊天面板每帧把**全部消息**重新拼成 `Vec<Line>` 并逐行 `format!` 分配（chat.rs:126-178），随后再算一遍 `content_height()`（:201）；终端面板每帧 `state.terminal_lines.clone()`（region/main.rs:149） | 会话越长（尤其带 thinking/工具输出）单帧成本线性上升，空闲也持续吃 CPU；与 CORE-TE-05 的无界增长叠加后，长跑工作台会越来越卡直至不可用 | 缓存 `Vec<Line>`（脏标记增量重建）；终端面板用 `Paragraph` 的切片视图（`iter().skip(offset)`）而不是 `.clone()`；无事件时跳过 `draw`（或把 tick 降到 1s） |
| CORE-TE-05 | **P2** | 无界内存增长 + 死状态 | `core/src/tui/workbench/state.rs:452,466,468,973,986,1082` | `terminal_lines: Vec<Line<'static>>`（:452）在 `:986` 逐行 push，无任何上限；`tools: Vec<ToolCallEntry>`（:466）在 `:973/:992` push 无上限；`problems`（:454）在 `:1082` push 无上限且**全仓无读取点**（`grep "\.problems"` 仅命中写入处）。对照：`events` 有 500 上限（:946），`deploy.runs` 20、`collab.log` 200 都有上限 | 一个 `cargo build` 级别的终端输出即可 push 上万行并永久保留；长开会话内存单调增长；错误只进内存永不可见（用户看不到问题列表，等于该面板不存在） | 给 `terminal_lines`/`tools`/`problems` 加环形上限（如 2,000/500/200，与 events 同款），或把 problems 接到侧栏/状态栏渲染 |
| CORE-TE-06 | **P2** | 真实端到端永远不执行 + 跳过即绿 | `core/tests/animation_pipelines_e2e.rs:172,248,305`（3 个 `#[ignore]`）、`:190-193,260-263,311-315`（缺依赖 `return`）；`kb_shard_benchmark.rs:14`；`macro_live.rs:60`；`repo_map_live.rs:12` | 全仓脚本 0 处 `--ignored`（`git grep --ignored -- scripts` 只命中 allowlist 说明文字与 verify.sh 的 gitignore 注释）；`animation_pipelines_e2e` 三个用例在缺 Chromium/ffmpeg/ffprobe/Manim 时 `report_skip(...); return;` → 测试记绿 | `web_video`/`code_video`/`manim_video` 三条"代码生视频"链路的"真出片"声明、`macro` 录放、11k KB 延迟、repo map 预算全部只有人工口述证据；长期运行中 ffmpeg/Chromium 悄然损坏不会被发现 | 在 `verify.sh` 加一个显式的 `--evidence` 档（或 `--slow`）跑 `--ignored` 并允许 FAIL；把 `report_skip` 改成"打印 SKIP 并 `panic!` 之外的显式失败"（至少在 `--evidence` 档失败） |
| CORE-TE-07 | **P2** | 仓库卫生/不可复现示例 | `core/examples/d4_migration_probe.rs:1`；`core/examples/verify_wire_live.rs:1,17-21,131` | 前者首行自述「一次性探针（**跑完即删**，不属于仓库）」，后者首行自述「临时交付物，验证后可删」；两者均被 `git ls-files` 跟踪。`verify_wire_live` 硬编码第三方中转端点 `https://api.apigoto.com/v1` 与模型名 `gpt-6-astra`（:17-21、:131），并从 `APIGOTO_KEY` 环境变量取密钥（:20 `expect`，未设置即 panic） | 仓库里长期留着"作者自用探针"，新人 `cargo run --example` 会拿到 panic 或发起对陌生第三方的网络请求；`d4_migration_probe` 还依赖 `ShortTermMemory` 的内部列名（`search_text`、`tokenizer_version`），迁移实现一改即 `expect` 崩溃 | 删除这两个 example，或移入 `docs/` 的取证附录（不作为 example 编译）；至少把 vendor 端点改为环境变量注入 |
| CORE-TE-08 | **P2** | 示例写入持久化安全状态且错误路径不清除 | `core/examples/nl_drive.rs:21,85`；`core/src/guard/elevated.rs:13,20-22,29,132-147,217-253` | `nl_drive` 在开头 `elevated::global().set(&session, Some("bypass"))`（:21），只在 main 成功返回前 `set(..., None)`（:85）；中间任一 `?`（`Config::load`、`runtime.init`、模型 JSON 解析、命令白名单校验 :56-58）都会提前 return，跳过清理。`bypass` 语义是「跳过人工确认」（elevated.rs:13），且生产单例**落盘**到 `Config::config_dir()/elevated-mode.json`（:20-22、:227-228），跨重启保留 | 任何人跑一次失败的 `nl_drive`，`agent:main:cli:nl-six` 这个 session key 就长期处于免审批状态（示例还顺手 `startup_preflight()` + `Config::load()` 读写真实用户目录 :19-20） | 用 RAII guard（Drop 里清除）或在示例开头设 `permissions.default_mode=off`；示例应使用 `Config::set_config_dir_override` 指向临时目录 |
| CORE-TE-09 | **P2** | 示例指引与本仓治理守卫冲突 | `core/examples/media_edit_demo.rs:6-9` | 注释给出 `$env:CARGO_TARGET_DIR='E:\marguerite-media-edit-target'`（:8），并写"target 必须在 E 盘，见仓库约束"。而 AGENTS.md §8 / `check_drive_policy` 的既有结论是"E 盘硬件层读不返回"，明令禁止把 `CARGO_TARGET_DIR`/产物/缓存默认指向 E；`scripts/gate-guard-manifest.json` 里 `check_drive_policy` 即为此守卫 | 贡献者照做会把编译缓存放到一台"读会挂死"的盘上，表现为 cargo 卡死；该 example 还直接 `Command::new("ffmpeg")`（:30、:103）而非仓库统一的 `ffmpeg_bin::resolve`，在没有 PATH ffmpeg 的机器上直接 panic | 删掉 E 盘那句，改用 `target/` 或说明"大产物请用本机快盘"；ffmpeg 走 `ffmpeg_bin::resolve` 并给出可操作错误 |
| CORE-TE-10 | **P2** | 测试隔离机制脆弱（可能污染真实用户目录） | `core/src/persistence/mod.rs:13-14`；`core/src/gateway/chat.rs:2590-2591`；`core/tests/capability_selection.rs:189` | `OVERRIDE_CONFIG_DIR` 是 **thread_local RefCell**（mod.rs:13-14），而 `Config::config_dir()` 在网关有 **53 处**调用（`chat.rs:3748` sessions.db、`chat_turn_recovery.rs:295` turn-checkpoints.db 等）；网关另有 **35 处** `spawn_blocking`。作者已在 `chat.rs:2590-2591` 写明「开关必须在进入 spawn_blocking 之前读……在闭包里读会读不到测试的目录覆盖（实测开关恒 false）」 | 任何"在闭包里取 `Config::config_dir()`"的新代码都会让隔离用例写到开发者真实 `~/.marguerite`（sessions.db / turn-checkpoints.db / hooks jsonl），造成测试互相污染、真机数据被写脏 | 待验证：跑 `cargo test -p marguerite-core --test capability_selection` 时用 Procmon 监视 `%LOCALAPPDATA%/Marguerite` 写入；修法：把 config/data 根改为显式注入（结构体字段）而非 thread-local 旁路 |
| CORE-TE-11 | **P2** | 能力只有 schema、没有执行点 | `core/src/plugins/manifest.rs:779,830`；`core/tests/plugin_manifest_gate.rs:151-167,372-375` | `entry` 只被 `is_declarative_only()`（:779）与 `hot_without_entry` 校验（:830）引用，**全仓无任何"按 entry 启动进程/加载 dylib"的代码**（`grep "\.entry\b"` 在 core/src/plugins 只命中映射/校验/测试）；`plugins/manifests` 实测 21 份、0 份声明 `entry`（`grep '"entry"' plugins/manifests` = 0）；测试把"全部 declarative-only""interface 0 份"钉死 | 所谓插件系统目前只有清单+钩子声明；用户/第三方写的 `entry` 插件永远不会被启动。长期看是"看起来有、实际不能用"的典型被埋没能力 | 要么实现 entry 进程宿主（超时/沙箱/退出回收），要么在 docs 与 gateway 能力清单里明确"v1 仅声明式"，避免外部按 schema 写插件 |
| CORE-TE-12 | **P2** | 构建链从纯 Rust 变为需要 C 工具链（待验证） | `core/Cargo.toml:90-103`；`Cargo.lock`（M，+6.3KB） | 新增 `jieba-rs 0.7`（纯 Rust）与 `sqlite-vec 0.1.9`；注释自述后者「crate 内嵌单文件 C 源、build.rs 经 cc 静态链接（SQLITE_CORE）」——而本仓 `rusqlite` 用 `features=["bundled"]`（:28）也在编 sqlite3.c，同一进程两处 sqlite3 符号共存。两者消费方是未跟踪的 `core/src/memory/{segment,vector,schema}.rs` | 干净机器（无 MSVC C 工具链 / 无 cc）构建会失败；两个 sqlite3 编译单元共存（`sqlite3_auto_extension` 注册 + bundled）在 MSVC 下可能重复符号或版本错配。注释承诺的「零额外 native 依赖」只对**产物分发**成立，对**构建机**不成立 | 待验证：① 干净 target 下 `cargo build -p marguerite-core`；② `cargo tree -i sqlite-vec` 与 `cargo tree -d sqlite3-sys`；③ docs/agents/02 补"C 工具链前提"；若不可接受，改纯 Rust 向量路 |
| CORE-TE-13 | **P3** | 伪断言（性能用例可能"因坏而快"） | `core/tests/perf.rs:31,34,50,83,89` | `run_chain` 对被测三件事全部 `let _ = ...`（classify :31、guard.check :34、ltm.search :50）—— 任一路径返回 Err 都被丢弃，测试仍然计时并通过；`avg_ms = total.as_millis() / ITERATIONS`（:83）是整数毫秒除法，总耗时 <200ms 时恒为 0，50ms 预算形同虚设（:18） | 性能基线不可信：真实链路退化/报错时该用例反而更容易绿；"<50ms"这条对外声明没有有效证据 | 断言三路 `is_ok()`（或至少 `unwrap`），用 `as_secs_f64()*1000.0/ITERS` 取浮点均值，并对 `worst` 设上限 |
| CORE-TE-14 | **P3** | 伪测试 + 固定 sleep 判据 | `core/tests/e2e.rs:106-122,145-149` | `e2e_dual_model_plan` 注释自认「parse_plan 为私有函数，这里用 Plan 结构验证契约」，实际只断言 `resp.model == "planner"`（:117）并构造三个枚举值（:119-121）—— 计划解析一行未测；`e2e_task_queue_background` 用固定 `sleep(300ms)` 后 `handle.abort()` 再断言 `Done`（:145-149） | "双模型计划闭环"是虚假覆盖；任务队列用例在负载高的机器上（300ms 内 worker 未完成）会随机红，属 flaky | 删除或补真实断言（把 parse_plan 提为 `pub(crate)` 后测它）；队列用例改为轮询 `get()` 直到 Done 带超时，而不是固定 sleep |
| CORE-TE-15 | **P3** | 注释与事实漂移（会误导后续审计） | `core/tests/third_party_integration.rs:7,163,181` | 三处注释称「4 of 5 skill YAML files are 0-byte stubs; only write-plan-first has content」；实测 `third_party/skills` 5 个文件 **1,201–1,671 字节，全部非空** | 后续读者会据此误判 third_party 交付质量；断言 `has("write-plan-first")` 仍过，但"4 个空桩"的叙述已不成立 | 更新注释为实测事实，或把"数量/字节"改成运行时统计打印 |
| CORE-TE-16 | **P3** | 仍保留条件跳过 + 注释过期 | `core/tests/plugin_patch_gate.rs:205-211,230-236,303` | `repo_patches_dir_targets_hit_known_manifests` 在目录不存在/为空时 `eprintln!("skip: ..."); return;`（:205-211、:230-236）—— 目测当前 `plugins/patches` 已有 `dsh-modlens.patch.json`（289B）+ README.md，不再空转，但跳过分支仍在；注释「本切片尚未随仓库提供任何 patch 文件」已过期（:8、:207、:232）。另一处：`set` op 仍无落点，测试直接断言「`set` 尚无落点：无配置覆盖层」（:303） | patch 层的 `set` 语义永远静默跳过：用户写 `{"op":"set"}` 会得到"skipped"而不是生效；条件 return 让"目录被误删/被 gitignore"表现为绿 | 删除过期注释；`set` 要么实现覆盖层，要么在 schema 校验期直接拒绝（fail-fast 而不是 skip） |
| CORE-TE-17 | **P3** | 三入口行为不一致（小 bug） | `core/src/cli/program.rs:189,780` vs `core/src/main.rs:129-131` vs `tui/src/main.rs:31` | `program.rs:189` 仍是 `std::env::var("MARGUERITE_LEGACY_UI").is_ok()`（任何值都算开，含 `=0`）；`main.rs:131` 与 `tui/src/main.rs:31` 已统一为 `== Ok("1")`，且 `main.rs:129-130` 注释明确说"原先 `is_ok()` 会把 =0 也当成开启，同一个开关在两端行为不同"——修复漏掉了 `program.rs` 这条交互式 CLI 路径；帮助文案 `program.rs:780` 写的是「设置 MARGUERITE_LEGACY_UI=1 可回退」 | `MARGUERITE_LEGACY_UI=0` 在交互模式仍然回退旧界面；用户按文案设 `=0` 想关掉反而开着 | 把 `:189` 改成 `as_deref() == Ok("1")`，并抽一个 `legacy_ui_enabled()` 单点 |
| CORE-TE-18 | **P3** | 注释宣称与代码不符（可复现性） | `core/examples/tui_frame.rs:16-17`；`core/src/tui/workbench/mod.rs:729,758,761,767` | 示例注释称「The frame is built from `Config::default()`; it never reads your real state directory ... no files」；但 `WorkbenchApp::from_config` 会 `CommandHistory::load()`（读 `~/.marguerite/history` 并**启用落盘**，mod.rs:729 + history.rs:43-45）、`ModelSelector::load()`（读 `models.json`，:761）、`Sandbox::new(&Config::config_dir())`（:758）。同一条装配路径也是 `tui/src/main.rs:35` 的真实入口 | 把该示例当"零副作用"用于 CI/文档生成是不安全的；任何用 `from_config` 的测试都会读真实用户目录 | 示例改用 `WorkbenchState::new` + 手工装配（不碰 `from_config`），或先把 `MARGUERITE_CONFIG_DIR` 指向临时目录；同步修正注释 |
| CORE-TE-19 | **P3** | 测试环境未剥离密钥（残余风险，待验证） | `core/tests/read_only_cli.rs:21-32` vs `core/tests/cli_bench.rs:41-43` | `cli_bench` 显式 `.env_remove("MARGUERITE_API_KEY")`/`OPENAI_API_KEY`（:42-43）以保证走无密钥路径；`read_only_cli` 的 `run()` 只设置隔离目录，**不剥离任何密钥**，还继承了父进程全部环境 | 在开发机（导出了真实 key）上跑 `read_only_cli` 的 `doctor`/错误路径用例时，若任一分支触达模型，会发出真实请求（计费/隐私/慢）。当前两个 `-p` 用例都在模型调用前退出，故标"待验证" | 与 `cli_bench` 对齐补 `env_remove`；验证方法：导出假 key 跑该 target，观察是否有出网 |
| CORE-TE-20 | **P3** | 临时产物不清理（长跑机器磁盘残留） | `core/tests/e2e.rs:60-70,139-151,155-156`；`core/tests/perf.rs:60-82,97` | 临时库路径 `std::env::temp_dir().join(format!("marguerite_e2e_{name}_{pid}.db"))`；清理是 `let _ = std::fs::remove_file(&path)` 且放在断言之后 —— 用例失败/panic 时残留；`kb_shard_benchmark` 造 11k 分片全在内存（尚可），`repo_map_live` 用 pid+nanos 目录并在末尾删除 | 单次残留很小，但在长期跑测试的机器上 `%TEMP%` 会累积孤儿女文件与 SQLite 库（含 WAL/SHM） | 用 `tempfile`-style 的 RAII guard（Drop 清理）替换手写路径；或统一 `TempDir` |
| CORE-TE-21 | **P3** | 分层/依赖问题（tui 名不副实） | `tui/Cargo.toml:6-7`；`tui/src/main.rs:1-38`；`core/Cargo.toml:33-34,106` | `marguerite-tui` 只有 2 个依赖（`marguerite-core` + `anyhow`），`src/main.rs` 38 行只做参数解析与两次 `app.run()`；真正的 10,060 行 TUI 在 `core/src/tui/**`，因此 `marguerite-core` 无条件依赖 `ratatui 0.28`/`crossterm 0.28`/`ab_glyph`（core/Cargo.toml:33-34、106） | 纯 CLI/headless 用户也必须编译整套 TUI 依赖与代码（构建时间、二进制体积、依赖面）；TUI 的变更无法独立发版；clippy 的 workspace 范围也被动变大 | 把 `core/src/tui` 迁到 `tui/` crate（依赖注入 core 的 state/engine API），给 TUI 依赖加 `optional` feature 让 CLI 构建不带它 |

```text
P0 = 0
P1 = 3   (CORE-TE-01..03)
P2 = 9   (CORE-TE-04..12)
P3 = 9   (CORE-TE-13..21)
合计 = 21 条
```

---

## 4. 半成品 / 未接线清单

1. **session_refs（整块）**：5 个模块 + 10 个 RPC 方法 + 841 行测试全部未跟踪；客户端 0 引用（webui/cli/gui）。见 CORE-TE-02。`session_refs_v1.rs:13` 还直接把生产模块以 `#[path]` 方式包含进测试（`chat_turn_panic.rs:1-2` 同款），一旦生产模块加字段/改依赖，测试 crate 的 `crate::` 命名空间需要人工同步（`chat_turn_panic.rs:4-6` 注释自述）。
2. **插件原生通道**：`entry`/`activation:hot`/`dispose`/`permissions` 有 schema、有校验、有诊断码，**无执行器**；21 份清单 0 份声明 entry（CORE-TE-11）。
3. **patch 的 `set` op**：`apply_layers` 明确记 `skipped`（`plugin_patch_gate.rs:303` 断言了这条"尚无落点"），即 `{"op":"set"}` 永远不会生效。
4. **patch 目录条件跳过**：`plugin_patch_gate.rs:205-236` 的两处 `return` 让"目录不存在/为空"表现为绿，注释仍写"本切片未提供 patch 文件"（实为已有 1 个）。
5. **real-embed feature**：依赖前置写在注释里，未落 Cargo.toml（CORE-TE-03）。
6. **两个"临时交付物"example**：`d4_migration_probe.rs:1`（"跑完即删"）、`verify_wire_live.rs:1`（"验证后可删"）仍在版本库，后者硬编码第三方中转端点。
7. **`MARGUERITE_LEGACY_UI` 的第三处实现**：`program.rs:189` 未跟着另外两处一起修（CORE-TE-17）。
8. **TUI 的 `problems` 面板**：写入点存在（`state.rs:1082`）、渲染点为零 —— 错误列表只进不出。
9. **`kb_shard_benchmark`**：自述"只记录、不设通过阈值"（`:57`），即 11k 分片延迟没有判据；同文件注释还自曝「11k 分片下 BM25 每次查询都会重新分词全部 chunk」（`:16`）—— 这是被测实现自身的性能形态，属 memory/kb scope 的线索，此处仅登记。

---

## 5. 长期运行稳定性专项

| 维度 | 结论 | 证据与说明 |
|---|---|---|
| **panic（崩溃）** | **有风险（低概率、示例面）** | 测试代码里的 `unwrap/expect` 都在断言上下文，失败即测试红，可接受。真正的运行期 panic 风险在示例：`verify_wire_live.rs:20`（无 key 直接 `expect`）、`media_edit_demo.rs:30/34/140`（无 ffmpeg / 素材生成失败即 panic）、`d4_migration_probe.rs:13-14,33`（缺参数/缺列即 panic）。TUI 代码里的 `panic!` 经逐个定位**全部位于 `#[cfg(test)]` 用例内**（`workbench/input.rs:128,147,202`、`workbench/command.rs:674,804,827`、`input.rs:407`、`bloom/theme.rs:108`），生产路径未发现显式 `panic!`；主循环进入前有 `install_panic_hook()`（`workbench/mod.rs:784`）负责 panic 时还原终端。`workbench/mod.rs`/`app.rs` 里的 33+16 处 `unwrap()` 未逐个判定是否在 `#[cfg(test)]` 内（**此项未验证**）。**注：`core/src/tui` 只做了 medium 扫描**。 |
| **内存增长** | **有风险** | `terminal_lines`/`tools`/`problems`/`chat.messages` 均无上限（CORE-TE-05）；`chat.thinking`/`chat.streaming` 每轮结束才清空（`state.rs:1092,1105`），单轮超长思考期间是 O(stream) 累积（可接受）。`events` 有 500 上限（`:946`）。 |
| **每帧成本** | **有风险（随会话线性上升）** | 每帧重建全部聊天行 + 克隆 `terminal_lines` + 二次 `content_height`（CORE-TE-04）；空闲 5 FPS 也重绘（`mod.rs:793-795`）。 |
| **磁盘增长** | **有风险（测试侧，小）** | 测试临时库失败不清理（CORE-TE-20）；`read_only_cli`/`cli_bench` 的隔离根靠 `Drop` 删（`read_only_cli.rs:52-56`、`cli_bench.rs:70-74`），panic 时 `Drop` 仍会跑（Rust 语义），但子进程可能留下自己的库文件。示例侧：`media_edit_demo` 每次跑都重建并保留 `workspace/` 与 `demo-evidence.json`（`:92,277-278`）。 |
| **超时/阻塞** | **已缓解，个别缺口** | 真实网关用例都有显式超时：`capability_selection.rs:214` 30s、`process_turn_resume.rs:145` 15s / `:476` 150s、`chat_turn_panic.rs:308` 1s。缺口：`e2e_task_queue_background` 用固定 300ms sleep（CORE-TE-14）；`read_only_cli`/`cli_bench` 用 `Command::output()` 无超时 —— 被调 CLI 若卡住（如等 stdin/网络）测试会永久挂起（`read_only_cli.rs:21-32`、`cli_bench.rs:32-46`）。 |
| **重试/恢复** | **已缓解（设计好），但无门禁** | `process_turn_resume` 的两条用例把"进程被杀 → checkpoint 仍 running → 重启后 chat.retry 成功"和"默认预算 8 次续跑耗尽 → 显式 Error + 人工 retry 可用"都真实验证了（`process_turn_resume.rs:198-340,344-551`），断言了 9 次 POST、attempt 序列 1..8、终态 code=SERVER。`chat_turn_panic` 验证 panic/abort 都会发终态帧、收口 checkpoint、不二次 panic。**但这些测试不在门禁里**（CORE-TE-01），等于恢复能力只在本机手工跑过。 |
| **并发** | **未见问题（就测试覆盖而言）** | `chat_turn_panic` 覆盖"supervisor abort 必须连带 abort 内部 turn"（`:290-315`）、"中毒锁不得二次 panic"（`:59-90`）；`capability_selection` 覆盖"回合后台跑、终态靠事件先订阅"（`:199-231`）。未见共享全局状态的用例间竞争：`capability_selection` 只有 1 个用例；`chat_turn_panic` 用不同 session key 隔离（`:41,141,221`）。风险点仍是 CORE-TE-10 的 thread-local 隔离。 |
| **测试对真实环境的写入** | **基本隔离，机制脆弱** | 做了隔离的：`cli_bench`/`read_only_cli`（`MARGUERITE_CONFIG_DIR`/`DATA_DIR`/`UPGRADE_BACKUP_ROOT`/`OPENSQUILLA_STATE_DIR` + temp root，`cli_bench.rs:36-40`）、`process_turn_resume`（含 `MARGUERITE_TURN_CHECKPOINT_DB`/`MARGUERITE_PYENGINE_SRC`，`:44-50`）、`chat_turn_panic`/`e2e`/`perf`/`session_refs_v1`（temp dir）。`read_only_cli` 残留风险见 CORE-TE-19。整体机制风险见 CORE-TE-10。未发现测试占用固定端口：`capability_selection.rs:88,114` 与 `process_turn_resume.rs:210-217` 都是 `bind("127.0.0.1:0")` 再取端口（`process_turn_resume` 存在"释放后再 bind"的 TOCTOU 窗口，理论上可能被抢占，概率低）。 |

---

## 6. 测试与门禁缺口

### 6.1 门禁实际执行面（实测，非推测）

| 检查 | 覆盖面 | 证据 |
|---|---|---|
| `core 单元测试` | `cargo test -p marguerite-core --lib` | `verify.sh:239` |
| `core 集成测试` | 仅 `e2e`、`plugin_manifest_gate`、`plugin_patch_gate`、`tui_model_panel`（+ `third_party_integration`，当第三方目录存在） | `verify.sh:273-287` |
| `clippy` | `--workspace --all-targets`（会**编译**全部 test/example/bench，但不执行） | `verify.sh:328`、`:322` |
| `cargo build` | `--workspace`（不含 example） | `verify.sh` 的 build 检查 |
| `--ignored` 档 | **不存在**；脚本里 0 处 `--ignored` | `git grep --ignored -- scripts` |

### 6.2 「高风险但门禁不跑」清单（按风险排序）

| 风险面 | 现有测试 | 是否在门禁 |
|---|---|---|
| CLI JSON 输出契约 / 退出码语义（"stdout 只放业务数据、stderr 只放错误"） | `cli_bench.rs`（13 例，真二进制） | ❌ |
| CLI 只读命令不得写预检文件（`--version/--help/用法错误`） | `read_only_cli.rs`（5 例） | ❌ |
| 网关回合被 panic / 用户 abort 后的终态帧 + checkpoint 收口 + 能量台账 | `chat_turn_panic.rs`（5 例） | ❌ |
| 进程被强杀后 checkpoint 存活、重启暴露可续跑、`chat.retry` 真跑完 | `process_turn_resume.rs`（3 例） | ❌ |
| 真实 `chat.send` 的能力选择（MCP 装配 → route_mixed 决策不变量） | `capability_selection.rs`（1 例） | ❌ |
| 外部会话引用包的安全边界（篡改检测/授权矩阵/路径穿越/工件哈希/授权重放） | `session_refs_v1.rs`（17 例） | ❌（且文件未跟踪） |
| 上下文自动扩容 + provider 校准 + 能力契约 | `auto_expand.rs`(10)、`capability_contract.rs`(5)、`budget_ledger.rs`(3) | ❌（纯函数、零成本，最容易接） |
| 真实出片链路（web/code/manim）、录放、11k KB、repo map | 4 个 `#[ignore]` 文件（6 例） | ❌（且无任何脚本带 `--ignored`） |
| 性能基线（50ms 预算） | `perf.rs`（1 例，且为伪断言） | ❌ |
| 技能桥接（`openmotion-director` 正文可解析） | `openmotion_skill_bridge.rs`（1 例） | ❌ |
| 插件清单/patch 层自洽 | `plugin_manifest_gate`(11)、`plugin_patch_gate`(9) | ✅ |
| TUI 模型面板键位行为 | `tui_model_panel`(5) | ✅ |
| 端到端纯函数闭环（护栏/记忆/分页/预算/队列） | `e2e`(5，其中 1 例伪测试) | ✅ |

### 6.3 静默跳过与"绿得可疑"

- `animation_pipelines_e2e`：`#[ignore]` + 缺依赖 `return`（双重跳过），且 skip 文案自认"跳过不是通过"（`:20`）—— 但测试结果仍是 `ok`。
- `plugin_patch_gate.rs:205-236`：目录缺失/为空 `return`。
- `third_party_integration`：`verify.sh:277-287` 在目录缺失时记 `[SKIP]`（这点符合仓库"跳过≠通过"纪律，值得肯定；实测目录存在、17 份清单在，所以本次是真跑）。
- `process_turn_resume.rs:304-309、455-460、527-532`：`MGT_*_UI_PAUSE=1` 时进入无限 `sleep(60s)` 循环（人工截图模式）。若环境变量被误留，测试**永久挂起**；建议加"必须在 xx 秒内没有交互则退出"的保护或改名成 `#[ignore]` 的独立用例。
- `macro_live.rs:18`：`#![cfg(windows)]` —— 非 Windows CI 上整个 target 编译为空（0 测试），不算失败。

---

## 7. 未覆盖边界

1. **`core/src/tui`（10,060 行）只做 medium 扫描**：只读了主循环/装配/`state.rs` 的 ingest 与字段/`chat.rs` 渲染/`region/main.rs`/`history.rs`。未读 `workbench/command.rs`(845)、`dsh_slots.rs`(448)、`region/rail.rs`(419)、`bloom/**`(852)、`input.rs`(524)、`shortcut.rs`、`slot.rs`、`layout.rs` 等。**风险：中** —— 键位/命令解析、bloom 粒子动画（每帧绘制的另一条热点）、`dsh_slots` 的渲染契约若有 panic/泄漏点不会被本报告发现。
2. **examples 的"能否编译"只做了 API 存在性核对，未编译**（BRIEF 禁止构建）。已核对的符号：`ShortTermMemory::{new,init,session_count,search,get_recent_sessions}`（`core/src/memory/short_term.rs:489,530,861,984,1049`）、`MediaTool::with_system_runner`（`tools/media.rs:858`）、`LLMConfig.wire_api`（`model/llm.rs:162`）、`WireApi`（`model/wire.rs:31`）、`resolve_api_key_checked`（`model/byok.rs:322`）、`overlay`（有 `#[cfg(not(windows))]` 桩，`desktop_automation/overlay.rs:692`）。**风险：低-中**；编译真由 `clippy --all-targets` 门禁覆盖（若它能跑）。
3. **`cli/`、`gateway/` 的大文件未深读**（`program.rs` 5,565 行、`methods.rs` 5,934 行、`chat.rs` 7,000+ 行）：只按需定位了注册表/开关/隔离相关行。**风险：中**（它们才是"测试覆盖够不够"的分母）。
4. **未验证运行期行为**：本审计禁止跑 cargo，故"测试是否真的绿/是否 flaky"全部按代码推断，未实测。CORE-TE-03/10/12/19 均标"待验证"并给了验证方法。
5. **`core/tests/fixtures/**`** 4 个 Node 夹具（72 行）已读完，判定为"自造最小夹具、无网络、无真实依赖"——但宿主 `DshPluginHost`（`core/src/harness/dsh_plugin_host.rs`，非本 scope）如何用它属另一个 scope。
6. **`tui/Cargo.toml` 与 workspace 版本同步**：只核对了 `0.2.25` 与 core 一致，未核对 `scripts/check-version-sync.py` 的 9 处清单是否包含 tui。

---

## 8. 建议的下一步（按 ROI 排序，≤10）

1. **把 4 个零成本纯函数测试接进门禁**（`auto_expand`、`budget_ledger`、`capability_contract`、`openmotion_skill_bridge`）：都是毫秒级、无外部依赖，改一行 `tests=` 变量即可（`verify.sh:273`）。
2. **把 `cli_bench` + `read_only_cli` 接入**（18 例 CLI 契约，真二进制 + 隔离目录，已是确定性设计）：这是"CLI 对外契约"唯一的自动化证据。
3. **处理 `session_refs` 的跟踪状态**：提交（含 841 行测试）或移出工作树；若提交，同时决定是否补客户端（否则 10 个 RPC 方法是纯攻击面）。
4. **把 `chat_turn_panic` + `process_turn_resume` 接到一个显式"慢检查"档**（如 `--resilience`），并给 `process_turn_resume` 的 `MGT_*_UI_PAUSE` 死循环加超时保护。
5. **修 TUI 两个长跑问题**：给 `terminal_lines/tools/problems` 加上限（环形缓冲）+ 缓存聊天行（脏标记），并把空闲 tick 降到 1s。改动集中在 `state.rs`/`chat.rs`/`region/main.rs`，风险可控。
6. **删/迁两个"临时交付物" example**（`d4_migration_probe`、`verify_wire_live`），并把 `nl_drive` 的提权改为 RAII 清理 + 临时 config 目录。
7. **补齐 `real-embed` 的 `ort` 依赖或删除该 feature**；顺带在 docs/agents/02 里记录 `sqlite-vec` 引入的 C 工具链前提。
8. **修 `perf.rs` 的伪断言与整数截断**，并在 `--slow` 档跑它；否则删掉"<50ms"这条对外声明。
9. **统一 `MARGUERITE_LEGACY_UI` 三处实现**（`program.rs:189`），并抽 `legacy_ui_enabled()`。
10. **修 `e2e.rs` 的两处**：把 `parse_plan` 提为 `pub(crate)` 后真测；队列用例改轮询 + 超时。

---

### 附：本次审计的关键反向证据（避免"看起来都坏了"的误判）

- `session_refs_v1.rs` 的断言质量很高：篡改检测（`:198-227`）、授权矩阵逐维拒绝（`:230-317`）、路径穿越（`:481-483,655-665`）、工件哈希不符（`:689-701`）、授权重放（`:486-540`）、注入边界转义（`:356-378`）—— 是"真断言"的正面样本，问题只在**未提交 + 门禁不跑**。
- `plugin_manifest_gate.rs` / `plugin_patch_gate.rs` 把"当前事实"显式钉死（`:151-167`、`:338-375`），并在注释里写清"若事实变化必须响亮失败"——这是本仓最好的一类门禁写法。
- `cli_bench.rs` / `read_only_cli.rs` 的环境隔离（`MARGUERITE_CONFIG_DIR/DATA_DIR/UPGRADE_BACKUP_ROOT/OPENSQUILLA_STATE_DIR` + `temp_dir` + `Uuid`）是正确范式，可直接复制给其它集成测试。
- `chat_turn_panic.rs` 用 `#[path]` 复用生产模块、并显式验证"中毒锁不二次 panic"（`:59-90`），是少见的高价值用例。
