# 对话页 · 逐像素提示词

> 路由：`/chat`（会话）、`/chat/new`（草稿/落地）。组件：`webui/src/views/ChatView.vue`、`components/chat/**`。
> 样式权威：`styles/chat-view.css`、`styles/chat-surface-v2.css`、`styles/chat-shared.css`、组件 scoped `<style>`。
> 截图实况：`marguerite-night` 主题、1920×1080、`devicePixelRatio=1`。

---

## 0. 页面骨架

| 对象 | 位置 | 是什么 | 具体值 | 来源 |
|---|---|---|---|---|
| 对话容器 `.chat` | 内容区内，撑满 | 圆角面板 | `height:100%`；`border:1px solid var(--border)`；`radius:var(--radius-lg)`（`marguerite-night` = 20px）；`shadow:var(--shadow-sm)`；`background:var(--bg-surface)` | `chat-view.css:1-39` |
| 阅读带 | 对话中部 | 正文/卡片/输入共用竖带 | `--chat-band:704px`；`--chat-gutter:64px`；`--chat-gutter-end:24px`；左右居中由 `padding-inline: max(0, (100% - 704px - 128px)/2)` 完成 | `chat-surface-v2.css:41-60` |
| 转写区 `.chat-thread` | 阅读带内 | 纵向滚动列 | `padding-block:24px 48px`；`gap:0`；`overflow-anchor:none`；滚动条宽 10px | `chat-surface-v2.css:62-69`、`chat-view.css:452-454` |
| 标题栏 `.chat-header` | 对话顶部 | 标题/会话操作 | 高 48px；左右 padding 20px；右保留 `--topbar-right-reserve` | `chat-view.css:77-94` |
| 输入带 `.chat-composer` | 对话底部 | 输入区容器 | v2：`padding-block:8px 16px`；`--composer-min-height:6.5rem` | `chat-surface-v2.css:445-464` |

验收：
- `.chat` 高度 = 内容区高度；不得出现页面级双滚动条。
- 1440×900 下首条消息左边界 = 内容区左 + 64px；右边界 ≤ 容器右 − 24px。
- 滚动时列宽不因滚动条出现而跳动（`scrollbar-gutter:stable`）。

禁止项：
- 用 `margin:0 auto` 把正文推到屏幕几何中心。
- 正文行宽超过 75ch。
- 在 `.chat` 上再套一层 `overflow:auto`。

---

## 1. 落地页（`/chat/new`，无消息）

### L-01 落地页整组

| 项 | 内容 |
|---|---|
| 对象 | `.chat.chat--new-landing` |
| 位置 | 内容区内，纵向居中偏上 |
| 是什么 | 问候/主智能体/说明/建议卡/输入区的居中叙事列 |
| 具体值 | `justify-content:center`；`gap:clamp(8px,1.8vh,18px)`；`padding:clamp(4px,1.5vh,24px) 0 clamp(12px,5vh,64px)`；叙事列宽 `min(100% - 48px, 45rem)` |
| 态 | 默认；`chat--meta-setup` 时改为 `flex-start`、`gap:0`、`padding:12px 0`，隐藏 `.chat-body` |
| 验收 | `.chat--new-landing` 的 `justify-content` 为 `center`；首屏全部内容（含输入卡）可见且不越过底部；1440×900 下建议卡底边不被裁切 |
| 禁止项 | 内容超出可用高度后把问候语裁掉且不可滚；用 `overflow:hidden` 硬切 |

### L-02 问候与主智能体

| 项 | 内容 |
|---|---|
| 对象 | `.empty-state__greeting`、`.empty-state__agent`、`.empty-state__lead` |
| 位置 | 叙事列顶部，居中 |
| 具体值 | 问候 `clamp(28px, 1rem + 1.8vw, 36px)` / 600 / `--font-display`；主智能体 `11px` / mono / `letter-spacing:.04em` / `--text-muted`；说明 `14px` / `--text-dim` / `max-width:38ch` / 行高 1.5；行距 `gap:8px` |
| 态 | 入场 `500ms`（`--dur-base × 2.5`）`--ease-out`，`filter:blur(5px)→0`、`translateY(7px)→0`；`prefers-reduced-motion` 下取消 |
| 验收 | 问候字号在 1440 下计算为 36px；主智能体圆点 5×5px，外环 3px accent@18%；说明行宽 ≤38ch |
| 禁止项 | 用 19px 当主标题；主智能体与问候同一字重；动画超过 600ms |

### L-03 建议卡（空态芯片）

| 项 | 内容 |
|---|---|
| 对象 | `.empty-state__chips`、`.empty-state__chip-card`、`.empty-state__chip` |
| 位置 | 说明下方，`margin-top:12px` |
| 具体值 | 网格 `repeat(auto-fit, minmax(9rem,1fr))`；`gap:8px`；`min-height:36px`；卡片 `padding:12px`；`border:1px solid var(--border)`；`radius:var(--radius-card)`；`background:var(--bg-elevated)`；图标 28×28、`radius:var(--radius-control)`；标题 14px/600/行高1.35；说明 11px/行高1.45/`--text-muted` |
| 态 | 默认；悬停卡片 `background:var(--bg-hover)`、边框 accent@40%、箭头从 `opacity:0, translateX(-3px)` 到 `1,0`（120ms）；`:focus-visible::after` 显示 `--focus-ring`；禁用 `opacity:.72`、光标 default |
| 验收 | 整张卡可点（`::after` 铺满）；点击热区 = 卡片矩形；键盘 Tab 后焦点环覆盖整卡；1440 下三张卡同行 |
| 禁止项 | 只让图标可点；说明文字不可点；悬停时卡片位移导致布局抖动 |

### L-04 落地页输入区

见 `pages/chat-composer.md` § C-01。落地页输入卡 `min-height:168px`、`radius:var(--radius-modal)`（`marguerite-night`=24px）、`box-shadow:var(--shadow-lg)`、宽度 `min(100% - 48px, 820px)` 居中。

---

## 2. 空会话（`/chat`，无消息）

### C-02 空态卡

| 项 | 内容 |
|---|---|
| 对象 | `.chat-empty` |
| 位置 | 转写区首个块，左起 |
| 具体值 | `width:100%`；`max-width:var(--chat-col-start)`；`margin-inline:var(--chat-gutter) auto`；`padding:16px`；`border:1px solid var(--border)`；`radius:var(--radius-lg)`；`background:transparent`；`font-size:14px`；`text-align:start` |
| 态 | 无消息；`chat-empty__lead` 与 `.empty-state__constellation` 在 `chat-surface-v2` 下 `display:none` |
| 验收 | 卡片左边界与正文同一起排点；背景透明，只有 1px 边界；不出现虚线框 |
| 禁止项 | 用 19px/600 当「暂无消息」标题；白底导致内层建议卡失去浮起感 |

---

## 3. 草稿态

### D-01 草稿输入

| 项 | 内容 |
|---|---|
| 对象 | `.chat-textarea` |
| 位置 | 输入面板内 |
| 具体值 | `width:100%`；`min-height:68px`；`max-height:160px`；`padding:16px 16px 6px`；`font-size:16px`；`line-height:1.5`；`resize:none`；`outline:none`；`background:transparent` |
| 态 | 空（placeholder `--text-dim`）；有字；聚焦（面板 `border-color:var(--border-focus)`）；达 160px 后内部滚动；`maxlength=100000` |
| 验收 | 1 行时高度 68px；输入 5 行后不再增长，出现内部滚动；长按换行不撑破面板 |
| 禁止项 | 手动拖拽 resize；超过 160px 继续撑高；placeholder 用正文色 |

### D-02 草稿发送状态

| 项 | 内容 |
|---|---|
| 对象 | `.chat-send-btn` |
| 位置 | 输入面板右下 |
| 具体值 | 34×34；`radius:var(--radius-full)`；未就绪 `background:var(--bg-hover)`、`color:var(--text-dim)`；就绪 `background:var(--accent)`、`color:var(--accent-foreground)` |
| 态 | 默认（灰）/ 就绪（主色）/ 悬停（`--accent-hover`）/ 禁用（`opacity:.5`，`cursor:not-allowed`）/ 流式中变停止（`btn--danger`） |
| 验收 | 空输入时 computed `background` = `--bg-hover`；有字后变 `--accent`；点击后 120ms 内切换为停止键 |
| 禁止项 | 空输入时发送键高亮；禁用后仍可点击；停止键与发送键同时出现 |

---

## 4. 流式回复

### S-01 助手正文

| 项 | 内容 |
|---|---|
| 对象 | `.msg-ai-text` |
| 位置 | 阅读带内，左起 |
| 具体值 | `max-width:68ch`；`font-size:16px`；`line-height:1.72`；段距 12px；首段 `margin-top:0`、末段 `margin-bottom:0` |
| 态 | 流式中显示 2px accent 竖线光标（`animation:none`）；完成后光标消失；长内容按虚拟窗口渲染 |
| 验收 | 行高计算值 27.52px；段距 12px；光标宽 2px、不闪烁；最后一行不被输入带覆盖 |
| 禁止项 | 1s 闪烁光标；行宽超过 68ch；段距 6px（过挤） |

### S-02 流式工具行

| 项 | 内容 |
|---|---|
| 对象 | `.assistant-activity`、`.tool-row` |
| 位置 | 正文前的过程块 |
| 具体值 | `padding:8px 12px`；`border:1px solid var(--hairline)`；`radius:var(--radius-card)`；`background:color-mix(bg-elevated 58%, bg-surface)`；运行点 3px 外环 accent@18% |
| 态 | 运行中（静态强调色）/ 完成（边框过渡）/ 失败（danger 边框 + 7% 底 + 2px 内嵌左边） |
| 验收 | 工具运行→完成只变边框/底色，200ms；无 shimmer 循环；失败行有可读错误文本 |
| 禁止项 | 循环骨架闪烁；把失败画成成功绿 |

---

## 5. 长任务与编排卡（截图重点）

### O-01 编排运行卡

| 项 | 内容 |
|---|---|
| 对象 | `.orch-run`（`OrchestrationRunCard.vue`） |
| 位置 | 转写区运行卡列表，左起，宽度跟随阅读列 |
| 具体值 | `width:min(100%, 820px)`；`max-width:var(--chat-col-start)`；`margin-inline:var(--chat-gutter) auto`；`margin-block:0 10px`；`padding:18px`；`border:1px solid accent@24%`；`border-left:2px solid accent@55%`；`radius:var(--radius-md)`（`marguerite-night`=12px）；`background:accent@4%`；`font-size:12px` |
| 态 | `running`（accent）；`completed`（ok）；`failed`（danger）；`partial`（warn，边框/状态/进度条全走 warn） |
| 验收 | 卡片左边界 = 正文左边界；宽 ≤820px；`partial` 下状态色为 warn，不得为 ok；进度条 4px 高、圆角胶囊；不确定态用 38% 光条循环（1800ms） |
| 禁止项 | 卡片 `margin:0 auto` 居中；`partial` 用成功绿；分母未知时画 0% 假进度 |

截图实况（`marguerite-night`，1920×1080）：
- 卡片 `shot(750..1430, 132..268)` ≈ **680×136**，`radius` 约 12px。
- 标题行：`蜂群` 胶囊 + `⚠ 已完成，但 5 名成员失败`（warn）+ `279s` + 右侧 chevron。
- 第二行：`进行`（19px 左右，粗体）。
- 第三行：`这次会开 5 个成员。`
- 进度条：全宽，金色（warn），右侧 `5/5`。
- 底部：`5 名成员 · 45 次工具调用 · 5 次失败`，其中成员数与失败数为 warn。
- **矛盾**：状态胶囊说「已完成」，正文标题仍写「进行」；进度条 5/5 却称「5 名成员失败」。这是状态机文案不一致（G-03）。

### O-02 运行卡与输入区的关系

| 项 | 内容 |
|---|---|
| 对象 | `.chat-orch-runs` 与 `.chat-composer-dock` |
| 位置 | 同一纵向流，卡在上、输入带在下 |
| 具体值 | 卡 `margin-block:0 10px`；转写区底部 `48px`；输入带 `padding-block:8px 16px` |
| 态 | 无消息时两张卡同时出现在居中落地组内 |
| 验收 | **卡片族硬规则**：同一对话页内，编排卡、输入卡、消息卡、空态卡必须共用同一列宽与同一左基线——`left` 差 ≤2px、`width` 差 ≤2px；进度卡底边与输入卡顶边间距 8–16px；输入卡不被进度卡覆盖 |
| 禁止项 | 两张卡重叠；卡宽差 12px 以上；对称缩进导致左基线不齐；卡片各自 `margin:auto` 居中；进度卡贴住输入卡边框 |

截图实况：进度卡底 `268`，输入卡顶 `416`，间距 **148px**；两者水平范围 750..1430 与 738..1442，左差 12px、右差 12px。视觉问题不是重叠，而是**两张浮卡悬在 416px 空白画布中、上下无锚点**（G-04）。

---

## 6. 失败态

### F-01 会话恢复错误卡

| 项 | 内容 |
|---|---|
| 对象 | `.chat-session-recovery-status--history-error` / `--live-degraded` |
| 位置 | 转写区顶部/当前轮 |
| 具体值 | `padding:12px 16px`；`border:1px solid danger@52%`；`background:danger@7%`；`box-shadow: inset 2px 0 0 var(--danger)`；`radius:var(--radius-card)` |
| 态 | 历史读取失败 / 实时降级；提供重试按钮 |
| 验收 | 错误文本可选中；重试按钮可点；错误卡不被输入带覆盖（`--error-card-minimal` 时隐藏非必要块） |
| 禁止项 | 只显示「出错了」无原因；错误卡被输入区裁掉 |

### F-02 发送被阻止

| 项 | 内容 |
|---|---|
| 对象 | `#chat-composer-send-status` |
| 位置 | 输入面板下方，居中 |
| 具体值 | `margin-top:8px`；`color:var(--warn)`；`font-size:14px`；`line-height:1.5`；`text-align:center` |
| 态 | 有阻止原因时显示；原因消失即移除 |
| 验收 | 文案说明「为什么不能发」+「怎么解决」；不遮挡键位提示 |
| 禁止项 | 只显示红色感叹号；原因被截断 |

---

## 7. 附件与引用

### A-01 引用芯片行

| 项 | 内容 |
|---|---|
| 对象 | `ComposerReferenceChips` |
| 位置 | 输入面板内，上下文条上方 |
| 具体值 | 行高 `--composer-chip-row-height:36px`；chip 最小高度 24px；间距 8px |
| 态 | 默认 / 悬停 / 移除 / 重试（附件失败）；超长文件名省略 |
| 验收 | 超过一行时横向滚动或换行，不撑破面板；失败附件有「重试」；移除按钮热区 ≥24×24 |
| 禁止项 | 文件名撑破输入卡；失败附件静默消失 |

### A-02 拖拽覆盖

| 项 | 内容 |
|---|---|
| 对象 | `.chat-drop-overlay` |
| 位置 | 对话容器内全屏 |
| 具体值 | 覆盖层 + 虚线框 + 图标 30px + 标题/提示 |
| 态 | 拖入显示；拖出/释放消失 |
| 验收 | 覆盖层 `pointer-events` 不阻断 drop；释放后附件进入输入区 |
| 禁止项 | 覆盖层吃掉 drop 事件；拖拽时页面滚动 |

---

## 8. 超长内容

### X-01 超长用户消息

| 项 | 内容 |
|---|---|
| 对象 | `.msg-user-bubble` |
| 位置 | 阅读带左起 |
| 具体值 | `max-width:min(100%, 66ch)`；`padding:12px 16px`；`border:1px solid var(--msg-obj-border)`；`radius:var(--radius-card)`；`background:color-mix(msg-bubble 76%, bg-surface)`；`box-shadow: inset 2px 0 0 accent@52%`；`font-size:16px`；`line-height:1.65` |
| 态 | 1 行 / 多行 / 超长（>66ch 换行）/ 含代码块 / 含链接 |
| 验收 | 长英文单词 `overflow-wrap:anywhere`；不出现横向滚动；左强调条 2px 始终可见 |
| 禁止项 | 气泡贴满整行；长单词撑破容器；引用块丢失左边条 |

### X-02 超长助手消息

- 正文 `max-width:68ch`，超出换行；代码块 `overflow-x:auto`，不得撑破阅读带。
- 折叠：消息超过阈值时显示「展开全文」；展开后不改变阅读列宽。
- 验收：代码块横向滚动只发生在块内；页面无横向滚动。

---

## 9. 窄屏（≤768 / ≤640 / ≤480）

| 断点 | 变化 | 验收 |
|---|---|---|
| ≤768 | 元信息行隐藏；用户气泡 `max-width:100%`；正文行高 1.7；空态卡 `margin-inline:24px 0` | 无横向溢出；输入区保留产线条隐藏、用量脚注隐藏 |
| ≤640 | 斜杠菜单项改纵向；键位提示隐藏 | 菜单项文字不截断；输入框可用 |
| ≤480 | 输入面板只留输入框 + 发送键；附件/@/语音/工作台收进「更多」；教学 chip 隐藏 | 发送键始终可见；「更多」可打开全部入口 |
| 触屏 | 消息工具条 `position:static`、常驻、可换行 | 不覆盖正文；命中 ≥28px |

禁止项：窄屏把字号压到 12px 硬塞；隐藏发送键；让输入卡超出视口。

---

## 10. 会话历史与标题栏

| 对象 | 具体值 | 验收 |
|---|---|---|
| 标题 | `.chat-header` 高 48px；标题单行省略；右侧操作不侵入 `--topbar-right-reserve` | 375 宽下标题仍可读，操作不重叠 |
| 会话切换 | 会话弹层 `min-width:320px`、`max-height:400px`、`radius:var(--radius-md)`、`shadow:var(--shadow-lg)` | 弹层不超出视口；搜索框高度 ≥32px |
| 分叉状态 | `.chat-fork-transition-status` 高 ≥32px、pill、`bg-elevated@94%` | 状态条不遮挡标题 |

---

## 11. 对话页机器验收清单

| # | 断言 | 通过条件 |
|---|---|---|
| C1 | `.chat` 无页面级横向滚动 | `scrollWidth === clientWidth` |
| C2 | 正文左边界 | 1440 下 = 容器左 + 64px（±1） |
| C3 | 正文行宽 | ≤68ch，且 >60ch |
| C4 | 输入卡宽度 | 704px（±1） |
| C5 | 输入卡与进度卡间距 | ≥8px |
| C6 | 消息工具条命中 | 9 点全部返回自身/后代 |
| C7 | 流式光标 | 宽 2px，`animation-name:none` |
| C8 | 失败卡 | 左边框 2px danger，底色 danger@7% |
| C9 | 375 宽 | 无横向溢出，发送键可见 |
| C10 | 降级动效 | `prefers-reduced-motion` 下无 `infinite` 动画 |
