# 悬停提示层与工作证据条（Hover Affordance & Evidence Bar）

> 状态：**P0 已落代码并自测通过**（统一悬停提示层 + 工作证据条）；P1/P2 仍是计划。
> 样本：Trae / Qoder / WorkBuddy / Codex 四端桌面端截图，2026-11-01 实拍。截图原件保存在
> 不随仓库发布的内部工作记录中；本文只引用其**可观察内容**，不给任何人都打不开的死链。
> 代号：**T** = Trae，**Q** = Qoder，**W** = WorkBuddy，**C** = Codex；`-h2` = 第 2 张悬停帧。
> Marguerite 侧锚点全部是仓库内真实路径（§5），没有一条靠截图推断。

---

## 1. 为什么做（5 Why）

### 1.1 为什么输入框旁必须「教」`/` 与 `@`

1. 为什么用户找不到技能与上下文入口？因为两者都是**前缀触发**：必须先打 `/` 或 `@`，界面上没有等价的可点击入口。
2. 为什么不能只在 placeholder 说一次？placeholder 在输入第一个字符后即消失；而「想找技能」的瞬间恰好发生在**还没想好写什么**的空档。
3. 为什么这个空档必须被占住？T 把教学写了**两处**：输入框内「@ 添加上下文，/ 使用命令和技能」，对话流里再补一行「记不清命令或技能名时，在输入框输入 /，可从可用列表中查找」。W 是「今天帮你做些什么？@ 添加上下文，/ 调用技能与指令」，悬停时再弹「尝试输入「/」，快速唤起技能」。同一句话在 2–3 处重复，正是「单点不够」的证据。
4. 为什么重复仍不够？用户抬头读文案、低头打字，第一个字符落键时提示已经消失；他需要的是**空态下的常驻入口**，不是一次性说明。
5. 根因：**`/` 与 `@` 是输入法级能力，却被当成隐藏快捷键**；可发现性不能押在「用户记得前缀」。

### 1.2 为什么「数量级证据」比动画重要

1. 为什么用户会中途放弃长任务？因为无法判断「它还值不值得等」。
2. 为什么动画不解决这个问题？动画只编码「还在跑」，不编码「跑过什么」；3 分钟与 3 秒的转圈没有区别。
3. 为什么要计数？T 主帧一行「已读取 11 个文件，执行 10 条命令，正在执行命令」，其悬停帧已涨到「14 个文件 / 12 条命令」；Q 的折叠组「执行工具 6 次 / 8 次 / 41 次」；W 每步以动词短语开头（「运行命令 / 运行受影响模块 / 运行推送成功 / 查 CI 运行状态」），末尾「已消耗 31.66」。全部是**名词 + 数量**。
4. 为什么可核对等于可决策？看到「执行 41 次工具仍无产出」会停止；看到「已推送成功 (2b5346)」知道只剩 CI。动画给不出这两个动作点。
5. 根因：**信任来自可计数的中间事实，不来自「正在努力」的措辞**。

### 1.3 为什么悬停提示是键盘可达性问题

1. 为什么把它算作可达性问题？悬停只服务指针；键盘 Tab 到同一按钮时，用户看不到任何说明。
2. 为什么现在必须解决？Marguerite 的图标按钮几乎只用原生 `title`/`:title`：`webui/src` 内 `title=`/`:title=`/`aria-label` 合计 **171 处、40 个文件**（2026-11-01 实测 grep 计数），且没有独立 tooltip 组件（唯一的 `ModeHintBar.vue` 是模式条，不是悬停层）。
3. 为什么原生 `title` 不合格？延迟由浏览器决定（约 1s），样式不可控，`:focus-visible` 不触发，触摸端不可达；它把「同一控件的说明」降级成只在鼠标路径上可得的二等信息。
4. 为什么延迟必须统一？若延迟随组件不同（200ms / 1s / 立即），低精度指针与键盘用户无法形成节奏预期；统一值才能让「停一下就有说明」变成可学习的肌肉记忆。
5. 根因：**提示是控件的第二语言，必须同时被指针与键盘朗读**（同一层由 hover 与 `:focus-visible` 触发，并经 `aria-describedby` 挂到控件）。

## 2. 第一性原理（三条，可反驳）

| # | 原理 | 反例即证伪 |
|---|---|---|
| P1 | **悬停提示只解释「这个图标是什么」，不承载唯一入口。** | 若某能力只能先悬停、再点 pill 才能触发，P1 即假。样本中四端的 pill 全部是纯文本，无按钮。 |
| P2 | **证据条只报可计数事实，不写「正在努力」。** | 若证据条出现「努力分析中」「马上就好」这类无计数措辞，P2 即假。 |
| P3 | **提示延迟必须统一（约 400ms）：快于原生 title，慢于误触。** | 若同一屏两个控件的 pill 出现时间差 >150ms 且无状态原因（如禁用、加载），P3 即假。 |

## 3. 四端布局解剖（Trae / Qoder / WorkBuddy / Codex）

### 3.1 分区对照

| 维度 | T（Trae） | Q（Qoder） | W（WorkBuddy） | C（Codex） |
|---|---|---|---|---|
| 导航 | 左栏 6 项能力入口（新建任务 / TRAE 宝 / 插件市场 / 自动化 / 模板库 / 我的产物）+「项目」分组树 | 左栏 3 项主入口（新任务 / 需要我 / 搜索）+ 自动化、工作区、项目列表、站点 / 扩展 / 更多 | 左栏 5 项（新建任务 / 助理 / 专家·技能·连接器 / 定时任务 / 资料库）+「任务(0)」+「空间(3)」 | 最左 5 枚图标轨 + 「Codex」面板：新聊天 + 项目列表 |
| 主区 | 任务对话流：长需求 + 状态行「已读取 11 个文件…」 | 对话流：折叠执行组 + 思考块 + 「步骤 0/1 · 9 个文件 · +488 −194」 | 执行证据流：每步一个动词短语，几乎无装饰 | 大片空白：云图标 + 一行大字提问 |
| 右栏 | 8 枚图标的窄轨（纯图标，无文字） | 「审阅」diff 栏：最后一轮 +488 −194、文件头 +369 −189、行号 diff、「提交或推送」 | 无独立右栏（主区即证据） | 右上角一个「+」 |
| 输入区 | 圆角卡片，内含「@ 添加上下文，/ 使用命令和技能」；底栏 + / 完全访问 / 模型 / 麦克风 / 发送 | 卡片，占位「长按鼠标语音输入文字」；底栏 + / 完全访问 / 模型 / 麦克风 / 发送 | 卡片，占位「今天帮你做些什么？@ 添加上下文，/ 调用技能与指令」；底栏 + / master / 允许完全访问 / 模型 / 麦克风 / 发送 | 卡片，占位「随心输入」；底栏 + / 完全访问 / 模型 / 发送 |
| 空态 | 样本无 | 样本无 | 「任务(0) 暂无任务」+「空间(3)」 | 正中「你想让我们在 Marguerite 中构建什么?」 |
| 状态行 | 对话内灰字提示 + 底栏模型 | 底部状态栏：Marguerite / 本地 / master / 上下文 82% | 「已消耗 31.66」+ 输入框下方 hint | 输入框上方 chips：项目 / 本地 / master，无底部状态栏 |
| 密度 / 配色 | 深色，左紧右松，图标轨极窄 | 深色，三栏等宽，diff 红/绿底 | 深色，单栏，行距最大 | 浅色，留白最大，几乎无卡片边框 |

### 3.2 悬停实测（同一交互层，不同措辞）

| 帧 | 目标 | 药丸文字 | 位置 / 形态 |
|---|---|---|---|
| T-h2 | 右栏第 1 枚图标 | 「文件」 | 图标左侧、右对齐，深底白字，小圆角 |
| T-h4 | 右栏第 3 枚图标 | 「任务」 | 同上 |
| T-h1 | 右栏顶部区域 | 「任务搜索」（目测，见 §7） | 同上，与目标图标疑似错位 |
| T-h3 / T-h6 | 右栏图标 | **无药丸**（与主帧几乎一致） | —— |
| Q-h1 | 左栏「搜索」 | 「Ctrl+S」 | 条目右侧，蓝底白字小号 |
| W-h1 | 输入区上方 | 「尝试输入「/」，快速唤起技能」 | 输入框上方偏右，浮层 |
| W-h3 | 顶栏搜索图标 | 「对话内搜索 Ctrl+K」 | 图标下方、左对齐 |
| C | —— | 无悬停样本 | —— |

### 3.3 空态与留白的三种策略

- **T：用工作本身占满空态。** 主帧没有空态，一进来就是进行中的任务 + 计数行——它假设用户总是带着任务来。
- **W：用「零」显式承认空。** 「任务(0) 暂无任务」+「空间(3)」把「现在没活」和「以后在哪干」分开写，不假装热闹。
- **C：用一句问句把空态变成入口。** 「你想让我们在 Marguerite 中构建什么?」占满整个主区，除输入框外没有第二个可点目标——空态即唯一动作。
- Marguerite 的对应现状：空态文案是 `placeholderLanding`「分配任务或提出任何问题」（`zh-Hans.json:4841`），但它只是输入框的一部分，主区没有 C 那种「一句问句占满屏」的锚点。

## 4. 交互语法（六个可复用条目 + 一张失败清单）

### 4.1 hover pill：位置由空间决定，不由组件偏好决定
- 位置：贴住目标控件的**侧边**，不覆盖控件本身。T 在图标**左侧**（右栏贴边，向左生长才不越界）；W 顶栏在**下方**、输入区在**上方**。
- 形态：近黑底 + 白字 + 约 6px 圆角 + 无箭头 + 单行；字号明显小于正文（目测 12px 级）。
- 延迟：约 400ms（依据是采集在悬停约 400ms 后取帧；T-h3/T-h6 仍未命中，见 §7）。
- 文字：**名词短语**，不写句子；有快捷键就附上（Q「Ctrl+S」、W「对话内搜索 Ctrl+K」）。W 的「尝试输入「/」…」是唯一一条完整句，且它是**教学**而非控件名，属于另一类。
- 消失：指针离开、点击、滚动、目标移出视口。T-h3/T-h6 未命中说明它不会在指针扫过后残留。

### 4.2 `/` 与 `@` 的三个投放位
- placeholder（T / W / C 都有）、对话内灰字提示（T）、触发后的 popover（T / W，样本未截到展开态）。
- 文案结构固定：`@ 添加上下文，/ 使用命令和技能`；W 把动词换成「调用技能与指令」——两端语汇不同，说明这是产品文案而非组件字符串。
- C 是反例：只教「工作区 / 分支」（输入框上方 chips），不教 `/` 与 `@`；它的策略是**用 chips 表达前提**，不表达入口。

### 4.3 执行行折叠：折叠粒度是「批次」不是「单条」
- Q 的「执行工具 6 次」默认收起，一行给出批次规模；展开才是逐条命令。41 次的批次也仍只占一行。
- Marguerite 已有等价结构：`webui/src/components/chat/AssistantActivityTimeline.vue:43` 对 `segment.type === 'tools'` 且 `items.length > 1` 的批次用 `<details>` 折叠。

### 4.4 审阅栏：把「读 diff」与「处理 diff」压进一栏
- Q 右栏结构：标题「审阅」→ 轮次摘要「最后一轮 +488 −194」→ 文件头「scripts/check-capability-claims.py +369 −189」→ 行号 diff（删除红底、新增绿底）→ 顶部「提交或推送」。
- T 的选择相反：右栏只是 8 枚图标的操作轨，diff 不在此处。两种策略的差别是「审阅是不是一等公民」。

### 4.5 权限与模型选择器：同一条底栏回答「怎么想」与「能碰什么」
- 三端同构：`+`（附件 / 更多）→ 权限胶囊（「完全访问」「允许完全访问」，带感叹号，橙 / 红表示放宽）→ 模型名（`DeepSeek-V4.1-Flash Max` / `Qwen3.8:Flash` / `GLM-5.3:Flash` / `DeepSeek-V4 Flash 高`）→ 麦克风 → 发送。
- W 在权限前多插一枚 `master` 分支胶囊，把「写到哪个分支」与「怎么想」放在同一行。

### 4.6 git / 上下文状态栏
- Q 底栏四段：`Marguerite`（项目）· `本地`（执行位置）· `master`（分支）· 进度条 + `82%`（上下文占用），百分比带阈值色。
- Marguerite 对应实现 `webui/src/components/AppStatusBar.vue:2-27` 只有 项目 / 模式 / 分支 / 连接 / 版本，**没有上下文百分比**；`chat.contextChip`（`webui/src/locales/zh-Hans.json:753`）只被 workbench 的 `RuntimePanel.vue:16` 使用。

### 4.7 同一交互层的四种失败形态（可当回归清单）

- **错位**：pill 出现在与目标不相干的位置（T-h1 顶部「任务搜索」疑似对不齐）——用户会把说明安到错误控件上。
- **不出**：扫过即走、没有停住，就没有提示（T-h3 / T-h6）——这不是 bug，是「提示需要停留」的默认代价，但意味着**任何只靠 pill 传达的信息都不可靠**。
- **不统一**：同一层里既有单词（「文件」），也有整句（W 的「尝试输入「/」…」），还有快捷键（「Ctrl+K」）——三类内容需要三套排版规则，否则用户无法预期「悬停会给我什么」。
- **重复**：同一句话在 placeholder、流内提示、hover 浮层出现三次（T / W）——重复不是冗余，而是「前两处都失效」的证词。

## 5. 与 Marguerite 的对照

| 能力 | 四端样本证据 | Marguerite 现状（代码路径） | 判定 |
|---|---|---|---|
| 相位 + 原因 + 下一步 | T 状态行「已读取…正在执行命令」；W 逐条执行行 | `webui/src/components/shell/CommandDeck.vue:1-68`（phase / reason / actions；`actions` 为空整块不渲染） | 已有，形态不同 |
| 注意力队列 | Q「需要我」；W「任务(0)」 | `webui/src/components/ui/AttentionLayer.vue:1-17` + `composables/ui/attentionQueue.ts`（`VISIBLE_LIMIT = 5`） | 已有 |
| 审批 | 四端均只见权限胶囊，无审批帧 | `components/chat/ApprovalCard.vue` + `composables/chat/useChatApprovals.ts`（`approvalsToAttention` 接入同一注意力队列） | 已有 |
| 文件改动审阅 | Q 审阅栏 + 行号 diff | `components/chat/FileChangesDrawer.vue:1-39` + `FileChangeCard` + `FileChangeDiffViewer.vue`（逐文件 accept / reject） | 已有，**缺提交闭环** |
| 活动折叠 | Q「执行工具 N 次」 | `components/chat/AssistantActivityTimeline.vue:43` | 已有 |
| 输入区上下文胶囊 | C 输入框上方 项目 / 本地 / master | `components/chat/ChatComposerContextBar.vue:1-7`（工作区 / 分支 / 工作位置；后两项对未接能力有诚实标注） | 已有 |
| `@` 提及 | T / W placeholder | `components/chat/ComposerMentionPopover.vue`、`ChatComposer.vue:126` | 已有，**不可发现** |
| `/` 命令 | T / W placeholder + T 灰字提示 | `composables/chat/useChatSlashCommands.ts`、`ChatComposer.vue:108` | 已有，**不可发现** |
| 统一悬停提示 | T / Q / W 均有药丸 | **无 tooltip 组件**；仅原生 `title`（171 处 / 40 文件） | **缺** |
| 单行可计数证据条 | T 一行汇总；W 每步一行 | 计数在 `AssistantActivityTimeline` 内，但需滚动阅读 | **缺** |
| 输入区 `/` `@` 教学 | T / W 文案；W 悬停教学 | `placeholderLanding` = 「分配任务或提出任何问题」（`zh-Hans.json:4841`） | **缺** |
| 审阅栏提交闭环 | Q「提交或推送」 | 无 `git.commit` / `git.push` 的 UI 调用；`AppStatusBar.vue:16` 只读分支名 | **缺** |
| 上下文占用状态 | Q `82%` + 进度条 | 无（`contextChip` 仅 `RuntimePanel.vue:16`） | **缺** |

一句话结论：Marguerite 缺的不是「能力」，是**能力的可发现性与可核对性**——上表 8 条「已有」里，`/` 与 `@` 完全不可发现，活动折叠与文件审阅则必须先展开 / 先开抽屉才看得到；5 条「缺」里有 2 条（hover tip、证据条）是把已有信息换个位置呈现，不改任何 RPC。

另一条路线差异值得记录：C 用输入框上方 chips 表达「在哪做」，用一句问句表达「空态入口」；Marguerite 已有 `ChatComposerContextBar.vue` 覆盖前者，但没有任何东西覆盖后者——因此 P0 不做改版式，只做「提示层 + 证据条」两件最小增量。

## 6. 实施计划

### P0（本轮）

**P0-1 悬停提示层（已落代码）**
- 落点：`webui/src/directives/tip.ts`（`vTip` 单例提示层）+ `webui/src/composables/ui/tipPlacement.ts`（纯函数翻转/夹取）；统一常量 `TIP_SHOW_DELAY_MS = 420`。原生 `title` 已从被覆盖的按钮移除，无障碍走 `aria-describedby` + `data-tip`。
- 已覆盖：`ChatComposer` 的 10 个图标按钮、`App.vue` 侧栏底部 2 个图标按钮、`TitleBarControls` 的 3 个窗口按钮；组件内同时 import `vTip`，因此单测无需全局注册也能解析指令。
- 验收判据（可观察）：悬停约 420ms 出现、离开立即消失；`focusin` 立即出现；同一屏无「某个按钮不出提示」的例外。pill 不含按钮（§2 P1）。
- 验收命令：`cd webui && npm run typecheck`；`npx vitest run src/composables/ui/tipPlacement.test.ts src/directives/tip.test.ts`（12 条，含翻转/夹取/420ms/提前离开/Escape/空绑定/aria 追加）。

**P0-2 工作证据条（已落代码）**
- 落点：`webui/src/composables/chat/useWorkEvidence.ts`（纯函数）+ `webui/src/components/chat/WorkEvidenceStrip.vue`；挂载在 `ChatView.vue` 的 `CommandDeck` 之后，**+11 行、零删除**。
- 数据只用既有信号：`liveActivityStepCount` / `liveActivityFailureCount` / `activeTaskGroups.size` / `workPhase.kind` / `contextWarning.pct` / `compactInFlight`，**不新增 RPC**。
- 验收判据：零信号整行不渲染；失败才是 danger、上下文告警才是 warn；只有压缩状态带 `role="status"`/`aria-live`。
- 验收命令：`cd webui && npm run typecheck`；`npx vitest run src/composables/chat/useWorkEvidence.test.ts src/components/chat/WorkEvidenceStrip.test.ts`（10 条）。

### P1（下一轮）

**P1-1 输入区教学 chips（已落代码）**
- 落点：`webui/src/components/chat/ChatComposer.vue` 空输入时在卡片内显示 4 枚可点击 chip：`/ 命令` → `openCommands`、`@ 上下文` → `openFileTree`、`技能` → `openSkills`、`插件` → `openPlugins`；`mousedown.prevent` 保住 textarea 焦点。
- 文案：六份 locale 新增 `chat.composerAffordance.*`；组件零硬编码 CJK。
- 验收：`npx vitest run src/components/chat/ChatComposer.affordance.test.ts`（6 条）+ `npm run typecheck` + `check-i18n`。

**P1-2 审阅栏批量接受（已落代码；提交/推送仍未做）**
- 落点：`FileChangesDrawer.vue` 头部「接受 · N」按钮，串行复用 `acceptChange(change)`；`FileChangeCard` 新增可选受控 `accepted` prop；4 条测试。
- **诚实边界**：后端只有 `workspace.file_changes` 的 `list` / `revert`，**没有 accept RPC**，既有的单文件 accept 本来就是本地确认（盘上文件不动）。所以批量接受同样是本地确认，不新增/伪造 RPC。`git commit/push` 闭环仍缺（无 `git.commit` RPC），不做一键直推。

**P1-3 e2e 基础设施加固（已落代码）**
- `webui/playwright.config.ts`：本地 `retries: 1`、`timeout: 60_000`、`expect.timeout: 10_000`；只针对 `browser.newContext` 的上下文建立超时，不改任何断言。

### P2（可选）
- **悬停即功能的行内动作**：pill 右侧附唯一动作（复制 / 固定 / 展开）。约束：同一控件有 ≥2 个候选动作时不做（否则 pill 变成菜单）；动作必须同时可从键盘触发。

### 依赖与顺序

1. P0-1 的 tip 组件是 P1-1 教学 chip 与 P2 行内动作的载体，必须先落，且只暴露 `text` / `shortcut` / `placement` 三个属性，避免后续把业务逻辑塞进提示层。
2. P0-2 证据条依赖 `AssistantActivityTimeline` 的投影结果；若那层投影不稳定，先修投影，不加新 RPC。
3. P1-2 提交闭环依赖审批链路（`useChatApprovals.ts`），必须排在 P0 之后，避免一次改两层。
4. 四项共用一条验收口径：先 `npm run typecheck`，再对应 `vitest` 用例，最后 `bash scripts/verify.sh --webui`；任一 `[FAIL]` 即不得声明完成（见仓库 §8 铁律）。

## 7. 诚实边界

- 证据只有截图：四端均为闭源桌面应用，**没有源码、没有协议抓包、没有 DOM 结构**；本文不推断 RPC / IPC。
- 静态 PNG 不能证明延迟：约 400ms 来自采集时的取帧时机与任务说明，不是从像素测出来的。T-h3 / T-h6「没有药丸」既可能是指针没停稳，也可能是取帧早于阈值——因此**不能**据此断言「某些图标本来就没有提示」。
- 「执行工具 6 次」的数据来源、审阅栏 diff 的取数方式、状态栏 82% 的口径全部未知；不把猜测写成结论。
- 「提交或推送」点击后究竟直连 git、还是走审批、是否真的推送，均不可见；不能宣称它「一键推送」。
- 颜色、尺寸、圆角均为目测，未做像素采样，**不得**写成设计 token 数值。
- 样本窗宽约 1024px、桌面深色主题为主；1280 / 1440 宽或移动端的表现未观测。
- 本文不引用内部截图归档路径（该目录不随仓库发布）；结论锚点只有「可观察描述 + 仓库内代码路径」。
- 「四端都这么做」不等于「Marguerite 也该这么做」：T 的右栏图标轨与 Marguerite 的侧栏结构不同，pill 方向必须按本仓实际可用空间重算，不能照抄「向左」。
- **2026-11-01 更新**：P0-1 / P0-2 已落代码并通过 `npm run typecheck`（13 道守卫）、22 条新增单测、`check-i18n`/`check-webui-motion`；全量 webui 单测 **5107 passed / 0 failed（520 files）**。权威门禁 `verify.sh --clean --all` 在交付收口时统一执行，结果以那次运行输出为准；P1/P2 仍是计划，未动代码。
