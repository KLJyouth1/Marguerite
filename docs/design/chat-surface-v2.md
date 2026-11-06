# 对话面 V2：空间、版式与交互重做

> 范围：`webui/src/views/ChatView.vue`、`components/chat/*`、`styles/chat-surface-v2.css`。
> 不新增页面，不改 `App.vue` 与外壳布局计算，不改 `SystemMessage.vue` 的错误卡逻辑与消息顺序。

## 1. 现状诊断（改前）

度量方式：Playwright 临时脚本（会话内运行，未入库；数据落盘在 `docs/design/assets/chat-surface-v2/*-metrics.json`）。
同一会话、同一滚动目标，只比较版式变量。

| 视口 | 正文字宽 | 估算行宽 | 字号分布 | 每屏消息行 | 留白占比 | 主要问题 |
|---|---:|---:|---|---:|---:|---|
| 1024×550 | 857px | 108 字符 | 14 / 13 / 12px | 1 | 13% | 行太长；浮动输入面板压住正文 |
| 1280×600 | 917px | 115 字符 | 14 / 13 / 12px | 1 | 12% | 同上；控件簇两行 |
| 1440×900 | 980px | 123 字符 | 14 / 13 / 12px | 1 | 21% | 正文被拉成整屏横幅；右侧大片空白却没有阅读节奏 |
| 390×844 | 303px | 36 字符 | 14 / 13 / 12px | 1 | 23% | 输入面板高约 300px，正文只剩一条 |

逐项结论：

1. **垂直节奏**：所有消息行只隔 4px，组间与组内没有区别；用户与助手、同一轮连续消息读成同一层。
2. **留白**：宽屏留白全部堆在正文右侧，但没有承担「边注 / 元信息 / 证据」的功能；窄屏留白被输入面板吃掉。
3. **字号阶梯**：14px 正文与 13/12px 元信息只差 1–2px，角色层级靠颜色而不是字号建立。
4. **层级**：工具过程、结论、工件、元信息在同一列同权重铺开；长任务里「结论」被过程淹没。
5. **交互入口缺失**：复制/重试只在 hover 出现；没有引用；没有「查看原始」的用户侧入口；多选只能导出 PNG；命令面板没有会话内动作；`@` 只到文件/规则/会话，未覆盖工件。
6. **遮挡**：浮动 composer 是绝对定位，1440 下最后约 300px 正文被玻璃面板盖住；1024 下输入面板高达 230px，正文只剩 155px。

改前截图：[1024×550](assets/chat-surface-v2/before-1024x550-chat.png) · [1280×600](assets/chat-surface-v2/before-1280x600-chat.png) · [1440×900](assets/chat-surface-v2/before-1440x900-chat.png) · [390×844](assets/chat-surface-v2/before-390x844-chat.png)

## 2. 三版版式与选择

| 方案 | 形态 | 优点 | 为什么没选 / 选 |
|---|---|---|---|
| A. 双气泡对撞 | 用户右气泡、助手左气泡 | 实现成本最低 | 长任务里左右来回跳；工具/工件只能塞进气泡，层级无法建立 |
| B. 时间线脊柱 | 所有消息挂在一条垂直时间线上 | 过程感强，多智能体可展开 | 脊柱常驻占 24–32px，窄窗口最贵；把「阅读」与「执行」混成一条轴，长结论仍难读 |
| **C. 编辑区块（选定）** | 用户 = 左起任务简报；助手 = 过程 → 结论 → 证据 → 元信息 | 结论有独立阅读行宽；过程/工件是独立卡片；窄屏自然塌成单列 | **选它**：长任务要的是「先读结论、再按需展开过程」；多智能体的成员/工具/工件本来就是卡片；390px 下卡片铺满、正文 measure 放开，不需要为脊柱让宽度 |

落地要点：

- 用户消息改为左起「任务简报」：`--radius-card`、1px 对象边框、内侧 2px 强调条，不再与助手气泡左右对撞。
- 助手正文 `max-width: var(--chat-measure)`（68ch，实测 72 字符/行），过程/工件卡片仍可用满阅读列。
- 过程块（`assistant-activity`）与证据块（`msg-ai-ending`、`msg-media-card`、code frame）有独立卡片头与 12px 块内间距。
- 元信息（时间/模型/token）收进角色行与 hover 工具条，不再在正文里插行。

## 3. Token 与硬约束

新增层 `webui/src/styles/chat-surface-v2.css`，只作用于 `.chat.chat-surface-v2`：

- 间距：`--chat-space-1..5` = 4 / 8 / 12 / 16 / 24px；组间 16px（≤640 高为 12px）、组内 4px、块内 12px。
- 字号：内容 15px / 行高 1.72；元信息 `--fs-xs` 13px；标题 `--fs-lg` 19px。**最多三级**。
- 颜色：全部 `var(--token)` 或 `color-mix(in srgb, var(--token) …)`；对比度实测 16.83:1（`--text` on `--bg-surface`）。
- 圆角：全部 `--radius-*`；动效：`--dur-fast` 120ms / `--dur-base` 200ms，无裸时长、无裸 `ease`。
- 层级：应用级浮层只用 `--layer-aux`；不写裸 z-index。
- 动效：新消息入场 `chat-v2-block-in` 200ms；hover 工具条 120ms；流式光标改静态竖线，运行态圆点去掉无限 pulse；功能型加载 spinner 保留。
- 输入带：V2 把浮动 composer 改回预留 dock（scoped 原规则 (0,7,0)，设计层用局部 `!important` 压过），正文与输入面板实测间隙 4–54px。
- 右槽浮条：LineDock 右侧预留 56px，避免 1440 档「新增面板」压住产线条。

## 4. 四档视口与度量（改后）

| 视口 | 阅读区高 | 正文字宽 | 行宽 | 字号分布 | 组间/组内 | 每屏消息行 | 留白占比 | 输入面板与正文间隙 | 横向滚动 / 遮挡 |
|---|---:|---:|---:|---|---:|---:|---:|---:|---|
| 1024×550 | 299px | 612px | 72 | 15 / 13 / 12px | 12 / 4px | 2 | 62.5% | 4px | 无 / 无 |
| 1280×600 | 349px | 612px | 72 | 15 / 13 / 12px | 12 / 4px | 2 | 60.2% | 4px | 无 / 无 |
| 1440×900 | 427px | 612px | 72 | 15 / 13 / 12px | 16 / 4px | 2 | 61.7% | 54px | 无 / 无 |
| 390×844 | 420px | 303px | 36 拉丁字符（≈18 汉字） | 15 / 13 / 12px | 16 / 4px | 2 | 51.3% | 8px | 无 / 无 |

- `composerOverlapsThread=false`、`jumpOverlapsComposer=false`、`jumpOverlapsLastRow=false`、`overflowX=false`（四档一致）。
- 行宽从 108–123 字符降到 72 字符；字号从「14/13/12」改为「15/13/12」，正文与元信息拉开 2px。
- 每屏消息行 1 → 2（同一滚动目标），但正文行宽收窄，单行信息量下降——这是用密度换可读性。

改后截图：[1024×550](assets/chat-surface-v2/after-1024x550-chat.png) · [1280×600](assets/chat-surface-v2/after-1280x600-chat.png) · [1440×900](assets/chat-surface-v2/after-1440x900-chat.png) · [390×844](assets/chat-surface-v2/after-390x844-chat.png)

交互证据：[hover 工具条](assets/chat-surface-v2/after-1440x900-hover-toolbar.png) · [多选批量条](assets/chat-surface-v2/after-1440x900-multiselect.png)

## 5. 用户能看到 / 能点到的新入口

- 消息 hover / 键盘 focus：`复制 / 引用 / 重试 / 查看原始`（引用写入输入框，实测前 80 字为 `> …`）。
- `@`：文件 / 目录 / 规则 / 历史会话 / 专家 / 智能体；`Esc` 关闭候选，方向键 + Enter 选择。
- 输入框上方上下文条：模型（`model-indicator`）、工作区、运行模式（安全/完整切换）、工作位置。
- 键位语义：`Enter` 发送、`Shift+Enter` 换行、`Esc` 清空草稿（实测均通过）。
- 命令面板：`复制最后一条回复 / 回到最新 / 选择消息 / 导出对话 / 聚焦输入框`（仅 ChatView 挂载时可搜到）。
- 「回到最新」独立停靠，不压正文；多选横幅新增 `复制所选 / 导出所选 / 重跑所选`，保留 `保存 PNG`。
- 空态、历史/实时恢复、压缩失败各有独立视觉语言；错误卡本体仍由 `SystemMessage.vue` 负责（本线未改）。

## 6. 门禁

- `npm run check:architecture`：**exit 0**。color / motion / radius / theme contract / theme scope / cross-surface / i18n / rpc-contract 全过（12 主题）。
- `npm run check:shell`：**exit 0**，7/7 通过（1024×550、1280×600、1440×900 外壳几何 + 上下两向 + marguerite-night 安全区）。
- 定向单测：**70/70 通过**（AssistantMessage full-message、ChatComposer affordance/focus、UserMessage long-text、ChatMessageList layout、CommandPalette、chat-reading-column contract，以及 7 个 ChatView 测试文件）。
- `npx vue-tsc --noEmit`：**exit 0**（最终复跑；期间唯一红点是并发线正在改的 `ModalShell.test.ts`，对方修完后本线复跑通过）。

## 7. 仍不够好的地方

1. **`@` 工件还没进后端**：`context.references` 只返回文件/目录/规则/会话，前端未伪造工件引用；要真正支持需扩网关契约。
2. **1440 右侧留白偏多**：68ch 是刻意阅读行宽，但右侧 300px 目前只放了桌宠与「最新」；下一版可做边注（证据/时间线）而不只是留白。
3. **触屏工具条占一行**：`@media (hover:none)` 把工具条放回文档流，移动端每条消息多约 28px；可改为长按/单击气泡唤出。
4. **1024×550 做了渐进披露**：隐藏 `ModeHintBar`、`CommandDeck`、LineDock、用量脚注与免责声明，入口仍在命令面板/设置里；这是布局取舍，不是无损。
5. **多智能体表达仍是既有组件**：只重做了容器与卡片头，没有重排成员泳道/工具树；蜂群/团队的长过程仍可能很长。
6. **错误卡视觉未统一**：`SystemMessage.vue` 的错误卡逻辑与顺序由另一路维护，本线只给了容器级间距与失败态 token。
