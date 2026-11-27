# EvoFlow 界面设计调研记录

- **日期**：2026-11-10
- **目标项目**：`EvovexAI/EvoFlow`（GitHub，616★，Tauri 桌面端 AI 员工工作台）
- **目的**：以界面设计为主的调研借鉴 —— 布局、排版、组件、导航、配色、交互，落到玛格丽特可执行的设计决策
- **执行方式**：只读调研；在独立 worktree `Marguerite-wt-evoflow-research` 内进行；未改主树与任何业务代码
- **证据源**：GitHub 公开仓库源码（路径+行号）、`docs/assets/screenshots/` 产品截图、官方用户文档
- **配套产物**：`evoflow-design-mockup.html`（离线自包含视觉稿，同一目录）

---

## 0. 阅读约定：三种内容严格分开

本文所有观察分三类标记，不混写：

| 标记 | 含义 |
|------|------|
| **【EF】** | EvoFlow 的做法 —— 有源码行号或截图可查证 |
| **【推断】** | 我的推断 / 二次解读 —— 没有直接证据，是我根据证据得出的设计判断 |
| **【保留】** | 玛格丽特现有风格需要保留的部分 —— 不因借鉴而推翻 |

---

## 1. 许可与边界

### 1.1 许可证是什么

EvoFlow 采用 **PolyForm Noncommercial License 1.0.0**（源码根目录 `LICENSE`，4637 字节，开头即标注 `Copyright 2026 景银泰 (EvovexAI)`）。

**这不是 OSI 认可的开源许可证。** 它是 source-available（源码可见）许可：允许阅读、修改、非商业使用，**禁止商业用途**，商用须书面授权。本仓库根目录另有 `licenses/` 目录存放相关条款。

### 1.2 我们取的是哪一类信息

本次调研**只取以下类别**：

1. **布局结构思路** —— 几栏、侧栏宽度量级、固定区/滚动区边界
2. **信息架构切分方式** —— 一级分区怎么划、每个分区装什么、边界在哪
3. **间距与字阶的量化结论** —— 自己重新读 token 数值、重新推导、自己重新实现
4. **交互模式与状态设计** —— hover/active/loading/empty 的形态思路

### 1.3 我们**不取**什么

- ❌ 源码（一行都不搬）
- ❌ CSS 变量表 / 样式文件
- ❌ 图标与图片资源
- ❌ 文案原文

### 1.4 为什么这样取不构成侵权风险

版权法保护**表达**而非**思想**。「用三栏布局」「侧栏 240px 量级」「主色用紫」「卡片圆角 10px 量级」属于设计思想与行业通行实践，不受任何单一作品垄断。我们：

- 读的是**公开可见**的源码与文档（EvoFlow 主动公开在 GitHub）；
- 提取的是**设计决策的量化结论**，而非复制表达形式；
- 落地时**用自己的 token 名、自己的组件结构、自己的视觉稿重新实现**；
- 视觉稿明确不复刻截图，是重新设计。

这属于「研究竞品设计思路并独立实现」，与「复制其受保护的代码/资源」有本质区别。许可限制的「使用」针对其代码与资产本身，我们未将任何此类内容引入玛格丽特。

> **⚠️ 一个诚实的边界**：本判断是一般性的版权常识，**不构成法律意见**。若后续要从 EvoFlow 引入任何具体代码片段或资源文件，必须另行评估其 Noncommercial 许可与玛格丽特使用场景的兼容性。

---

## 2. 逐条观察

### 2.1 页面布局

#### 【EF】侧栏双套并存，主用 240px 壳侧栏

EvoFlow 有**两套**侧栏样式共存：

| 证据 | 数值 |
|------|------|
| `evopanel/src/style/variables.css:397` | `--sidebar-width: 232px` |
| `evopanel/src/style/variables.css:398` | `--sidebar-collapsed: 60px` |
| `evopanel/src/style/react-chat.css:126` | `--shell-aside-width: 240px` |
| `evopanel/src/style/layout.css:2-16` | `#sidebar` 用 `var(--sidebar-width)`，flex 纵向、不收缩、`overflow:hidden` |
| `evopanel/src/style/layout.css:19-21` | 折叠态 `#sidebar.sidebar-collapsed { width: var(--sidebar-collapsed) }` |

**结论**：主用壳侧栏约 **240px**，旧面板侧栏 232px，折叠态 60px。侧栏是固定宽度、不随内容伸缩。

#### 【EF】侧栏 = 导航 + 最近会话列表的复合体

`evopanel/src/components/shell-aside.js:522-578` 的壳侧栏结构：
- 顶部：工作台（`/chat`）按钮 + 折叠开关（`shell-aside.js:518-521`）
- 一级导航区（`react-chat-aside-primary`）：工作台 / 任务中心 / 工作流 / BOT 四个主项 + 一个「更多」折叠组
- 「更多」组内：自动化、知识库、资产中心、Agent 应用（`shell-aside.js:555-574`）
- 中部：最近会话列表（`#shell-chat-panel`，`shell-aside.js:580`）
- 底部：账号 + 设置 + 通知（`shell-aside.js:581-587`）

**结论**：侧栏不只是导航，还内嵌了最近会话列表。导航与历史共用一列。

#### 【EF】信息密度：任务中心是「表格」，员工页是「卡片网格」

- 任务中心（`task-center.png`）：整页一张**数据表格**，行内含名称、运行类型、岗位、执行进度、状态、开始时间、操作。顶部一行统计胶囊（执行中/失败/待验收计数）。
- 智能体员工（`smart-employees.png`）：**4 列卡片网格**，每卡片含头像、姓名、状态徽章（上班中）、职责描述、策略标签、近况区（浅绿底）。
- 应用中心（`app-center.png`）：**卡片网格**（截图中约 3 列），卡片含图标、标题、徽章、描述、操作。
- agents（`agents.png`）：**2 列卡片网格**，卡片含色块图标、名称、标签、描述、能力徽章、编辑/详情按钮。

**结论**：列表型数据用表格、实体型数据用卡片网格，两种密度策略分开。

#### 【EF】固定区与滚动区边界

`evopanel/src/style/react-chat.css:61` `overflow: hidden`、`:19` `overflow: hidden`、`:53` `overflow: hidden` —— 壳层与主容器用 `overflow:hidden` 锁定，滚动交给内部指定容器（侧栏导航 `sidebar-nav` 可滚动，见 `layout.css` 导航段）。

**结论**：外框固定不滚，滚动限制在内容区内部。这是典型的「应用壳」而非「文档流」布局。

---

### 2.2 排版

#### 【EF】双字阶系统：固定 px 旧阶 + 可调 calc 新阶

EvoFlow 有两套字号系统并存：

**旧固定阶**（`variables.css:327-332`）：

| token | 值 |
|-------|-----|
| `--font-size-xs` | 11px |
| `--font-size-sm` | 12px |
| `--font-size-md` | 13px |
| `--font-size-lg` | 14px |
| `--font-size-xl` | 16px |
| `--font-size-2xl` | 20px |

**新可调阶**（`variables.css:317-323`）—— 以 `--ef-font-size: 14px` 为基准，用 calc 联动：

| token | 计算 |
|-------|------|
| `--ef-text-2xs` | 基准 −5px |
| `--ef-text-xs` | 基准 −4px |
| `--ef-text-sm` | 基准 −2px |
| `--ef-text-base` | 基准（14px） |
| `--ef-text-lg` | 基准 +2px |
| `--ef-text-xl` | 基准 +4px |

**结论**：正文字号 13-14px 量级，辅助 11-12px，标题 16-20px。整体偏**紧凑桌面密度**，不是大字号的营销式排版。

#### 【EF】间距用 4px 基数等比阶

`variables.css:345-349`：

| token | 值 |
|-------|-----|
| `--space-xs` | 4px |
| `--space-sm` | 8px |
| `--space-md` | 12px |
| `--space-lg` | 16px |
| `--space-xl` | 20px |

卡片内边距用 `--space-lg`(16px)（`components.css:42`），按钮 `padding: var(--space-sm) var(--space-lg)`（`components.css:116`）。

**结论**：间距是干净的 4/8/12/16/20 等差阶，卡片标准留白 16px。

#### 【EF】圆角与阴影

圆角（`variables.css:357-360`）：`--radius-sm:6px / --radius-md:8px / --radius-lg:10px / --radius-xl:12px`。

阴影（`variables.css:61-65`）：三档，`sm` 仅 1px 偏移、`md` 4px/12px、`lg` 8px/24px，透明度都 ≤0.08，**克制**。

**结论**：圆角 6-12px 区间，卡片用 10px；阴影极轻，主要靠色差与细线分层而非重投影。

---

### 2.3 组件语言

#### 【EF】按钮三态 + 加载态

`components.css`：
- 主按钮 `--accent` 底（`:111-120` 段）
- 次按钮 `--bg-glass` + `--border-primary`
- 危险按钮 `--error-muted` + `--error`
- 加载态 `.btn.btn-loading`：内联 spinner（`:2-21`），`pointer-events:none` + `opacity:0.75`，前置 14px 旋转圆环

**结论**：按钮有完整的主/次/危险/加载四态，加载态用 spinner + 禁用指针 + 降透明度。

#### 【EF】状态点与徽章

`components.css:99-109`：`.status-dot` 8px 圆点，`running` 绿带光晕、`stopped` 红、`warning` 黄。

截图佐证：任务中心用「已完成」绿徽章、agents 页用彩色标签（默认/子智能体/外部 CLI）、员工页用「上班中」徽章。

#### 【EF】骨架屏

`components.css:24-33`：`.skeleton` 用 90° 渐变 + `background-size:200%` + shine 动画。

**结论**：有骨架屏加载策略，不是裸 spinner。

#### 【EF】空状态

主聊天截图（`main-chat.png`）的空状态：居中大标题「欢迎来到 EvoFlow 👋」+ 副标题 + **6 张功能卡**（2 行 3 列），每张含图标、标题、描述、右侧箭头，引导用户快速开始。

**结论**：空状态不是「暂无数据」一句话，而是功能导览卡片，把空态变成 onboarding。

---

### 2.4 导航与信息架构

#### 【EF】一级分区（壳侧栏实测）

`shell-aside.js:522-578` 的实际一级入口：

| 分区 | 路由 | 装什么 |
|------|------|--------|
| **工作台** | `/chat` | 实时对话 + Plan + Goal |
| **任务中心** | `/tasks` | 协作任务 + 我的事项两本账 |
| **工作流** | `/apps` | 画布编排 + 填参复跑（旧名「应用中心」） |
| **BOT** | `/proactive` | 自驱员工值班/心跳 |
| 更多▾：自动化 | `/cron` | 定时触发 |
| 更多▾：知识库 | `/knowledge` | 资料文档 |
| 更多▾：资产中心 | `/assets` | 产物资产 |
| 更多▾：Agent 应用 | `/extensions` | 扩展应用 |
| 底部：设置 | `/settings` | 配置 |

**注意**：`/expert`（智能体）入口已被注释收敛（`shell-aside.js:548-554`），路由仍可直达但不在侧栏。

#### 【EF】IA 切分的核心逻辑：按「事的性质」而非「技术模块」分区

从官方文档读到的边界划分：

| 分区 | 装什么 | **不装**什么（边界） | 证据 |
|------|--------|---------------------|------|
| **Plan** | 单会话多步骤、边聊边确认 | 不长期自驱、不进任务中心列表 | `docs/user/guides/chat/plan-mode.md:3-34` |
| **Goal** | 长程自驱、一次交代后自动跑 | **不经过任务中心列表** | `docs/user/guides/chat/goal-agent.md:7-24`、`task-center.md:42` |
| **任务中心** | 协作任务（员工在干/要验收）+ 我的事项（个人待办） | 不手动新建协作任务；Goal 不在此 | `task-center.md:3-15` |
| **工作流** | 把跑通的流程存成模板，填参复跑 | 不是某次运行的执行图（那是 `/workflow/:id`） | `app-center.md:5-11, 36` |
| **BOT/员工** | 岗位值班、心跳巡检、跨岗转交 | 员工管「何时主动干」，不管「会什么」 | `smart-employees.md:5-15` |
| **自动化** | 到点触发提示词或已发布工作流 | 不是看板、不是验收 | `scheduled-tasks.md:5-17` |
| **知识库** | 反复查阅的资料文档 | 区别于会话附件、记忆、思维导图 | `knowledge-base.md:3-20` |

**【推断】** EvoFlow 的 IA 哲学是**以「任务的确定性程度」分层**：
- 探索性的 → 聊天/Plan
- 一次性的复杂协作 → 任务中心
- 已固化的重复流程 → 工作流
- 定时/自驱的 → 自动化/BOT

这是一条从「不确定」到「确定」的光谱，每个分区对应光谱上的一段。这比按技术模块（模型/工具/插件）划分更贴近用户心智。

---

### 2.5 配色与层级

#### 【EF】浅色主题：冷灰蓝外框 + 纯白内容面

`variables.css:5-34`：

| 用途 | 值 | 说明 |
|------|-----|------|
| 应用外框 `--bg-app` | `#e8edf2` | 冷灰蓝 |
| 内容面 `--bg-primary` | `#ffffff` | 纯白 |
| 次级 `--bg-secondary` | `#f4f6f8` | 浅灰 |
| 第三级 `--bg-tertiary` | `#ebeef2` | 更浅灰蓝 |
| 卡片 `--bg-card` | `#ffffff` | 纯白 |
| 正文 `--text-primary` | `#202124` | 近黑 |
| 次级文字 | `#656b73` | 中灰 |
| 三级文字 | `#9297a0` | 浅灰 |

**结论**：背景分 3-4 层（外框冷灰蓝 → 内容纯白 → 次级浅灰），靠**色差**分层为主。

#### 【EF】边界用细线 + 色差，不用重阴影

`variables.css:25-27`：`--border-primary: #e6e8ec`（1px 细线）、`--border-focus: rgba(99,91,255,0.2)`。

阴影极轻（见 2.2），**边界主要靠 1px 细线 + 背景色差**表达，不靠投影。

#### 【EF】强调色：紫，且只用于关键动作

`variables.css:40-46`：`--accent: #635bff`（紫）、`--accent-hover: #534bef`、`--accent-muted: rgba(99,91,255,0.08)`。

文件头注释明确写：「Brand #635BFF — primary actions / selected / running only」（`variables.css:3`）。

截图佐证：主聊天欢迎页「EvoFlow」字样用紫、agents 页图标用紫、任务中心「新建任务」按钮用紫。

**结论**：紫色强调色**只**用于主按钮、选中态、运行态，不大面积铺。

#### 【EF】深色主题：中性炭灰分层

`variables.css:164-189`：`--bg-app:#1c1c1c → --bg-secondary:#242424 → --bg-card:#2a2a2a → --bg-elevated:#303030`，边线一律用白透明度（`rgba(255,255,255,0.11)`）。

---

### 2.6 交互细节

#### 【EF】过渡三档时长

`variables.css:376-378`：

| token | 值 | 用途 |
|-------|-----|------|
| `--dur-fast` | 140ms | hover/按压/焦点微反馈 |
| `--dur-base` | 200ms | 常规控件状态过渡 |
| `--dur-panel` | 300ms | 面板/抽屉/大面积展开收起 |

缓动（`:379-380`）：`--ease-out-soft: cubic-bezier(0.22,1,0.36,1)`（快起缓停）、`--ease-spring: cubic-bezier(0.34,1.3,0.64,1)`（轻过冲）。

#### 【EF】选中态：背景 + 加粗 + 左侧竖条

`layout.css` 导航段（子代理取证，行号待复核）：`.active` 通过背景色变、字体加粗、左侧 accent 竖条三重表达当前位置。

#### 【EF】加载策略分层

- 微加载：按钮内联 spinner（`components.css:2-21`）
- 区块加载：骨架屏 shine 动画（`components.css:24-33`）
- 路由加载：`router.js:24-27` 有 45s 模块超时、30s 渲染超时、2.5s 后才显示「仍在加载」提示（避免过早打扰）

---

## 3. 信息架构对照表（重点）

> 同一能力，EvoFlow 放哪个区 vs 玛格丽特现在放哪个页面。

| 能力 | EvoFlow 位置 | 玛格丽特位置 | 差异 / 我们的问题 |
|------|-------------|-------------|------------------|
| 实时对话 | 工作台 `/chat` | `/chat`（Work 组） | 一致 |
| 多步计划 | 聊天内 Plan 模式 | `/task` 任务工作区 | 我们拆成了独立页 |
| 长程自驱 | Goal（聊天内，**不进任务列表**） | 分散在 `/evolve`、`/agents` | **我们自驱能力散在多处** |
| 任务协作/验收 | 任务中心 `/tasks`（协作+事项两本账） | `/sessions`（任务记录）+ `/task`（工作区） | **我们把「协作」与「记录」拆两页，且没有「我的事项」概念** |
| 工作流模板 | 工作流 `/apps`（画布编排） | 无独立工作流画布页 | **我们没有画布式工作流编排** |
| 自驱员工值班 | BOT `/proactive`（员工/岗位/值班） | `/agents`（深链，不在主 rail） | 我们 agents 是配置视角，缺「值班/岗位」视角 |
| 定时任务 | 自动化 `/cron` | `/cron`（Work 组） | 一致 |
| 知识库 | 知识库 `/knowledge` | `/knowledge`（Settings 组） | 位置不同：它是一级，我们在设置里 |
| 产物/资产 | 资产中心 `/assets` | `/artifacts`（我的文件，Work 组） | 一致（都在工作区） |
| 智能体能力模板 | 已收敛，进员工/设置 | `/expert-center`（Settings 组） | 都收敛了 |
| 模型配置 | 配置组 `/models` | `/local-models`、`/engine` 等分散 | **我们模型相关散在多页** |
| 消息渠道 | 配置组 `/channels` | `/channels`（与 skills 共 hub） | 我们把渠道与技能合并了 |
| 系统日志/调试 | 运维组 `/logs`、`/observability` | `/logs`、`/ops`、`/harness`（Observe 组） | 我们观测页更多、更细 |

### 【推断】我们把多个职责堆在同一个页面的地方

1. **`/chat` 承载过重**：对话 + Plan + 审批（ApprovalCard）+ 能力包入口都在聊天页。EvoFlow 把「长程自驱（Goal）」也放聊天，但把「任务验收」「工作流编排」拆出去了；我们的 `/task` 与 `/sessions` 边界不如它的「协作任务/我的事项」两本账清晰。

2. **`/skills` 与 `/channels` 共 hub**：技能与消息渠道是两种不同性质的东西（能力 vs 接入），我们合并在 `SkillsChannelsHubView`。EvoFlow 把渠道放「配置」、技能（能力）放「扩展」，是分开的。

3. **模型相关散在 3+ 页**：`/local-models`、`/engine`、`/control-center` 都涉及模型。EvoFlow 一个 `/models` 收口。

4. **观测页膨胀**：`/logs`、`/ops`、`/harness`、`/evolve`、`/brain`、`/engine` 六个观测/诊断页。EvoFlow 运维只有 `/logs` + `/observability` 两个。**但这是我们「可观测性优先」的主动选择，见【保留】。**

---

## 4. 差距清单

### 4.1 它做了而我们没有的（有证据）

| 能力 | 证据 |
|------|------|
| **画布式工作流编排** | `app-center.md:11`「画布编排→试跑→发布」；`app-center-canvas.png` |
| **任务中心「我的事项」账本** | `task-center.md:13` 用户个人待办与协作任务分账 |
| **员工值班/岗位/上下级派发** | `smart-employees.md:5-15`；`smart-employees.png` 员工卡片含上班时间、策略、近况 |
| **Goal 长程自驱（独立概念）** | `goal-agent.md:7-24` |
| **空状态 = 功能导览卡片** | `main-chat.png` 6 张 onboarding 卡 |
| **可调字阶（calc 联动）** | `variables.css:317-323` 用户调基准整套联动 |
| **员工间协作派发+验收流** | `task-center.md:22-25` 派发/验收/打回 |

### 4.2 我们做了而它没做 / 看不出的

| 能力 | 说明 |
|------|------|
| 可观测性深度（harness/ops/brain/evolve） | EvoFlow 运维仅日志+会话调试 |
| 3D 可视化（island/device-twin） | 未见 |
| 浏览器驾驶舱/CDP 操控 | 未见对应页 |
| 电脑操控（computer-use） | 未见 |
| 蜂群/战术推演（tactics/team-board） | 未见 |
| 代码审查/小程序 scaffold | 未见 |
| 桌宠/娱乐（pet/poker/games） | 未见 |
| 知识图谱可视化（graph） | 未见 |

> **诚实边界**：EvoFlow 闭源部分（Tauri Rust 后端、商业功能）不可见，「它没做」仅指**公开仓库与文档中未见**，不排除其商业版有。

---

## 5. 可落地的设计决策（借 → 玛格丽特）

| # | 借鉴点 | 落地决策 | 优先级 |
|---|--------|---------|--------|
| D1 | 4px 等差间距阶 | 玛格丽特间距统一收敛到 4/8/12/16/20/24 阶，消灭散值 | 高 |
| D2 | 紧凑字阶 13-14px 正文 | 保持我们桌面密度，正文 13-14px、辅助 11-12px | 高 |
| D3 | 边界靠细线+色差而非重阴影 | 减少重投影，用 1px 细线 + 背景色差分层 | 中 |
| D4 | 强调色只用于主按钮/选中/运行 | 收敛品牌色使用范围，不大面积铺 | 中 |
| D5 | 空状态功能导览 | `/chat` 空态可借「功能导览卡」而非纯文本 | 中 |
| D6 | 按钮/加载/骨架完整状态族 | 统一按钮四态（主/次/危险/加载）+ 骨架屏 | 中 |
| D7 | 过渡三档 140/200/300ms | 统一过渡时长 token | 低 |
| D8 | IA 按「任务确定性」分层 | 重新审视我们是否把不同确定性的任务混在一页 | 参考 |

---

## 6. 明确不采纳的部分及原因

| 不采纳 | 原因 |
|--------|------|
| **侧栏内嵌最近会话列表** | 玛格丽特已有 `/sessions` 独立任务记录页 + 常驻 rail 硬约束（≤5 入口），侧栏再嵌会话列表会重复且挤占导航。见 `nav.ts:119-132` |
| **双套侧栏并存** | EvoFlow 新旧两套侧栏（232px + 240px）是历史包袱，我们应保持单一侧栏 token |
| **双字阶系统并存** | 固定 px 阶 + calc 阶并存是迁移期混乱，我们应选一套（推荐可调 calc 阶，但一次到位） |
| **把「我的事项」并入任务中心** | 玛格丽特是工作台不是 todo 应用，个人待办不是核心，不引入 |
| **知识库提升为一级入口** | 我们知识库使用频率低于对话/任务，放设置组合理；它的产品以知识库为核心所以提一级，场景不同 |

---

## 7. 【保留】玛格丽特现有风格需要保留的部分

借鉴不是推翻。以下是我们主动选择、不应因 EvoFlow 而改变的：

1. **常驻 rail ≤5 入口 + 折叠分组**（`nav.ts:119-132`、`primaryRail.test.ts:22`）—— 这是我们 2026-11-03 信息架构收口的硬约束，比 EvoFlow 的「导航+会话混合侧栏」更克制。**保留。**

2. **可观测性优先**（harness/ops/brain/evolve/tactics/team-board）—— 我们的观测深度是差异化优势，EvoFlow 没有。**保留，不因它「运维只有 2 页」就砍我们的观测页。**

3. **3D 可视化与实验面**（island/device-twin/pet）—— 我们的创新面，EvoFlow 没有。**保留。**

4. **能力深度**（computer-use/browser-cockpit/miniapp/review）—— 我们的执行能力比它宽。**保留。**

5. **核心/治理/实验室三层分类**（`nav.ts:24-36`）—— 我们把玩具与核心工作流分开，比它的扁平「更多」组更清晰。**保留。**

---

## 8. 视觉稿分歧点说明

配套视觉稿 `evoflow-design-mockup.html` 按以上规则重新设计，**不复刻截图**。其中明确标注了一处分歧：

> **「这里我们和它不一样」**：EvoFlow 把最近会话列表嵌进侧栏，我们**不**这么做 —— 因为玛格丽特有独立的 `/sessions` 任务记录页，且常驻 rail 有 ≤5 入口的硬约束。侧栏只放导航，会话历史由专门页面承载，职责更清。

---

## 附：证据文件索引

| 证据 | 路径 |
|------|------|
| 配色 token | `evopanel/src/style/variables.css:5-189` |
| 字阶 token | `variables.css:317-332` |
| 间距/圆角/过渡 | `variables.css:345-380` |
| 侧栏宽度 | `variables.css:397-398`、`react-chat.css:126` |
| 组件形态 | `evopanel/src/style/components.css:2-120` |
| 侧栏结构 | `evopanel/src/components/shell-aside.js:518-587` |
| 旧面板导航 | `evopanel/src/components/sidebar.js:21-63` |
| IA 文档 | `docs/user/guides/{tasks,configuration,chat}/` |
| 产品截图 | `docs/assets/screenshots/*.png` |
| 许可证 | 根目录 `LICENSE`（PolyForm Noncommercial 1.0.0） |
| 玛格丽特导航 | `webui/src/router/nav.ts:18-132`、`sharedRoutes.ts` |
| 常驻 rail 守卫 | `webui/src/router/primaryRail.test.ts:17-49` |
