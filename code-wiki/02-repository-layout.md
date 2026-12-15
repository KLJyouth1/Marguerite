# 02 · 仓库布局

> 计数口径：2026-12-04 实测。`git ls-files` 统计**已跟踪**文件；`Get-ChildItem -Recurse` 统计**磁盘**文件（含被忽略的产物与 vendored 目录），两者差异即「未跟踪 / 被忽略」部分。

## 1. Cargo workspace

`Cargo.toml`（根）：

```toml
[workspace]
members = ["core", "gui/src-tauri", "tui"]
resolver = "2"
```

三个 crate 版本均为 `0.2.25`：`core/Cargo.toml:3`、`tui/Cargo.toml:3`、`gui/src-tauri/Cargo.toml:3`；`gui/src-tauri/tauri.conf.json:4` 与 `webui/package.json:4` 同为 `0.2.25`（由 `scripts/check-version-sync.py` 强制对齐）。

工具链锁定：`rust-toolchain.toml:9` = `1.95.0-x86_64-pc-windows-msvc`（原因见该文件注释：yrs 0.27.3 需要 Rust 1.95 的 `if let` match-arm guard）。

## 2. 顶层目录

### 2.1 已跟踪（`git ls-files` 计数，共 13460 个文件）

| 目录 | 已跟踪文件 | 说明 |
|---|---:|---|
| `skills/` | 3673 | 内置技能：顶层 52 个 `*.yaml` + 12 个子目录（`agent-browser-forensics`、`blender-skills`、`chinese-official-writing`、`cli-anything-computer-use`、`cli-anything-wps`、`codebuddy`、`delivery-squad`、`marguerite-desktop-control`、`openmotion-director`、`trae`、`trae-kb`、`workbuddy`） |
| `pyengine/` | 3140 | Python 侧车（其中 `**/*.py` 已跟踪 2511 个） |
| `webui/` | 2126 | Vue3 控制台（`webui/src/**/*.vue` 已跟踪 413 个） |
| `docs/` | 1676 | 文档（`docs/**/*.md` 已跟踪 496 个） |
| `core/` | 781 | Rust 引擎（`core/**/*.rs` 已跟踪 762 个） |
| `bench/` | 390 | 基准/评测数据 |
| `server/` | 334 | 授权 + 多租户 + ERP |
| `scripts/` | 315 | 门禁、打包、审计脚本 |
| `brand/` | 197 | 品牌资产（`app` `desktop` `logo` `quantum` `source` `spec` `tools` `web` + `Marguerite-brand-kit-v1.1.zip`） |
| `website/` | 166 | 静态官网（GitHub Pages 发布根） |
| `gui/` | 133 | Tauri 壳（`gui/src-tauri` 为主，`gui/node_modules` 未跟踪） |
| `workbench/` | 117 | 独立子项目 |
| `audit/` | 52 | 审计记录 |
| `deploy/` | 52 | 部署相关 |
| `mobile/` | 46 | Android 客户端（`mobile/android`，Kotlin + Compose） |
| `plugins/` | 42 | 插件示例与清单（`plugins/examples/{echo-mcp,marguerite-desktop-control}`、`plugins/manifests/dsh-better-sidebar.plugin.json`） |
| `installer/` | 33 | `Marguerite.Setup`、`Marguerite.Downloader`、`build.ps1`、`generated/` |
| `artifacts/` | 25 | 内部工作记录（**注意**：`.gitignore:162` 有 `/artifacts/` 规则，但实测 `git ls-files artifacts` = 25，即存在被强制跟踪的历史文件） |
| `omnipilot/` | 24 | 附属项目 |
| `impact/` | 23 | 影响面记录 |
| `next-gen-plan/` | 20 | 下一代规划 |
| `templates/` | 19 | 模板 |
| `btpanel-mcp/` | 12 | 宝塔面板 MCP |
| `blender/` | 11 | Blender 相关 |
| `generated/` | 7 | 生成物 |
| `.github/` | 7 | 三个 workflow + PR/Issue 模板 |
| `licenses/` `deliverables/` `tui/` | 3 / 3 / 2 | 许可证文本 / 已跟踪的交付 md / TUI bin |
| 根级单文件 | — | `Cargo.toml` `Cargo.lock` `package.json` `package-lock.json` `rust-toolchain.toml` `README.md` `README.zh-Hans.md` `AGENTS.md` `CONTRIBUTING.md` `SECURITY.md` `CHANGELOG.md` `COORDINATION.md` `LOGO.md` `THIRD_PARTY_NOTICES.md` `LICENSE` `config.yaml` `smoke_orchestrate.sh` 等 |

### 2.2 未跟踪 / 被忽略（磁盘上存在但不随仓库发布）

| 路径 | 磁盘体量 | 状态 |
|---|---|---|
| `third_party/` | 约 14.1 GB / 176794 文件 | `.gitignore:49` 整目录忽略；`git ls-files third_party` = **0**。内含 18 个 harness 目录、17 个 `plugin-examples/*.plugin.json`、5 个 `skills/*.yaml`、`manifest.json`（`counts`: harness 18 + computer_use 10 = total 28）、`validate_integration.py` |
| `target/` | — | `.gitignore:7-8` |
| `gui/src-tauri/resources`、`webui/dist`、`installer/generated` | — | `.gitignore:87`、`:39`、`:90` |
| `node_modules/`（根、`webui/`、`gui/`、`workbench/frontend/`） | — | `.gitignore:38` |
| `pyengine/.venv`、`server/.venv` | — | 虚拟环境 |
| `deliverables/`（除 3 个已跟踪 md）、`experiments/`、`dsh-data/`、`temp/`、`_archive/` | — | `.gitignore:163-174` |
| `.trae/`、`.workbuddy/`、`.agent-teams/`、`.design/`、`.dumate/`、`.marguerite/`、`.versions/` 等 | — | `.gitignore:145-157` |
| 根级 `qa-*`、`verify-*.log`、`*.log`、`last-*.txt` 等 | — | 大量历史 QA 产物与日志（`*.log` 被 `.gitignore:11` 忽略） |

> ⚠️ 引用纪律：`AGENTS.md` §1 明确要求**不要在被发布的文档里引用 `artifacts/`**（新人 clone 点不开）。本套 Wiki 只在此处作为「布局事实」提及，不作为可导航链接。

## 3. 各目录内部结构

### 3.1 `core/src`（758 个 `.rs`，磁盘实测）

单文件模块：`lib.rs` `main.rs` `types.rs` `errors.rs` `timeouts.rs` `proc.rs` `workspace.rs` `aris_brain.rs` `poker.rs`。

子目录（文件数 / 磁盘 MB）：

| 子目录 | 文件 | MB | 子目录 | 文件 | MB |
|---|---:|---:|---|---:|---:|
| `gateway` | 114 | 3.9 | `tools` | 69 | 2.0 |
| `agent` | 43 | 1.6 | `model` | 43 | 1.3 |
| `memory` | 42 | 1.2 | `harness` | 22 | 0.8 |
| `governance` | 21 | 0.4 | `context` | 20 | 0.5 |
| `guard` | 17 | 0.3 | `desktop_automation` | 14 | 0.3 |
| `mode` | 9 | 0.2 | `kb` | 13 | 0.3 |
| `sandbox` | 13 | 0.2 | `team` | 12 | 0.3 |
| `security` `deploy` `ops` | 11 / 11 / 11 | — | `cli` `automation` `vision` | 10 / 10 / 10 | — |
| `collab` `persistence` `session` `skills` | 9 / 9 / 6 / 6 | — | `orchestration` `workbench` `router` `tactics` `chain` `cache` `codeintel` `genui` | 8 / 8 / 8 / 5 / 6 / 7 / 6 / 6 | — |
| `assistant` `mcp` `plugins` `browser` `terminal` `observability` `devices` `domain` `dev` `line` `node` `runtime` `e` | 7 / 7 / 7 / 5 / 5 / 5 / 4 / 2 / 5 / 1 / 1 / 1 / 5 | — | `doctor` `events` `plan` `rbac` `audit_store` `bot` `brief` `miniapp` `platform` `pyengine` `research` `review` `schedule` `serve` `usage` `vault` `credentials` `recovery` `persona` `rules` `games` `harness_evo` `projection` `tests` | 9 / 4 / 4 / 4 / 4 / 3 / 2 / 3 / 2 / 6 / 2 / 3 / 2 / 5 / 5 / 2 / 2 / 1 / 1 / 1 / 4 / 2 / 1 / 5 | — |

> 复核口径（2026-12-05）：上表「文件」为磁盘目录条目数（含子目录与非 `.rs`）。`gateway`=114 为递归 `.rs`（工作树；HEAD 跟踪 100）；`mode`=9 目录条目 = 8 个 `.rs` + 1 个 `modes/` 子目录（5 个 yaml 规格移入其下）；`governance`=21 目录条目 = 20 个 `.rs` + 1 个 `scenario_policy.default.yaml`。

`core/tests/`（集成测试，19 个文件）：`animation_pipelines_e2e.rs` `auto_expand.rs` `budget_ledger.rs` `capability_contract.rs` `capability_selection.rs` `chat_turn_panic.rs` `cli_bench.rs` `e2e.rs` `kb_shard_benchmark.rs` `macro_live.rs` `openmotion_skill_bridge.rs` `perf.rs` `plugin_manifest_gate.rs` `plugin_patch_gate.rs` `process_turn_resume.rs` `read_only_cli.rs` `repo_map_live.rs` `third_party_integration.rs` `tui_model_panel.rs`。

`core/examples/`（8 个）：`d4_migration_probe.rs` `key_presence.rs` `media_edit_demo.rs` `nl_drive.rs` `overlay_demo.rs` `preflight_bench.rs` `tui_frame.rs` `verify_wire_live.rs`。

### 3.2 `webui/src`（磁盘实测）

| 子目录 | 文件数 | 说明 |
|---|---:|---|
| `components/` | 712（含 324 个 `.vue`） | 组件层，含 `chat/`、`ui/`、`shell/`、`marguerite/`、`pet/` 等 |
| `utils/` | 214 | 工具函数 |
| `composables/` | 407（含 `chat/` 子目录） | 组合式函数 |
| `views/` | 146（其中 56 个 `.vue` 视图） | 页面视图 |
| `themes/` | 60（17 个主题目录） | `arctic` `crt-green` `dark` `editor-mint` `ember` `ink` `light` `liquid-glass` `macaron` `marguerite-night` `miami` `out-of-register` `studio-amber` `synthwave` `task-ink` `terminal` `vapor` |
| `studio/` | 58 | Studio 工作区 |
| `features/` | 43 | 特性模块（含 `formation/`） |
| `workbench/` | 27 | 工作台面板 |
| `design/` | 26 | 设计层 |
| `types/` | 20 | 类型定义 |
| `router/` | 20 | 路由与导航 |
| `styles/` | 18 | 全局样式层 |
| `stores/` | 19 | Pinia store（9 个非测试：`activeMode` `app` `candidateModels` `rpc` `sandboxSetup` `shellLayout` `shortcuts` `vm` `workspaceMode`） |
| `assets/` | 14 | 静态资源与基础样式 |
| `platform/` `capabilities/` | 13 / 13 | 平台桥与能力包 |
| `api/` | 11 | REST 封装 |
| `locales/` | 9 | `de` `en` `es` `fr` `ja` `zh-Hans` 六个语言包 + `mcp-oauth-keys.json` + 两个 `sess_*.json` |
| `lib/` | 7（含 `rpc.ts`） | 底层库 |
| `shell/` | 5 | 外壳（含 `boot/watchdog`） |
| `directives/` `i18n/` `app/` `services/` `fixtures/` `rpc/` `scripts/` `.mimosa/` | 3 / 3 / 2 / 2 / 1 / 1 / 1 / 7 | 指令、i18n 初始化、应用骨架、服务、夹具、RPC 契约测试、脚本 |

`webui/src` 下 `*.test.ts` 共 **736** 个；`webui/e2e/*.spec.ts` 共 **71** 个；`webui/scripts/` 共 **42** 个文件。

### 3.3 `pyengine/`

- `pyproject.toml`：`name = "opensquilla"`、`version = "0.5.2"`、`requires-python = ">=3.12"`。
- `src/opensquilla/`（1104 个 `.py`，工作树；HEAD 跟踪 1091）：`agents` `application` `artifact_acceptance` `channels` `chat` `cli` `compat` `contracts` `contrib` `dist` `engine` `eval` `gateway` `health` `identity` `mcp` `mcp_server` `memory` `migration` `observability` `office` `onboarding` `persistence` `plugins` `provider` `recovery` `safety` `sandbox` `scheduler` `search` `session` `skills` `squilla_router` `tools` `uninstall`。
- `tests/`（1384 个 `.py`）：`unit` `test_gateway` `test_ci` `test_migrations` `test_sandbox` `test_onboarding` `test_tools` `test_recovery` 等 40 余个子目录。
- `migrations/`（99 个文件）、`hatch_build.py`、`requirements.lock`、`compose.yaml`、`opensquilla.toml.example`、`.python-version`、`vendor/`。

### 3.4 `workbench/`

- `VERSION` = `1.1.0`（独立版本线）。
- `backend/marguerite_workbench/`（23 个 `.py`）：`agentloop` `api` `cli` `config` `core_bridge` `engine` `events` `experts` `expert_teams` `file_intel` `harness` `kb` `llm` `memory` `models` `research` `security` `studio_index` `task_board` `ttc` `_compat` `__init__` `__main__`；`tests/` 13 个文件。
- `frontend/`：React 18 + zustand + Vite 7（`workbench/frontend/package.json`）。
- `packaging/`：`package_workbench.py` `check_version_sync.py` `consolidate_layout.py`。
- `dist/`：打包产物 zip。

### 3.5 `server/`

- `VERSION` = `1.0.0`；`requirements.txt` 全 `==` 钉版。
- `app/`：`main.py` + `account_api` `admin_access_api` `admin_keys` `admin_lists` `admin_ops` `asset_auth` `audit` `auth` `buyer_identity` `config` `db` `desktop_license` `email_templates` `envfile` `errors` `extended` `finance_api` `finance_consistency` `finance_ledger` `license_api` `license_service` `license_tiers_export` `licensing` `model_anonymity` `relay` `relay_credits` `rewards` `security` `site_migrate` `sqlcompat` `storage` `tier_public`。
- `app/` 子包：`billing` `commerce` `ecosystem` `erp` `gateway` `governance` `guardian` `harness` `marketplace` `multitenant` `pricing` `repo_wiki` `script_batch`。
- `tests/`（92 个 `.py`）、`db/`、`config/`、`scripts/`、`docs/`、`uploads/`、`data/`、`conftest.py`、`.env.example`。

### 3.6 `gui/src-tauri/`

- `src/`：`lib.rs`（8030 行，工作树；HEAD 7805）、`licensing.rs`、`device_control.rs`、`recovery.rs`、`tray_menu.rs`、`edition.rs`、`gateway_discovery.rs`、`mallow_pet.rs`、`tray_probe.rs`、`main.rs`、`commands/mcp_oauth_keyring.rs`。
- `capabilities/`：`default.json` `agent-layer.json` `conversation-float.json` `task-overlay.json`。
- `permissions/`：46 个 `.toml`（`pet_overlay_*`、`mallow_pet_*`、`task_overlay_*`、`license_*`、`sidecar_*`、`update_*` 等）。
- `tauri.conf.json`、`tauri.internal.conf.json`、`build.rs`、`entitlement-public-keys.json`、`wix/`、`gen/`、`icons/`、`resources/`（被忽略）、`webui/`（打包时复制进来）。

### 3.7 `scripts/`（419 个文件）

- 统一闸门：`verify.sh`（132 KB）。
- 门禁脚本：`check-*.py` / `check-*.mjs` / `check_*.py`（约 80 个），如 `check-doc-cli-drift.py` `check-doc-links.py` `check-universal-claims.py` `check-secrets.py` `check-capability-claims.py` `check-rpc-contract`（在 `webui/scripts/`）等。
- 台账/基线 JSON：`gate-facts.json` `gate-guard-manifest.json` `gate-coverage-baseline.json` `hardcoded-baseline.json` `silent-failures-baseline.json` `universal-claims-baseline.json` `feature-regression-baseline.json` `page-budget.json` `change-ownership.json` `worktree-debt-ledger.json` 等。
- 打包：`package_app.cmd` `package_full.cmd` `package_tauri.sh` `package_channel.cmd` `package_channel.ps1` `fetch_python_runtime.ps1` `prune_update_residue.py`。
- 交付校验：`assert-deliverables.sh`。

## 4. 未证实 / 边界

- 表中「磁盘体量」包含被忽略目录，仅用于说明工作区实际占用，不反映仓库发布内容。
- `artifacts/` 出现「`.gitignore` 有规则但仍有 25 个已跟踪文件」这一现象，本次未追查这些文件何时被 `git add -f`；仅记录实测数字。
- 未统计各目录的代码行数（仅 `methods.rs` 5937 行、`chat.rs` 9376 行、`gui/src-tauri/src/lib.rs` 8030 行是实测，均为 2026-12-05 工作树）。
