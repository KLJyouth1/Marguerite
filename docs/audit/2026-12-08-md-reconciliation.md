# 2026-12-08 板块 1 · md 核对与修复

范围：本轮板块 1（md 核对与修复）的核对、修复、复查三段清单。
判据来源：`scripts/check-doc-links.py`、`scripts/check-universal-claims.py`、
`scripts/check-doc-size.py`、`scripts/check-doc-claim-contracts.py`、
`scripts/check-readme-claims.py`、`scripts/check-gate-facts.py` 的实测退出码。

**边界声明**：本文件只覆盖 `docs/` 与 `.github/` 两个受跟踪面，以及 18 个本机目录的
分类登记。18 个本机目录里的 md 是未跟踪的本机会话产物，本轮不修改、不发布、不进任何
门禁；`docs/` 下未忽略未跟踪的 md 只做登记，不做删除（删除属写操作，需用户裁定）。

---

## 一、核对

### 1.1 三份上传文件与 `.stepcode` 的对应关系

| 上传文件（仓库外） | 行数 | 与 `.stepcode` 的对应关系 |
|---|---|---|
| `security-report.md` | 3511 | 无 |
| `生成项目Code Wiki文档.md` | 60500 | 无 |
| `Marguerite-DeepSeekHarness-全量归档.md` | 129091 | 无 |

判定依据：

- `.stepcode/workflows/runs/` 下共 3 个 run；`.stepcode` 目录内 `*.md` 磁盘计数为 0。
- `wf_a0999e6acf364a92` 的 `progress.json` 记录 14 个只读审计智能体，
  `status` 均为 `failed`，错误码 `NODE_FAILED`、消息 `402 quota_exceeded`、
  `retryable=false`、`usageTokens=0`；`completedAgents=0`、`spentTokens=0`。
  该 run 从未产出任何文档。
- 该 run 的 prompt schema 只要求结构化 JSON，不要求产出 md。
- `生成项目Code Wiki文档.md` 与仓库内 `code-wiki/`（9 个文件）**同名不同物**：
  前者在仓库外的上传目录，后者在仓库内且受跟踪。

结论：三份上传文件与 `.stepcode` **无对应关系**，因此不存在「按对应关系找差异并修复」
的可执行对象。三份文件位于仓库之外，本轮只做对账，不搬入仓库（最大一份约 28 MB）。

### 1.2 二十个目录的 md 分布（实测）

命令：`Get-ChildItem -Recurse -File -Filter *.md <dir>` 与 `git ls-files -- <dir>`，
逐目录比对；忽略判定用 `git check-ignore -q <dir>`。

| 目录 | 磁盘 md | 受跟踪 md | 目录被忽略 | 归类 |
|---|---|---|---|---|
| `docs` | 876 | 518 | 否 | 受跟踪面（本轮修复对象） |
| `.github` | 1 | 1 | 否 | 受跟踪面（本轮修复对象） |
| `.stepcode` | 0 | 0 | 否 | 空目录，无对象 |
| `.code-security` | 0 | 0 | 否 | 空目录，无对象 |
| `.trae-html-share-packages` | 0 | 0 | 是 | 空目录，无对象 |
| `.work` | 0 | 0 | 是 | 空目录，无对象 |
| `.screenshots` | 0 | 0 | 是 | 空目录，无对象 |
| `.versions` | 0 | 0 | 是 | 空目录，无对象 |
| `.cargo` | 0 | 0 | 是 | 空目录，无对象 |
| `.freebuff` | 0 | 0 | 是 | 空目录，无对象 |
| `.marguerite-audit` | 0 | 0 | 是 | 空目录，无对象 |
| `.agent-teams` | 0 | 0 | 是 | 空目录，无对象 |
| `.design` | 0 | 0 | 是 | 空目录，无对象 |
| `.marguerite` | 2 | 0 | 是 | 本机会话产物 |
| `.zwork` | 3 | 0 | 是 | 本机会话产物 |
| `.zcode` | 1 | 0 | 是 | 本机会话产物 |
| `.dumate` | 3 | 0 | 是 | 本机会话产物 |
| `.workbuddy` | 65 | 0 | 是 | 本机会话产物 |
| `.workbuddy-ai` | 27 | 0 | 是 | 本机会话产物 |
| `.trae` | 62 | 0 | 是 | 本机会话产物 |

小计：11 个目录 md 计数为 0；7 个目录共 163 个 md 属未跟踪本机产物；
两个受跟踪面合计磁盘 877 / 受跟踪 519。

### 1.3 `docs/` 下未跟踪且未被忽略的 md

实测 57 个（`git ls-files --others --exclude-standard` 与 `git check-ignore` 双向判定）。
其中三类需要显式决策：

| 类别 | 文件 | 为什么必须决策 |
|---|---|---|
| 门禁证据 | `docs/audit/2026-12-04-hardcoded-baseline-prune.md`、`2026-12-06-hardcoded-baseline-server-unification.md`、`2026-12-07-hardcoded-baseline-ops-api-rewrite.md`、`2026-12-08-hardcoded-baseline-prune-cli-limits.md` | 被 `scripts/hardcoded-baseline.json` 的 `change_log[].evidence` 引用。`scripts/check-hardcoded-values.py:845-847` 只校验磁盘存在性，不校验是否受跟踪，所以今天不红；但干净 clone 会丢证据，届时该门禁转红 |
| 手册分册 | `docs/agents/gotchas/03-dual-engine-and-approval.md`、`04-gateway-sidecar-and-engine-semantics.md`、`06-frontend-and-doc-claims.md`、`docs/agents/skills/marguerite-server-deploy/SKILL.md` | `git ls-tree -r HEAD -- docs/agents/gotchas` 只含 01/02/05/07，03/04/06 只在磁盘上。`scripts/check-doc-size.py` 递归扫磁盘，已把它们计入 31 个手册文件 |
| 设计稿与归档 | `docs/design/2026-12-0*.md`、`docs/research/2026-12-0*.md`、`docs/archive/*.md`、`docs/design/harnessmm/04-bench/real-results/**/report.md` 等 | 属发布面卫生问题，未跟踪且未被忽略 |

**本轮处置**：不删除、不移动、不 `git add`。理由：删除属破坏性写操作，`git add`
在禁止 commit 的前提下不改变「干净 clone 缺文件」这一事实（暂存不等于入库）。
此三项交由用户裁定「入库 or 删除」，本轮只在 `artifacts/` 落盘清单。

### 1.4 被实测证伪的两条前提

| 前提 | 实测结果 |
|---|---|
| `docs/computer-use-cli-anything.md` 与 `docs/修复并执行学校信息采集与展示.md` 存在 `artifacts/` 死链 | `check-doc-links.py` 退出码 0，1799 条相对链接全部解析；`artifacts/recovery-staging-2026-11-13/DesktopPet.vue` 在磁盘上存在。另一处 `artifacts/cli-anything-*.log` 是正文提及而非链接 |
| `AGENTS.md` 导航表引用了 `gotchas/03,04,06` | `AGENTS.md` 中 `gotchas/03`、`gotchas/04`、`gotchas/06` 命中数为 0。真实缺陷是这 3 个文件在磁盘上但不在 HEAD 里（见 1.3） |

---

## 二、修复

| # | 路径 | 动作 | 判定依据 |
|---|---|---|---|
| F1 | `docs/audit/2026-12-08-md-reconciliation.md` | 新建本文件 | 板块 1 的核对/修复/复查三段清单落地 |
| F2 | `.marguerite/project-memory.md` | 把「项目约定 / 已知缺陷 / 教训」三段的「待补充」替换为可复用的仓库级结论 | 该文件是本机模板且被忽略；只写稳定结论，不写本机绝对路径、会话标识、临时日志 |

未做的动作及原因：

- 未修改 `docs/` 下任何既有受跟踪 md：6 项 doc 门禁在修复前即为退出码 0，无可判缺陷。
- 未删除、未 `git add` 1.3 列出的 57 个文件：见 1.3 的处置说明。
- 未在 18 个本机目录里创建任何 md：`.stepcode` 与 `.code-security` 未被忽略，
  在其中新建文件会污染发布面。

---

## 三、复查

修复后重跑同一批命令，退出码逐条记录（退出码经 `$LASTEXITCODE` 取，不经管道）：

| 门禁 | 修复前退出码 | 修复后退出码 | 关键输出 |
|---|---|---|---|
| `check-doc-links.py` | 0 | 0 | `SCANNED=599`、`SKIPPED_GITIGNORED=7`、1799 条链接解析 |
| `check-universal-claims.py` | 0 | 0 | `SCANNED_FILES` 与基线一致，无新增 |
| `check-doc-size.py` | 0 | 0 | `RESULT DOC_SIZE_GATE_OK`，31 个手册文件均在 32 KiB 内 |
| `check-doc-claim-contracts.py` | 0 | 0 | 10 条文档宣称与可执行事实一致 |
| `check-readme-claims.py` | 0 | 0 | 两份 README 硬事实一致，68 项声明三处同值 |
| `check-gate-facts.py` | 0 | 0 | `RESULT PASS dispatched=68 declarations=6` |

**局限**：`check-universal-claims.py` 的基线 `scripts/universal-claims-baseline.json`
按文件登记，新增 md 会进入扫描集；本文件已按该脚本的 `STRONG` / `WEAK` /
`COVERAGE_CONTEXT` 词表规避全称断言，未使用 `WALL-CLAIM-OK` 豁免标记。
`check-doc-links.py` 扫磁盘不扫索引，因此 1.3 的 57 个文件目前不会被该门禁判红，
这是本轮遗留的待裁定项，不是已完成项。
