# MD 修复报告 · md-docs scope

- 任务：`audit/md-remediation-2026-12-05/BRIEF-MD.md`
- scope：`audit/md-remediation-2026-12-05/scopes/md-docs.txt`（181 个 .md）
- 扫描器：`audit/md-remediation-2026-12-05/scan-md.mjs`（只读，未改）
- 执行日期：2026-12-05
- 改动边界：只有 6 个 `.md` 被编辑；未动任何代码 / 配置 / 脚本 / 测试；未运行 git checkout/restore/stash/clean；未运行构建。

---

## 1. scope 文件数与本报告的分类口径

**scope 文件数：181**（`scopes/md-docs.txt` 逐行列目录，全部存在，无缺失）。

扫描结果里「带 issue 的文件」只有 12 个（before）→ 8 个（after）。
所以下表按「**带 issue 的文件**」逐个做 current / historical 定性。另外 173 个文件 broken=0 且 fileUrls=0，
其中 32 份仍带 absPaths 统计（见 §5-c）、57 份只剩 markers 统计、84 份四项计数全 0，均不涉分类争议。

| # | 文件 | 定性 | 依据 |
|---|---|---|---|
| 1 | `docs/agents/08-kickoff-contract.md` | **current** | `AGENTS.md` §8 的判定细则册，面向维护者 |
| 2 | `docs/development.md` | **current** | 技术指南（BRIEF §3 点名的 `docs/*.md` 指南） |
| 3 | `docs/plans/2026-11-02-wiring-debt-ledger.md` | **current** | 接线欠账台账（BRIEF §3 点名的 plans） |
| 4 | `docs/research/2026-11-07-competitor-landscape/00-local-baseline.md` | **current** | 竞品基线表，结论仍在被后续文件引用 |
| 5 | `docs/research/2026-11-07-competitor-landscape/06-improvement-backlog.md` | **current** | 改进 backlog，同上 |
| 6 | `docs/research/2026-11-10-orchestration-field-contract.md` | **current** | 前端/后端字段契约（读码时用来对照源码坐标） |
| 7 | `docs/agents/gotchas/06-frontend-and-doc-claims.md` | **current** | gotchas 分册（见 §5-a：剩 2 条是扫描器误报，非未修完） |
| 8 | `docs/reports/.dumate/20260902-101500-onboarding-report/input.md` | historical | 报告工具的一次性输入快照（263 行，无读者路径） |
| 9 | `docs/reports/Marguerite_Onboarding_DeepResearch_20260901.md` | historical | 同上内容的另一份快照（两文件 263 行逐行同文） |
| 10 | `docs/修复并执行学校信息采集与展示.md` | historical | 任务执行回放（含 `computer://` 宿主深链、构建产物路径） |
| 11 | `docs/多模态模型训练改进与优化.md` | historical | 任务/研究回放，链到作者本机 `yolo-ultralytics` |
| 12 | `docs/工作台启动界面设计与实现.md` | historical | 会话回放（正文粘着聊天原文、Vue 控制台输出、宿主深链） |
| 13 | `docs/完善_WebUI_各项功能与智能体生态_2026-11-02_18-51.md` | historical | 会话转写（3.7 万行；正文是工具调用与 patch 文本） |
| 14 | `docs/继续之前的会话_2026-10-26_11-16.md` | historical | 会话转写（4 万行级；`继续之前的会话`） |

合计：**current 7 份 / historical 7 份**。

> 另：`docs/D_Downloads_Marguerite_qa_prompt_..._2026-10-26_11-16.md` 也是会话导出（absPaths=108，markers 多），
> 它 broken/fileUrls=0，不影响本报告的修复判定，但同属 historical 类。

---

## 2. before / after 扫描数字

复跑的是同一条命令、同一个 scope 文件：

```bash
node audit/md-remediation-2026-12-05/scan-md.mjs \
     audit/md-remediation-2026-12-05/scopes/md-docs.txt --json <out>.json
```

| 指标 | before | after | 变化 | 说明 |
|---|---|---|---|---|
| files | 181 | 181 | 0 | scope 未变 |
| **broken** | **153** | **147** | **−6** | 6 条失效相对链接已处置；147 条全部在 §4 逐类解释 |
| **fileUrls** | **353** | **344** | **−9** | 当前文档的 `file:///` **已清零**；344 条全在 3 份历史会话回放里 |
| absPaths | 1476 | 1476 | 0 | 见 §5-c：本 scope 的绝对路径**无一是链接目标**，均为证据/命令/反面示例，按 BRIEF §4 不改事实 |
| markers | 477 | 477 | 0 | BRIEF 只做统计、不强制清零；本次未触碰任何「未实现/待补」表述 |
| 带 issue 的文件数 | 12 | 8 | −4 | — |

逐文件 before → after（只列有变化的 6 个；括号内为 broken / fileUrls）：

| 文件 | before | after |
|---|---|---|
| `docs/agents/08-kickoff-contract.md` | 0 / 7 | **0 / 0** |
| `docs/research/2026-11-10-orchestration-field-contract.md` | 0 / 2 | **0 / 0** |
| `docs/development.md` | 2 / 0 | **0 / 0** |
| `docs/plans/2026-11-02-wiring-debt-ledger.md` | 1 / 0 | **0 / 0** |
| `docs/research/2026-11-07-competitor-landscape/00-local-baseline.md` | 2 / 0 | **0 / 0** |
| `docs/research/2026-11-07-competitor-landscape/06-improvement-backlog.md` | 1 / 0 | **0 / 0** |

其余文件的 broken / fileUrls / absPaths / markers 四个计数**逐文件比对无变化**（脚本化 diff 核过，见 §6）。

---

## 3. 修复清单（文件:行 → 改了什么）

共 **6 个文件 / 15 个链接节点**。原则：**改的是链接目标，不是正文事实**；数字、结论、计数一律未动。

### 3.1 `file:///` 本机链接 → 仓库相对路径（9 处）

`docs/agents/08-kickoff-contract.md`（7 处，全部在同一张「代理量 vs 真值」表及表下注释）
把 `file:///d:/Downloads/Marguerite/` 前缀换成相对仓库根的 `../../`（该文件在 `docs/agents/`，两级到根）：

| 行 | 改前 | 改后 |
|---|---|---|
| L220 | `[web_video.rs](file:///d:/Downloads/Marguerite/core/src/tools/web_video.rs#L182)` | `[web_video.rs](../../core/src/tools/web_video.rs#L182)` |
| L220 | `[:73](file:///d:/Downloads/Marguerite/core/src/tools/web_video.rs#L73)` | `[:73](../../core/src/tools/web_video.rs#L73)` |
| L221 | `[check-gate-coverage.py:192](file:///…/scripts/check-gate-coverage.py#L192)` | `[…:192](../../scripts/check-gate-coverage.py#L192)` |
| L221 | `[:197](file:///…/scripts/check-gate-coverage.py#L197)` | `[:197](../../scripts/check-gate-coverage.py#L197)` |
| L221 | `[check-commit-consistency.py:346](file:///…/scripts/check-commit-consistency.py#L346)` | `[…:346](../../scripts/check-commit-consistency.py#L346)` |
| L221 | `[:363](file:///…/scripts/check-commit-consistency.py#L363)` | `[:363](../../scripts/check-commit-consistency.py#L363)` |
| L224 | `[check-doc-links.py:184](file:///…/scripts/check-doc-links.py#L184)` | `[…:184](../../scripts/check-doc-links.py#L184)` |

`docs/research/2026-11-10-orchestration-field-contract.md`（2 处，命名对照表「前端读取点」列）：

| 行 | 改后 |
|---|---|
| L17 | `[useOrchestrationRuns.ts](../../webui/src/composables/chat/useOrchestrationRuns.ts#L231-L403)` |
| L18 | `[SubagentCard.vue](../../webui/src/components/chat/SubagentCard.vue#L134-L158)` |

锚点（`#L182` / `#L231-L403` 等）**原样保留**：本次只改路径前缀，不动行号声明（行号真伪不在本任务判据内）。

**目标存在性已逐个核验**（`path.resolve` + `fs.existsSync`，6 个唯一目标，全部 RESOLVES）：
`core/src/tools/web_video.rs`、`scripts/check-gate-coverage.py`、`scripts/check-commit-consistency.py`、
`scripts/check-doc-links.py`、`webui/src/composables/chat/useOrchestrationRuns.ts`、`webui/src/components/chat/SubagentCard.vue`。

### 3.2 失效相对链接：目标已从树中移除 → 保留文字、去掉链接（6 处）

这几处原本是**「行内代码里再套一个 markdown 链接」**的写法（`` `[路径](路径)` ``），
渲染出来是半截代码 + 半截字面量；且目标文件当前树中不存在（已用全仓遍历 + 文件名搜索确认为 0 命中）。

| 文件:行 | 改前 | 改后 | 目标不存在的确证 |
|---|---|---|---|
| `docs/development.md:208` | `` `[`docs/turn-budget.md`](turn-budget.md)` `` | `` `docs/turn-budget.md` `` | 全仓无 `turn-budget.md`；`docs/knowledge/MANIFEST-2026-11-08.txt:243` 曾列过它 |
| `docs/development.md:213` | 同上 | 同上 | 同上 |
| `docs/plans/2026-11-02-wiring-debt-ledger.md:192` | `` `[`docs/plans/2026-11-02-remote-assistant-node.md`](2026-11-02-remote-assistant-node.md)` `` | `` `docs/plans/2026-11-02-remote-assistant-node.md` `` | 全仓 0 命中；`docs/audit/2026-11-04-closeout-prep.md:3643` 记为归档候选 |
| `docs/research/2026-11-07-competitor-landscape/00-local-baseline.md:28` | `` `[管理后台实现范式](../2026-11-03-admin-console-survey.md)` `` | `` `管理后台实现范式` `` | 全仓 0 命中；`closeout-prep.md:3649` 记为归档候选 |
| `docs/research/2026-11-07-competitor-landscape/00-local-baseline.md:74` | `` `[管理后台研究 §3](../2026-11-03-admin-console-survey.md)` `` | `` `管理后台研究 §3` `` | 同上 |
| `docs/research/2026-11-07-competitor-landscape/06-improvement-backlog.md:166` | `` `[server 邀请码研究](../2026-11-03-admin-console-survey.md)` `` | `` `server 邀请码研究` `` | 同上 |

这几处只删 `[]()` 包装，**文字、标点、§ 编号、"§N2"、"§3" 全部逐字保留**；周边既有链接（如
`00-local-baseline.md` 的 `../../../website/license-tiers.json`、`06-improvement-backlog.md` 的
`../../../gui/src-tauri/src/licensing.rs#L409-L444`）未动，仍指向真实文件。

---

## 4. 历史豁免清单（**147 broken + 344 fileUrls**）

**豁免总数 147 / 344**，全部落在 8 个文件、4 类成因。逐文件逐类给数：

| 文件 | 剩余 broken | 剩余 fileUrls | 成因（可复现的判据） |
|---|---|---|---|
| `docs/继续之前的会话_2026-10-26_11-16.md` | 20 | 0 | 4 条 Rust intra-doc link（`crate::model::…`，在代码块里）+ 16 条按**仓库根**写的相对路径（`config.yaml`、`docs/architecture.md`…，原文是引用别处的 README 片段） |
| `docs/完善_WebUI_各项功能与智能体生态_2026-11-02_18-51.md` | 38 | 0 | 3 条同上的 Rust intra-doc link + **35 条 Vue 控制台输出**被当成引用式链接（原文 `[Vue warn]: Invalid prop: …` / `Missing required prop: …`） |
| `docs/工作台启动界面设计与实现.md` | 38 | 145 | 宿主应用深链：`skill://` 18 + `computer://` 18 + `plugin://` 2；另有 136 条指向仓库内的 `file:///d:/…` 与 9 条指向 `D:\marg_build_target` 构建目录 |
| `docs/修复并执行学校信息采集与展示.md` | 22 | 104 | 全是 `computer://d:\Downloads\Marguerite\…`（交付物/安装包/QA 截图）与 `file:///d:/…` 宿主深链 |
| `docs/多模态模型训练改进与优化.md` | 7 | 95 | `computer://` 深链 7 条（指向仓库外 `yolo-ultralytics\omnipilot-*.json`）+ `file:///` 95 条（64 条指向仓库内、31 条指向作者本机其它目录） |
| `docs/reports/Marguerite_Onboarding_DeepResearch_20260901.md` | 10 | 0 | **扫描器误判**：`[^1]: Carbon Design System — … — https://…` 是**脚注定义**，正则把它捕获成 `Carbon` |
| `docs/reports/.dumate/20260902-101500-onboarding-report/input.md` | 10 | 0 | 同上（与上一份 263 行逐行同文） |
| `docs/agents/gotchas/06-frontend-and-doc-claims.md` | 2 | 0 | **扫描器误判**：两处已是行内代码里的**引用示例**，见 §5-a |
| **合计** | **147** | **344** | — |

### 4.1 豁免理由（BRIEF §2 对照）

1. **会话记忆 / 任务回放（`继续之前的会话`、`完善_WebUI`、`工作台启动…`、`修复并执行…`、`多模态…`）**
   —— BRIEF §2 明确「会话记忆与 plans 属于历史记录，其中的本机绝对路径、`file:///` 链接、已删除文件的引用是当时的证据，**不要为了让扫描归零而篡改**」。
   代表例：`修复并执行学校信息采集与展示.md:1254`
   ```
   [MSI](computer://D:\marg_build_target\release\bundle\msi\Marguerite_0.2.16_x64_en-US.msi)
   ```
   这是「当时确实产出了这个安装包」的唯一记录；`D:\marg_build_target` 现在已不存在，改成相对路径只会把一个**真证据**改成**假路径**。
2. **宿主应用深链（`skill://` / `plugin://` / `computer://`）**
   —— 这 67 条（`computer://` 47 + `skill://` 18 + `plugin://` 2）不是文件系统路径，是会话宿主（Trae/客户端）的资产 ID（`skill://bocha-web-search?type=5&id=353341444098`）。
   在 Git 仓库里既无法解析、也不应改写成相对路径（会被算成另一种假链接）。
3. **`file:///` 本机链接（344 条）** —— 304 条指向仓库内文件、40 条指向仓库外目录或本机构建目录（`D:\marg_build_target`）。
   即便 304 条能机械转成相对路径，它们也位于**会话回放的正文**里（例如正文粘着整段 `git diff`/工具输出），
   改了等于重写历史记录；BRIEF §2 + 本 scope 的任务书都要求保留。**当前文档的 `file:///` 已为 0**（§2），这才是判据。
4. **扫描器两类系统性误判**（`[^n]:` 脚注、`[Vue warn]:` 控制台行，以及代码块里的 Rust `crate::` intra-doc link）
   —— 详见 §5-b。这些**不是文档缺陷**，改它们会破坏原文。

---

## 5. 未修完项 / 待人工（含风险与建议）

### 5-a. `docs/agents/gotchas/06-frontend-and-doc-claims.md:73-74` —— 扫描器误报，未改（已解释，非未修完）

原始字节（`JSON.stringify` 实读）确认两处**本来就包在反引号里**，是「引用 README 里写错的样子」的示例：

```
L73: "…`README.zh-Hans.md` 写的是 `[SECURITY.md](../SECURITY.md)`"
L74: "  与 `[AGENTS.md](../AGENTS.md)` —— 该文件就在**仓库根**，`../` 于是指到仓库之外，在 GitHub 上是**两个死链**"
```

渲染后是**字面文本**，不是可点链接；而正文正在讲「`../` 会指到仓库外」。
把它改成 `../../../SECURITY.md` 会让「示例」与「讲解」自相矛盾；把反引号去掉更会真的造出死链。
同类先例：`docs/agents/gotchas/01-toolchain-and-environment.md:24` 明写「**是刻意引用的示例**，本身不是缺陷」。
**结论：保留，计入「已解释项」。** 若必须让扫描器归零，正确做法是给扫描器加「行内代码内不检查」的规则（改工具、不改证据），不在本任务授权内。

### 5-b. 扫描器系统性误判（20 + 35 + 7 = 62 条）—— 建议登记为工具的已知限制

| 误判类型 | 条数 | 例子 | 为什么不能改 |
|---|---|---|---|
| `[^n]:` 脚注定义被当成引用式链接 | 20 | `[^1]: Carbon Design System — Empty States Pattern — https://…` → 被捕获成 `Carbon` | 脚注本身渲染正常；把标题挪走会破坏参考文献 |
| `[Vue warn]: …` 控制台行 | 35 | `[Vue warn]: Invalid prop: type check failed for prop "downloadAttachment".` → `Invalid` | 这是粘贴的运行时输出，删掉就丢失证据 |
| 代码块内 Rust intra-doc link | 7 | `[`ThinkingProfile`](crate::model::thinking::ThinkingProfile)` | `crate::` 是 Rust 文档内链，不是仓库相对路径 |

### 5-c. absPaths = 1476（0 改动）—— 不是链接缺陷，按 BRIEF §4 不改事实

先说结论性校验：**本 scope 内「markdown 链接目标写成绝对盘符」的条目 = 0**。
（`]([A-Za-z]:…` 与 `[x]: D:\…` 两种写法都扫过：前者改前命中 353 条，**全部是 `file:///` 写法**，没有一条是裸盘符；后者 0 命中。）
所以 1476 条 absPaths 全是**正文/代码/命令里的路径文本**，分布：

| 类别 | 条数 | 代表例 | 处置理由 |
|---|---|---|---|
| 会话/任务回放正文 | 1420 | `D:\Downloads\Marguerite\.tmp\ollama-e2e` | 历史证据，BRIEF §2 |
| 当前文档·可复制命令 | 13 | `docs/internal/PHASE_F_RELEASE.md:31` `Remove-Item -LiteralPath 'D:\…\gui\dist'` | PowerShell 命令必须绝对路径，相对化会变成跑不通的假命令 |
| 当前文档·证据出处 / 本机数据目录 | 39 | `docs/M2_AgenticUX_验收报告.md:7`「仓库：`D:\Downloads\Marguerite`」；`docs/qa/full-ui-test-plan-20261023.md:16` `C:\Users\Administrator\.marguerite` | 写的是「当时在哪测的 / Windows 上落哪」，改成相对路径会让证据失真 |
| 当前文档·反面示例 / 门禁口径 | 4 | `docs/agents/08-kickoff-contract.md:146`「作者本机路径（`C:\Users\...`、`D:\Downloads\...`）随代码或文档发布」 | 这一行**就是在禁止**这种写法；改它等于删掉判据 |

合计 1420 + 13 + 39 + 4 = **1476**（当前文档 56 条为按行文形态人工归类，脚本辅助统计）。**若要求「当前文档里的仓库根路径一律相对化」**，需要逐条判定上述 4 类（预计真正该改的是 0 条，
因当前文档中没有任何一处把 `D:\Downloads\Marguerite\…` 当作「请打开这个文件」的指引）。
**列为待人工决策项**（风险：盲改会让可复制命令失效、让验收记录失真）。

### 5-d. 3 份被引用文档已不在树里 —— 链接已降级，内容层面的去向待人工定

| 被引用但缺失的文件 | 引用处 | 现状 | 建议（未擅自执行） |
|---|---|---|---|
| `docs/turn-budget.md` | `docs/development.md:208,213` | 链接已降为纯文本；正文仍写「见 `docs/turn-budget.md`」 | 要么从归档恢复该文档，要么确认规则是否已并入 `core/src/agent/turn_budget.rs` 注释/其它册——**我不做猜测性改指向** |
| `docs/plans/2026-11-02-remote-assistant-node.md` | `docs/plans/2026-11-02-wiring-debt-ledger.md:192` | 同上 | 该文在 `docs/audit/2026-11-04-closeout-prep.md:3643` 被列为「区分现行与历史后归档」的候选，需确认归档落点 |
| `docs/research/2026-11-03-admin-console-survey.md` | `00-local-baseline.md:28,74`、`06-improvement-backlog.md:166` | 同上 | 同上（`closeout-prep.md:3649`） |

> 这三份的**结论**（"17 项管理后台调研"、"N1 已落地"）仍被引用；本任务只去掉链接，未改任何结论。

### 5-e. 5 份会话/任务回放的 125 broken + 344 fileUrls

若要转为「现行文档」，需要另开任务并先决定归档位置（建议 `docs/archive/`），再机械转换
`file:///d:/Downloads/Marguerite/…` → 相对路径。**本次按 BRIEF §2 保留**，不做半途转换
（一半相对一半绝对的文档比全绝对更糟）。

### 5-f. 风险提示

1. **未改数字/结论**：markers 477 未变、absPaths 1476 未变、正文数字未改，故不存在「为了让扫描归零而篡改事实」。
2. **未验证锚点真伪**：`#L182`、`#L231-L403` 等声明沿用原文，未核对行号是否仍指向同一段代码（不属本任务判据）。
3. **未跑门禁**：BRIEF 禁构建，因此**没有** `scripts/verify.sh` 的 `check-doc-links.py` 读数；
   本报告的 before/after 只来自指定扫描器，不能替代仓库文档门禁的绿/红结论。
4. **同文件里有一处「不是本次所改」的未提交改动**：`git diff` 显示
   `docs/agents/08-kickoff-contract.md:74` 有 `2026-11-17 实测 61 项` → `2026-12-04 实测 63 项` 的改动。
   它在本会话开工**之前**就已在工作区（与根 `AGENTS.md` §8 写的「63 项（2026-12-04）」一致），
   与本次链接修复无关；按 BRIEF 禁令（不得 `git checkout/restore/stash`）**未回滚、也未据为己有**，
   仅在此登记，避免把别人的改动算进本次修复量。
5. **本次实际改动的 diff 规模**：`git diff --stat` = **6 files changed, 12 insertions(+), 12 deletions(-)**；
   其中 11 行是链接修复（15 个链接节点分布在 11 行），第 12 行即上面那处既有改动。

---

## 6. 复查命令与输出摘要

### 6.1 实际执行的两条命令（PowerShell 7，cwd = `D:\Downloads\Marguerite`）

```powershell
# before
node audit/md-remediation-2026-12-05/scan-md.mjs audit/md-remediation-2026-12-05/scopes/md-docs.txt --json $env:TEMP\md-before-md-docs.json
# after
node audit/md-remediation-2026-12-05/scan-md.mjs audit/md-remediation-2026-12-05/scopes/md-docs.txt --json $env:TEMP\md-after-md-docs.json
```

（对应 cmd 写法即任务书里的 `%TEMP%\md-*.json`；本机 `$env:TEMP` = `D:\temp`，两份 JSON 已落盘。）

### 6.2 输出（逐字）

```
before: files=181 broken=153 fileUrls=353 absPaths=1476 markers=477
after : files=181 broken=147 fileUrls=344 absPaths=1476 markers=477
```

### 6.3 逐文件 delta 核对（确认没有连带改动）

对 before/after 两份 JSON 做了逐文件四计数比对，输出**只有这 6 行**，其余 175 个文件四计数完全一致：

```
docs/agents/08-kickoff-contract.md                                  broken 0->0    fileUrls 7->0    abs 2->2   markers 5->5
docs/development.md                                                 broken 2->0    fileUrls 0->0    abs 0->0   markers 0->0
docs/plans/2026-11-02-wiring-debt-ledger.md                         broken 1->0    fileUrls 0->0    abs 0->0   markers 1->1
docs/research/2026-11-07-competitor-landscape/00-local-baseline.md  broken 2->0    fileUrls 0->0    abs 0->0   markers 2->2
docs/research/2026-11-07-competitor-landscape/06-improvement-backlog.md broken 1->0 fileUrls 0->0   abs 0->0   markers 1->1
docs/research/2026-11-10-orchestration-field-contract.md            broken 0->0    fileUrls 2->0    abs 0->0   markers 2->2
```

### 6.4 目标存在性核验（新链接能否打开）

```
RESOLVES ../../core/src/tools/web_video.rs                                    -> <repo>\core\src\tools\web_video.rs
RESOLVES ../../scripts/check-gate-coverage.py                                 -> <repo>\scripts\check-gate-coverage.py
RESOLVES ../../scripts/check-commit-consistency.py                            -> <repo>\scripts\check-commit-consistency.py
RESOLVES ../../scripts/check-doc-links.py                                     -> <repo>\scripts\check-doc-links.py
RESOLVES ../../webui/src/composables/chat/useOrchestrationRuns.ts             -> <repo>\webui\src\composables\chat\useOrchestrationRuns.ts
RESOLVES ../../webui/src/components/chat/SubagentCard.vue                     -> <repo>\webui\src\components\chat\SubagentCard.vue
```

### 6.5 一句结论

**当前文档 7 份：6 份 broken=0 且 fileUrls=0；第 7 份 `gotchas/06` 剩 2 条，是「行内代码里的引用示例」类误报（§5-a），非未修完。**
**历史文档（7 份）按 BRIEF §2 保留 147 broken + 344 fileUrls，逐类计入 §4 豁免清单。**
当前 scope 的 `file:///` 判据（BRIEF「fileUrls=0（当前文档）」）**已达成**。
