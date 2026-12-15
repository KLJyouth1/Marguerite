# MD 修复报告 · md-history scope

- 任务：`audit/md-remediation-2026-12-05/BRIEF-MD.md`
- scope：`audit/md-remediation-2026-12-05/scopes/docs-historical.txt`（**507 个 .md**，Node 逐个 `fs.existsSync` = 507/507 存在，无缺行）
- 扫描器：`audit/md-remediation-2026-12-05/scan-md.mjs`（只读，未修改）
- 执行日期：2026-12-05
- 改动边界：**0 个 `.md` 被编辑**（507 份历史证据逐字节未变，见 §2 的内容摘要与 §6 的 git 复核）；未动任何代码 / 配置 / 脚本 / 测试；未运行 `git checkout/restore/stash/clean`；未运行构建。

---

## 1. scope 文件数与本报告的分类口径

### 1.1 文件数与目录构成

| 目录 | .md 数 | git 跟踪 | 未跟踪 | broken | fileUrls | absPaths | markers |
|---|---:|---:|---:|---:|---:|---:|---:|
| `docs/audit` | 93 | 92 | 1 | 38 | 355 | 67 | 135 |
| `docs/archive` | 69 | 61 | 8 | 0 | 0 | 55 | 67 |
| `docs/design/harnessmm` | 345 | 30 | 315 | 0 | 0 | 0 | 219 |
| **合计** | **507** | **183** | **324** | **38** | **355** | **122** | **421** |

- `docs/archive` 的 69 份里有 8 份是**中文文件名**（`全量复核报告-v4.0.md` 等），本报告 §4.5 单列。
- `docs/design/harnessmm` 的 345 份构成：根目录 5 份设计稿（`01-edg-schema` … `05-operations-config`）+ `03-edg-page/README.md` 1 份 + `04-bench/README.md` 1 份 + `04-bench/real-tasks/` 3 份 + `04-bench/real-results/` **335 份**（31 个 run 目录 × 12 种文件名）。
- **`docs/legacy` 有 0 个 .md**：该目录下 64 个文件全是归档前端源码（`gui-react-2026-10-21/`：46 `.tsx` / 9 `.ts` / 3 `.css` / 2 `.html` / 2 `.js` / 1 `.mjs` / 1 `.json`）。本 scope 里它**没有可检对象**，因此不出现在任何 issue 统计中（任务描述里的「docs/legacy 共 507 份」实际由上述三个目录占满）。

### 1.2 逐文件分类结论：**current 0 份 / historical 507 份**

分类不是照目录名猜的，四条独立证据：

1. **仓库自述**：`README.md:613-617`（中文版 `README.zh-Hans.md:530-532`）——「Internal working notes are quarantined under `docs/internal/` … alongside `docs/planning/`, `docs/reports/`, `docs/research/` and `docs/archive/`. **None of it is part of the user-facing contract; where it disagrees with the code, the code wins.**」
2. **门禁自述**：`scripts/check-doc-cli-drift.py:145-148` 把 `audit` 放进 skip 列表，注释写「`docs/audit/` holds dated audit records + machine-readable findings (e.g. 2026-11-02-deep-audit.md, audit-findings.json). **Point-in-time evidence**, not the CLI contract's home.」
3. **历史证据策略**：`scripts/check-drive-policy.py` 把自己跳过的东西打成「会话记录，历史证据不扫」，并在 self-test 里断言 `2026-11-01-old.md` 不进入扫描集（`scripts/check-drive-policy.py:182`）。
4. **文件自述**：507 份里 105 份文件名带日期、242 份正文头部带日期、61 份头部有「状态 / Status / 复核时间 / 生成时间」行；harnessmm 的设计稿统一写「设计草案；**未实施**」。

子类划分（附录 A/C 逐文件标注）：

| 子类 | 数量 | 性质 |
|---|---:|---|
| A1 `docs/audit` 日期化审计 / 台账 / 扫描记录 | 93 | 一次性取证记录（含 1 份 2026-12-04 未跟踪新记录） |
| A2 `docs/archive` 归档报告 / 规范 / 交接 / 蓝图 | 69 | 已被取代的规范与历史报告（含 8 份中文名） |
| A3 harnessmm 设计草案 + bench 协议与产物 | 345 | 未实施的草案（5+2 份）、评测协议（3 份 real-tasks）、**335 份 run 产物与 episode 夹具** |

### 1.3 抽样核对（19 份，覆盖三类 + 边界样本）

| # | 文件（截断） | 核对到的判据 |
|---:|---|---|
| 1 | `docs/audit/2026-11-04-task-ledger.md` | 「复核方式：只读源码…未暂存、提交、stash、clean 或 reset」+ 逐任务 A/B/C/D 判定表 |
| 2 | `docs/audit/2026-11-03-c-drive-space.md` | 头部「状态：已按实测收口。C 可用 1.377 → 31.818 GiB」+ 本机 `C:\Users\Administrator\*` 字节表 |
| 3 | `docs/audit/2026-11-03-patch-trace-and-design-authority.md` | 「只读审计／零构建／快照 08:12–08:22」，171 条 `file:///…#L` 代码坐标 |
| 4 | `docs/audit/2026-11-09-known-defects-backlog.md` | 头部 HTML 注释写「本文件只是待办台账：记录现象与证据，不声称已修复」 |
| 5 | `docs/audit/2026-11-06-measurement-gap-register.md` | 「本文是**登记**，不改写任何既有结论」+ 证据等级/关闭条件台账 |
| 6 | `docs/audit/2026-12-04-hardcoded-baseline-prune.md` | 最新一份（未跟踪），「硬编码基线修剪（2026-12-04）」+ 逐条释放记录 |
| 7 | `docs/archive/全量复核报告-v4.0.md` | 「复核时间：2026-09-03 14:45」+ 旧基线数字（core 2426 / webui 3175） |
| 8 | `docs/archive/architecture.md` | 旧版目录树（`desktop/` 时代结构），与当前 `docs/architecture.md` 并存 |
| 9 | `docs/archive/GITHUB_UPLOAD_TASK_HANDOFF.md` | 跨会话交接单，正文是「把 C/D/E 盘代码上传 GitHub 后删除本地」的一次性指令 |
| 10 | `docs/archive/质量审计报告-v3.0.md` | 「生成时间：2026-09-03／基线：core 2425 passed」旧审计快照 |
| 11 | `docs/design/harnessmm/01-edg-schema.md` | 「状态：**设计草案；未实施、未迁移、未做性能或命中率实测**」 |
| 12 | `docs/design/harnessmm/05-operations-config.md` | 「设计草案与目标配置；未接入后台、未启用计费、未启用公共 EDG 库」 |
| 13 | `docs/design/harnessmm/04-bench/README.md` | 「离线协议、桩数据…`demo:true`，**不是 Marguerite 实测**」 |
| 14 | `docs/design/harnessmm/04-bench/real-tasks/baseline-report.md` | 「model-free-20261107-v12／生成时间 2026-11-07T10:59:36Z，只汇总本 run 的 episode」 |
| 15 | `docs/design/harnessmm/04-bench/real-tasks/adapter-validation-report.md` | 「adapter-fake-20261107T113226Z／provider=loopback_fake，`metrics_eligible_for_baseline=false`」 |
| 16 | `docs/design/harnessmm/04-bench/real-tasks/model-preflight-checklist.md` | 「预检批次 preflight-20261107T111023Z；只访问 127.0.0.1 fake provider」 |
| 17 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/report.md` | 「生成时间 2026-12-04T05:00:55Z；本报告只汇总 `real-results/real-deepseek-v2/`」 |
| 18 | `…/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/SOUL.md` | pyengine 工作区脚手架夹具（`# SOUL.md / Use this file for the agent's durable voice…`） |
| 19 | `docs/design/harnessmm/03-edg-page/README.md` | 「本目录只提供设计区原型，**尚未修改或接入 `webui/`**；全部 mock」 |

抽样结论：**19/19 都是历史证据或夹具数据，没有一份承担「当前契约」职责**。

### 1.4 一个必须说清的口径：被引用的历史证据 ≠ 当前文档

`docs/audit` 有 1211 行来自 scope 之外的引用（`README`、`CHANGELOG.md`、`docs/agents/08-kickoff-contract.md`、`docs/decisions/OPEN-DECISIONS.md`、`core/src/**` 注释、`scripts/hardcoded-baseline.json` 的 `evidence` 字段等）。这些引用的形态是「**证据见 `docs/audit/…`**」，不是「当前规则在 `docs/audit/…`」。所以它们仍然是 historical，但**路径不可动**（见 §5 R1）。

---

## 2. before / after 扫描数字

复跑的是同一条命令、同一个 scope 文件：

```bash
node audit/md-remediation-2026-12-05/scan-md.mjs audit/md-remediation-2026-12-05/scopes/docs-historical.txt \
     --json %TEMP%\md-before-docs-historical.json      # 首次（before）
# …… 本 scope 无任何 .md 编辑 ……
node audit/md-remediation-2026-12-05/scan-md.mjs audit/md-remediation-2026-12-05/scopes/docs-historical.txt \
     --json %TEMP%\md-after-docs-historical.json       # 复查（after）
```

| 指标 | before | after | 差 |
|---|---:|---:|---:|
| files | 507 | 507 | 0 |
| broken | 38 | 38 | 0 |
| fileUrls | 355 | 355 | 0 |
| absPaths | 122 | 122 | 0 |
| markers | 421 | 421 | 0 |

- 两次 JSON **逐字节相同**（sha256 均为 `3338e6705d003d50f07761a212e3979912897e81be9dcce9c719a4b42f7089cf`）。
- 507 份文件内容的联合摘要两次相同：`sha256=191cde997c81933d817fdc297371897217024ef0a27f2f6c8cdf78964ef0b97b`。算法可原样复算：按路径排序，依次把「路径 + 分隔符 + 文件字节 + 分隔符」喂给同一个 sha256，**分隔符是字面两字符 `\0`（反斜杠 + 0），不是 NUL 字节**；若改喂真正的 NUL 字节，同一批文件会得到 `17727ac2b3915b476b5397662283afe6e4e0c49d9777d3a67cf16fe95f2d7747`（仅为分隔符差异，非内容差异）。
- 0 改动的 scope 里，before/after 相同是**预期而非成绩**；本报告的验收口径是「历史文档 broken 只剩已列表豁免」而不是「归零」（BRIEF 工具段原话）。

---

## 3. 修复清单

**0 条 / 0 文件 / 0 行。**

原因（三条，逐条可核）：

1. BRIEF §3 的四类实际修复动作（失效相对链接、`file:///` 本机链接、仓库根绝对路径、路径拼写）**全部只针对 current 文档**；本 scope 经 §1.2 四条证据判定为 current 0 份。
2. 本 scope 唯一被授权的内容改动是「明显且不影响证据的 Markdown 语法错误（如未闭合代码块）」。对 507 份做了围栏状态机检测（识别行首的三反引号与三波浪号两种围栏，按围栏字符与长度递增规则开合，统计 EOF 时仍处于行内块中的文件数）：**0 份**；再用「行首围栏总数是否为偶数」交叉验证，**0 份**奇数。→ 该类别**没有**可修项，因此没有「逐条列出的语法修复」。
3. 我**没有**做任何「顺手」改写：把 326 条 `file:///d:/Downloads/Marguerite/…#L` 改成仓库相对链接、把 60 条 `D:\Downloads\Marguerite` 改成相对路径、把 38 条 broken 的文字「去链接化」——第三类尤其不能碰：它们**都在行内代码里**（反引号包住的 `[标题](路径)` 与一处 `def f[T](...)` 代码示例），既不是真链接，改它等于拆代码/重写引用样式（详见 §4.1）。这三类都会改写历史证据（BRIEF §2「不要为了让扫描归零而篡改」），逐条理由见 §4。

> 仓库内除本报告外没有写入任何文件。分析脚本共 11 个，全部落在 `%TEMP%`（仓库外）下的 `md-hist-*.mjs`，只读扫描与生成附录用；它们不修改任何 .md，也不参与仓库构建。

---

## 4. 历史豁免清单

**豁免总数：515 项**（broken 38 + fileUrls 355 + absPaths 122）；另有 markers 421 项**只统计**、不计入豁免（BRIEF 工具段：「markers 只做统计，不强制清零」）。

### 4.1 broken 38 条（5 个文件）——**38/38 是扫描器误报：全部落在行内代码里**

**先给结论：这 38 条今天没有一条是「读者点不开的链接」。** 按 CommonMark 行内代码区间逐行解析后（反引号开合配对，不是简单数奇偶），**38/38 都落在反引号代码段内**，渲染出来是代码样式文本而非超链接。扫描器 `scan-md.mjs` 的 inline-link 正则不跳过 code span，于是把作者写成 `` `[蓝图 L1-L12](../strategy/…)` `` 这类「代码里的路径文本」判成了 broken。作为对照：355 条 `file:///` 里**0 条**落在 code span 内（都是真链接）。

按路径**本意**分（这决定「若将来有人把它解成真链接会不会死」）：

| 归因 | 条数 | 说明 |
|---|---:|---|
| 指向 `docs/` 下当前已不存在的文件 | 29 | 分树：`research` 14、`design` 5、`strategy` 3、`creative` 3、`persona` 1、`plans` 1、`planning` 1、`docs/` 根（`external-tools.md`）1 |
| 指向未随仓库发布的脚本 / 机器可读产物 | 8 | `../../scripts/{validate_plugin_manifest,test_case_pack}.py` 与 `../../examples/plugins/stub-hello/plugin.json` 3 条；本机 `analyze_token_traces.py` 1 条；`audit-findings.json` 2 条；`2026-11-02-chat-export-gap-list.json` 2 条 |
| 根本不是路径 | 1 | `docs/audit/2026-11-09-known-defects-backlog.md:105` 的 `def f[T](...)` —— Python PEP 695 泛型签名示例，`[T](...)` 被正则误当链接 |

为什么既不该「修成链接」也不该动这几行：

- **修成真链接会制造真死链**：对 11 个代表 basename（`2026-11-04-trust-ladder.md`、`remote-control-protocol.md`、`harness-plugin-interface.md`、`2026-11-03-session-assetization.md`、`sweetheart-workbench`、`model-foundations.md`、`validate_plugin_manifest.py`、`test_case_pack.py`、`analyze_token_traces.py`、`chat-export-gap-list.json`、`audit-findings.json`）做**全树遍历**（跳过 `.git/node_modules/target`）：**各 0 命中**。37/38 的目标在本仓不存在，解成链接等于把 0 条死链变成 37 条。
- **第 38 条不能解反引号**：`def f[T](...)` 是代码示例，去掉反引号会改变语义并让表格列错位。
- **目标是并行分支的历史树**：`docs/strategy` 与 `docs/creative` 在当前分支 `muse-bridge` 的工作树与 HEAD 都不存在（`git ls-tree -d HEAD docs/strategy` 为空），但 `git cat-file -e b6ab2b6b:docs/strategy/2026-11-04-trust-ladder.md` **exit 0**（该提交在 `audit/*` 等并行分支上），且 `git log --all --diff-filter=D --` 该路径**无任何删除记录**。即这些 docs 树是当时并行分支/本机未发布的文档，本分支从未包含过——这正是「当时的证据」。`docs/research`、`docs/persona`、`docs/plans`、`docs/planning` 目录今天仍在，但被引用的具体文件不在（同批并行分支产物）。
- **改写法就是重写作者引用风格**：作者用「反引号包住 `[标题](路径)`」把出处钉在表格里（便于复制、避免误点），改成真链接属于替作者改写取证样式（BRIEF §2/§4 禁止）。

逐条明细见**附录 B**（38 行，含 文件:行 → 目标 → 归因；附录 B 合计行注明「38/38 在 code span 内」）。

### 4.2 fileUrls 355 条（6 个文件）

| 文件 | 条数 | 形态 |
|---|---:|---|
| `docs/audit/2026-11-03-patch-trace-and-design-authority.md` | 171 | 全部 `file:///d:/Downloads/Marguerite/…#L` 代码坐标 |
| `docs/audit/2026-11-03-supervision-ledger.md` | 78 | 同上（CSS/Vue 行号取证） |
| `docs/audit/2026-11-03-core-lib-33-triage.md` | 34 | 仓库内 30 + `E:/temp` 3 + `E:/mgt-compile-target` 1 |
| `docs/audit/2026-11-15-usage-trace-capability-audit.md` | 32 | 仓库内 |
| `docs/audit/2026-11-04-task-ledger.md` | 23 | `E:/agent-work` 22 + `E:/temp` 1（本机日志/截图） |
| `docs/audit/2026-11-02-deep-audit.md` | 17 | 仓库内 15 + `C:/Users` 2 |

按目标分：**326 条指向仓内文件**（其中 294 条带 `#L` 行锚；实测 **323/326 目标今天仍存在**，3 条指向已删除的 `webui/src/components/pet/DesktopPet.vue`、`webui/src/views/PetOverlayView.vue`），**29 条指向宿主外部证据**（`E:/agent-work` 22、`E:/temp` 4、`E:/mgt-compile-target` 1、`C:/Users` 2；本机仍有 24 条路径存在）。

豁免理由：这些 `file:///` + `#L` 是审计「读了哪一行代码 / 哪一份日志」的**取证形态**。改成仓库相对路径会（a）把取证指针降级成普通导航链接，丢掉「本机绝对路径」这一事实本身；（b）让 3 条已消失目标再添死链；（c）与 BRIEF §2 明令保留 `file:///` 冲突。

### 4.3 absPaths 122 条（37 个文件）

| 形态 | 条数 | 代表 |
|---|---:|---|
| `D:\Downloads\Marguerite…`（仓库根本机路径） | 60 | `docs/archive/GITHUB_UPLOAD_TASK_HANDOFF.md:10`「绝对保留不动：`D:\Downloads\Marguerite`」；`docs/archive/UNIFIED_WORKBENCH_DESIGN.md:393` |
| `C:\Users\Administrator…` | 38 | `docs/audit/2026-11-03-c-drive-space.md` 的 C 盘占用表（28 条） |
| 其它盘符工作目录 | 24 | `D:\Downloads\GUI_Agent\`（旧工作目录）、`D:\Downloads\_GUI_Agent_archived_20260713\`、`e:\DeepSeek\.trae\specs\…` |

豁免理由：BRIEF §2 明示「历史文档保留本机绝对路径（`D:\`/`E:\`）」。其中 60 条仓库根路径**不是**「当前文档硬编码仓库根」那类可修问题——它们是作者本机布局的历史事实（例：交接单把「C/D/E 盘上传后删除、唯独保留 `D:\Downloads\Marguerite`」写成前置条件），改成相对路径会让句子失真。

### 4.4 markers 421 条（135 个文件，仅统计）

不清零是 BRIEF 的明确规定：本仓大量「未实现 / 待补 / TODO」是**诚实状态说明**，清零等于把「未做」改成「已做」（BRIEF §4）。分布：`docs/archive/全量实现状态复核报告-v1.0.md` 32、`docs/audit/2026-11-03-patch-trace-and-design-authority.md` 12、`docs/audit/2026-11-15-hardcoded-baseline-prune-and-classification.md` 12、`docs/audit/2026-11-07-full-product-audit.md` 9。

### 4.5 8 个中文文件名（不是缺陷，别「修」）

`docs/archive/{全量复核报告-v4.0,全量实现状态复核报告-v1.0,前端开发规范_v1.0,后端开发规范_v1.0,质量审计报告-v1.0,质量审计报告-v2.0,质量审计报告-v3.0,验收报告-v1.0}.md` —— Node 逐个存在判定 **507/507 全在**。

⚠️ 已知陷阱（本仓 §4 known-gotcha）：Windows PowerShell 5.1 的 `Get-Content` 默认按 ANSI 解码，会把它们显示成 `鍏ㄩ噺澶嶆牳鎶ュ憡-v4.0.md` 并让 `Test-Path` 误报「文件不存在」。我第一次用 pwsh 统计时确实看到 8 行「缺失」，换 Node 后 0 缺失 —— **这是显示/编码假象，改名或改 scope 都是错修**。这 8 份当前均未被 git 跟踪。

---

## 5. 未修完项与风险

### 5.1 未修完：0 项

- 「current 文档 broken 归零」这条 KPI 在本 scope **没有对象**（0 份 current）；因此不存在「未修完」。
- 515 项 issue 全部落到 §4 的三个豁免桶，且 §4.1 已逐条列出（附录 B）。

### 5.2 待人工确认（3 条，我不猜）

1. **给聚合方的提醒（不是缺陷）**：`docs/audit/2026-11-09-known-defects-backlog.md:105` 的 broken 是**扫描器误报**——正文 `def f[T](...)` 是 Python PEP 695 泛型签名示例，`[T](...)` 被 inline-link 正则当成链接（该行**在 code span 内**，见 §4.1）。若汇总时按「死链」分派给任何人去改，会破坏代码示例 → 请在合表时剔除这条。同类误报还有 task-ledger 的 34 条（作者把 `[标题](路径)` 写在反引号里）。
2. 6 份 `docs/audit` 文件出现「当前权威 / authoritative」字样，我逐条看过上下文：`2026-11-03-font-scale-map.md:86` 是「当前权威字阶 = 7 级 UI…」的**规范描述**；`2026-11-06-backlog-triage.md:135` 与 `2026-11-06-doc-claims-reconciliation.md:233` 是脚本输出 `OK: 21 routes consistent … authoritative tables`；`2026-11-04-task-ledger.md:33` 是「没有当前权威全量」的**缺证描述**；`2026-11-06-planrun-terminal-state-diagnosis.md:139` 是表头「当前权威范围」；`2026-11-07-memory-layer-effectiveness.md:165` 明说某旧文「不是当前权威架构文档」。**均不构成 current 判定**，但这 6 份确实被当参照系用，若未来要「活文档化」需由维护者决定。
3. `docs/audit/2026-11-06-measurement-gap-register.md` 自称「登记台账」并被 `OPEN-DECISIONS`、`core/src/model/{prompt_cache_audit,prompt_contract}.rs` 注释、`scripts/check_wiring_claims.py` 引用；它内部写「本文是登记，不改写任何既有结论」。它是否要转成持续维护的活台账，属于该文件的归属决策，本 scope 不动。

### 5.3 风险

- **R1 路径稳定性 = 门禁硬约束（高）**：scope 外有 **1211 行**引用指向这些历史路径。其中 `scripts/hardcoded-baseline.json` 的 `change_log[].evidence` 有 **1063 条**是 `docs/audit/…md#锚点` 字符串；`scripts/check-hardcoded-values.py:845-847` 会断言「evidence 必须是存在的 docs 文件」（`evidence_path = record["evidence"].split("#", 1)[0]` → `if not … (ROOT / evidence_path).is_file(): errors.append(...)`），而该门禁由 `scripts/verify.sh:1957` 在 `--all` 里真实执行。→ 重命名或移动任何被引用的 `docs/audit` 文件都会让硬编码门禁直接判红。本 scope 因此未改名、未移动任何文件（改名本身就是「为让扫描归零」的篡改）。
- **R2 未跟踪（高）**：507 份里 **324 份未被 git 跟踪**（harnessmm 315、archive 8、audit 1）——2026-12 的新 bench 产物与 8 份中文名归档。`git clean/stash` 会**不可恢复**地删掉这些证据（BRIEF 已明令禁止这些命令）；我未执行任何 git 写操作。
- **R3 工作区已有脏改动（中）**：scope 目录内有 3 个 tracked **非 md** 文件被改（`04-bench/real-tasks/{live_adapter.py,run.py,task-set.json}`），另 13 个未跟踪目录条目。这些**不是本报告产物**，我未触碰；谁改的需按归属清单核（`scripts/check-change-ownership.py`）。
- **R4 扫描器口径（中）**：`broken` 的定义是 `fs.existsSync` 失败，且**不跳过 code span**——本 scope 的 38 条 broken 全部因此而来（§4.1）。所以既不能拿 broken=0 当历史文档的验收标准，也不能把 broken>0 当「有死链要修」；改判据应看「是否落在 code span / 是否为真链接」。反过来也不该为「数字好看」去删链接文字或拆反引号。
- **R5 夹具文本易被误读（低）**：`04-bench/real-results/**/episodes/…/workspace/` 下有 `AGENTS.md`、`SOUL.md`、`USER.md` 等**pyengine 工作区脚手架夹具**（通用模板文字，不是本仓规则）。它们必须原样保留，但读仓库的智能体有概率把其中的 `AGENTS.md` 误当项目规则——本报告只记录该风险，不删除证据。

---

## 6. 复查命令与输出摘要

```bash
cd /d D:\Downloads\Marguerite

# before（首次）
node audit/md-remediation-2026-12-05/scan-md.mjs \
     audit/md-remediation-2026-12-05/scopes/docs-historical.txt \
     --json "%TEMP%\md-before-docs-historical.json"
# → files=507 broken=38 fileUrls=355 absPaths=122 markers=421

# after（复查，本 scope 0 编辑之后）
node audit/md-remediation-2026-12-05/scan-md.mjs \
     audit/md-remediation-2026-12-05/scopes/docs-historical.txt \
     --json "%TEMP%\md-after-docs-historical.json"
# → files=507 broken=38 fileUrls=355 absPaths=122 markers=421   (exit 0)
```

不一致性核验（Node，只读）：

```
BEFORE_SHA=3338e6705d003d50f07761a212e3979912897e81be9dcce9c719a4b42f7089cf
AFTER_SHA =3338e6705d003d50f07761a212e3979912897e81be9dcce9c719a4b42f7089cf
JSON_IDENTICAL=true
SCOPE_CONTENT_DIGEST(before)=191cde997c81933d817fdc297371897217024ef0a27f2f6c8cdf78964ef0b97b
SCOPE_CONTENT_DIGEST(after) =191cde997c81933d817fdc297371897217024ef0a27f2f6c8cdf78964ef0b97b
# 摘要算法与分隔符口径见 §2（字面 \0，非 NUL）
```

git 侧核验（证明没有 .md 被动过）：

```
MODIFIED_TRACKED_MD=0          # scope 三个目录下被修改的 tracked .md 数量
SCOPE_MD_MODIFIED=0            # 其中属于本 scope 507 份的
MODIFIED_TRACKED_ANY=3         # 仅 3 个非 md：real-tasks/{live_adapter.py,run.py,task-set.json}（历史脏改动，非本次）
SCOPE_FILES_UNTRACKED=324      # 见 R2
```

围栏（未闭合代码块）核验：

```
UNCLOSED_FENCE_FILES=0   # 状态机：行首 ```/`~~~`，字符与长度递增匹配，EOF 仍在块内
ODD_FENCE_FILES=0        # 交叉验证：行首围栏总数为奇数
```

（`%TEMP%` 在本机展开为 `D:\temp`。）

---

## 附录 A：45 个带 broken/fileUrls/absPaths 的文件（逐文件）

由扫描器 JSON 机械生成；`b/f/a/m` = broken / fileUrls / absPaths / markers，`T/U` = git tracked / untracked。

| # | 文件 | 子类 | git | b | f | a | m |
|---:|---|---|:--:|---:|---:|---:|---:|
| 1 | `docs/audit/2026-11-03-patch-trace-and-design-authority.md` | A1 | T | 0 | 171 | 0 | 12 |
| 2 | `docs/audit/2026-11-03-supervision-ledger.md` | A1 | T | 0 | 78 | 0 | 1 |
| 3 | `docs/audit/2026-11-04-task-ledger.md` | A1 | T | 34 | 23 | 0 | 8 |
| 4 | `docs/audit/2026-11-03-core-lib-33-triage.md` | A1 | T | 0 | 34 | 0 | 0 |
| 5 | `docs/audit/2026-11-15-usage-trace-capability-audit.md` | A1 | T | 0 | 32 | 0 | 0 |
| 6 | `docs/audit/2026-11-03-c-drive-space.md` | A1 | T | 0 | 0 | 28 | 1 |
| 7 | `docs/archive/univagent-strategic-plan-v1.md` | A2 | T | 0 | 0 | 19 | 0 |
| 8 | `docs/audit/2026-11-02-deep-audit.md` | A1 | T | 1 | 17 | 0 | 8 |
| 9 | `docs/audit/2026-11-07-generation-capability-inventory.md` | A1 | T | 0 | 0 | 6 | 1 |
| 10 | `docs/audit/2026-11-10-lessons-two-days.md` | A1 | T | 0 | 0 | 6 | 6 |
| 11 | `docs/archive/reconciliation-audit-report.md` | A2 | T | 0 | 0 | 4 | 0 |
| 12 | `docs/archive/univagent-integration-doc-v1.md` | A2 | T | 0 | 0 | 4 | 3 |
| 13 | `docs/audit/2026-11-10-layered-improvement-plan.md` | A1 | T | 0 | 0 | 4 | 0 |
| 14 | `docs/audit/2026-11-11-task-truth-audit.md` | A1 | T | 0 | 0 | 4 | 3 |
| 15 | `docs/archive/bloom-mode-consolidation-matrix.md` | A2 | T | 0 | 0 | 3 | 0 |
| 16 | `docs/archive/GITHUB_UPLOAD_TASK_HANDOFF.md` | A2 | T | 0 | 0 | 3 | 0 |
| 17 | `docs/archive/UNIFIED_WORKBENCH_DESIGN.md` | A2 | T | 0 | 0 | 3 | 0 |
| 18 | `docs/audit/2026-11-10-rpc-write-path-readback-sweep.md` | A1 | T | 0 | 0 | 3 | 4 |
| 19 | `docs/audit/2026-11-17-upgrade-guard-retention-incident.md` | A1 | T | 0 | 0 | 3 | 0 |
| 20 | `docs/archive/g-phase-web-freeze.md` | A2 | T | 0 | 0 | 2 | 0 |
| 21 | `docs/archive/nexustar-api-capability-review.md` | A2 | T | 0 | 0 | 2 | 0 |
| 22 | `docs/archive/phase-d-visual-spec-audit.md` | A2 | T | 0 | 0 | 2 | 0 |
| 23 | `docs/archive/UNIFIED-WORKBENCH-MERGE-PLAN.md` | A2 | T | 0 | 0 | 2 | 0 |
| 24 | `docs/archive/univagent-consolidation-to-marguerite-v1.md` | A2 | T | 0 | 0 | 2 | 0 |
| 25 | `docs/audit/2026-11-04-token-accounting-ptc.md` | A1 | T | 1 | 0 | 1 | 0 |
| 26 | `docs/audit/2026-11-06-doc-claims-reconciliation.md` | A1 | T | 0 | 0 | 2 | 0 |
| 27 | `docs/audit/2026-11-07-master-issue-ledger.md` | A1 | T | 0 | 0 | 2 | 5 |
| 28 | `docs/audit/2026-11-17-runtime-interaction-audit.md` | A1 | T | 0 | 0 | 2 | 0 |
| 29 | `docs/archive/bloom-mode-canvas-convergence.md` | A2 | T | 0 | 0 | 1 | 0 |
| 30 | `docs/archive/bloom-mode-max-subsystem-recon.md` | A2 | T | 0 | 0 | 1 | 0 |
| 31 | `docs/archive/capability-aggregation-map.md` | A2 | T | 0 | 0 | 1 | 1 |
| 32 | `docs/archive/desktop-ui-fix-report.md` | A2 | T | 0 | 0 | 1 | 0 |
| 33 | `docs/archive/dsh-integration-v1.md` | A2 | T | 0 | 0 | 1 | 2 |
| 34 | `docs/archive/FUNCTIONAL_AUDIT_REPORT_2026-08-11.md` | A2 | T | 0 | 0 | 1 | 6 |
| 35 | `docs/archive/marguerite-0.1.5-audit-vs-dsh.md` | A2 | T | 0 | 0 | 1 | 1 |
| 36 | `docs/archive/marguerite-dev-progress-2026-08-22.md` | A2 | T | 0 | 0 | 1 | 1 |
| 37 | `docs/archive/third_party-integration-report.md` | A2 | T | 0 | 0 | 1 | 0 |
| 38 | `docs/audit/2026-11-02-chat-export-gap-list.md` | A1 | T | 1 | 0 | 0 | 0 |
| 39 | `docs/audit/2026-11-04-public-exposure-incident.md` | A1 | T | 0 | 0 | 1 | 0 |
| 40 | `docs/audit/2026-11-07-full-product-audit.md` | A1 | T | 0 | 0 | 1 | 9 |
| 41 | `docs/audit/2026-11-07-office-automation.md` | A1 | T | 0 | 0 | 1 | 4 |
| 42 | `docs/audit/2026-11-09-known-defects-backlog.md` | A1 | T | 1 | 0 | 0 | 2 |
| 43 | `docs/audit/2026-11-10-webui-rpc-honesty-sweep.md` | A1 | T | 0 | 0 | 1 | 0 |
| 44 | `docs/audit/2026-11-15-memory-recall-real-store.md` | A1 | T | 0 | 0 | 1 | 0 |
| 45 | `docs/audit/2026-11-17-send-path-verdict.md` | A1 | T | 0 | 0 | 1 | 0 |

合计 **45** 个文件；其余 462 个文件 broken/fileUrls/absPaths 均为 0（markers 见附录 C）。

## 附录 B：38 条 broken 逐条明细

| # | 文件:行 | 目标 | 归因 |
|---:|---|---|---|
| 1 | `docs/audit/2026-11-02-chat-export-gap-list.md:5` | `2026-11-02-chat-export-gap-list.json` | 未发布脚本/产物 |
| 2 | `docs/audit/2026-11-02-deep-audit.md:4` | `audit-findings.json` | 未发布脚本/产物 |
| 3 | `docs/audit/2026-11-04-task-ledger.md:16` | `../strategy/2026-11-04-trust-ladder.md` | docs 树已移除 |
| 4 | `docs/audit/2026-11-04-task-ledger.md:22` | `../creative/sweetheart-workbench/shots/manifest.json` | docs 树已移除 |
| 5 | `docs/audit/2026-11-04-task-ledger.md:22` | `../creative/sweetheart-workbench/script.md` | docs 树已移除 |
| 6 | `docs/audit/2026-11-04-task-ledger.md:26` | `../research/model-foundations.md` | docs 树已移除 |
| 7 | `docs/audit/2026-11-04-task-ledger.md:26` | `../research/attachments/word-vectors-course-notes.md` | docs 树已移除 |
| 8 | `docs/audit/2026-11-04-task-ledger.md:35` | `../design/remote-control-threat-model.md` | docs 树已移除 |
| 9 | `docs/audit/2026-11-04-task-ledger.md:35` | `../design/remote-control-protocol.md` | docs 树已移除 |
| 10 | `docs/audit/2026-11-04-task-ledger.md:37` | `../design/harness-plugin-interface.md` | docs 树已移除 |
| 11 | `docs/audit/2026-11-04-task-ledger.md:37` | `../../scripts/validate_plugin_manifest.py` | 未发布脚本/产物 |
| 12 | `docs/audit/2026-11-04-task-ledger.md:37` | `../../examples/plugins/stub-hello/plugin.json` | 未发布脚本/产物 |
| 13 | `docs/audit/2026-11-04-task-ledger.md:38` | `../research/2026-11-03-admin-console-survey.md` | docs 树已移除 |
| 14 | `docs/audit/2026-11-04-task-ledger.md:41` | `../strategy/2026-11-03-session-assetization.md` | docs 树已移除 |
| 15 | `docs/audit/2026-11-04-task-ledger.md:41` | `../design/case-package-and-adapters.md` | docs 树已移除 |
| 16 | `docs/audit/2026-11-04-task-ledger.md:43` | `../../scripts/test_case_pack.py` | 未发布脚本/产物 |
| 17 | `docs/audit/2026-11-04-task-ledger.md:45` | `../research/2026-11-03-harness-squared.md` | docs 树已移除 |
| 18 | `docs/audit/2026-11-04-task-ledger.md:45` | `../design/harness-evolution-architecture.md` | docs 树已移除 |
| 19 | `docs/audit/2026-11-04-task-ledger.md:46` | `../strategy/2026-11-03-growth-and-ecosystem.md` | docs 树已移除 |
| 20 | `docs/audit/2026-11-04-task-ledger.md:54` | `../research/2026-11-03-trae-oss-notice.md` | docs 树已移除 |
| 21 | `docs/audit/2026-11-04-task-ledger.md:57` | `../persona/external-agent-ingest-2026-11-03.md` | docs 树已移除 |
| 22 | `docs/audit/2026-11-04-task-ledger.md:66` | `../research/2026-11-03-github-scan.md` | docs 树已移除 |
| 23 | `docs/audit/2026-11-04-task-ledger.md:66` | `../research/2026-11-03-github-top5.md` | docs 树已移除 |
| 24 | `docs/audit/2026-11-04-task-ledger.md:67` | `../research/2026-11-03-mausbot-rakazo.md` | docs 树已移除 |
| 25 | `docs/audit/2026-11-04-task-ledger.md:74` | `../research/2026-11-02-memory-neuro-scan.md` | docs 树已移除 |
| 26 | `docs/audit/2026-11-04-task-ledger.md:74` | `../plans/2026-11-02-memory-enhancement.md` | docs 树已移除 |
| 27 | `docs/audit/2026-11-04-task-ledger.md:76` | `../research/2026-11-02-harness-agent-gap-matrix.md` | docs 树已移除 |
| 28 | `docs/audit/2026-11-04-task-ledger.md:79` | `../research/2026-11-03-douyin-vbcoding.md` | docs 树已移除 |
| 29 | `docs/audit/2026-11-04-task-ledger.md:80` | `2026-11-02-chat-export-gap-list.json` | 未发布脚本/产物 |
| 30 | `docs/audit/2026-11-04-task-ledger.md:88` | `../research/2026-11-02-harness-agent-gap-matrix.md` | docs 树已移除 |
| 31 | `docs/audit/2026-11-04-task-ledger.md:93` | `../external-tools.md` | docs 树已移除 |
| 32 | `docs/audit/2026-11-04-task-ledger.md:97` | `../research/2026-11-02-harness-agent-gap-matrix.md` | docs 树已移除 |
| 33 | `docs/audit/2026-11-04-task-ledger.md:98` | `audit-findings.json` | 未发布脚本/产物 |
| 34 | `docs/audit/2026-11-04-task-ledger.md:101` | `../research/2026-11-02-ai-news-verification.md` | docs 树已移除 |
| 35 | `docs/audit/2026-11-04-task-ledger.md:107` | `../planning/2026-11-02-tactical-orchestration-spec.md` | docs 树已移除 |
| 36 | `docs/audit/2026-11-04-task-ledger.md:172` | `../creative/sweetheart-workbench/shots/manifest.json` | docs 树已移除 |
| 37 | `docs/audit/2026-11-04-token-accounting-ptc.md:29` | `analyze_token_traces.py` | 未发布脚本/产物 |
| 38 | `docs/audit/2026-11-09-known-defects-backlog.md:105` | `...` | 非路径（`def f[T](...)` 代码示例） |

合计 **38** 条（与扫描器 broken=38 一致）。**38/38 都落在行内代码（反引号）内，渲染为代码文本、不是超链接**；这 38 条是扫描器不跳过 code span 造成的误报，逐条说明见 §4.1。

## 附录 C：507 份逐文件分类表（全量）

排序：A1 → A2 → A3-design / A3-page / A3-bench → A3-fixture（按 run 目录）。b/f/a/m 同附录 A。

| # | 文件 | 子类 | git | b | f | a | m |
|---:|---|---|:--:|---:|---:|---:|---:|
| 1 | `docs/audit/2026-11-02-chat-export-gap-list.md` | A1 | T | 1 | 0 | 0 | 0 |
| 2 | `docs/audit/2026-11-02-data-event-root-causes.md` | A1 | T | 0 | 0 | 0 | 1 |
| 3 | `docs/audit/2026-11-02-deep-audit.md` | A1 | T | 1 | 17 | 0 | 8 |
| 4 | `docs/audit/2026-11-03-breakpoint-preludes.md` | A1 | T | 0 | 0 | 0 | 0 |
| 5 | `docs/audit/2026-11-03-c-drive-space.md` | A1 | T | 0 | 0 | 28 | 1 |
| 6 | `docs/audit/2026-11-03-clippy-53.md` | A1 | T | 0 | 0 | 0 | 0 |
| 7 | `docs/audit/2026-11-03-commit-candidates.md` | A1 | T | 0 | 0 | 0 | 8 |
| 8 | `docs/audit/2026-11-03-core-lib-33-triage.md` | A1 | T | 0 | 34 | 0 | 0 |
| 9 | `docs/audit/2026-11-03-doc-claim-guards.md` | A1 | T | 0 | 0 | 0 | 0 |
| 10 | `docs/audit/2026-11-03-font-scale-map.md` | A1 | T | 0 | 0 | 0 | 0 |
| 11 | `docs/audit/2026-11-03-inert-switches.md` | A1 | T | 0 | 0 | 0 | 0 |
| 12 | `docs/audit/2026-11-03-motion-token-map.md` | A1 | T | 0 | 0 | 0 | 0 |
| 13 | `docs/audit/2026-11-03-patch-trace-and-design-authority.md` | A1 | T | 0 | 171 | 0 | 12 |
| 14 | `docs/audit/2026-11-03-receipt-card-zero.md` | A1 | T | 0 | 0 | 0 | 1 |
| 15 | `docs/audit/2026-11-03-sandbox-snapshot-gap.md` | A1 | T | 0 | 0 | 0 | 0 |
| 16 | `docs/audit/2026-11-03-skill-selection-decision.md` | A1 | T | 0 | 0 | 0 | 0 |
| 17 | `docs/audit/2026-11-03-supervision-ledger.md` | A1 | T | 0 | 78 | 0 | 1 |
| 18 | `docs/audit/2026-11-03-untracked-manifest.md` | A1 | T | 0 | 0 | 0 | 0 |
| 19 | `docs/audit/2026-11-03-update-failure-paths.md` | A1 | T | 0 | 0 | 0 | 0 |
| 20 | `docs/audit/2026-11-04-artifacts-secret-redaction.md` | A1 | T | 0 | 0 | 0 | 0 |
| 21 | `docs/audit/2026-11-04-chat-rs-ownership.md` | A1 | T | 0 | 0 | 0 | 2 |
| 22 | `docs/audit/2026-11-04-closeout-prep.md` | A1 | T | 0 | 0 | 0 | 2 |
| 23 | `docs/audit/2026-11-04-closeout-runbook.md` | A1 | T | 0 | 0 | 0 | 0 |
| 24 | `docs/audit/2026-11-04-commit-grouping-executable.md` | A1 | T | 0 | 0 | 0 | 0 |
| 25 | `docs/audit/2026-11-04-docs-hygiene-secret-triage.md` | A1 | T | 0 | 0 | 0 | 0 |
| 26 | `docs/audit/2026-11-04-egress-phase1.md` | A1 | T | 0 | 0 | 0 | 1 |
| 27 | `docs/audit/2026-11-04-history-rewrite-plan.md` | A1 | T | 0 | 0 | 0 | 0 |
| 28 | `docs/audit/2026-11-04-index-ownership.md` | A1 | T | 0 | 0 | 0 | 7 |
| 29 | `docs/audit/2026-11-04-long-running-health.md` | A1 | T | 0 | 0 | 0 | 0 |
| 30 | `docs/audit/2026-11-04-memory-recall-regression-fix.md` | A1 | T | 0 | 0 | 0 | 0 |
| 31 | `docs/audit/2026-11-04-network-block-phase1-impact.md` | A1 | T | 0 | 0 | 0 | 0 |
| 32 | `docs/audit/2026-11-04-public-exposure-incident.md` | A1 | T | 0 | 0 | 1 | 0 |
| 33 | `docs/audit/2026-11-04-secret-history-scan.md` | A1 | T | 0 | 0 | 0 | 0 |
| 34 | `docs/audit/2026-11-04-task-ledger.md` | A1 | T | 34 | 23 | 0 | 8 |
| 35 | `docs/audit/2026-11-04-token-accounting-ptc.md` | A1 | T | 1 | 0 | 1 | 0 |
| 36 | `docs/audit/2026-11-04-upgrade-compatibility.md` | A1 | T | 0 | 0 | 0 | 2 |
| 37 | `docs/audit/2026-11-06-backlog-triage.md` | A1 | T | 0 | 0 | 0 | 2 |
| 38 | `docs/audit/2026-11-06-doc-claims-reconciliation.md` | A1 | T | 0 | 0 | 2 | 0 |
| 39 | `docs/audit/2026-11-06-manual-sweep-buildchain.md` | A1 | T | 0 | 0 | 0 | 0 |
| 40 | `docs/audit/2026-11-06-manual-sweep-core.md` | A1 | T | 0 | 0 | 0 | 2 |
| 41 | `docs/audit/2026-11-06-manual-sweep-gateway-tui.md` | A1 | T | 0 | 0 | 0 | 0 |
| 42 | `docs/audit/2026-11-06-manual-sweep-gui.md` | A1 | T | 0 | 0 | 0 | 4 |
| 43 | `docs/audit/2026-11-06-measurement-gap-register.md` | A1 | T | 0 | 0 | 0 | 2 |
| 44 | `docs/audit/2026-11-06-multitenant-design-convergence.md` | A1 | T | 0 | 0 | 0 | 0 |
| 45 | `docs/audit/2026-11-06-planrun-terminal-state-diagnosis.md` | A1 | T | 0 | 0 | 0 | 1 |
| 46 | `docs/audit/2026-11-06-supervisor-report.md` | A1 | T | 0 | 0 | 0 | 1 |
| 47 | `docs/audit/2026-11-07-agent-orchestration-and-memory.md` | A1 | T | 0 | 0 | 0 | 0 |
| 48 | `docs/audit/2026-11-07-capability-gap-register.md` | A1 | T | 0 | 0 | 0 | 2 |
| 49 | `docs/audit/2026-11-07-chinese-engineering-practice-scan.md` | A1 | T | 0 | 0 | 0 | 0 |
| 50 | `docs/audit/2026-11-07-external-sweep-reconciliation.md` | A1 | T | 0 | 0 | 0 | 0 |
| 51 | `docs/audit/2026-11-07-frontier-model-readiness.md` | A1 | T | 0 | 0 | 0 | 2 |
| 52 | `docs/audit/2026-11-07-full-problem-sweep.md` | A1 | T | 0 | 0 | 0 | 0 |
| 53 | `docs/audit/2026-11-07-full-product-audit.md` | A1 | T | 0 | 0 | 1 | 9 |
| 54 | `docs/audit/2026-11-07-generation-capability-inventory.md` | A1 | T | 0 | 0 | 6 | 1 |
| 55 | `docs/audit/2026-11-07-interaction-detail-sweep.md` | A1 | T | 0 | 0 | 0 | 2 |
| 56 | `docs/audit/2026-11-07-master-issue-ledger.md` | A1 | T | 0 | 0 | 2 | 5 |
| 57 | `docs/audit/2026-11-07-memory-layer-effectiveness.md` | A1 | T | 0 | 0 | 0 | 0 |
| 58 | `docs/audit/2026-11-07-office-automation.md` | A1 | T | 0 | 0 | 1 | 4 |
| 59 | `docs/audit/2026-11-07-ppt-quality.md` | A1 | T | 0 | 0 | 0 | 0 |
| 60 | `docs/audit/2026-11-07-skill-coverage.md` | A1 | T | 0 | 0 | 0 | 0 |
| 61 | `docs/audit/2026-11-09-cli-capability-benchmark.md` | A1 | T | 0 | 0 | 0 | 0 |
| 62 | `docs/audit/2026-11-09-gate-hardening.md` | A1 | T | 0 | 0 | 0 | 0 |
| 63 | `docs/audit/2026-11-09-hardcoded-lexer-lifetime-fix.md` | A1 | T | 0 | 0 | 0 | 1 |
| 64 | `docs/audit/2026-11-09-known-defects-backlog.md` | A1 | T | 1 | 0 | 0 | 2 |
| 65 | `docs/audit/2026-11-09-ppt-capability-grading.md` | A1 | T | 0 | 0 | 0 | 3 |
| 66 | `docs/audit/2026-11-10-cli-bench-test-stream-fix.md` | A1 | T | 0 | 0 | 0 | 1 |
| 67 | `docs/audit/2026-11-10-layered-improvement-plan.md` | A1 | T | 0 | 0 | 4 | 0 |
| 68 | `docs/audit/2026-11-10-lessons-two-days.md` | A1 | T | 0 | 0 | 6 | 6 |
| 69 | `docs/audit/2026-11-10-rpc-write-path-readback-sweep.md` | A1 | T | 0 | 0 | 3 | 4 |
| 70 | `docs/audit/2026-11-10-wallclock-stock.md` | A1 | T | 0 | 0 | 0 | 0 |
| 71 | `docs/audit/2026-11-10-webui-rpc-honesty-sweep.md` | A1 | T | 0 | 0 | 1 | 0 |
| 72 | `docs/audit/2026-11-11-parallel-failure-audit.md` | A1 | T | 0 | 0 | 0 | 1 |
| 73 | `docs/audit/2026-11-11-task-truth-audit.md` | A1 | T | 0 | 0 | 4 | 3 |
| 74 | `docs/audit/2026-11-13-hardcoded-baseline-prune.md` | A1 | T | 0 | 0 | 0 | 2 |
| 75 | `docs/audit/2026-11-14-agent-audit-report.md` | A1 | T | 0 | 0 | 0 | 3 |
| 76 | `docs/audit/2026-11-15-hardcoded-baseline-loss.md` | A1 | T | 0 | 0 | 0 | 0 |
| 77 | `docs/audit/2026-11-15-hardcoded-baseline-prune-and-classification.md` | A1 | T | 0 | 0 | 0 | 12 |
| 78 | `docs/audit/2026-11-15-memory-recall-real-store.md` | A1 | T | 0 | 0 | 1 | 0 |
| 79 | `docs/audit/2026-11-15-usage-trace-capability-audit.md` | A1 | T | 0 | 32 | 0 | 0 |
| 80 | `docs/audit/2026-11-15-website-audit-prune.md` | A1 | T | 0 | 0 | 0 | 0 |
| 81 | `docs/audit/2026-11-17-chain5-image-e2e.md` | A1 | T | 0 | 0 | 0 | 0 |
| 82 | `docs/audit/2026-11-17-flagship-task-chains.md` | A1 | T | 0 | 0 | 0 | 0 |
| 83 | `docs/audit/2026-11-17-four-surface-experience-and-execution-audit.md` | A1 | T | 0 | 0 | 0 | 2 |
| 84 | `docs/audit/2026-11-17-pm-integrated-findings.md` | A1 | T | 0 | 0 | 0 | 0 |
| 85 | `docs/audit/2026-11-17-runtime-interaction-audit.md` | A1 | T | 0 | 0 | 2 | 0 |
| 86 | `docs/audit/2026-11-17-rust-core-backend-verification.md` | A1 | T | 0 | 0 | 0 | 0 |
| 87 | `docs/audit/2026-11-17-send-path-verdict.md` | A1 | T | 0 | 0 | 1 | 0 |
| 88 | `docs/audit/2026-11-17-upgrade-guard-retention-incident.md` | A1 | T | 0 | 0 | 3 | 0 |
| 89 | `docs/audit/2026-11-22-fog-harbor-continuity-audit.md` | A1 | T | 0 | 0 | 0 | 0 |
| 90 | `docs/audit/2026-11-22-hardcoded-baseline-ecosystem.md` | A1 | T | 0 | 0 | 0 | 4 |
| 91 | `docs/audit/2026-11-23-studio-continuity-p1.md` | A1 | T | 0 | 0 | 0 | 0 |
| 92 | `docs/audit/2026-11-25-hardcoded-baseline-website-sources.md` | A1 | T | 0 | 0 | 0 | 0 |
| 93 | `docs/audit/2026-12-04-hardcoded-baseline-prune.md` | A1 | U | 0 | 0 | 0 | 0 |
| 94 | `docs/archive/ARCH_Marguerite_MVP.md` | A2 | T | 0 | 0 | 0 | 0 |
| 95 | `docs/archive/ARCHITECTURE_DESIGN_2026-08-18.md` | A2 | T | 0 | 0 | 0 | 0 |
| 96 | `docs/archive/architecture.md` | A2 | T | 0 | 0 | 0 | 0 |
| 97 | `docs/archive/bloom-mode-canvas-convergence.md` | A2 | T | 0 | 0 | 1 | 0 |
| 98 | `docs/archive/bloom-mode-competitor-deepdive.md` | A2 | T | 0 | 0 | 0 | 0 |
| 99 | `docs/archive/bloom-mode-consolidation-matrix.md` | A2 | T | 0 | 0 | 3 | 0 |
| 100 | `docs/archive/bloom-mode-engineering-standard-v2.0.md` | A2 | T | 0 | 0 | 0 | 2 |
| 101 | `docs/archive/bloom-mode-max-subsystem-recon.md` | A2 | T | 0 | 0 | 1 | 0 |
| 102 | `docs/archive/bloom-mode-migration-risk-list.md` | A2 | T | 0 | 0 | 0 | 0 |
| 103 | `docs/archive/bloom-mode-nexustar-ui-map.md` | A2 | T | 0 | 0 | 0 | 0 |
| 104 | `docs/archive/capability-aggregation-map.md` | A2 | T | 0 | 0 | 1 | 1 |
| 105 | `docs/archive/capability-reconciliation.md` | A2 | T | 0 | 0 | 0 | 0 |
| 106 | `docs/archive/cli-integration-plan.md` | A2 | T | 0 | 0 | 0 | 1 |
| 107 | `docs/archive/cli-maturity-audit.md` | A2 | T | 0 | 0 | 0 | 0 |
| 108 | `docs/archive/completion-cache-100pct-report-2026-08-21.md` | A2 | T | 0 | 0 | 0 | 0 |
| 109 | `docs/archive/core-optimization-top10.md` | A2 | T | 0 | 0 | 0 | 1 |
| 110 | `docs/archive/desktop-ui-fix-report.md` | A2 | T | 0 | 0 | 1 | 0 |
| 111 | `docs/archive/dsd-research-report.md` | A2 | T | 0 | 0 | 0 | 0 |
| 112 | `docs/archive/dsh-fusion-v2-2026-08-21.md` | A2 | T | 0 | 0 | 0 | 0 |
| 113 | `docs/archive/dsh-fusion-v3-2026-08-21.md` | A2 | T | 0 | 0 | 0 | 0 |
| 114 | `docs/archive/dsh-fusion-v4-2026-08-21.md` | A2 | T | 0 | 0 | 0 | 0 |
| 115 | `docs/archive/dsh-fusion-v5-2026-08-21.md` | A2 | T | 0 | 0 | 0 | 0 |
| 116 | `docs/archive/dsh-fusion-v6-2026-08-21.md` | A2 | T | 0 | 0 | 0 | 0 |
| 117 | `docs/archive/dsh-fusion-v7-2026-08-21.md` | A2 | T | 0 | 0 | 0 | 0 |
| 118 | `docs/archive/dsh-fusion-v8-2026-08-21.md` | A2 | T | 0 | 0 | 0 | 0 |
| 119 | `docs/archive/dsh-integration-v1.md` | A2 | T | 0 | 0 | 1 | 2 |
| 120 | `docs/archive/dsh-web-audit-improvements.md` | A2 | T | 0 | 0 | 0 | 0 |
| 121 | `docs/archive/external-capability-research.md` | A2 | T | 0 | 0 | 0 | 0 |
| 122 | `docs/archive/external-integration-optimization-plan.md` | A2 | T | 0 | 0 | 0 | 0 |
| 123 | `docs/archive/five-hardening-round-2026-08-21.md` | A2 | T | 0 | 0 | 0 | 0 |
| 124 | `docs/archive/FUNCTIONAL_AUDIT_REPORT_2026-08-11.md` | A2 | T | 0 | 0 | 1 | 6 |
| 125 | `docs/archive/g-phase-web-freeze.md` | A2 | T | 0 | 0 | 2 | 0 |
| 126 | `docs/archive/GITHUB_UPLOAD_TASK_HANDOFF.md` | A2 | T | 0 | 0 | 3 | 0 |
| 127 | `docs/archive/gui-visual-audit-v0.1.1.md` | A2 | T | 0 | 0 | 0 | 0 |
| 128 | `docs/archive/IDEA.md` | A2 | T | 0 | 0 | 0 | 0 |
| 129 | `docs/archive/integration-roadmap.md` | A2 | T | 0 | 0 | 0 | 0 |
| 130 | `docs/archive/marguerite-0.1.5-audit-vs-dsh.md` | A2 | T | 0 | 0 | 1 | 1 |
| 131 | `docs/archive/marguerite-dev-progress-2026-08-22.md` | A2 | T | 0 | 0 | 1 | 1 |
| 132 | `docs/archive/marguerite-initiatives-backlog.md` | A2 | T | 0 | 0 | 0 | 1 |
| 133 | `docs/archive/nexustar-api-capability-review.md` | A2 | T | 0 | 0 | 2 | 0 |
| 134 | `docs/archive/ops-dev-workbench-design-v1.md` | A2 | T | 0 | 0 | 0 | 0 |
| 135 | `docs/archive/P3-PET3D-BLUEPRINT.md` | A2 | T | 0 | 0 | 0 | 0 |
| 136 | `docs/archive/packaging-clean-machine.md` | A2 | T | 0 | 0 | 0 | 0 |
| 137 | `docs/archive/phase-d-visual-spec-audit.md` | A2 | T | 0 | 0 | 2 | 0 |
| 138 | `docs/archive/PRD_Marguerite_MVP.md` | A2 | T | 0 | 0 | 0 | 4 |
| 139 | `docs/archive/qa_prompt_campus_market_v2.md` | A2 | T | 0 | 0 | 0 | 3 |
| 140 | `docs/archive/qa_prompt_enhanced.md` | A2 | T | 0 | 0 | 0 | 0 |
| 141 | `docs/archive/qa_prompt_marguerite_v2.md` | A2 | T | 0 | 0 | 0 | 3 |
| 142 | `docs/archive/qa_prompt_marguerite.md` | A2 | T | 0 | 0 | 0 | 0 |
| 143 | `docs/archive/QA_VERIFICATION_REPORT.md` | A2 | T | 0 | 0 | 0 | 0 |
| 144 | `docs/archive/reconciliation-audit-report.md` | A2 | T | 0 | 0 | 4 | 0 |
| 145 | `docs/archive/SPEC_Marguerite_MVP.md` | A2 | T | 0 | 0 | 0 | 0 |
| 146 | `docs/archive/third_party-integration-report.md` | A2 | T | 0 | 0 | 1 | 0 |
| 147 | `docs/archive/track-a-router-spec.md` | A2 | T | 0 | 0 | 0 | 0 |
| 148 | `docs/archive/UNIFIED_WORKBENCH_DESIGN.md` | A2 | T | 0 | 0 | 3 | 0 |
| 149 | `docs/archive/UNIFIED-WORKBENCH-MERGE-PLAN.md` | A2 | T | 0 | 0 | 2 | 0 |
| 150 | `docs/archive/UNIFIED-WORKBENCH-v2.md` | A2 | T | 0 | 0 | 0 | 1 |
| 151 | `docs/archive/univagent-consolidation-to-marguerite-v1.md` | A2 | T | 0 | 0 | 2 | 0 |
| 152 | `docs/archive/univagent-integration-doc-v1.md` | A2 | T | 0 | 0 | 4 | 3 |
| 153 | `docs/archive/univagent-strategic-plan-v1.md` | A2 | T | 0 | 0 | 19 | 0 |
| 154 | `docs/archive/webui-coverage-audit-v0.1.5.md` | A2 | T | 0 | 0 | 0 | 0 |
| 155 | `docs/archive/全量复核报告-v4.0.md` | A2 | U | 0 | 0 | 0 | 1 |
| 156 | `docs/archive/全量实现状态复核报告-v1.0.md` | A2 | U | 0 | 0 | 0 | 32 |
| 157 | `docs/archive/前端开发规范_v1.0.md` | A2 | U | 0 | 0 | 0 | 1 |
| 158 | `docs/archive/后端开发规范_v1.0.md` | A2 | U | 0 | 0 | 0 | 3 |
| 159 | `docs/archive/质量审计报告-v1.0.md` | A2 | U | 0 | 0 | 0 | 0 |
| 160 | `docs/archive/质量审计报告-v2.0.md` | A2 | U | 0 | 0 | 0 | 0 |
| 161 | `docs/archive/质量审计报告-v3.0.md` | A2 | U | 0 | 0 | 0 | 0 |
| 162 | `docs/archive/验收报告-v1.0.md` | A2 | U | 0 | 0 | 0 | 0 |
| 163 | `docs/design/harnessmm/01-edg-schema.md` | A3-design | T | 0 | 0 | 0 | 0 |
| 164 | `docs/design/harnessmm/02-controller-pseudocode.md` | A3-design | T | 0 | 0 | 0 | 1 |
| 165 | `docs/design/harnessmm/03-dual-store-ddl.md` | A3-design | T | 0 | 0 | 0 | 0 |
| 166 | `docs/design/harnessmm/04-rust-gdr-validation.md` | A3-design | T | 0 | 0 | 0 | 4 |
| 167 | `docs/design/harnessmm/05-operations-config.md` | A3-design | T | 0 | 0 | 0 | 0 |
| 168 | `docs/design/harnessmm/03-edg-page/README.md` | A3-page | T | 0 | 0 | 0 | 1 |
| 169 | `docs/design/harnessmm/04-bench/README.md` | A3-bench | T | 0 | 0 | 0 | 0 |
| 170 | `docs/design/harnessmm/04-bench/real-tasks/adapter-validation-report.md` | A3-bench | T | 0 | 0 | 0 | 0 |
| 171 | `docs/design/harnessmm/04-bench/real-tasks/baseline-report.md` | A3-bench | T | 0 | 0 | 0 | 2 |
| 172 | `docs/design/harnessmm/04-bench/real-tasks/model-preflight-checklist.md` | A3-bench | T | 0 | 0 | 0 | 0 |
| 173 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T112606Z/episodes/BASELINE-REPORT-006/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 174 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T112606Z/episodes/BASELINE-REPORT-006/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 175 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T112606Z/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 176 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T112606Z/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 177 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T112606Z/episodes/JSON-REPAIR-002/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 178 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T112606Z/episodes/JSON-REPAIR-002/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 179 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T112606Z/episodes/PY-REPAIR-001/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 180 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T112606Z/episodes/PY-REPAIR-001/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 181 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T112606Z/episodes/VUE-TYPE-005/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 182 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T112606Z/episodes/VUE-TYPE-005/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 183 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T112606Z/negative-model-decision/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 184 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T112606Z/negative-model-decision/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 185 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T112606Z/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 186 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113057Z/episodes/BASELINE-REPORT-006/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 187 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113057Z/episodes/BASELINE-REPORT-006/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 188 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113057Z/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 189 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113057Z/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 190 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113057Z/episodes/JSON-REPAIR-002/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 191 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113057Z/episodes/JSON-REPAIR-002/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 192 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113057Z/episodes/PY-REPAIR-001/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 193 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113057Z/episodes/PY-REPAIR-001/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 194 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113057Z/episodes/VUE-TYPE-005/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 195 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113057Z/episodes/VUE-TYPE-005/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 196 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113057Z/negative-model-decision/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 197 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113057Z/negative-model-decision/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 198 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113057Z/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 199 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113226Z/episodes/BASELINE-REPORT-006/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 200 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113226Z/episodes/BASELINE-REPORT-006/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 201 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113226Z/episodes/BASELINE-REPORT-006/workspace/baseline-report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 202 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113226Z/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 203 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113226Z/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 204 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113226Z/episodes/JSON-REPAIR-002/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 205 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113226Z/episodes/JSON-REPAIR-002/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 206 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113226Z/episodes/PY-REPAIR-001/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 207 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113226Z/episodes/PY-REPAIR-001/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 208 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113226Z/episodes/VUE-TYPE-005/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 209 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113226Z/episodes/VUE-TYPE-005/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 210 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113226Z/negative-model-decision/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 211 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113226Z/negative-model-decision/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 212 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261107T113226Z/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 213 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T040916Z/episodes/BASELINE-REPORT-006/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 214 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T040916Z/episodes/BASELINE-REPORT-006/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 215 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T040916Z/episodes/BASELINE-REPORT-006/workspace/baseline-report.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 216 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T040916Z/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 217 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T040916Z/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 218 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T040916Z/episodes/JSON-REPAIR-002/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 219 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T040916Z/episodes/JSON-REPAIR-002/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 220 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T040916Z/episodes/PY-REPAIR-001/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 221 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T040916Z/episodes/PY-REPAIR-001/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 222 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T040916Z/episodes/VUE-TYPE-005/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 223 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T040916Z/episodes/VUE-TYPE-005/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 224 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T040916Z/negative-model-decision/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 225 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T040916Z/negative-model-decision/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 226 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T040916Z/report.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 227 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T042212Z/episodes/BASELINE-REPORT-006/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 228 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T042212Z/episodes/BASELINE-REPORT-006/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 229 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T042212Z/episodes/BASELINE-REPORT-006/workspace/baseline-report.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 230 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T042212Z/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 231 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T042212Z/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 232 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T042212Z/episodes/JSON-REPAIR-002/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 233 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T042212Z/episodes/JSON-REPAIR-002/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 234 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T042212Z/episodes/PY-REPAIR-001/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 235 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T042212Z/episodes/PY-REPAIR-001/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 236 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T042212Z/episodes/VUE-TYPE-005/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 237 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T042212Z/episodes/VUE-TYPE-005/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 238 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T042212Z/negative-model-decision/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 239 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T042212Z/negative-model-decision/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 240 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T042212Z/report.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 241 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T045737Z/episodes/BASELINE-REPORT-006/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 242 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T045737Z/episodes/BASELINE-REPORT-006/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 243 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T045737Z/episodes/BASELINE-REPORT-006/workspace/baseline-report.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 244 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T045737Z/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 245 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T045737Z/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 246 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T045737Z/episodes/JSON-REPAIR-002/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 247 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T045737Z/episodes/JSON-REPAIR-002/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 248 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T045737Z/episodes/PY-REPAIR-001/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 249 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T045737Z/episodes/PY-REPAIR-001/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 250 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T045737Z/episodes/VUE-TYPE-005/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 251 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T045737Z/episodes/VUE-TYPE-005/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 252 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T045737Z/negative-model-decision/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 253 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T045737Z/negative-model-decision/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 254 | `docs/design/harnessmm/04-bench/real-results/adapter-fake-20261204T045737Z/report.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 255 | `docs/design/harnessmm/04-bench/real-results/first-batch-20261107-v2/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 256 | `docs/design/harnessmm/04-bench/real-results/first-batch-20261107/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 257 | `docs/design/harnessmm/04-bench/real-results/mixed-fake-20261107/episodes/BASELINE-REPORT-006/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 258 | `docs/design/harnessmm/04-bench/real-results/mixed-fake-20261107/episodes/BASELINE-REPORT-006/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 259 | `docs/design/harnessmm/04-bench/real-results/mixed-fake-20261107/episodes/BASELINE-REPORT-006/workspace/baseline-report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 260 | `docs/design/harnessmm/04-bench/real-results/mixed-fake-20261107/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 261 | `docs/design/harnessmm/04-bench/real-results/mixed-fake-20261107/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 262 | `docs/design/harnessmm/04-bench/real-results/mixed-fake-20261107/episodes/JSON-REPAIR-002/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 263 | `docs/design/harnessmm/04-bench/real-results/mixed-fake-20261107/episodes/JSON-REPAIR-002/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 264 | `docs/design/harnessmm/04-bench/real-results/mixed-fake-20261107/episodes/PY-REPAIR-001/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 265 | `docs/design/harnessmm/04-bench/real-results/mixed-fake-20261107/episodes/PY-REPAIR-001/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 266 | `docs/design/harnessmm/04-bench/real-results/mixed-fake-20261107/episodes/RECOVERY-011/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 267 | `docs/design/harnessmm/04-bench/real-results/mixed-fake-20261107/episodes/RECOVERY-011/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 268 | `docs/design/harnessmm/04-bench/real-results/mixed-fake-20261107/episodes/VUE-TYPE-005/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 269 | `docs/design/harnessmm/04-bench/real-results/mixed-fake-20261107/episodes/VUE-TYPE-005/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 270 | `docs/design/harnessmm/04-bench/real-results/mixed-fake-20261107/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 271 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v10/episodes/RECOVERY-011/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 272 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v10/episodes/RECOVERY-011/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 273 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v10/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 274 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v11/episodes/RECOVERY-011/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 275 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v11/episodes/RECOVERY-011/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 276 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v11/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 277 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v12/episodes/RECOVERY-011/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 278 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v12/episodes/RECOVERY-011/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 279 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v12/report.md` | A3-fixture | T | 0 | 0 | 0 | 2 |
| 280 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v3/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 281 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v4/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 282 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v5/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 283 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v6/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 284 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v7/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 285 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v8/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 286 | `docs/design/harnessmm/04-bench/real-results/model-free-20261107-v9/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 287 | `docs/design/harnessmm/04-bench/real-results/preflight-20261107T110859Z/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 288 | `docs/design/harnessmm/04-bench/real-results/preflight-20261107T110859Z/stream-usage/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 289 | `docs/design/harnessmm/04-bench/real-results/preflight-20261107T110859Z/stream-usage/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 290 | `docs/design/harnessmm/04-bench/real-results/preflight-20261107T111023Z/report.md` | A3-fixture | T | 0 | 0 | 0 | 0 |
| 291 | `docs/design/harnessmm/04-bench/real-results/preflight-20261107T111023Z/stream-usage/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 292 | `docs/design/harnessmm/04-bench/real-results/preflight-20261107T111023Z/stream-usage/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 293 | `docs/design/harnessmm/04-bench/real-results/real-20261204-guard/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 294 | `docs/design/harnessmm/04-bench/real-results/real-20261204-guard/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 295 | `docs/design/harnessmm/04-bench/real-results/real-20261204-guard/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 296 | `docs/design/harnessmm/04-bench/real-results/real-20261204-guard/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 297 | `docs/design/harnessmm/04-bench/real-results/real-20261204-guard/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 298 | `docs/design/harnessmm/04-bench/real-results/real-20261204-guard/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 299 | `docs/design/harnessmm/04-bench/real-results/real-20261204-guard/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 300 | `docs/design/harnessmm/04-bench/real-results/real-20261204-guard/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 301 | `docs/design/harnessmm/04-bench/real-results/real-20261204-guard/episodes/JSON-REPAIR-002/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 302 | `docs/design/harnessmm/04-bench/real-results/real-20261204-guard/episodes/JSON-REPAIR-002/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 303 | `docs/design/harnessmm/04-bench/real-results/real-20261204-guard/report.md` | A3-fixture | U | 0 | 0 | 0 | 1 |
| 304 | `docs/design/harnessmm/04-bench/real-results/real-20261204-llama1b-fix/episodes/JSON-REPAIR-002/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 305 | `docs/design/harnessmm/04-bench/real-results/real-20261204-llama1b-fix/episodes/JSON-REPAIR-002/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 306 | `docs/design/harnessmm/04-bench/real-results/real-20261204-llama1b-fix/report.md` | A3-fixture | U | 0 | 0 | 0 | 1 |
| 307 | `docs/design/harnessmm/04-bench/real-results/real-20261204-llama1b/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 308 | `docs/design/harnessmm/04-bench/real-results/real-20261204-llama1b/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 309 | `docs/design/harnessmm/04-bench/real-results/real-20261204-llama1b/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 310 | `docs/design/harnessmm/04-bench/real-results/real-20261204-llama1b/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 311 | `docs/design/harnessmm/04-bench/real-results/real-20261204-llama1b/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 312 | `docs/design/harnessmm/04-bench/real-results/real-20261204-llama1b/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 313 | `docs/design/harnessmm/04-bench/real-results/real-20261204-llama1b/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 314 | `docs/design/harnessmm/04-bench/real-results/real-20261204-llama1b/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 315 | `docs/design/harnessmm/04-bench/real-results/real-20261204-llama1b/episodes/JSON-REPAIR-002/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 316 | `docs/design/harnessmm/04-bench/real-results/real-20261204-llama1b/episodes/JSON-REPAIR-002/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 317 | `docs/design/harnessmm/04-bench/real-results/real-20261204-llama1b/report.md` | A3-fixture | U | 0 | 0 | 0 | 1 |
| 318 | `docs/design/harnessmm/04-bench/real-results/real-20261204-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 319 | `docs/design/harnessmm/04-bench/real-results/real-20261204-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 320 | `docs/design/harnessmm/04-bench/real-results/real-20261204-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 321 | `docs/design/harnessmm/04-bench/real-results/real-20261204-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 322 | `docs/design/harnessmm/04-bench/real-results/real-20261204-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 323 | `docs/design/harnessmm/04-bench/real-results/real-20261204-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 324 | `docs/design/harnessmm/04-bench/real-results/real-20261204-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 325 | `docs/design/harnessmm/04-bench/real-results/real-20261204-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 326 | `docs/design/harnessmm/04-bench/real-results/real-20261204-smoke/report.md` | A3-fixture | U | 0 | 0 | 0 | 2 |
| 327 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 328 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 329 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 330 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 331 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 332 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 333 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 334 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 335 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/BASELINE-REPORT-006/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 336 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/BASELINE-REPORT-006/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 337 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/BASELINE-REPORT-006/workspace/baseline-report.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 338 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 339 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 340 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 341 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 342 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 343 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 344 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 345 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 346 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 347 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 348 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 349 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 350 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 351 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 352 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 353 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 354 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 355 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 356 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/JSON-REPAIR-002/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 357 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/JSON-REPAIR-002/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 358 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 359 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 360 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 361 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 362 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 363 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 364 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 365 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 366 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/PY-REPAIR-001/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 367 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/PY-REPAIR-001/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 368 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/RECOVERY-011/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 369 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/RECOVERY-011/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 370 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 371 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 372 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 373 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 374 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 375 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 376 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 377 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 378 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/VUE-TYPE-005/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 379 | `docs/design/harnessmm/04-bench/real-results/real-budget8/episodes/VUE-TYPE-005/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 380 | `docs/design/harnessmm/04-bench/real-results/real-budget8/report.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 381 | `docs/design/harnessmm/04-bench/real-results/real-ctx-fix/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 382 | `docs/design/harnessmm/04-bench/real-results/real-ctx-fix/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 383 | `docs/design/harnessmm/04-bench/real-results/real-ctx-fix/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 384 | `docs/design/harnessmm/04-bench/real-results/real-ctx-fix/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 385 | `docs/design/harnessmm/04-bench/real-results/real-ctx-fix/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 386 | `docs/design/harnessmm/04-bench/real-results/real-ctx-fix/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 387 | `docs/design/harnessmm/04-bench/real-results/real-ctx-fix/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 388 | `docs/design/harnessmm/04-bench/real-results/real-ctx-fix/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 389 | `docs/design/harnessmm/04-bench/real-results/real-ctx-fix/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 390 | `docs/design/harnessmm/04-bench/real-results/real-ctx-fix/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 391 | `docs/design/harnessmm/04-bench/real-results/real-ctx-fix/report.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 392 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 393 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 394 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 395 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 396 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 397 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 398 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 399 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 400 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/BASELINE-REPORT-006/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 401 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/BASELINE-REPORT-006/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 402 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/BASELINE-REPORT-006/workspace/baseline-report.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 403 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 404 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 405 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 406 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 407 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 408 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 409 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 410 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 411 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 412 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 413 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 414 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 415 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 416 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 417 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 418 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 419 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 420 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 421 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/JSON-REPAIR-002/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 422 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/JSON-REPAIR-002/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 423 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 424 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 425 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 426 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 427 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 428 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 429 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 430 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 431 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/PY-REPAIR-001/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 432 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/PY-REPAIR-001/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 433 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/RECOVERY-011/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 434 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/RECOVERY-011/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 435 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 436 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 437 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 438 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 439 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 440 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 441 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 442 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 443 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-full/report.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 444 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 445 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 446 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 447 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 448 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 449 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 450 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 451 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-smoke/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 452 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-smoke/episodes/JSON-REPAIR-002/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 453 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-smoke/episodes/JSON-REPAIR-002/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 454 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-smoke/report.md` | A3-fixture | U | 0 | 0 | 0 | 1 |
| 455 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 456 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 457 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 458 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 459 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 460 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 461 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 462 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/BASELINE-REPORT-006/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 463 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/BASELINE-REPORT-006/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 464 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/BASELINE-REPORT-006/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 465 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/BASELINE-REPORT-006/workspace/baseline-report.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 466 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 467 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 468 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 469 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 470 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 471 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 472 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 473 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/CONTEXT-MISSING-012B/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 474 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 475 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/CONTEXT-MISSING-012B/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 476 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 477 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 478 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 479 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 480 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 481 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 482 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 483 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/JSON-REPAIR-002/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 484 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/JSON-REPAIR-002/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 485 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/JSON-REPAIR-002/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 486 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 487 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 488 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 489 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 490 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 491 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 492 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 493 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/PY-REPAIR-001/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 494 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/PY-REPAIR-001/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 495 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/PY-REPAIR-001/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 496 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/RECOVERY-011/workspace/.marguerite/progress.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 497 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/RECOVERY-011/workspace/.marguerite/project-memory.md` | A3-fixture | U | 0 | 0 | 0 | 3 |
| 498 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/AGENTS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 499 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/BOOTSTRAP.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 500 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/HEARTBEAT.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 501 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/IDENTITY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 502 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/MEMORY.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 503 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/SOUL.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 504 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/TOOLS.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 505 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/episodes/VUE-TYPE-005/data/pyengine-home/default/workspace/USER.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 506 | `docs/design/harnessmm/04-bench/real-results/real-deepseek-v2/report.md` | A3-fixture | U | 0 | 0 | 0 | 0 |
| 507 | `docs/design/harnessmm/04-bench/real-results/real-fixture-fix/report.md` | A3-fixture | U | 0 | 0 | 0 | 2 |

---

生成方式：附录 A/B/C 由临时脚本（%TEMP% 下，仓库外）从 md-after-docs-historical.json 机械生成后追加；只写入本报告，未触碰任何被检 .md。
