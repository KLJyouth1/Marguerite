# Marguerite Code Wiki

> 一套面向「读代码」的仓库导览：整体架构、模块职责、关键类型与函数、依赖关系、运行与验证方式。
>
> **生成日期**：2026-12-04　**工作树**：本仓库检出目录（本机绝对路径已省略）　**HEAD**：`55c28b78`（分支 `muse-bridge`，相对 `origin/master` 领先 166 / 落后 0）
> **引擎版本**：`marguerite-core` 0.2.25（`core/Cargo.toml:3`）
>
> ⚠️ **行号快照**：本套文档所有 `路径:行号` 引用只对 2026-12-04/05 工作树有效（HEAD `55c28b78`）；截至 2026-12-05 工作树已漂移（部分模块下移数十行），跳转以符号名为准、行号仅供参考。
>
> **2026-12-12 关键数字复核**：`--all` 调度项数 = **68**（`scripts/gate-facts.json`，measured_at 2026-12-07）；`SUPPORTED_METHODS` = **607** 条（2026-12-12 复核；剥行注释后去重，与 `check-website-claims.py` 同口径）。本文其余文件/行/字节计数仍为 2026-12-04/05 快照，未全量重测。

## 为什么放在 `code-wiki/` 而不是 `docs/`

本仓的门禁对 `docs/` 有硬约束，直接往里放会**把现有门禁改红**：

- `scripts/check-doc-cli-drift.py:297-300` 的 `unclassified_dirs()` 会把任何「既不在 `SCANNED_SUBDIRS` 也不在 `EXCLUDED_SUBDIRS`」的 `docs/<子目录>/` 判为漂移（`check-doc-cli-drift.py:360-365`）。新建 `docs/code-wiki/` 会立刻 exit 1。
- `docs/` 顶层的 `.md` 虽被漂移门禁跳过（`check-doc-cli-drift.py:308-311`），但会被 `check-doc-links.py`（`SCOPE_DIRS` 含 `docs/`）、`check-universal-claims.py:34`（`TARGET_DIRS = ("docs",)`）、`check-placeholder-data.py:74-81`（`SCAN_DIRS` 含 `docs`）、`check-drive-policy.py:92-98`（扫 `docs/*.md` 顶层）四道门禁扫描。
- `code-wiki/` 不在上述任何扫描面内（`check-doc-links.py:97-100` 的 `in_scope()` 只认根级 `*.md` 与 `docs/ .github/ scripts/ design/ workbench/`）。唯一仍会扫到本目录的是密钥扫描 `check-secrets.py`（扫 tracked + 未忽略的未跟踪文件），因此本套文档不写任何密钥形状字符串。

若日后要迁进 `docs/`，必须同时把目录登记进 `check-doc-cli-drift.py` 的 `EXCLUDED_SUBDIRS` 或 `SCANNED_SUBDIRS`，否则门禁会红。

## 文档索引

| 文件 | 内容 |
|---|---|
| [01-architecture.md](01-architecture.md) | 整体架构：单引擎 + 四入口 + 侧车；分层；主数据流；双引擎路由；架构不变量 |
| [02-repository-layout.md](02-repository-layout.md) | 仓库布局：顶层目录职责、跟踪/忽略状态、体量、构建产物与工作区噪声 |
| [03-core-engine.md](03-core-engine.md) | Rust 核心引擎：各模块职责 + 关键类型/函数（带 `文件:行号`） |
| [04-gateway-rpc.md](04-gateway-rpc.md) | 统一网关与 RPC：HTTP 路由、WS 协议、方法分派四张表、事件、审批、限流、鉴权 |
| [05-frontends.md](05-frontends.md) | 四入口：CLI / ratatui TUI / Tauri 桌面壳 / Vue3 Web 控制台 |
| [06-python-stacks.md](06-python-stacks.md) | 三个 Python 栈：`pyengine`（侧车）、`workbench`（独立子项目）、`server`（授权/多租户/ERP） |
| [07-dependencies.md](07-dependencies.md) | 依赖关系：workspace/crate/npm/pip 依赖、模块间依赖方向、构建顺序约束 |
| [08-run-and-verify.md](08-run-and-verify.md) | 运行方式：构建、启动、环境变量、测试、统一闸门分层、打包与 CI |

## 阅读约定

- **引用格式**：`路径:行号`，例如 `core/src/gateway/methods.rs:935`。行号来自 2026-12-04 当天工作树的实际读取；本仓长期有未提交改动（当天实测 `git diff --name-only` 174 个已跟踪文件有改动、未忽略的未跟踪文件 102 个），行号会随后续改动漂移。
- **未证实标记**：凡未在本次会话中直接读到证据的结论，一律写「未证实」，不写成事实。
- **数字口径**：文件数、字节数、方法数均为 2026-12-04 实测；`docs/agents/02-build-and-test.md` 与两份 README 里的测试基线是**历史测期**记录，不等同于当天状态。

## 本套文档的验证状态（诚实边界）

已做：

- 逐文件读取源码确认结构与符号位置（`core/src`、`gui/src-tauri`、`tui`、`webui/src`、`pyengine`、`workbench`、`server`、`scripts`、`.github/workflows`）。
- 实测计数：`git ls-files`、`Get-ChildItem -Recurse`、正则统计（如 `SUPPORTED_METHODS` 条目数）。

未做（因此**不构成任何「门禁全绿」或「构建通过」声明**）：

- 未运行 `bash scripts/verify.sh --clean --all`（本机 PowerShell 会话内 `bash` 不可用：`Get-Command bash` 报 `CommandNotFoundException`）。
- 未运行 `cargo build` / `cargo test` / `cargo clippy` / `npm run typecheck` / `vitest` / `pytest`。
- 未运行 `scripts/assert-deliverables.sh`（同上，依赖 bash）；交付物存在性与非空改用 PowerShell 逐个核验。
- 未验证 `docs/` 与 README 中记录的测试基线、闸门调度项数在当天是否仍成立。

本套文档只新增 `code-wiki/` 下的 Markdown 文件，未修改任何既有源码、配置或门禁脚本。
