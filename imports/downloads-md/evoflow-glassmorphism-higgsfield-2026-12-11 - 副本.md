# EvoFlow × 玻璃拟态 × Higgsfield：给 Marguerite 桌面端的调研与落地文档

> 核实时间：**2026-12-12 北京时间**（EvoFlow 仓库页抓取时间戳 2026-12-11 21:09 UTC，即北京时间 2026-12-12 05:09；截图方向 2026-12-12 核实）
> 方法：只读调研。EvoFlow 通过 GitHub 网页与 GitHub 连接器只读阅读；截图方向通过公开 web 搜索与页面文本读取。**没有克隆、下载、安装、运行任何东西，没有改动任何仓库。**
> 覆盖声明：EvoFlow 仓库有 1,343 个提交，**没有读完每一行**。实际读过的文件清单见附录 C；凡未读的部分，本文写“未核实”，不推断。
> 许可前置（全文最高优先级）：EvoFlow 是 **PolyForm Noncommercial 1.0.0，源码可见（source-available），不是 OSI 开源许可证**。个人/研究/非商业可用；**商用须书面授权（cloud@evovexai.com）**。Marguerite 是要商业化的产品，在未取得书面授权前，**只能借鉴设计思路，不得把 EvoFlow 代码复制进 Marguerite 仓库，不得基于其代码做闭源发行**。详见 §2.8 与 §4.6。
> 文档语言：简体中文。所有数字均注明来源与核实时间；凡写“未核实”即本次未找到可信原文。

---

## 1. 总览

### 1.1 EvoFlow 是什么

EvoFlow（EvovexAI/EvoFlow）是一个“进化的工作流”桌面 AI 助手：把工作流本身做成可进化的组织——智能体员工有岗位、值班、审批与汇报；跑完的经验沉淀进资产中心，下一轮少从头教。控制平面覆盖对话、Plan、Goal、任务中心、工作流与可观测性。

- 仓库：<https://github.com/EvovexAI/EvoFlow>（公开仓库，默认分支 `main`，HEAD 提交 `eee7f1e`）
- 规模（核实当时仓库页显示值，2026-12-12）：**1,343 个提交、750 Star、191 Fork、6 Watchers、100 Releases**，创建于 **2026-05-11**
- 技术栈：后端 Python（FastAPI + LangGraph）+ 桌面壳 Tauri（Rust）+ 前端 React 19 + Vite 6 + Tailwind CSS 4 + TypeScript 5.7 + Zustand + shadcn/Radix，桌面端当前版本 **1.3.78**
- 官网：<https://www.evovexai.com>；版权 © 2026 景银泰（EvovexAI）

一句话定位：**与 Marguerite 同构的竞品参照物**——同样是 Rust 核心 + Tauri 桌面端 + 网站 + App 的桌面 AI 助手，且在“多智能体组织、长任务、自我进化、技能市场”四件事上比 Marguerite 走得更远，是目前最值得对照借鉴的设计样本（只借鉴思路，不搬代码）。

### 1.2 四张截图各是什么

| 编号 | 文件 | 内容（截图可见） | 在本文中的角色 |
|---|---|---|---|
| 图 1 | `1000103691_0_tjcj.jpg` | Dashboard V35 评论区，搜索词 `glass morphism website`，70 条评论。视频帧为医疗仪表盘 “Welcome Back, Amara”（统计 1,240 / 3,860 / 42，Patient Monitor 面板）+ StatsCard 代码截图。评论：rediet（11-24）“Cocodly 生成的网站看起来都特别精致”（1 赞）；XV-VII-MMII “Code plz”（16 小时前）；Trix Glam Cosmetics “But still has the AI design”（11-20，44 赞）；JohannPRiMe “How to build?”（11-23，7 赞） | 玻璃拟态仪表盘的需求侧证据：有人求代码、有人质疑“AI 味” |
| 图 2 | `1000103692_1_0y2z.jpg` | paulcodes 的帖子（11 月 14 日可见），“一款惊艳又现代的仪表盘 UI：白色与紫色的高级配色、优雅的玻璃拟态效果、顺滑的过渡、柔和发光点缀，以及质感十足的交互元素”。仪表盘 V35：高级紫色与白色主题、玻璃拟态、高级分析仪表盘、可交互销售图表、用户与客户管理、营收与销售概况、现代仪表盘组件、顺滑悬停动画、完全响应式设计。技术栈 React.js \| CSS3 \| HTML5，标签 #Coding #javascript #techcommunity #htmlcss | 玻璃拟态仪表盘的设计样本 |
| 图 3 | `1000103688_3_7w26.jpg` | Jan Mraz \| UX UI designer 的视频帖：DaVinci Resolve 21 剪辑界面（音效列表 WHOOSH、AIR & BEDS、GLITCH & DIGITAL、TEXT & TYPING、UI & CLICKS、POP & CHIME、SPARKLE、RISER，计数器 “2,850”）+ Fable 5.2 与 Higgsfield 两个图标，文字 “Fable 5.2 + Higgsfield MCP = 🚀”，文案“在 Claude 里用 @Higgsfield AI 的 MCP 搭配 Fable 5.2 做音效”。截图可见 9569 赞、108 评论、4636 收藏、1099 分享，标注“品牌合作”，背景音乐 “Memory Reboot - VØJ & …” | Higgsfield MCP + Fable 5.2 音效工作流的来源帖 |
| 图 4 | `1000103689_4_4cta.jpg` | 图 3 帖子的评论区（搜索 `higgsfield ai`，108 条评论）。关键评论：有人问“和其它 AI 智能体相比，Claude 到底特别在哪？（真心在问）”（1 天前）；BELTRÉ \| IA+SISTEMAS（11-14，1 赞）“那些是付费的，所以我改用：不用 Higgsfield，改用 Comfy-org/comfy-mcp 和 DeepSeek-R1”；Xender512（11-16）致谢；deo（11-12，4 赞）“Why every gatekeeper use Chrome plugin called ‘rebuild swarm’ 🤔” | 免费替代路线与 “rebuild swarm” 线索的来源 |

---

## 2. EvoFlow 深研

### 2.1 整体架构：四层分离 + 双服务 + 三车道

**事实摘要**

- **四层架构，依赖单向**（上层依赖下层，下层不感知上层）：EvoPanel（桌面/Web 控制平面）→ Gateway（FastAPI 产品级 API）→ LangGraph 运行时 + Channels（IM）→ Harness（`evoflow.*`：工具/技能/记忆/子代理/沙箱/Supervisor）。工程原则：Harness/App 分离（`evoflow.*` 不得 import `app.*`）、线程隔离与原子写入、懒初始化、配置热更新（按 mtime 生效）、工具按场景渐进暴露。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/why-evoflow.md#L162-L241>
- **后端双服务 + Nginx**：Nginx（端口 2026）统一反代；`/api/langgraph/*` → LangGraph Server（2024 端口，Lead Agent、线程、流式）；其余 `/api/*` → Gateway API（8001 端口，模型、MCP、技能、记忆、上传、制品）；`/` → 前端。桌面单进程另有 Gateway **三车道**：Control / Data / Best-effort，未知 `/api/*` 默认进 DATA，Best-effort 过载时由 `TrafficLaneMiddleware` 返回 503 shedding。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/backend/README.md#L9-L216>、<https://github.com/EvovexAI/EvoFlow/blob/main/AGENTS.md#L106-L120>
- **Lead Agent 是单一入口**：`make_lead_agent(config)` 创建，动态选模型 + 中间件链 + 工具组装 + 子代理委派 + 系统提示（技能注入、记忆上下文、工作目录指引）。中间件按固定顺序执行，共 10 个（ThreadData、Uploads、Sandbox、Summarization、TodoList、Title、Memory、ViewImage、PlanGuard、Clarification，Clarification 必须最后）。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/backend/README.md#L9-L216>
- **evopanel 是 Tauri 桌面壳**：`evopanel/src-tauri/`（Rust，含 `capabilities/`、`permissions/`、`gen/schemas`、多平台 `tauri.*.conf.json`、更新签名公钥 `updater-signing.key.pub`）+ 前端 React 19 + Vite 6 + Tailwind CSS 4 + TypeScript 5.7 + Zustand + shadcn/Radix，包管理 pnpm 11，当前版本 **1.3.78**（唯一版本源是 `evopanel/VERSION`）。前端还包含 `kws-sidecar`（关键词唤醒 sidecar）、`agent-trace.html`、`voice-overlay.html`、`resource-manager.html` 等独立页面。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/evopanel/package.json#L11-L17>、<https://github.com/EvovexAI/EvoFlow/tree/main/evopanel/src-tauri>
- **docker/ 很小**：仅 `nginx/`、`provisioner/` 两个子目录与 `docker-compose.yaml`、`docker-compose-dev.yaml`；部署形态以桌面安装包为主，Docker 是开发/自托管辅助。`tools/` 也很小，仅 `avatar-studio/` 与两个浏览器诊断脚本——它不是工具生态的主目录，真正的工具在后端。
- **配置方式**：根 `config.yaml`（模型、工具、tool_groups、沙箱、技能、摘要、子代理、记忆等；`$VAR` 解析为环境变量）+ `extensions_config.json`（MCP 与技能开关，旧版兼容；运行时优先读 SQLite）。启动：`make check && make install && make dev`；依赖 Python 3.12+、Node.js 22+、uv、pnpm 9+。
- **仓库地图与依赖边界**：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/contribute/repo-map.md#L6-L54>

**与 Marguerite 的相关度：高。** Marguerite 同样是 Rust 核心 + Tauri 桌面端 + 网站 + App，四层“控制平面 / Gateway / 运行时 / Harness”分离、中间件链、Gateway 三车道隔离、配置热更新与工具渐进暴露这套分层思路可直接对照借鉴（只借鉴思路，不搬代码）。

### 2.2 Agent 体系：岗位合同 + 值班 + 交工审批 + 汇报链

**事实摘要**

- **Agent = 角色人设（SOUL）+ 工具白名单 + 技能 + 模型**。自定义 Agent 存于 `agents/{agent_code}/`（`config.yaml` + `SOUL.md`），通过 LangGraph 的 `assistant_id` 路由；非 `lead_agent` 时加载对应配置覆盖默认值。模型选择走 SQLite `evoflow_models` 表。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/agent-system.md#L45-L63>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/agent-system.md#L147-L173>
- **BOT（智能体员工）= 一份岗位合同**：系统提示词 + 工作文件夹 + 上班时间 + 交工审核 + 绑定知识库。BOT 按点自己干活、建项、写工作汇报，不等用户每句点名。产品叙事上每个 BOT 是“连续存在的人”：身份（换岗不改的本性）、独立记忆、风格与经验、上班节律。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/smart-employees.md#L4-L12>
- **两种协作通道，不可混淆**：（A）**正式交工**：结案时指定下游 handlers → 可能挂“交接审批” → 用户点“同意派发” → 系统为每个 handler 建子 Task 并 wake 下级。交工校验硬规则：同组织、禁派给自己、只能派给直属下级或同一 `reports_to` 上级下的平级，不能跳级、不能派给上级；用户在确认页改派时可指定同组织任意同事。（B）**叫醒/派发（wake）**：任意在岗同事（含同级）可互相叫醒，不校验汇报线，不走交接审批门。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/smart-employees.md#L62-L96>
- **两道人闸**：“交接审批”（同意派发，控“放不放行叫醒下一岗”，策略分 需要审核 / 有风险才审 / 无需审核 三档 × 任务风险）与“你的验收”（确认完成 / 打回重做，认不认结果）。新工作项默认直接执行，人闸重点在交工后，不在开工前。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/smart-employees.md#L240-L264>
- **BOT Task 状态机**：`pending → executing → awaiting_close`（待闭环：本岗已交工、整单等下游/验收）`→ completed`，另有 `failed`、`cancelled`；带 handlers 结案时 `completed` 会被改写为 `awaiting_close`；子单终态可 soft-wake 上游做验收/收束。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/smart-employees.md#L130-L191>
- **触发入口**：自动巡检（值班总开关 + 时间表）、“现在开始工作”、用户派发、小V 委派（一 BOT 一会话）、部门群 @ 点名、同事跨岗 wake、正式交工过门、子单回执、事件触发（如仓库事件）。
- **小V**：全局 AI 小秘书，不是某个 BOT，负责待办管理、任务派发、进度查询、结果反馈、跨 BOT 协调。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/task-center.md#L34-L54>
- **部门群聊**：同部门在编 BOT 同屏时间线；无人 `@` 时部门负责人承接；`@岗位名` 点名；派工条显示排队中 / 回答中 / 已回 / 失败；成员回复可 `@` 接力（寒暄/报到类不接力、防死循环，深度有上限）；群里后台任务终态后可能回一条“自动回执”气泡，正式验收仍在任务中心。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/dept-group-chat.md#L4-L10>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/dept-group-chat.md#L64-L82>
- **项目团队（Project Teams，工程流水线）**：6 个内置 `project-*` 子智能体——`project-architect`（方案）、`project-planner`（实现计划）、`project-implementer`（TDD 开发）、`project-reviewer`（审查）、`project-debugger`（根因分析）、`project-qa`（全量验证收尾），各绑定 superpowers 技能链；另有核心执行团队 `general-purpose` / `bash` / `claude-code`，以及媒体团队 `media-*`。串联不靠自动：主控在 `plan(steps[])` 里为每步指定 `assigned_agent` 与 `depends_on`，用户授权后由 Supervisor 按 DAG 派发；主控用 `monitor_execution_step` / `get_status` / `steer_subtask` / `interrupt_subtask` / `retry_subtask` 持续监工。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/project-team-plan-workflow.md#L132-L152>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/project-team-plan-workflow.md#L156-L210>
- **子代理（Subagent）机制**：Lead Agent 通过 `task` 工具委派；调度池与执行池各 5 个 worker；默认超时 15 分钟（900 秒，可按 Agent 覆盖）；SSE 事件 `task_started / task_running / task_completed / task_failed / task_timed_out`；内置类型含 `agent`（旧名 `general-purpose`，禁再委派防递归）、`bash`、`code-agent`、`search-worker`、`file-worker`、`knowledge-retriever/curator` 及 `media-*/finance-*/marketing-*/hf-*` 等团队型 worker。**注意：每轮最多子 Agent 数文档两处不一致——backend README 写“每轮最多 3 个”，explanation 写 5 个并以 `MAX_CONCURRENT_SUBAGENTS=5` 为准；以代码为准，本次未进一步核实。**
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/subagent-system.md#L44-L82>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/subagent-system.md#L124-L142>

**与 Marguerite 的相关度：高。** Marguerite 的“协作方舟”（个人开发者缺项目管理、半成品烂尾）正需要这套东西：岗位合同 + 值班 + 交工审批 + 汇报链 + 小V 式全局协调员，是目前调研中最值得借鉴的组织形态设计；但注意其复杂度高、状态机与审批策略需裁剪后才适合单人桌面产品。

### 2.3 Plan 与 Goal 长任务机制

**事实摘要**

- **Plan（任务规划）**：核心是“先定稿计划再授权执行”。多步骤需求在 Agent 模式下由助手自动调用 `plan` 工具落库（计划正文在**主任务表**，不是工作区里的 `plan.md`），随后输入框上方出现确认条（“计划已定稿 / 待授权开始执行 / N 个步骤”），用户点“查看计划”审阅、“开始执行”授权；授权后自动打开右侧工作流 DAG，可点节点看子任务对话与执行详情。`plan` 成功后后端按步骤同步创建/更新子任务；步骤间 `depends_on` 在上游完成后由后端自动跟进下一波；未授权时协作侧栏**故意不展示**子任务列表（避免未授权就当已开工）。另有“另存为应用”（沉淀到工作流）、“不再提示”。早期的“问答 Ask / 先计划 Plan”独立档位已下线，现只有 Agent 一种模式，Plan 由助手自动触发。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/plan-mode.md#L72-L108>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/plan-mode.md#L130-L146>
- **PlanGuard**：计划未授权前限制高副作用工具（保留读文件、澄清、`list_agents`、`plan`、调度类）；点“开始执行”后放宽。轻量会话内待办另有 TodoList（`write_todos`，中间件状态，不落库、不走确认条），与 Plan 互补。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/plan-mode.md#L164-L166>
- **Goal（目标 Agent，长程自驱）**：一次交代、后台自己规划/执行/自检/调整，按步数或时长边界自动停止。入口只在实时聊天（Composer 下方“目标”药丸）；面板极简，只填“任务目标”就能跑；运行参数默认 `max_steps=50`、`step_delay_ms=1500ms`、`retry_limit=2`、`auto_stop_minutes=0`（不限时），轮次/时长先到先停；最长可跑 7×24h；需补充信息时自动转 `waiting`（最长等 7 天，用户答复后回 `running`）；状态机 5 态：`idle → running ⇄ waiting / paused → idle`（自然结束）`/ error`；长任务上下文自动压缩（最近 10 轮完整保留，更早转摘要）；中途可暂停、补充指令、终止；结束后可推送 Markdown 总结到飞书等渠道；全部执行记录沉淀到当前会话消息流。启动前必须用户亲手点确认（对话触发时由 `propose_goal` 工具返回目标方案确认条），主智能体不会绕过确认条自行启动。**一个会话同时只允许 1 个活跃目标**。终止后可基于产物续跑（新目标加一句“基于刚才的产物继续”）。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/goal-agent.md#L124-L139>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/goal-agent.md#L143-L173>
- **四种任务能力对照**：目标 = 立即开始连续多轮、开放目标；自动化 = 到点触发单次；任务规划 = 用户确认后开始、单会话内多步；任务中心 = 创建后队列接手、跨多会话多 Agent DAG。最重组合：自动化到点启动目标，目标内再走任务规划派发子任务。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/goal-agent.md#L275-L291>
- **任务中心（#/tasks）**：两本账——“协作任务”（AI/BOT 在干、要进度、要验收或同意派发的正式账；本页**不提供手动新建入口**，由对话任务规划、BOT 值班/派发、工作流跑次、自动化触发产生）与“我的事项”（用户待办：标题、备注、处理结论、状态/优先级、截止、进度 0–100、标签、责任意向；可派发给 BOT 生成关联协作任务）。协作任务展示约八态（待办/未派发、待处理、规划中、待执行、执行中、待确认、已完成、异常、已取消）；详情页决策区：同意派发/驳回、确认完成/要求修改、重试失败步骤/重新执行；全屏工作流页 `#/workflow/:id` 看 DAG。队列运维参数：`EVOFLOW_TASK_QUEUE_ENABLED`（默认 1）、`EVOFLOW_TASK_QUEUE_TICK_SECONDS`（默认 60）、`EVOFLOW_TASK_QUEUE_MAX_CONCURRENT`（默认 3）、`EVOFLOW_TASK_QUEUE_RETRY_MAX`（默认 3）。删除不可恢复，文档建议备份 `~/.evoflow/`。**注意**：聊天里的 Goal 不经过任务中心列表。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/tasks/task-center.md#L14-L22>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/tasks/task-center.md#L448-L462>
- **自动化**：到点跑固定 Prompt 或已发布工作流；与 BOT 主动值班不同（文档多次强调不要混淆）。

**与 Marguerite 的相关度：高。** “计划先行 + 显式授权 + DAG 可视化 + 挂起/恢复/重试”正是 Marguerite 长任务最缺的一环；Goal 的“启动前必须人工确认、双边界自动停、waiting 最长 7 天、上下文压缩”四条安全设计可直接作为 Marguerite 长任务机制的验收清单。

### 2.4 自我进化：资产沉淀如何存储与复用

**事实摘要**

- **资产中心（#/assets）统一管理记忆、画像、情感、反思与经验**。核心理念：用户资产与 BOT 资产**平行独立**——一个用户拥有自己的记忆与画像；多个 BOT 各自拥有独立的记忆、情感与经验，BOT 间**不共享**彼此长期记忆；**可共享的是授权范围内的用户画像**（如“报告先给结论再讲原因”这类偏好），不是 BOT 间的工作经验。主 Agent 没有单独一套记忆，其长期记忆归用户资产。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/asset-center.md#L20-L30>
- **存储形态是本地 Markdown 文件**（AI 直接写进本地文件，用户可打开改两行，下一轮即按新内容来）：长期记忆 `memory/standing.md`、过程 `memory/episodic/`、经验 `craft/`、反思 `journal/`、情感 `profile/affect.md`、草稿 `memory/_inbox/`。Tab 结构：总览、画像（仅用户实体）、情感、记忆（长期记忆 + 过程）、经验（可晋升为自定义技能）、反思（按日）、管理（引用次数、冷资产、待整合草稿、整合/全库扫描、导入导出、“应用到…”显式拷贝）。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/asset-center.md#L170-L184>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/asset-center.md#L188-L210>
- **写入路径**：对话里说“记住……/把这套做法沉淀成经验/记一下今天的反思”，或侧栏快捷按钮（记录过程 / 沉淀经验 / 反思）；对话告一段落后系统自动整理偏好与可复用经验进对应实体资产；启动时扫未整理草稿尝试合并；长对话压缩后助手倾向用资产检索补细节而非只靠摘要。可用 `EVOFLOW_ASSET_*` 环境变量关闭（一般保持默认）。
- **记忆系统（运行时）**：异步提取、防抖合并、按需注入。`MemoryMiddleware` 在对话完成后把消息推入更新队列；按线程去重，防抖默认 120 秒（可配 1–600 秒），后台线程处理不阻塞对话；`MemoryUpdater` 调 LLM 提取上下文与离散事实（带 `confidence` 置信度，阈值默认 0.7，`max_facts` 默认 100），去重后原子写入（临时文件 + rename，或 SQLite 事务），再通知 Gateway 重载。事实分类：`preference / knowledge / context / behavior / goal`。数据结构含 `workContext / personalContext / topOfMind / facts[] / history{recentMonths, earlierContext, longTermBackground}`。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/memory-system.md#L41-L47>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/memory-system.md#L205-L231>
- **注入默认是 asset 模式**：系统提示只注入“记忆读取路径 + 长期稳定偏好（standing notes）”，完整档案由 Agent 按需通过资产工具搜索/读取（Tier-0 按需检索），避免大段记忆塞进每轮对话；旧 `legacy` 模式会把完整档案打包成 `<memory>` 标签注入，上限 `max_injection_tokens` 默认 2000（`chat_compact` 精简档 480）。另有 `consolidate`（合并相似条目、衰减陈旧记忆、GC 低置信条目）与可选外部记忆插件（`external_provider`，如 `echo`）。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/memory-system.md#L135-L141>
- **自我进化技能（`self-evolution`）**：执行任务时持续改进技能、经验笔记与智能体配置——技能步骤过时/报错就地修补（改 `skills/custom/…/SKILL.md`，改完能跑就跑一遍验证）；难缠任务/bugfix 完成后评估是否用 `assets` 写入 `[experience]`（craft）；缺能力时新建/调整自定义 Agent/技能。**安全闸**：普通 Goal 模式下主智能体不会改自己提示词/加技能，仅当显式启用 `self-evolution` 类技能时才可能发生，文档建议仅在受控实验场景启用。另有观测脚本做自我度量：`agent_self_metrics.py`（错误率/慢调用/重复踩坑/已消失）、`tool_latency_report.py`、`context_cost_report.py`（工具返回值体积 → 上下文 → TTFT 分桶）、`prompt_cache_diag.py`，以及提示词审计器 `prompt_audit.py` 与漂移守卫 `prompt_drift_guard.py`（检出退役工具名/指向不存在路径的承诺）。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/skills/public/self-evolution/SKILL.md#L9-L11>、<https://github.com/EvovexAI/EvoFlow/blob/main/skills/public/self-evolution/SKILL.md#L23-L35>、<https://github.com/EvovexAI/EvoFlow/blob/main/skills/public/self-evolution/SKILL.md#L37-L51>、<https://github.com/EvovexAI/EvoFlow/blob/main/AGENTS.md#L78-L86>
- **与知识库的区别**：资产中心存“你是谁、喜欢什么、做过什么/怎么做”（画像、记忆、过程、情感、反思、经验）；知识库存“某份材料正文”（用户选本地文件夹同步或手写笔记）。

**与 Marguerite 的相关度：高。** Marguerite 已有“超脑”与记忆方向，EvoFlow 的“本地 Markdown 资产文件 + 用户/BOT 平行隔离 + 画像授权共享 + 经验可晋升为技能 + 自我进化须显式启用”是一套可直接抄作业（指设计思路）的沉淀模型，尤其“记错了直接改文件下一轮就生效”对桌面端极友好。

### 2.5 技能与 MCP 扩展：技能目录、MCP 接入、资源市场

**事实摘要**

- **技能 = AI 的“职业能力包”**：一个目录 + 一个 `SKILL.md`（YAML frontmatter：`name`、`description` 必填；`license`、`when_to_use`、`allowed-tools`、`version/author/tags/homepage` 可选）。设计原则：声明式、按需加载、可组合。内置技能文档说法是 50+ 个；本次核实 `skills/public/` 目录列表实际显示 **85 个技能目录**（另有 `SUPERPOWERS-ATTRIBUTION.md`），覆盖数据分析、文档处理、开发编码、媒体生成等。值得注意的子集：`desktop-pet-character`（桌宠角色）、`dynamic-wallpaper`、`evoflow-plan-workflow`、`evoflow-subagent-delegation`、`self-evolution`、`skill-creator`、`skill-lint`、`find-skills`、11 个 `superpowers-*`（brainstorming、dispatching-parallel-agents、executing-plans、TDD、code-review、git-worktrees 等）、媒体类（`agnes-media-generation`、`kling-media-generation`、`wan-media-generation`、`byted-ark-seedream-skill`、`canvas-design`、`frontend-design` 等）、`android-agent`、`coding-agent`、`deep-research`、`notion`、`trello`、`sherpa-onnx-tts`。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/skill-system.md#L38-L76>、<https://github.com/EvovexAI/EvoFlow/tree/main/skills/public>
- **技能发现与加载**：扫描 `skills/public/` + `skills/custom/`，读 SQLite / EvoPanel 技能状态（`extensions_config.json` 仅旧版兼容）定启用/禁用，mtime 检测变更、无需重启即可启用/禁用；启用的技能由 `SkillsInjectionMiddleware` 以 `<skill_injection>` 消息块注入对话（单技能默认约 48,000 字符上限，超了截断提示按需读取；每个技能块带 `<location>skill:<名称></location>`，Agent 可用 `skill:` URI 读写技能目录文件、执行 `scripts/` 下脚本）。安装：API `POST /api/skills/install`（`.skill` 压缩包）解压到 `skills/custom/` 自动注册；也支持本地路径安装与从技能市场一键安装。技能启用/禁用需组织管理员权限（`PUT /api/skills/{name}`）。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/skill-system.md#L78-L104>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/skill-system.md#L158-L190>
- **三者分工（内置工具 / 技能 / 连接器 MCP）**：内置工具是框架内置函数（读文件、跑命令等本机动作，随场景渐进暴露，再在智能体编辑页做白名单，高风险项可对单个智能体关闭）；技能是“做法说明”（文件夹 + SKILL.md）；连接器是接外部服务的插件（外部进程或 HTTP 服务）。三者都挂在**智能体**上；BOT 页不能装连接器，BOT 用其绑定智能体已勾选的连接器。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/tools-mcp.md#L38-L56>
- **MCP 接入**：面板称 MCP 服务器为“连接器”，入口 设置 → 数据与资源 → 连接器（`#/settings?tab=mcp-connectors`），分“已安装 / 市场”两 Tab。类型：stdio（本机子进程，npx/uvx/可执行文件）、SSE、HTTP（Streamable HTTP）；认证：无 / 环境变量 / Header / OAuth；密钥用 `$VAR` 引用环境变量，不要写进对话。市场数据源：精选列表、官方 MCP Registry、Glama；添加时从 Registry 拉推荐配置写入本机；stdio 类添加前须看清启动命令。配置 JSON 示例与 Gateway 的 `GET/PUT /api/mcp/config` 一致；运行时优先读 SQLite，也可从 `~/.evoflow/mcp.json` 导入；改完后台重连。调用时 MCP 工具注册成 `mcp__<服务器>__<工具>` 形函数工具。诊断 CLI：`evoflow mcp list / test [服务器] / login <服务器>`（OAuth）。**限制**：当前不能按子工具屏蔽，只能整台服务器不勾选或停用；市场不能自助上架。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/tools-mcp.md#L102-L132>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/tools-mcp.md#L162-L176>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/tools-mcp.md#L288-L298>
- **资源市场 / 资源包**：技术上资源包就是组织包（根文件 `evoflow.organization.json`），一次装好“BOT + 工作流 + 技能/Agent 应用 + 知识库 + 编排关系”整套场景。入口 设置 → 数据与资源 → 资源中心（获取资源 / 已装资源 / 打包分享）。`primitives` 每个条目独立安装、独立降级（某项失败只记 warning）；安装顺序由安装器决定（知识库 → 技能 → Agent → BOT → 应用 → Agent 应用）。技能三种装法：默认复制到 `skills/custom/<name>/`（便携）、`mode: "bound"` 原地登记（改源码即生效，换机器路径会断）、市场安装始终为 copy。MCP 须打进 `primitives.mcp`，否则对方装完只看到名字、服务缺失。打包分享时疑似密钥的 env 值会清空只留键名。市场目录默认合并官方 GitHub 市场（索引 `https://raw.githubusercontent.com/EvovexAI/evoflow-resource-market/main/catalog.json`，可用 `EVOFLOW_RESOURCE_MARKET_CATALOG_URL` 覆盖）+ 自定义源；也可导入本地 zip/文件夹、从本机内网市场（`~/.evoflow/resource-market/`，`GET /api/resource-market/catalog.json`）安装；版本检测用 manifest 的 `version` 字段，一键升级按 replace 重装（保留工作区与知识库数据）；防漂移：`evoflow org drift / sync <pack目录>`。**注意区分**：资源包（场景整包）≠ 资产中心 `.evoflow-pack`（实体资产备份，只含画像/记忆/专长等 Markdown）。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/resource-packs.md#L48-L50>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/resource-packs.md#L82-L105>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/resource-packs.md#L201-L219>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/resource-packs.md#L255-L269>
- **Agent 应用（extensions）**：业务应用统一列表与平台内打开，可接工作流 / BOT / 知识库；manifest 为 `evoflow.extension.json`；安装时强制复制到 `~/.evoflow/ui-extensions/<id>/`；首次打开按 `service.setup` 自动准备环境（有 package.json 则 npm install、有 build 脚本则 npm run build、有 requirements.txt 则建 venv 装依赖）。
- **后端 Gateway 技能/MCP 路由**：<https://github.com/EvovexAI/EvoFlow/blob/main/backend/README.md#L182-L200>（`/api/skills`、`/api/skills/install`、`/api/mcp/config`）

**与 Marguerite 的相关度：高。** Marguerite 已有 office-docs 等能力包（pack）与“技能市场抽成、Pro 卖便利”的生态设想，EvoFlow 的“SKILL.md 声明式技能 + 注入上限 + copy/bound 两种安装 + 资源包整包分发 + 版本升级”是最接近、可直接对照的落地方案；`desktop-pet-character` 技能的存在也说明桌宠可做成技能化能力（与 Mallow 相关）。

### 2.6 沙箱与可观测性

**事实摘要**

- **沙箱三档**：（1）无沙箱（默认，`NoopSandboxProvider`；旧 `LocalSandboxProvider` 已移除，加载时自动迁移并打告警；宿主机 Shell 场景改用 `tools_mode=host_direct` + `terminal` 工具）——零依赖、安全性最低，Agent 可访问宿主机文件系统；（2）容器化 AIO 沙箱（`AioSandboxProvider`；macOS 优先 Apple Container、回退 Docker，其他平台 Docker；默认镜像 `all-in-one-sandbox:latest`、端口 8080、最大并发容器数 `replicas` 默认 3、超出淘汰最久未使用、容器名前缀 `evo-flow-sandbox`；支持额外挂载与环境变量注入）；（3）Provisioner 管理的 Kubernetes 沙箱（每个 `sandbox_id` 对应一个独立 Pod，`provisioner_url` 指向 provisioner 服务，需 k3s，适合生产/多租户；Docker Compose 需启用 provisioner profile）。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/sandbox-config.md#L28-L46>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/sandbox-config.md#L48-L102>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/sandbox-config.md#L120-L142>、<https://github.com/EvovexAI/EvoFlow/blob/main/backend/README.md#L119-L134>
- **虚拟路径系统**：Agent 在沙箱内用统一虚拟路径，自动映射物理路径——`/mnt/user-data/workspace|uploads|outputs/` → `backend/.evo-flow/threads/{thread_id}/user-data/…`；`/mnt/skills/` → 项目根 `skills/`。`bash` 执行时自动做路径翻译。抽象接口：`execute_command / read_file / write_file / list_dir`；工具 `bash / ls / read_file / write_file / str_replace`（`bash` 在本地 provider 下默认禁用，用 AIO 才给隔离 shell）。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/sandbox-config.md#L144-L160>
- **安全护栏（Guardrails）**：`GuardrailMiddleware` 在每次工具调用执行前做策略评估；拒绝则返回错误 ToolMessage，Agent 可见拒绝信息并调整。三种 Provider：内置 `AllowlistProvider`（按工具名黑/白名单，零依赖）、OAP 策略 Provider（基于 Open Agent Passport 开放标准，精细到命令级别，如允许 `git/npm/node`、阻止 `rm -rf / sudo / chmod 777`，护照含 capabilities/limits/status）、自定义 Provider（实现 `evaluate` / `aevaluate`）。`fail_closed` 默认 true（Provider 出错时阻断）。护栏对子代理任务同样生效。配置是全局的，差异化须自定义 Provider 按 `thread_id` / `agent_id` 区分。**注意**：文档提到开发便利行为会自动把 `terminal` 从 `denied_tools` 移除，须设 `EVOFLOW_GUARDRAILS_DENY_EXECUTE_COMMAND=1` 才能保留。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/security/guardrails.md#L62-L84>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/security/guardrails.md#L86-L158>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/security/guardrails.md#L284-L292>
- **可观测性**：Gateway 有观测路由 `GET /api/observability/gateway-requests`（路径、方法、状态、耗时、IP、脱敏后的请求/响应样本）与 `/summary`（计数、错误、延迟），底层是观测 SQLite 库；另有 `POST /api/debug/hang-diagnostics/dump` 写挂起诊断快照到 `logs/debug/hang-diagnostics/`。代码侧有 `backend/app/gateway/routers/observability.py`（本次用连接器搜索核实存在，内含 `analysis_report`、`eval_metrics`、`latency_waterfall` 三个观测子模块引用）与 `backend/packages/harness/evoflow/collab/task_observability.py`；前端有 `evopanel/src/lib/task-observability-format.js`（任务/子任务观测指标格式化为 UI 芯片）与 `#/observability` 页面（会话时间线、工具/模型、Gateway 热点）。AGENTS.md 还要求性能类改动必须报数字，并提供四个现成观测脚本。任务详情页有“进程失联”附注芯片（探测到进程不在时显示账本最近更新时间，不改主状态）。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/backend/README.md#L210-L215>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/sandbox-config.md#L200-L203>
- **线程隔离**：每个线程（thread）拥有独立目录（workspace、uploads、outputs），互不干扰；关键文件临时写入再 rename，避免半写入。

**与 Marguerite 的相关度：高。** Marguerite 桌面端让 Agent 跑代码、读写文件、调终端，沙箱分档（本机直跑 / 容器隔离 / K8s）+ 虚拟路径按线程隔离 + Guardrail 中间件（黑白名单 → OAP 命令级策略 → fail-closed）这套组合是 Marguerite 安全设计可直接参考的成熟度标杆；可观测的“任务芯片 + Gateway 请求日志 + 挂起诊断”也值得抄。

### 2.7 治理套件：多账号/SSO、费用统计、安全中心

**事实摘要**

- **多账号体系**：文档总述为“用户权限 / ACL、企业 SSO；IM 渠道多账号”。代码核实确认 SSO 是真实实现，不是空文案：`evopanel/src/pages/settings/sso.js`（文件头注释：“设置 → 企业 SSO（OIDC）；本机管理员配置 Issuer / Client ID / Secret、邮箱域限制与 JIT 开户”），字段包括启用开关、Issuer URL、Client ID、Client Secret（已配置时留空不修改）、Scopes（默认 `openid email profile`）、登录按钮文案、Subject/Email/Name Claim、允许邮箱域；回调地址为 `{origin}/api/webui/oidc/callback`；Web 与桌面客户端共用同一登录页。另有 `evopanel/src/pages/settings/users.js`（用户管理）、`login.js`（登录页注明“WebUI 远程访问 / 本机切换用户 / 企业 SSO 认证入口”，卖点含“组织账号与权限隔离、企业 SSO / 本机安全登录、会话与工作区按身份归属”）。**未核实**：ACL 的具体权限粒度、SSO 是否经端到端跑通过（只读了 sso.js 头部与登录页文案，未读后端 OIDC 实现）。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/evopanel/src/pages/settings/sso.js>（OIDC 配置页：Issuer / Client ID / Secret、邮箱域限制、JIT 开户；回调 `/api/webui/oidc/callback`）
- **费用统计**：在公开文档中只有总述级描述，未找到独立的费用统计操作指南。两处可信描述一致：“Token 与费用账本（按日 / 模型拆分）；BOT 侧也可见成本”，入口为“设置 → 使用统计 · BOT 健康面板成本”。代码搜索 `token_usage / usage_stats / cost_ledger`（英文）与“费用统计”中文的命中均只指向 README 与两篇概念文档，未定位到费用账本的具体后端模块——**费用统计的后端实现细节未核实**，只确认产品层面宣称存在按日/模型拆分的 Token 与费用账本。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/why-evoflow.md#L108-L120>
- **安全中心**：文档总述为“OS 沙箱、默认权限、终端策略、审计——高风险能力有闸”。可核实的落点有三处：（1）设置 → 安全中心可配 OS 沙箱开关、新对话默认权限与终端命令策略；（2）Guardrails 中间件（见 §2.6）；（3）沙箱分档。审计（audit log）的具体页面与字段**未核实**。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/sandbox-config.md#L200-L203>
- **运维观测**：`#/observability`（会话时间线、工具/模型、Gateway 热点）+ 任务可观测（见 §2.6）。
- **配套治理文件**：根目录有 `SECURITY.md`（安全问题私密报告，勿在公开 Issue 粘贴密钥）、`CODE_OF_CONDUCT.md`、`CONTRIBUTING.md`、`CLA.md`（贡献前须同意）、`SUPPORT.md`、`MAINTAINERS.md`、`AUTHORS.md`。

**与 Marguerite 的相关度：中。** Marguerite 现阶段是单人桌面产品，多账号/SSO 与费用账本不是当前刚需，但两处可直接借鉴：其一，SSO 用 OIDC + 邮箱域限制 + JIT 开户的最小实现形态，未来 Marguerite 上团队版/企业版时可照此做；其二，“设置 → 使用统计（按日/模型拆分）+ BOT 健康面板成本”的费用可视化位置，Marguerite 的 Pro 订阅与用量账本可参考此信息架构。费用与审计的后端细节因未核实，不建议直接写入 Marguerite 的实施计划。

### 2.8 许可与合规：LICENSE 条款要点、可借鉴与不可拿的部分

**事实摘要**

- **主许可证是 PolyForm Noncommercial License 1.0.0，不是 OSI 开源许可证**。README 与 LICENSE 原文一致：源码可见（source-available），允许个人学习、研究与非商业使用；**商业使用须书面授权**，联系 **cloud@evovexai.com**；版权所有 © 2026 景银泰（EvovexAI）。“打赏不构成商用许可”，商业合作或定制同样联系该邮箱。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/README.md#L288-L291>、<https://github.com/EvovexAI/EvoFlow/blob/main/NOTICE#L19-L25>、<https://github.com/EvovexAI/EvoFlow/blob/main/LICENSE#L5-L7>
- **LICENSE 具体条款要点**（全文 87 行，已读完）：
  - 接受条款是获得任何许可的前提，且条款既是严格义务也是全部许可的条件（Acceptance）。
  - 授予著作权许可（在许可目的内做否则侵权的事）+ 另行授予分发许可（可分发带许可的改动与新作品）+ 改动与新作品许可（可为许可目的制作改动/新作品）+ 专利许可（覆盖许可人可许可的专利权项）。
  - **Noncommercial Purposes：任何非商业目的都是许可目的**。Personal Uses 列明：为公共知识利益的研究、实验与测试，个人学习、私人娱乐、爱好项目、业余追求、宗教活动，且无预期商业应用。Noncommercial Organizations：慈善组织、教育机构、公共研究组织、公共安全或卫生组织、环保组织、政府机构的使用均为许可目的，不论资金来源。
  - Notices：向任何获得副本的人同时提供本条款或其 URL，以及 `Required Notice:` 开头的纯文本行。
  - No Other Rights：不得再许可或转让许可；不默示其他许可。
  - Patent Defense：若书面主张该软件侵犯专利，专利许可立即终止（公司主张则公司名下工作全部终止）。
  - Violations：首次书面通知违规后 32 天内完全合规并采取实际纠正措施的，许可可继续；否则立即终止。
  - No Liability：按法律允许的最大限度按“现状”提供，无任何保证，许可人不承担任何损害赔偿。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/LICENSE#L36-L48>（非商业范围）、<https://github.com/EvovexAI/EvoFlow/blob/main/LICENSE#L64-L68>（32 天纠正期）
- **第三方组件（NOTICE，全文 357 行，已读完）——哪些可按各自许可拿、哪些不能拿**：
  - **DeerFlow（MIT）**：部分内容源自/受启发于 DeerFlow，MIT 许可证副本在 `licenses/deerflow-MIT.txt`；标明 DeerFlow MIT 适用的具体文件可按 MIT 使用（但 NOTICE 原文此处表述不完整，存在措辞含糊，引用前须以文件内标注为准）。
  - **ZCode（Apache-2.0）**：vendored / 改编自 Z.ai 的 ZCode 的部分 UI、协议与服务代码，适用 Apache-2.0，路径明确列出：`evopanel/src/zcode-rpc/`、`evopanel/src/zcode-provider/`、`evopanel/src/zcode-provider-node/`、`evopanel/src/zcode-services/`、`evopanel/src/zcode-model-option-map/`、`evopanel/vendor/zcode-cua/`；按 Apache-2.0 §4(b)，这些文件是 EvoFlow 修改过的上游副本，重大修改记录在 git 历史，vendor 清单在 `evopanel/scripts/zcode-vendor-manifest.json`。**Apache-2.0 只适用于这些 ZCode 衍生部分，不改变仓库其余部分的 PolyForm 主许可，也不授予 Z.AI 商标权。**
  - **Pipecat（BSD-2-Clause）**：小V 实时语音链路依赖 Pipecat 的帧管线/打断/TTS 编排，代码在 `backend/app/gateway/speech/`；许可证副本在 `licenses/pipecat-BSD-2-Clause.txt`。
  - **安装包内捆绑的 Z.ai 官方插件**（`evoflow/plugins/bundled_official`，构建时填充、不以二进制入库）：browser-use、computer-use、node-repl-host、plugin-creator、skill-creator 为 MIT；documents、pdf、presentations、spreadsheets、image-search 为 Apache-2.0；再分发安装包时须保留本 NOTICE 与各插件包内许可证文本；不授予 Z.AI 商标权。
  - **Anthropic 品牌 Agent Skills 明确不在仓内**：曾随 `skills/public/{pdf,docx,pptx,xlsx}` 提供的 Anthropic 技能是 Anthropic 专有、不得再分发；替代品是第一方 `skills/public/pdfkit-py` 与 `md2word`，或从 SkillHub 按各自许可安装。另有三项技能（`canvas-design`、`frontend-design`、`skill-creator`）在 Apache-2.0 下保留在仓内（各含 LICENSE.txt；canvas-design 含 OFL 字体）。
  - **其他**：`evopanel/vendor/liquid-glass-theme/` 源自 Rainpomelo 的 deepseek-harness-liquid-glass-theme（MIT）；`evopanel/public/icons/` 下品牌 SVG 改编自 `@lobehub/icons-static-svg`（MIT，品牌名与 Logo 仍属各自商标权人）；GSAP 未随仓再分发（视频技能可能让用户从 CDN 加载，须按 GreenSock 自身许可使用）；CDPR/赛博朋克粉丝包素材不在仓内；Obsidian 知识库集成已从仓库移除。EvoFlow 商标（EvoFlow、EvoPanel、EvovexAI 及相关 Logo）保留。
  - **贡献治理**：贡献须先读 CONTRIBUTING.md、同意 CLA.md、遵守行为准则；安全问题按 SECURITY.md 私密报告；仓库根另有 `licenses/` 目录存放第三方许可证文本。
  - 依据：<https://github.com/EvovexAI/EvoFlow/blob/main/NOTICE#L31-L65>（DeerFlow MIT）、<https://github.com/EvovexAI/EvoFlow/blob/main/NOTICE#L67-L129>（ZCode Apache-2.0 与六条 vendored 路径）、<https://github.com/EvovexAI/EvoFlow/blob/main/NOTICE#L131-L163>（捆绑插件 MIT/Apache-2.0）、<https://github.com/EvovexAI/EvoFlow/blob/main/NOTICE#L165-L177>（Anthropic 技能不在仓内）、<https://github.com/EvovexAI/EvoFlow/blob/main/NOTICE#L289-L307>（Pipecat BSD-2-Clause）、<https://github.com/EvovexAI/EvoFlow/blob/main/NOTICE#L323-L351>（品牌图标 MIT）
- **可借鉴的设计（思路层面，不搬代码）**：四层架构与 Harness/App 分离；中间件链与 PlanGuard；BOT 岗位合同 + 值班 + 交工审批 + 汇报链；Plan 先定稿再授权 + Goal 双边界自驱；资产中心本地 Markdown + 平行隔离 + 画像授权共享；SKILL.md 声明式技能 + 注入上限 + copy/bound 安装；资源包（`evoflow.organization.json` primitives）整包分发；沙箱三档 + 虚拟路径；Guardrails 三档 Provider + fail-closed；Gateway 三车道；可观测（任务芯片 + Gateway 请求日志 + 挂起诊断）；OIDC SSO 最小实现形态；按日/模型拆分的费用账本信息架构。
- **不能直接拿的代码/资源**：EvoFlow 自有代码整体（PolyForm Noncommercial，Marguerite 是面向商业的产品化项目，商用须书面授权 cloud@evovexai.com——**在未取得书面授权前，不得把 EvoFlow 代码复制进 Marguerite 仓库，不得基于其代码做闭源发行**）；Anthropic 品牌技能（已不在仓内、不得再分发）；EvoFlow/EvoPanel/EvovexAI 商标与 Logo；Z.AI 商标；各品牌图标的商标权。**例外（可按各自许可使用的部分）**：上述明确标注的 ZCode 路径（Apache-2.0）、DeerFlow 衍生且文件内标明 MIT 的部分、Pipecat 相关依赖（BSD-2-Clause）、捆绑插件中各自标 MIT/Apache-2.0 的部分、liquid-glass-theme（MIT）、lobe-icons 改编图标（MIT）——使用这些仍须遵守各自许可证的署名/声明要求，并以文件内实际标注与 `licenses/` 目录文本为准；本次调研未逐文件核对每一处的许可证标注，落到具体文件时须再核对。
- **引用代码片段的规则**：本报告未引用任何 EvoFlow 代码片段；后续启示文档如需引用，须短小、注明出处（文件 URL + 行号）并说明仅作思路参考。

---

## 3. 截图方向深研

### 3.1 玻璃拟态仪表盘：paulcodes Dashboard V35 / Cocodly

**核实到的事实**

**paulcodes 是谁——部分核实，V35 原帖未找到**

- Instagram 账号为 **@paulcodesws**（又显示为 @nwitesmartp / PaulCodes），发前端 / UI 动效短视频与教学图文，如登录表单微交互、加载动画、前端后端科普，个人简介提及自建网站与 AI 助手服务，文案中出现过网址 `paulcodes.pro`。
  - 来源：<https://www.instagram.com/reel/DeCSbkKoulp/>、<https://www.instagram.com/reel/DdCSuM8IKNa/>、<https://www.instagram.com/p/Dfgu13lCIm9/>
- 第三方创作者名录 DevSponsors 将 @PaulCodes 列为前端短视频创作者，TikTok 账号 @techwithpaul90，粉丝约 22.3K，平均播放约 240K，所在地标注 NG（尼日利亚）。
  - 来源：<https://devsponsors.com/?niche=frontend&category=short_form_video&sort=followers&view=table>
- 另有一个 Freelancer 账号 Paul O. / @Paulcodes，自称全栈开发者，$15/小时，2021-10-09 加入，所在地显示美国。
  - 来源：<https://www.freelancer.com/u/paulcodes>
- **未核实：** 本次搜索未返回 “Dashboard V35” 这一具体帖子的原文链接，未确认它发在哪个平台（Instagram / X / Threads 均未找到对应帖）、发布时间、原帖文案全文。截图里“搜索词 glass morphism website”“评论求代码（Code plz / How to build?）”等细节，也未在公开搜索中找到对应原文。**因此不能把 V35 认定为某个已核实的公开作品，只能作为截图线索引用。** 另外，上述 Instagram 账号与 Freelancer 账号是否为同一人，本次未核实，不应直接等同。

**Cocodly 是什么——已核实为 AI 生成网站 / 应用工具**

- Cocodly 是 AI 应用构建器：用自然语言描述需求，生成落地页、网站、Web 应用、仪表盘、SaaS 产品与移动端 UI 流程，可在线预览、继续用对话 / 语音 / 可视化方式修改，发布到 Cocodly 域名或自定义域名，或导出标准代码（Next.js / React）/ 同步到 GitHub。
  - 来源：<https://medium.com/@israel111hp/cocodly-ai-turning-ideas-into-real-websites-and-apps-3498e48fa5f8>、<https://www.getsitools.com/en/tools/cocodly>、<https://cocodly.com>
- 可接生产能力：按提示需要可含登录认证、数据库、支付；集成包提及 Clerk（认证）、Neon 或 Supabase（数据库）、Stripe（支付）。
  - 来源：<https://www.getsitools.com/en/tools/cocodly>
- 成立背景仅见于 Medium 二手文章：称 2026 年 6 月由两名软件工程师创立。**该说法未在官网原文中核实，引用时须标注为二手说法。**

**Cocodly 定价——官网价已核实，但存在版本 / 命名冲突**

- 官网定价页（本次搜索抓取的官网文本）：**Core $19.99/月；Pro $49.99/月；Enterprise 定制价。** Core 与 Pro 各含 100 月度 credits（据 GetSITools 汇总）；可随时取消，充值包（top-up）不过期，通过 Polar 计费（含税另计）。
  - 来源：<https://www.cocodly.com/pricing>、<https://www.getsitools.com/en/tools/cocodly>
- **冲突未解决：** 另有多个第三方页面把档位写成 Pro $20/月（100 credits）、Max $200/月（500 credits），与官网现行 Core / Pro 命名不一致；另有页面称“无免费档”。这可能是官网改版改名，或第三方页面过期。**结论：以官网现行页 <https://www.cocodly.com/pricing> 为准，付款前须以结账页为准；不要引用 Pro $20 / Max $200 这一组数字。**
- 是否有免费试用：SourceForge 汇总页标注 Free Version / Free Trial 均为 Not Supported；另一镜像站称无免费档。**官网定价页本次抓取文本未明确写免费档，故写“未核实官网是否提供免费档”，不直接断言无免费版。**

**可复用的设计要点（通用玻璃拟态配方，非 V35 原帖参数）**

截图未提供 V35 的真实色值与 CSS，以下是公开通用配方，可作 Marguerite 桌面端参考，但**不是 V35 的实测参数**：

- **配色倾向：** 白色 + 紫色高级配色在公开示例中常见组合为紫蓝渐变 `#667eea → #764ba2`、紫色柱状图 `#8b5cf6 → #a78bfa`，配白色文字 / 浅灰次级文字。深色底常用 `#0f172a / #0b1322`，玻璃填充为白色低透明度。
  - 来源：<https://superdesign.dev/styles/glassmorphism/dashboard>、<https://www.stylekit.top/en/styles/glassmorphism>
- **玻璃拟态核心参数（多源一致）：**
  - `background: rgba(255,255,255,0.12–0.18)`（浅色玻璃）；深色玻璃为 `rgba(255,255,255,0.05–0.08)`；
  - `backdrop-filter: blur(16px)`，并加 `-webkit-backdrop-filter: blur(16px)` 兼容 Safari；常用范围 blur 12–20px，仪表盘 chrome 建议 12–16px；
  - `border: 1px solid rgba(255,255,255,0.25–0.35)`；
  - `border-radius: 16–20px`；
  - `box-shadow: 0 8px 32px rgba(0,0,0,0.1–0.37)`；
  - 可选 `saturate(160–180%)` 与顶部 1px 白色内高光增强厚度感；不支持 `backdrop-filter` 时须回退到近不透明底色（如 `rgba(255,255,255,0.85–0.88)`），否则文字不可读。
  - 来源：<https://vinish.dev/glassmorphism-using-css>、<http://namethatui.com/styles/glassmorphism>、<https://superdesign.dev/styles/glassmorphism/dashboard>
- **动效：** 公开仪表盘示例的通行做法是 Framer Motion 入场 stagger（容器内子项依次延迟约 0.08–0.1s，`opacity: 0 → 1` + `y: 20 → 0` 或 `y: 10 → 0`，时长约 0.35s），悬停时卡片轻微放大 + 阴影加深、图标 `scale-105`；数字可用 count-up（约 900–1500ms 内从 0 递增到目标值）。
  - 来源：<https://deepwiki.com/link0518/Antigravity2api/4.1-dashboard-overview>、<https://ui-incubator.com/en/catalog/about/about-numbers-animated>
- **响应式做法：** 公开示例为 4 张统计卡片的响应式网格（桌面多列、移动端折叠为单列 / 2 列），图表与数据表放在近不透明内层以保证数字清晰；侧边栏 / 顶栏 / 统计卡用玻璃，数据表与 SVG 折线图用近不透明底。
  - 来源：<https://superdesign.dev/styles/glassmorphism/dashboard>

**截图 StatsCard 代码片段说明了什么**

截图可见的代码（主智能体直接读图核实）：`framer-motion` 的 `motion.div whileHover={{y:-5}}`、`lucide-react` 图标（`ShoppingBag, Users, DollarSign, ArrowUpRight`）、类名 `glass-card p-6 rounded-2xl`、文字样式 `text-white/60`、`text-2xl font-bold text-white`、`text-emerald-400`、`ArrowUpRight size={16}`。这与公开 React 仪表盘的通行选型一致，可作如下解读（解读本身是通用技术判断，不是 V35 代码的实测）：

- `framer-motion` = 声明式动画库，负责入场 stagger、悬停与过渡；
- `lucide-react` = 图标库，StatsCard 的 `icon: LucideIcon` prop 传入 Activity / Users / BarChart3 等图标；
- `glass-card` = 自定义玻璃卡片类名，对应上述 `rgba + backdrop-filter blur + 1px 半透明白边 + 圆角 + 柔和阴影`；
- 典型 StatsCard props 为 `title / value / icon / color / bg / subtext`，属于纯展示组件，不含后端逻辑。
  - 来源：<https://deepwiki.com/link0518/Antigravity2api/4.1-dashboard-overview>、<https://gitlab.softwell.com.br/guilhermematos/qualificacaopostagens/-/blob/07adbe4dc7772b6a4159ae734dadbf961c6e5be2/Frontend/components/stats-card.tsx>、<https://21st.dev/@themeocean/components/animated-stat-cards>

**对 Marguerite 的可复用结论：** 玻璃拟态可直接复用上述通用配方（浅色玻璃 + 紫色 accent + 16px blur + stagger 入场），但**不要声称复刻了 V35 的具体色值或代码**——V35 原帖与源码均未核实到。Tauri 桌面端需注意 `backdrop-filter` 在桌面 WebView 的性能与回退，以及深色 / 浅色两套玻璃填充值。

**需求侧信号（截图可见，值得记录）：** 评论区 70 条评论中多人求代码（“Code plz”“How to build?”），说明这类仪表盘 UI 有真实的复用需求；同时有评论指出 “But still has the AI design”（11-20，44 赞），即 AI 生成的页面仍有可辨识的“AI 味”——Marguerite 若用 AI 生成 UI，必须做人工精修去“AI 味”，否则会被一眼认出。

### 3.2 Higgsfield MCP + Fable 5.2 做音效的工作流

**先纠正一个关键概念：Fable 5.2 不是音效库，也不是剪辑软件**

- **Fable 5.2 是 Anthropic 的旗舰大语言模型**，模型 ID `claude-fable-5-2`，2026-11-09 与 Mythos 5.2 一同发布，1M token 上下文、128K 最大输出，输入 / 输出为文本与图像、返回文本，本身不渲染像素也不合成声音；API 定价 $8 / 百万输入 tokens、$40 / 百万输出 tokens。
  - 来源：<https://www.macrumors.com/2026/11/09/anthropic-launches-claude-fable-5-2/>、<https://theaiengineering.com/articles/claude-fable>、<https://apimodels.app/claude-fable-5-2-prompts/blender>
- 所谓“Fable 5.2 做音效”，真实含义是：**Fable 5.2 写代码**（Three.js / Blender Python / Web Audio / numpy 等），再由代码渲染画面、用代码合成或调用外部模型生成声音；或由 Fable 5.2 在 Claude 里通过 MCP 调用 Higgsfield 生成音效。截图文案“在 Claude 里用 @Higgsfield AI 的 MCP 搭配 Fable 5.2 做音效”与此一致，但“Fable 5.2 是音效工具”的理解是错的。

**Higgsfield AI 是什么**

- Higgsfield（higgsfield.ai）是一个 AI 视频 / 图像生成平台，把 35+ 个第三方与自有模型放在一个账号与同一 credit 余额之后，包括 Kling、Google Veo、Seedance、Sora 2、Nano Banana，以及自有 Soul（图像 / 角色一致性）、Genjutsu、DoP 等；并提供 MCP、API、CLI 与 ChatGPT 插件。
  - 来源：<https://www.stork.ai/en/ai-video-generator-image-generator-by-higgsfield>、<https://bto.ai/higgsfield-ai/>、<https://higgsfield.ai/enterprise-help-center/platform/integrations>

**官方 MCP 确实存在，地址与接法已核实**

- 官方 MCP 服务器地址：**`https://mcp.higgsfield.ai/mcp`**。
- 接法（Claude 网页版 / 桌面版）：Settings → Connectors → Add custom connector，命名 Higgsfield，填入上述 URL，连接后登录 Higgsfield 授权即可；无需 API Key。Claude Code / Codex 等编码智能体走 Higgsfield CLI（`npm i -g @higgsfield/cli` + `higgsfield auth` + skills）。
- 通过 MCP 可做：图像 / 视频生成（全部模型）、放大、去背景、扩展 / 重构、Kling Motion Control、Soul 角色与参考元素，以及**音频（配音、声音克隆、配音翻译）**，并可查 credit 余额；所有经 MCP 的生成都会落到 higgsfield.ai 的 Assets 中，并标注 MCP 来源。
- **关键限制：需要有效的付费订阅才能连接智能体；经 MCP / CLI 的每一次生成都会扣 credits，无论套餐是否有“无限”权益——无限模型与免费生成仅在 higgsfield.ai 网站内有效。**
  - 来源：<https://higgsfield.ai/enterprise-help-center/platform/integrations>、<https://higgsfield.ai/creator-hub/help-center/integrations/how-do-i-connect-higgsfield-to-ai-agent>

**两者的配合：官方博客实例（可复现的完整链路）**

Higgsfield 官方博客给出了可复现的完整链路（不是截图那一条帖子，而是同一工作流的官方实例）：

- **闪电短片实例：** Fable 5.2 用 three.js + GLSL 写出 20 秒、1920×1080、60fps 的无素材影片；声音则在 Higgsfield 用 **Mirelo SFX** 生成 46 个音效（街面雨声、风声、放电噼啪、雷击、雷声、停电与灯光恢复等），在代码中按帧混音，最终混音 -14 LUFS。文案明确写“连接 Higgsfield MCP 到 Claude，它会在同一个对话里为你的影片生成每一个音效”，并要求 Claude + Fable 5.2 + 已连接的 Higgsfield MCP。
  - 来源：<https://higgsfield.ai/@higgsfield.studio/blogs/a-lightning-strike-over-a-megacity-written-entirely-in-code?from=%2Fcommunity%2Fblogs>
- **喷气机组装实例：** 配乐与音效通过 Higgsfield MCP 用 **ElevenLabs Music v2.5** 生成（trap 曲 + 零件锁定 one-shots，各做两版），最终渲染跑在 Higgsfield GPU 上。
  - 来源：<https://higgsfield.ai/@higgsfield.studio/blogs/a-931-part-jet-that-builds-itself-photoreal-3d-assembly-written-entirely-in-code>
- **另一条独立线索：** Instagram 创作者视频称 Fable 5.2 可为无声动效“用代码作曲”，生成 73 个按帧放置的声音，全程无预录采样 / 音效库；该视频为创作者自述，未经官方核实。
  - 来源：<https://www.instagram.com/reel/DgUiUkwi-5U/>

**工作流提炼（可复用）：** Fable 5.2（大脑 + 写代码）→ 在 Claude 对话里按时间轴 / 帧位写音效提示词 → Higgsfield MCP 调用 Mirelo SFX / ElevenLabs 等音频模型逐条生成 → Fable 5.2 写代码按帧混音 / 对齐 → 输出成片。**音效本身不是 Fable 生成的，是 Higgsfield 侧模型生成的；Fable 负责编排与混音代码。**

**是否付费——价格（第三方复核价，以官网结账页为准）**

- Higgsfield 订阅（多家第三方在 2026-11-10 至 12-09 间复核官网定价页，结果一致）：
  - Free $0（无月度 credits、少量模型、可能带水印）；
  - **Starter $19/月（270 credits）；Plus $59/月（1,200 credits，年付 $47/月）；Ultra $129/月（3,000 credits，年付 $99/月）。**
  - 来源：<https://www.stork.ai/en/ai-video-generator-image-generator-by-higgsfield>、<https://bto.ai/higgsfield-ai/>、<https://www.revoyant.com/product/higgsfield>
- 另有旧价冲突：Higgsfield 2026-10-24 的博客曾写 Starter $15（200 credits）、Plus $49（1,000 credits），与现价不一致。**本次未直接打开官网定价页核实，以上价格以第三方复核为准，引用时须注明来源与复核日期，付款前以结账页为准。**
- Fable 5.2 本身按 API token 计费（$8 / $40 每百万 tokens，见上），或包含在 Claude 付费套餐中使用；截图帖子评论中有人问 credits 花费，创作者回复称 Higgsfield MCP 有免费 3 天试用——**该“免费 3 天试用”说法仅见于搜索摘要中的创作者回复，未在 Higgsfield 官网原文中核实，不应作为事实引用。**

**Jan Mraz 这条帖子——部分匹配，但不能认定为同一帖**

- Jan Mraz（@janm_ux）是 UX/UI 设计师，搜索摘要显示粉丝约 380K，简介含 “Get 1% better in UX/UI in the AI era daily”。
  - 来源：<https://iqfluence.io/public/top-influencers/ux-influencers>
- 搜索到一条高度相似的帖子：DaVinci Resolve 界面 + “Fable 5.2 + Higgsfield MCP = 🚀” 字样，文案为 “Comment ‘Higgs’ for link to set up for free!”，发布于 2026-11-12，搜索摘要显示 580 赞 / 220 评论。
  - 来源：<https://www.instagram.com/reel/DfoX6DTRfwj/>
- **但截图可见为 9569 赞、108 评论，且文案是“在 Claude 里用 @Higgsfield AI 的 MCP 搭配 Fable 5.2 做音效”、标注品牌合作。** 两者点赞 / 评论数、文案均对不上。**结论：未核实截图那一条帖子的原文链接；上述链接只能作为“同作者、同主题的相似帖”，不能认定为截图原帖。** 截图所称“品牌合作”亦未在公开搜索中找到针对该帖的独立证实；搜索摘要显示该作者多条帖子均为推广性质（评论 “Higgs / Shorts / Build” 换取链接 / 折扣），评论区对演示真实性存在质疑（有评论称 “Fake, advertising Higgsfield”），但这只是评论者观点，不是事实结论。

### 3.3 免费替代路线：Comfy-org/comfy-mcp + DeepSeek-R1

**Comfy-org/comfy-mcp 仓库真实存在**

- GitHub 组织 Comfy-Org 的官方仓库列表中确有 **comfy-mcp**，简介为 “Local MCP server for ComfyUI — run your local ComfyUI from AI agents”（本地 ComfyUI 的 MCP 服务器，让 AI 智能体驱动本机 ComfyUI），语言 Python。
  - 来源：<https://www.agentsidekick.dev/products/comfy-org-comfy-mcp/>、<https://everymcp.ai/servers/io.github.Comfy-Org/comfy-mcp>、<https://kitscout.dev/p/comfyui>
- 用途（多源一致）：驱动安装在本机上的 ComfyUI，生成、监控任务、构建工作流；支持文本生图、图生图、视频、音频、3D（按另一目录页的描述）。
- 版本与活跃度：最新版 **0.11.0（2026-11-16 发布）**，最后推送 2026-12-09，首次发布 2026-11-16；安装命令为 `claude mcp add --transport stdio comfy-org-comfy-mcp -- uvx comfy-mcp@0.11.0`，需 Python 3.10+ 与本机 ComfyUI。
  - 来源：<https://www.agentsidekick.dev/products/comfy-org-comfy-mcp/>、<https://everymcp.ai/servers/io.github.Comfy-Org/comfy-mcp>
- **星数存在抓取时点差异，须注明时点：** GitHub 组织页摘要显示 391 星；AgentSidekick 称截至 2026-12-11 为 402 星、63 forks；EveryMCP 称 399 星；KitScout 称 401 星。**统一表述为“约 390–402 星（2026 年 12 月上旬各镜像抓取时点不同）”，不要写单一精确星数。**
- **注意区分：** 另有一个第三方同名项目 `mike-nott/comfy-mcp`（把自托管 ComfyUI 变成一次性私有媒体生成，内置 Qwen Image 2.1 与 MiniMax H3），与官方 Comfy-Org/comfy-mcp 不是同一个仓库，不要混淆。
  - 来源：<https://glama.ai/mcp/servers/mike-nott/comfy-mcp>
- 工具数量说法不一（有称 39 个工具、42 个工具、6 个工具），**工具数未核实**；许可证亦有页面称“未检测到”，**许可证未核实**。

**DeepSeek-R1 是什么、扮演什么角色**

- DeepSeek-R1 是 DeepSeek 的开源权重（MIT 许可）推理大模型，2025-01-20 首次发布，671B MoE、每 token 激活 37B 参数，有 1.5B–70B 蒸馏版；是**纯文本推理模型**，输入 / 输出均为文本，不生成图像、视频或音频。
  - 来源：<https://whatsthebigdata.com/ai-model/deepseek-r1/>、<https://www.geektak.com/blog/deepseek-r1-revolutionizing-ai-open-source-reasoning-models>
- API 价格（DeepSeek 官方价经多家第三方复核）：**$0.55 / 百万输入 tokens、$2.19 / 百万输出 tokens**（缓存命中输入 $0.14）；R1-0528 版本为 $0.50 / $2.15。本地用 Ollama 等自托管则不付 token 费，但需 GPU。
  - 来源：<https://whatsthebigdata.com/ai-model/deepseek-r1/>、<https://benchgecko.ai/model/deepseek-r1-0528>、<https://llmhosting.ai/models/deepseek-r1>
- **在此替代路线里的角色：** 替代的是 Claude / Fable 5.2 那个“大脑”位置——负责理解需求、规划步骤、写 ComfyUI 工作流 / 提示词、调用 comfy-mcp 驱动本机 ComfyUI。它**不是** Higgsfield 的替代品，而是与 comfy-mcp 配合的本地推理端。

**能替代 Higgsfield 的哪些能力、不能替代哪些**

| 能力 | 能否替代 | 依据 |
|---|---|---|
| 本地图像生成（文生图 / 图生图 / 放大等） | **能（有条件）**：本机 ComfyUI + 本地模型（如 Qwen Image 等）可出图，无需 Higgsfield credits | comfy-mcp 的用途描述；需本机 GPU 与模型文件 |
| 视频生成 | **部分能**：ComfyUI 有视频工作流，但模型、质量与速度取决于本机算力与所装模型，不等于 Kling / Veo / Seedance 的托管效果 | 同上；未核实具体哪个本地模型对标 Kling 3.0 / Veo 3.1 |
| 音效 / 音乐 / TTS | **不能直接替代**：comfy-mcp 本身是驱动 ComfyUI 的协议层，不自带 Mirelo SFX / ElevenLabs；须另在 ComfyUI 里装音频工作流 / 模型，或用代码合成（Web Audio / numpy） | Higgsfield MCP 的音频能力来自其托管模型；comfy-mcp 描述中未列出等价音频模型 |
| Soul 角色一致性、托管的 35+ 模型一键调用、云端渲染 | **不能替代**：这是 Higgsfield 托管服务的卖点，本地路线须自己搭模型、自己管角色参考与渲染 | 同上 |
| 成本结构 | **能省订阅费，但换来算力与搭建成本**：DeepSeek-R1 API 极便宜（$0.55/$2.19），本地自托管不付 token 费；但 ComfyUI 需本机 GPU、模型下载、调试时间 | DeepSeek 定价来源见上；ComfyUI 需本机运行见 comfy-mcp 安装要求 |

**对 Marguerite 的结论：** 该路线与 Marguerite 的“本地优先 + BYOK”方向契合，可作为**离线 / 低成本备选链路**研究：DeepSeek-R1（或其蒸馏版）做本地推理大脑 + comfy-mcp 驱动本机 ComfyUI 做图；但**不要把它写成“Higgsfield 的免费平替”**——音效、托管视频模型、角色一致性这三块没有等价免费替代，须另找方案或接受质量 / 成本折中。

### 3.4 “rebuild swarm” Chrome 插件：已核实存在，但与多智能体无关

- **真实存在，名字是 “Swarm Rebuild”**（不是 “rebuild swarm” 作为产品名；评论的说法是口语倒置）。
  - Chrome Web Store 上架，简介：“把任意页面擦成空白画布，看一群多人协作光标实时把它重建回来。” 一键擦除页面，多彩光标逐块拖出方框、打字、画边框、拉标尺，直至恢复原貌；快捷键 Alt+Shift+S，速度 1×/2×/3×，有 Tour 自动滚动模式与浏览器内生成的 Web Audio 音效。
  - 来源：<https://chromewebstore.google.com/detail/swarm-rebuild/aiphljhjngikffkplkdikhbiiaolhfeo>
- **来源与致敬：** 灵感来自 Joel Califa 的 Swarm 网站（一个随滚动自我构建的网站），README 明确致敬；新增的部分是把任意真实页面的 DOM 快照成蓝图再重建，以及扩展本身。
  - 来源：<https://futurpulse.com/swarm-rebuild-chrome-extension/>、<https://github.com/canner88/swarm-cursors>
- **版本与规模（各来源时点不同）：** 商店页摘要显示两个版本记录（1.0.1，2026-11-07 更新；1.1.0，2026-11-05 更新），评分 4.7 / 4.9（两条商店记录摘要不一致）；FuturPulse 2026-11-07 的文章称仓库约 1,715 星、仓库建于约 24 天前、商店约 9,000 用户。
  - 来源：<https://futurpulse.com/swarm-rebuild-chrome-extension/>
- **权限与隐私（据 FuturPulse 对 2026-11-07 主分支的代码检查）：** Manifest V3，权限仅 `activeTab` 与 `scripting`；当时主分支无网络请求、无存储、无远程代码。**但该检查只针对当时版本，不保证后续商店包一致。**
- **局限（README 自述）：** 只是视觉重建，不是克隆；页面自身脚本不在重建层内运行；动画在点击瞬间冻结；视频 / 画布在首屏以下会变占位符；超长页上限约 4,000 层 / 40,000px；不能在 chrome:// 页、商店页与 PDF 查看器运行。
  - 来源：<https://futurpulse.com/swarm-rebuild-chrome-extension/>、<https://github.com/canner88/swarm-cursors>

**重要澄清与未核实项**

- **它不是多智能体编排工具，也与“gatekeeper”（守门人）无关。** 所谓“swarm”是指一群动画光标的视觉效果，不是多个 AI 智能体协作。评论 “Why every gatekeeper use Chrome plugin called ‘rebuild swarm’” 没有任何公开来源佐证其“被守门人使用”的说法，**该说法未核实，应只作为一条评论原话记录，不当事实。**
- **未核实 / 存疑：**
  - 商店出现**两个不同扩展 ID**的 “Swarm Rebuild” listing（`aiphljhjngikffkplkdikhbiiaolhfeo` 与 `diaeaocnhdhbknkbfbnkjikfcgokainm`），哪一个是正版 / 当前有效，未核实；FuturPulse 亦称无法确认商店包与仓库代码是否一致、仓库无许可证、维护者不明（仓库属主 DhvanilPatel，但提交来自另一账号 chipthebot）。
  - GitHub 仓库地址存在两个变体（`DhvanilPatel/swarm-cursors` 与 `canner88/swarm-cursors`），后者自述“尚未上架商店，须手动加载”，两者关系未核实。
  - 当前最新版本号、用户数、评分，以商店实时页为准，本次只读了搜索摘要，未打开商店实时页核实。
- **对 Marguerite 的结论：** 仅可作为**动效灵感**参考——“多光标协作重建页面”的演示动画适合做官网 / 桌宠的趣味开场动效；**不要把它当成多智能体 swarm 架构的依据**，也不要在文档中写“守门人都在用”。

### 3.5 三个易错点，务必纠正

1. **Fable 5.2 ≠ 音效库 / 剪辑软件。** 它是 Anthropic 的旗舰 LLM（2026-11-09 发布，$8/$40 每百万 tokens）；音效靠 Higgsfield 侧的 Mirelo SFX / ElevenLabs 生成，Fable 负责编排与混音代码。
2. **Swarm Rebuild ≠ 多智能体 swarm。** 它是 Chrome 视觉特效扩展（一群动画光标重建页面），与多智能体编排、“守门人”无关。
3. **“源码可见” ≠ “开源”。** EvoFlow 是 PolyForm Noncommercial 1.0.0，source-available；不要在任何场合把它写成 OSI 开源项目。

---

## 4. 对 Marguerite 桌面端的启示与落地清单

### 4.1 Marguerite 现状对照（本文依据的已知事实）

- 形态：Rust 核心 + Tauri 桌面端 + 网站 + App 的桌面 AI 助手；三模式 Video（工业级后期画布：脚本 → 分镜 → 镜头生成 → 剪辑、角色一致性、单镜头重生成）、Coding（Android、微信小程序、iOS 模拟器、完整开发环境）、Office（企业文档、竞赛级 PPT、科研论文）。
- 桌宠：Mallow，原创奶油色圆娃娃，24 态 v3 真动效视频已上服务器；养成数据全本地。
- 项目管理：协作方舟——把企业级项目管理经验沉淀为 Skill 系统，补个人开发者缺项目管理、半成品烂尾的痛点；文件化工作日志 + 可视化进度面板。
- 能力与生态：MCP 预置目录 44 项（42 第三方 + 2 内置）；OfficeStudio 已接通 office-docs 包；总前提是公司不是大厂、没有冗余算力，路线是本地优先 + BYOK、用户生产内容、分享即获客、Pro 卖便利、skillsHub 市场抽成（平台 10–15%）；服务器能不买就不买。
- 官网视觉约束（不可违反）：不得替换视频开屏与官网视频素材；首页宣传视频必须保留（可增加）；必须保留“我的开发故事”栏目；页面底部雏菊（marguerite）效果与雏菊主题山间小屋效果不得移除或改动，只能增强、微调；登录/注册页与整体视觉要打磨精致；登录/注册入口只在页脚。
- 质量门：每条链路入口 → 操作 → 后端/能力 → 结果 → 反馈 → 状态更新都走得通；断掉的要么修通，要么诚实标成未实现/待 Windows/待 Noah，绝不伪装完成；前端不许调不存在的后端接口。
- 成品锚：以可下载、安装、打开的成品为锚；自检通过不等于能跑，推上桥不等于有产品。

### 4.2 落地总原则

1. **只借鉴思路，不搬代码。** 所有 EvoFlow 机制先过 §2.8 / §4.6 的许可检查；凡涉及 EvoFlow 自有代码复用的，一律先发邮件到 cloud@evovexai.com 取得书面授权，否则只做设计参考。
2. **先补闭环，再开新路。** P0 全部是“让已有链路更完整”的工作（长任务、资产沉淀、UI、技能形态），不新增产品线。
3. **单人桌面先裁剪。** EvoFlow 的 BOT 组织、审批链、K8s 沙箱是为团队/多租户设计的，Marguerite 单人桌面版只取其“人闸 + 状态机 + 汇报”的最小子集。
4. **本地优先 + BYOK 不动摇。** 任何需要付费订阅、按次扣 credits 的托管服务，只能作为可选链路，不能成为唯一链路。

### 4.3 P0 清单（先做，价值高、成本低、贴合现有方向）

**P0-1：长任务“计划先行 + 显式授权 + DAG 可视化”机制（对标 §2.3，支撑协作方舟）**

- 落地形态：桌面端长任务统一走“计划定稿 → 用户点‘开始执行’授权 → 按 DAG 执行 → 挂起/恢复/重试”四段；计划正文存在任务表（不是散落文件）；未授权时侧栏不展示子任务（避免未授权就当已开工）；授权后右侧打开 DAG，可点节点看子任务对话与执行详情；轻量待办用 TodoList（中间件状态，不落库、不走确认条）与 Plan 互补。
- 安全设计照搬四条：启动前必须人工确认（主智能体不得绕过确认条自行启动）；步数与时长双边界自动停（参考值 max_steps=50、单会话同时只允许 1 个活跃长任务）；需补充信息时转 waiting（设上限，如 7 天）；长任务上下文自动压缩（最近 10 轮完整保留，更早转摘要）。
- 前置条件：桌面端任务状态机设计先定稿（状态、转移条件、持久化位置）；与协作方舟现有的 Skill 形态对齐（Plan 是 Skill 还是内置机制）。
- 验证方法：在 Windows 本机跑通一个真实多步任务全程（计划定稿 → 授权 → 执行 → 挂起 → 恢复 → 完成），每一步的状态在 UI 与落库中一致；断电/重启后任务可恢复；未授权时不产生任何副作用（无文件写入、无外部调用）。
- 依据：§2.3；<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/plan-mode.md>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/goal-agent.md>

**P0-2：资产沉淀本地 Markdown（经验/反思/画像）+ 用户画像授权共享（对标 §2.4，支撑超脑记忆）**

- 落地形态：桌面端本地资产文件（长期记忆 `standing.md`、过程、经验 `craft/`、反思 `journal/`、情感、草稿 `_inbox/`），AI 直接写文件、用户可打开改两行、下一轮即按新内容来；用户资产与各 Agent/BOT 资产平行隔离、互不共享长期记忆；**可共享的只是授权范围内的用户画像**（如“报告先给结论再讲原因”）；经验可晋升为自定义技能；自我进化（改自己提示词/加技能）须显式启用，默认关闭，仅受控实验场景开。
- 前置条件：定本地资产目录结构与文件格式（与现有超脑记忆存储对齐，避免两套记忆体系）；画像授权开关的 UI 与默认值（默认不共享）。
- 验证方法：写一条经验后下一轮任务复用它（可观测到引用）；改文件后下一轮按新内容执行；画像隔离测试（A 任务的经验不泄露到 B 任务）；自我进化默认关闭测试（普通长任务模式下提示词与技能不被改动）。
- 依据：§2.4；<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/asset-center.md>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/memory-system.md>、<https://github.com/EvovexAI/EvoFlow/blob/main/skills/public/self-evolution/SKILL.md>

**P0-3：玻璃拟态仪表盘设计语言落地到桌面端（对标 §3.1，UI 精致度）**

- 落地形态：以 §3.1 通用配方为基准做一套 Marguerite 桌面端玻璃组件：StatsCard（`title / value / icon / color / bg / subtext` 纯展示组件）+ 玻璃面板 + stagger 入场（子项延迟 0.08–0.1s，`opacity: 0 → 1` + `y: 20 → 0`，约 0.35s）+ 悬停轻微放大与阴影加深 + 数字 count-up（900–1500ms）。配色：浅色玻璃 `rgba(255,255,255,0.12–0.18)` + 紫色 accent（`#8b5cf6 → #a78bfa`，与 Marguerite 现有视觉协调，不抢雏菊品牌色）；深色模式另给一套玻璃填充值 `rgba(255,255,255,0.05–0.08)`；`backdrop-filter: blur(16px)`（12–20px），`border: 1px solid rgba(255,255,255,0.25–0.35)`，`border-radius: 16–20px`，`box-shadow: 0 8px 32px rgba(0,0,0,0.1–0.37)`；不支持 `backdrop-filter` 时回退近不透明底色 `rgba(255,255,255,0.85–0.88)`。
- 品牌约束：玻璃拟态只做面板语言，**雏菊与山间小屋品牌元素不得移除或改动**，只能增强、微调；三模式（Video/Coding/Office）各有布局与气质不变，玻璃组件只统一质感。另注意评论区信号——AI 生成的页面仍有可辨识的“AI 味”（“But still has the AI design”，44 赞），用 AI 出 UI 稿后必须人工精修。
- 前置条件：Tauri WebView 在 Windows 实机上实测 `backdrop-filter` 性能与回退；定深色/浅色两套 token；与现有设计系统（DaisyUI 还是 shadcn 待定）对齐——EvoFlow 桌面端用的是 Tailwind + shadcn/Radix，可作参照，但 Marguerite 选型由 Noah 定。
- 验证方法：Windows 实机打开桌面端，玻璃面板在 1080p 与 4K 下无掉帧、无文字不可读；关闭 GPU 加速 / 老机器上回退样式正常；三模式切换时玻璃质感一致、品牌元素完整。
- 依据：§3.1；<https://superdesign.dev/styles/glassmorphism/dashboard>、<https://vinish.dev/glassmorphism-using-css>、<https://deepwiki.com/link0518/Antigravity2api/4.1-dashboard-overview>

**P0-4：技能声明式化（SKILL.md + 注入上限 + copy/bound 安装）（对标 §2.5，支撑协作方舟 Skill 与 skillsHub）**

- 落地形态：技能 = 一个目录 + 一个 `SKILL.md`（YAML frontmatter：`name`、`description` 必填；`license`、`when_to_use`、`allowed-tools`、`version/author/tags/homepage` 可选）；扫描 `skills/public/` + `skills/custom/`，mtime 检测变更、无需重启即可启用/禁用；启用的技能以消息块注入对话，**单技能设字符上限**（参考值约 48,000 字符，超了截断提示按需读取）；安装两种形态：默认 copy 到 `skills/custom/<name>/`（便携）、`bound` 原地登记（改源码即生效，换机器路径会断）；技能启用/禁用需管理员权限。另注意 EvoFlow 有 `desktop-pet-character`（桌宠角色）技能——Mallow 的能力也可技能化（状态、换装、养成）而不必全写进核心。
- 前置条件：与现有 office-docs 等能力包（pack）体系对齐（pack 与 skill 是同一层还是两层）；定注入上限与截断策略；定技能市场的抽成与审核（沿用生态既定 10–15% 平台抽成）。
- 验证方法：一个新技能从安装 → 启用 → 注入 → 被 Agent 调用 → 产出结果，全程在桌面端跑通；超限技能被截断且有按需读取提示；bound 技能换路径后明确报错而非静默失效。
- 依据：§2.5；<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/skill-system.md>、<https://github.com/EvovexAI/EvoFlow/tree/main/skills/public>

### 4.4 P1 清单（其次做，价值明确、需裁剪或验证）

**P1-1：BOT 岗位合同 + 值班 + 交工审批 + 汇报链（裁剪版，对标 §2.2）**

- 落地形态：不照搬 EvoFlow 的部门群聊与汇报线（那是给团队的）。单人桌面版只取最小子集：一个“岗位合同”（系统提示词 + 工作文件夹 + 上班时间 + 交工审核 + 绑定知识库）+ 一个小V式全局协调员（待办管理、任务派发、进度查询、结果反馈、跨任务协调）+ 两道人闸（交工审批：同意派发/打回；你的验收：确认完成/要求修改）+ 任务状态机（`pending → executing → awaiting_close → completed`，另 `failed`/`cancelled`）。6 角色工程流水线（方案/计划/TDD 开发/审查/根因/全量验证）可作为 Coding 模式的默认子智能体分工，但串联由主控在计划里按 `assigned_agent` + `depends_on` 指定，不自动串联。
- 前置条件：P0-1 的长任务机制先落地（审批与状态机挂在任务上）；定“岗位”与现有三模式的关系（一个模式一个岗位，还是跨模式岗位）。
- 验证方法：一个多步开发任务走完“派发 → 执行 → 交工审批 → 验收”全程；审批拒绝后任务正确打回、不产生副作用；子任务终态正确回执到上游。
- 依据：§2.2；<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/smart-employees.md>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/project-team-plan-workflow.md>

**P1-2：沙箱分档 + 虚拟路径 + Guardrail 中间件（对标 §2.6，桌面端安全）**

- 落地形态：三档——（1）本机直跑（默认，零依赖、安全性最低，须明确告知用户）；（2）容器隔离（Docker/Apple Container，镜像与端口、并发上限可配）；（3）K8s（远期、多租户才考虑）。虚拟路径按线程隔离（每个线程独立 workspace/uploads/outputs，Agent 在沙箱内用统一虚拟路径）；Guardrail 中间件在每次工具调用前做策略评估：先上 Allowlist（按工具名黑/白名单，零依赖），再上命令级策略（允许 `git/npm/node`、阻止 `rm -rf / sudo / chmod 777`），`fail_closed` 默认 true（策略服务出错时阻断）；护栏对子代理同样生效。
- 前置条件：定默认档位（建议默认本机直跑 + 明确告知 + 高风险工具默认关闭，与现有“授权分服务、分权限、可撤销”对齐）；容器档需 Windows 实机验证 Docker 可用性。
- 验证方法：跑一条高风险命令（如 `rm -rf /`、`sudo`）被护栏拒绝且 Agent 可见拒绝信息并调整；策略服务故障时默认阻断；线程间文件互不可见。
- 依据：§2.6；<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/sandbox-config.md>、<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/security/guardrails.md>

**P1-3：Gateway 三车道 / 流量隔离（对标 §2.1，桌面端 + 服务器）**

- 落地形态：Control（控制指令）/ Data（数据）/ Best-effort（可丢弃）三车道，未知接口默认进 DATA；Best-effort 过载时返回 503 shedding，保护控制面。Marguerite 后端已有 gateway（18700）与主服务（18800），可按此思路分流。
- 前置条件：后端路由梳理（哪些接口进哪条车道）；定 shedding 阈值与降级文案。
- 验证方法：压测 Best-effort 车道打满时控制面接口仍正常返回；未知路径默认进 DATA 不丢请求。
- 依据：§2.1；<https://github.com/EvovexAI/EvoFlow/blob/main/AGENTS.md#L106-L120>

**P1-4：音效工作流的本地平价路线（对标 §3.2 + §3.3，支撑 Video 模式后期画布）**

- 落地形态：照搬 Higgsfield 官方博客验证过的链路结构，但把付费环节换成本地/低成本件——**大脑 + 写代码**（Claude / Fable 5.2 / DeepSeek-R1，Marguerite 侧用自带模型或 BYOK）→ 按时间轴/帧位写音效提示词 → **音频生成**走本地路线（ComfyUI 音频工作流 / 代码合成 Web Audio / numpy，二选一，先验证哪条能出可用音效）→ 写代码按帧混音/对齐 → 输出成片。**不要直接接 Higgsfield MCP 作为唯一链路**：它须付费订阅，且经 MCP 的每一次生成都扣 credits，与 Marguerite“本地优先 + BYOK”冲突；可作为用户自带账号的可选链路（用户自己付费、自己绑），不做默认。
- 前置条件：先在 Windows 本机验证一条最小音效链（一个音效从提示词到按帧对齐到混音）；定音效库的来源与许可（不用无许可的采样）。
- 验证方法：用 Video 模式后期画布做一条 10 秒短片，全程无预录采样，音效按帧对齐、混音响度达标（如 -14 LUFS 参考值）；全程离线可跑（除模型调用外）。
- 依据：§3.2、§3.3；<https://higgsfield.ai/@higgsfield.studio/blogs/a-lightning-strike-over-a-megacity-written-entirely-in-code?from=%2Fcommunity%2Fblogs>、<https://www.agentsidekick.dev/products/comfy-org-comfy-mcp/>
- 明确不写的话：**不要把 Comfy-mcp + DeepSeek-R1 写成“Higgsfield 的免费平替”**——音效、托管视频模型、角色一致性三块没有等价免费替代（见 §3.3 对照表）。

**P1-5：可观测性（任务芯片 + Gateway 请求日志 + 挂起诊断）（对标 §2.6）**

- 落地形态：任务/子任务观测指标格式化为 UI 芯片（状态、耗时、工具调用）；Gateway 请求日志（路径、方法、状态、耗时、IP、脱敏后的请求/响应样本）与汇总（计数、错误、延迟）；挂起诊断快照（任务卡住时一键导出）；任务详情页“进程失联”附注芯片（探测到进程不在时显示账本最近更新时间，不改主状态）。
- 前置条件：与超脑的证据/审计方向对齐（同一套日志，不要两套）；脱敏规则先定（密钥、号码、地址不进日志）。
- 验证方法：一个长任务卡住后，挂起诊断能定位到哪一步、哪个工具、等了多久；日志中无密钥与隐私信息。
- 依据：§2.6；<https://github.com/EvovexAI/EvoFlow/blob/main/backend/README.md#L210-L215>

**P1-6：资源包整包分发（对标 §2.5，支撑 skillsHub 生态）**

- 落地形态：资源包 = 组织包（一个 manifest 如 `evoflow.organization.json`），一次装好“BOT + 工作流 + 技能/Agent 应用 + 知识库 + 编排关系”整套场景；`primitives` 每个条目独立安装、独立降级（某项失败只记 warning）；安装顺序固定（知识库 → 技能 → Agent → BOT → 应用 → Agent 应用）；技能默认 copy、也可 bound；MCP 须打进包内，否则对方装完只看到名字、服务缺失；打包分享时疑似密钥的 env 值清空只留键名；版本检测用 manifest 的 `version` 字段，一键升级按 replace 重装（保留工作区与知识库数据）；防漂移检查。
- 前置条件：skillsHub 的包格式先定（与现有 pack 体系对齐）；定市场审核与抽成（沿用 10–15%）。
- 验证方法：一个资源包从打包 → 分发 → 安装 → 升级，全程跑通；某项 primitives 失败时只记 warning、不中断整包；升级后工作区与知识库数据保留。
- 依据：§2.5；<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/resource-packs.md>

### 4.5 P2 清单（远期，生态到量或团队版时再做）

**P2-1：SSO/OIDC 最小实现（团队版/企业版时，对标 §2.7）**

- 落地形态：设置 → 企业 SSO（OIDC），本机管理员配置 Issuer / Client ID / Secret、邮箱域限制与 JIT 开户；回调 `{origin}/api/webui/oidc/callback`；Web 与桌面客户端共用同一登录页。现阶段单人桌面不需要，先记形态。
- 前置条件：Marguerite 上团队版/企业版；后端 OIDC 实现须端到端跑通（本次只核实了前端配置页，后端未核实）。
- 验证方法：企业邮箱域用户首次登录自动开户、域外邮箱被拒、登出后会话失效。
- 依据：§2.7；<https://github.com/EvovexAI/EvoFlow/blob/main/evopanel/src/pages/settings/sso.js>

**P2-2：费用账本按日/模型拆分可视化（Pro 订阅用量，对标 §2.7）**

- 落地形态：设置 → 使用统计（按日/模型拆分的 Token 与费用账本）+ BOT 健康面板成本。Marguerite 的 Pro 订阅与用量账本可参考此信息架构。
- 前置条件：财务账本先有真实数据（订阅额度先扣、超出走积分、账本分开记的既定规则不变）；后端实现须先核实（本次只确认产品层面宣称存在，未核实后端模块）。
- 验证方法：充一次 Pro、跑一次任务，账本数字与实际扣量一致；按日/模型拆分可查。
- 依据：§2.7；<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/why-evoflow.md#L108-L120>

**P2-3：Swarm Rebuild 式多光标重建动效（官网/桌宠趣味开场，对标 §3.4）**

- 落地形态：仅借“多光标协作重建页面”的演示动画做官网 / 桌宠的趣味开场动效（如 Mallow 带着几个光标把页面“拼”出来）。**只是视觉灵感，不涉及任何多智能体架构。**
- 前置条件：动效不干扰首屏加载与品牌元素；低端机可降级（关动效仍完整可用）。
- 验证方法：官网首屏动效在 Windows 实机流畅播放、可一键跳过；不影响登录/注册入口。
- 依据：§3.4；<https://chromewebstore.google.com/detail/swarm-rebuild/aiphljhjngikffkplkdikhbiiaolhfeo>、<https://futurpulse.com/swarm-rebuild-chrome-extension/>

**P2-4：Cocodly 式 AI 生成落地页（官网营销页快速出稿，对标 §3.1）**

- 落地形态：用 AI 生成工具（如 Cocodly，官网价 Core $19.99/月、Pro $49.99/月）快速出官网营销页初稿，再人工精修。**只用于初稿，不直接上线**——评论区已有警示（“But still has the AI design”，44 赞），AI 生成页有可辨识的“AI 味”；且官网品牌约束（雏菊/小屋/开发故事/视频素材）不得违反，AI 稿必须过品牌检查。
- 前置条件：定“AI 初稿 → 人工精修 → 品牌检查 → 上线”的流程；定是否付费（Cocodly 免费档未核实，先按付费评估）。
- 验证方法：一张 AI 初稿经精修后，盲测认不出“AI 味”、品牌元素完整、链接与文案无错。
- 依据：§3.1；<https://cocodly.com>、<https://www.cocodly.com/pricing>

### 4.6 不适用项（明确不做，及原因）

| 不适用项 | 原因 |
|---|---|
| EvoFlow 自有代码直接复用、闭源发行 | PolyForm Noncommercial 1.0.0；Marguerite 是商业化产品，未取得 cloud@evovexai.com 书面授权前不得复制代码、不得闭源发行（见 §2.8） |
| 多账号/SSO、审计日志现在就做 | 单人桌面现阶段不需要；SSO 后端与审计后端细节均未核实 |
| K8s Provisioner 沙箱 | 桌面端过重；容器 AIO 可作远期，K8s 只适合生产/多租户 |
| 资源市场官方 catalog 托管 | 生态未到量；先做本地包与内网市场 |
| Higgsfield MCP 作为默认音效链路 | 须付费订阅、每次生成扣 credits，与本地优先 + BYOK 冲突；只可作为用户自带账号的可选链路 |
| Cocodly 生成整站直接上线 | 与官网品牌约束冲突；且有“AI 味”批评，须人工精修 |
| Swarm Rebuild 当作多智能体架构依据 | 它只是 Chrome 视觉特效扩展，与多智能体编排无关 |
| EvoFlow 的部门群聊、汇报线全套照搬 | 为团队设计；单人桌面只取最小子集（见 P1-1） |
| Fable 5.2 当作音效工具引入 | 它是 LLM，不是音效库；音效须另找生成方（见 §3.2） |

### 4.7 许可红线（执行检查表，任何“参考 EvoFlow 实现”的任务开工前先过一遍）

1. 本次任务是否只借鉴设计思路、不复制 EvoFlow 代码？——是，才能开工；否，先发邮件到 cloud@evovexai.com 取得书面授权。
2. 是否把 EvoFlow 写成“开源项目”？——不许。它是 PolyForm Noncommercial 1.0.0，source-available，不是 OSI 开源许可证。
3. 是否引用了 EvoFlow 代码片段？——须短小、注明出处（文件 URL + 行号）、说明仅作思路参考。
4. 是否用了第三方例外部分（ZCode 路径 Apache-2.0、DeerFlow 标 MIT 的文件、Pipecat BSD-2-Clause、捆绑插件 MIT/Apache-2.0、liquid-glass-theme MIT）？——须以文件内实际标注与 `licenses/` 目录文本为准，遵守各自署名/声明要求；本次未逐文件核对，落到具体文件时须再核对。
5. 是否动了 Anthropic 品牌技能、EvoFlow/EvoPanel/EvovexAI 商标与 Logo、Z.AI 商标？——不许。
6. 是否把“源码可见”等同于“可商用”？——不许。商用须书面授权。

---

## 附录 A：全部来源链接清单

**EvoFlow 仓库与核心文档**

- 仓库主页：<https://github.com/EvovexAI/EvoFlow>
- README：<https://github.com/EvovexAI/EvoFlow/blob/main/README.md>
- AGENTS.md：<https://github.com/EvovexAI/EvoFlow/blob/main/AGENTS.md>
- LICENSE：<https://github.com/EvovexAI/EvoFlow/blob/main/LICENSE>
- NOTICE：<https://github.com/EvovexAI/EvoFlow/blob/main/NOTICE>
- 架构与工程原则：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/why-evoflow.md>
- 后端 README（架构图、中间件链、沙箱、子代理、Gateway 路由表）：<https://github.com/EvovexAI/EvoFlow/blob/main/backend/README.md>
- 仓库地图：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/contribute/repo-map.md>
- 桌面端包信息：<https://github.com/EvovexAI/EvoFlow/blob/main/evopanel/package.json>
- 桌面壳目录：<https://github.com/EvovexAI/EvoFlow/tree/main/evopanel/src-tauri>
- 技能目录：<https://github.com/EvovexAI/EvoFlow/tree/main/skills/public>
- 自我进化技能：<https://github.com/EvovexAI/EvoFlow/blob/main/skills/public/self-evolution/SKILL.md>
- SSO 配置页：<https://github.com/EvovexAI/EvoFlow/blob/main/evopanel/src/pages/settings/sso.js>

**EvoFlow 机制文档（分主题）**

- Agent 系统：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/agent-system.md>
- 智能体员工（BOT）：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/smart-employees.md>
- 任务中心概念：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/task-center.md>
- 部门群聊：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/dept-group-chat.md>
- 项目团队工作流：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/project-team-plan-workflow.md>
- 子代理系统：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/subagent-system.md>
- Plan 模式：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/plan-mode.md>
- Goal Agent：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/chat/goal-agent.md>
- 任务中心指南：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/tasks/task-center.md>
- 资产中心：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/asset-center.md>
- 记忆系统：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/memory-system.md>
- 技能系统：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/explanation/skill-system.md>
- 工具与 MCP：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/tools-mcp.md>
- 资源包与资源市场：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/resource-packs.md>
- 沙箱配置：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/configuration/sandbox-config.md>
- 安全护栏：<https://github.com/EvovexAI/EvoFlow/blob/main/docs/user/guides/security/guardrails.md>

**截图方向来源**

- paulcodes Instagram：<https://www.instagram.com/reel/DeCSbkKoulp/>、<https://www.instagram.com/reel/DdCSuM8IKNa/>、<https://www.instagram.com/p/Dfgu13lCIm9/>
- DevSponsors 创作者名录：<https://devsponsors.com/?niche=frontend&category=short_form_video&sort=followers&view=table>
- Freelancer Paulcodes：<https://www.freelancer.com/u/paulcodes>
- Cocodly 官网：<https://cocodly.com>；定价页：<https://www.cocodly.com/pricing>
- Cocodly 介绍（Medium 二手）：<https://medium.com/@israel111hp/cocodly-ai-turning-ideas-into-real-websites-and-apps-3498e48fa5f8>
- Cocodly 工具汇总：<https://www.getsitools.com/en/tools/cocodly>
- 玻璃拟态配方：<https://superdesign.dev/styles/glassmorphism/dashboard>、<https://www.stylekit.top/en/styles/glassmorphism>、<https://vinish.dev/glassmorphism-using-css>、<http://namethatui.com/styles/glassmorphism>
- 仪表盘动效与 StatsCard：<https://deepwiki.com/link0518/Antigravity2api/4.1-dashboard-overview>、<https://ui-incubator.com/en/catalog/about/about-numbers-animated>、<https://21st.dev/@themeocean/components/animated-stat-cards>
- Fable 5.2 发布：<https://www.macrumors.com/2026/11/09/anthropic-launches-claude-fable-5-2/>、<https://theaiengineering.com/articles/claude-fable>、<https://apimodels.app/claude-fable-5-2-prompts/blender>
- Higgsfield 平台介绍：<https://www.stork.ai/en/ai-video-generator-image-generator-by-higgsfield>、<https://bto.ai/higgsfield-ai/>、<https://www.revoyant.com/product/higgsfield>
- Higgsfield MCP 官方文档：<https://higgsfield.ai/enterprise-help-center/platform/integrations>、<https://higgsfield.ai/creator-hub/help-center/integrations/how-do-i-connect-higgsfield-to-ai-agent>
- Higgsfield 官方博客实例：<https://higgsfield.ai/@higgsfield.studio/blogs/a-lightning-strike-over-a-megacity-written-entirely-in-code?from=%2Fcommunity%2Fblogs>、<https://higgsfield.ai/@higgsfield.studio/blogs/a-931-part-jet-that-builds-itself-photoreal-3d-assembly-written-entirely-in-code>
- Jan Mraz 相似帖：<https://www.instagram.com/reel/DfoX6DTRfwj/>；作者简介：<https://iqfluence.io/public/top-influencers/ux-influencers>
- comfy-mcp 目录页：<https://www.agentsidekick.dev/products/comfy-org-comfy-mcp/>、<https://everymcp.ai/servers/io.github.Comfy-Org/comfy-mcp>、<https://kitscout.dev/p/comfyui>
- DeepSeek-R1 介绍与定价：<https://whatsthebigdata.com/ai-model/deepseek-r1/>、<https://benchgecko.ai/model/deepseek-r1-0528>、<https://llmhosting.ai/models/deepseek-r1>
- Swarm Rebuild 商店页：<https://chromewebstore.google.com/detail/swarm-rebuild/aiphljhjngikffkplkdikhbiiaolhfeo>
- Swarm Rebuild 介绍与代码检查：<https://futurpulse.com/swarm-rebuild-chrome-extension/>、<https://github.com/canner88/swarm-cursors>

---

## 附录 B：未核实项清单

**EvoFlow 侧**

1. 费用账本与审计日志的后端实现细节（只确认产品层面宣称存在，未定位后端模块）。
2. ACL 的具体权限粒度。
3. SSO 后端 OIDC 实现是否经端到端跑通过（只读了 sso.js 头部与登录页文案）。
4. 子代理并发上限：文档两处不一致（backend README 写 3，explanation 写 5），以代码为准，未进一步核实。
5. `ecosystem-comparison.md` 的费用统计入口行号未逐一核对。
6. `skills/public/` 85 个目录为本次列表计数，未逐个打开确认每个技能的 frontmatter 与许可证。
7. `backend/packages/harness/` 下大部分实现代码、evopanel 前端业务代码主体、测试用例未读。
8. 第三方例外部分的逐文件许可证标注未逐一核对（落到具体文件时须再核对）。

**截图方向**

9. Dashboard V35 原帖链接、发布平台、发布时间、作者是否为 paulcodes 本人。
10. V35 的具体色值、真实源码、是否确由 Cocodly 生成（截图评论称“Cocodly 生成的网站看起来都特别精致”为评论者说法，未核实）。
11. Cocodly 免费档 / 试用、成立时间与团队信息（官网原文未核实；成立时间仅见 Medium 二手文章）。
12. Cocodly Pro $20 / Max $200 与官网 Core $19.99 / Pro $49.99 的命名冲突原因。
13. 图 3（Jan Mraz）原帖的 Instagram 链接、准确发布时间、“品牌合作”的合作形式与费用。
14. Higgsfield 官网定价页的直接核实（本次只用了 2026-11-10 至 12-09 间的第三方复核）。
15. “Higgsfield MCP 免费 3 天试用”的官方条款（仅见搜索摘要中的创作者回复）。
16. Mirelo SFX / ElevenLabs 经 MCP 调用的单条 credit 消耗（未找到公开价目）。
17. comfy-mcp 的确切工具数量（39 / 42 / 6 三种说法）、许可证、README 全文细节（本次只读了目录页摘要，未打开 GitHub 仓库原文）。
18. BELTRÉ 评论原话的出处链接（截图评论区内容，未在公开搜索中找到对应原文）。
19. 用 DeepSeek-R1 + comfy-mcp 实际跑通音效生成的完整案例（未找到）。
20. “守门人都在用 rebuild swarm”的说法（无任何公开来源佐证，只作为评论原话记录）。
21. Swarm Rebuild 商店两个不同扩展 ID 哪一个是正版 / 当前有效；两个 GitHub 仓库变体（`DhvanilPatel/swarm-cursors` 与 `canner88/swarm-cursors`）的关系；当前最新版本号、用户数、评分（本次只读了搜索摘要，未打开商店实时页核实）。

---

## 附录 C：本次调研实际读过的文件清单（EvoFlow，供核查）

根文件：README.md、AGENTS.md、LICENSE（全文 87 行）、NOTICE（全文 357 行）。文档：`docs/index.md`、`docs/contribute/repo-map.md`、`docs/user/` 目录页、`guides/chat/plan-mode.md`、`guides/chat/goal-agent.md`、`guides/chat/dept-group-chat.md`、`guides/chat/project-team-plan-workflow.md`、`guides/tasks/task-center.md`、`guides/configuration/tools-mcp.md`、`guides/configuration/sandbox-config.md`、`guides/configuration/resource-packs.md`、`guides/security/guardrails.md`、`explanation/why-evoflow.md`、`explanation/agent-system.md`、`explanation/smart-employees.md`、`explanation/asset-center.md`、`explanation/task-center.md`、`explanation/skill-system.md`、`explanation/subagent-system.md`、`explanation/memory-system.md`。代码与结构：`backend/README.md`、`evopanel/package.json`、`skills/public/self-evolution/SKILL.md`，以及根 / `backend/` / `backend/app/` / `evopanel/` / `evopanel/src-tauri/` / `skills/` / `skills/public/` / `tools/` / `docker/` / `docs/` 的目录列表；GitHub 连接器只读搜索核实了 SSO（`evopanel/src/pages/settings/sso.js` 头部）与可观测性（`backend/app/gateway/routers/observability.py`、`evopanel/src/lib/task-observability-format.js`）的存在性。

截图方向：4 张有效截图由主智能体直接读图核实（图 1–图 4 的文字、数字、代码片段均为截图可见内容）；公开 web 核实见 §3 各节来源链接。

---

## 补充（2026-12-12）

另有一篇补充调研文档 `~/workspace/marguerite-inspiration/evoflow-supplement-kanana-lumo-codex-2026-12-11.md`（649 行）：以 Noah 新上传的 6 张截图为线索，逐项核实了 Kanana-2-o-1.3b、Lumo Code、Codex CLI 0.177.0、Claude Code 2.1.345、MAI Code 2.1、Gemini Transcribe 1、Claude Explore 与 OpenAI 旧模型下线，并另找 12 个相关项目（端侧小多模态、隐私本地编程智能体、断点续跑、中文语音转写、artifact 复用、编程模型性价比），给出 Marguerite 桌面端的 P0/P1/P2 落地清单与许可红线。
