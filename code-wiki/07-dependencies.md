# 07 · 依赖关系

## 1. Rust workspace 依赖图

```
Cargo.toml (workspace, resolver = "2")
├── core            (marguerite-core 0.2.25)  —— 引擎 + CLI bin + TUI 引擎 + ACP + 网关
├── tui             (marguerite-tui 0.2.25)   ──depends──> marguerite-core (path = "../core")
└── gui/src-tauri   (marguerite-gui 0.2.25)   ──depends──> marguerite-core (path = "../../core")
```

`gui/src-tauri/Cargo.toml:32` 依赖 `marguerite-core = { path = "../../core" }`；`tui/Cargo.toml:7` 依赖 `marguerite-core = { path = "../core" }`。

### 1.1 `marguerite-core` 直接依赖（`core/Cargo.toml`）

| 类别 | 依赖 | 用途（依据注释/用法） |
|---|---|---|
| 序列化 | `serde` `serde_yaml` `serde_json` | 配置、RPC、事件信封 |
| 日志 | `tracing` `tracing-subscriber`(env-filter) `tracing-appender` | 结构化日志 |
| 错误 | `anyhow` `thiserror` | |
| 路径 | `dirs` | `Config::config_dir` / `data_dir` |
| 文本 | `regex` | 意图规则、护栏 |
| HTTP 客户端 | `reqwest`(json, stream) `ureq` | 模型调用；`ureq` 供同步 RPC 分派用（`:19-21`） |
| 异步 | `tokio`(full) `futures-util` `tokio-stream` `async-trait` | |
| 时间/ID | `chrono`(serde) `uuid`(v4) | |
| 存储 | `rusqlite`(bundled) | 自包含 SQLite，终端用户无需装 sqlite3.dll（`:26-28`） |
| 文件监听 | `notify` | |
| 协同 | `yrs` | CRDT（`rust-toolchain.toml` 因它锁 1.95） |
| 终端 UI | `ratatui` `crossterm` | TUI 引擎 |
| PTY | `portable-pty` | 真实 PTY（Windows ConPTY / Unix openpty）（`:36-39`） |
| 浏览器桥 | `tokio-tungstenite` | CDP over `ws://`（`:46-47`） |
| 快照/哈希 | `sha2` `md5` `tar` `ruzstd` | 会话回滚（tar + sha256）、压缩 |
| 图像 | `png` | 原生分辨率裁剪（`:54-58`） |
| 文档抽取 | `zip`(deflate) `flate2` | Office 附件 / PDF 文本层（`:60-64`） |
| 密钥 | `aes-gcm` `base64` `rand` `pbkdf2`(hmac) | BYOK 加密、Vault 主口令派生（`:66-73`） |
| 语法树 | `tree-sitter` + `javascript`/`typescript`/`python`/`rust`/`go` | 幻觉护栏语法检查（`:75-81`） |
| 网关 | `axum`(ws) | HTTP 静态托管 + WS JSON-RPC（`:83-84`） |
| 嵌入（可选） | `fastembed`（feature `real-embed`） | 真实语义嵌入（首次需下载约 80MB 权重） |
| 中文分词 | `jieba-rs`(tfidf) | FTS5 `unicode61` 无法切中文（`:90-97`） |
| 向量 | `sqlite-vec` | 经 `sqlite3_auto_extension` 静态注册进 bundled SQLite，零 DLL 分发（`:98-103`） |
| 其他 | `deepseek-recipe` `deepseek-recipe-encoding` `ab_glyph` `tokenizers` | 模型配方、字形、tokenizer |
| Linux only | `landlock` | OS 级沙箱 |
| Unix only | `libc` | 进程组信号 |
| Windows only | `windows`(0.62.1，30+ feature) `winreg`(0.55) | COM/OLE/UIA、JobObject、AppContainer、GDI、WinRT OCR、注册表 HKCU |

dev-dependencies：`tokio-test`、`tokio`(full + test-util)、`unicode-width`。

features（`:187-200`）：`external-detectorscope` `external-code2video` `test-utils` `real-embed`（`real-embed` 需额外写 `ort` 才能真正启用，见注释）。

### 1.2 `marguerite-gui` 依赖（`gui/src-tauri/Cargo.toml`）

`tauri`(2, tray-icon + image-png) `tauri-plugin-opener` `tauri-plugin-global-shortcut` `tauri-plugin-dialog` `tauri-plugin-notification` `tauri-plugin-single-instance` `tauri-plugin-updater` `tokio` `serde` `serde_json` `base64` `rand` `marguerite-core`；可选 `ring` `ureq`（`public` feature）。build-dependencies：`tauri-build` `indexmap`（schemars 在 proc-macro 图里，resolver=2 下必须放 build-dependencies，`:13-15`）。dev：`rusqlite`(bundled)。

### 1.3 `marguerite-tui` 依赖

`marguerite-core`(path) + `anyhow`。

## 2. 前端依赖

### 2.1 `webui/`（`webui/package.json`）

运行时：`vue ^3.5` `vue-router ^4.3` `pinia ^2.1.7` `vue-i18n ^11.4.6` `three ^0.185` `marked ^18` `dompurify ^3.4` `katex 0.19` `highlight.js ^11.11` `html-to-image ^1.11` `@codemirror/{autocomplete,commands,lang-css,lang-html,lang-javascript,lang-json,lang-markdown,lang-python,lang-rust,lang-yaml,language,search,state,view}` `@lezer/highlight` `@tauri-apps/api ^2`。
开发：`vite 8.3.5` `@vitejs/plugin-vue ^6` `vitest ^4.1.9` `vue-tsc ^3.3.9` `typescript ^5.4.5` `@playwright/test ^1.60` `happy-dom ^21` `@vue/test-utils ^2.4` `axe-core ^4.13`。
overrides：`js-beautify` → `editorconfig ^4.0.3` / `glob ^14.0.7`。

### 2.2 `gui/`（`gui/package.json`）

`@tauri-apps/api ^2.11.1` `@tauri-apps/plugin-notification ^2.7.0` `react ^18.3.1` `react-dom ^18.3.1`；dev：`@tauri-apps/cli ^2` `vite ^5.4` `vitest ^3.2.7` `eslint` `typescript ^5.5.3` 等。**无前端源码**，这些依赖只为 `tauri` CLI 与 lockfile 自洽存在。

### 2.3 `workbench/frontend/`

`react ^18.3.1` `react-dom ^18.3.1` `zustand ^4.5.5` `dompurify ^3.2.4`；dev：`vite ^7.1.11` `vitest ^3.2.7` `typescript ^5.5.4` `@testing-library/*`。

### 2.4 根 `package.json`

仅 `playwright-core ^1.65.1`。

## 3. Python 依赖

见 [06-python-stacks.md](06-python-stacks.md)：

- `pyengine/pyproject.toml:21-65`（运行时 45 项级）+ optional 组。
- `workbench/backend/marguerite_workbench/requirements.txt`（6 项）。
- `server/requirements.txt`（15 项全 `==` 钉版）。

## 4. 模块间依赖方向（Rust 内部）

以下均为源码可证的调用/引用方向（单向）：

| 依赖方 | 被依赖方 | 证据 |
|---|---|---|
| `core/src/main.rs` | `cli::Program`、`persistence::{config,safe_mode,upgrade_guard}`、`guard::trust`、`automation::task_queue`、`memory::EmbeddingProvider`、`tui::{App,WorkbenchApp}`、`model::selector` | `main.rs:7-12`、`:36`、`:51`、`:82`、`:112-113`、`:128`、`:132-135` |
| `tui/src/main.rs` | `marguerite_core::{persistence::config, tui, cli, model::selector}` | `tui/src/main.rs:12-13`、`:20-25`、`:30` |
| `cli::program` | `gateway::{GatewayState, DEFAULT_PORT}`、`agent::runtime::AgentRuntime`、`orchestration::{EngineInvoker, Orchestrator, TaskAnalysis}`、`mcp::registry::ToolRegistry`、`memory::recall::KbBackedMemory`、`model::selector`、`persistence::{config, session}`、`serve::acp::{listener, session}`、`skills::loader::SkillLoader`、`tools::builtin::register_builtin_tools`、`deploy::{baota, ssh}`、`domain::capabilities` | `cli/program.rs:19-45` |
| `gateway::server` | `gateway::{auth, events, methods, protocol}`、`events::{bus, envelope}`、`persistence::config`、`pyengine::{client, sidecar}`、`mode`、`guard::approval_policy`、`model::preflight` | `gateway/server.rs:29-40`、`:368-378`、`:387` |
| `gateway::chat` | `tui::workbench::RealEngine`、`memory::layers`（经 `memory_stable_prefix_with_layers`） | `gateway/chat.rs:35`、`:2560`、`:3290` |
| `gateway::methods` | `gateway::{workspace, config, mode, memory}`（别名）、`memory::{behavior, cross_project}`、`persistence::config`、`plan`、`pyengine::client`、`sandbox::policy_store`、`gateway::ops_dispatch` | `methods.rs:60-68`、`:950-951` |
| `agent::stream_loop` | `agent::tool_cycle`、`agent::turn_checkpoint`、`agent::network_recovery`、`tools::reliability`（副作用序号同源） | `stream_loop.rs:5-35`、`turn_checkpoint.rs:10-20` |
| `agent::tool_cycle` | `mcp::registry::ToolRegistry`、`agent::tool_cache`、`agent::tool_compress`、`guard`（审批闸） | `tool_cycle.rs:662`、`:698`、`:722`、`:728` |
| `tools::builtin` | `mcp::registry::ToolRegistry`、`security::{CommandGuard, SsrfGuard}`、`tools::versions`、`tools::{terminal, workbench, workbench_control, tactics_tool, code, structured_output, ocr_tool, media, image_gen, video_gen}` | `builtin.rs:109-220` |
| `tools::reliability` | 工具账本（SQLite） | `reliability.rs:19-45` |
| `memory::layers` | `persistence::config::Config`、`gateway::chat`（实现侧）、`kb::gateway`（knowledge 层） | `layers.rs:16-26`、`:39` |
| `memory::inject` | `memory::tiered` / `tiered_store`、`gateway::chat::memory_stable_prefix`（复用前五路） | `inject.rs:5-22` |
| `mode::mod` | `mode::{anchoring, ask, capability_profile, persist, privileges, spec, swarm}`、`guard::ApprovalGate`、`sandbox::policy`、`domain::UserMode`、`events::bus` | `mode/mod.rs:26-32`、`:568`、`:583`、`:599` |
| `governance` | `governance::{constitution, completion_gate, decompose, verifier, ...}` | `governance/mod.rs:11-29` |
| `plugins::di` | `plugins::Plugin`、`ServiceContainer` | `plugins/di.rs:38`、`:481`、`:777` |
| `harness` | 复用 `agent::subagent`、`context::{budget, paging}`、`model::router`、`events`、`tools::fs_path`（**不新建平行体系**） | `harness/mod.rs:8-15` |
| `errors` | 仅 `std` / `anyhow` / `model::error_taxonomy`；被 `plan::runner` 与 `orchestration` 单向调用 | `errors.rs:13-14` |
| `pyengine::sidecar` | `persistence::config::Config`、`proc::SilentCommand`、`pyengine::auth` | `sidecar.rs:137-140` |
| `node` | `audit_store::airgap::is_private_lan`（LAN 判定唯一真源） | `node/mod.rs:22-23` |
| `serve::acp::listener` | `tokio::net::TcpListener`（仅 `127.0.0.1`） | `serve/acp/listener.rs:32-33` |

### 4.1 跨栈依赖

| 依赖方 | 被依赖方 | 方式 |
|---|---|---|
| `webui`（Vue） | 网关 | 同源 HTTP + `ws://<host>/ws` JSON-RPC；`#Marguerite-data` 注入的 `data-base-path` / `data-ws-token` |
| `gui`（Tauri 壳） | `marguerite-core` | 进程内 crate 依赖（`path`）+ Tauri command |
| `gui` 主窗口 | 网关 | 运行时导航到 `control_url`（`app_control_url` 命令下发） |
| `pyengine` | Rust 网关 | 子进程 + WS（`PyGatewayClient`）+ REST 代理（`sidecar_proxy`）+ 共享 token |
| `workbench` | 核心 store | `core_bridge` 物理桥接 SQLite（`Backend::CORE_SQLITE`） |
| `server` | 无 | 独立 HTTP 服务；与引擎无代码依赖 |
| `mobile/android` | 网关 | 手机配对 REST 面 `/api/phone/{redeem,progress,revoke}` + `GET /phone`（`gateway/server.rs:316-330`） |

## 5. 构建顺序约束（硬约束）

1. **`webui/dist` 必须先存在**：`gui/src-tauri/tauri.conf.json:78-80` 把 `webui/dist` 声明为 Tauri 资源，Tauri 2 在资源路径缺失时**直接中止 build script**（`cargo build --workspace` → exit 101 `resource path 'webui\dist' doesn't exist`）。fresh clone 没有 `webui/dist`（被 `.gitignore:39` 忽略）。`scripts/verify.sh` 内置 `ensure_webui_dist` 自动补建；手工操作先 `cd webui && npm run build`（`docs/agents/02-build-and-test.md:90`）。
2. **CI 顺序**：`.github/workflows/ci.yml:126` 的 `rust` job `needs: [webui]`，并 `download-artifact` 真实 bundle（不造假占位），所以控制台坏了 CI 就红。
3. **打包顺序**（`scripts/package_app.cmd`）：校验 `webui/dist/index.html`（`:126`）→ 复制到 `gui/src-tauri/webui/dist`（`:131-145`）→ 复制到 `resources/pyengine/src/opensquilla/gateway/static/dist`（`:152-167`）→ `stage-third-party-notices.py`（`:171`）→ `check-wallclock-assertions.py`（`:182`）→ `check-mcp-honesty.py`（`:195`）→ LFS/router artifact guard → `cargo tauri build`（`:222-259`）。
4. **`package_full.cmd` 的 fail-closed 前置**（按序）：target-dir 安全闸（Step 0b）→ 批处理行尾自检 `check-cmd-line-endings.py`（Step 0c）→ worktree 欠账棘轮 `check-worktree-debt.py`（Step 0d）→ 隔离构建目录（Step 1）→ 清残留（Step 2）→ 复制 `webui/dist`（Step 3）→ Skills 全量同步（Step 3）→ 完整 resources（Step 4，缺内置 Python 时跑 `fetch_python_runtime.ps1`）→ bundle 配置 overlay（Step 5）→ LFS 指针守卫 `check-lfs-models.py`（Step 5b）→ wallclock 断言门禁（Step 5b-2）→ MCP 诚实门禁（Step 5b-3）→ pyengine 编译为原生码（Step 5c）→ 暂存资源卫生 `check-shipped-resources.py`（Step 5d）→ build-edition 戳（Step 5e）→ `cargo tauri build`（Step 6）→ 物化后复扫（Step 6b）→ 产物输出（Step 7）。
5. **Python 侧车不需安装**：`pythonpath = ["src"]` 即可；`pip install -e pyengine` 必失败（`hatch_build.py` fail-closed）。

## 6. 第三方与外部工具依赖

| 外部 | 使用点 | 约束 |
|---|---|---|
| `third_party/`（28 个二开仓快照：18 harness + 10 computer_use） | 参考 + 适配；`manifest.json` 记录 | **整目录被 `.gitignore` 忽略**（`git ls-files third_party` = 0），不随仓库发布；`validate_integration.py` 是本机自检、不是 CI 门禁（`docs/agents/07-third-party.md:5-11`、`:42-52`） |
| FFmpeg / ffprobe | `core/src/tools/media.rs` 只组装参数并调外部进程 | GPL-2.0-or-later；不得把上游源码复制或静态链接进 core；安装包若携带 `resources/bin/ffmpeg*` 必须同时记录版本/buildconf/许可证/源码获取方式（`docs/agents/07-third-party.md:75-79`） |
| Chrome/Chromium | `core/src/browser/`（CDP over `ws://`） | 只连本机 |
| Windows 系统 API | `core/src/vision/system_ocr.rs`（Windows.Media.Ocr）、`desktop_automation`（COM/UIA）、`security/win_spawn.rs` | 零安装、离线；非 Windows 不编译 |
| Ollama | `gateway/local_models.rs`（`MARGUERITE_OLLAMA_URL`，`:2083`） | 本地 `localhost:11434/api/tags` |
| GitHub Releases | `tauri.conf.json:117` updater endpoint | 更新通道 |

## 7. 未证实 / 边界

- 未运行 `cargo tree` / `npm ls` / `pip freeze`；依赖清单来自各清单文件的静态读取。
- 传递依赖未展开；`Cargo.lock`（208886 字节）与两个 npm lockfile 的自洽性由 `check-version-sync.py`、`check_webui_lockfile_sync`、`check_gui_lockfile_sync` 守卫，本次未运行。
- 「模块间依赖方向」只列了本次读到 import/use 的链路，不是完整依赖图。
