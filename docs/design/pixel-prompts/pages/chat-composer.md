# 对话输入区 · 逐像素提示词

> 路由：`/chat`、`/chat/new`。组件：`components/chat/ChatComposer.vue`、`ChatComposerContextBar.vue`、`ChatContextMeter.vue`、`ChatModelPicker.vue`、`line/LineDock.vue`。
> 主题：`marguerite-night`。截图实况：输入面板 `shot(738..1442, 416..920)` ≈ **704×504**，圆角约 20px。
> 说明：`chat--composer-floating` 在 v2 被 `position:relative !important` 强制回流（见 `01-layers-and-occlusion.md` §5.1），因此本文按「文档流输入带」验收，不按绝对浮层验收。

---

## 1. 对象清单与纵向顺序

自外向内、自上而下：

1. `.chat-composer`（输入带，含 padding）
2. `.ld`（产线条，可选）
3. `.chat-composer-inner`（列容器）
4. `.chat-input-panel`（输入面板）
5. `.chat-context-status-row`（上下文计量 + 缓存指标）
6. `.chat-context-auto-status`（自动窗口状态）
7. `.ccc`（上下文芯片行）
8. `.chat-composer-affordance`（教学/快捷 chip）
9. `.chat-textarea`（输入框）
10. `.chat-input-footer` → `.chat-input-actions--left` / `--right`
11. `.chat-effort-wire-hint`（推理参数回显）
12. `.chat-composer-keyhint`（键位提示，绝对定位）
13. `.chat-ai-disclaimer`（AI 提示，面板外）
14. `.chat-composer-status`（状态/用量脚注，面板外）

截图实测纵向锚点（`y` 为原图坐标）：

| 元素 | y 范围 | 高度 |
|---|---|---|
| 产线条 `.ld` | 352..396 | 44 |
| 面板 `.chat-input-panel` | 416..920 | 504 |
| 计量行 | 436..458 | 22 |
| 自动状态行 | 460..482 | 22 |
| 芯片行 `.ccc` | 490..524 | 34（含下 padding 6） |
| 输入框 | 524..676 | 152（含 108 最小高 + 内容） |
| 工具条第一行 | 676..716 | 40 |
| 模型选择行 | 690..724 | 34 |
| 推理回显 | 724..740 | 16 |
| 工具条第二行 | 744..784 | 40 |
| 键位提示 | 892..908 | 16（面板内底部） |
| AI 提示 | 928..944 | 16 |
| 状态脚注 | 948..964 | 16 |

> 上表为 1920×1080 截图读数；1152/1440 下的重排见 §17。

---

## 2. C-01 输入面板

| 项 | 内容 |
|---|---|
| 对象 | `.chat-input-panel` |
| 位置 | 输入带中部，列宽 `min(100%, 820px)` 居中；截图因父带为 704px，实测 704px |
| 是什么 | 圆角玻璃/实底编辑器容器，承载计量、芯片、输入、工具条 |
| 具体值 | `min-height:var(--composer-min-height)`（v2 = 104px；落地页 168px）；`border:1px solid var(--composer-border)`；`radius:var(--composer-radius)`（v2 = `--radius-card`，`marguerite-night`=20px；落地页 = `--radius-modal`=24px）；`background:var(--composer-bg)`（`marguerite-night` = `color-mix(bg 60%, transparent)`）；`box-shadow:var(--shadow-sm)` |
| 态 | 默认 / 悬停（不改变面板，仅内部控件）/ `:focus-within`（`border-color:var(--border-focus)`、`shadow:var(--shadow-sm)`、`background` 60%→66%）/ 禁用（`opacity` 由内部控件承担）/ 加载（发送后按钮转停止，面板不抖动）/ 失败（面板下方状态行变 warn） |
| 验收 | 宽度 704±1（1920 截图）/ 820±1（1440 落地）；圆角 20（`marguerite-night`）或 24（落地）；聚焦后边框色 = `#9fd8ff`；聚焦前后外框尺寸差 = 0（不因 border 改变而跳动） |
| 禁止项 | 用 `box-shadow` 冒充 1px 边框；聚焦时 `transform:scale()`；圆角写死 14/16px；无 `backdrop-filter` 时仍用半透明底导致文字可读性下降 |

机器验收：
```js
const p = document.querySelector('.chat-input-panel')
const cs = getComputedStyle(p)
return {
  w: p.getBoundingClientRect().width,          // 704 / 820
  r: cs.borderTopLeftRadius,                   // 20px / 24px
  b: cs.borderTopWidth,                        // 1px
  bg: cs.backgroundColor,                      // 半透明
  blur: cs.backdropFilter,                     // blur(10px) saturate(1.2)
}
```

---

## 3. C-02 上下文计量 `.ctx-meter`

| 项 | 内容 |
|---|---|
| 对象 | `.ctx-meter` |
| 位置 | 面板内第一行左侧；右侧为「缓存指标」 |
| 是什么 | 已用 / 窗口 / 百分比；可选估算徽标、工具占比、扩窗按钮 |
| 具体值 | `min-height:22px`；`padding:0 8px`；`border:1px solid var(--border)`；`radius:var(--radius-pill)`；`background:bg-elevated@70%`；`font-size:12px`；`font-variant-numeric:tabular-nums`；`white-space:nowrap`；已用值 `600`、`--text`；其余 `--text-dim` |
| 态 | `normal` / `watch`（warn 边框）/ `advise`（warn 强调）/ `compact`（danger 强调）；`windowTokens=0` 或 `contextStatus` 缺失 → **整块不渲染**；估算 `≈` + `估算` 徽标；扩窗按钮 `min-height:20px` |
| 验收 | 高度 22±0.5；数字等宽；窗口未知时 DOM 不存在（不是显示 0%）；>0 的占用不显示 0%，最小 `<0.1%`；`aria-label` 含完整读数 |
| 禁止项 | 把 7.5k 预算伪装成 10k 窗口；显示 0% 假进度；百分比四舍五入成 0% |

截图读数：左侧 `17.5k / 65.5k (26.7%)`，右侧 `缓存指标`；字号 12px，颜色 `--text-dim`。计量行与自动状态行之间 **无额外分隔线**，靠 2px 行距分组。

---

## 4. C-03 缓存指标开关

| 项 | 内容 |
|---|---|
| 对象 | `.chat-context-cache-toggle` |
| 位置 | 计量行最右 |
| 具体值 | `padding:2px 8px`；`border:1px solid var(--border)`；`radius:var(--radius-pill)`；`font-size:11px`；`line-height:1.4`；`color:var(--text-dim)`；`background:transparent` |
| 态 | 收起 / 展开（`aria-expanded=true` → `color:accent`、边框 accent@55%）/ 悬停（`--text`、边框 accent@40%）/ 聚焦（`--focus-ring`） |
| 验收 | 命中区 ≥24×24（当前高度约 19.4px，**宽度可， 高度不足**，见 G-05）；展开后详情独占一行，不挤压输入框 |
| 禁止项 | 展开时把计量数字挤成两行；按钮文字换行 |

---

## 5. C-04 上下文芯片行 `.ccc`

| 项 | 内容 |
|---|---|
| 对象 | `.ccc` / `.ccc-chip` |
| 位置 | 面板内，输入框上方；`padding:0 2px 6px` |
| 是什么 | 模型、工作区、权限、运行位置（本地/云端/远程）等状态胶囊 |
| 具体值 | 行 `display:flex; flex-wrap:wrap; gap:6px; padding:0 2px 6px`；chip `min-height:26px`；`padding:2.4px 8px`；`border:1px solid var(--border)`；`radius:var(--radius-pill)`；`font-size:12px`；`line-height:1.4`；`max-width:16rem`；文本省略 |
| 态 | 静态（`cursor:default`）/ 可点（悬停 accent@45% 边框 + `--text`）/ 聚焦（`--focus-ring`）/ 禁用 `opacity:.55` / 不可用/已移除/错误（warn@55% 边框、`--text`）/ 单行溢出（≤479 横向滚动 + 右侧渐隐） |
| 验收 | 每个 chip 高度 26±0.5；长工作区名省略不撑破；`云端` 禁用时仍显示原因；远程已连接时显示主机名；芯片行不把面板撑宽 |
| 禁止项 | 把 6 个 chip 强行塞进一行导致文字截断一半；禁用的「云端」仍可点；芯片换行后与输入框间距 <4px |

截图实况：`● deepseek-V4.1-flash` / `customcp_t` / `选择工作区 ∨` / `完全访问` / `本地` / `云端 未接入`（锁图标、禁用）/ `远程`；行高 26px，间距 6px。

---

## 6. C-05 教学/快捷 chip

| 项 | 内容 |
|---|---|
| 对象 | `.chat-composer-affordance` / `.chat-affordance-chip` |
| 位置 | 芯片行与输入框之间 |
| 具体值 | 容器 `padding:12px 16px 0`（落地页 `16px 24px 0`）；`gap:6px`；chip `min-height:24px`；`padding:2px 9px`；`radius:pill`；`background:var(--bg-elevated)`；`font-size:12px` |
| 态 | 默认 / 悬停（边框 accent@32%、文字 `--text`）/ 聚焦（`--focus-ring`）/ 不适用时整块隐藏 |
| 验收 | 命中 ≥24×24；≤767 隐藏（入口移至「更多」）；不换行超过 2 行 |
| 禁止项 | 与「+」菜单重复；在手机端挤占输入框高度 |

---

## 7. C-06 输入框 `.chat-textarea`

| 项 | 内容 |
|---|---|
| 对象 | `.chat-textarea` |
| 位置 | 面板中部，占满宽 |
| 具体值 | `min-height:68px`（落地页 108px）；`max-height:160px`（手机 132px）；`padding:16px 16px 6px`（落地页 `20px 24px 8px`）；`font-size:16px`；`line-height:1.5`；`resize:none`；`outline:none`；`border:0`；`background:transparent`；`maxlength=100000` |
| 态 | 空（placeholder） / 有字 / 聚焦 / 达上限内部滚动 / 禁用 / 只读 / IME 组合输入 / 粘贴超长文本 / 含换行 |
| 验收 | 1 行高 68；5 行后停在 160 并内部滚动；聚焦不出现默认 outline；placeholder 色 ≥4.5:1；粘贴 10 万字符不冻结 >200ms（未取得实测，列为待测） |
| 禁止项 | 自动增高超过 160；`resize:both`；Enter 发送但 Shift+Enter 不换行；Esc 清空无确认（按产品约定可直接清空，但需恢复撤销） |

截图实况：placeholder `发送消息…` 位于 `shot(762, 548)`，字号 16，颜色 `--text-dim`；输入框上方留白 8px，下方接工具条。

---

## 8. C-07 运行档位按钮

| 项 | 内容 |
|---|---|
| 对象 | `.chat-run-mode-btn`（`极致·执行`） |
| 位置 | 工具条左簇首个或独立行 |
| 具体值 | 继承 `.btn--ghost`（padding 7/14、font 14/600、radius control=12）；`::after` 6×6 圆点，`right:7px bottom:7px`，外环 2px `--bg-surface`；`safe`=ok 12% 底/34% 边框；`full`=warn 5% 底/18% 边框 |
| 态 | 默认 / 悬停 / 打开 / 锁定（`opacity:.46; grayscale(.6)`，悬停显示 tooltip） / 禁用 |
| 验收 | 圆点与文字基线不重叠；锁定态仍可通过键盘聚焦并读出原因；tooltip `max-width:min(240px, 100vw-24px)`，不超出视口 |
| 禁止项 | 只用颜色区分档位（需文字）；锁定后完全不可聚焦；tooltip 被面板 `overflow:hidden` 裁切 |

截图实况：`◎ 极致·执行 ∨`，左侧橙色圆点，位于工具条左簇；与模型选择器同一水平带。

---

## 9. C-08 模型选择器

### 触发器

| 项 | 内容 |
|---|---|
| 对象 | `.model-picker__trigger` |
| 位置 | 工具条右侧簇，发送键左侧 |
| 具体值 | `min-height:32px`；`max-width:15rem`；`padding:2px 8px`；`border:1px solid var(--border)`；`radius:pill`；`background:transparent`；`font-size:12px`；`gap:6px`；圆点 6×6（本地 ok，远程 accent） |
| 态 | 默认（`--text-dim`）/ 悬停或打开（`--border-strong`、`--text`）/ 禁用 `opacity:.5` / 名称超长省略 |
| 验收 | 高度 32±0.5；名称省略但 `title` 保留全名；点击后 8px 内出现面板 |
| 禁止项 | 把 12px 名称压成 2 行；触发器宽度随模型名无限增长 |

### 面板

| 项 | 内容 |
|---|---|
| 对象 | `.model-picker__panel` |
| 位置 | 默认向上 `bottom:calc(100%+8px)`；落地页向下 `top:calc(100%+8px)` |
| 具体值 | `width:min(380px, 100vw-48px)`；`max-height:min(70vh,520px)`；`border:1px solid var(--border-strong)`；`radius:var(--radius-md)`（night=12）；`background:var(--bg-surface)`；`shadow:var(--shadow-xl)`；`z-index:40`；行 `padding:8px`；列表可滚 |
| 态 | 打开 / 关闭（Esc、外部点击）/ 加载模型列表 / 空列表 / 错误（`role=alert`）/ 自定义模型表单 / 漂移提示（可展开）/ 激活中（行内 busy） |
| 验收 | 面板不超出视口；内容超高时内部滚动；键盘上下可选项、Enter 选中、Esc 关闭；焦点回到触发器；错误文本可读 |
| 禁止项 | 面板被输入面板裁切；打开时页面滚动；选中后焦点丢失 |

### 白名单/后端不支持提示（截图重点）

| 项 | 内容 |
|---|---|
| 对象 | `.chat-effort-wire-hint`（工具条后的 `<p>`） |
| 位置 | 工具条最后一行的下方，`text-align:right`，紧贴面板右缘 |
| 具体值 | `margin:2px 0 0`；`font-size:11px`；`line-height:1.4`；`color:var(--text-dim)`；无边框、无背景、无图标 |
| 截图文字 | `deepseek-V4.1-flash 不在后端支持名单，该档位对它不生效`（约 352px 宽） |
| 实测颜色 | `#8796C0`（≈`--text-dim`），对 `#080F25` 对比度 **6.47:1**，**不是 danger 红** |
| 问题 | ① 无前缀/无图标，阅读上像模型控件的附属标签；② 与模型选择行同一视觉带，容易被当成可点项；③ 文案是内部术语「后端支持名单」，用户不知道影响什么；④ 与「已选中该模型」状态矛盾 |
| 目标（已定 A） | **移出输入面板**：收进模型选择面板的 warning 区；输入卡内完全不再出现。面板内的档位按钮只在 hover tooltip 里给出 12px 原因，不占常驻行 |
| 验收 | `.chat-input-panel` 内不存在 `.chat-effort-wire-hint`；模型面板打开后能看到该 warning 与「查看详情」；输入卡高度因此减少 ≥16px |
| 禁止项 | 把错误提示塞进工具条 flex 行；用 11px 无上下文小字；用 danger 色但不提供解决动作；以「高度不够」为由重新塞回工具条 |

---

## 10. C-09 发送 / 停止

| 项 | 内容 |
|---|---|
| 对象 | `.chat-send-btn` |
| 位置 | 工具条右下，34×34 |
| 具体值 | `border-radius:pill`；未就绪 `background:var(--bg-hover)`、`border-color:var(--bg-hover)`、`color:var(--text-dim)`；就绪 `background:var(--accent)`、`color:var(--accent-foreground)`；悬停就绪 `--accent-hover` |
| 态 | 空（灰）/ 就绪（主色）/ 悬停 / 按下（120ms 内压下 0.98）/ 禁用 `opacity:.5` / 流式中变停止（danger）/ 发送失败（回滚为就绪 + 状态行提示） |
| 验收 | 空输入 computed 背景 = `--bg-hover`；有字后 120ms 内变 `--accent`；点击命中 34×34；发送后 1 帧内切换停止键；停止后回到就绪 |
| 禁止项 | 空输入可发送；发送键与停止键同时显示；发送中按钮沉底/消失 |

截图实况：发送键为灰底圆形上箭头（未就绪），位于 `shot(1372..1406, 690..724)`，直径 34px。

---

## 11. C-10 工具条与图标簇

| 项 | 内容 |
|---|---|
| 对象 | `.chat-input-footer`、`.chat-input-actions--left/right`、`.btn--icon` |
| 位置 | 输入框下方 |
| 具体值 | footer `flex-wrap:wrap; justify-content:space-between; gap:12px; row-gap:4px; padding:4px 10px 10px`；图标按钮 34×34、`radius:pill`、`padding:0`；左簇 `flex:1 1 0`、`gap:4px`；右簇 `margin-left:auto`、`flex:0 0 auto` |
| 态 | 默认 `--text-muted` / 悬停 `--bg-hover` + `--text` / 激活（accent 9% 底 + accent 文字；路由模式有 2px 下划线）/ 禁用 `opacity:.5` / 需要设置（麦克风 0.46，悬停回 1） |
| 验收 | 每个按钮 34×34，间距 4；窄屏换行后右簇仍贴右；「更多」始终最后；按钮不压住输入框 |
| 禁止项 | 图标 28/36px 混用；换行后发送键跑到最左；按钮命中区小于 34 |

截图实况：第一行从左到右为 `⊞ 8`、`+`、`○`、`📎 6`；第二行为 `T deepseek…`、`⇄ 未声明`、发送键、白名单提示；再下一行为网格、`?`、齿轮等次操作。**同一工具条存在 3 个纵向行**，是宽度不足的自动换行结果（G-06）。

---

## 12. C-11 键位提示

| 项 | 内容 |
|---|---|
| 对象 | `.chat-composer-keyhint` |
| 位置 | 面板内底部居中，`bottom:4px` |
| 具体值 | `position:absolute; left:50%; transform:translateX(-50%)`；`padding-inline:8px`；`radius:pill`；`background:bg-surface@92%`；`font-size:12px`；`line-height:1.4`；`white-space:nowrap`；`pointer-events:none`；默认 `opacity:0` |
| 态 | 面板 `:focus-within` 时 `opacity:1`，120ms；≤640 或 `hover:none` 隐藏 |
| 验收 | 只在聚焦时出现；不参与宽度分配；不遮挡输入文字；文案为 `Enter 发送 · Shift+Enter 换行 · Esc 清空草稿` |
| 禁止项 | 常驻显示；绝对定位压住最后一行文字；移动端显示 |

截图实况：提示位于 `shot(860..1120, 892..908)`，颜色 `--text-muted`，字号 12px，居中；面板内底部留白约 12px。

---

## 13. C-12 AI 提示与状态脚注

### AI 提示

| 项 | 内容 |
|---|---|
| 对象 | `.chat-ai-disclaimer` |
| 位置 | 面板外下方，居中 |
| 具体值 | `font-size:12px`；`line-height:1.4`；`color:var(--text-dim)`；`text-align:center`；`margin-top:8px`；胶囊底 `bg-surface@92%`（浮动时） |
| 态 | 常驻；`prefers-reduced-transparency` 下改实底 |
| 验收 | 文案完整：`内容由 AI 生成，仅供参考，请核实重要信息。`；不换行超过 1 行（1440）；对比度 ≥4.5 |
| 禁止项 | 11px 以下；与状态脚注挤在同一行 |

### 状态脚注（截图重点）

| 项 | 内容 |
|---|---|
| 对象 | `.chat-composer-status` / `.chat-context-status` |
| 位置 | AI 提示下方，居中或靠左 |
| 截图文字 | `首个令牌 — （客户端实测） 本会话令牌 317719 轮次 2` |
| 问题 | ① `首个令牌 —` 是空值占位，暴露内部指标；② `（客户端实测）` 是调试口径；③ `317719` 未格式化（应 `317.7k`）；④ `轮次 2` 无单位/无上下文；⑤ 中英混排无分隔 |
| 目标 | 只保留用户能行动的读数：`本会话 317.7k tokens · 第 2 轮`；或整体收进「用量」弹层，输入区不显示 |
| 验收 | 脚注字号 12px、`--text-dim`；数字 `tabular-nums`；不出现 `—` 空值；不出现「客户端实测」等实现词 |
| 禁止项 | 把调试指标常驻在主输入区；未格式化的大数字；用 em dash 占位 |

---

## 14. C-13 产线条 `.ld`

| 项 | 内容 |
|---|---|
| 对象 | `.ld`（`LineDock.vue`） |
| 位置 | 输入面板上方，宽 704（与面板同带） |
| 是什么 | 产线装配状态：标题、形态、闸门、普通对话开关 |
| 具体值 | 容器 `padding:8px 12px`；`border:1px solid var(--border)`；`radius:var(--radius-md)`；`background:bg-elevated@70%`；`font-size:12px`；标题 13/600；开关 22×22 可见、整行按钮命中 |
| 态 | 关闭 / 待确认 / 运行 / 阻塞 / 失败；开关开/关；锁定；折叠 |
| 验收 | 高度 44±1；与面板间距 12px；开关可见尺寸 22，**命中区必须 ≥24×24**（G-05）；`待确认` 有 tooltip 解释 |
| 禁止项 | 开关只有 22px 且无扩大命中；闸门状态只用颜色；条宽超出面板 |

截图实况：`产线 · 主智能体 · 待确认` 左，`普通对话 [开关]` 右，位于 `shot(738..1240, 352..396)`；条宽约 502px，**比面板窄 202px**，未与面板同宽，造成左侧对齐、右侧悬空（G-07）。

---

## 15. C-14 斜杠菜单 / 生成面板 / 更多菜单

| 浮层 | 位置 | 具体值 | 态 | 验收 |
|---|---|---|---|---|
| `.chat-slash` | 输入框上方，锚定 dock | `max-height:200px`；`radius:var(--radius-md)`；`shadow:var(--shadow-lg)`；`z-index:30` | 打开/关闭/空/过滤无结果/键盘选中 | 不超出视口；Esc 关闭；选中项 accent 底 |
| `.chat-generate-panel` | 「+」上方 8px | `width:min(640px,100vw-48px)`；`max-height:min(70vh,640px)`；`radius:var(--radius-card)`；`shadow:xl`；`z-index:31` | 打开/关闭/加载/失败 | 内部滚动；不遮挡发送键 |
| `.chat-more-actions-menu` | 「更多」上方 | 宽 `min(280px,100vw-24px)`；`radius:var(--radius-md)`；`z-index:20` | 打开/关闭/禁用项/保活状态点（accent/danger） | 菜单项 ≥32px；不超出视口；状态点有文字说明 |

统一禁止项：浮层锚定到聊天容器底部而不是输入 dock；打开时页面滚动；点击外部不关闭。

---

## 16. C-15 输入区全部状态矩阵

| 状态 | 面板 | 输入框 | 发送 | 提示 |
|---|---|---|---|---|
| 默认空 | 20px 圆角、1px 边框 | placeholder | 灰、禁用 | AI 提示 + 状态脚注 |
| 聚焦 | 边框 `--border-focus` | 光标可见 | 灰（空） | 键位提示淡入 |
| 有字 | 不变 | 自动增高 ≤160 | accent 就绪 | 键位提示 |
| 流式 | 不变 | 可继续输入（排队） | 变停止（danger） | 队列/停止提示 |
| 发送失败 | 不变 | 保留草稿 | 回滚就绪 | 状态行 warn + 原因 |
| 模型不支持 | 不变 | 可用 | 就绪但发送被阻止 | 白名单提示（见 §9） |
| 附件中 | 不变 | 可用 | 就绪/禁用按上传态 | 附件 chip 行 |
| 禁用 | 内部控件禁用 | 不可输入 | 禁用 | 原因文本 |
| 窄屏 | 面板贴边 8px | 56px 起 | 固定右下 | 键位/AI 提示精简 |

---

## 17. 响应式与高度预算

| 视口 | 面板宽 | 输入框最小高 | 工具条 | 隐藏项 |
|---|---|---|---|---|
| ≥1441 | 704（父带）或 820（落地） | 68 / 108 | 1–2 行 | 无 |
| 1152 | 704 | 68 | 2 行 | 无 |
| 1024 | 711（审计读数） | 68 | 2–3 行 | 无 |
| 768 | 100% − 48 | 68 | 2 行 | 产线条、用量脚注、部分 chip | <!-- WALL-CLAIM-OK: 100% 是 CSS 宽度计算式，不是覆盖率结论 -->
| 640 | 100% − 24 | 56 | 2 行 | 键位提示、教学 chip | <!-- WALL-CLAIM-OK: 100% 是 CSS 宽度计算式，不是覆盖率结论 -->
| 375 | 100% − 20 | 56 | 2 行 | 左簇收进「更多」、计量隐藏 | <!-- WALL-CLAIM-OK: 100% 是 CSS 宽度计算式，不是覆盖率结论 -->

**高度预算（已拍板 A：硬上限 360px）**：

输入区整块（面板 + 面板下方免责声明，不含产线条）**任何视口、任何状态下不得超过 360px**。分段预算如下，必须能加总对账：

| 分段 | 常规预算 | 上限 | 收缩规则 |
|---|---|---|---|
| 状态行（计量 + 自动状态） | 22 | 44 | ≥1280 允许两行（各 22）；<1280 合并为一行，自动状态入 tooltip |
| 上下文芯片行 | 32 | 32 | 只显示当前生效的 ≤2 枚；其余进「+」 |
| 附件/引用带 | 0（无附件时不占位） | 36 | 有附件才占 36；超过一行横向滚动 |
| 档位行（极致·执行 / 模型摘要） | 34 | 34 | 只保留一个档位按钮 + 一个模型摘要 |
| 输入框 | 96（无附件时 128） | 160（内部滚动） | 有附件时降到 68；超过上限内部滚动 |
| 工具条 | 38（1 行） | 76（2 行） | 第二行只放低频项；超出进「更多」 |
| 免责声明（面板外） | 24 | 24 | 单行；窄屏可隐藏 |
| 边框 / 段间距 | 40 | 40 | 固定 |

常规合计：`22 + 32 + 0 + 34 + 96 + 38 + 24 + 40 = 286px`。
满载合计：`44 + 32 + 36 + 34 + 68 + 76 + 24 + 40 = 354px`，留 6px 余量。
**超过 360px 即验收失败**；不得通过 `overflow:hidden` 裁掉内容，只能按上表收缩。

**已拍板的删除项**：
- 删除 `chat--composer-floating` 的 absolute 分支，统一文档流；**不存在 `position:absolute` 的 composer**。
- 把 `chat-surface-v2.css` 里 `position:relative !important` 这种「名字和行为对不上」的写法列为禁止项。
- 白名单提示移出输入面板（见 §9），面板内不再出现该行。

---

## 18. 输入区机器验收清单

| # | 断言 | 通过条件 |
|---|---|---|
| I1 | 面板宽 | 704±1（1920）；820±1（1440 落地） |
| I2 | 面板圆角 | 20px（night）/24px（落地） |
| I3 | 计量高度 | 22±0.5，窗口未知时不存在 |
| I4 | 芯片高度 | 26±0.5，长名省略 |
| I5 | 输入框高度 | 68→160 封顶 |
| I6 | 发送键 | 34×34，空灰/有字 accent |
| I7 | 图标按钮 | 34×34，间距 4 |
| I8 | 键位提示 | 仅聚焦可见，`pointer-events:none` |
| I9 | AI 提示 | 12px，单行，≥4.5:1 |
| I10 | 白名单提示 | 不进入工具条 flex 行；12px；有解决动作 |
| I11 | 状态脚注 | 无 `—`、无「客户端实测」、大数字格式化 |
| I12 | 产线条 | 与面板同宽；开关命中 ≥24×24 |
| I13 | 375 宽 | 无横向溢出，发送键可见 |
| I14 | 降级 | reduced-motion 下无过渡/循环 |
