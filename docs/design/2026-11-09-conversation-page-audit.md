# 对话页与四周审计（2026-11-09）

> 范围：`/`（ChatView）及其左侧 rail、会话列表、顶栏、右侧面板、输入框周边、底部状态条。
> 口径：**只审"能力有没有落点、状态有没有地方显示、控件有没有分层"**，不写泛化的视觉改进清单。
> 前提：出包冻结期，本文档不改 `core/`；所有"缺"都标注是补 UI 还是动数据模型。
> 关联：[任务工作台信息架构](./2026-11-09-task-workbench-ia.md)、[workbench 能力面与资产盘点](./2026-11-09-workbench-capability-surface.md)。

## 0. 结论摘要

页面本身已经很大（[ChatView.vue](../../webui/src/views/ChatView.vue) 258,411 B / 6,188 行，
[ChatComposer.vue](../../webui/src/components/chat/ChatComposer.vue) 80,961 B / 2,253 行），
但**大不等于长得全**。审计出六类结构性问题：

1. **能力加了，页面没长**：鼠标集群、电脑操控控制面、PPT 三块在对话页**没有任何主入口**；视频剪辑只有只读面板。
2. **一件事多个入口，事实源不明**：模型、运行模式、技能/工具引用、附件、编排形态各有 2–5 个入口（§2）。
3. **状态有数据、没位置**：模型/费用/token/缓存全部塞进消息末尾的 meta popover 与 `TurnSummaryCard`，而**缓存指标条根本没挂到对话页**（§3）。
4. **控件层级错位**：编排（agent/team/swarm/mode）四个开关平铺在输入框下沿，属"每几天用一次"的档位却占了"每轮都用"的位置（§4）。
5. **消息级操作只有"改/重生成"**：缺"从这条分支并带产物走"这类低成本高价值操作，其中两条会动数据模型（§5）。
6. **长会话退化没有设计**：有 `ConversationMinimap` 和 `HistoryLoadSentinel`，但没有"几十轮之后我在哪"的定位契约（§6）。

## 1. 能力 × 落点矩阵

判定三问：① 对话页有没有**主入口**？② 入口在哪？③ 能力需要的**状态**有没有地方显示？
"主入口"= 不打开设置、不进浮窗，在当前会话里一步可达。

| # | 能力 | 主入口 | 入口位置（代码） | 状态显示位 | 判定 |
|---|---|---|---|---|---|
| 1 | 1M 上下文 | 有（3 处） | 输入框上方 `ChatContextMeter`（Composer:38）、顶栏 `ChatContextPressureChip`（ChatView:41）、`ChatContextAutoStatus`（Composer:52） | 估算值/自动 1M/预算台账都在 | 有落点，**三处并存**，事实源需收口 |
| 2 | 思考档 | 有 | 输入框右下 `ChatEffortSlider`（Composer:468），带 `auto-upgrade`/`auto-upgrade-origin` | 消息内 `effortNotice`（AssistantMessage:38）；档位本身**不进**消息 meta | 有落点，**留痕弱** |
| 3 | 技能/工具/MCP 引用 | 有（4 处） | 空输入教学 chip（Composer:79–110）、`+` 菜单（Composer:226 → AddMenu:20/64/84/97）、`@` 弹层（Composer:133）、命令面板 | 引用实体在 `ComposerReferenceChips`（Composer:45）；**本轮实际调用了什么**只在折叠的活动时间线里 | 落点重复；"已生效"不可见 |
| 4 | 多智能体与集群 | 有（6 处） | agent picker（Composer:309）、team picker（330）、swarm popover（352）、mode 能力面板（375）、`ChatOrchestrationStatus`（ChatView:740）、右栏 subagents（RightSidebar:899–905） | `OrchestrationRunCard`/`SubagentCard`/`DockTaskFeed`（ChatView:932） | 落点最多，**最需要收口** |
| 5 | 任务工作台 | 弱 | 桌面右缘浮条 + `composer-workbench-entry`（Composer:407，注释明说 ≤820px 才显示）+ 任务球浮窗 | `TaskPanel`/`StepList` 只在浮条内 | 有视图，**对话页无落点** |
| 6 | 鼠标集群 | **无** | 空白 | 空白（归属模型另有设计，见 §1.1） | 见 §1.1 |
| 7 | 电脑操控 | 弱 | 仅消息内**只读**时间线 `ComputerUseActivityCard`（AssistantMessage:176）；`/computer-use` 是手工 RPC 控制台（[ComputerUseView.vue](../../webui/src/views/ComputerUseView.vue)，输入框填坐标） | 无暂停/接管/停止常驻条，无区域高亮 | **能力有，控制面没有** |
| 8 | PPT | **无** | 只有产物 kind `deck` + `DeliverablesDrawer` | 逐页进度事件已消费（`useChatPlans.ts:210–211`、`438–467` 的 `artifactProgress`），但只渲染成一行文字 | 有事件流，**无页面级视图** |
| 9 | 视频/短剧 | 有（受限） | 对话内联 `MediaEditPanel`（ChatView:344；`noRoute.guard.test.ts` 锁死不许成页） | 版本/段数/计划/渲染耗时/SHA | 有画布，**无素材箱/预览/分镜对照** |
| 10 | 缓存与成本 | 部分 | 成本在 `TurnSummaryCard`（AssistantMessage:183）与 meta popover（265–310）；全局在使用页 | `CacheStrip` 已实现，却**只挂在** `IslandGameView.vue:227` | **缓存指标未进对话页** |

### 1.1 空白栏的证据（不是"没找到"，是"不存在"）

- **鼠标集群**：全仓 `webui/src` 对 `multiCursor / 多光标 / presence. / clusterView` 的搜索为空。
  `ChatSwarmPopover` 的 swarm 是"蜂群并行代理"（消费 `task_group.*` 事件），与光标无关。
  坐标侧只有 `computer_use` 的一次性 `cursor_pos` 动作（`core/src/tools/computer_use.rs:1985`），
  **没有任何按智能体持续上报的 presence 流**。→ 集群视图必须以列表为默认形态，见 §7 与画布文档。
  需要说清的是：**"谁该改哪"的数据模型已有设计**（`WriteClaim`/`territory`，见
  [集群角色化与写域互斥](./2026-11-09-cluster-role-and-write-domain.md) §3），现实现只是
  `team/bridge.rs:474` 的 `derive_territory`（文本扫路径，扫不到即 `None`）；**缺的是呈现，不是语义**。
- **电脑操控**：`desktop_launch / desktop_attach / desktop_action / computer_use` 四个工具
  （`core/src/tools/computer_use.rs:↓`）齐全，`desktop.stop` 也存在，但 UI 侧没有任何窗口/浮动条消费它们。
- **PPT**：`core/src/desktop_automation/com.rs` 是单动作 COM 生成——入口 `generate_presentation`（`:190`），
  输入结构 `outline={title,slides:[{title,bullets}]}`（`slides` 在 `:255`、`bullets` 在 `:275`），
  版式写死；`artifact_progress` 事件带 `step/stepsTotal/detail`（`:287–298`），落盘 `SaveAs FileFormat 24`（`:349–352`），
  产物 kind 为 `deck`。UI 只把它当一行字，**没有大纲/版式/逐页/校验四段的任何可视化**。
  另注：该驱动仅 Windows 编译（`#![cfg(windows)]`），非 Windows 下不注册、`desktop.launch` 返回 2401 未知应用（`com.rs:4`）——
  **2401 是常态分支，不是异常**，画布必须把它显示成"本机不支持"，而不是"生成失败"。

## 2. 职责重叠清单

| 职责 | 入口 A | 入口 B（及更多） | 状态是否同步 | 当前事实源 | 建议 |
|---|---|---|---|---|---|
| **模型选择** | 输入框右侧 `ChatModelPicker`（Composer:467） | 顶栏 `ChatModelPicker variant="compact"`（ChatView:193）；输入框上下文条 `ChatModelIndicator`（ChatView:872）；设置 `ModelAccessEditor` | 同步（同一 store），但**三处显示不同粒度** | 编排 store（`useOrchestration*`） | 保留：输入框右侧（唯一可改）+ 上下文条（只读回显）；顶栏 compact 改为只读 + 点击定位到输入框 |
| **运行模式/档位** | 上下文条 run-mode 胶囊（Composer:54–76 的 `ChatComposerContextBar`，`:run-mode-locked` 在 65） | `RunModePanel`（Composer:268）；`ChatComposerAddMenu` 的计划模式项（AddMenu:105–111）；`ModeHintBar`（ChatView:164）；右栏 mode 能力面板（Composer:375） | **不完全同步**：run-mode 有 `runModeLocked/runModeLockMessage`，但 AddMenu 的"开启计划模式"是独立入口，失败时只弹 toast | `useWorkMode` + 编排 store | 模式改为**单一事实源**：只允许从上下文条胶囊改；其余入口一律变成"显示 + 跳转" |
| **技能/工具/MCP 引用** | `+` 菜单（AddMenu:64/84/97） | 空输入教学 chip（Composer:79–110）；`@` 弹层；命令面板；设置 `SettingsExtensionsPanel` | 不同步风险：`+` 菜单是"打开面板"，`@` 是"插入引用 chip"，两者产物不同（一个进 composer 引用数组，一个只开面板） | `contextRefs`（Composer:45） | 统一为"插入引用"语义；面板入口从 `+` 菜单彻底移除 |
| **附件** | `+` → 附文件（AddMenu:26） | 移动端 `composer-mobile-attach`（Composer:155）；`MaterialSourcePicker`；拖拽 | 同步（同一附件数组） | 附件数组 | 保留，但附件必须有"这条消息带了什么"的**消息级留痕** |
| **编排形态**（单/队/专家/蜂群） | agent（309）/team（330）/swarm（352）/mode（375）四个独立按钮 | `RightSidebar` subagents tab；`ChatAgentPicker` 内也能改 agent 列表 | **不同步**：四个按钮各自 `v-if="props.orchestration"`，任一 store 字段缺失就整块消失，用户看到的是"按钮时有时无" | 编排 store | 收成一个"编排"入口（§4），内部四段；右栏 subagents 只读 |
| **产物** | 消息内 `ChatArtifactList`（AssistantMessage:199） | 顶栏"交付物"抽屉 `DeliverablesDrawer`（ChatView:962）；右栏 artifacts tab；`/artifacts` 资产库 | 同步（同一 `artifact.updated` 事件源），但**三个地方三种组织方式** | `artifacts.table` | 见工作台文档 §6：消息内只留 chip，正文全部去资产库 |

**一句话结论**：重叠不是"多给了一条路"，而是**同一件事在不同入口有不同成功条件**（有的锁、有的不锁；有的改 store、有的只开面板）。
收口原则：**写入口唯一，读入口可多**。

## 3. 状态盲区清单

一轮对话实际发生了什么，逐项核对"显示在哪"：

| 状态项 | 现在显示在哪 | 字段来源 | 可见性 | 结论 |
|---|---|---|---|---|
| 用的哪个模型 | composer 上下文条 `ChatModelIndicator`（ChatView:872）；**消息级**只在 meta popover（AssistantMessage:266） | `message.meta.modelShort` | 主视图看不到这条消息用的模型 | **下沉到消息头**（角色行小字），popover 只留明细 |
| 档位是用户选还是自动升 | `effortNotice` 一行提示（AssistantMessage:38）；slider 上的 `auto-upgrade-origin` | `message.effortNotice`（无结构化字段） | 只有提示文案，**无法统计"这轮被升档了吗"** | 消息 meta 增 `effort: {value, origin}`（**动数据模型**，仅前端消息模型） |
| 上下文估算 | `ChatContextMeter`（估算值 + 方法）+ `ChatContextPressureChip`（百分比，≥95 变红） | `contextStatus` / `contextWarning` | 可见 | 保留；把"估算方法"收进 tooltip，默认只留数字 |
| 调了哪些工具 | 活动时间线折叠区（`AssistantActivityTimeline`）、`SourcesRow`（AssistantMessage:210） | `message.toolCalls` | 折叠后不可见 | 消息头给"N 次工具调用 · 失败 M"，点击展开 |
| 耗时 | `TurnSummaryCard`：总时长/TTFT/首工具/工具次数（turn-summary/TurnSummaryCard.vue:10–25） | `message.turnMetrics` | 可见（在消息末尾卡片） | 保留 |
| 费用 | `TurnSummaryCard` 的 cost 块（data-testid `turn-summary-cost`）；popover | `message.meta.costUsd` | 可见但**与 token 分离**，且 ensemble 走另一套（`ChatEnsembleMeta.costUsd/savedUsd/savedPct`） | 合并成一组"成本三元组：token / 费用 / 省了多少" |
| 命中什么缓存 | **对话页没有**。`CacheStrip` 只挂在 `IslandGameView.vue:227` | `cache.status`（coverage / requestHit / clientHit 三个量纲分开） | 不可见 | 把 `CacheStrip` 挂到 `TurnSummaryCard` 内（组件已写好，纯挂载） |
| 模型路由为什么选它 | `RouterFxStrip`（41 KB）、`ChatComposerModelRouting` | 路由决策事件 | 入口很深 | 折叠进"本轮小结"的第二行，一行摘要 + 详情 |
| 是否直答 | `TurnSummaryCard` direct 块（:52） | `view.directAnswer` | 可见 | 保留 |
| 等待/卡住 | `ChatStallNotice`（ChatView:577）、`HeartbeatWaitIndicator` | `run_heartbeat.phase` | 可见 | 保留，但需给出"卡在第几阶段"（依赖阶段树，见工作台文档） |
| 本轮改了哪些文件 | `FileChangeDiffViewer` + `TurnSummaryCard` 的变更集 + 回滚（`useTurnChangeSet`） | `file_change` 记录 | 可见 | 保留；这是"可回滚"的现成实现，画布应复用它 |

**盲区归纳**：数据不缺，缺的是**层级**——所有细节都被塞进 popover/折叠区，主视图只剩"结论"。
这与"结论优先"的方向一致，但**结论行没有承载能力状态**（模型/档位/成本/缓存全在二级）。

## 4. 控件分层

现状：输入框周边有三个层次被混成两个——"输入框内"和"一大排图标"。
按使用频率重新归属（频率依据：每轮 vs 每会话 vs 偶尔）：

### 4.1 三层归属

| 层 | 定义 | 应放什么 | 现在放了什么（错位标 ✗） |
|---|---|---|---|
| **L1 输入框内/紧贴**（每轮都用） | 发送/停止、附件、`@` 引用、`/` 命令、语音 | 发送、停止、`+`（附件+引用）、`@`、语音 | ✗ agent/team/swarm/mode 四个编排按钮；✗ 模型选择器（每轮不必改） |
| **L2 输入框上方一行**（会话级，一轮内可能改一次） | 模式、档位、模型、上下文余量 | 运行模式胶囊、思考档、模型名（只读/点击展开）、上下文余量 | ✗ 上下文**三件套**（meter + auto 状态 + pressure chip）各占一行；✗ 空输入教学 chip 占一整行 |
| **L3 面板/抽屉/右栏**（偶尔） | 编排、技能库、MCP、插件、生成媒体、导出、缓存保活 | 编排四段、技能/MCP/插件库、生成媒体、导出、keepalive | ✗ 这些已经混进 `+` 菜单（L1）与"更多"菜单 |

### 4.2 目标布局（ASCII，宽度 ≥1024）

```
┌ 上下文条（L2，一行）────────────────────────────────────────────┐
│ 工作区胶囊 · 分支 · 运行模式胶囊(可点,锁定态带原因) · [模型名 ▾] │
│ 上下文 62% ▮▮▮▮▮▯▯▯▯▯ (估) · 1M自动:开                  成本 $0.12 │
├─ 引用区（仅在有引用时出现，高度自适应）──────────────────────────┤
│ [@src/a.ts ×] [⌘build ×] [skill:video-edit ×] [附件:img.png ×]    │
├ 输入区（L1）──────────────────────────────────────────────────┤
│ [textarea ......................]      [＋] [@] [语音] [档位] [发送]│
└──────────────────────────────────────────────────────────────┘
```
规则：
- **L1 只留 5 个控件**（`+`、`@`、语音、档位、发送/停止）；编排、模型、模式全部上提到 L2 或 L3。
- 上下文三件套合并为**一个胶囊**：主数字 + tooltip 展开"估算方法/自动 1M/预算台账"。
- 空输入教学 chip 从"一整行"改为 placeholder 内联提示（`/ 命令 · @ 引用 · 拖入文件`），**只在首次会话出现 3 次**。

### 4.3 错位的具体清单

| 控件 | 现层级 | 应层级 | 位置 | 理由 |
|---|---|---|---|---|
| agent / team / swarm / mode 四按钮 | L1 | **L3**（合并成一个"编排"入口） | Composer:301–382 | 每会话改 0–1 次，却常驻每轮 |
| `ChatModelPicker` | L1 | **L2**（只读回显，点击展开） | Composer:467 / ChatView:193 | 与顶栏重复，且每轮不必改 |
| 空输入教学 chip | L2 | **L1（placeholder）** | Composer:79–110 | 占了最贵的一行，只为首次教学 |
| 上下文 meter + auto + pressure | L2×3 | **L2×1（合并）** | Composer:38/52、ChatView:41 | 三个组件说同一件事 |
| 工作台入口 | L1"更多"菜单（≤820px 才显示） | **L2 常驻图标 + 任务层入口** | Composer:403–412 | 现在等于桌面端没有入口 |
| 生成媒体 | L3（`+` 菜单内） | **L3（独立抽屉）** | AddMenu:99 | 它是"创作任务"，不是"附件" |

## 5. 消息级操作

### 5.1 现在能做什么（已实现）

| 操作 | 用户消息 | 助手消息 | 位置 |
|---|---|---|---|
| 复制 | ✔ | ✔ | UserMessage:114；`useCopyFeedback` |
| 引用（quote） | ✔ | ✔ | UserMessage:124 |
| 看原文（raw） | ✔ | — | UserMessage:135 |
| 编辑后重发 | ✔（流式中禁用） | — | UserMessage:145–151 |
| 重新生成 | — | ✔ | ChatMessageList:81 → `ChatView.regenerateMessage` |
| 分享单条 | ✔ | ✔ | ChatMessageList:45/82 |
| 从该轮分支会话 | — | ✔ | ChatMessageList:80 → `forkThroughTurnId(index)` |
| 回滚该轮文件改动 | — | ✔ | `TurnSummaryCard` → `useTurnChangeSet.revert` |

结论：**"分支""回滚"其实已经有了**——缺的不是能力，是**发现性**（藏在消息悬停菜单与小结卡里）。

### 5.2 缺什么，以及要不要动数据模型

| 缺口 | 价值 | 实现代价 | 是否动数据模型 |
|---|---|---|---|
| **从这条重来**（保留前文，重跑这一轮） | 高：改一个词就重跑，不必重开对话 | 复用 `regenerateMessage`，仅改锚点语义 | 否 |
| **改这条继续**（编辑用户消息 → 后续历史作废并重跑） | 高 | 需要"截断到第 N 轮 + 重跑"的语义 | **是**：会话需要 `turn_index` 可寻址（现在 UI 有 `turnId`，`forkThroughTurnId` 已在用） |
| **从这条分支**（新会话带上此前上下文 + 产物引用） | 高 | `fork` 已存在，缺"带上产物" | **是**：fork 需携带 `artifact_refs[]`（资产层引用），否则分支丢产物 |
| **把这条的产物提取到资产库** | 中高 | 产物已登记在 `artifacts` 表（`artifact.updated`），缺"提升为正式资产" | **是**：资产需要稳定 `asset_id` + `derived_from`（详见工作台文档 §6） |
| **把这条的消息节点固定到任务卡** | 中 | 纯 UI（任务卡引用 message_id） | 否 |
| **对比两条回答** | 中 | 前端 diff | 否（但需保存被覆盖的旧回答 → **是**） |

**边界**：本轮**不提议**改 `core/`。上表"是"的三条全部落在 webui 的会话/资产模型（前端 store + 本地持久化），
与"冻结期不出包"不冲突；但它们在**跨设备/跨端**时无意义（只存在本机），需在文档里写明这一点。

## 6. 空态、失败态、长会话退化

| 场景 | 现状 | 问题 | 目标 |
|---|---|---|---|
| **新会话** | `LandingHero` + `EmptyStateChips`（含最近工作区、建议任务、问候语） | 能力发现靠"猜"：没有"这台机器能做什么"的**能力清单** | 首屏 = 问候 + 3 个基于**本机已配置能力**的入口（有视频模型→"剪一条"；有 Blender→"建个模型"；否则隐藏，不展示死路） |
| **无模型可用** | `GatewayFailureBanner`、`SetupNeedList`、`SidebarSetupBanner` | 三处提示，措辞不同；输入框仍可输入，发送才失败 | 输入框**禁用 + 就地在 placeholder 说明原因 + 一个"去配置"按钮**（唯一入口） |
| **发送失败** | `retryNeedsManualResend` toast（ChatView:5467）；`ChatTurnRecoveryBanner` | 失败后消息状态与用户输入的关系不清（重发 vs 重试） | 失败消息保留在时间线上，带"重试本次 / 编辑后重试 / 删除"三选一；**不吞掉用户输入** |
| **上下文将满** | `ChatContextPressureChip`（≥95% 变红，点击 `compact`）+ `ChatContextMeter` | 两处阈值口径不同（meter 用 warningRatio，chip 用 pct） | 单一口径：`warningRatio` 一处计算；90% 提示、95% 强提示 + 一键压缩 |
| **上下文已压缩** | `CompactionEvent` 插在消息流里 | 压缩后用户不知道"丢了什么" | 压缩事件显示"保留 N 轮 + 摘要 X 字"，可展开原始摘要 |
| **几十轮之后** | `ConversationMinimap`（31 KB）+ `HistoryLoadSentinel` + `useDynamicWindow` | 有滚动定位，但**没有语义定位**（"上次停在哪个任务"） | 小地图按**任务/阶段**分段（不是按消息数）；重进会话时定位到"上次未完成的裁决" |
| **任务进行中切走再回来** | `ChatSessionRecoveryStatus`、`ChatTurnRecoveryBanner` | 恢复提示是横幅，不指向"恢复到了哪一步" | 恢复到"阶段 X/Y + 待裁决项" |
| **产出不合格** | `DeliverableGateCard`（task/）、`ApprovalCard` | 不合格原因在卡片内，未回流到消息结论 | 结论行直接写"未通过：原因"，卡片只放证据与操作 |

## 7. 与三层架构的接口

本审计的收口动作，全部指向同一组结论（细节见[任务工作台信息架构](./2026-11-09-task-workbench-ia.md)）：

1. 对话页的**结论行**要能承载能力状态（模型/档位/成本/缓存/N 次工具），否则永远要靠 popover。
2. **写入口唯一**：模型、模式、编排各留一个可改入口，其余改为只读回显。
3. 任务类能力（3D/视频/前端/电脑操控/PPT）在对话页只留**一张任务卡 + 一个打开动作**，
   画布本体进任务层；对话页不再内联可操作画布（`MediaEditPanel` 是历史例外，见画布文档 §4 的处置）。
4. 编排四按钮合并后，腾出的 L1 空间给"任务卡/工作台"，这才是"能力加了页面也要长"的落点。

## 8. 验收（可测断言）

1. 输入框 L1 图标按钮 ≤ 5 个（DOM 计数：`.chat-input-actions` 内 `.btn--icon`）。
2. 模型选择器在对话页只有 **1 个可改入口**（`ChatModelPicker` 带 `@update` 的实例数 = 1）。
3. 每条助手消息的主视图可见"模型 + 首字耗时 + 费用"三个数字，不打开 popover。
4. `CacheStrip` 在对话页有挂载点，且 coverage / requestHit 分列、tooltip 写清分子分母。
5. 消息悬停菜单含"从这条重来""分支"，且分支后产物引用数 > 0（分支带产物）。
6. 新会话首屏能力入口数 = 本机实际可用能力数（0 能力时**不显示**假入口）。
7. 无模型时输入框 `disabled=true`，且页面只有 1 个"去配置"跳转。
8. 100 轮会话滚动到顶后，小地图仍按任务分段渲染（分段数 = 任务数，不为 1）。

## 9. 未验证 / 未知

- `artifact_progress` 只核对到 `useChatPlans.ts` 消费点，**未核对**它在 `PlanRunRibbon` 的实际渲染样式与时序。
- `ChatContextMeter` 的 `warningRatio` 与 `ChatContextPressureChip` 的 `pct` 是否同源：只读到两处各自计算，**未追到同一函数**。
- `RouterFxStrip`（41 KB）的路由决策展示范围未逐行读，只能确认"入口深"。
- 移动端（≤820px）布局只按代码注释推断，**未在浏览器里实测**。

## 10. 决策台账

| 编号 | 决策 | 理由 | 影响面 |
|---|---|---|---|
| A1 | 对话页不新增一级页面 | 用户明确"不要增加页面"；能力靠对话与设置承载 | 全部 |
| A2 | L1 控件上限 5 个 | 每轮可用性与发现性冲突时，频繁操作优先 | Composer |
| A3 | 写入口唯一、读入口可多 | 重叠的根因是"多个写入口" | 模型/模式/编排 |
| A4 | 模型/档位/成本下沉到消息头 | 主视图必须能回答"这轮怎么跑的" | AssistantMessage |
| A5 | 视频剪辑面板不动路由（保留 guard） | 现有守卫锁死"只能对话内存在"，改它需要单独决策 | media-edit |
| A6 | 消息级新操作只落前端模型 | 出包冻结，不动 `core/` | 会话 store |

## 11. 未决问题

- **Q1**：`ChatModelIndicator`（只读回显）与 `ChatModelPicker` compact（可改）在顶栏是否保留？保留会有第三个模型显示位。
- **Q2**：合并后的"编排"入口，默认展开还是折叠？折叠会降低 team/swarm 的发现性。
- **Q3**：缓存三条指标进 `TurnSummaryCard` 后，是否影响消息高度预算（当前小结卡已是 8 个指标）？
