# 01 · Harness 工程与智能体循环

> 调研日期：2026-12-06（本地 GMT-8）｜方式：只读联网检索 + 只读仓库勘察｜仓库：D:/Downloads/Marguerite
> 证据标记：**✅** 本次直接抓取正文核验｜**◐** 仅二手转述（已注明出处）｜**⚠️** 未证实 / 未找到可核验来源
> 本报告是唯一交付物，调研过程未修改仓库任何既有文件。

## 1. 结论摘要

1. **「J-space」是三个不同东西，必须先消歧。** (a) Anthropic 的研究概念「global workspace / J-space」（Jacobian lens 读出的可言语内部表征）；(b) `puntorigen/skills` 的 `j-space`（本地概念图谱 + 矩阵的外部工作区）；(c) **J-Space Cognition Suite**（Skill 化的推理时控制协议）。任务描述里的「提示词加工工作流管理工具 / 让模型别走神」对应 (c)，✅ 其 README 与 13 个模块已直接核验。
2. **J-Space 的机制值得借鉴，它公布的跑分不可引用。** 机制侧（门控路由、持久账本、检查点、交付门、元认知→显式控制）有主源 ✅；但其「小模型 + harness 反超顶级模型」的宣称被第三方按 Terminal-Bench 独立复测推翻（分数不升反降、token 反而增加），作者承认数据夸张却拿不出可复现日志（◐ 雷峰网/网易 2026-08-20）。**这恰好是「harness 杠杆」叙事的反面案例，应作为本仓的反面教材写进验收纪律。**
3. **Claude Code 与 Codex 的 harness 主干一致**：agent loop = 取上下文 → 行动 → 验证结果，循环直到模型输出消息而非工具调用（✅ Claude Code 官方文档；◐ Codex 官方博客 + 二手拆解）。差别集中在**上下文治理**：Codex 走「无状态 Responses API + /responses/compact 自动压缩 + AGENTS.md 32 KiB 上限」，Claude Code 走「子代理独立上下文 + 压缩 + 子代理描述 15k token 预算」。
4. **「harness 杠杆 > 单模型能力」只在特定失败域成立。** 过程性失败（走神、遗忘、无诊断重试、过早宣布完成）可被 harness 显著缓解；**能力上限不可被 harness 替代**——J-Space 消融证据显示被移除的那 <10% 激活仍主导多步推理，Jason Wei（OpenAI CoT 发明者）亦公开否定「小模型 + 万能工具」，独立复测亦为负。结论应写成：**harness 提高的是「能力兑现率」，不是「能力本身」**。
5. **上下文工程的第一性事实：可用窗口 ≠ 标称窗口，且缓存是一等工程目标。** context rot（Chroma，18 模型 / 194,480 次调用）显示能力在窗口填满前就已衰减（◐）；真实上限必须实测（错误体探针 / 二分 / 针检索，三种实测路径均有可核验实现）；prompt cache 要求**前缀确定性**（Codex 早期因 MCP 工具枚举顺序不一致打断缓存，PR #2611 修复，◐）。
6. **开源对照给出三种可移植骨架**：Codex / opencode = 模型无关 + 确定性装配；LangGraph = 检查点 / 中断 / 恢复；OpenClaw + Octop + agent-autoloop = 网关式多入口 + 事件驱动 + 「只在需要拍板时打断人」。三者许可证均为 MIT 或 Apache-2.0，可安全借鉴。
（边界：以下判断仅覆盖本仓 `core/src/harness/`、`core/src/context/`、`core/src/model/` 三个目录的静态阅读，未运行构建或测试；不覆盖 pyengine 与 workbench。）

7. **Marguerite 的瓶颈不是「缺 harness」，而是「harness 没接线、也没有度量」。** `core/src/harness/` 已有 22 个模块（子代理隔离、钩子、路由、检查点、账本、决策守卫、评估…），`core/src/context/` 已有 20 个模块；但 `core/src/harness/mod.rs` 头部即标注 `WIRING_STATE: unwired`（截至 2026-11-25 无生产构造点），`model/prompt_cache_audit.rs` 与 `model/failure_policy.rs` 均为**灰度默认关闭**，且官方注释自认「声明面已对账、运行时生效未证实」（G6 / G8 测量缺口）。
8. **建议顺序：先接线 → 再度量 → 最后调协议。** 把已有能力接进生产路径并让每个指标有真实数据源（provider usage 字段 / 事件埋点 / 账本），再谈协议层创新。**不要复制 J-Space 的失败模式：协议先行、数据缺位、无可复现日志。**

## 2. 逐项调研

### 2.1 J-space：三个同名对象、一种「反例教训」

| 对象 | 是什么 | 仓库 / 论文 | 证据 |
|---|---|---|---|
| Anthropic「J-space」（研究概念） | 语言模型内部一小簇**可报告、可调控、可推理、可广播**的可言语表征；由 Jacobian lens（J-lens）读出；消融后流畅表达与简单事实保留，但多步推理、总结、翻译、复杂组合明显受损 | https://www.anthropic.com/research/global-workspace ✅｜https://transformer-circuits.pub/2026/workspace/index.html ✅（标题：Verbalizable Representations Form a Global Workspace in Language Models）｜https://github.com/anthropics/jacobian-lens ◐ | 论文页正文已直接核验；「五性质 / <10% 激活 / 消融效应」等细节为二手转述 ◐ |
| `puntorigen/skills` 的 `j-space` | **外部**的、持久的「心智工作区」：本地 Python + all-MiniLM-L6-v2（384 维）把主题或代码库编译成加权概念图 → 矩阵 → 思考序列顺序；可 query（扩散激活）/ prime / checkpoint / 「hypnotize」（pin 概念） | https://github.com/puntorigen/skills/blob/main/j-space/README.md ✅｜REFERENCE.md ✅｜https://marketplace.agentscli.com/items/puntorigen-skills-j-space ✅ | README 自述为「external, honest emulation」，并附「诚实边界」章节 |
| **J-Space Cognition Suite**（与任务描述一致） | 以 Skill 封装的**推理时认知控制协议**：一个路由入口 + 13 个按需模块 + references + Python 标准库控制器 + 持久账本 / 检查点 / 交付门 | https://github.com/Tiger3807861189/J-Space-Cognition-Suite ✅｜SKILL.md ✅｜modules 清单 ✅ | 主源 |

**J-Space Cognition Suite 的核心机制**（✅ 全部来自 README / SKILL.md / 模块清单 / issues）：

- **门控路由**：SKILL.md 定义 `low / medium / high / xhigh` 四档工作模式与对应执行强度（v3.6 的中文媒体描述为 fast / full / loop 三档，见 https://www.53ai.com/news/tishicijiqiao/2026081927458.html ◐）。
- **持久账本 + 检查点**：`control.py init --goal --next --level`、`note --check --by --evidence`、`resume`；目标、已验证项、待办、next 落盘，可在长任务或会话恢复时重建上下文。
- **交付门（ship）**：用 CLAIM 正则 + 覆盖范围启发式扫描交付文本，命中「声明了但没有覆盖范围」的句子即阻断（见 issue #21、#55 ✅）。
- **元认知 → 显式控制**：把模型对自身判断的置信信号转成「是否重试 / 是否检查 / 是否回退」的控制动作（◐ 媒体表述，与 SKILL.md 的 self-monitoring / markers 模块方向一致 ✅）。
- **证据边界自述**：`references/engineering-evidence.md` 明确写「Markdown 技能并不读写或放大神经激活」，并要求「用任务结果验证协议，而不是用『我感觉工作区激活了』」（✅）。
- **13 个模块**（✅ GitHub API 目录清单）：broadcast、capacity、cyber、deep-reasoning、directed-focus、empirics、epistemics、introspection、markers、orchestration、repository、self-monitoring、shorthand。
- **工程细节**：Python 3.10+ 标准库、无 pip 依赖、无后台服务；提供 `scripts/verify_suite.py` 自检、GitHub Actions CI、CITATION.cff；概念 DOI https://doi.org/10.5281/zenodo.21971181 ✅。
- **许可证**：仓库含 LICENSE（11,357 B），第三方技能索引标注 Apache-2.0；**本次未逐行核对 LICENSE 正文**，⚠️ 复用前须自行核验。

**争议与「以前为什么没拦住」**（◐ 雷峰网 / 网易 2026-08-20，https://www.163.com/dy/article/L4PE8DV005118HA4.html）：

- 宣称：DeepSeek V4 Flash + J-Space 追平 GLM-5.3，V4 Pro 超越 Claude Fable 5，速度 2.53×、token 效率 2.21×。
- 第三方（GitHub 用户 GoForceX）按项目说明独立复测 Terminal-Bench：**加入 J-Space 后分数不升反降、token 消耗明显增加、推理更慢**。
- 社区要求公开完整原始实验数据时，作者承认数据「确实夸张」，但**始终拿不出可复现的运行日志**，并**删除质疑 issue**。
- 同期 Jason Wei（OpenAI 思维链发明者）在 X 发表长文否定「小模型 + 万能工具 ≈ 顶级大模型内化能力」（◐ 经上述媒体转述，原帖本次未核验）。
- **对 Marguerite 的直接含义**：任何 harness 改进都必须自带 (1) 固定基线与可复现环境、(2) 逐次原始日志、(3) 第三方可跑的复测脚本、(4) 负面结果同样公示。这条比 J-Space 的任何协议设计都更有价值。

x.com 原帖：本次未能核验到具体帖子 URL（X 对本机请求不可直接访问），「J-space = 提示词加工工作流管理工具」这一表述目前只能追到中文媒体转述（见上）。
（本次检索命中的相关链接：https://deepseek-harness-plugin.com/zh-CN/apps/j-space-cognition-suite、https://vuink.com/post/tvguho-d-dpbz/Tiger3807861189/DeepSeek-V4-J-Space-Capability-Realization-Report、https://aitoolsreview.co.uk/insights/deepseek-v4-pro-j-space-harness、https://dsh.plus/zh/plugins/j-space-cognition-suite-v3-6、https://github.com/hoangmai39td-arch/J-Space-Cognition-Suite-V3.6/blob/HEAD/README.zh-CN.md）

### 2.2 Claude Code 的 harness 调优思路

来源：https://code.claude.com/docs/en/how-claude-code-works ✅（正文已抓取）｜https://code.claude.com/docs/en/sub-agents ✅｜https://code.claude.com/docs/en/hooks ◐（本次未取得正文）

- **定义 harness**：官方原文——「Claude Code 是模型外面那一层，提供工具并管理模型看到的上下文。**这一层就是所谓 agentic harness**」（✅）。
- **主循环三阶段**：**gather context → take action → verify results**，三阶段交织、可随时被打断；官方原文强调「主循环由两个组件驱动：推理的 models + 行动的 tools」（✅）。这与任务要回答的「验证闭环」完全一致：**验证不是附加步骤，而是循环的一个阶段**。
- **上下文管理**：
  - 压缩（compaction）：Anthropic 官方把 compaction / structured note-taking / sub-agent 架构列为长周期上下文的三大技术（◐ 二手摘要，原文 https://www.anthropic.com/research/effective-context-engineering-for-ai-agents ✅ 首页正文已核验）。
  - 服务端压缩：Anthropic Python SDK 的 tool runner 提供 `compact_before_next_turn()`，由 API 服务端做摘要后继续（◐ https://platform.claude.com/cookbook/tool-use-automatic-context-compaction）。
  - 子代理：**每个子代理跑在自己的上下文窗口**里，带自定义 system prompt、特定工具权限、独立权限，只把摘要回传主对话（✅）。子代理描述**消耗主上下文**，官方在描述总量超过 15,000 token 时于启动时告警（✅）；内置 Explore（只读、禁 Write/Edit）与 Plan 跳过 CLAUDE.md 与 git 快照以省成本（✅）；v2.1.198 起 Explore 继承主会话模型（Claude API 上以 Opus 封顶）（✅）。
- **工具调用约束**：内置子代理继承父会话权限但多数被收紧工具集；定义文件可用 `omitClaudeMd` 字段跳过 CLAUDE.md 装载（✅）。
- **钩子**：Claude Code 提供 hooks 生命周期钩子用于确定性地干预工具调用（◐ 文档页存在，具体事件列表本次未逐条核验）。
- **可借鉴点**：「按需加载的子代理 = 上下文隔离 + 权限收敛 + 成本下沉到便宜模型」这三件事一次做完，是本仓 `core/src/harness/subagent.rs`（并发闸门 / 独立预算 / sidechain 转录）方向正确的证据。
- **局限**：闭源实现、版本节奏快（v2.1.198 的行为差异即为一例），把任何具体阈值写进策略前须复核当版文档。

### 2.3 OpenAI Codex 的 harness 调优思路

来源：https://openai.com/index/unrolling-the-codex-agent-loop ✅（检索快照含正文片段；直接抓取返回站点应用壳，未能取到纯文本）｜https://github.com/openai/codex ✅（Apache-2.0，Rust，137,441★，最近推送 2026-12-06）｜二手拆解 https://diffvibe.com/articles/codex-cli-agent-loop-dissected-openai-explains-the-harness-d2661cc8 ◐｜https://developers.openai.com/cookbook/examples/gpt-5/codex_prompting_guide ✅（片段）

- **术语**：官方自述「harness」= 在用户、模型、工具之间编排交互的那一层（✅ 原文片段）。
- **循环形状**：取用户输入 → 调模型 → 执行模型请求的工具 → 回灌结果 → 循环，直到模型输出**消息**而不是工具调用；官方强调「在很多场景下，软件智能体的主要产出是它写在机器上的代码，而不是文本回复」（✅ 片段）。
- **上下文治理（Codex 的独到处）**：
  - **无状态 Responses API**：官方刻意**不使用** `previous_response_id`，让请求不依赖服务端状态，以支持零数据保留（ZDR）客户（✅ openai.com 多语种镜像同一文章；二手报道指其对应 PR #642 与 #1641 ◐）。
  - **压缩自动化**：会话变长时经 `/responses/compact` 端点自动压缩，替代早期的手工 `/compact`；由 `auto_compact_limit` 触发（◐ 二手；官方原文快照未取到该段）。
  - **AGENTS.md 聚合上限 32 KiB**（默认）（◐ 二手）。
  - **缓存纪律**：早期 MCP 集成因**工具枚举顺序不一致**破坏 prompt caching，由 PR #2611 修复（◐ 二手）。这是全篇最可移植的一条工程结论：**工具 schema 的装配必须确定序**。
- **prompting 侧**：Codex 官方指南要求用字面关键词条目、结构分组、代码块包裹、多行样本给 info string（✅ 片段）——即「工具调用约束」在提示层的落地方式。
- **可借鉴点**：把「会话状态」显式化并让请求可重放（无状态化），是任何自研 harness 做回归复现、故障复盘、缓存命中率的**前置条件**；Marguerite 若要让指标可信，需要同等能力。

### 2.4 开源对照项目

**opencode** — https://github.com/anomalyco/opencode ✅（MIT，TypeScript，231,439★，最近推送 2026-12-07）｜https://opencode.ai/docs/ ✅
- 是什么：开源编码智能体，终端 TUI / 桌面端 / Web（`opencode pair`）多形态；自称「The open source coding agent.」（✅ 仓库描述 + 文档）
- 核心机制（◐ 多为二手）：模型无关（AI SDK + Models.dev，支持数十家 provider，含本地 Ollama / LM Studio）、会话与并行多智能体、可分享会话链接、`opencode.json` 统一配置（provider / 权限 / 自定义 agent / 斜杠命令 / MCP）、`opencode run` 供 CI 使用（◐ TerminalSkills 技能卡与 Hivebook / AIWiki 条目）。
- 可借鉴点：**「配置即契约」**——provider / 权限 / 子 agent / 命令 / MCP 全在一个配置文件里，正是 Marguerite 「任何框架/协议都能跑」所需的单点旋钮。
- 局限：MIT 但无官方论文级机制说明；本仓若对标应直接读其配置 schema，而不是读二手介绍。

**OpenClaw** — https://github.com/openclaw/openclaw ✅（MIT，TypeScript，395,726★）｜https://openclaw.ai ✅｜https://docs.openclaw.ai ✅｜https://openclaw.ai/blog/introducing-openclaw ✅（改名沿革：Clawd → Moltbot → OpenClaw）
- 是什么：自托管个人智能体，跑在用户自己的机器上，通过 Discord / iMessage / Slack / Teams / Telegram / WhatsApp 等 20+ 渠道 + 原生 App 交互；单 Gateway 既可作个人实例也可作多用户共享实例，差别只在配置（✅ README）。
- 核心机制（✅ README）：**可信 Gateway + 不可信执行 + 策略由代码强制**（架构论述见 https://docs.openclaw.ai/start/why-openclaw）；**模型与智能体 harness（Claude、Codex、本地模型）都是可插拔插件**，换 harness 不动其它部分（✅）；状态、记忆、凭据留在本机（✅）；由独立 501(c)(3) 基金会托管，无付费层（✅）。
- 可借鉴点：**harness 可插拔 + 单一入口多出口**，正好回答「如何让自研智能体在任何框架/协议模型上都发挥最佳能力」——把「模型 / harness 适配」做成插件槽位，而不是散落在业务代码里的 if-else。
- 局限：未读源码；渠道型产品与 Marguerite 的开发台形态差异大，借鉴应停在「插件化 / 策略代码化」两点。

**Octo 家族（命名有歧义，需按仓库消歧）**

| 仓库 | 语言 / 许可 | 定位 | 证据 |
|---|---|---|---|
| https://github.com/TencentCloud/Octop ✅ | Python / MIT，12,963★ | 腾讯云开源的多用户 AI 助手平台：统一入口（Web / CLI / IM / 定时任务）→ Gateway → 专家 Agent + Harness → 模型 / 工具 / 记忆；控制面默认 SQLite 可选 PostgreSQL；**团队模式**：1 名主持人 Agent 统筹分解 + N 名专家 Agent 并行 | ✅ GitHub API + README 徽章；◐ 机制细节见 https://news.qq.com/rain/a/20261116A09TTK00（Octop 负责人文章，并与 DeepSeek Super-Agent 的 Router/Worker 双层架构对照） |
| https://github.com/octotools/octotools ✅ | Python / MIT，1,502★ | 「带可扩展工具的 agentic 框架」，README 的 provider 清单仍多为 TODO | ✅ GitHub API + README |
| https://github.com/open-octo/octo-agent ✅ | Go / MIT，163★ | 单二进制自托管 agent，「一个大脑，多条手臂」：skills、CLI/网页/桌面/IM/VS Code/Obsidian、浏览器控制、OS 级沙箱，可接任意兼容协议模型 | ✅ GitHub API + https://octo-agent.dev/docs ◐ |

- 可借鉴点：**「主持人 Agent + 专家 Agent」的两层分工**与 Marguerite 既有 `core/src/team/`（routing / formation / debate / dag / budget / isolation）高度同构；Octop 把「Harness 管理模型路由 / 工具 / 会话状态，Gateway 接通道，Memory 管检索」切成三块，正好可以对照 Marguerite 的 `core/src/harness/` 边界是否过宽。
- 局限：三者是产品而非机制论文；Octo 的团队模式细节来自负责人自述文章，缺独立评测。

**LangGraph** — https://github.com/langchain-ai/langgraph ✅（MIT，Python，45,916★，最近推送 2026-12-06）｜https://docs.langchain.com/oss/python/langgraph/overview ✅
- 是什么：LangChain 的**低层编排框架与运行时**：节点 + 边 + 类型化状态图，每步后落检查点。
- 核心机制（✅ 官方文档片段 + ◐ 社区文档）：**durable execution**（每 superstep 后按 thread_id 存检查点，崩溃 / 暂停 / 人工审批后可原地恢复）、**human-in-the-loop**（`interrupt()` 动态中断 + `interrupt_before/after` 静态中断，`Command` 恢复，四种模式：批准 / 拒绝 / 编辑 / 反馈）、**memory**、**time-travel 调试**。
- **可借鉴点（最硬的一条）**：*「中断点之前发生的副作用必须幂等；`interrupt()` 不能放在裸 try/except 里」*——这是自愈机制的工程前提，直接对应 Marguerite `core/src/tools/reliability.rs` 的幂等账本。
- 局限：Python 生态、与 Rust 引擎的运行时模型不同；把「图 + 检查点」整套搬进 Rust 成本高，宜只借**状态机 + 检查点 + 中断**三个概念。

**Agent Autoloop** — https://github.com/KKKKhazix/agent-autoloop ✅（MIT，TypeScript，7,186★，1,316 forks，创建于 2026-11-03，最近推送 2026-12-07）
- 是什么：把命令行智能体（Claude Code / Codex / 任何能吃提示词并打印回复的 CLI）变成**后台循环**：事件 / 定时 / webhook 触发，需要拍板时才推「卡片」给用户（飞书 / 钉钉 / 企微 / Slack / Discord / 桌面通知）。
- 核心机制（✅ README 片段）：零外部依赖内核 + 可插拔的「事件源 / Agent / 通知通道 / 上线流水线」插件；不需要 SDK、不改 Agent 源码；无后台界面，命令行看全局进展。
- 可借鉴点：**「只在需要人拍板时打断人」**是一条可以直接写进 Marguerite harness 的路由规则（对应 `core/src/plan/approval.rs` 与 `harness/quality_gate.rs`）。
- 局限：它是**调度层**而非推理层，不解决上下文压缩与验证闭环。

**Cursor 的 agent 模式** — https://cursor.com/docs/context/rules ✅｜https://cursor.com/tr/help/ai-features/agent ✅
- 是什么：Cursor 的自主执行层（Composer 的进化）：检索代码库、编辑多文件、跑终端命令、自我纠错。
- 核心机制（✅ 官方文档）：**Rules 分层**（Project / User / Team + `AGENTS.md` 替代品），且官方强调规则**不内联进提示**——「用 `@file` 之类告诉 Agent 去哪找，它需要时用自己的工具读文件；文件内容不进提示词」（✅）；即 **just-in-time 取上下文**，而不是预加载。
- 可借鉴点：把「常驻指令」与「按需拉取」彻底分开；这与 Marguerite 的 `context/prefix_plan.rs` + `project_docs.rs` 思路一致。
- 局限（◐ 第三方分析，https://alishangtian.com/article/user-d1d129a272）：「每次编辑有快照可回退」「文件编辑自动、命令执行可配置确认」等实现细节未从官方文档逐条核验，⚠️ 需另找一手来源。

### 2.5 上下文工程

**(a) 真实上下文上限的探测与自适应**

- **标称 ≠ 可用**：Chroma 2025-07 对 18 个前沿模型、194,480 次调用的研究指出，可靠性随输入增长而**渐进**下降，远早于窗口填满，且信息**摆放方式**比是否在场更重要（◐ https://www.datallmlab.com/blog/context-rot.html、https://contextwaise.com/guides/context-rot；原始研究 https://research.trychroma.com/context-rot ⚠️ 本次未直接抓取）。
- **三种实测路径**（✅ 均见可核验实现）：
  1. **报错体探针**：发一个超限请求，让服务端在错误里直接报出真实上限（例："This model's maximum context length is 1048576 tokens; the prompt has 1100031 tokens"），被拒请求不计费（✅ https://github.com/pscly/dsh-sub2api/blob/main/docs/context-windows.md，该文实测 56 个模型、24 个报出明确数字）。
  2. **二分法逼近**：在「能过 / 过不了」之间逼近，取被拒绝的最小值——**该值永远不会高估**（✅ 同上；另见 https://github.com/OnlineTechSupportBiz/context-limit-probe/）。
  3. **有效窗口探测（MECW）**：跨长度 × 深度网格做 needle-in-a-haystack，输出「最大有效上下文窗口 + 退化曲线 + 热力图」（✅ https://npmjs.com/package/ctxprobe）；另有回显法（固定模式填充 + 请求回显末段，错配即说明早期 token 被丢弃）（◐ https://www.asihub.org/t/645）。
- **对本仓的含义**：Marguerite 现有 `core/src/model/capability_matrix.rs` / `preflight.rs` / `tier.rs` 是「声明式」上限；**声明式上限不等于真实上限**，必须补一条「注册即探测」的路径，否则上下文预算账本是在给错误的分母做账。

**(b) 压缩策略（摘要 / 裁剪 / 分层）**

- Anthropic 官方三条（◐ 二手摘要，首页 ✅）：**compaction**（摘要压缩后重启窗口）、**structured note-taking**（把状态写到上下文之外）、**sub-agent 架构**（脏活在干净上下文里做，只回摘要）。
- Claude Code 的实际压缩保留「架构决策 / 未解决的 bug / 实现细节」，丢弃冗余工具输出（◐ https://claudeskillsguide.com/blog/context-engineering-memory-compaction-architecture）。
- Codex 走**服务端压缩端点**（`/responses/compact`）与 `auto_compact_limit` 自动触发（◐）。
- 分层裁剪的常见工具：中间截断（`middle_truncate`）、自动扩容（`auto_expand`）、交接（`handoff`）——**Marguerite 已有同名模块**（✅ 见 `core/src/context/` 目录：budget、budget_ledger、compaction、compaction_policy、compact_state、paging、middle_truncate、prefix_plan、prefix_guard、cache、optimize、auto_expand、handoff、continuity、pressure、session、spool、recipe、project_docs）。
- 关键风险（◐ 二手批评，nltx 摘要）：摘要有损，**丢什么会在多轮后才暴露**；子代理摘要的压缩比本身可能丢关键上下文。→ 对策是**分层保留集 + 保留项命中率**指标（见 `5）。

**(c) KV cache 命中率与提示缓存**

- Anthropic：`cache_control` 显式断点或顶层单字段**自动缓存**；**5 分钟 / 1 小时两种 TTL**；提供 **cache diagnostics** 让 API 比较相邻请求并指出提示的哪一段发生分歧（◐ 检索快照；⚠️ 本机直连 platform.claude.com 被区域限制重定向到 claude.com/app-unavailable-in-region）。
- OpenAI：自动前缀缓存，响应中给出 `cached_tokens`（◐ https://platform.openai.com/docs/guides/prompt-caching ⚠️ 本机被 Cloudflare 拦截，未直接抓取）。
- **工程含义**：命中率 = `cache_read_input_tokens / (cache_read + cache_creation + 未命中输入)`，必须按会话 × 模型分桶统计；前提是**前缀确定性**——工具 schema 枚举顺序、指令块顺序、时间戳注入都要稳定。Codex 因 MCP 工具枚举不一致打断缓存（PR #2611，◐）就是反例。
- **Marguerite 现状**：`core/src/model/prompt_cache_audit.rs` 已实现分段快照比较并产出 `CacheDiffReport{audit_verdict, audit_first_divergence, prefix_reusable}`，但**灰度默认关闭**且官方注释自认「运行时生效未证实」（✅ 仓库注释，指向 G6 / G8 测量缺口）。

**(d) 结构化输出与工具 schema 设计**

- OpenAI：**strict function calling** / Structured Outputs，用 JSON Schema 子集（`additionalProperties: false`）约束参数（⚠️ 官方页本机被 Cloudflare 拦截，未直接抓取；仅记录 URL 供复核）。
- Anthropic：tool use + `cache_control` 组合（◐ 同上限制）。
- **可核验的工程约束**：工具集合、名称、描述、参数 schema 都会进上下文，因此 (i) 工具数量与描述长度直接吃注意力预算（Claude Code 对子代理描述设 15,000 token 告警即为此，✅）；(ii) 工具枚举顺序影响缓存（◐ PR #2611）；(iii) 描述要可判优（何时用 / 何时不用），本仓 `docs/research/2026-11-07-harness-mechanism-plan.md` 已把「工具契约 lint」列为工具面机制（✅ 仓库文档）。
- 本仓已有：`core/src/tools/structured_output.rs`、`core/src/model/prompt_layout.rs`（装配顺序 + 指纹）、`core/src/model/prompt_contract.rs`（`PromptAssembly::diff()` 消费缓存审计结论）（✅）。

### 2.6 错误回退与自愈

**(a) 失败分类**（两级：传输层 vs 语义层）

- 传输层（Anthropic 语义，◐ 二手）：400 invalid_request_error（不可重试）、401 authentication_error（不可重试）、403 permission_error（不可重试）、404 not_found_error（不可重试）、413 request_too_large（不可重试）、429 rate_limit_error（可重试）、500 api_error（可重试）、529 overloaded_error（可重试，需有界指数退避）。
- 语义层（本仓已有且更严格，✅ 仓库注释）：`core/src/model/failure_policy.rs` 把失败分为**能力不足 / 上下文超限 / 策略拒绝 / 工具缺失 / 传输错误**五类，并设**类型级红线**：策略拒绝（`PolicyRefused`）**永不自动重试、永不静默吞掉**，只允许「改写为合规子任务 / 请用户澄清授权 / 如实上报」；且**不做子串嗅探**，只认精确 provider 错误码与 `finish_reason`，未知一律归 `Transport(Other)`（要求上报）。
- ⚠️ 状态：**`MARGUERITE_FEATURE_FAILURE_POLICY=1` 才视为启用（默认关闭）**；生产接线在 `core/src/tools/reliability.rs`（重试分级 + 幂等账本）。

**(b) 重试 / 退避**

- AWS Builders' Library：超时、重试、退避三件套；**只对幂等操作重试**；指数退避 + **抖动（jitter）** 避免同步重试放大故障（✅ 抓取正文：https://aws.amazon.com/builders-library/timeouts-retries-and-backoff-with-jitter/）。
- Anthropic 官方 SDK 默认对瞬态 5xx 做 2 次指数退避重试，可通过 `max_retries` 调整（◐ https://www.developersdigest.tech/errors/api/anthropic-api/529-overloaded-error）。
- 429 / 529 的退避需**有界**，并遵守 `retry-after`（◐ https://www.requesty.ai/blog/claude-api-errors）。
- 本仓 `core/src/tools/timeout_policy.rs`、`core/src/tools/reliability.rs` 已有对应物（✅ 存在性核验）。

**(c) 幂等**

- Stripe 的参考实现：客户端生成 `Idempotency-Key`；服务端在**端点执行开始后**保存首次请求的状态码与响应体；用同键重试会**返回已保存的响应（包括 500）**；键最长 255 字符、建议 V4 UUID、不得含敏感数据（✅ 直接抓取：https://docs.stripe.com/api/idempotent_requests）。
- LangGraph 的同源教训：**中断点之前的副作用必须幂等**，且 `interrupt()` 不能包在裸 `try/except` 内（◐ https://datarekha.com/agentic-ai/langgraph-hitl 与社区文档）。
- HTTP 语义层的幂等方法定义见 RFC 9110 `9.2.2（⚠️ 本次未抓取正文，属稳定标准）。
- 本仓：`core/src/tools/reliability.rs` 含幂等账本；`core/src/recovery/mod.rs` 基于 `session::rollback::SideGit`（tar + sha256）提供**命名检查点**与持久索引 `.marguerite-sidegit/<session>/recovery-index.json`（✅ 仓库注释）。

**(d) 「以前为什么没拦住」式的复发防护**

可核验的现成范式与本仓现状：
- **根因指纹 + 复发计数**：把每次失败归一为指纹（工具名 + 参数形状 + 错误类 + 前置状态），指纹在窗口内重复出现即触发不同处置（换参数 / 换工具 / 升级到人）。本仓 `core/src/harness/decision_guard.rs`、`decision_reuse.rs`、`ledger.rs`、`working_ledger.rs` 是这条线的既有骨架（✅ 存在性核验，未逐个读实现）。
- **触发前置条件要能被外部检查**：J-Space 的 `ship` 门（声明 + 覆盖范围 + 证据）就是「交付前机械拦截」的实例（✅）。
- **禁止把「不确定」当作「通过」**：本仓 `context_budget_prompt.rs` 的三级语义（常驻指引 / 临近耗尽提醒 / 已耗尽兜底，最后一级只准写检查点后结束本轮）是同类思路的模型侧版本（✅ 仓库注释）。

## 3. 横向对比表

> 成熟度列中，★ 与最近推送日期均为**本次 GitHub API 直接读取**（读取时点 2026-12-06/07）；机制列中标 ◐ 者为二手转述。

| 对象 | 核心机制 | 上下文策略 | 编排能力 | 许可证 | 成熟度 / 证据 |
|---|---|---|---|---|---|
| Claude Code | harness = 工具层 + 上下文管理；gather context → action → verify 三阶段循环；hooks 生命周期钩子 | 子代理独立上下文窗口；压缩（服务端 compaction / note-taking）；子代理描述 15k token 预算 | 子代理编排、内置 Explore/Plan、后台智能体、跨会话消息、团队 | 闭源商业产品 | 官方文档 ✅；成熟度高（版本节奏快） |
| Codex CLI | 无状态 Responses API（不用 `previous_response_id`）；工具调用循环至模型输出消息；沙箱与审批 | `/responses/compact` 自动压缩 + `auto_compact_limit`；AGENTS.md 聚合上限 32 KiB | AGENTS.md 层级、MCP、沙箱审批 | Apache-2.0（openai/codex） | 137,441★，Rust，最近推送 2026-12-06 ✅ |
| opencode | 模型无关的编码智能体，终端/桌面/Web；配置中心化 | 会话化 + 并行多智能体（细节 ◐） | 自定义 agent、斜杠命令、MCP、CI 运行（◐） | MIT | 231,439★，TypeScript，2026-12-07 ✅ |
| OpenClaw | 可信 Gateway + 不可信执行 + 策略代码化；**harness（Claude/Codex/本地模型）为可插拔插件** | 状态/记忆/凭据留本机；跨渠道会话（细节 ◐） | 多渠道 + 多用户单 Gateway | MIT | 395,726★，TypeScript，2026-12-06 ✅ |
| Octop（腾讯云） | Gateway + Harness（模型路由/工具/会话状态）+ Memory 三段式；主持人 + 专家 Agent 团队模式 | 知识库 RAG + 记忆检索；控制面 SQLite/PostgreSQL（◐） | 专家 Agent 团队、Web/CLI/IM/定时四入口 | MIT | 12,963★，Python，2026-12-06 ✅ |
| OctoTools | 可扩展工具的 agentic 框架，provider 清单多数仍为 TODO（◐） | 未核验 | 工具扩展为主 | MIT | 1,502★，Python，2026-11-14 ✅ |
| open-octo/octo-agent | 单 Go 二进制；skills + 多端 + 浏览器控制 + OS 级沙箱；接任意兼容协议模型 | 未核验 | 多端接入 | MIT | 163★，Go，2026-12-07 ✅ |
| LangGraph | 状态图 + 每步检查点 + 中断/恢复；durable execution、HITL、memory、time-travel | 状态在 checkpointer，thread_id 定位；非「上下文压缩」型 | 条件边、并行、暂停/恢复、人工审批 | MIT | 45,916★，Python，2026-12-06 ✅ |
| Agent Autoloop | 零依赖内核 + 可插拔事件/Agent/通知/流水线插件；只在需拍板时推卡片 | 不处理压缩（调度层） | 定时/事件/webhook 触发 CLI 智能体 | MIT | 7,186★，TypeScript，创建 2026-11-03 ✅ |
| Cursor Agent | Rules 分层（Project/User/Team + AGENTS.md）；just-in-time 取上下文（文件不进提示） | 规则不内联、按需读取（✅ 官方表述） | 编辑/终端/自我纠错（细节 ◐） | 闭源商业产品 | 官方文档 ✅ |
| J-Space Cognition Suite | 推理时控制协议：门控路由 + 持久账本 + 检查点 + 交付门 + 元认知→控制动作 | 账本 + resume；不做窗口内压缩 | 可选子代理协作（模块 orchestration） | Apache-2.0（索引标注，LICENSE 未逐行核对 ⚠️） | 机制 ✅；**跑分宣称被独立复测推翻 ◐** |
| puntorigen j-space | 外部概念图 + 384 维本地嵌入矩阵；扩散激活 query / prime / checkpoint | 显式外部工作区（非窗口内压缩） | 单智能体 | 未核验 ⚠️ | README ✅ |
| 边界说明 | 本行仅覆盖仓库静态阅读结论；未运行任何门禁，不覆盖运行时行为 | | | | | |

| **Marguerite（本仓）** | `core/src/harness/` 22 模块 + `core/src/context/` 20 模块 + `core/src/model/` 能力/缓存/失败策略 | context 层已覆盖 budget / compaction / paging / prefix_plan / auto_expand / handoff | team/、plan/、orchestration/、harness/subagent | 内部仓库 | **harness 层 WIRING_STATE: unwired**；缓存审计与失败策略灰度默认关（✅ 仓库注释） |

## 4. 对 Marguerite 的落地建议

### 4.1 分层架构（复用既有模块，不另起平行体系）

| 层 | 职责 | 本仓既有落点（✅ 均存在） | 缺口 |
|---|---|---|---|
| L0 协议适配 | provider / wire / BYOK 差异归一 | `model/wire.rs`、`model/provider_protocol.rs`、`model/byok.rs` | 无统一「能力画像」出口 |
| L1 能力画像 | 真实上下文上限、工具能力、思考预算、结构化输出支持度 | `model/capability_matrix.rs`、`capability_contract.rs`、`media_capability.rs`、`preflight.rs`、`tier.rs` | **上限是声明式，未做实测探测** |
| L2 上下文装配与缓存纪律 | 分段装配、指纹、缓存前缀稳定性、预算账本、压缩/裁剪/交接 | `model/prompt_layout.rs`、`prompt_contract.rs`、`prompt_cache_audit.rs`、`context/*`（20 模块） | 审计与失败策略**灰度默认关**、运行时生效未证实 |
| L3 循环与状态 | 计划—执行—验证的循环、状态、审批、中断与恢复 | `plan/{runner,checkpoint,approval}.rs`、`orchestration/*`、`harness/{checkpoint,dispatch,dispatch_contract,ledger,working_ledger,decision_guard,decision_reuse}.rs`、`recovery/mod.rs`、`session/rollback.rs` | 循环是否统一走同一入口**未在生产路径验证** |
| L4 工具契约与执行 | 工具描述/schema lint、错误码、超时、幂等、可靠性 | `tools/{builtin,structured_output,error_codes,timeout_policy,reliability,layered}.rs`、`mcp/*`、`skills/*` | 工具枚举顺序的**确定性**未作为门禁 |
| L5 编排与验证 | 子代理隔离、钩子、路由、质量门、评估、自愈 | `harness/{subagent,hooks,routing,registry,quality_gate,meta,liveness,trust,eval,evolve,distill,edg}.rs`、`team/*` | **整层未接线**（`WIRING_STATE: unwired`） |
| L6 可观测与度量 | 事件、用量归因、决策日志、缓存命中统计、失败指纹 | `events`、`observability/*`、`usage/*`、`router/decision_log.rs` | **缺「harness 指标」聚合面**（见 `5） |

### 4.2 关键接口（建议形状；全部可在本仓既有类型上实现，无需新框架）

1. `trait ModelProfile { fn effective_context(&self) -> EffectiveContext; fn tool_caps(&self) -> ToolCaps; fn structured_output(&self) -> OutputMode; }`
   → L1 单一出口；`EffectiveContext` 必须带**来源与实测时间**（声明 / 实测 / 保守下界），否则预算账本分母不可信。
2. `trait ContextAssembler { fn assemble(&self, turn: &Turn) -> Assembled; }`，`Assembled` 含 **segments + 指纹 + 首差异点 + 保留项清单**；直接复用 `prompt_layout` / `prompt_contract`。
3. `trait PrefixStability { fn diff(&self, a: &Assembled, b: &Assembled) -> CacheDiffReport; }` → 复用已有 `prompt_cache_audit`（只做诊断，不改行为，边界必须保留）。
4. `trait CompactionPolicy { fn plan(&self, usage: &UsageSnapshot) -> CompactionPlan; }` → 输出「保留集 / 丢弃集 / 交接摘要」三段；保留集必须是**机械可检**的清单（文件路径、接口签名、未决问题 ID），不是自由文本。
5. `trait FailureClassifier { fn classify(&self, e: &AgentError) -> FailureClass; fn next_action(&self, c: FailureClass, attempt: u32, fp: &RootCauseFingerprint) -> RecoveryAction; }` → 复用 `model/failure_policy`（五分类 + 策略拒绝红线）+ `model/error_taxonomy`（稳定错误码）。
6. `trait IdempotencyLedger { fn key(&self, op: &ToolOp) -> String; fn replay(&self, key: &str) -> Option<Outcome>; }` → 复用 `tools/reliability.rs`；语义对齐 Stripe（键 ≤255 字符、禁含敏感数据、重试返回首次结果）。
7. `trait VerificationGate { fn verify(&self, claim: &DeliveryClaim) -> GateVerdict; }` → 复用 `harness/quality_gate.rs`；**借鉴 J-Space 的 `ship` 门**：每条声明必须带「覆盖范围 + 证据句柄」，缺失即阻断（本仓已有 `scripts/assert-deliverables.sh` 可作证据句柄的一端）。
8. `trait EvidenceSink { fn record(&self, ev: &Evidence); }` → 统一证据落盘，使「以前为什么没拦住」可被事后检索（本仓 `observability/` 可承载）。
9. `trait RootCauseFingerprint { fn of(&self, failure: &FailureRecord) -> String; }` → 复发防护的最小充分条件：同指纹在窗口内再次出现即换处置。
10. `trait SubagentSpawn { fn spawn(&self, spec: SubagentSpec) -> SubagentHandle; }` → 统一 `harness/subagent.rs`（并发闸门 / 独立预算 / sidechain 转录）与 `team/` 的两条子代理路径。

### 4.3 优先级（先接线 → 再度量 → 后调协议）

**P0（把已有资产接进生产，并让指标有真实数据源）**
1. **打通 `WIRING_STATE: unwired`**：让网关的子代理 / 团队路径与 `Harness::run_isolated()` 共用同一入口，同时保留「会话归属 / 进度上报 / 取消信号 / scoped 注册表」语义（`harness/mod.rs` 已明确指出直接替换会丢语义）。产出：`FACADE_WIRING` 与 `scripts/check_wiring_claims.py` 同步更新，且**必须有生产构造点的实测证据**。
2. **打开并度量两个灰度开关**：`MARGUERITE_FEATURE_FAILURE_POLICY=1` 与 prompt 装配灰度（`model/prompt_contract::FEATURE_ENV`），并按分桶记录开启率与效果（当前 G6 / G8 缺口即在此）。
3. **上下文上限实测化**：注册模型时跑一次「报错体探针 + 二分」并把结果写进 `ModelProfile`；探测失败则降级为保守下界并在 UI 标注来源。
4. **缓存前缀确定性门禁**：工具 schema 枚举顺序、指令块顺序、时间戳注入位置固定；把 `prompt_cache_audit` 的 `audit_first_divergence` 作为构建期 / 运行期告警项。

**P1（把 J-Space / Codex / LangGraph 里成立的机制补成硬约束）**
5. **交付门**：借鉴 `ship` 门，把「声明 + 覆盖范围 + 证据句柄」做成 `VerificationGate` 的默认判定；本仓 `AGENTS.md` `8 的验证铁律正好是天然的覆盖范围词表来源。
6. **语义级失败分类 + 根因指纹复发防护**：策略拒绝永不自动重试（已有红线，改为默认开启）；新增指纹字典与复发计数。
7. **检查点续跑 + 幂等副作用**：中断点之前的工具调用必须幂等（LangGraph 教训）；检查点索引已具备，缺「恢复后完成率」统计。
8. **just-in-time 上下文**：把「常驻指令」与「按需拉取」分离（Cursor 规则不内联的思路），避免规则文件吃掉注意力预算。

**P2（协议层创新，留到 P0/P1 有数据之后）**
9. 元认知 → 显式控制动作（把模型置信转成「是否重试 / 是否检查」）：**必须先有 `5 的基线指标，否则无法证明有效**（J-Space 的反面教训）。
10. 上下文分层（常驻 / 会话 / 任务 / 归档）与跨窗口交接的自动保真度校验。
11. 多模型协同（不同协议 / 不同 provider 的子代理混编）在协议层的统一装配与预算分配。

## 5. 验收指标建议（可观测，非代理量）

> 每条都注明**数据来源**；凡当前无法从系统里直接取数的，明确标为「需先建埋点」。指标定义刻意避开「模型更强 / 提示更好」这类不可观测表述。

| # | 指标 | 定义 | 数据来源 | 当前可得性 |
|---|---|---|---|---|
| M1 | **前缀缓存命中率** | `cache_read_input_tokens / (cache_read + cache_creation + 未命中输入)`，按 会话 × 模型 分桶，取 P50/P95 | provider usage 字段（Anthropic `cache_read/cache_creation_input_tokens`、OpenAI `cached_tokens`） | 需接入 usage 采集（`core/src/usage/` 已有归因骨架） |
| M2 | **重复前缀浪费率** | 同一会话内「本可复用却未命中缓存」的前缀 token 数 / 总输入 token | 同 M1 + `prompt_cache_audit` 的 `audit_first_divergence` | 需先打开缓存审计灰度 |
| M3 | **上下文占用峰值分布** | 每轮有效窗口占用率（已用 / 实测上限）的 P50/P95；按模型分别统计 | `context/budget_ledger.rs` + L1 实测上限 | 需先补 L1 实测值 |
| M4 | **压缩触发率与保留项命中率** | 压缩次数 / 会话数；**压缩后固定「必须保留项集合」的命中率**（机械比对，非人工评价） | `context/compaction*.rs` + 注入的保留项探针 | 需新增保留项探针（可借鉴 J-Space 的 coverage 启发式） |
| M5 | **策略拒绝后的非合规重试次数** | `RefusedByPolicy` 之后发生的自动重试次数（**硬指标，目标恒为 0**） | `model/failure_policy.rs` + `model/error_taxonomy.rs` | 需打开 `MARGUERITE_FEATURE_FAILURE_POLICY` |
| M6 | **瞬态失败重试成功率** | 按 `ProviderErrorClass` 分桶：重试后成功率、平均重试次数、95 分位等待 | `model/error_taxonomy.rs` + `tools/reliability.rs` | 需打开失败策略灰度 |
| M7 | **幂等重复副作用事件数** | 同幂等键导致二次执行的次数（**目标恒为 0**） | `tools/reliability.rs` 幂等账本 | 模块存在，需确认生产接线 |
| M8 | **交付声明的可执行验证率** | 声明完成的交付中，实际执行了验证命令并通过的比例（对照 `scripts/assert-deliverables.sh` 口径） | `harness/quality_gate.rs` + 验证执行日志 | 需先建门禁埋点 |
| M9 | **根因复发率** | 同一 `RootCauseFingerprint` 在 30 天窗口内再次出现的比例；并统计「复发后处置升级」比例 | `harness/ledger.rs` / `working_ledger.rs` + 新增指纹字典 | 需新增指纹字典 |
| M10 | **长会话续跑成功率** | 从检查点恢复后任务最终完成的比例；以及恢复后是否重复产生副作用 | `harness/checkpoint.rs`、`recovery/mod.rs`、`session/rollback.rs` | 模块存在，需埋点 |
| M11 | **真实上下文上限探测覆盖率** | 接入模型中「有实测上限记录（含实测时间与来源）」的比例 | L1 `ModelProfile` 注册表 | 需建探测流程 |
| M12 | **无效工具调用占比** | 工具返回被归类为「无信息 / 被策略拒绝 / 参数非法」且未产生状态推进的调用占比 | `tools/error_codes.rs` + 工具结果分类 | 需新增「状态推进」判定 |

**取舍原则**（针对 J-Space 教训）：M1–M12 必须与**同一固定基线任务集**绑定，基线任务集、环境、模型版本、提示版本全部记录在案；任何 harness 改动以同一基线做 A/B，且**原始日志随结论一起归档**，否则不接受任何「能力提升」声明。

## 6. 未覆盖与待验证

1. **x.com 原帖未核验**：本次未能定位到该帖的原始 URL 或正文（X 对本机请求不可直接访问），「J-space = 提示词加工工作流管理工具」目前只能追到中文媒体转述（https://www.53ai.com/news/tishicijiqiao/2026081927458.html、https://www.163.com/dy/article/L4PE8DV005118HA4.html）。J-Space 争议中的原始 GitHub issue **据报道已被作者删除**，因此无可核验的一手 issue 链接。
2. **官方平台文档抓取受限**：`platform.claude.com`（prompt caching / API errors）与 `platform.openai.com`（function calling / prompt caching）在本机分别被**区域限制**与 **Cloudflare** 拦截，相关结论为 ◐ 检索快照或二手转述，复用前须换环境复核。
3. **Codex 细节未取一手**：`/responses/compact`、`auto_compact_limit`、AGENTS.md 32 KiB 上限、PR #642 / #1641 / #2611 的具体 diff 均为二手报道，未直接读 openai/codex 源码或 PR 页。
4. **J-Space LICENSE 未逐行核对**：仓库 LICENSE 文件存在（11,357 B）、第三方索引标注 Apache-2.0，但 SPDX 头未逐行确认。
5. **未读源码的对象**：opencode、OpenClaw、Octop、agent-autoloop、Cursor 的内部实现均未读源码，仅基于 README / 官方文档 / GitHub 元数据。
6. **Cursor 检查点与回滚机制**仅见于第三方分析文章，未从官方文档逐条核验。
7. **Chroma context rot 原始论文**（https://research.trychroma.com/context-rot）本次未直接抓取，数值（18 模型 / 194,480 次调用）来自二手转述。
8. **本仓未做实测**：本次为只读调研，未运行任何构建、测试或基准；上文所有「本仓现状」均来自源码与文档的静态阅读，标注了 `WIRING_STATE` 与灰度状态。
9. **未覆盖的主题**：多智能体通信协议细节（ACP / A2A）、MCP 工具生态治理成本、跨模型 KV cache 复用（不同 provider 之间不可直接复用）、模型自适应路由与 harness 路由的优先级冲突、成本-延迟 Pareto 的量化方法。
