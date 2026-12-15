# MD 修复报告 · misc-memory（.trae / .workbuddy / .workbuddy-ai / .zwork / .zcode / .dumate / .marguerite / .github）

- **Scope**：`audit/md-remediation-2026-12-05/scopes/misc-memory.txt`，156 份 Markdown。
- **结论：0 文件改动（修复 0 份）**。before = after：`broken=4 fileUrls=62 absPaths=64 markers=162`。
- **4 条 broken 全部有定位结论**：3 条是「安装副本只复制 SKILL.md」的结构性产物（改哪一份都会破坏另一份的正确性），1 条是扫描器误报（代码块内引用的死链样本）。按 BRIEF「有疑问的条目列为待人工而不是猜」，本 scope 不猜改，逐条给依据。
- **130 项按历史证据豁免**（62 fileUrls + 64 absPaths + 4 broken），markers 162 仅统计不清零。

---

## 1. Scope 规模与分类

### 1.1 数量与跟踪状态

| 项 | 数值 | 依据 |
|---|---|---|
| scope 文件数 | 156 | scope 清单行数，逐份 `fs.existsSync` 校验，**0 份缺失** |
| 被 git 跟踪 | **1**（`.github/pull_request_template.md`） | `git ls-files .github` = 7（含 ISSUE_TEMPLATE/*.yml、workflows），scope 内 md 仅 1 份 |
| 未跟踪 / 整目录忽略 | 155 | `.gitignore:145/149/150/151/156` 忽略 `.marguerite/ .dumate/ .trae/ .workbuddy/ .workbuddy-ai/`；`.git/info/exclude:3-4` 忽略 `.zcode/ .zwork/`；8 个目录 `git ls-files` 均 = 0（除 .github） |
| 分类：current（面向当前读者） | **1**（`.github/pull_request_template.md`） | 唯一随仓库发布、新贡献者会看到的文件 |
| 分类：historical / 本机工作记录 | **155** | 会话记忆、运行日志、一次性计划、审计报告、技能安装副本 —— 按 BRIEF §2 属「保留证据、不做改写」 |

### 1.2 目录定性（这是什么 / 是否还有效 / 是否该归档）

| 目录 | 文件数 | 这是什么 | 是否还有效 | 是否该归档 |
|---|---|---|---|---|
| `.github` | 1（+3 ISSUE_TEMPLATE yml、workflows） | 仓库发布物：PR 模板 | **有效**。模板引用的 6 个目标全部存在：`CONTRIBUTING.md`、`CODE_OF_CONDUCT.md`、`scripts/verify.sh`、`scripts/check-doc-cli-drift.py`、`docs/cli-reference.md`、`core/src/cli/argv.rs` | 不归档，保持现状（唯一需人工确认的是 1 处内容陈旧，见 §5-3） |
| `.marguerite` | 2 | Marguerite 应用自身运行时数据：`progress.md`（逐轮进度日志）、`project-memory.md`（空模板，全是「待补充」占位） | **仍在写**（最新条目 2026-12-03）。它是 app 自动追加的日志，不是文档 | 日志按日期归档，模板保留；**不要人工改写历史行**（第 9-10 行是当时回复的逐字引用） |
| `.zwork` | 3 | ZWork 并行 run 的参与者记录（`4d1ed840` uwf-reconcile、`c4bf7535` fast_gate#1.fixer#2、`e5f8c1e6` 研究员） | **已失效**（2026-11-27 ~ 12-01 的一次性 run 产物，没有脚本再读它） | 建议归档/清理（本机工作区，不入库） |
| `.zcode` | 1 | ZCode 会话计划：`plan-sess_edc3dcf2…`（对话页与三模式工作台 P0-0 收尾） | **已失效**（2026-11-25 计划，任务已被后续实现覆盖） | 归档；19 条 `file:///` 证据保留在计划里即可 |
| `.dumate` | 3 | DuMate 收件箱计划 `PHASE_B_PLAN.md`（状态「待确认」）+ 两份 xlsx 任务 README | **已失效**（最新 2026-10-20，计划状态从未转成「已确认」） | 归档；不要当作有效计划引用 |
| `.workbuddy` | 62 | WorkBuddy 本机长期记忆 + 三轮审计：`memory/` 49（含 `MEMORY.md` 不变量索引）、`audit/` 6、`audit2/` 5、`audit3/` 1、`artifacts/` 1 | **记忆仍在用**（`memory/2026-12-05.md` 今天仍在追加）；audit1-3 是冻结留证 | memory 保留（只追加不重写）；audit* 保留为证据，不要为清零扫描而改 |
| `.workbuddy-ai` | 27 | 上一代 WorkBuddy 记忆（`memory/` 15，含 topics 3）+ `tmp/` 12 份构建同步副本（music/wallpapers README、dist_sync_*、old-embedded-*） | **已被 `.workbuddy` 取代**（最新 2026-10-27，无新增）；`tmp/` 12 份是打包同步残留，非文档 | 记忆整体归档；`tmp/` 建议直接删（删除不在本任务范围，见 §5-4） |
| `.trae` | 57 | `documents/` 23（计划/研究/考古）+ `specs/` 17（5 组规格，今天仍有新 spec）+ `skills/` 17（**本机技能安装副本**，源在 `docs/agents/skills/`） | documents/specs：**工作记录，已交付即历史**；skills：**有效但需按源同步**（1 份已陈旧，见 §5-2） | documents/specs 归档；skills 不归档但要重跑安装脚本；`agent-engineering-core`（8 文件）无 tracked 源，属旧技能，可归档（§5-6） |

### 1.3 分类小结

- **current = 1**：`.github/pull_request_template.md`（扫描 0 issue，复检见 §3.1）。
- **historical = 155**：全部是 gitignored 的本机会话记忆/运行日志/一次性计划/审计留证/技能安装副本。按 BRIEF §2，其中的 `D:\`、`file:///`、已删除文件引用属当时证据，不做归零式改写。

---

## 2. Before / After 扫描数字

命令（两次完全相同，before 落 `%TEMP%\md-before-misc-memory.json`，after 落 `%TEMP%\md-after-misc-memory.json`）：

```
node audit/md-remediation-2026-12-05/scan-md.mjs audit/md-remediation-2026-12-05/scopes/misc-memory.txt --json %TEMP%\md-<phase>-misc-memory.json
```

| 指标 | before | after | Δ |
|---|---|---|---|
| files | 156 | 156 | 0 |
| broken | 4 | 4 | 0 |
| fileUrls | 62 | 62 | 0 |
| absPaths | 64 | 64 | 0 |
| markers | 162 | 162 | 0 |

**为什么 Δ 全 0**：本 scope 没有「该修且可安全修」的项。current 文档本来 0 issue；4 条 broken、62 条 fileUrls、64 条 absPaths 全部落在 historical 文件，逐条判定见 §3 与 §4。

### 2.1 分目录 before 明细

| 目录 | files | broken | fileUrls | absPaths | markers |
|---|---|---|---|---|---|
| `.github` | 1 | 0 | 0 | 0 | 0 |
| `.marguerite` | 2 | 0 | 0 | 2 | 5 |
| `.dumate` | 3 | 0 | 0 | 0 | 1 |
| `.zwork` | 3 | 0 | 0 | 3 | 6 |
| `.zcode` | 1 | 0 | 19 | 0 | 0 |
| `.workbuddy-ai` | 27 | 0 | 0 | 9 | 24 |
| `.trae` | 57 | 3 | 43 | 18 | 47 |
| `.workbuddy` | 62 | 1 | 0 | 32 | 79 |
| **合计** | **156** | **4** | **62** | **64** | **162** |

---

## 3. 修复清单

**本 scope 修复 0 个文件、0 行**（无 edit/write 调用作用于 scope 内任何 .md；改用时间戳与 git status 双证，见 §6.3）。

### 3.1 唯一 current 文档的复检（`.github/pull_request_template.md`，48 行）

扫描器 0 issue，另做人工核对：

| 检查项 | 结果 |
|---|---|
| Markdown 链接 | 2 条：`../CONTRIBUTING.md`、`../CODE_OF_CONDUCT.md` —— 均在仓库根存在 |
| 正文引用的命令/文档路径 | `scripts/verify.sh`、`scripts/check-doc-cli-drift.py`、`docs/cli-reference.md`、`core/src/cli/argv.rs` —— 全部存在 |
| `file:///` 本机链接 | 0 |
| 仓库根绝对路径（`D:\Downloads\Marguerite`） | 0 |
| 根绝对链接 `](/…)` | 0 |
| 带 title 的链接 `[x](p "t")`（扫描器盲区） | 0 |
| HTML `href/src`（扫描器盲区） | 0 |

→ **无需修复**。

### 3.2 4 条 broken 的逐条判定（为什么不改）

| # | 位置 | 目标 | 扫描器判定 | 处置 | 依据 |
|---|---|---|---|---|---|
| 1 | `.trae/skills/marguerite-ppt-craft/SKILL.md:51` | `anti-patterns.md` | broken | 不改（豁免） | 见第 3 条合并理由 |
| 2 | `.trae/skills/marguerite-ppt-craft/SKILL.md:52` | `checklist.md` | broken | 不改（豁免） | 见第 3 条合并理由 |
| 3 | `.trae/skills/marguerite-ppt-craft/SKILL.md:63` | `README.md` | broken | 不改（豁免） | ① 该文件与 tracked 源 `docs/agents/skills/marguerite-ppt-craft/SKILL.md` **逐字节相同**（sha256 实测一致）；② 安装脚本只 `Copy-Item …SKILL.md`（`docs/agents/skills/README.md:34-37`），兄弟文件从不复制到安装目录；③ 同 README :49 明确「不要反向同步（`.trae/` 是产物）」，`marguerite-ppt-craft/README.md:38` 明确「手改会在下次安装时被覆盖」，:4 要求两份 SKILL.md 逐字节一致；④ 同一 SKILL.md 在 tracked 目录里三条链接**全部可解析**（兄弟文件就在旁边）。→ 改 `.trae` 副本 = 制造会被覆盖的漂移 + 破一致性校验；改 tracked 副本 = 破坏它本来正确的相对路径。正确修法在安装步骤，见 §5-1。 |
| 4 | `.workbuddy/audit2/04-secondary-deep.md:159` | `docs/agents/02-build-and-test.md` | broken | 不改（扫描器误报） | 该串位于**行内代码**中，是审计报告引用「`artifacts/session-export-2026-11-13.md` 里的死链样本」作为证据（`[`docs/agents/02-build-and-test.md`](docs/agents/02-build-and-test.md)`）。目标文件在仓库里**确实存在**（`docs/agents/02-build-and-test.md`），坏的是它引用的那份未跟踪样本文件；改本行等于篡改引证。 |

### 3.3 扫描器盲点补检（156 份全量）

| 盲点 | 命中 | 说明 |
|---|---|---|
| 带 title 的链接 `[x](p "t")`（正则不匹配） | 0 | 无需人工判 |
| HTML `href=` / `src=` | 1 | `.workbuddy/memory/2026-10-08.md:17`，是正文引用 `<base href="/control/">` 的片段，非活链 |
| 根绝对链接 `](/…)` | 0 | — |

---

## 4. 历史豁免清单（130 项 + markers 162 仅统计）

### 4.1 `file:///` 本机链接 —— 62 条（全部豁免）

- 分布：`.trae/documents` 43、`.zcode/plans` 19。
- 形态：`file://D:/Downloads/Marguerite/…`（19 条）与 `file:///d:/Downloads/Marguerite/…`（43 条），全部指向**本机仓库路径**并带 `#L…` 行号。
- 代表例：
  - `.zcode/plans/plan-sess_edc3dcf2-c4bd-48e7-9e18-2334c4d059f1.md:6` → `file://D:/Downloads/Marguerite/webui/src/App.vue#L316`
  - `.trae/documents/2026-12-04-agent-harness-architecture-research.md:47` → `file:///d:/Downloads/Marguerite/core/src/agent/tool_cycle.rs#L78-L106`（该文件 25 条，本 scope 单文件最多）
  - `.trae/documents/gateway-retryable-write-guard.md:125` → `file:///d:/Downloads/Marguerite/artifacts/2026-11-13-declared-vs-validated-audit.md`
- 豁免理由：两份都是**已交付的研究/计划**，`file:///` 是作者当时在本机点开证据的方式；改成仓库相对路径属「重写历史证据」，且这些文件不随仓库发布（gitignored），不存在「新人点不开」的问题。BRIEF §2 明确 `.trae` 计划属历史。

### 4.2 本机绝对路径 —— 64 条（全部豁免）

| 类别 | 条数 | 分布（主要） | 代表例 |
|---|---|---|---|
| 仓库根 / 子路径（`D:\Downloads\Marguerite…`） | 27 | `.workbuddy` 18、`.trae` 5、`.marguerite` 2、`.zwork` 1、`.workbuddy-ai` 1 | `.workbuddy/memory/2026-08-05.md:395` → `D:\Downloads\Marguerite\bloom-mode-engineering-standard-v2.0.md`；`.trae/documents/mcp-current-state-gap-and-landing.md:15` → `d:\Downloads\Marguerite\docs\design\2026-11-10-mcp-current-state-gap-and-landing.md` |
| 同级 worktree（`D:\Downloads\Marguerite-wt-supervisor`） | 2 | `.trae/documents/2026-11-10-swarm-alias-and-deep-parallel-lower-bound.md:3,112` | 当时并行会话的隔离工作树，今天已不是本仓路径 |
| 仓库根后接中文标点（`D:\Downloads\Marguerite）。`） | 1 | `.zwork/runs/4d1ed840/task-uwf-reconcile-93d52f47a5.md:2` | 引用一句话时把路径写进了句中 |
| 仓库外本机路径 | 34 | `C:\Users\*` 22、`D:\Downloads\<其它工程/文件>` 11、裸 `D:\Downloads` 1 | `.trae/specs/cli-workbench/design-workbench-v2.md:96-98` → `D:\Downloads\_GUI_Agent_archived_20260713\gwwc\` 等旧工程；`.trae/documents/batch3-execution-plan.md:87` → `C:\Users\Administrator\AppData\Local\Temp\mgtp\run\webui\dist` |
| **合计** | **64** | | |

- 指向 `D:\Downloads\Marguerite*` 的共 28 条（27 条子路径 + 1 条仓库根后接中文标点）；其中 **10 条的目标今天仍在磁盘上**（实测 3 个文件 + 7 个目录：`docs/design/…`、`plugins/manifests`、`third_party/external`、`artifacts/…` 等），其余 18 条指向当时存在、现已移动/删除的文件（`bloom-mode-*` 系列、`qa_prompt_*`、`pages/` 等）—— 这正是「当时证据」。
- **1 条属有意示例，不该算缺陷**：`.trae/skills/marguerite-kickoff-contract/SKILL.md:44` 的 `C:\Users\...` 是规则 R16「密钥与本机路径不入库」的反例写法（tracked 源 `docs/agents/skills/marguerite-kickoff-contract/SKILL.md:47` 同样写 `C:\Users\...`）。
- 豁免理由：「仓库根绝对路径改相对路径」只适用于 current 文档；本 scope 的 current 文档（PR 模板）absPaths = 0。历史记忆里的绝对路径是「作者本机跑过什么」的证据，改掉会让审计结论不可复核。

### 4.3 broken 链接 —— 4 条（全部为已解释项）

见 §3.2：3 条 = 技能安装副本的结构性断链；1 条 = 代码块内引用的死链样本（误报）。

### 4.4 markers —— 162 处（仅统计，不清零）

- 分布：`.workbuddy` 79、`.trae` 47、`.workbuddy-ai` 24、`.zwork` 6、`.marguerite` 5、`.dumate` 1。
- 密度最高：`.workbuddy/memory/2026-08-07.md` 与 `2026-08-30.md` 各 12 处。
- 性质：绝大多数是**诚实的未完成状态说明**（「未实现/待补/待验证/TODO」），记录的是当时的真实卡点；BRIEF 明确 markers 不强制清零。

---

## 5. 未修完 / 待人工（6 项，含跨 scope 转交）

1. **`.trae/skills/marguerite-ppt-craft/SKILL.md:51,52,63` 的 3 条断链（不修，建议改安装步骤）**
   风险：低（canonical 副本正常，读者按 `docs/agents/skills/marguerite-ppt-craft/` 阅读无碍）。
   建议修法（不在本任务范围，因为要新增文件/改安装逻辑）：安装时把技能目录下的兄弟 `.md` 一并复制到 `.trae/skills/<name>/`，或在生成安装副本时重写链接；两者都要先改 `docs/agents/skills/README.md` 的安装片段。
2. **`.trae/skills/marguerite-kickoff-contract/SKILL.md` 安装副本已陈旧（27 条 vs 30 条）**
   风险：**中**。实测两份 90 行 vs 98 行、78 个行位不同；安装副本标题为「开工契约（27 条）」，tracked 源与 `AGENTS.md` §8 均为「30 条」，且 tracked 源当前处于未提交修改状态（`git status` 显示 M）。开工时被注入的是旧契约，会与 AGENTS.md 指向的 30 条对不上。
   建议：按 `docs/agents/skills/README.md:31-38` 重跑安装脚本覆盖（不要手改）。
3. **`.github/pull_request_template.md:31` 内容陈旧（非链接问题，未改）**
   该行把 `gui/` 描述为「Tauri desktop shell / **React front end**」，但 `gui/src` 的 React 前端已于 2026-10-21 归档移除（`AGENTS.md` §1、`docs/prd/2026-10-21-gui-react-retire.md`、`docs/legacy/gui-react-2026-10-21`）。
   未改原因：这是**事实陈述变更**，超出「链接/路径修复」范围，且 BRIEF 要求不擅自改结论；请人工决定是否改成「Tauri shell only」。
4. **`.workbuddy-ai/tmp/` 12 份构建同步副本**（`dist_sync_*`、`old-embedded-*` 下的 music/wallpapers README，以及 `draft-agents-senior-dev-engineer.bak.md`、`workbench-context.md`）
   风险：无（不影响任何链接），但属垃圾，会让后续扫描反复命中。删除属破坏性操作，不在本任务范围，需人工确认。
5. **（跨 scope，转交）`docs/agents/skills/README.md:25` 与源不一致**
   该表仍写 `marguerite-kickoff-contract` 是「20 条可判定规则」，而 tracked SKILL.md（98 行）与 `AGENTS.md` §8 均为 30 条。该文件不在本 scope（应属 docs-current/md-docs），本次未改，转交对应 scope。
6. **（归档建议）`.trae/skills/agent-engineering-core/` 8 份文件**
   该技能在 `docs/agents/skills/` 下**没有 tracked 源**（9 个 tracked 技能不含它），`docs/agents/skills/README.md` 的安装/同步脚本也不会覆盖它 —— 属旧一代本机技能，建议归档或删除（本机范围）。

---

## 6. 复查命令与输出摘要

### 6.1 命令（与 before 完全一致，只换输出文件）

```powershell
# before
node audit/md-remediation-2026-12-05/scan-md.mjs audit/md-remediation-2026-12-05/scopes/misc-memory.txt --json $env:TEMP\md-before-misc-memory.json
# after
node audit/md-remediation-2026-12-05/scan-md.mjs audit/md-remediation-2026-12-05/scopes/misc-memory.txt --json $env:TEMP\md-after-misc-memory.json
```

### 6.2 原始输出

```
before: files=156 broken=4 fileUrls=62 absPaths=64 markers=162
after : files=156 broken=4 fileUrls=62 absPaths=64 markers=162
```

两条输出逐字段相减 = 0；两份 JSON 的 `details` 数组逐项相同（80 个有命中的文件，字段值一致）。

### 6.3 「0 改动」的独立证据

- scope 156 份文件里，**最近 15 分钟内 mtime 变化 = 0**（脚本统计），即本次会话没有写过任何 scope 内文件。
- `git status --porcelain -- '*.md'` 中没有任何本 scope 路径（`.trae/.workbuddy/.workbuddy-ai/.zwork/.zcode/.dumate/.marguerite` 全被 gitignore/exclude）；列表里的 `M` 项全部是其它 scope 的并发改动（`docs/`、`AGENTS.md`、`README*`）。
- 本次唯一写入是**本报告** `audit/md-remediation-2026-12-05/reports/md-misc.md`（BRIEF 指定交付物，不属修复对象）。

### 6.4 判定对照 BRIEF 目标

| BRIEF 目标 | 本 scope 实测 | 是否达标 |
|---|---|---|
| 当前文档 broken = 0 | current 仅 1 份，before 即 0 | 达标 |
| 历史文档 broken 仅剩「已列清单的豁免」 | 4 条，全部列于 §4.3 并给理由 | 达标 |
| 当前文档 fileUrls = 0 | 0 | 达标 |
| 当前文档 absPaths（仓库根）改相对 | current absPaths = 0 | 无适用项 |
| markers 只统计 | 162，已按目录统计 | 达标 |
