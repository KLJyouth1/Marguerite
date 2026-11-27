# 仓库整理与前后端改进方案（2026-11-20）

> 范围：`D:\Downloads\Marguerite`（HEAD `2101092` / master，origin `KLJyouth1/Marguerite`，领先 13 / 落后 4）。
> 证据等级：本文件中的数字均为本轮在本机实测；标注「文档口径」的引用来自仓库内已有记录，不代表本轮复跑。

---

## 0. 一句话结论

仓库的**产品代码是完整的四入口架构**（CLI / TUI / Tauri 壳 / Vue 控制台 + Python 侧车 + 独立 workbench + 多租户 server），
但**发布面被两件事卡住**：① 索引落后工作树 1,528 条改动，fresh clone 必然缺文件（R17 已实证）；
② 0.2.25 没有对应安装包，`deliverables/installers` 最新只到 0.2.17。
本轮已清掉 **1.37 GB** 可再生的旧文件并把不可再生的小件备份到私有库，**没有删除任何已跟踪文件**。

---

## 1. 本轮清理账单（已执行）

### 1.1 已删除（全部为未跟踪 / 被忽略，git 无法感知）

| 目标 | 体积 | 依据 |
|---|---:|---|
| `_archive/`（旧 Electron 桌面 581 MB、合并前快照 116 MB、旧 Web 产品 4 MB、v1.0 包 2 MB） | 704 MB | `git ls-files _archive` = 0；`docs/UNIFIED_WORKBENCH_MERGE_PLAN.md:156` 本就要求「移至外部备份位置，仓库内只保留清单」 |
| `ppt-qa/`（2026-11-11/12 的 PPT QA 渲染与日志） | 219 MB | `git ls-files` = 0；全仓文档 0 引用 |
| `temp/blender-dl/`（`blender-4.5.9-windows-x64.zip`） | 399 MB | 可从 blender.org 重下 |
| `temp/pkg-stage-220506/` | 53 MB | 过期打包暂存区（2026-10-18） |
| `pages/`（5 个静态 HTML 原型） | 0.13 MB | `.gitignore:194` 明确「本机生成的静态预览页，非源码」 |
| 根级散件：`_a1.txt`、`鍐呯疆`、`.probe-write-test.txt`、`head-baseline.json`、`N_package_{app,full}.cmd.txt` | 0.4 MB | 前两个 0 字节；`head-baseline.json` 全仓 `git grep` 零引用 |

**合计删除约 1.37 GB。**

### 1.2 已备份

| 去处 | 内容 | 体积 |
|---|---|---|
| GitHub 私有库 `KLJyouth1/Marguerite-archive`（main，commit `archive: Marguerite old non-tracked files (2026-11-20)`） | `_archive/marguerite-agent-web/`、`_archive/superseded-builds/`、v1.0 的两个整包、`pages/`、根级散件、`MANIFEST.md` | 123 文件 / 6.74 MB |
| `D:\Marguerite-archive\2026-11-20\archive-local.zip` | `_archive/marguerite-desktop/` + `_archive/pre-consolidation-20260824/` | 327.9 MB / 2,383 项 |
| `D:\Marguerite-archive\2026-11-20\ppt-qa-2026-11-12.zip` | `ppt-qa/` | 215.0 MB |

> GitHub 为什么只收了 6.74 MB：单文件 100 MB、仓库实用体积 ~1 GB 的边界下，581 MB/116 MB 的整目录塞不进去；
> 大件改走本机 zip。**没有**为了「上传」而把这 13 GB 级的历史目录硬塞进远端。

### 1.3 一处越界与已纠正

`分析智能体能力缺陷问题.md` 实际是**已跟踪且原本干净**的文件（不是未跟踪散件）。删除后它变成 `D`，
已从归档副本按**原字节**恢复，`git status -- <该文件>` = `CLEAN`。
收尾核对：`git status` 的 `D/AD` 条目仍为 **15 条**，与本轮开始时**完全一致**，即本轮没有新增任何已跟踪文件删除。

### 1.4 明确没有删（以及为什么）

| 目标 | 体积 | 不删原因 |
|---|---:|---|
| `deliverables/` | 6,785 MB | 含个人交付物（`bluebridge-ppt`、`erp-commercial` 5,123 文件）与**门禁证据**：`scripts/check-effective-chain.py:225` 从 `deliverables/installers` 取安装包 |
| `third_party/` | 13,156 MB | 参考层（28 个上游仓，全部 cloned）；`docs/agents/07-third-party.md` 明确它是「参考 + 适配层」，删了会丢 computer-use 模式来源 |
| `artifacts/` | 10,615 MB / 183,291 文件 | 发布就绪的验收证据链；其中 3.03 GB 是 `harness-watch/snapshots/20261114-130803`（third_party 的逐字节副本，属可再生成，见 §4 P2） |
| `dsh-data/` | 852 MB | DSH 运行时 profile / sessions / storages，删了丢本机插件市场与历史 |
| `.workbuddy-ai/` | 240 MB | 智能体记忆与临时脚本（`.gitignore:156` 明确「本机私有工作状态」） |
| `docs/qa-shots/` | 18.9 MB / 112 文件 | `docs/music-workbench-qa.md:32-103` 有 12+ 处相对引用；删了会制造死链（且暴露一处文档矛盾，见 §3.4） |
| `audit/`、`vibe_images/`、`outputs/` | 13.7 / 9.7 / 10.2 MB | 分别是 11-16 的审计截图、11-17 的品牌图、以及用户自己的 `生涯发展展示*.pptx` |

---

## 2. 仓库地图（实测规模）

### 2.1 规模

| 维度 | 实测 |
|---|---|
| 已跟踪文件 | **11,788** |
| 未提交改动（清理后） | **1,528**（清理前 1,533） |
| 语言分布 | Rust 721 文件 / Python 2,959 / TS 1,235 / Vue 357 / Markdown 2,227 / mjs 381 |
| 工作树体积（主要项） | third_party 13,156 MB · artifacts 10,615 MB · deliverables 6,785 MB · dsh-data 852 MB · gui 702 MB · pyengine 676 MB · webui 374 MB |

### 2.2 模块责任

| 模块 | 规模 | 责任 | 入口 / 关键落点 |
|---|---|---|---|
| `core/` | 716 跟踪 / 680 `.rs` / 72 个模块目录 | 引擎 + CLI + TUI 引擎 + ACP 薄壳 + 网关 | `core/src/main.rs`(156) → `cli/program.rs`(5,275，22 条路由) → 各业务模块 |
| `webui/` | 1,703 跟踪 / 1,665 src 文件 / 377 `.vue` / 55 视图 | Vue3 控制台，由网关回环托管 | `webui/src/main.ts`(71) → `router/index.ts` → `sharedRoutes.ts`(54 条 path) |
| `pyengine/` | 3,052 跟踪 / 34 个子包 | Python 侧车（OpenSquilla 系），经网关代理 | `pyengine/src/opensquilla/`；测试 20,668 collected（文档口径 2026-11） |
| `gui/` | 113 跟踪 | 纯 Tauri 2 壳，窗口加载 `http://localhost:18790/control/` | `gui/src-tauri/src/lib.rs`(7,167)；`verify:no-frontend` 守卫禁止 `gui/src` 重现 |
| `tui/` | 2 跟踪 | ratatui 终端工作台 bin | `tui/src/main.rs`(34) |
| `server/` | 67 跟踪 | 授权 + 多租户 HTTP 服务 | `server/app/main.py`(584)；`fastapi==0.159.1` + `starlette==1.9.0` 必须成对 |
| `workbench/` | 76 跟踪 | 第五入口：文件智能 + LLM 实验台，独立版本线 | `workbench/VERSION` = 1.1.0 |
| `website/` | 73 跟踪 | GitHub Pages 发布根（静态官网） | `website/index.html` 等；门禁 `--website` 四类 |
| `skills/` | 2,987 跟踪 | 已发布技能包 | `skills/*.yaml` + 子目录 |
| `docs/` | 1,473 跟踪 | 文档 / 审计 / 计划 / 设计 / 归档 | `docs/agents/*` 是 AI 规则分册 |
| `scripts/` | 262 跟踪 / **171 个顶层文件** | 门禁与工具 | `scripts/verify.sh`(2,304 行，61 项调度) |

### 2.3 运行时装配链（已读源码确认的部分）

- **CLI**：`main.rs` → `cli::program::run` → `route_table.register(...)` 22 条 → handler。三处必须同步：
  `cli/argv.rs::SUBCOMMANDS`、`program.rs` 的 `register`、`print_top_help` 的「资源（子命令）」区块
  （同步断言在 `program.rs:4802-4828`）。
- **网关**：`gateway` 子命令绑定 `127.0.0.1:18790`，托管 `webui/dist` 到 `/control/`；未实现的 REST 端点返回
  **501 JSON**（`api_unimplemented`），业务方法走 `/ws` 的 JSON-RPC。
- **桌面**：Tauri 壳不内置前端，窗口 URL 指向网关；`gui/src-tauri/build.rs` 把仓库根 `webui/dist` 复制进
  `gui/src-tauri/webui/dist`，故 `cargo build --workspace` 前必须先 `npm run build`（`docs/agents/02:90`）。
- **不变量**（`docs/agents/03-invariants.md`）：网关 / ACP 只监听回环；离线走 `Orchestrator::analyze` 且不伪造补全；
  `PlanGate` 前置 + `CompletionGate` 产物落盘核验；CLI `--json` 契约；缓存三层诚实性（工具路径永远 `ExactOnly`）；
  WebUI 导航必须 `meta.group` 才可见。

---

## 3. 当前状态证据（能复现的才写）

### 3.1 门禁：调度 61 项，最近一次「全绿」没有当前证据

- `python scripts/check-gate-facts.py` → **PASS**，`dispatched=61 declarations=6`，六处文档一致，`EXIT=0`（本轮实测）。
- `python scripts/check-doc-cli-drift.py` → **OK**，22 条路由在 `argv.rs` / `program.rs` / 权威表一致，42 份文档扫描，`EXIT=0`（本轮实测）。
- `python scripts/check-readme-claims.py` → **[PASS]**，`EXIT=0`（本轮实测）。
- `bash -n scripts/verify.sh`（用 Git Bash）→ **EXIT=0**（语法成立，未执行全量）。

> ⚠️ 上述是**局部门禁**。`--clean --all` 未运行（预计小时级，且工作树有 1,528 条未提交改动）。
> 因此本文件**不作**「全绿 / 可发布」断言，只记录已跑的 4 项。

### 3.2 结构性阻塞：索引落后工作树（R17 已实证）

- 工作树 1,528 条改动，其中 **1,051 个 `M`、429 个 `??`**（清理前统计）。
- `artifacts/RELEASE-READINESS-STATUS.md:162-191` 用 `git checkout-index -a --prefix` 忠实导出索引后实测：
  `Build` 意图、网关 501、侧栏 `min-height:96px`、`pyengine` 的 `pythonpath`、`tests/__init__.py`、
  `scripts/check-version-sync.py`、`webui/src/stores/activeMode.ts` **在 clone 里全都不存在**。
- 结论：**现在 clone 下来必然是坏的**。这与「用户要求不提交」直接相关，不是新缺陷。

### 3.3 发布物缺口：0.2.25 没有安装包

- `Cargo.lock:3228` `marguerite-core = 0.2.25`。
- `deliverables/installers/` 实测只有：`Marguerite_0.2.16_x64_en-US.msi`（351 MB）、
  `Marguerite_0.2.16_x64-setup.exe`（335 MB）、`Marguerite_0.2.17_x64-setup.exe`（370 MB）、
  `SHA256SUMS-0.2.23.txt`（226 B）。
- 因此 `python scripts/check-effective-chain.py --strict-installer`（`--release` 门禁的一部分）**拿不到当前版本的证据**。

### 3.4 文档与仓库事实的三处矛盾（可直接改）

| # | 位置 | 现在写的 | 实测 |
|---|---|---|---|
| 1 | `README.md:88`、`README.md:293` | 「21 subcommands」「all 21 subcommands」 | `check-doc-cli-drift` 实测 **22** 条路由 |
| 2 | `.github/workflows/ci.yml:4` | 「Five jobs」 | 实际 **6** 个 job：docs(54) / rust(120) / webui(209) / gui(298) / pyengine(351) / workbench(423) |
| 3 | `.github/workflows/ci.yml:275` | 「Desktop shell front end (`gui/src`, React + Vite)」 | `gui` 已是纯 Tauri 壳；`gui/package.json` 的 `verify:no-frontend` 会拒绝 `gui/src` 存在 |

另有一处「文档 vs 忽略规则」矛盾：`docs/music-workbench-qa.md:92` 写「截图存档：`docs/qa-shots/`（随本仓库发布）」，
但 `.gitignore:235` 把 `/docs/qa-shots/` **整个忽略**（实测 `git ls-files docs/qa-shots` = 0）。二者必居其一。

还有一处规模口径失真：`docs/agents/07-third-party.md:6` 写「本机约 121 GB（`external/` 101.6 GB / 230,560 文件）」，
本轮实测 `third_party` **13,156 MB**（`external` 10,677 MB）。数字已过期。

### 3.5 巨石文件（本轮按行数实测，前 15）

| 行数 | 文件 |
|---:|---|
| 18,939 | `pyengine/src/opensquilla/engine/agent.py` |
| 10,074 | `pyengine/src/opensquilla/engine/runtime.py` |
| 9,497 | `pyengine/src/opensquilla/session/storage.py` |
| 8,417 | `core/src/orchestration/mod.rs` |
| 8,376 | `core/src/gateway/chat.rs` |
| 8,021 | `pyengine/src/opensquilla/gateway/rpc_sessions.py` |
| 7,167 | `gui/src-tauri/src/lib.rs` |
| 6,877 | `pyengine/src/opensquilla/tools/builtin/shell.py` |
| 6,401 | `core/src/model/llm.rs` |
| 6,369 | `webui/src/views/ChatView.vue` |
| 6,232 | `pyengine/src/opensquilla/migration/opensquilla_home.py` |
| 5,712 | `pyengine/src/opensquilla/provider/openai.py` |
| 5,465 | `core/src/gateway/methods.rs` |
| 5,275 | `core/src/cli/program.rs` |
| 5,192 | `core/src/plan/mod.rs` |

配套事实：`webui/src/composables/setup/useSetupCatalog.ts` 156 KB；`useSetupEnsembleForm.ts` 41.9 KB；
`useSetupProviderForm.ts` 38.1 KB；`scripts/` 顶层 171 个文件（`docs/agents` R14 曾记录「降到 31 个」）。

---

## 4. 改进方案（按阻塞度排序）

### P0 — 不解决就无法宣称「可发布」

#### P0-1 索引收口：让 clone 等于工作树

**做什么**：`git add -A`（**只暂存，不提交**）；再用 `git checkout-index -a -f --prefix=...` 导出一份
「若此刻提交，clone 会拿到什么」，在导出物里跑 `--pyengine` / `--webui`（含 `npm ci`）/ `--core`；
确认后再 `git reset` 把索引退回 HEAD（工作树不动）。

**为什么不是别的方案**：只暂存 `gui` 会让索引自相矛盾（新 gui 版本配旧 core 版本）；
`git stash` / `checkout` / `restore` 被仓库规则明令禁止。

**验收**：导出物里能 `grep` 到 R17 清单的 8 个缺失项；`npm ci` 后 `gui` 的 4 个脚本存在；
`bash scripts/verify.sh --pyengine --webui` 至少能启动而不是 `Missing script`。

**回滚**：`git reset`（mixed，默认）只改索引；必要时 `git reset --hard` **禁止**（会毁工作树）。

#### P0-2 出 0.2.25 安装包并刷新 `deliverables/installers`

**做什么**：`bash scripts/verify.sh --clean --all --release`（或按其 `--release` 段的最小集）；
把产物与 `SHA256SUMS` 落到 `deliverables/installers/`，并保留至少一个历史版本。
**验收**：`python scripts/check-effective-chain.py --strict-installer` 从「无安装包」变成可判定；
`deliverables/installers` 里出现 0.2.25 的 msi/exe 与同批哈希。
**回滚**：安装包是可再生产物；`deliverables/` 被忽略，删掉重出即可。

#### P0-3 Windows 入口：补 `scripts/verify.cmd`

**现状**：本机 `PATH` 里**没有 `bash`**；Git Bash 在 `C:\Program Files\Git\bin\bash.exe`（本轮 `bash -n` 成功用的就是它）。
文档所有命令都写 `bash scripts/verify.sh ...`，在 PowerShell 里直接照抄会失败。

**做什么**：新增 `scripts/verify.cmd`，内容只做三件事：定位 Git Bash → `exec` 转发参数 → 透传退出码；
`docs/agents/02-build-and-test.md` 与 `README` 的 Quickstart 各加一行 Windows 用法。
**验收**：`.\scripts\verify.cmd --fast` 与 `bash scripts/verify.sh --fast` 退出码一致（同一台机）。

#### P0-4 文档与事实对齐（三处，改动极小）

1. `README.md:88/293`：`21` → `22`；同时在 `scripts/check-doc-cli-drift.py` 增加一条断言：
   文档里形如「N subcommands」的数字必须等于 `len(SUBCOMMANDS)`（现在没有这条，所以 21 能活到现在）。
2. `ci.yml:4`：「Five jobs」→「Six jobs」；`ci.yml:275` 段标题改成「Desktop shell（纯 Tauri 壳，无前端源码）」。
3. `docs/agents/07-third-party.md:6`：把固定的「121 GB」改为「以 `third_party/manifest.json` + 实测为准」，
   或直接更新为 13.2 GB；否则下一个读者会按 121 GB 规划磁盘。

#### P0-5 决定 `pages.yml` 的去留

工作树里 `.github/workflows/pages.yml` 已是 `D`（本轮之前就存在）。但 `website/` 仍在、
`--website` 门禁仍在跑四类检查、README 仍链到 `kljyouth1.github.io/Marguerite`。
**二选一**：恢复 `pages.yml`（官网继续发布）或删除官网的发布链引用（README / 徽章 / 文档）。
半死不活会让「官网门禁通过」变成没有落点的自嗨。

---

### P1 — 质量与可维护性（不阻塞发布，但决定后续速度）

#### P1-1 巨石文件分批拆分（按风险从低到高）

| 批次 | 目标 | 拆法 | 为什么先做它 |
|---|---|---|---|
| B1 | `core/src/cli/program.rs`（5,275） | 按子命令域拆 `cli/routes/{model,mcp,skills,session,exec,...}.rs`，`program.rs` 只留注册表 + 帮助 + 调度 | 有现成的三处同步断言（`program.rs:4802-4828`）当安全网；纯 Rust、无 I/O |
| B2 | `gui/src-tauri/src/lib.rs`（7,167） | `tray/`、`hotkey/`、`pet_window/`、`updater/`、`licensing/` 五个模块 | 桌面壳的失败面是「窗口起不来」，可单机烟测 |
| B3 | `webui/src/views/ChatView.vue`（6,369） | `chat/sessionBootstrap`、`chat/messageList`、`chat/composer`、`chat/toolPanel` 四个 composable + 薄壳 | 已有 655 个前端测试与 `sessionBootstrapAdmission` 契约，可回归 |
| B4 | `core/src/gateway/chat.rs`（8,376）+ `methods.rs`（5,465） | 按 JSON-RPC 域拆（session / chat / tools / approvals / artifacts） | 网关是用户可见面，拆完要跑 `--webui` + 网关冒烟（`/api/health`、`/control/`、`/ws` 400） |
| B5 | `pyengine/.../engine/agent.py`（18,939） | **先加 characterization tests**，再按「规划 / 工具循环 / 流式 / 恢复」四段拆 | 最大、最危险、无强测试网；没有测试网之前**不动** |

**通用验收**：拆分只允许「移动 + 重导出」，不允许顺手改语义；每一步 `cargo clippy -p <crate> --all-targets -D warnings`
或 `npm run typecheck` 必须与拆分前同结论；`git diff` 里不得出现逻辑改动混在移动里。

#### P1-2 i18n 棘轮：先把「注释」与「模板字面量」分开量

现状：377 个 `.vue` 里 251 个含 CJK，共 5,521 行命中（**含代码注释**，不能直接当硬编码文案数）。
**做什么**：新增 `webui/scripts/check-i18n-hardcoded.mjs`：剥离 `<!-- -->` / `//` / `/* */` 后，
只统计模板与 `t()` 之外的字符串字面量，生成 `i18n-hardcoded-baseline.json`（按文件计数），只许下降。
**验收**：基线首跑 = 当前真实数；人为在任意 `.vue` 模板加一句中文 → 该文件计数 +1 → 门禁红。

#### P1-3 路由 / 导航注册表守卫

现状：`sharedRoutes.ts` 242 行装 54 条 path；`nav.ts` 223 行；不变量 #9 要求「新增深链必须设 `meta.group`」。
**做什么**：把 `sharedRoutes` 按域拆 `routes/{chat,sessions,studio,settings,...}.ts`，并加一条测试：
遍历 `routes`，断言每条非 redirect 路由都有 `name` + `meta.titleKey` + `meta.group`（桌面专属除外）。
**验收**：新增一条缺 `meta.group` 的路由 → 测试红并打印缺失项。

#### P1-4 pyengine 门禁扩层（只扩「能确定性跑完」的）

现状 `--pyengine` 跑三层：`tests/unit` + `tests/test_gateway` + 六个契约目录。
未进门禁的：`test_scripts` / `test_desktop` / `test_packaging` / `test_provider` / `test_skills` …
**做什么**：先对每个候选目录单跑一次并记录墙钟；只把「无网络 / 无 LLM / < 3 分钟」的目录接进 `--pyengine`，
其余继续留在 `check-pyengine-collection.py` 的可见跳过清单里。
**验收**：`--pyengine` 的 `passed` 数上升，`SKIPPED` 不增加（AGENTS §8：跳过 ≠ 通过）。

#### P1-5 `scripts/` 顶层数量棘轮

现状 171 个顶层文件（R14 记录「降到 31 个」）。**做什么**：把一次性探针继续收进 `scripts/dev/`，
并在 `scripts/README.md` 的索引表旁加一条 `check-scripts-top-level.py`（上限取当前值，只许下降）。

---

### P2 — 空间与卫生（需要你点头才动）

| 项 | 可回收 | 风险 | 建议 |
|---|---:|---|---|
| `deliverables/{Marguerite-Setup-0.2.17, Marguerite-Setup-0.2.19, release-0.2.13, v0.1.6}` | **2,958 MB** | 旧版本安装包，重出成本高但可重出 | 先 zip 到 `D:\Marguerite-archive\`，再删；保留 `deliverables/installers` |
| `artifacts/harness-watch/snapshots/20261114-130803` | **3.03 GB / 164,763 文件** | 是 third_party 的逐字节副本，可再生成；baseline JSON 另存 | 保留 `baseline-*.json`，快照移库外后删 |
| `third_party` 的 22 个「本项目产出」（17 个 `plugin-examples/*.plugin.json` + 5 个 `skills/*.yaml`） | 22 个小文件 | 目前**不随仓库发布**，产品加载路径也取不到（AGENTS §7.2） | 先 `git add` 到已发布的 `plugins/manifests/` 与 `skills/`，再从 `third_party` 删除；这一步做完，13 GB 才「可以整体移出」 |
| `third_party/_garbage_*` | 72 MB + 4 个空目录 | 命名即垃圾 | 直接删（无语义） |
| `docs/qa-shots` 与 `music-workbench-qa.md:92` 的矛盾 | 18.9 MB | 入库会把本机界面截图公开；不入库则文档说谎 | 推荐改文档为「本地按需复现」，不把 112 张截图入库 |

---

## 5. 实施顺序（建议的两周节奏）

1. **第 1 天**：P0-4 文档三处 + P0-3 `verify.cmd`（低风险、立刻见效）。
2. **第 2 天**：P0-1 索引收口（需你授权 `git add -A` 暂存）→ 导出物跑 `--pyengine` / `--webui`。
3. **第 3–5 天**：P0-2 出 0.2.25 安装包 + effective-chain 取证。
4. **第 2 周**：P1-1 的 B1→B3（program.rs → lib.rs → ChatView），每批一个独立 commit 粒度（即使不提交，也按可回滚粒度落盘）。
5. **随时**：P2 的空间回收（每项先 zip 后删，保留清单）。

**每步的验证口径**：
- 代码拆分：`cargo clippy --workspace --all-targets -- -D warnings`（或 `npm run typecheck`）+ 受影响的单测；不得用「linter 过了」代替编译。
- 文档：`python scripts/check-doc-cli-drift.py`、`check-readme-claims.py`、`check-gate-facts.py`。
- 发布：`bash scripts/verify.sh --clean --all`（发版加 `--release`），并附本次运行的 `[PASS]` 清单与退出码。
- 清理：`git status` 的 `D` 条目不增加；被删目录 `git ls-files` = 0。

---

## 6. 需要你决定的 5 件事

1. **是否允许 `git add -A` 暂存（不提交）**？这是解锁「clone→run 可验证」的唯一路径；`git reset` 可完整回退，工作树不动。
2. **`pages.yml` 要不要恢复**？（官网继续发布 vs 撤掉发布链）
3. **`third_party` 13 GB**：只搬走 22 个小文件，还是搬完后整体移出工作树（转外部磁盘/归档）？
4. **`deliverables` 的 2.96 GB 旧安装包**与 **artifacts 的 3.03 GB 快照**：是否按 §4 P2 先归档再删？
5. **`docs/qa-shots`**：改文档为「本地复现」，还是把 112 张截图正式入库？

---

## 7. 覆盖边界（我没做的事，别当成做了）

- **没有逐行读 11,788 个文件**。本轮读完的是：`AGENTS.md` + `docs/agents/{02,03,04,07}`、`README.md` 前 110 行、
  `ci.yml` 全文、`core/src/lib.rs`、`program.rs` 的路由段、`webui/src/router/index.ts`、`.gitignore` 全文、
  `gate-facts.json`、`RELEASE-READINESS-STATUS.md` 的 R13–R17 段；其余是按目录/入口/行数/引用做的结构化抽样。
  未读：`pyengine` 2,959 个 `.py` 的内容、`core` 721 个 `.rs` 的正文、2,227 份 Markdown 的正文、`third_party` 171,282 个文件。
- **没有运行 `--clean --all`**，所以没有任何「全绿」结论；只跑了 4 个局部门禁（均 PASS/EXIT 0）。
- **没有删除任何已跟踪文件**；`analysis` 那个误删已原字节恢复，`D/AD` 仍为 15 条 = 清理前。
- **没有动** `deliverables` / `third_party` / `artifacts` / `dsh-data` / `.workbuddy-ai` / `outputs` / `docs/qa-shots`。
- **GitHub 只上传了 6.74 MB 不可再生小件**；大件（704 MB 级）走本机 zip，原因见 §1.2。
- 仓库内三条 `"skills` / `"docs` 之类的「带引号目录」是 `git ls-files` 对非 ASCII 路径的**引号转义显示**，不是真实目录，未做处理。
