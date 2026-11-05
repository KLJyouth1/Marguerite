# 2026-11-04 冻结窗收口执行包

> 本文只提供方案与命令；编写时没有执行任何 git 写操作、构建或 `verify.sh`。
> 执行前必须进入真正冻结窗：其他会话停止改源码、停止 Cargo/npm/Playwright、停止另一份 `verify.sh`。

## 0. 当前快照与不可违反的口径

2026-11-04 本次只读快照：

- 暂存路径：**765**；`MM` **71**、`M ` **521**；`core/src` 的 `MM + M ` 仍为 **180**。
- 未跟踪文件共 **1608**，其中本包识别出 **141 个必须纳入跟踪的关键文件**；其余主要是 `artifacts/`、`bench/`、`.qa-tmp`、研究和截图，不得顺带加入。
- `webui/playwright.config.ts` **不是未跟踪文件**，当前是 `MM`；它必须随 B2 提交，但不计入 141。
- 今天尚未取得本次 `verify.sh --clean --all` 的全绿证据。任何局部分批绿都不能替代最后的 37 项闸门。

### 0.1 为什么每批都必须使用 pathspec commit

当前真实 index 已有 765 个路径。裸 `git commit -m ...` 会把**整个 index**一次提交，不是只提交本批。因此本文统一使用：

```powershell
git commit -m "<type>(<scope>): <summary>" -- <本批 pathspec>
```

`git commit -- <pathspec>` 只提交指定路径的当前工作树内容，其他暂存路径留在后续批次。**每批提交命令末尾的 pathspec 不得删。**

禁止：

```powershell
git add -A
git add .
git commit --no-verify
git reset --hard
```

### 0.2 每批固定自检

下列命令在仓库根执行。每批先做：

```powershell
git diff --check HEAD -- <本批 pathspec>
git diff --stat HEAD -- <本批 pathspec>
python scripts/check-commit-consistency.py
python scripts/check-secrets.py
```

提交时让正常 pre-commit hook 运行，不得跳过。若一致性审计指出未跟踪引用，回到第 1 节补文件，不要删 import/mod 来消红。

---

## 1. 阶段 0：先补齐 141 个关键未跟踪文件（不提交）

这一步的目的，是让 `check-commit-consistency.py` 在任何分批提交前就能看到完整引用面。只加入白名单，不加入其他未跟踪产物。

### 1.1 core：13

```powershell
git add -- core/examples/media_edit_demo.rs core/src/agent/network_recovery.rs core/src/gateway/chat_turn_recovery.rs core/src/gateway/session_load_bench.rs core/src/gateway/session_read.rs core/src/gateway/session_search.rs core/src/governance/scenario_policy.default.yaml core/src/harness_evo/mod.rs core/src/harness_evo/tests.rs core/src/persistence/upgrade_guard.rs core/src/tests/test_serialization.rs core/tests/chat_turn_panic.rs core/tests/process_turn_resume.rs
```

### 1.2 scripts：19

```powershell
git add -- scripts/packs/run_pack.py scripts/check-hardcoded-values.py scripts/hardcoded-baseline.json scripts/check-gate-coverage.py scripts/gate-coverage-baseline.json scripts/check-design-authority.py scripts/design-authority-baseline.json scripts/check-doc-claim-contracts.py scripts/doc-claim-contracts.json scripts/check-doc-quality.py scripts/check-doc-size.py scripts/check-disk-budget.py scripts/check-installed-build.py scripts/check-pricing-config.py scripts/check-simple-task-latency.mjs scripts/check-website-links.py scripts/check-website-prices.py scripts/check-website-runtime.cjs scripts/check-website-authority.py
```

说明：`check-gate-coverage.py` 的 baseline 明确登记了 11 个“刻意孤儿”脚本；缺文件本身也会使覆盖审计失败。`check-website-authority.py` 是 `--website` 独立门禁；`scripts/evidence/` 图片不是本次 `--all` 的必要输入，不在本批白名单。

### 1.3 WebUI：86

以下三个目录没有 `.qa-tmp`，可以按目录精确加入；不要加入 `webui/.qa-tmp` 或 `webui/tmp-formation-e2e.mjs`。

```powershell
git add -- webui/src webui/e2e webui/scripts
```

完整清单见附录 A：B3 专项 17 个，B2 主壳/对话/测试 69 个。

### 1.4 GUI：21

当前 `gui/src-tauri` 的未跟踪项全部是本次权限、恢复和更新探针所需文件：

```powershell
git add -- gui/src-tauri
```

完整清单见附录 A。

### 1.5 pyengine：2

```powershell
git add -- pyengine/tests/test_memory_meta_readonly.py pyengine/tests/unit/engine/test_platform_hint_channel_wiring.py
```

### 1.6 阶段 0 验收

```powershell
python scripts/check-commit-consistency.py
python scripts/check-secrets.py
git status --porcelain=v1 --untracked-files=all
```

要求：一致性审计 `referenced_untracked=0`、`tracked_reference_missing=0`。若仍非 0，停止分批，不得用删引用或放宽脚本解决。

---

## 2. 八批执行顺序总表

排序判据：先让门禁与 runner 可追踪，再保证 core 可编译；文案先于使用它的 UI；专项组件先于主壳挂载；侧车和桌面前置齐全后才打包；文档最后对齐实测事实。

| 顺序 | 批次 | 文件数（当前快照） | 关键文件 | 依赖与验证 |
|---|---|---:|---|---|
| **1** | **B7 门禁脚本与 CI** | **46** | `verify.sh`、`check-commit-consistency.py`、`check-gate-coverage.py`、`check-hardcoded-values.py`、两个 baseline、`run_pack.py` | 无源码编译依赖；脚本自测 + 两个静态门禁。第一批试水。 |
| **2** | **B1 core 引擎与清单** | **274** | `tool_cycle.rs`、`network_recovery.rs`、`test_serialization.rs`、`packs.rs`、`session_read/search.rs`、`Cargo.lock` | 依赖 B7 的 runner/门禁；`cargo check --all-targets` + 真实音频执行。 |
| **3** | **B4 六语种与 i18n** | **7** | 六个 locale、`i18n.test.ts` | 在 B3/B2 之前提交完整键集；跑 i18n 守卫，避免 UI 中间提交缺键。 |
| **4** | **B3 WebUI 专项功能** | **49** | `capabilities/packs/`、`features/formation/`、media-edit、turn-changeset、turn-summary、cost-visibility | 依赖 B1 RPC、B7 runner、B4 文案；packs 单测 + 真 RPC e2e。 |
| **5** | **B2 WebUI 主壳、对话与 e2e 判据** | **429** | `App.vue`、`ChatView.vue`、`PackPanel.vue`、`playwright.config.ts`、三态 reporter、恢复卡、缓存/虚拟滚动 | 依赖 B3 组件和 B4 文案；typecheck + 专项单测 + 三态门禁。 |
| **6** | **B5 Python 侧车** | **20** | `pyengine/**`、两个未跟踪测试 | 独立侧车层；`verify.sh --pyengine`。 |
| **7** | **B6 桌面、安装器与 TUI** | **43** | `gui/**`、`installer/**`、`tui/Cargo.toml`、安装资源 runner、`packs.rs` 资源路径后续修正 | 依赖 B1/B2/B4/B5；GUI 守卫 + 资源存在/哈希一致。 |
| **8** | **B8 文档、根元数据与交付记录** | **41** | `docs/**`、README/CHANGELOG/AGENTS、交付记录、本 runbook | 最后对齐事实；文档链接/README 检查后进入最终 37 项。 |

> B6 的 43 包含对 B1 `packs.rs` 的一次后续打包修正，所以八批条目总数不等于唯一文件数。

---

## 3. 第一批：B7 门禁脚本与 CI（15 分钟内验证）

### 3.1 添加与提交

```powershell
git add -u -- scripts .github/workflows/ci.yml

git diff --check HEAD -- scripts .github/workflows/ci.yml
git diff --stat HEAD -- scripts .github/workflows/ci.yml
python scripts/check-commit-consistency.py --self-test
python scripts/check-design-authority.py --self-check
python scripts/check-doc-claim-contracts.py --self-check
python scripts/check-doc-quality.py --selftest
python scripts/check-commit-consistency.py
python scripts/check-gate-coverage.py
python scripts/check-hardcoded-values.py
python scripts/check-secrets.py

git commit -m "chore(verify): close gate coverage and hardcoded value checks" -- scripts .github/workflows/ci.yml
```

本地批验证只跑脚本自测和静态扫描，不触发构建，适合作为 15 分钟试水。正常 commit 若触发 pre-commit，必须等待它结束，不得 `--no-verify`。

**第一批就是 B7。** 它先把“什么叫通过”固定下来，失败不会掩盖后续源码缺陷，也不会引入新的生产行为。

---

## 4. 第二批：B1 core 引擎与清单

### 4.1 添加与提交

```powershell
git add -u -- core Cargo.lock

git diff --check HEAD -- core Cargo.lock
git diff --stat HEAD -- core Cargo.lock
python scripts/check-commit-consistency.py
python scripts/check-secrets.py

$env:CARGO_TARGET_DIR='E:\cargo-target\closeout-b1'
cargo check -p marguerite-core --all-targets
cargo test -p marguerite-core --lib gateway::packs::tests::real_audio_trim_end_to_end -- --ignored --nocapture
cargo build -p marguerite-core --bin marguerite-core

git commit -m "feat(core): integrate engine runtime recovery governance and packs" -- core Cargo.lock
```

要求：`cargo check` 0 error；真实音频测试必须真走 `packs_execute → scripts/packs/run_pack.py`，不得用 mock 顶替。

---

## 5. 第三批：B4 六语种与 i18n

### 5.1 为什么不拆 locale hunks

六个 locale 同时包含网络恢复、禁网、回执、packs 与既有文案。按任务拆 hunk 会造成六语言键集在中间提交漂移。这里采用**六文件同批整文件提交**，并放在 B3/B2 前：允许文案先于 UI，不允许 UI 先缺键。`packs.image.blocker.executor` 必须保留，继续如实标注图像执行器未接入。

### 5.2 添加与提交

```powershell
git add -u -- webui/src/locales webui/src/i18n

git diff --check HEAD -- webui/src/locales webui/src/i18n
git diff --stat HEAD -- webui/src/locales webui/src/i18n
Set-Location webui
node scripts/check-i18n.mjs
node scripts/check-channel-catalog-i18n.mjs
npx vitest run src/i18n.test.ts
Set-Location ..
python scripts/check-commit-consistency.py
python scripts/check-secrets.py

git commit -m "feat(i18n): align six locales for recovery receipts and packs" -- webui/src/locales webui/src/i18n
```

---

## 6. 第四批：B3 WebUI 专项功能

### 6.1 添加与提交

```powershell
git add -u -- webui/src/features webui/src/capabilities

git diff --check HEAD -- webui/src/features webui/src/capabilities
git diff --stat HEAD -- webui/src/features webui/src/capabilities
Set-Location webui
npx vitest run src/capabilities/packs/packs.test.ts src/features/formation/FormationDock.test.ts src/features/formation/api.test.ts src/features/turn-changeset/model.test.ts src/features/turn-summary/turnMetrics.test.ts
Set-Location ..
python scripts/check-commit-consistency.py
python scripts/check-secrets.py
```

### 6.2 真 RPC 验收（不使用 reporter flag）

```powershell
$listener=[System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback,0)
$listener.Start(); $port=($listener.LocalEndpoint).Port; $listener.Stop()
$env:OPENSQUILLA_WEBUI_BASE_URL="http://127.0.0.1:$port"
$env:MARGUERITE_CORE_BIN='E:\cargo-target\closeout-b1\debug\marguerite-core.exe'
Set-Location webui
npx playwright test e2e/capability-packs.spec.ts --project=chromium --workers=1 --retries=0
Set-Location ..
```

必须看到真实 `bytes`、`ffprobeDurationSec=30`（±0.20s）、产物 HTTP 200、`SUMMARY PASS=1 FAILED=0 UNVERIFIED=0`，然后：

```powershell
git commit -m "feat(webui): wire capability packs and focused feature surfaces" -- webui/src/features webui/src/capabilities
```

---

## 7. 第五批：B2 WebUI 主壳、对话与 e2e 判据

### 7.1 共享文件处置

- `App.vue`：**不拆，整文件归入 B2**。B3 已先提交 Formation/packs 组件，B2 再提交挂载与主壳，避免只提交 import 或只提交组件的一半。
- `ChatView.vue`：**不拆，整文件归入 B2**。网络恢复、消息定位、虚拟滚动与既有对话改造共享大量状态，拆 hunk 的风险高于同批评审。
- 六 locale 已在 B4 完整提交，本批不再碰。

### 7.2 添加、验证与提交

```powershell
git add -u -- webui

git diff --check HEAD -- webui/src webui/e2e webui/scripts webui/public webui/package.json webui/package-lock.json webui/playwright.config.ts ':(exclude)webui/src/features' ':(exclude)webui/src/capabilities' ':(exclude)webui/src/locales' ':(exclude)webui/src/i18n'
git diff --stat HEAD -- webui/src webui/e2e webui/scripts webui/public webui/package.json webui/package-lock.json webui/playwright.config.ts ':(exclude)webui/src/features' ':(exclude)webui/src/capabilities' ':(exclude)webui/src/locales' ':(exclude)webui/src/i18n'
Set-Location webui
npm run typecheck
npx vitest run src/components/chat/ChatTurnRecoveryBanner.test.ts src/composables/useDynamicWindow.test.ts src/composables/chat/useChatHistory.cache.test.ts src/utils/chat/messageTarget.test.ts
$env:E2E_THREE_STATE_DEMO='1'
npx playwright test e2e/three-state-example.spec.ts --project=chromium --workers=1 --retries=0 --grep "setup aborts"
# 上一条必须 exit 1，且 SUMMARY PASS=0 FAILED=0 UNVERIFIED=1。
npx playwright test e2e/three-state-example.spec.ts --project=chromium --workers=1 --retries=0 --grep "runs and passes"
# 上一条必须 exit 0，且 SUMMARY PASS=1 FAILED=0 UNVERIFIED=0。
Remove-Item Env:E2E_THREE_STATE_DEMO
Set-Location ..
python scripts/check-commit-consistency.py
python scripts/check-secrets.py

git commit -m "feat(webui): integrate conversation shell and three-state e2e reporting" -- webui/src webui/e2e webui/scripts webui/public webui/package.json webui/package-lock.json webui/playwright.config.ts ':(exclude)webui/src/features' ':(exclude)webui/src/capabilities' ':(exclude)webui/src/locales' ':(exclude)webui/src/i18n'
```

---

## 8. 第六批：B5 Python 侧车

```powershell
git add -u -- pyengine

git diff --check HEAD -- pyengine
git diff --stat HEAD -- pyengine
bash scripts/verify.sh --pyengine
python scripts/check-commit-consistency.py
python scripts/check-secrets.py

git commit -m "feat(pyengine): align sidecar contracts and regression coverage" -- pyengine
```

`[SKIP]` 不算通过；如果解释器或依赖缺失，先补齐环境，不得把跳过当绿色。

---

## 9. 第七批：B6 桌面、安装器与 TUI

### 9.1 打包前必须补的 runner 路径

根目录 `scripts/packs/run_pack.py` 已在 B7 跟踪，但这**不等于安装包携带它**。当前 `packs.rs` 的 `current_exe` 候选没有显式覆盖 Tauri 的 `resources/scripts/packs` 布局，因此只做复制仍可能运行时报 `PACK_RUNNER_MISSING`。

冻结窗先完成两项：

1. 在 `core/src/gateway/packs.rs::runner_candidates` 的 exe 候选中加入：

```rust
out.push(dir.join("resources").join("scripts").join("packs").join("run_pack.py"));
```

2. 物化资源并核对：

```powershell
New-Item -ItemType Directory -Path gui/src-tauri/resources/scripts/packs -Force
Copy-Item scripts/packs/run_pack.py gui/src-tauri/resources/scripts/packs/run_pack.py -Force
Test-Path gui/src-tauri/resources/scripts/packs/run_pack.py
(Get-FileHash scripts/packs/run_pack.py).Hash -eq (Get-FileHash gui/src-tauri/resources/scripts/packs/run_pack.py).Hash
```

不得删除 `packs.image.blocker.executor`；音频真执行不代表图像执行器已接入。

### 9.2 添加、验证与提交

```powershell
git add -u -- gui installer tui/Cargo.toml core/src/gateway/packs.rs
git add -- gui/src-tauri/resources/scripts/packs/run_pack.py

git diff --check HEAD -- gui installer tui/Cargo.toml core/src/gateway/packs.rs
git diff --stat HEAD -- gui installer tui/Cargo.toml core/src/gateway/packs.rs
bash scripts/verify.sh --gui
python scripts/check-version-sync.py
python scripts/check-commit-consistency.py
python scripts/check-secrets.py

git commit -m "fix(desktop): align shell permissions and ship pack runner" -- gui installer tui/Cargo.toml core/src/gateway/packs.rs
```

资源存在只证明打包输入齐全；真正安装版可用仍需后续 `--release` 的侧车启动冒烟，不得提前声称。

---

## 10. 第八批：B8 文档、根元数据与交付记录

```powershell
git add -u -- docs deliverables AGENTS.md CHANGELOG.md README.md README.zh-Hans.md THIRD_PARTY_NOTICES.md
git add -- docs/audit/2026-11-04-closeout-runbook.md

git diff --check HEAD -- docs deliverables AGENTS.md CHANGELOG.md README.md README.zh-Hans.md THIRD_PARTY_NOTICES.md
git diff --stat HEAD -- docs deliverables AGENTS.md CHANGELOG.md README.md README.zh-Hans.md THIRD_PARTY_NOTICES.md
python scripts/check-doc-links.py
python scripts/check-readme-claims.py
python scripts/check-commit-consistency.py
python scripts/check-secrets.py

git commit -m "docs(closeout): align release evidence and repository guidance" -- docs deliverables AGENTS.md CHANGELOG.md README.md README.zh-Hans.md THIRD_PARTY_NOTICES.md
```

两份记录类文件（`docs/audit/2026-11-03-untracked-manifest.md`、`deliverables/gstack/smoke-gateway-2026-08-17.md`）仍需 owner 确认；若不确认，先不要提交 B8，不能用删除文件代替归属裁决。

---

## 11. 最终 `verify.sh --clean --all` 前置与执行

### 11.1 独占环境

使用专用 target：

```text
CARGO_TARGET_DIR=E:\cargo-target\closeout-verify-20261104
```

理由：`--clean` 会在这个 target 内执行 `cargo clean -p marguerite-core`。复用别人的 target 会删除/重建别人正在用的产物，也会遇到 `LNK1104` / `os error 5`。专用目录只供这一次闸门使用，其他会话不得写入。

其他前置：

- 只保留一份 `verify.sh`；`WEBUI_E2E_PORT` 默认 18877 必须空闲，必要时显式换一个确认空闲的端口。
- 停止其他 Cargo、npm、Playwright、Tauri 构建和会写源码的会话；验证中途改文件会使本次证据失效。
- 确认 `webui/dist` 是本次最新构建；缺失时脚本会补建，但不能拿陈旧 dist 证明当前源码。
- 确认 Python、Node、Playwright 浏览器、ffmpeg/ffprobe 可用；缺工具造成的 `[SKIP]` 不是通过。
- 日志直接重定向到文件，不能用管道尾部状态代替闸门退出码。
- 历史记录约 25–40 分钟；冻结窗预留至少 45 分钟。该数值是环境预算，不是完成承诺。

### 11.2 执行（Git Bash）

```bash
export CARGO_TARGET_DIR=/e/cargo-target/closeout-verify-20261104
export WEBUI_E2E_WORKERS=2
mkdir -p /e/agent-work/closeout-runbook
bash scripts/verify.sh --clean --all > /e/agent-work/closeout-runbook/verify-clean-all.log 2>&1
rc=$?
printf 'VERIFY_EXIT=%s\n' "$rc"
```

若 18877 被占用，先停止占用者或设置一个确认空闲的 `WEBUI_E2E_PORT`，再启动；不要让两份 e2e 共用端口。

### 11.3 收口判定

必须同时满足：

1. `VERIFY_EXIT=0`；
2. 37 项均有本次 `[PASS]` 证据；
3. 没有 `[FAIL]`；
4. 没有 `[SKIP]`。脚本当前允许“有跳过仍 exit 0”，但仓库铁律更严格：**跳过不算通过**；
5. 日志是在冻结窗内、同一份源码上产生的。

### 11.4 非 0 的三分法

| 类别 | 识别 | 处理 |
|---|---|---|
| **编译/契约阻断** | `error[E…]`、`could not compile`、TypeScript/Vue 错误、`referenced_untracked`、`tracked_reference_missing`；`LNK1104`/`os error 5` 另先判锁占用 | 先修缺失文件/接口；锁占用属于环境冲突，不误改源码。 |
| **测试失败** | Rust `FAILED`、pytest `FAILED/ERROR`、Playwright 断言失败、测试基线下降、真实 pack 的 `PACK_*` 失败 | 保留失败名单，根修实现或测试环境；不得改断言、抬基线、加 sleep/retry。 |
| **脚本自身/环境错误** | checker 不存在、checker `SyntaxError`、解释器参数错误、退出码 2、工具缺失导致无法取证 | 修门禁脚本或补环境；`[SKIP]` 单列 UNVERIFIED，不能算产品失败，也不能算通过。 |

### 11.5 中途被别人的构建撞了

- 保留本次日志与真实退出码，标为环境冲突，不把它当代码回归，也不接着跑“剩余部分”拼成一次全绿。
- 等所有外部构建和写文件停止；不要强杀不属于自己的进程。
- 换一个新的 target（例如 `E:\cargo-target\closeout-verify-20261104-r2`）和确认空闲的 e2e 端口，从 `--clean --all` 开头重跑一次完整闸门。
- 旧 target 不手动清理，避免误删仍在使用的产物。

---

## 12. 最可能在收口时炸的两个点

1. **共享文件与引用面不完整**：`App.vue`、`ChatView.vue`、locale、core 新模块只要漏一个文件，`check-commit-consistency` 会在第一项就停止后续构建；普通 `git commit` 又会把 765 项一次性带走。必须坚持阶段 0 白名单 + 每批 pathspec。
2. **全闸门环境耦合**：共享 target/18877 并发会造成锁与互杀；`third_party_integration` 或其他工具缺失产生 `[SKIP]` 时，脚本仍可能 exit 0。最终必须人工核对 37 个 PASS 和零 SKIP，不能只看退出码。

---

## 附录 A：141 个关键未跟踪文件完整清单

### A.1 core（13）

```text
core/examples/media_edit_demo.rs
core/src/agent/network_recovery.rs
core/src/gateway/chat_turn_recovery.rs
core/src/gateway/session_load_bench.rs
core/src/gateway/session_read.rs
core/src/gateway/session_search.rs
core/src/governance/scenario_policy.default.yaml
core/src/harness_evo/mod.rs
core/src/harness_evo/tests.rs
core/src/persistence/upgrade_guard.rs
core/src/tests/test_serialization.rs
core/tests/chat_turn_panic.rs
core/tests/process_turn_resume.rs
```

### A.2 scripts（19）

```text
scripts/packs/run_pack.py
scripts/check-hardcoded-values.py
scripts/hardcoded-baseline.json
scripts/check-gate-coverage.py
scripts/gate-coverage-baseline.json
scripts/check-design-authority.py
scripts/design-authority-baseline.json
scripts/check-doc-claim-contracts.py
scripts/doc-claim-contracts.json
scripts/check-doc-quality.py
scripts/check-doc-size.py
scripts/check-disk-budget.py
scripts/check-installed-build.py
scripts/check-pricing-config.py
scripts/check-simple-task-latency.mjs
scripts/check-website-links.py
scripts/check-website-prices.py
scripts/check-website-runtime.cjs
scripts/check-website-authority.py
```

### A.3 WebUI 专项功能（17）

```text
webui/src/capabilities/packs/packs.test.ts
webui/src/features/cost-visibility/ByokStatusCard.test.ts
webui/src/features/formation/FormationDock.test.ts
webui/src/features/formation/FormationDock.vue
webui/src/features/formation/FormationView.test.ts
webui/src/features/formation/api.test.ts
webui/src/features/formation/guard.test.ts
webui/src/features/media-edit/model.test.ts
webui/src/features/media-edit/noRoute.guard.test.ts
webui/src/features/turn-changeset/SessionTimelinePanel.test.ts
webui/src/features/turn-changeset/TurnChangeSetList.test.ts
webui/src/features/turn-changeset/model.test.ts
webui/src/features/turn-changeset/timelineModel.test.ts
webui/src/features/turn-changeset/useSessionTimeline.test.ts
webui/src/features/turn-changeset/useTurnChangeSet.test.ts
webui/src/features/turn-summary/TurnSummaryCard.test.ts
webui/src/features/turn-summary/turnMetrics.test.ts
```

### A.4 WebUI 主壳、对话与测试（69）

```text
webui/e2e/capability-packs.spec.ts
webui/e2e/shell-viewport.spec.ts
webui/e2e/silent-failures.spec.ts
webui/e2e/three-state-example.spec.ts
webui/e2e/three-state-reporter.mjs
webui/scripts/check-status-event-kinds.mjs
webui/src/components/GatewayFailureBanner.test.ts
webui/src/components/ModalShell.test.ts
webui/src/components/UpdateDialog.test.ts
webui/src/components/boot/BootOrchestra.test.ts
webui/src/components/boot/bootGate.test.ts
webui/src/components/chat/AssistantMessage.receipt.test.ts
webui/src/components/chat/ChatComposer.affordance.test.ts
webui/src/components/chat/ChatMessageList.virtual.bench.test.ts
webui/src/components/chat/ChatMessageList.virtual.test.ts
webui/src/components/chat/ChatTurnRecoveryBanner.test.ts
webui/src/components/chat/ChatTurnRecoveryBanner.vue
webui/src/components/chat/FileChangesDrawer.acceptAll.test.ts
webui/src/components/chat/SystemMessage.errorCard.test.ts
webui/src/components/chat/WorkEvidenceStrip.test.ts
webui/src/components/pet/pet3d/canvasHealth.test.ts
webui/src/components/pet/petCapabilities.test.ts
webui/src/components/pet/petCardPlacement.test.ts
webui/src/components/pet/petOcclusion.test.ts
webui/src/components/pet/petPreference.test.ts
webui/src/components/pet/petPulse.test.ts
webui/src/components/pet/skins.test.ts
webui/src/components/settings/CustomProvidersSection.test.ts
webui/src/components/shell/BottomSheetHost.test.ts
webui/src/components/shell/DockHost.test.ts
webui/src/components/shell/DockTaskFeed.test.ts
webui/src/components/shell/ShellM0Demo.vue
webui/src/components/shell/TopDropPanel.test.ts
webui/src/components/shell/TopbarStatusBand.test.ts
webui/src/components/shell/shellM0Demo.ts
webui/src/composables/chat/chatColumnLayout.test.ts
webui/src/composables/chat/chatHistoryCache.ts
webui/src/composables/chat/taskAxis.guard.test.ts
webui/src/composables/chat/useChatHistory.cache.bench.test.ts
webui/src/composables/chat/useChatHistory.cache.test.ts
webui/src/composables/chat/useChatSend.resumeInterrupted.test.ts
webui/src/composables/chat/useChatSend.retry.test.ts
webui/src/composables/chat/useChatSidebarPanels.taskAxis.test.ts
webui/src/composables/chat/useWorkEvidence.test.ts
webui/src/composables/shell/shellLayout.test.ts
webui/src/composables/shell/shellLayoutStore.test.ts
webui/src/composables/shell/shellLayoutStore.ts
webui/src/composables/shell/shellShortcuts.test.ts
webui/src/composables/shell/useShellShortcuts.test.ts
webui/src/composables/ui/tipPlacement.test.ts
webui/src/composables/useDynamicWindow.test.ts
webui/src/composables/useDynamicWindow.ts
webui/src/directives/tip.test.ts
webui/src/router/primaryRail.test.ts
webui/src/styles/chat-surface-v2.virtual.contract.test.ts
webui/src/styles/layers.contract.test.ts
webui/src/styles/layers.ts
webui/src/utils/chat/errorCardClearance.test.ts
webui/src/utils/chat/messageTarget.test.ts
webui/src/utils/chat/messageTarget.ts
webui/src/utils/chat/providerFailure.test.ts
webui/src/utils/chat/taskAxis.test.ts
webui/src/utils/chat/turnOrder.test.ts
webui/src/utils/gatewayFailure.test.ts
webui/src/utils/updateStatePreservation.test.ts
webui/src/views/MiniappView.test.ts
webui/src/views/PetOverlayView.telemetry.test.ts
webui/src/views/ReviewReportView.test.ts
webui/src/views/TaskOverlayView.test.ts
```

### A.5 GUI（21）

```text
gui/src-tauri/capabilities/conversation-float.json
gui/src-tauri/examples/update_probe.rs
gui/src-tauri/permissions/autogenerated/app_version_info.toml
gui/src-tauri/permissions/autogenerated/check_for_updates.toml
gui/src-tauri/permissions/autogenerated/conversation_float_show.toml
gui/src-tauri/permissions/autogenerated/diagnostics_export_status.toml
gui/src-tauri/permissions/autogenerated/dismiss_update_recovery.toml
gui/src-tauri/permissions/autogenerated/download_update.toml
gui/src-tauri/permissions/autogenerated/export_diagnostics_bundle.toml
gui/src-tauri/permissions/autogenerated/install_downloaded_update.toml
gui/src-tauri/permissions/autogenerated/launch_downloader.toml
gui/src-tauri/permissions/autogenerated/open_url.toml
gui/src-tauri/permissions/autogenerated/pet_overlay_reset_background.toml
gui/src-tauri/permissions/autogenerated/restart_app.toml
gui/src-tauri/permissions/autogenerated/reveal_path.toml
gui/src-tauri/permissions/autogenerated/rollback_update.toml
gui/src-tauri/permissions/autogenerated/task_ball_hide.toml
gui/src-tauri/permissions/autogenerated/task_ball_show.toml
gui/src-tauri/permissions/autogenerated/update_preflight.toml
gui/src-tauri/permissions/autogenerated/update_recovery_state.toml
gui/src-tauri/src/recovery.rs
```

### A.6 pyengine（2）

```text
pyengine/tests/test_memory_meta_readonly.py
pyengine/tests/unit/engine/test_platform_hint_channel_wiring.py
```

### A.7 冻结窗新增、不是当前未跟踪清单的一部分

```text
gui/src-tauri/resources/scripts/packs/run_pack.py  # 从已跟踪根 runner 物化
# docs/audit/2026-11-04-closeout-runbook.md       # 本文，随 B8
```

## 13. 执行修正：新增 B0=245，B7 缩为 27

2026-11-04 实际执行时发现，提交一致性审计的 **148 处引用**只对应 **117 个唯一目标**；它们与本 runbook 的 141 个白名单文件仅交集 **13 个**，合并去重后为 **245 个文件**（104 个仅来自审计目标、128 个仅来自白名单）。

B0 的 245 项包含原 B7 的 19 个脚本/runner 文件，因此 B0 先提交后，B7 的可提交差异只剩 **27 个文件**。相应口径调整为：

- **B0：245 个引用目标与白名单并集文件**；
- **B7：27 个剩余脚本与 CI 文件**，不再沿用原 46 文件计数。

本次执行状态（不得误读为成功）：B0 临时 index 已精确暂存 245 项，未发现数据库、`.qa-tmp`、日志截图或超过 1 MiB 的文件，密钥门禁 exit 0；但正常 pre-commit 在这 245 项成为 tracked 后又发现 **54 处引用、36 个唯一目标**不在该临时 index 中，提交被拒绝。B0 与 B7 均未创建 commit，未扩批、未绕 hook。后续必须先决定这 36 个二阶目标的归属，再恢复提交。

## 14. 部分提交与 hook 的语义冲突：引用闭包解法（天花板 500）

`git commit -- <pathspec>` 会让 pre-commit 看到“HEAD + 本批路径”的部分 index，而 `check-commit-consistency.py:271-276` 使用 `git ls-files -z` 读取的是这个视图，不是真实 index 的全部暂存项。因此部分提交必须把**引用闭包**一次带齐，不能只改 index 的使用方式。

闭包算法：从本批路径开始，以 `HEAD + 当前批次` 为 tracked 集合，调用一致性脚本自己的 `collect_references` / `classify_reference`，把所有 `referenced_untracked` 目标并入下一批，直到新增为 0。**累计超过 500 项立即停止，不得提交。**

本次实测闭包曲线：

| 轮次 | 新增 | 累计 | 禁用产物 / 大文件 |
|---|---:|---:|---|
| 起点 B0 | — | 245 | 无 |
| 第 1 轮 | 36 | 281 | 无 |
| 第 2 轮 | 7 | 288 | 无 |
| 第 3 轮 | 3 | 291 | 无 |
| 第 4 轮 | 0 | 291 | 闭包完成 |

闭包内密钥门禁 exit 0，pre-commit 的一致性审计达到 `referenced_untracked=0 / tracked_reference_missing=0`，证明闭包解法有效。但提交仍未发生：后续 core 单测为 **5428 passed / 6 failed / 34 ignored**，clippy 为 **53 previous errors**，正常 hook 拒绝提交。B7 未继续，未绕 hook、未扩批。恢复前必须先处理这些真实测试/静态检查失败，不能把一致性 0 当作整批可提交。

## 15. 闭包恢复、收尾证据与本轮 pre-commit 阻断（只追加）

- 前次闭包四轮曲线保留为 **245 → 281 → 288 → 291（新增 0）**。语义冲突不变：`git commit -- <pathspec>` 给 hook 提供的是「HEAD + 本批路径」部分 index，而不是真实 index 的全部暂存项；因此必须按同一批路径求引用闭包，不能用换 index 的方式绕过。
- 本轮以原 B0 245 项加 36 个核心源码/测试文件为候选，去重后 **266** 项；重新计算曲线为 **266 → 302 → 309 → 312（新增 0）**，最终 `references=4690 / referenced_untracked=0 / tracked_reference_missing=0`，低于 500 天花板。闭包内 `.msi/.exe/.zip/.db` 为 **0**。
- 收尾证据：provider 与 security 两条超时测试分别 exact PASS；全量 lib 单线程为 **5434 passed / 0 failed / 34 ignored，exit 0**；`cargo clippy -p marguerite-core --lib --all-targets` 为 **0 error / 0 warning，exit 0**；`cargo check -p marguerite-core --all-targets` exit 0。
- B0 本批暂存为 **312 files changed**，密钥扫描 exit 0（11132 shipping files）。唯一一次正常 `git commit -- <同一路径清单>` 的 pre-commit 返回 exit 1：core 测试为 **5430 passed / 4 failed / 34 ignored**，失败为 `context::continuity` 两条、`review_taskball_contract`、`review::apply::workspace_dirty_flips_after_a_real_apply`；其余 hook 检查通过。B0 未创建 commit，未重试，B7、rebase、push 与 Pages 部署验证均未启动。
- 阻断后只读自验：`check-hardcoded-values.py` / `check-capability-claims.py` / `check-gate-coverage.py` / `check-commit-consistency.py` 均 exit 0，未见 `[SKIP]`；一致性审计为 `references=4690 / referenced_untracked=0 / tracked_reference_missing=0`。真实 `git status --porcelain` 为 **1083** 行：908 带暂存状态、80 带未暂存状态、156 未跟踪（分类可重叠，总数不相加）。

## 16. License 批次再证：pathspec 与 pre-commit 视图冲突（2026-11-05）

- 26 个许可文件 pathspec 提交被抓取日志证实失败在首项一致性审计，而非构建或测试：`references=4377 / referenced_untracked=148 / tracked_reference_missing=0 / unique_untracked_targets=117`，随后闸门停止后续构建与测试。完整输出留存于 `E:\agent-work\license-commit\commit-capture.log`。
- 代码证据：`.git/hooks/pre-commit:20-27` 直接运行 `bash scripts/verify.sh --fast` 并在非零时拒绝；`scripts/check-commit-consistency.py:261-276` 把“存在但不在 tracked 集合”判为 `referenced_untracked`，其中 tracked 来自 `git ls-files -z`。pathspec 给 hook 的部分 index 不包含真实索引里其他批次的目标，于是 26 文件自身完整也会被扩大引用面判红。
- 对照实验：不加 pathspec、不改临时索引时，同一工作树完整索引审计为 `references=4703 / referenced_untracked=0 / tracked_reference_missing=0 / unique_untracked_targets=0`。因此这不是用未限定 `git diff --cached` 统计提交面过大，也不是 hook 静默吞输出，而是 **pathspec 与 `git ls-files` 的一致性视图冲突**；后续若不能提交完整自洽索引，必须求引用闭包或先提交依赖批次，不得 `--no-verify`。
