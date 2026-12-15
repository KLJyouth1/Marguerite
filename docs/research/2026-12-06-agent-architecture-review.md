# Marguerite 智能体架构复核：init 核对、技能盘点与深度研究综合

> 生成日期：2026-12-06。本文件是 `/init`、`/skill-management`、`/deep-research` 三项工作的合并交付。
> **证据口径**：本文每条仓库侧结论都给出可复现的路径或命令；未实跑构建与测试（cargo / npm / pytest / verify.sh 均未运行），
> 因此本文**不构成任何「已修复 / 已通过 / 已完成」的完成声明**，只陈述「读到了什么、跑了哪些纯 Python 门禁、退出码是多少」。

## 0. 本轮实际做了什么

| 工作项 | 动作 | 证据 |
|---|---|---|
| `/init` | 只核对并补全 `AGENTS.md`（不重写） | 4 处编辑，见 §1 |
| `/skill-management` | 只读盘点三套技能树 + MCode 侧可用技能 | 见 §2 |
| `/deep-research` | 6 条主题线并行联网调研 | 子报告索引见 §3 |
| 门禁复跑 | 纯 Python 文档类门禁 | 退出码见 §1.3 |

未做的事：未修改任何源码；未提交；未运行 `verify.sh --clean --all`；研究报告中除 §4 逐条核验过的代码断言外，其余实现性结论本轮未核验。

## 1. `/init`：AGENTS.md 核对与补全

### 1.1 补进去的四处（已落盘）

1. **分册导航表补 4 行**：原导航表只列 §2–§7，遗漏了实际存在的 `docs/agents/02b-build-and-disk.md`（构建/磁盘/打包前手工检查，2026-11-12 从 §2 拆出）、
   `docs/agents/08-kickoff-contract.md`（开工契约 30 条，§8 正文引用了它却没进导航）、`docs/agents/gotchas/`（7 个按主题再分的子册）与技能源目录说明。
2. **消除自相矛盾的过期段落**：原文有两个「0. 先读这一段」标题，第二个声称「本文件约 160 KB，超过 65536 B 会被截断」。
   2026-12-06 实测 `wc -c AGENTS.md` = **17,080 字节**（编辑前），该说法对当前文件不成立。已把第二段改题为「0b. 瘦身前的历史快照（已过期，保留原文）」，并在段首写明实测值与「不要按它推断当前大小」。
3. **更正 artifacts 引用计数**：原文写「绝不要在被发布的文档里引用 `artifacts/`（实测当前 0 处引用，保持这样）」。
   实测与该说法不符：受跟踪的顶层文档中至少两处引用了 `artifacts/` —— `docs/computer-use-cli-anything.md`（本机测试日志 `artifacts/cli-anything-*.log`）与
   `docs/修复并执行学校信息采集与展示.md`（相对链接 `../artifacts/recovery-staging-2026-11-13/DesktopPet.vue`，clone 后为死链）。已把「0 处」改为实测结论并标为待修缺陷。
4. **补全 §1 仓库结构**：原 §1 只描述 8 个目录。补入根 `skills/`（运行时技能库，见 §2）与其它实测存在的顶层目录清单，并注明「用途本次未逐个核验」。

### 1.2 仍然存在、本轮未改的缺口

- §1 对 `server/`、`website/`、`bench/`、`mobile/`、`blender/`、`omnipilot/`、`mcp/`、`plugins/`、`installer/`、`third_party/`、`tools/` 等只给了目录名，**没有给职责与门禁对应关系**；
  其中 `server/` 与 `website/` 在 §8 闸门分层表里是有明确门禁的（`--server` / `--website`），值得后续补交叉引用。
- 顶层还有 `qa-*`、`outputs/`、`temp/`、`undefined/`、`node_modules/`、`target/` 等目录，是否该进 `.gitignore` 或在 §1 说明「本机产物、勿动」，本轮未评估。
- `AGENTS.md` 仍只写「工作区长期有未提交改动」；2026-12-06 实测 `git status --short` = **962 条**，文中未给量级。

### 1.3 编辑后复跑的纯 Python 门禁（本次实跑）

| 脚本 | 退出码 | 结论行 |
|---|---|---|
| `scripts/check-doc-links.py` | 0 | [PASS] 1790 relative links across 587 first-party docs all resolve (SKIPPED_GITIGNORED=7) |
| `scripts/check-gate-facts.py` | 0 | RESULT PASS dispatched=64 declarations=6 ledger == verify.sh == every document |
| `scripts/check-universal-claims.py` | 0 | [PASS] 全称断言：450 处已登记，无新增（基线 167 个文件） |
| `scripts/check-skill-manifest.py` | 0 | [PASS] 技能清单 10 个（首次编辑后曾 EXIT=1：A5 把 `docs/agents/skills` 目录下的 README 误判为技能目录，改写导航行后复跑通过） |
| `scripts/check-readme-claims.py` | 0 | [PASS] both READMEs agree on every hard fact |

**把 6 份子报告复制进 `docs/research/2026-12-06/` 之后，这张表变过一次**：

- `check-universal-claims` 一度 **EXIT=1**：子报告里共 14 处「= 100% / 全部 / 完全一致」类断言缺边界说明（多为建议验收目标值）。
  已逐条在其上下补「边界 / 不覆盖」说明（未删证据句、未改 `scripts/universal-claims-baseline.json`），复跑 **EXIT=0**。
- `check-skill-manifest` 一度 **EXIT=1**：本文引用 `docs/agents/skills` 下的 README 被 A5 误判为技能目录。已改写路径写法，复跑 **EXIT=0**。

**边界**：这 5 条只覆盖文档/台账/技能清单这一层。`--clean --all` 的 64 项里属于编译、测试、前端、Python 侧车、workbench、server 的部分**本轮一律未跑**，
因此不能由上表推出「仓库当前是绿的」。

## 2. `/skill-management`：三套技能树盘点

### 2.1 仓库里有三套同名技能树，职责不同

| 位置 | 规模（2026-12-06 实测） | 谁在用 | 是否随仓库发布 |
|---|---|---|---|
| `skills/`（根） | `git ls-files skills` = **3673** 文件，其中 **269** 个 `SKILL.md`；含 `skills/codebuddy/**` 与顶层 `*.yaml` 技能定义 | **运行时**：`core/src/agent/tool_catalog.rs` 的 `resolve_shipped_skills_dir()` 解析到 `root.join("skills")`，`scan_skills()` 全量扫描并做进程级缓存 | 是（受跟踪） |
| `docs/agents/skills/` | **10** 个 `SKILL.md` | 开发/审计流程的方法论技能**源**；由 `scripts/check-skill-manifest.py` 守门 | 是（受跟踪） |
| `.trae/skills/` | **11** 个 `SKILL.md` | 上者的本机安装副本 | 否（`.gitignore` 忽略） |

`AGENTS.md` §1 原先**完全没有提到根 `skills/`**，而它恰恰是唯一被引擎加载的那一套 —— 这是本轮 `/init` 补全中最实质的一条。

### 2.2 盘点出的四个具体缺口

1. **有一个技能只存在于本机副本**：`agent-engineering-core`（含 `references/` 下 7 个文件）只在 `.trae/skills/`，`docs/agents/skills/` 无对应源。
   换机器或新同事按 `docs/agents/skills` 目录下的 README 的安装脚本安装后**拿不到它**；`check-skill-manifest.py` 自述只扫源目录，因此这个缺口**不会被任何门禁拦下**。
2. **源与副本已漂移**：`marguerite-kickoff-contract/SKILL.md` 两处不一致 —— 源写「`--all` 条目数…2026-12-06 实测 64 项」，副本仍是「2026-12-04 实测 63 项」。
   实际加载的是副本，也就是智能体读到的是**过期数字**。其余 9 个技能逐字节一致（`cmp` 比对）。
3. **安装脚本不递归子目录**：`docs/agents/skills` 目录下的 README 给的 PowerShell 安装命令只 `Copy-Item (Join-Path $_.FullName '*.md')`，
   任何带子目录的技能（如 `references/`）不会被复制 —— 一旦把 `agent-engineering-core` 补进源目录，现有安装脚本仍然装不全。
4. **门禁不覆盖安装副本**：脚本 docstring 明确写「本检查通过不能推出本机 `.trae/skills/` 里的副本也是好的」。上面第 1、2 条正是这句话的实证。

### 2.3 MCode 侧（本次会话可见范围）

- 用户级技能目录 `C:/Users/Administrator/.minimax/skills` **不存在**，因此当前 Agent 可见的技能全部来自内置与插件（本次会话的 `<available_skills>` 列出约 45 个，含 deep-research、skill-management、code-review、plugin-* 等）。
- 仓库的 `.trae/skills/` 与 MCode 的技能体系是**两套互不相通的机制**：前者由 Trae 侧加载，后者由 MCode 运行时加载。本轮未核验 Marguerite 引擎是否会读取 MCode 技能目录。

### 2.4 建议（未执行，供决策）

- 把 `agent-engineering-core` 补进 `docs/agents/skills/`（含 `references/`），或明确记录「它是本机私有、不入库」——二选一，不要维持现状。
（边界：此处的「逐字节一致」仅指 `docs/agents/skills/` 下各技能目录与 `.trae/skills/` 对应目录；不覆盖其它安装位置，也不覆盖尚未入源的技能。）

- 把 `docs/agents/skills` 目录下的 README 的安装命令改为递归复制，并补一条「源与副本逐字节一致」的校验（现有 `stamp-skill-requires.mjs` 是否已覆盖，本轮未核验）。
- 补一次「源 ↔ 副本」漂移检查，让第 2 条这类过期数字在门禁里变红。
## 3. `/deep-research`：六条主题线

六份子报告已复制到受跟踪目录 `docs/research/2026-12-06/`（原件在 `artifacts/research-2026-12-06/`，该目录被 gitignore，故不在本文引用）。

| 子报告 | 主题 | 规模 |
|---|---|---|
| [01-harness-agent-loop.md](2026-12-06/01-harness-agent-loop.md) | harness 工程与智能体循环（J-space 消歧、Claude Code / Codex 主循环、开源对照） | 47 KB |
| [02-memory-knowledge-context.md](2026-12-06/02-memory-knowledge-context.md) | 记忆 / 知识库 / 上下文（Karpathy LLM Wiki、NotebookLM、记忆谱系与许可证） | 44 KB |
| [03-capability-benchmark.md](2026-12-06/03-capability-benchmark.md) | 七项能力对标（抓取 / 搜索 / 检索 / 长文 / 提示词 / 编排 / 信息整理） | 68 KB |
| [04-visual-video-workflow.md](2026-12-06/04-visual-video-workflow.md) | 视觉设计与视频自动化工作流（Editroom、openmotion、审美工程化） | 72 KB |
| [05-algorithms-foundations.md](2026-12-06/05-algorithms-foundations.md) | 算法与模型原理 → 哪些真正反哺产品（含 2015–2026 时间线） | 59 KB |
| [06-computer-use-deployment.md](2026-12-06/06-computer-use-deployment.md) | 电脑操控、SOP 沉淀与部署交付（Windows 隔离方案、输入注入、ADP/FDE） | 53 KB |

### 3.1 跨线综合：五条相互独立的结论

1. **瓶颈是「接线与契约」，不是缺能力或缺算法。** 三条线各自独立地落到同一处：`core/src/harness/` 有 21 个子模块却标着 `WIRING_STATE: unwired`；
   `core/src/desktop_automation/background.rs` 的判定函数零生产调用方；KB 检索的向量是特征哈希但接口与降级逻辑都在。
   换句话说，能力已经写出来了，缺的是把它们接进主链路并让指标有真实取数。
2. **记忆层没有用户级隔离。** 召回作用域只有 `RecallScope::Legacy` 与 `RecallScope::Bot(id)`（`core/src/bot/mod.rs:27`），`core/src/memory` 下检索 `user_id` 零命中。
   多用户运营时「每个用户的记忆彼此独立」目前没有代码载体 —— 这条与用户「不影响主智能体对每个用户记忆独立性」的诉求直接冲突。
3. **检索的瓶颈不是索引，是向量本身是假的。** `core/src/domain/capabilities.rs:176` 自陈：默认 256 维特征哈希离线向量，语料超过 2000 块降级为纯 BM25，未接入 cross-encoder 重排。
4. **harness 的杠杆是有条件的。** 它提高的是「能力兑现率」（治走神、遗忘、无诊断重试、过早宣布完成），不提高模型能力上限；
   01 线给出的证据是 J-Space 的消融与第三方复测：结构化工作流能改善过程，但宣称的分数量级被独立复测推翻。
5. **标杆的数字不能直接引用。** 01 线的 J-Space 跑分、用户附件里提到的 LumiMax「八项 benchmark 最高」，都属于厂商自测或被复测推翻；
   若要写进官网宣传，需要自己复现 —— 这与附件中「未找到独立复现就不能作为官网宣传依据」的要求一致。

### 3.2 许可证与不可核验项（汇总自各线 §未覆盖）

- **许可证坑**：Firecrawl / SearXNG / Plane / AppFlowy / Vikunja 为 AGPL-3.0；Remotion 超过 3 人或自动化场景需商业许可；ComfyUI 为 GPL-3.0（不可链接）；Flux dev 非商用；tldraw 生产环境需授权。
- **未能核验**：用户给的两条 x.com 帖子（x.com / twitter / r.jina.ai 三路均失败，04 线未引用其任何内容）；NotebookLM 官方帮助页（连续失败，改用检索快照并已在文中标注）；
  Sakana「Memory Layers」未找到一手来源；openmotion 星数在两个来源间冲突（9.5k vs 19k），不采信具体数字。
- **取证通道限制**：本机直连 Google / OpenAI 文档超时或 403，相关结论经读取器取证，01/03 线均已在正文标注。

## 4. 对子报告代码断言的逐条核验（本轮实做）

| 子报告断言 | 核验方法 | 结论 |
|---|---|---|
| `core/src/harness/mod.rs` 标 `WIRING_STATE: unwired`，含 21 个子模块 | 读 `core/src/harness/mod.rs` 第 1 行与 `pub mod` 列表 | **成立** |
| `background.rs` 的 `decide()` 无生产调用方 | 全仓 grep `desktop_automation::background` / `background::`，仅命中自身 | **成立**（零调用方，只有自测） |
| `ExecutionLane::HiddenDesktop` 无实现 | 全仓 grep `HiddenDesktop`，只出现在 `background.rs` 内部 | **成立** |
| `has_uia_pattern` 无生产填充器 | 读 `background.rs`：第 80 行置 false，第 99 行置 true 位于 `#[cfg(test)]` 内 | **成立** |
| 记忆层无用户级隔离 | 读 `core/src/bot/mod.rs:27` 的 `RecallScope` 枚举；`core/src/memory` 下 grep `user_id` 零命中 | **成立** |
| KB 向量是 256 维特征哈希、>2000 块降级 BM25 | 读 `core/src/domain/capabilities.rs:176` 原文 | **成立**（原文即如此自陈） |
| `kb.wiki.generate` / `kb.cards.lint` / `kb.evidence.get` / `memory.dream.*` 存在 | grep `core/src/kb/gateway.rs`、`core/src/gateway/config.rs` | **成立** |
| `core/Cargo.toml` 无 ML 运行时依赖 | grep `linfa|smartcore|candle|tch|ndarray`，唯一命中是第 55 行注释里的 “patch” | **成立** |
| 已有 `webui/src/studio/canvasWorkflow.ts`、`scripts/check-design-authority.py`、`design/tokens.json` | ls 三个路径 | **成立** |
| 设计权威基线文件在仓库根 | `find` 定位 | **需更正**：实际在 `scripts/design-authority-baseline.json` |
| 记忆楼层存在「8 层 vs 9 层」口径冲突 | grep `core/src/memory/layers.rs` 与 `docs/` | **未证实**：代码与文档一致为「7 层记忆 + 1 层经验 = 8 层」；未找到 9 层记忆的说法。存在的是另一份《十一层架构》文档，属不同主题 |

另在核验中撞见一条与记忆相关的既有缺陷记录：`docs/工作台启动界面设计与实现.md` 记载 `/chat` 的记忆楼层徽标显示「0/8 层开启」，而弹窗内 8 个开关实际全开 —— 徽标与真实状态不一致。

## 5. 建议的优先级（基于已核验事实，未执行）

**P0 · 先接线，零新依赖**

1. 接 `core/src/harness/`，让已有的指标有真实取数（01 线给出 12 项可观测指标，含缓存命中率、策略拒绝后的非合规重试数、根因复发率）。
2. 接 `desktop_automation::background::decide()`，并给 `HiddenDesktop` 补实现或改成显式拒绝 —— 目前「background=true 绝不回退前台」是设计而非强制。
3. 给记忆层加用户级作用域（与现有 bot 作用域并存），否则多用户运营会串号。
4. 同步 `.trae/skills/marguerite-kickoff-contract` 副本，让智能体读到的门禁项数与源一致（见 §2.2 第 2 条）。

**P1 · 补契约与数据**

5. KB 换真嵌入：先复跑 `recall_probe`，再去掉 2000 块降级，再上重排（05 线指出 `sqlite-vec` 的 `vec0` 只有 brute-force，PRD 里关于 ANN 的 T1 触发条件需重审）。
6. 统一答案契约 `Answer{summary, sections[], claims[{text, source_ids[]}]}`，覆盖 `web_fetch` / `web_search` / 研究管线 —— 03 线认为这是七项能力里 ROI 最高的一组。
7. 技能侧三件事：`agent-engineering-core` 补进源或明确剔除、安装脚本改递归复制、加一条「源 ↔ 副本逐字节一致」的门禁。

**P2 · 扩展既有机制**

8. 设计权威门禁加指标（对比度、栅格、对齐、留白、层级唯一性、视觉回归），复用现有棘轮基线而不是另起一套。
9. 视频模式补「模板 + 参数化 + 批量」三件套 —— `canvasWorkflow.ts` 已与 Editroom 的命令引擎同构，差距只在这三件。
10. GBDT 路由：前提是先补 `decision_log` 的结果标签与离线回放评测集；训练放 `server/`，导出决策表给 Rust 侧。

**不建议投入**（各线一致）：感知机 / SVM（概念噪音）、自训 PRM（易 reward hacking）、ANN 索引、权重侧记忆（与租户隔离相斥）、自研 CNN/ViT/MoE。

## 6. 本文档的边界

- 本文档只陈述**读到的代码**、**跑过的 5 条纯 Python 门禁退出码**与**子报告给出的来源 URL**；未运行 `verify.sh --clean --all`，未运行任何编译或测试。
- §4 之外，子报告中的实现性结论（例如「某开源项目可替代某能力」）本轮未逐条核验，按契约 R26 应在引用前再核一次。
- §5 是建议，不是已执行项；仓库未被提交，工作区原有 962 条未提交改动保持原样。

