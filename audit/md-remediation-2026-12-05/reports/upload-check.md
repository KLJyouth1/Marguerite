
# 上传件核对报告（2026-12-05）

> 核对对象：用户上传的三份文件（只读副本，位于 DSH attachments）
> 仓库：`D:\Downloads\Marguerite` @ `55c28b78`（`muse-bridge`；相对 `origin/master` 领先 166 / 落后 0）
> 工作树：`git diff --name-only` = 549 个已跟踪文件有改动；`git ls-files -o --exclude-standard` = 1447 个文件（核对时刻）
> 只读边界：未改代码、配置、脚本、测试；未运行构建；未修改 `docs/` 下任何 .md。**唯一写入 = 本报告。**
> 严重度口径：上传的 security-report 没有 P0/P1 字段，本报告按 `critical → P0`、`high → P1` 映射。

---

## 0. 结论（先看这一张表）

| 上传件 | 结论 | 核心理由 |
|---|---|---|
| `生成项目Code Wiki文档.md`（8.2 MB） | **不可直接收录；需重生成** | 它不是 wiki，而是 **58,465 行的会话转录**（23 个 User / 22 个 Assistant 轮次、2,783 个代码围栏）。它指向的 `code-wiki/` 9 个文件质量高（抽样 28 组 `文件:行号`，28/28 符号存在），但含 **3 处硬数字错误、5 处过期计数、8 组行号漂移（+1..+32 行）**，且 08 的门禁项数与 `scripts/gate-facts.json` 冲突。 |
| `security-report.md`（600 KB） | **可作修复排期输入；需重扫** | 3,501 条发现：13 P0 + 21 P1 + 3,381 medium + 86 low。**13+21 条 P0/P1 全部落在 `.gitignore` 目录、生成物或文档里，0 条在发布源码**。逐条核实：11 条真实、23 条误报、0 条已修。另发现 **1 条报告漏掉的 P0**：同一把 DeepSeek API Key 曾硬编码在 `smoke_orchestrate.sh:21` 并进入 `origin/master` 历史。 |
| `DSH-0.2.2升级与能力装配-20261205.md`（15 KB） | **大体属实；2 处必须修正** | 13/13 插件版本、6/6 技能、20 节契约、REA 本地安装链路均与本机一致。但 `sync-dsh-preset.js --check` 实际 **exit 1**（不是文档写的 0）；且该脚本下一次正式运行会**静默删除**本地 `agent-default-model` 配置（`cordis.patch.yml:433-438`）。 |

---

## 1. 方法与边界

1. **只读**：所有核对使用 `read / grep / glob / git ls-files / node -e` 读取；DSH 侧只跑只读诊断（`--version`、`--profile web --dump-config`、`sync-dsh-preset.js --check`、`--dry-run`），未执行 `sync-dsh-preset.js` 的写盘路径。
2. **抽样规则**：Code Wiki 以 `code-wiki/*.md` 的模块条目为总体（不是上传的转录），按 `core → gateway → frontends → python → counts` 分层抽样 40 条，其中 28 条带 `文件:行号`。
3. **判定规则**：
   - **存在/精确**：符号在引用行（±0）命中；
   - **漂移**：符号存在，但实际声明行与引用行不同（记录 delta）；
   - **过期**：文档数字与当前工作树不符；
   - **错误**：文档数字与**同一 HEAD**（`55c28b78`）的文件清单都不符，或与单一真源（`gate-facts.json`）冲突。
4. **安全判定**：`confirmed` = 该 `文件:行号` 现在仍含相同风险内容；`fixed` = 已不存在；`false-positive` = 命中但规则描述的风险不成立。

---

## A. Code Wiki 核对

### A.1 上传件不是 wiki，是会话转录

| 证据 | 实测 |
|---|---|
| 行数 / 字符 | 58,465 行 / 7,813,860 字符（磁盘 8,279,295 B） |
| 标题结构 | 234 个标题：H1 16、H2 98、H3 114、H4 6；**没有“模块目录/架构总览”式 H1** |
| 会话标记 | `**User**` 23 处、`**Assistant**` 22 处 |
| 代码围栏 | 2,783 个 |
| 开头 | 第 9 行是用户提示词，第 17 行起是模型思考过程（“The user wants me to analyze…”），随后是工具调用流水 |
| H1 主题 | 与 wiki 无关的交付报告混在一起：`真实评测结果`、`并行推进完成报告`、`官网已上云`、`移动端 2.0`、`本地模型档案`…… |
| 交付物引用 | 第 4,056-4,064 行用 `file:///d:/Downloads/Marguerite/code-wiki/*.md` 指向 9 个文件（不是把内容贴回本文件） |

结论：该上传件是**生成过程的完整会话日志**，不能作为文档发布（含内部推理、本机绝对路径、工具输出）。它能证明“生成过什么”，不能充当“生成物”。

### A.2 真正的生成物在 `code-wiki/`（9 文件，未跟踪）

| 项 | 实测 |
|---|---|
| 文件 | 9 个 .md：README + 01-architecture … 08-run-and-verify |
| 体量 | 1,083 行 / **144,717 B**（与转录第 4,052 行“9 个文件，共 144,717 字节”**完全一致**） |
| 链接 | 12 条相对链接，0 条断链；1 处本机绝对路径（`README.md:5` 的 `d:\Downloads\Marguerite`） |
| 状态 | `git status` = `?? code-wiki/`（未跟踪、未进 `docs/`） |

### A.3 40 条抽样核对（28 条带行号 + 12 条计数/事实）

| # | 条目（文档位置） | 仓库现状 | 判定 |
|---|---|---|---|
| 1 | `core/src/lib.rs:5-136` `pub mod` 全表 | 5 = `pub mod agent;`，136 = `pub mod workspace;` | 存在/精确 |
| 2 | `core/src/main.rs:19` `fn main` | 命中 | 存在/精确 |
| 3 | `core/src/cli/argv.rs:96` `SUBCOMMANDS` | 命中；条目 = 22（与文中“22 个”一致） | 存在/精确 |
| 4 | `core/src/cli/route.rs:12 / :22` `Route` / `RouteTable` | 均命中 | 存在/精确 |
| 5 | `core/src/cli/program.rs:53 / :126` `Program` / `run` | 均命中 | 存在/精确 |
| 6 | `core/src/agent/runtime.rs:49` `AgentState` | 命中 | 存在/精确 |
| 7 | `core/src/agent/runtime.rs:327` `AgentRuntime` | 实际 329 | **漂移 +2** |
| 8 | `core/src/agent/stream_loop.rs:93 / :314` | 均命中 | 存在/精确 |
| 9 | `core/src/agent/tool_cycle.rs:21 / :72 / :340` | 均命中 | 存在/精确 |
| 10 | `core/src/agent/subagent.rs:26 / :116 / :859` | 均命中 | 存在/精确 |
| 11 | `core/src/model/llm.rs:72 / :129 / :684` | 实际 70 / 127 / 683 | **漂移 -2 / -2 / -1** |
| 12 | `core/src/model/router.rs:68` `ModelRouter` | 实际 73 | **漂移 +5** |
| 13 | `core/src/memory/layers.rs:44 / :62` `FLOOR_ORDER` / `LOCKED_FLOORS` | 命中；9 项 / 1 项（`sensory`） | 存在/精确 |
| 14 | `core/src/memory/vector.rs:180` `ensure_extension_registered` | 实际 191 | **漂移 +11** |
| 15 | `core/src/cache/semantic.rs:551 / :539` | 均命中 | 存在/精确 |
| 16 | `core/src/guard/mod.rs:35 / :160` | 均命中 | 存在/精确 |
| 17 | `core/src/governance/mod.rs:83 / :176` | 均命中 | 存在/精确 |
| 18 | `core/src/mode/mod.rs:122 / :68` | 均命中 | 存在/精确 |
| 19 | `core/src/persistence/config.rs:79 / :763` | 均命中 | 存在/精确 |
| 20 | `core/src/tui/workbench/mod.rs:122 / :673 / :749` | 均命中（注意：不是 `tui/workbench.rs`） | 存在/精确 |
| 21 | `core/src/gateway/mod.rs:130` `DEFAULT_PORT` | 实际 134（`18_790` 不变） | **漂移 +4** |
| 22 | `core/src/gateway/server.rs:279` `build_router` | 命中 | 存在/精确 |
| 23 | `server.rs:522 / :632 / :688` `api_health` / `ws_handler` / `handle_ws` | 均命中 | 存在/精确 |
| 24 | `protocol.rs:15 / :18 / :21` | 均命中（3 / 30_000 / 方法表） | 存在/精确 |
| 25 | `protocol.rs:823 / :837` | 实际 851 / 865 | **漂移 +28 / +28** |
| 26 | `methods.rs:935 / :944` `dispatch` / `dispatch_inner` | 实际 967 / 976 | **漂移 +32 / +32** |
| 27 | `chat.rs:480 / :3290` `send` / `session_history_messages` | 实际 481 / 3313 | **漂移 +1 / +23** |
| 28 | `gateway/events.rs:93` `envelope_to_frame` | 命中 | 存在/精确 |
| 29 | `gateway` 共 `103 个 .rs` / `mod.rs` 声明 `92 个 pub mod` | 现 113 .rs / 95 pub mod；**HEAD 是 100 .rs / 89 pub mod**（wiki 的 103/92 在 HEAD 上不可复现，生成时工作树可能已含 3 个未跟踪模块） | **过期**（现另有 13 个新增未跟踪文件：`brief_rpc group liveness_rpc persona_rpc phone session_refs/*`） |
| 30 | `SUPPORTED_METHODS` **578 条** | 现 602 条（唯一 602） | **过期**（+24） |
| 31 | `methods.rs` 5,633 行 / `chat.rs` 8,809 行 | 现 5,938 / 9,377 行 | **过期** |
| 32 | `core/src/agent` 40 / `tools` 69 / `memory` 41 / `context` 20 / `guard` 17 个 .rs | 递归计数 40 / 69 / 41 / 20 / 17 | 一致 |
| 33 | `governance` **21 个 .rs** | 21 个**目录条目**，其中 **20 个 .rs + 1 个 yaml** | **计数口径错误** |
| 34 | `mode` **14 个 .rs** | 14 个**目录条目**，其中 **8 个 .rs + 5 个 yaml + 1 个目录** | **计数口径错误** |
| 35 | `08:175` `--all` **调度项数 61**（称 gate-facts 2026-11-17） | `scripts/gate-facts.json` = **63**，`measured_at` = 2026-12-04 | **硬错误**（与单一真源冲突） |
| 36 | `webui/package.json:14` `check:architecture` **16 个守卫** | 实测 16（`node scripts/check-*` 计数） | 一致（`docs/agents/02` 写 14，wiki 正确） |
| 37 | `gui/src-tauri/tauri.conf.json` productName/version/identifier/windows | Marguerite / 0.2.25 / com.marguerite.workbench / 3 窗口 | 一致 |
| 38 | `gui/src-tauri/src/lib.rs` 7,579 行 | 现 8,031 行 | **过期**（+452） |
| 39 | `pyengine` 1,097 个 `.py` | 现 1,099 | **过期**（+2） |
| 40 | `workbench/backend` 23 个 .py / 三栈版本 | 顶级 23（递归 55）；`VERSION` 1.1.0、`pyengine` 0.5.2、`server` 1.0.0 | 一致（需注明“顶级”） |

### A.4 抽样统计

- **符号存在性：28/28（100%）** —— 没有“文档写了但代码没有”的幽灵模块。
- **行号精确：20/28（71%）**；漂移 8/28（29%），delta 从 +1 到 **+32**（`methods.rs` 方法分派整体下移 32 行）。
- **计数类 12 条**：4 条一致、5 条过期、2 条口径错误、1 条硬错误。
- **根因不是“编造”，而是“快照过期 + 口径混用”**：
  - 生成时 HEAD 就是 `55c28b78`（与 README 一致）；wiki 自记当时工作树 174 个改动文件（`code-wiki/README:33`），现在是 **549 个**，`methods.rs/chat.rs` 被改大 305/568 行，gateway 新增 13 个未跟踪文件，行号与计数自然漂移。
  - `mode/governance` 的“N 个 .rs”实际是“目录条目数”，把 yaml 和子目录算进去了 —— 这是口径错误，不是时间漂移。
  - `08` 的“61 项”与 `gate-facts.json` 的 63 项冲突；后者是仓库自己用来拦截“同一道门禁报 52/54/55”的单一真源，**这条如果原样进 docs，会触发 `check-gate-facts`**。
- **仓库结构计数（02）仍然可靠**：跟踪总数 13,460 vs 现 13,470；`docs` 1,676、`skills` 3,673、`core` 781、`core` 下 `.rs` 762 全部与实测一致。

### A.5 结论：**需重生成**（不是“可直接收录”，也不是“错误太多不收录”）

**不能直接收录**的理由：

1. 上传件是转录，不是文档；发布它会泄漏内部推理与本机路径。
2. 即使只收录 `code-wiki/`，也有 3 处硬数字问题（`mode`/`governance` 的计数口径、`08` 的 61）、5 处过期计数、8 组行号漂移；读者按 `文件:行号` 跳转会落到错误行。
3. `code-wiki/README:5` 有本机绝对路径；进 `docs/` 还会撞 `check-doc-cli-drift` 的 `unclassified_dirs`（wiki 自己在 README 里也算过这笔账）。

**但它不是“错误太多”**：结构、模块划分、关键符号、双引擎路由、四入口、三 Python 栈的叙述与代码高度吻合，28/28 符号可定位。正确处置是**重生成/刷新**，而不是丢弃。

**重生成清单（按优先级）**：

1. 修正 3 个硬数字：`mode` 8 个 .rs（或 14 个目录条目）、`governance` 20 个 .rs（或 21 个目录条目）、`verify.sh --all` **63** 项（引用 `gate-facts.json`，不要手写）。
2. 刷新过期计数：gateway 113 .rs / 95 pub mod、`SUPPORTED_METHODS` 602、`methods.rs` 5,938 行、`chat.rs` 9,377 行、`gui/src-tauri/src/lib.rs` 8,031 行、`pyengine` 1,099 个 .py。
3. 行号二选一：**(a)** 重新按当前工作树生成并写明“行号只对 `<commit>`+当日工作树有效”；**(b)** 去掉行号，只保留“文件 + 符号”（推荐，漂移成本最低）。
4. 删除 `README:5` 的本机绝对路径；如迁入 `docs/`，同时登记 `check-doc-cli-drift.py` 的 `SCANNED_SUBDIRS/EXCLUDED_SUBDIRS`，并跑 `verify.sh --core` 的文档子集。
5. 上传的转录不要进库；如需留证，压缩后放 `audit/` 并脱敏。

---

## B. security-report 核对

### B.1 报告性质与计数

- 文件是 `code-security` 插件的 **Markdown 导出**：只有一张 3,501 条发现的表（表头/标题 6 行 + 3,501 条数据），**没有 P0/P1 分级、没有方法论、没有修复建议**；`目标：.` 表示扫描整仓。
- 工作区**没有** `.code-security.json` 策略文件（实测缺失），所以扫描器没有排除 `artifacts/`、`.workbuddy*/`、`.screenshots/`、`.zcode/` 等目录 —— 这是绝大多数噪音的来源（仅 SEC-304 高熵一条规则就占 93.7%）。
- 分布：

| 严重度 | 条数 | 规则分布 |
|---|---:|---|
| critical（=P0） | 13 | SEC-001 ×4、SEC-301 ×8、SEC-303 ×1 |
| high（=P1） | 21 | SEC-305 ×1、SEC-201 ×13、SEC-008 ×7 |
| medium | 3,381 | SEC-304 ×3,282、SEC-009 ×93、SEC-501 ×6 |
| low | 86 | SEC-206 ×86 |

- **范围事实**：13+21 条 P0/P1 的顶层路径只有 `.screenshots/`、`.workbuddy-ai/`、`.workbuddy/`、`.zcode/`、`.zwork/`、`.trae/`、`artifacts/`、`.env`。**`core/`、`webui/`、`tui/`、`pyengine/`、`server/` 的发布源码里 0 条 P0/P1。**
- **跟踪状态**：`.env` 未被跟踪（`git ls-files .env` 空）；`artifacts/` 只有 25 个历史日志文件被跟踪，**本次 P0 的 .mjs/.pem/.py 都不在其中**；`.screenshots/`、`.workbuddy-ai/` 0 跟踪。即：**这些密钥/口令不会随 clone 发布，但仍在磁盘与本地历史里。**

### B.2 P0（critical）13 条逐条核实

| # | 位置 | 现状（核对到行） | 判定 | 说明 |
|---|---|---|---|---|
| P0-1 | `.screenshots/verify_destinations.mjs:19` | `const cards = await page.$$eval(...)` | **false-positive** | Playwright 的 `$$eval` 是选择器求值，不是 JS `eval`；规则子串误判 |
| P0-2 | `.screenshots/verify_new_build.mjs:19` | `const sidebar = await page.$$eval(...)` | **false-positive** | 同上 |
| P0-3 | `.workbuddy-ai/tmp/recover_en_from_bundle.cjs:73` | `const obj = new Function('return (' + literal + ')')()` | **confirmed** | 真实动态执行；临时恢复脚本，已忽略，风险限于本机 |
| P0-4 | `.zcode/workflow-runs/dwfrun-cae8725c-…mjs:9` | `export const payload = {…}`（生成脚本的数据字面量） | **false-positive（位置）** | 命中文本在字符串里；文件整体用 `node:vm` 执行生成代码，属生成器设计；运行后应删除 |
| P0-5 | `artifacts/account-order-audit.mjs:5` | `password: '168KLJyouth.'` | **confirmed** | 明文口令，真实可复用 |
| P0-6 | `artifacts/admin-gate-audit.mjs:15` | 同上 | **confirmed** | 同一口令 |
| P0-7 | `artifacts/admin-gate-audit.mjs:18` | 同上 | **confirmed** | 同一口令 |
| P0-8 | `artifacts/admin-gate-audit.mjs:19` | `username: 'KLJyouth', password: '168KLJyouth.'` | **confirmed** | 后台管理员口令 |
| P0-9 | `artifacts/admin-mobile-audit.mjs:13` | `password: '168KLJyouth.'` | **confirmed** | 同一口令 |
| P0-10 | `artifacts/admin-plan-audit.mjs:15` | 同上 | **confirmed** | 同一口令 |
| P0-11 | `artifacts/admin-view-audit.mjs:13` | 同上 | **confirmed** | 同一口令 |
| P0-12 | `artifacts/admin-views-audit.mjs:13` | 同上 | **confirmed** | 同一口令 |
| P0-13 | `artifacts/e2e-private-browser-results/…/loopback-preview-key.pem:1` | `-----BEGIN PRIVATE KEY-----` | **confirmed** | 真实 PEM 私钥；测试产物，未跟踪 |

### B.3 P1（high）21 条逐条核实

| # | 位置 | 现状 | 判定 | 说明 |
|---|---|---|---|---|
| P1-1 | `.env:3` | `MARGUERITE_API_KEY=sk-bfd5…[REDACTED]` | **confirmed** | 形似真实 DeepSeek Key；文件被 `.gitignore:2` 忽略，但**历史里出现过**（见 B.5） |
| P1-2 | `.trae/specs/cli-workbench/bloom-mode-and-platform.md:155` | 规格表写“md5 签名”（宝塔 OpenAPI） | **false-positive** | 文档描述协议事实，不是弱哈希用于口令 |
| P1-3 | 同上 `:347` | 版本记录里的“md5 签名” | **false-positive** | 同上 |
| P1-4 | `.workbuddy-ai/memory/2026-10-19.md:105` | 产物归档“md5 e98639e6…” | **false-positive** | 文件完整性指纹，不是口令哈希 |
| P1-5 | 同上 `:132` | 另一个 md5 指纹 | **false-positive** | 同上 |
| P1-6 | `.workbuddy-ai/memory/2026-10-21.md:421` | “三处 index.html md5 一致” | **false-positive** | 同上 |
| P1-7 | 同上 `:600` | “两处部署副本 md5 一致” | **false-positive** | 同上 |
| P1-8 | `.workbuddy/memory/2026-08-05.md:284` | “新增依赖 md5 = 0.8” | **false-positive** | Cargo 依赖名/版本，不是哈希 |
| P1-9 | `.workbuddy/memory/2026-10-08.md:55` | “package.json md5 前后一致” | **false-positive** | 文件指纹 |
| P1-10 | `.workbuddy/memory/2026-10-09.md:18` | 表格列“修复前 md5” | **false-positive** | 文件指纹 |
| P1-11 | 同上 `:63` | “副本↔源码 md5 一致性”门禁 | **false-positive** | 文件指纹 |
| P1-12 | `.workbuddy/memory/archive/MEMORY-pre-2026-10-29.md:148` | 门禁名里含 `DUAL_IM…` | **false-positive** | 可能是子串误判，正文无哈希 |
| P1-13 | `.zwork/runs/4d1ed840/task-uwf-reconcile-…md:111` | 任务描述“index.html md5 一致” | **false-positive** | 文件指纹 |
| P1-14 | `artifacts/autoclaw-recon-2026-11-27/07-文件整理方案.md:210` | “MD5 校验：7 个文件互不相同” | **false-positive** | 去重校验说明 |
| P1-15 | `artifacts/account_entitlements_inspect.py:8` | `c.execute("select name from sqlite_master …")`（**不是 f-string**） | **false-positive** | 规则把相邻行的 f-string 归到本行；本行无拼接 |
| P1-16 | 同上 `:11` | `f'pragma table_info({name})'` | **false-positive（实际风险低）** | `name` 来自 `sqlite_master` 的表名，不是用户输入；只读取证脚本 |
| P1-17 | 同上 `:16` | 同 `:11` | **false-positive** | 同上 |
| P1-18 | 同上 `:18` | `f'select * from {name} where org_id=?'` | **false-positive（实际风险低）** | 表名来自库元数据；值已参数化 |
| P1-19 | `artifacts/attachment-evidence-2026-11-11/inspect-session-db.py:17` | `f'select count(*) from "{t}"'` | **false-positive** | `t` 来自 `sqlite_master`；只读、只打印 |
| P1-20 | 同上 `:18` | `f'pragma table_info("{t}")'` | **false-positive** | 同上 |
| P1-21 | `artifacts/db_content_inspect.py:6` | `f'select count(*) from {table}'` | **false-positive** | `table` 是硬编码元组（`market_products` 等），无外部输入 |

### B.4 统计

| 判定 | P0 | P1 | 合计 |
|---|---:|---:|---:|
| confirmed | 10（P0-3、P0-5..12、P0-13） | 1（P1-1，另有 B.5 新增 1） | 11（+1 报告外） |
| false-positive | 3（P0-1/2/4） | 20（13 个 MD5 + 7 个 SQL） | 23 |
| fixed | 0 | 0 | 0 |

> 注：P0 confirmed 计 10 条 = 8 条硬编码口令 + 1 条 `new Function` + 1 条私钥；P1 confirmed 是 `.env`。总计 11 条 confirmed，加 B.5 的 1 条 = 12 条真实问题。

### B.5 报告漏掉的 P0：API Key 进入过 `origin/master` 历史

| 证据 | 内容 |
|---|---|
| 当前文件 | `smoke_orchestrate.sh:21` 现在是 `API_KEY="…"` 从环境变量/`.env` 读取（已修复当前树） |
| 历史 | 在 `9362b1f7`（2026-08-18 初始化）到 `95f1d3f8^` 的版本里，第 21 行把 `sk-bfd5…[REDACTED]` 作为 `API_KEY` 的默认值 |
| 远端 | `git log origin/master -S 'sk-bfd59e…'` = **2 个提交**；即已推送，不是本地孤本 |
| 未跟踪 | `.env` 从未被跟踪；`*.pem` 路径下未检出历史私钥（`git log --all -S 'BEGIN PRIVATE KEY' -- *.pem` = 0） |

**影响**：换机器/清空 `.env` 后 Key 仍留在 git 对象里；任何拿到仓库历史的人都能取到。**处置：先轮换 Key，再决定是否改写历史**（改写 166 个领先提交风险高，轮换是必做项）。

### B.6 可执行修复清单（不改代码，按顺序）

**P0（今天做）**

1. **轮换 DeepSeek Key**：在 DeepSeek 控制台 revoke `sk-bfd5…[REDACTED]`，生成新 Key 只写入本机 `~/.marguerite/config.yaml` 或系统凭据库；确认 `.env` 权限为仅当前用户。
2. **轮换 `168KLJyouth.`**：到 `gxggm.com` / 本地 `127.0.0.1:8790` 的后台改密；按“已泄露”处理；排查同一口令在 6 个审计脚本外的复用。
3. **删除/隔离 6 个审计脚本**：`artifacts/{account-order,admin-gate,admin-mobile,admin-plan,admin-view,admin-views}-audit.mjs`——要么删除，要么把口令改成 `process.env.AUDIT_PASSWORD`（脚本是一次性取证，建议删除）。
4. **处理 PEM**：删除 `artifacts/e2e-private-browser-results/preview-origin-csp-Control-…/loopback-preview-key.pem`；若它保护过任何可达服务，重新生成密钥对。
5. **替换 `new Function`**：`.workbuddy-ai/tmp/recover_en_from_bundle.cjs:73` 改用 `JSON.parse`；文件本身可删（tmp）。
6. **清理生成物**：删除 `.zcode/workflow-runs/*.mjs`（每次运行都会重建）。

**P1（本周做）**

7. **加策略文件** `.code-security.json`：`exclude` 至少覆盖 `artifacts/、.workbuddy*/、.zcode/、.zwork/、.screenshots/、docs/archive/、third_party/`；`failOn: "high"`。
8. **规则降噪**：SEC-001 加 Playwright `$$eval` 例外；SEC-201 跳过 `*.md`/memory（或只在源码文件生效）；SEC-008 要求“外部输入 → SQL”的污点链（表名来自 `sqlite_master` 不算）；SEC-304 跳过 JSON 数据/夹具文件。
9. **重扫并验收**：`secure_scan` → `secure_report`，目标 `critical=0、high=0`（在排除目录后）；把 `security-report.md` 重新导出并附策略版本。
10. **历史决策**：轮换后可选 `git filter-repo` 清除 `smoke_orchestrate.sh` 的旧 blob；若仓库已公开分发，**必须**轮换；改写历史需全量协调 166 个领先提交与远端，不建议仓促做。
11. **回归证据**：修复后用 `git log origin/master -S 'sk-bfd…'` 应只剩历史提交（若不改写）或 0（若改写）；`git grep` 当前树应为 0；`secure_scan` 应为 0 critical/high。

### B.7 对报告本身的评价

- 它是一张**未加策略的原始发现表**，不是可执行报告；93.7% 的条目是 SEC-304 高熵误报，96.6% 是 medium。
- 它的 P0/P1 **没有一条在发布源码**，所以不能据此说“产品有 13 个严重漏洞”；它证明的是**本机工作区卫生差**（一次性脚本、审计产物、记忆文件混在仓库里）。
- 唯一真正需要升级处置的是 `.env` + 历史 Key（B.5）和真实口令/私钥；其余按“删除/忽略/降噪”处理即可。

---

## C. DSH 0.2.2 升级文档核对

### C.1 逐条核对（存在 / 缺失 / 版本不符）

| # | 文档声称 | 本机核实（只读） | 判定 |
|---|---|---|---|
| C-1 | 内核升到 `0.2.2-rc.5` | `E:\DeepSeek\dsh-canary\node_modules\@deepseek-ai\dsh\package.json` = 0.2.2-rc.5；`node bin.js --version` = `0.2.2-rc.5` | **一致** |
| C-2 | 官方 bundle 同步 0.2.2-rc.5 | `@deepseek-ai/dsh-base`、`dsh-web-app` 均 = 0.2.2-rc.5 | **一致** |
| C-3 | profile 组合条目 236 → **249** | `--dump-config` 成功（2,106 行，79 个 bundle 段）；顶层 `- id:` = **255 行 / 253 唯一** | **数字不符**（+4..+6；计数口径/时点不同） |
| C-4 | ArtCraft CLI 14 个 | `E:\DeepSeek\dsh-canary\dsh-home\crafts\bin\*-cli.exe` = **14** | **一致**（文档写 `crafts\bin`，少 `dsh-home\` 前缀） |
| C-5 | 13 个能力插件及版本 | 13/13 精确：codegraph 0.6.5、code-review 0.6.0、code-security 0.10.5、test-autofix 0.1.3、oracle-gate 0.2.0、ui-ux 1.5.0、web-clone 1.7.0、read-url 1.9.4、dialog-fence 0.15.2、better-debug 0.3.8、context 0.90.1、opc-ops 0.1.1、plugin-health 3.3.0 | **一致** |
| C-6 | profile 直接依赖 30 个 | `profiles/web/package.json` `dependencies` = 30 | **一致** |
| C-7 | compatibility.json 豁免 | `{"dsh-workbuddy-connect@0.7.9":["0.2.1-rc.5","0.2.2-rc.5"]}` | **一致** |
| C-8 | 6 个领域技能 | `dsh-home/skills` 下 6 目录，`SKILL.md` frontmatter 正常；本会话技能清单也含这 6 项 | **一致** |
| C-9 | 契约 20 节 / 208 行 | `cordis.patch.yml` 含 `## 1`…`## 20`；`106-313` 正好 208 行 | **一致** |
| C-10 | preset 29 个插件名、0 处 `list-agents` | 29 个唯一包名（30 个 `name:` 条目，含 `dsh-agent-preset` 自身）；`list-agents` = 0 | **一致** |
| C-11 | `--check` 退出码 0，与官方预设一致 | 实跑 `node E:\DeepSeek\sync-dsh-preset.js --check` = **exit 1**；输出“契约行数: 208 / 与官方预设: 有差异” | **不一致（文档过期或误报）** |
| C-12 | `sync-dsh-preset.js` 是防复发工具 | `--dry-run` 对比：重建结果会**删除** `cordis.patch.yml:433-438` 的顶层 `agent-default-model`（provider `deepseek-official` / model `deepseek-flash` / reasoningEffort `max`） | **风险（文档未提）** |
| C-13 | 4567 实例不可用、profile 为空 | 4567 无监听；`D:\Downloads\Marguerite\dsh-data\profiles\web` 0 文件；`dsh-launcher/package.json` 仍 `^0.2.1-rc.5` | **一致** |
| C-14 | REA 6.9.0 本地安装、Node 22.23.4 | `~/.rea/dsh/agents/6.9.0/node_modules` 存在；`node/version.txt` = 22.23.4；`launcher.log` 出现 `launch local-install ver=6.9.0 node=provisioned(22.23.4)` 与 `sanitized 15 surrogate pattern(s)` | **一致** |
| C-15 | `tools/list` 返回 255 个工具 | 未重新握手；本次会话 REA 工具已注入（可正常调用） | **部分（数量未复核）** |
| C-16 | 13 个包“无 install/postinstall 脚本” | 均无 `install/postinstall/preinstall` 生命周期钩子；但 `dsh-context` 有 `prepare`，`dsh-dialog-fence` 有 `install-plugin/uninstall-plugin` 名义脚本 | **基本一致，口径需注明** |
| C-17 | `/` 带签名 Cookie 返回 200（45,716 B）、`/api/dialog-fence` 返回 `ok:true` | 无 Cookie：`GET /` = **401**；`GET /api/dialog-fence` = **401**（需启动令牌） | **未复核**（与鉴权行为一致，不能证伪） |
| C-18 | 服务 PID 33804/29948/30056 | 当前 4568 = **PID 2584**（08:11:25 启动） | **非缺陷**（重启后的正常变化） |

### C.2 差距清单（按严重度）

1. **P1 — `--check` 不可复现（C-11）**：文档第七节说“退出码 0（与官方预设已一致）”，现在 exit 1。差异有 10 行，来源是：
   - 顶层 `agent-default-model`（`cordis.patch.yml:433-438`）不在官方 `standard.patch.yml` 里；
   - `customSkillDirs` 在文件里是 3 行展开，脚本重建为 1 行（纯格式差异）。
   结论：文档该条验证已过期；若在别的机器上复跑 `--check`，会得到红。
2. **P1 — 防复发脚本会吞配置（C-12）**：`sync-dsh-preset.js` 用 `patchLines.slice(oldStart)` 把 `preset-standard` 之后的**所有**内容当作预设体，重建时只保留官方内容 + persona。`agent-default-model` 恰好被追加在 `preset-standard` 后面（顶级条目），所以下一次“升级后跑一次”会静默删掉它，导致默认模型/推理档回退。文档第七节没有提示这个边界。
   - 修复建议（文档层）：在 `七` 加一句“脚本只应处理 `preset-standard` 段；本机在其后追加的顶级条目需另行备份/合并”；或给脚本加边界（如只吃到下一个顶层 `- id:` 前）。
3. **P3 — 249 vs 253/255（C-3）**：数量不是关键，但文档把它当验收读数。建议改成“以 `--dump-config` 实际输出为准”，或在括号里注明计数方式。
4. **P3 — 路径前缀（C-4）**：`crafts\bin` 实际在 `dsh-home\crafts\bin`；文档读者按字面找会落空。
5. **P3 — 安装脚本口径（C-16）**：建议写成“无 `install/postinstall` 生命周期钩子；`dsh-context` 带 `prepare`、`dsh-dialog-fence` 带 `install-plugin` 命令”，避免下一次体检误判。
6. **未复核项**：`/` 的 45,716 B、`/api/dialog-fence` 的 `ok:true`、REA 的 255 工具数、`npm install` 的“68 新增/384 变更”。这些不影响结论，但不应被当作已验证。

### C.3 结论

文档的**能力装配部分可信**：13 个插件（含精确版本）、6 个技能、20 节契约、29 个预设插件、REA 6.9.0 本地链路、4567 停用、30 个直接依赖，都能在本机逐项对上。**需要修正的是两处“验证结论”**：`--check` 的 exit 0 已不成立；防复发脚本存在删除本地模型配置的边界风险。

---

## D. 与仓库 docs 的重复/矛盾（10 条最值得合并/修正）

> 说明：本节只列条目与建议，**未修改任何 docs**。`Code Wiki` 列指 `code-wiki/` 的实际内容（不是上传转录）。

| # | 主题 | Code Wiki 的说法 | docs 的现状 | 代码/实测 | 建议动作 |
|---|---|---|---|---|---|
| D-1 | 记忆层数 | code-wiki/03 第 7 节：9 层（`FLOOR_ORDER` 9 项） | `docs/architecture.md:20` “7+1 记忆楼层”；`:133` “7 层 + 1 层经验，共 8 层” | `core/src/memory/layers.rs:44` = 9 项 | **改 docs 两处为 9 层**；`docs/development.md:37` 的 “7+1” 同改 |
| D-2 | 前端架构守卫数 | code-wiki/05 第 4.2 节：16 个 | `docs/agents/02-build-and-test.md:19` “14 项守卫” | `webui/package.json:14` = 16 | **改 docs 为 16**（wiki 正确） |
| D-3 | 桌面主窗口加载什么 | code-wiki/05 第 3.2 节：主窗 `url=splash.html`，控制台地址由 `control_url` 下发 | `docs/architecture.md:36/176`、`AGENTS.md:63-64` “主窗口加载 webui 控制台” | `tauri.conf.json` 主窗 `splash.html`；`lib.rs` `app_control_url` | **改写表述**为“splash 启动后由壳导航到 `/control/`”，避免“主窗直接加载”的误解 |
| D-4 | `artifacts/` 跟踪数 | code-wiki/02 第 2.1 节：`git ls-files artifacts` = **25**；`.gitignore:162` 是 `/artifacts/` | `AGENTS.md:85` “实测 `git ls-files artifacts` = **0**”，且引 `.gitignore:127`（该行实为注释；规则在 `:162` 与 `:300`） | 实测 = 25（25 个历史日志/快照） | **改 AGENTS.md** 的“0”与行号；同时说明“25 个是历史强制跟踪，不代表目录可发布” |
| D-5 | CLI 手册版本 | code-wiki/05 第 1 节：手册自述 v0.1.5，引擎 0.2.25 | `docs/cli-reference.md:1/4` “（v0.1.5）”“适用于 v0.1.5” | `core/Cargo.toml` = 0.2.25 | **更新版本/适用范围**，或明确标“历史手册”并指向 `--help` |
| D-6 | GUI 技术栈 | code-wiki/05 第 3.1 节：纯 Tauri 壳，React 已归档，前端只在 `webui/` | `docs/development.md:17` “GUI (Tauri React 桌面)” | `gui/package.json:6` 自述“不再包含前端源码”；`gui/src` 已移除 | **改 docs 的图**；这是最容易误导新人的一条 |
| D-7 | CLI 子命令数 | code-wiki/03 第 1 节：22 个 | `docs/development.md:22` “19 subcmd” | `argv.rs:96` = 22 | **改 docs 为 22** |
| D-8 | 总览文档 | 01 是真正的架构总览（四入口/分层/数据流/不变量） | `docs/overview.md` 实际是“methods.rs 方法族分治收尾 + 编译修复”的一次性工作日志 | `docs/overview.md:1-4` | **把 `docs/overview.md` 改名/归档为工作日志，用 wiki 01 补“总览”位**（或在 `docs/README.md` 改导航） |
| D-9 | 模块清单 | code-wiki/03 第 14 节覆盖 100+ 模块（含 `kb/codeintel/node/schedule/devices/projection/…`） | `docs/architecture.md` 的目录树只列了 20 余个模块；`:236` 自述“内容由AI生成”；`code-wiki/01:8` 自己也指出缺 `aris_brain/poker/devices/node/brief/bot` | `core/src/lib.rs:5-136` | **合并 code-wiki/03 第 14 节的模块表进 `docs/architecture.md`**，或退役该页、让 wiki 接管 |
| D-10 | `verify.sh --all` 项数 | 08:175：“调度项数 **61**（gate-facts 2026-11-17）” | `docs/agents/02:53-54`、`docs/agents/08-kickoff-contract.md:74` 均写 **63** | `scripts/gate-facts.json` = **63**（2026-12-04） | **进 docs 前先把 61 改成 63**；否则会触发 `check-gate-facts`（该门禁专门拦 52/54/55/61 这类漂移） |

**合并优先级建议**：

1. 先修 D-1/D-2/D-4/D-6/D-7/D-10 —— 都是**一行数字/术语**，风险最低、收益最高。
2. 再处理 D-3/D-5/D-8 —— 涉及叙述重构，需一次小评审。
3. 最后做 D-9 —— 模块清单合并工作量大，可先“wiki 作为链接附录”，等重生成后再整体替换。

**重复而非矛盾的合并候选**（不进上表 10 条）：

- 02-repository-layout → `docs/development.md` 的“项目结构”段（docs 现为 V2.1 旧图）。
- 04-gateway-rpc → `docs/mcp.md` 只讲 MCP 客户端/服务端，缺网关 WS 方法面；wiki 04 可补“网关 RPC”一章，但要先刷新 602 条方法数。
- 07-dependencies → `docs/development.md` 的依赖段；wiki 的 workspace 图可直接复用。
- 08-run-and-verify → `docs/development.md` 的构建/测试段；注意 63 项与 `--fast/--core` 分层要与 `verify.sh` 同步。

---

## E. 未验证 / 边界

1. **Code Wiki**：未运行 `cargo/npm/pytest/verify.sh`；所有“可运行”结论只来自静态读取与计数。
2. **security-report**：未验证 `.env` 中 Key 的**有效性**（刻意不发起外部请求）；未对 `gxggm.com` 做任何登录尝试；未重跑扫描器（避免写 `.code-security/state.json` 之外的副作用）。
3. **DSH**：未带签名 Cookie 复现 `/` 的 200 与 45,716 B；未复算 REA 的 255 工具；未复核 `npm install` 的 68/384 包数；未运行 `sync-dsh-preset.js` 的写盘路径（只跑 `--check/--dry-run`）。
4. **时间**：报告内 DSH 章节出现 “2026-12-06” 的未来日期，本次只按**当前机器状态**核对，不判断文档写作时点。
5. **未修改 docs**：本轮只读；D 节的 10 条是修复建议，不是已改。

---

## F. 复现命令（只读）

```powershell
# 1) 上传转录规模 / 结构
$w = "E:\DeepSeek\dsh-canary\dsh-home\attachments\v1\files\4f\4fd5e64bdbce6841339b48b0aa2ffdbca4928311ed1e4a587142978733d67f75\生成项目Code Wiki文档.md"
(Get-Content -LiteralPath $w | Measure-Object -Line).Lines
(Select-String -LiteralPath $w -Pattern '^\*\*(User|Assistant)\*\*$').Count

# 2) code-wiki 文件数 / 总字节 / 断链（node）
node -e "const fs=require('node:fs');const b='D:/Downloads/Marguerite/code-wiki/';const f=fs.readdirSync(b).filter(x=>x.endsWith('.md'));console.log(f.length, f.reduce((n,x)=>n+fs.statSync(b+x).size,0))"

# 3) 网关 .rs / pub mod / SUPPORTED_METHODS（第一条只算跟踪文件=100；含未跟踪为 113）
(git ls-files core/src/gateway | Select-String '\.rs$' | Measure-Object -Line).Lines
(Select-String -Path core/src/gateway/mod.rs -Pattern '^pub mod ' | Measure-Object -Line).Lines
(Select-String -Path core/src/gateway/protocol.rs -Pattern '^\s+"[a-z]' | Measure-Object -Line).Lines   # 粗略法；精确法见报告 A.3

# 4) gate-facts（63 项单一真源）
Get-Content scripts/gate-facts.json -Raw

# 5) 安全报告：P0/P1 计数（critical/high）
$p = "E:\DeepSeek\dsh-canary\dsh-home\attachments\v1\files\ca\ca2609fa22ace0566f63eb44259bc33a921f907645e9fe883bc6d48638c5927c\security-report.md"
(Select-String -LiteralPath $p -Pattern '^\| critical \|' | Measure-Object -Line).Lines
(Select-String -LiteralPath $p -Pattern '^\| high \|' | Measure-Object -Line).Lines

# 6) 密钥：跟踪/忽略/历史
git check-ignore -v .env artifacts/account-order-audit.mjs
git log origin/master --oneline -S 'sk-bfd5…[REDACTED]' -- .

# 7) DSH 版本 / 预设 / 配置条目
node E:\DeepSeek\dsh-canary\node_modules\@deepseek-ai\dsh\lib\bin.js --version
node E:\DeepSeek\dsh-canary\node_modules\@deepseek-ai\dsh\lib\bin.js --profile web --dump-config
node E:\DeepSeek\sync-dsh-preset.js --check
```

> 说明：第 3 步的 `SUPPORTED_METHODS` 粗略计数会偏大（含事件名/注释），报告 A.3 的 602 是对 `&[ … ];` 块内引号字符串去重后的精确值。

---

## 附：本报告涉及的关键文件

| 文件 | 用途 |
|---|---|
| `code-wiki/README.md` … `08-run-and-verify.md` | 被核对的真实 wiki（未跟踪） |
| `core/src/gateway/{mod,server,protocol,methods,chat}.rs` | 网关计数/行号核对 |
| `core/src/memory/layers.rs`、`core/src/cli/argv.rs`、`core/src/model/llm.rs` | 关键符号核对 |
| `webui/package.json`、`gui/src-tauri/tauri.conf.json`、`gui/package.json` | 前端/守卫/桌面壳核对 |
| `scripts/gate-facts.json` | 63 项单一真源 |
| `.env`、`smoke_orchestrate.sh` | 密钥现状/历史 |
| `E:\DeepSeek\dsh-canary\dsh-home\profiles\web\{package.json,cordis.patch.yml,compatibility.json}` | DSH 装配核对 |
