# 08 · 运行与验证

> ⚠️ 本文件记录**如何运行**，不代表本次会话已运行过任何命令。所有「基线数字」均为文档中的历史测期记录。
>
> ⚠️ **行号快照**：本文 `verify.sh:行号` 等引用只对 2026-12-04/05 工作树有效；`--all` 调度项数以 `scripts/gate-facts.json` 的 `value` 为单一真源（**2026-12-11 复核：68，`measured_at` 2026-12-07**；本文其余计数仍为 12-04/05 快照）。

## 1. 环境要求

| 项 | 要求 | 来源 |
|---|---|---|
| Rust | `1.95.0-x86_64-pc-windows-msvc`（`rust-toolchain.toml:9`）；Linux/macOS runner 用 `RUSTUP_TOOLCHAIN=1.95.0` 覆盖（`.github/workflows/ci.yml:19-23`、`:156-159`） |
| Node | `>= 22.12.0`（`webui/package.json:30`）；CI 用 Node 22 |
| Python | 侧车 `>= 3.12`（`pyengine/pyproject.toml:16`）；server 用 CPython 3.12（`server/requirements.txt:4`）；门禁脚本用系统 python（本机实测 3.14.0） |
| 系统 | Windows / macOS / Linux；Tauri 2 在 Linux 需 WebKitGTK/GTK 开发包（`ci.yml:135-147`） |
| 磁盘 | D 盘空间不足会导致 `ENOSPC`（`docs/agents/02-build-and-test.md:93`） |

## 2. 构建

```bash
# 前端（必须先做：gui/src-tauri 声明 webui/dist 为 Tauri 资源，缺它 cargo build --workspace 会 exit 101）
cd webui && npm ci && npm run build        # typecheck + vite build + dist 校验

# Rust
cargo build --workspace                     # L1 构建门禁
cargo build -p marguerite-core --bin marguerite-core
cargo build -p marguerite-tui
cargo build -p marguerite-gui               # 或 cargo tauri build（需 webui/dist）
cargo clippy --workspace --all-targets -- -D warnings
```

## 3. 运行四入口

### 3.1 CLI

```bash
marguerite                         # 交互：三栏 ratatui 工作台
marguerite -p "指令"                # 单指令（无会话记录）
marguerite --pipe                  # 从 stdin 读
marguerite doctor                  # 22 个子命令之一
marguerite doctor --json | jq .api_key_configured
marguerite gateway                 # 起回环网关（默认 18790）
marguerite gateway --port 18801    # ad-hoc 实例
marguerite serve                   # ACP 服务（仅 127.0.0.1）
marguerite --safe <cmd>            # Safe Mode：隔离 config/data/sidecar-log
```

开发期等价命令（`docs/development.md:79-91`）：

```bash
cargo run -p marguerite-core --
cargo run -p marguerite-core -- -p "你的指令"
cargo run -p marguerite-core -- doctor
cargo test -p marguerite-core --lib
cargo test -p marguerite-core --test e2e
cargo test -p marguerite-core --test perf -- --nocapture
```

### 3.2 TUI

```bash
cargo run -p marguerite-tui            # 或直接跑 target/debug/marguerite-tui
MARGUERITE_LEGACY_UI=1 cargo run -p marguerite-tui   # 回退 v1 单栏（仅排障）
```

### 3.3 桌面壳

```bash
cd gui && npm ci
npm run shell:check                    # cargo check --manifest-path src-tauri/Cargo.toml
npm run shell:clippy                   # -D warnings
npm run verify:no-frontend             # gui/src 不得存在
cargo tauri dev                        # 需真实桌面会话 + WebView2
```

桌面端重建与替换（`docs/development.md:210-214`）：`npm run build`（webui）→ `cargo build -p marguerite-gui`（debug 或 `--release`）→ 备份 `%LOCALAPPDATA%\Marguerite\marguerite-gui.exe` 与 `webui\dist` → 覆盖替换。**只改源码不替换安装目录 = 用户重启后仍跑旧二进制**。

### 3.4 Web 控制台

```bash
# 生产：网关同源托管
marguerite gateway                    # → http://127.0.0.1:18790/control/

# 开发：Vite 517x + 反代网关
cd webui && npm run dev
```

dev 模式跨源限制（`docs/development.md:162`）：Vite 端口与网关 Host 不同源，WS 升级会被拒（`gateway.origin_rejected category=websocket_cross_origin`，握手 403）。此时给网关加 `OPENSQUILLA_CORS_ALLOWED_ORIGINS='["http://localhost:5174"]'` 再启动；同源部署不需要任何 CORS 配置。`webui/vite.config.ts:72-103` 的 dev proxy 会剥掉 `Origin` 头。

Web 端 E2E（`docs/development.md:198-204`）：先构建 `target/debug/marguerite-core.exe` 并 `gateway --port <N>` 启动网关，再 `OPENSQUILLA_WEBUI_BASE_URL=http://127.0.0.1:<N> npx playwright test e2e/pet.spec.ts`。

## 4. 关键环境变量

### 4.1 路径与隔离

| 变量 | 作用 | 位置 |
|---|---|---|
| `MARGUERITE_CONFIG_DIR` | 覆盖 `~/.marguerite`（`config.yaml` / `.env` / `models.json` / `sessions.db`） | `persistence/config.rs:905`、`safe_mode.rs:37` |
| `MARGUERITE_DATA_DIR` | 覆盖数据目录（`audit.db` / `credentials.json` / `gateway-token` / cache / `sidecar.json`） | `persistence/config.rs:944`、`safe_mode.rs:38` |
| `MARGUERITE_SIDECAR_LOG_DIR` | 侧车日志目录 | `safe_mode.rs:39` |
| `MARGUERITE_WEBUI_DIST` | 指定 webui 产物目录 | `gateway/server.rs:134`、`cli/program.rs:1817` |
| `MARGUERITE_PYENGINE_SRC` | 指定 pyengine 源码根（需含 `opensquilla/cli/main.py`） | `pyengine/sidecar.rs:335` |
| `MARGUERITE_MEMORY_DIR` | 记忆目录 | `cli/program.rs:1701` |

### 4.2 行为开关

| 变量 | 作用 | 位置 |
|---|---|---|
| `MARGUERITE_LEGACY_UI` | `=1` 回退 v1 单栏 TUI | `main.rs:131`、`tui/src/main.rs:31` |
| `MARGUERITE_SEMANTIC_CACHE` | Tier 2 语义缓存 opt-in | `cache/semantic.rs:584`、`:608` |
| `MARGUERITE_SCHEDULE_TICK_MS` | 调度器轮询间隔（50ms–1h） | `schedule/runner.rs:54` |
| `MARGUERITE_SCHEDULE_DB` | schedule 台账路径 | `schedule/mod.rs:535` |
| `MARGUERITE_TURN_CHECKPOINT_DB` | 回合断点库路径 | `agent/turn_checkpoint.rs:250` |
| `MARGUERITE_GOAL_DB` / `MARGUERITE_QUEUE_DB` / `MARGUERITE_LONG_RUNNING_DB` / `MARGUERITE_TRUST_DB` | 各台账库路径 | `goal/mod.rs:302`、`automation/task_queue.rs:415`、`automation/long_running.rs:609`、`guard/trust.rs:304` |
| `MARGUERITE_INTENT_CONFIDENCE_THRESHOLD` | 意图置信度阈值（<0.6 降级 LLM 消歧） | `intent/classifier.rs:93` |
| `MARGUERITE_TEAM_KERNEL` / `MARGUERITE_TEAM_MAX_CONCURRENT` / `MARGUERITE_TEAM_TURN_TIMEOUT_SECS` / `MARGUERITE_TEAM_SCOPE_DENIAL_LIMIT` | 团队内核与限额 | `team/mod.rs:97`、`agent/subagent.rs:1337`、`team/bridge.rs:533-537` |
| `MARGUERITE_OCR` / `MARGUERITE_OLLAMA_URL` / `MARGUERITE_PTY_TRACE` | OCR 开关、Ollama 地址、PTY 追踪 | `vision/system_ocr.rs:135`、`gateway/local_models.rs:2083`、`terminal/pty.rs:536` |
| `MARGUERITE_BUDGET_SCALE` / `MARGUERITE_PRICE_TABLE` / `MARGUERITE_CAPABILITY_GUARD` / `MARGUERITE_MODEL` | 预算、价格表、能力守卫、模型覆盖 | `agent/budget_policy.rs:316`、`agent/cost.rs:129`、`agent/capability_guard.rs:82`、`agent/introspection.rs:173` |
| `MARGUERITE_FEATURE_PROMPT_CONTRACT` / `MARGUERITE_TURN_STALL_TIMEOUT_SECS` | 提示契约特性、回合停滞超时 | `gateway/chat.rs:4220`、`:3108` |
| `MARGUERITE_RUST_EXEC_TOKEN` / `MARGUERITE_RUN_REGISTRY_LIMIT` / `MARGUERITE_RUN_REGISTRY_TTL_HOURS` | 执行令牌、运行注册表限额 | `gateway/sandbox.rs:27`、`gateway/run_registry.rs:54-65` |
| `MARGUERITE_PLUGINS_DIR` / `MARGUERITE_PLUGINS_ROOT` / `MARGUERITE_THIRD_PARTY_DIR` / `MARGUERITE_PLUGIN_REGISTRY` / `MARGUERITE_PATCHES_DIR` | 插件与补丁目录 | `gateway/market.rs:104`、`:1130`、`gateway/plugins_runtime.rs:907`、`gateway/market_remote.rs:87`、`plugins/patch.rs:419` |
| `MARGUERITE_KB_SEED_FROM_SESSIONS` / `MARGUERITE_REPO_ROOT` / `MARGUERITE_PACK_PYTHON` / `MARGUERITE_PACK_RUNNER` | KB 种子、仓库根、能力包执行器 | `kb/gateway.rs:420`、`codeintel/reuse.rs:1386`、`gateway/packs.rs:250-262` |
| `MARGUERITE_HARNESS_LEDGER` / `MARGUERITE_RUN_SUPERVISOR` / `MARGUERITE_RUN_STALL_*` / `MARGUERITE_WORKTREE_LIMIT` / `MARGUERITE_DISPATCH_CONTRACT` | harness 相关 | `harness/ledger.rs:1530`、`harness/liveness.rs:512-2216`、`harness/subagent.rs:446`、`harness/dispatch_contract.rs:209` |
| `MARGUERITE_DSH_HOST` / `MARGUERITE_DSH_NODE_MODULES` / `MARGUERITE_DSH_NODE` | DSH 插件宿主 | `harness/dsh_plugin_host.rs:126-181` |
| `OPENSQUILLA_GATEWAY_URL` | webui dev 反代目标 | `webui/vite.config.ts:45` |
| `OPENSQUILLA_CORS_ALLOWED_ORIGINS` | 网关跨源白名单（dev 模式需要） | `docs/development.md:162` |
| `OPENSQUILLA_HOME` / `OPENSQUILLA_GATEWAY_TOKEN` / `OPENSQUILLA_PROFILE_IN_USE` | 侧车环境 | `pyengine/sidecar.rs:1646-1651`、`:366` |
| `NO_COLOR` | **必须 unset**：`NO_COLOR=1` 会让 2 个既有主题测试走单色回退而假红 | `docs/agents/02-build-and-test.md:53`、`.github/workflows/ci.yml:24-26` |
| `TAURI_SIGNING_PRIVATE_KEY` / `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | 更新签名密钥（不硬编码） | `gui/src-tauri/Cargo.toml:24-26` |

## 5. 测试

```bash
# Rust
cargo test                                  # 全部（单元 + 集成 + 基准）
cargo test -p marguerite-core --lib         # 单元
cargo test -p marguerite-core --test e2e    # E2E
cargo test -p marguerite-core --test perf -- --nocapture

# WebUI（在 webui/ 下）
npm run typecheck        # 16 个架构守卫 + vue-tsc --noEmit
npm run test:unit        # vitest run
npm run test:e2e         # playwright test
npm run build            # typecheck + vite build + dist 校验

# pyengine（在 pyengine/ 下；不要 pip install -e）
python -m pytest tests/unit -q
python -m pytest tests/test_gateway -q
python -m pytest tests/test_ci tests/test_migrations tests/test_sandbox \
                 tests/test_onboarding tests/test_tools tests/test_recovery -q

# workbench
cd workbench/backend && python -m pytest marguerite_workbench/tests -q
python workbench/packaging/check_version_sync.py

# server（需先按 requirements.txt 建 venv）
cd server && python -m pytest tests -q
```

并发纪律（`docs/agents/02-build-and-test.md:94-104`）：多个 `cargo test` 同时跑会争 `target/` 锁（`LNK1104`）；两份 `verify.sh --all` 不能同时跑（`check_webui_e2e` 默认占 `18877`，收尾按端口 `taskkill /T`）。判「红」之前先看进程表与文件 mtime。

## 6. 统一闸门 `scripts/verify.sh`

### 6.1 分层模式

| 模式 | 调度内容（`verify.sh` 行号） |
|---|---|
| `--governance` | `:2198-2211`：门禁覆盖审计 + 治理层守卫 + `check_build_disk` `check_gate_facts` `check_action_evidence` `check_worktree_debt` `check_cmd_line_endings` `check_masked_artifacts`。**不含编译/测试，其 exit 0 不得当作完成声明** |
| `--fast` | `:2213-2237`：提交一致性 + 许可通道 + 门禁覆盖（precheck）→ 治理守卫 → core 测试 + clippy(workspace) + webui typecheck + core 轴基线对账 + 密钥 + README 声明。**仅支撑可提交，不得用于完成/可发布声明**（`:2479`） |
| `--core` | `:2239-2271`：Rust 栈隔离（core 测试/集成/构建/clippy + 文档漂移 + RPC 面 + wiring + 版本同步 + 密钥 + 文档链接 + 能力声明 + 设置读点 + 技能清单 + 影片连续性 + README 声明 + core 轴基线） |
| `--webui` | `:2273-2283`：typecheck + 单测 + webui 轴基线 + 令牌同步 + lockfile + 依赖审计 |
| `--website` | `:2285-2292`：官网外观权威 + 链接 + 价格 + 平台同步 + 定价配置 + 档位一致性 |
| `--gui` | `:2294-2300`：no-frontend + shell check + shell 配置 + lockfile |
| `--pyengine` | `:2302-2306`：unit + gateway + 契约族 |
| `--e2e` | `:2308-2310`：webui e2e |
| `--workbench` | `:2312-2316`：tests + version + expert parity |
| `--server` | `:2318-2320`：server tests |
| `--all`（默认） | `:2322-2392`：阶段 A（提交一致性 / 许可通道 / 门禁覆盖，失败即停）→ 阶段 B（独立静态检查，失败继续取证）→ 阶段 C（构建与测试，仅阶段 A 可阻断）。**调度项数 68**（`scripts/gate-facts.json` 的 `value`，`measured_at` 2026-12-07；2026-12-11 复核） |
| `--clean` | 先 `cargo clean -p marguerite-core`（`:230`），破除增量缓存遮蔽 |
| `--release` | `--all` + `check_shipped_resources` `check_release_build` `check_build_edition` `check_shipped_payload` `check_shipped_sidecar_boot`（`:2394-2400`） |

### 6.2 记账语义

| 函数 | 位置 | 语义 |
|---|---|---|
| `run_check` | `:107` | 捕获真实退出码；`rc==0` → `[PASS]`，否则 `[FAIL]`；失败时自动补打具名失败行（`:130-136`） |
| `run_tests` | `:151` | 额外抽取 `test result:` 汇总作为证据；**cargo 返回 0 但没有 test result 汇总 → 判 FAIL**（`:168-171`） |
| `skip_check` | `:188` | 登记到独立 `SKIPPED` 列表并在汇总显式列出「未验证，不计入通过」 |
| `not_run_check` | `:198` | 因真实阶段依赖而未执行，与工具缺失导致的 SKIP 分开记账 |
| `run_precheck` / `run_dependent` | `:207` / `:216` | 阶段 A 失败 → 阶段 C 记 `NOT_RUN`（避免在不可信源上构建） |

汇总输出含 `MODE` / `STARTED` / `HEAD` / `WORKTREE_DIRTY` / `STAMP` / `LOGS`（`:2416-2422`），并注明「交付与汇报只能引用这份戳记；单看退出码分不清 `--fast` 与 `--all`」。

### 6.3 完成声明铁律

`AGENTS.md` §8：

1. 任何「完成/通过/已修复/已构建」声明前必须跑 `bash scripts/verify.sh --clean --all`（发版加 `--release`），取得每条 `[PASS]` + exit 0。
2. 产出文件时先 `bash scripts/assert-deliverables.sh <路径...>` 确认存在且非空。
3. 必须带 `--clean`（破除增量缓存遮蔽）。
4. `[SKIP]` 永远不算通过。
5. 退出码不得经管道取：`cmd | tail -30` 报的是 `tail` 的状态；用 `> /tmp/x.log 2>&1; echo NAME_EXIT=$?`。

## 7. 打包与发布

| 脚本 | 用途 |
|---|---|
| `scripts/package_app.cmd` | 桌面壳打包：`webui/dist` 复制到 `gui/src-tauri/webui/dist` 与 pyengine `gateway/static/dist` → 第三方声明暂存 → wallclock / MCP 诚实门禁 → LFS 守卫 → `cargo tauri build`（MSI + NSIS） |
| `scripts/package_full.cmd` | 完整发版：7 步 fail-closed 链（见 [07-dependencies.md](07-dependencies.md) §5），产出 `resources`、内置 Python、编译后的 pyengine |
| `scripts/package_tauri.sh` | Linux/通用 Tauri 打包；打包后比对包内前端文件数与入口名，防旧资源累积 |
| `scripts/package_channel.cmd` / `.ps1` | 渠道包 |
| `scripts/fetch_python_runtime.ps1` | 拉取内置 Python 运行时（缺失时侧车静默降级纯 Rust） |
| `scripts/prune_update_residue.py` | 剪枝更新残留（默认 dry-run，`--apply` 才删；**刻意不接进打包脚本**） |
| `installer/build.ps1` | `Marguerite.Setup` + `Marguerite.Downloader` |

发版产物：MSI + NSIS（`tauri.conf.json:74-77`），WebView2 离线安装器静默内嵌（`:97-100`），updater 走 GitHub Releases（`:113-123`）。

## 8. CI（`.github/workflows/`）

### 8.1 `ci.yml`（push master/main + PR）

| job | runner | 内容 |
|---|---|---|
| `docs` | ubuntu | `check-doc-cli-drift.py` → `check-version-sync.py` → `check-secrets.py` → `check-doc-links.py` → `check-readme-claims.py` → `check-website-claims.py` → `check-website-publish-surface.py` → `check-capability-claims.py` |
| `webui` | ubuntu（Node 22） | `npm ci` → `security:audit` → `typecheck` → `test:unit` → `check-silent-failures.mjs` → `check-readme-locales.mjs` → `build` → 上传 `webui-dist` artifact |
| `rust`（`needs: [webui]`） | ubuntu | 装 Tauri Linux 系统依赖 → 选 host-native Rust 1.95.0 → `cargo test -p marguerite-core --lib` → 下载 `webui-dist` → `cargo build --workspace` → `cargo clippy --workspace --all-targets -- -D warnings` |
| `gui` | ubuntu（Node 22） | lockfile 自洽 → `npm ci` → `verify:no-frontend` → `check_gui_shell_config.py` |
| `pyengine` | ubuntu（Python 3.12） | 按 `pyproject.toml` 装依赖集（不构建包）→ 显式装 numpy → 断言 gate 层可跑 → `verify.sh --pyengine` → `check-pyengine-collection.py` |
| `workbench` | ubuntu（Python 3.12） | 装 `requirements.txt` → 断言可跑 → `verify.sh --workbench` |

### 8.2 `release.yml`

`build` job（`runs-on: ${{ matrix.os }}`）：装 Linux 前置 → 选 host-native Rust → `cargo build --release -p marguerite-core` / `-p marguerite-tui` → Windows / Linux / macOS 各自打包 archive → 上传到 GitHub Release。

### 8.3 `desktop-installer.yml`（手动触发）

`installer` job（windows-latest）：选 Rust → 装 MSVC → 装 `cargo-tauri` CLI → 装 WiX（best-effort 或 `skip_wix`）→ 前端构建 `webui/dist` → `package_full.cmd public` → 安装器壳（Setup + Downloader）→ 代码签名 MSI/NSIS/Setup/Downloader → 校验并收集交付物 → 上传 installers artifact 与 setup shell artifact（含 `SHA256SUMS`）→ run summary。

## 9. 常见坑（与运行直接相关）

来自 `docs/agents/04-gotchas.md` 索引与 `docs/agents/02-build-and-test.md`：

- `NO_COLOR=1` 会让 2 个主题测试假红（`env -u NO_COLOR` 重跑即绿）。
- fresh clone 的构建顺序：先 `cd webui && npm run build`，否则 `cargo build --workspace` exit 101。
- 后台 shell 设置 `CARGO_TARGET_DIR` 可能不被采纳，二进制会落到默认 `target/debug/`。
- 并发 cargo 会争 `target/` 锁；两份 `verify.sh --all` 会互相杀隔离网关。
- Windows 控制台代码页是 cp936：Python 脚本若不 `sys.stdout.reconfigure(encoding="utf-8")`，重定向到文件时中文按 GBK 落盘（结论行是 ASCII 仍可读，失败原因变乱码）。
- `path.read_text()` 不写 `encoding` 在中文 Windows 上必然炸（GBK 解 UTF-8）。

## 10. 未证实 / 边界

- 本次会话**未运行**任何构建、测试、门禁或打包命令；本机 PowerShell 内 `bash` 不可用。
- 第 5、6、7、8 节的所有命令均来自文档与脚本的静态读取，未做执行验证。
- `scripts/gate-facts.json` 的 68 项是 2026-12-07 的台账值（2026-12-11 复核一致）；`verify.sh` 当天是否仍调度 68 项以 `check-gate-facts.py` 每次执行时的重算为准。
- 测试基线（core 5594 passed / 7 failed / 38 ignored；webui 5854 passed / 6 failed；pyengine 834 / 4445 等）全部是 `docs/agents/02-build-and-test.md` 的历史测期记录，**当天状态未测**。当前对外口径以 README 质量闸门表为准：core 5,594 通过 / 7 失败 / 34 忽略；webui 7,354 通过 / 0 失败（2026-12-07 复测，2026-12-11 复核引用）。
