# AGENTS.md — Marguerite 仓库指南（供 AI 智能体与贡献者）

> Marguerite 是终端优先的智能体工作台：单 Rust 引擎 + 四入口（CLI / ratatui TUI / **Tauri 桌面端** / **Vue3 Web 控制台**）。
> CLI 与 TUI 各自是独立 bin；桌面端是加载网关地址的 Tauri 壳；Web 端仅由回环网关（127.0.0.1）托管，**不开放公网**。
> Python 引擎（OpenSquilla 系）以侧车方式共存，能力经统一网关触达。

### 品牌入口（UI 改动前必读）

> 任何 logo / 图标 / 配色 / favicon / 启动页 / 对话思考态改动，先读根目录 [`LOGO.md`](LOGO.md)；资产根 `brand/`，动态粒子标在 `brand/quantum/`。禁止凭记忆改色、拉伸位图或混用旧标。

## 0. 先读这一段

> **【2026-10-29 · 文档瘦身】** 本文件原为 **159 KB** 单文件，超过智能体指令预算后在注入时会被**截断**，
> 而「完成前验证铁律」恰在 §8 —— 等于把最要紧的规矩放在会被切掉的位置。现已拆为「瘦入口 + `docs/agents/` 分册」：
> 入口只保留铁律、仓库结构与验证章节；其余按 § 分册，**内容逐字节搬运、无删改**（拆分脚本自带行覆盖校验）。
> 按需 `Read` 对应分册即可，不要再往本文件里堆细节。

### 三条铁律（先记这三条，其余按需检索）

1. **无新鲜验证证据，不得声称完成。** `bash scripts/verify.sh --clean --all` 全绿（每条 `[PASS]` + exit 0）才算数；
   `[SKIP]` **永远不算通过**。详见 §8（已保留在本文件内）。
2. **动手前先看 §2（构建/测试）与 §4（已知坑）。** §4 里每一条都是踩过的坑：GBK 乱码伪装成合法 UTF-8、
   作者本机路径随代码发布、`sk-` 既是密钥前缀也是本仓 CSS 类名前缀……
3. **工作区长期有未提交改动（用户明确要求不 commit）** → `git checkout/restore/stash` 一律禁止；
   撤销只能用编辑法或 `git show HEAD:<path>` 手工比对。

### 分册导航（原 §N ↔ 文件）

| 原章节 | 内容 | 位置 |
|---|---|---|
| §0 | 0. 先读这一段（本文件已超长，尾部可能被截断） | 本文件内（下方） |
| §1 | 1. 仓库结构（权威） | 本文件内（下方） |
| §8 | 8. 完成前验证铁律（Verification Before Completion） | 本文件内（下方） |
| §2 | 构建与测试（权威命令） | [`docs/agents/02-build-and-test.md`](docs/agents/02-build-and-test.md) |
| §3 | 架构不变量（违反即缺陷） | [`docs/agents/03-invariants.md`](docs/agents/03-invariants.md) |
| §4 | 已知坑（gotchas） | [`docs/agents/04-gotchas.md`](docs/agents/04-gotchas.md) |
| §5 | 贡献 workflow | [`docs/agents/05-contributing-workflow.md`](docs/agents/05-contributing-workflow.md) |
| §6 | 文档/代码 CLI 漂移校验（CI 门禁） | [`docs/agents/06-doc-cli-drift.md`](docs/agents/06-doc-cli-drift.md) |
| §7 | 第三方集成层（third_party/） | [`docs/agents/07-third-party.md`](docs/agents/07-third-party.md) |
| §2B | 构建 / 磁盘 / 打包前手工检查（2026-11-12 从 §2 拆出） | [`docs/agents/02b-build-and-disk.md`](docs/agents/02b-build-and-disk.md) |
| §8 细则 | 开工契约 30 条（判定细则与机械载体） | [`docs/agents/08-kickoff-contract.md`](docs/agents/08-kickoff-contract.md) |
| §4 子册 | 已知坑按主题再分的 7 个子册（工具链 / 测试隔离 / 双引擎 / 网关侧车 / 发版卫生 / 前端与文档断言 / 两日失败模式） | `docs/agents/gotchas/`（入口仍是 §4 分册） |
| 技能源 | 仓库受跟踪的方法论技能源（10 个；`.trae/skills/` 是其本机安装副本） | `docs/agents/skills/` 目录下的 README |

> 维护约定：**新增「坑」写进 §4 分册**，新增门禁/命令写进 §2 分册，架构不变量写进 §3 分册；
> 入口只改导航与铁律。任何一条分册不应超过 32 KiB（超了继续按 `###` 再拆）。

## 0b. 瘦身前的历史快照（2026-10-29，已过期，保留原文）

> ⚠️ 下面这段是**瘦身前**的原文，其中「本文件约 160 KB / 尾部会被截断」对当前文件**不再成立**：
> 2026-12-06 实测 `wc -c AGENTS.md` = **17,080 字节**，远低于 65536 B 的注入预算，入口不会被截断。
> 保留它只为留痕，**不要按它推断当前文件大小**；现行铁律以上方 §0 为准。

> ⚠️ 本文件约 **160 KB**（2026-10-29 实测；精确字节数写不得 —— 这句话自己就有 30 字节，改它必然让下一个数字过期），超过智能体指令预算（65536 B）时**尾部会被截断** —— 而铁律恰好在 §8。
> 所以把最要紧的三件事提到最前，其余细节按需检索：

1. **无新鲜验证证据，不得声称完成。** `bash scripts/verify.sh --clean --all` 全绿（每条 `[PASS]` + exit 0）才算数；
   `[SKIP]` **永远不算通过**。见 §8（若被截断，按此句执行）。
2. **旧的「头号发布阻塞」已解除**（2026-11-07 复测）：`git ls-files LICENSE .github` = **8**（含**三个** workflow：
   ci / pages / release）、`git ls-files '*.rs'` = **691**；HEAD 与 `origin/master` 已分叉（领先/落后以 `git rev-list --left-right --count HEAD...origin/master` 实测为准）—— clone 拿得到 LICENSE、CI 与全部 Rust 源文件。
   现在唯一挡在「可发布」前面的不是提交树，而是 §8 那次新鲜的全绿门禁。
3. **动手前先看 §2（权威命令与基线）与 §4（已知坑）**：那里每一条都是踩过的坑，含「GBK 乱码伪装成合法 UTF-8」、
   「作者本机路径会随代码发布」、「`sk-` 既是密钥前缀也是本仓 CSS 类名前缀」等。


## 1. 仓库结构（权威）

- `Cargo.toml`：`[workspace] members = ["core","gui/src-tauri","tui"]`，`resolver = "2"`。
- `core/`：核心引擎 + CLI（`marguerite-core` bin）+ TUI 引擎（`marguerite-tui` 由 `tui/` 构建）+ ACP 薄壳（`serve/acp/`）。
- `tui/`：ratatui 终端工作台 bin。
- `gui/`：Tauri 2 桌面壳，**唯一原生桌面入口**（bin: `marguerite-gui`，Rust 壳在 `gui/src-tauri`）。
  ⚠️ **主窗口加载的是网关地址 `http://localhost:18790/control/`**（即 `webui/` 的 Vue 控制台）。
  **`gui/src` 的 React 前端已于 2026-10-21 归档移除**（`docs/legacy/gui-react-2026-10-21/`，含 PRD
  `docs/prd/2026-10-21-gui-react-retire.md`）：它从未进入安装包（`bundle.resources` 不含 `gui/dist`），
  20 个面板与 webui 的 40 个视图 100% 能力重叠，留着只会带来两套 token 纪律 / 两套测试 /
  两套导航分类法。**前端只在 `webui/`（Vue）一处维护。**
  `gui/` 现在是**纯壳**：`package.json` 只剩 `tauri` / `shell:check` / `shell:clippy` /
  `verify:no-frontend`（守卫：`gui/src` 不得重现）。发布桌面端时 `scripts/package_app.cmd`
  只复制 `webui/dist`。原 egui 桌面 `desktop/` 已删除。
- `webui/`：Vue3 控制台（Vite + Pinia + vue-i18n，原 opensquilla-webui 全量迁入并品牌化为 Marguerite），构建产物出 `webui/dist`，由统一网关回环托管。
- `pyengine/`：Python 引擎侧车（OpenSquilla Python 微内核迁入，含 migrations/tests），经网关代理方法组，UI 无需感知双引擎。
- `workbench/`：**独立子项目**（R28 实测补录）—— 文件智能 + LLM 实验台 + 智能体循环：
  Python 后端 `backend/marguerite_workbench/`（engine · api · cli · llmlab · ttc · agentloop，**离线用例（数量以 `verify.sh --workbench` 实跑为准，不写死）**）、
  由 FastAPI 在 `:8011` 同源托管的 React SPA `frontend/`、打包流水线 `packaging/`（`package_workbench.py` /
  `check_version_sync.py`）、产物 `dist/`。
  ⚠️ **三条容易误判的事实**：① 它**不是** Rust 引擎的第五个前端 —— `marguerite_workbench` 在 core/tui/webui/gui 里
  **0 引用**，它经 `core_bridge` 桥接核心 store，思路同 `pyengine/`；② 它有**自己的版本线**
  （`workbench/VERSION`，实测 `1.1.0`），与引擎的 `0.2.22` 相互独立，`check-version-sync.py` 那 9 处**不含它**；
  ③ 它**会随提交发布**（`git ls-files -co` 里 76 个文件），所以在 R28 之前「无门禁跑过它的 71 个用例」
  属于真实缺口，现已由 `verify.sh --workbench` 覆盖并纳入 `--all`。
- `docs/`：文档（`cli-reference.md` 为 CLI 权威手册；`mcp.md` / `development.md` 为技术指南）。
- `skills/`：**随仓库发布的技能库**（2026-12-06 实测 `git ls-files skills` = **3673** 个文件、其中 **269** 个 `SKILL.md`，含 `skills/codebuddy/**` 与顶层 `*.yaml` 技能定义）。
  运行时索引的是这一棵：`core/src/agent/tool_catalog.rs` 的 `resolve_shipped_skills_dir()` 解析到 `root.join("skills")`，`scan_skills()` 扫全量 `SKILL.md` 并做进程级缓存。
  ⚠️ **本仓库有三套同名技能树，不要混**：① 根 `skills/`（运行时加载、随仓库发布）；
  ② `docs/agents/skills/`（10 个方法论技能**源**，面向开发/审计流程，由 `scripts/check-skill-manifest.py` 守门）；
  ③ `.trae/skills/`（②的本机安装副本，被 `.gitignore` 忽略）。本次未核验 ②③ 是否另有注册进运行时的路径。
- 其它顶层目录（2026-12-06 实测存在，**用途本次未逐个核验**，以各自 README 与门禁为准）：
  `server/`（授权 + 多租户 HTTP 服务，`--server` 门禁对象）、`website/`（对外静态官网，`--website` 门禁对象）、
  `bench/`、`mobile/`、`blender/`、`omnipilot/`、`mcp/`、`plugins/`、`installer/`、`third_party/`、`tools/`、`data/`、`licenses/`、`next-gen-plan/`、`code-wiki/`。
- `artifacts/`：**内部工作记录**（发布就绪状态与交接 `RELEASE-READINESS-STATUS.md` 等）。
  ⚠️ 它被 `.gitignore:127` 的 **`/artifacts/` 整目录忽略**（实测 `git ls-files artifacts` = **0**），
  **不随仓库发布**，`git add -A` 也带不进去 —— 所以**绝不要在被发布的文档（README / CONTRIBUTING / `docs/*.md`）里引用它**，
  否则就是一个新人永远点不开的死链。它是给本机会话用的，不是给 clone 用的。
  ⚠️ **2026-12-06 实测更正**：此前这里写「实测当前 0 处引用」，与当前工作树不符 —— 受跟踪的顶层文档里至少有两处引用
  `artifacts/`：`docs/computer-use-cli-anything.md`（本机测试日志 `artifacts/cli-anything-*.log`）与
  `docs/修复并执行学校信息采集与展示.md`（相对链接 `../artifacts/recovery-staging-2026-11-13/DesktopPet.vue`，clone 后必然死链）。
  这两处属于待修缺陷，不是本条规则的例外。


## 8. 完成前验证铁律（Verification Before Completion）

> 源自 superpowers `verification-before-completion` 技能。本项目曾出现「伪完成」：调用了搜索/构建工具即声称任务完成，却未校验结果含真实内容、未校验产物落盘（例如声称产出 HTML/PPT，实则只调了工具、停在输入框）。本仓库因此固化以下**强制门禁**，任何完成声明都须先过此闸。

> **判定细则在 [开工契约（30 条）](docs/agents/08-kickoff-contract.md)**：本节保留权威命令与闸门分层，契约册逐条给出「什么时候触发 / 违反判据 / 载体」。开工时由 `.trae/skills/marguerite-kickoff-contract` 技能命中。
> 并发会话抢 target 锁时按契约 R9 用独立 `CARGO_TARGET_DIR` 隔离，**不得**以此为由跳过 `--clean --all`；旧记忆里与之冲突的「禁止运行完整 `--clean --all`」已于 2026-11-09 随记忆瘦身删除。

**铁律（Iron Law）**
```
无新鲜验证证据，不得声称完成 / 通过 / 已修复 / 已构建。
NO COMPLETION CLAIMS WITHOUT FRESH VERIFICATION EVIDENCE
```

**任何「完成 / 通过 / 已修复 / 已构建」声明之前，必须：**
1. 运行统一闸门 `bash scripts/verify.sh --clean --all`（发版加 `--release`），取得「全绿」证据：每条 `[PASS]` + 最终退出码 `0`。任一 `[FAIL]` 即禁止声称完成。
2. 若产出文件（HTML / PPT / 报告 / 构建产物等），先用 `bash scripts/assert-deliverables.sh <路径...>` 确认文件存在且非空，再 `present_files` 交付。
3. **破除增量缓存遮蔽**：权威完成验证须带 `--clean`（先 `cargo clean -p marguerite-core` 再全测）。增量编译缓存会掩盖库级编译错误，使「上次绿」误导本次声明——不得用「之前跑过」替代本次全测。

**禁止用语（出现即视为未验证）**
- 「应该没问题 / 大概可以 / 看起来对了 / 似乎通过了」
- 在任何验证输出之前说「Great! / Perfect! / 完成了！ / Done!」
- 仅因「linter 过了」就声称「构建通过」（linter ≠ 编译器）
- 仅因「agent 报告成功」就声称「任务完成」（须独立核验 VCS diff 与产物落盘）

**闸门分层（`scripts/verify.sh`）**
| 模式 | 范围 | 用途 |
|---|---|---|
| `--fast` | **提交一致性审计（首项，失败即停）** + **门禁覆盖审计（第二项，失败即停）** + **治理层七守卫（早于硬编码门禁，见下）** + core 测试 + clippy(workspace) + webui typecheck + **README 测试基线对账（core 轴）** + 密钥扫描 | git pre-commit 快闸 |
| `--core` | **提交一致性审计（首项，失败即停）** + **门禁覆盖审计（第二项，失败即停）** + **治理层七守卫** + core 测试 + core 集成测试 + core bin 构建 + clippy(core+gui) + 文档/CLI 漂移 + RPC 契约对账 + 版本同步 + 密钥 + 文档链接 + **能力声明·机制宣称·台账对账** + README 事实 + **README 测试基线对账（core 轴）** | Rust 栈隔离 |
| `--webui` | webui typecheck + webui 单测 + **README 测试基线对账（webui 轴）** + **令牌登记** + **lockfile 自洽** + **依赖审计** | 前端栈隔离 |
| `--website` | 对外官网外观/移动/离线证据（`check-website-authority.py --require-evidence`）+ 六类反例自测 + 站内链接/锚点（`check-website-links.py`）+ HTML 硬编码价格（`check-website-prices.py`）+ 定价配置与生成物漂移（`check-pricing-config.py`） | 独立静态官网，不触碰产品页面 |
| `--gui` | 桌面壳守卫（`verify:no-frontend`：`gui/src` 不得重现 + `shell:check` + shell 配置对账）+ **lockfile 自洽** | 纯 Tauri 壳，React 前端已归档、不再构建 |
| `--pyengine` | Python 侧车三层：`tests/unit`（按 marker 排除网络/LLM/浏览器/真实终端）+ `tests/test_gateway` + 契约族 `tests/test_{ci,migrations,sandbox,onboarding,tools,recovery}` | Python 栈隔离 |
| `--server` | `server/tests`（授权 + 多租户 HTTP 服务 + ERP MVP 单测，用例数以 `--server` 实跑为准、不写死）：先探依赖模块，再验 `fastapi.FastAPI()` 能否构造（fastapi↔starlette 必须成对，见 `server/requirements.txt`）；模块缺失或组合不兼容记 `[SKIP]` 并给出重装命令 | 单层取证；**其 exit 0 不得当作完成声明** |
| `--governance` | 门禁覆盖审计 + 治理层七守卫（`check_quality_gate` / `check_wiring_claims` / `check_calibration_protocol` / `check_multitenant_ddl` / `check_drive_policy` / `check_gate_facts` / `check_action_evidence`），**不依赖 cargo/npm**；具名守卫清单在 `scripts/gate-guard-manifest.json`，覆盖审计核对每个守卫的**真实执行行**与 `--all` dispatch，摘任一处即判红 | 治理层单独取证；**不含编译 / 测试 / 硬编码门禁，其 exit 0 不得当作完成声明**（§8 只认 `--clean --all`） |
| `--all`（默认） | **提交一致性审计（首项，失败即停）** + **门禁覆盖审计（第二项，失败即停）** + **治理层七守卫** + `--core` + `--webui` + `--gui` + `--pyengine` + `--workbench` + `--server` + `cargo build --workspace` + clippy(workspace) = **73 项检查**（2026-12-14 由 `python scripts/check-readme-claims.py` 实测；数字的**单一真源**是 `scripts/gate-facts.json`，由 `scripts/check-gate-facts.py` 每次从 `verify.sh` 的 `--all` 块重算并比对六处文档断言，改脚本/改台账/改文档任一侧单独漂移都判红。2026-11-10 新增 4 项：`check_drive_policy`：E 盘硬件层读不返回，脚本或生效文档再把 `CARGO_TARGET_DIR` / 产物 / 缓存默认指向 E 即判红；`check_gate_facts`：同一道 `--all` 曾被同时报成 52 / 54 / 55，现由台账拦死；`check_action_evidence`：动作类 RPC（`run`/`start`/`launch`/`exec`/`download`/`stop`）在成功路径上必须带外部副作用证据 token，回读不能证明进程真起来，`models.local.start` 为必须判红的固定夹具；`check_mcp_honesty`：MCP 就绪声明（`verified`）必须钉版本、列得出工具、并通过一次真实 `tools/call`，`@latest` 装上就崩 / 握手成功但调不通的伪造就绪 / 目标不可达误报 `failed` 三种都判红（`--self-test` 正例 2 绿、负例 3 红两侧读数）；较 2026-11-07 的 47 项新增 6 项：`check_expert_parity` 原先只在 `--workbench`、现接入 `--all`；`check_change_ownership` 为新增的改动归属校验；`check_server_tests` 把此前完全无门禁的 `server/tests` 接入（依赖锁在 `server/requirements.txt`）；`check_wallclock_assertions` 拦测试墙钟断言（量具坏）；`check_universal_claims` 要求全称断言附边界说明；`check_skill_manifest` 技能清单自检（frontmatter/触发词/描述相似度/目录名/文档引用五条断言 + 自证）；较 2026-11-06 的 43 项新增 4 项治理守卫；2026-12-07 再新增 4 项：`check_build_disk`（构建盘可用空间低于阈值即判红，防磁盘写满无声截断源码）、`check_worktree_debt`（worktree 欠账棘轮，基线外新增欠账不得无声回填）、`check_cmd_line_endings`（`.cmd`/`.bat` 裸 LF，cmd.exe 不按行切分）、`check_film_continuity`（影视连续性判据自检，判据坏死即红）—— 这四项此前只在 `--governance` / `--core` 可达，完成凭据 `--clean --all` 看不到它们；2026-12-13 再新增 2 项：`check_extension_tests`（两版浏览器扩展的端到端夹具 `extensions/tests/run.cjs`）与 `check_extension_distribution`（扩展分发一致性校验 `extensions/tests/verify-distribution.cjs`）—— 这两项此前完全无门禁；同日再新增 1 项：`check_extension_runtime`（真实 Chromium 扩展运行时取证 `extensions/tests/chrome-runtime.cjs`）—— 该脚本此前完全无门禁，而管理员版扩展曾因 manifest 的 `web_accessible_resources.matches` 写成 `/admin/*` 被浏览器整包拒载，桩夹具与静态对账都发现不了；脚本 exit 2（起不来能加载扩展的浏览器）记 SKIP 不计入通过，exit 3（有 UNVERIFIED）判 FAIL；2026-12-14 再新增 2 项：`check_mobile_unit_tests`（移动端单元测试 `gradlew --no-daemon :testDebugUnitTest`，工具链缺失记 SKIP）与 `check_mobile_artifact`（release 产物核验：体积 50–80 MB、签名可验、SHA256 可回读，无产物记 SKIP）—— 手机端此前只有令牌门禁，这两项完全无门禁；对外官网外观门禁在原稿通过前不进 `--all`） | 日常全量 |
| `--clean --all` | 上述 + 先 clean core | **完成声明用此档** |
| `--release` | `--all` + `cargo tauri build` + 资源卫生（staged/物化两遍）+ **侧车启动冒烟**（`check-sidecar-boot.py`：真启动打包侧车，打 `/health`、`/api/config`、`/ws`） | 发版门禁 |

**跳过 ≠ 通过**：`verify.sh` 把跳过的检查记进独立的 `SKIPPED` 列表并在汇总里显式列为「未验证，不计入通过」。因工具缺失而静默变绿是本仓库明令禁止的伪完成，所以 `[SKIP]` 永远不会被计成 `[PASS]`。

**clippy 范围说明**：`--all` / `--fast` 用 `cargo clippy --workspace --all-targets -- -D warnings`（L3 零警告，含 tui）；`--core` 单独运行则用 `-p marguerite-core -p marguerite-gui` 以加速。若 `--workspace` clippy 因 tui 遗留警告变红，那是真实待办，须修复而非绕过；临时排错可用 `--core`。

**证据格式**：闸门输出含每条 `[PASS]/[FAIL]`、耗时、以及测试计数 / 退出码；声称完成时必须附该次运行输出或明确引用本次运行（与 §6 文档漂移门禁同理，把「对账」固化成可重复机械闸门）。

**退出码不得经管道取**：`cmd | tail -30` 报的是 `tail` 的状态，不是 `cmd` 的。本会话因此差点假绿——
`cargo clippy -p marguerite-core --all-targets` 接 `| tail -30` 后显示「exit code 0」，而 clippy 实际在
`core/src/tools/computer_use.rs:1533` 因 `unnecessary_cast` 失败。规矩：验证命令一律
`> /tmp/x.log 2>&1; echo NAME_EXIT=$?`（或 `set -o pipefail`），报告时引用的是这个退出码，不是管道尾部的输出。
同一族还有一条：Windows 控制台代码页是 cp936，Python 脚本若不 `sys.stdout.reconfigure(encoding="utf-8")`，
重定向到文件时中文会按 GBK 落盘——门禁的**结论行**是 ASCII 所以仍可读，但失败原因会变成乱码，
新写的门禁脚本必须自带 UTF-8 重配置（`check-capability-claims.py` 已按此办理）。

