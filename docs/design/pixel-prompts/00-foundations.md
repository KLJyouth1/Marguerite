# 界面逐像素提示词库 · 总纲

> 适用仓：`d:\Downloads\Marguerite`（Marguerite 工作台）
> 文档版本：`2026-11-11.r1`
> 覆盖对象：`webui` 全部路由页面、外壳（侧栏 / 顶栏 / 内容区）、对话页与输入区、通用组件、浮层与桌宠。 <!-- 边界：只覆盖 webui 静态规格，不含 TUI/CLI 与运行时状态 -->
> 本文只写规格，不改任何源码。所有数值标注来源；取不到的写「未取得」并说明原因。

---

## 0. 权威顺序与冲突裁定

发生冲突时，按以下顺序取权威，**不允许用本文去覆盖代码事实**：

1. 运行中的真实渲染（Chromium computed style / 截图实测）。
2. 源码令牌与组件样式：`webui/src/assets/foundation.css`、`webui/src/themes/*`、`webui/src/styles/*`、组件 `<style>`。
3. 既有专项文档：
   - [ui-overlap-audit.md](../ui-overlap-audit.md)：全站图层重叠、间距实测、顶栏安全区策略。**该文档的实测数字与「顶栏策略 B（内容让出安全区）」具有优先权**；本文第 6、10 节只引用，不重新裁定。
   - [liquid-glass.md](../liquid-glass.md)：`liquid-glass` 主题的玻璃参数与文字可读阈值。**该主题的 82% / 92% 固定档以该文档与 `themes/liquid-glass/tokens.css` 为准**。
4. 本文。

本文与既有文档的已知交叉点：

| 交叉点 | 既有结论 | 本文处理 |
|---|---|---|
| 顶栏与滚动内容 | 选 B：内容视口 `margin-block-start:54px`，栏保持透明胶囊 | 直接引用为硬约束，不另立方案 |
| 卡片内边距 / 圆角 | 默认主题：padding 24、radius 14、border 1px | 本文补充：**圆角随主题变化**（见 §4），默认主题数值只对 `dark/light` 等基线主题成立 |
| 一级块间距 | 修后统一到 40 / 44 两档 | 本文以 40/44 为 Two-tier 规范；主题 world 层若覆写，必须在主题表中登记 |
| `liquid-glass` 玻璃 | 22/26 圆角、82%/92% 暗纱 | 直接引用；本文不把 14px 卡片圆角套到该主题 |
| 桌宠遮挡 | 只报不改，定位交对话页线 | 本文在 §6 写成避让规则与验收，不改 `components/pet/**` |

---

## 1. 测量口径（所有数字的可复现方式）

| 口径 | 定义 | 用法 |
|---|---|---|
| `css` | 源码里的 CSS 值（含 `var()` 解析后的值） | 首选。标注 `文件:行` |
| `computed` | Chromium `getComputedStyle` 读数 | 用于验证 `var()`、主题覆写、浏览器取整 |
| `shot` | 1920×1080 原始截图像素读数 | 仅用于截图问题取证。本次截图 `devicePixelRatio = 1`，1 截图 px = 1 CSS px（用输入卡宽度 704px 与 `--chat-band:704px` 对齐验证） |
| `未取得` | 代码无声明、渲染未测、或依赖运行时数据 | **禁止估算**；必须写原因 |

截图取证的坐标系：原图左上角为 `(0,0)`，向右 x 增大，向下 y 增大。本文引用截图读数时写 `shot(x,y,w×h)`。

机器验收统一用 Chromium + Playwright（只读，不落测试文件）：

```js
// 只读断言示例：不写文件，不修改页面
const el = document.querySelector('.chat-input-panel')
const cs = getComputedStyle(el)
const r = el.getBoundingClientRect()
console.log({ w: r.width, h: r.height, radius: cs.borderRadius, border: cs.borderTopWidth })
```

判定规则：
- 尺寸断言允许 `±0.5px`（浏览器亚像素取整）。
- 颜色断言必须取实际渲染色（`getComputedStyle().color` / `backgroundColor`），不得只比对源码。
- 任何「看起来对」不算通过；必须给出选择器 + 属性 + 期望值 + 实测值。

---

## 2. 间距刻度

### 2.1 全局刻度（`foundation.css:140-147`）

| 令牌 | 值 | 语义 | 典型消费 |
|---|---|---|---|
| `--sp-1` | 4px | 微间隙 | 图标与文字、消息工具条内部 |
| `--sp-2` | 8px | 紧凑 | 行内控件、卡片内小分组 |
| `--sp-3` | 12px | 常规 | 表单行、列表行内边距 |
| `--sp-4` | 18px | 块内 | 卡片 padding、内容区内边距 |
| `--sp-5` | 24px | 组间 | 一级块之间、卡片 padding（审计口径） |
| `--sp-6` | 30px | 大组间 | 页面级分段 |
| `--sp-8` | 40px | 页面级 | 首屏大段留白 |

**注意**：`--sp-4` 是 **18px，不是 16px**。对话面另有一套 4/8/12/16/24 的局部刻度（见 2.2），两者不可混用。

### 2.2 对话面局部刻度（`styles/chat-surface-v2.css:21-46`）

| 令牌 | 值 | 语义 |
|---|---|---|
| `--chat-space-1` | 4px | 微间隙 |
| `--chat-space-2` | 8px | 紧凑 |
| `--chat-space-3` | 12px | 常规 |
| `--chat-space-4` | 16px | 块内 |
| `--chat-space-5` | 24px | 组间 |
| `--chat-transcript-bottom` | 48px | 转写区底部预留 |
| `--chat-band` | 704px | 对话阅读带宽度 |
| `--chat-measure` | 68ch | 正文行宽上限 |
| `--chat-gutter` | 64px | 阅读带左留边（minimap 避让） |
| `--chat-gutter-end` | 24px | 阅读带右留边 |
| `--chat-right-rail-reserve` | 56px | 右下浮条让位宽度 |

### 2.3 间距验收

| 对象 | 期望 | 验收方式 | 算没做到 |
|---|---|---|---|
| 同级块间距 | 40 或 44px 两档之一 | 取相邻块 `getBoundingClientRect().top` 差值 | 出现 54/56/58/62/84 等第三档，或同一页 40 与 44 混用无层级理由 |
| 卡片内 padding | 默认主题 24px；对话消息卡按 12/16/18 语义档 | computed `padding` | 同一卡片四边不一致且无视觉理由 |
| 图标与文字 | 4 / 6 / 8px 三档 | computed `gap` | 出现 5/7/9/10px 孤立值 |
| 阅读带左起点 | `--chat-gutter` = 64px（≤768 退回 24px） | `.chat-thread` 首个子块 `left - chat.left` | 正文压住 minimap 刻度线，或随窗口宽度漂移 |

---

## 3. 字号阶梯

### 3.1 全局（`foundation.css:88-95`）

| 令牌 | 值 | 行高（继承 1.5，局部另定） | 用途 | 禁止 |
|---|---|---|---|---|
| `--fs-2xs` | 11px | 1.4 | 元信息下限、徽章、kbd | 正文、可点击主标签 |
| `--fs-xs` | 12px | 1.4–1.5 | 辅助说明、时间、状态 | 长段落正文 |
| `--fs-sm` | 14px | 1.4–1.5 | 按钮、表单、列表 | 阅读正文（对话正文用 16） |
| `--fs-md` | 16px | 1.5 | 默认正文、输入框 | 表格密集正文 |
| `--fs-lg` | 19px | 1.4 | 区块标题 | 页面主标题（用页面级 clamp） |
| `--fs-xl` | 26px | 1.2 | 页面标题 | 正文 |
| `--fs-2xl` | 32px | 1.1 | KPI 数字 | 正文、按钮 |
| `--fs-table` | 13px | 1.4 | 密集表格正文 | 散文 |

### 3.2 对话面（`chat-surface-v2.css:30-36`）

- 正文：`16px / 1.72`，行宽上限 `68ch`。
- 元信息：`12px`（上一级 13px 仅表格）。
- 标题：19px。
- 当前主题 `marguerite-night` 的 world 层把 `p/li/.msg-ai-text` 行高提到 `1.78`（`themes/marguerite-night/world.css:51-59`），但对话 v2 的 `.chat.chat-surface-v2 .msg-ai-text` 特异性更高，仍为 `1.72`。**以 computed 为准**。

### 3.3 字号验收

| 对象 | 期望 | 验收方式 | 算没做到 |
|---|---|---|---|
| 正文 | `16px`，行高 `1.72`（`27.52px`） | computed `font-size` / `line-height` | 14px 或行高 <1.65 |
| 元信息 | `12px`，行高 ≥16.8px | computed | 10px 以下；或被截断成 2 行 |
| 按钮 | `14px / 600` | computed | 12px 主按钮、字重 400 |
| 数字读数 | `font-variant-numeric: tabular-nums` | computed | 刷新时数字宽度跳动 |
| 中文 | 使用系统 CJK fallback | computed `font-family` 含 `PingFang SC/Microsoft YaHei` | 中文回退到衬线或豆腐块 |

---

## 4. 圆角阶梯

### 4.1 基线（`foundation.css:123-138`）

| 令牌 | 值 | 角色 |
|---|---|---|
| `--radius-none` | 0 | 无 |
| `--radius-xs` | 4px | 极小标签 |
| `--radius-sm` | 8px | 次级控件 |
| `--radius-md` | 10px | 按钮、输入框、菜单、分段控件 |
| `--radius-lg` | 14px | 卡片、统计块、对话容器 |
| `--radius-xl` | 18px | 整块面板、抽屉 |
| `--radius-2xl` | 24px | 弹窗、落地页输入区 |
| `--radius-full` | 999px | 胶囊、开关、头像 |

语义别名：`--radius-control = md`、`--radius-card = lg`、`--radius-panel = xl`、`--radius-modal = 2xl`、`--radius-pill = full`。

### 4.2 主题覆写（必须按主题取，不可写死）

| 主题 | control | card | panel | modal |
|---|---|---|---|---|
| 基线（dark/light 等未覆写主题） | 10 | 14 | 18 | 24 |
| `marguerite-night`（`themes/marguerite-night/tokens.css:53-57`） | **12** | **20** | **24** | **24** |
| `liquid-glass`（`themes/liquid-glass/tokens.css`） | 14 | 22 | 26 | 26 |

截图实况为 `marguerite-night`（背景 3D 山脊、输入卡底色 `#080F25`、边框冷蓝），因此**截图里的输入卡圆角应为 20px（card）或 24px（modal）**，不是基线的 14px。

### 4.3 圆角验收

| 对象 | 期望 | 验收方式 | 算没做到 |
|---|---|---|---|
| 按钮 | `var(--radius-control)` | computed `border-radius` | 直接写 `8px/12px` 裸值 |
| 卡片 | `var(--radius-card)` | computed | 同一页卡片圆角不一致 |
| 输入面板 | 会话内 `--radius-card`；落地页 `--radius-modal` | computed，分别测 `/chat` 与 `/chat/new` | 两态相同或写死 16px |
| 弹窗 | `--radius-modal` | computed | 小圆角或直角 |
| 胶囊 | `999px` | computed | 用 20px 冒充胶囊 |

---

## 5. 描边、阴影、玻璃

| 令牌/选择器 | 值 | 来源 | 用途 |
|---|---|---|---|
| 卡片描边 | `1px solid var(--border)` | `ui-overlap-audit.md` 结论 | 默认卡片 |
| 输入面板描边 | `1px solid var(--composer-border)`（默认 `--border-strong`） | `ChatComposer.vue:1564` | 对话输入卡 |
| 输入聚焦描边 | `--border-focus` | `ChatComposer.vue:2064-2067` | 面板 `:focus-within` |
| 阴影 | `--composer-shadow`（v2：`--shadow-sm`） | `chat-surface-v2.css:459-464` | 输入卡 |
| 玻璃模糊 | `--composer-blur` 16px / saturate 140%（基线） | `foundation.css:211-212` | 输入卡（悬浮态已移除） |
| `marguerite-night` 玻璃 | `--composer-blur:10px` / `saturate(120%)` / bg = `color-mix(bg 60%, transparent)` | `themes/marguerite-night/world.css:373-383` | 截图实际值 |
| `liquid-glass` 暗纱 | 正文 82% / 元信息 92% | `docs/design/liquid-glass.md` §3.3 | 该主题专用 |

验收：
- 输入卡必须有 **1px 可见边界**；在 `marguerite-night` 下对背景的对比度 ≥1.2:1（`ui-overlap-audit.md` 的 border/elevated 实测 1.22–1.47）。
- 有 `backdrop-filter` 时，文字区域必须另有 ≥82% 的暗纱/实底；无 `backdrop-filter` 时回退到不透明 `--bg-surface`。
- **算没做到**：文字直接压在模糊背景上、边界不可见、玻璃层拦截了指针事件。

---

## 6. 图层与遮挡（摘要，详见 `01-layers-and-occlusion.md`）

应用级层级（`styles/layers.css`，唯一真源）：

| 层 | z-index | 内容 |
|---|---|---|
| content | 0 | 页面内容 |
| aux | 100 | 提示条、状态条、底部 tab、气氛层 |
| workbench | 400 | 工作台侧板 |
| pet | 600 | 页内桌宠 |
| pet-menu | 610 | 桌宠右键/PSI 面板（局部） |
| drawer-scrim | 700 | 抽屉遮罩 |
| drawer | 710 | 抽屉面板 |
| drawer-menu | 720 | 抽屉内浮出菜单 |
| modal-scrim | 800 | 弹窗遮罩 |
| modal | 810 | 对话框 |
| modal-top | 840 | 置顶确认/诊断 |
| toast | 860 | 通知 |
| context-menu | 870 | 右键菜单 |
| tip | 880 | 悬停提示 |
| boot | 2147483000 | 全屏启动 |

组件局部层级（只在自身 stacking context 内比较）：`.chat-thread-shell` 1、`.chat-fork-transition-overlay` 5、浮动 composer dock 10 / 强制回流时相对定位、`.chat-more-actions-menu` 20、`.plan-run-dock` 25、`.chat-slash` 30、`.chat-generate-panel` 31、`.plan-questionnaire-dock` 35、消息工具条 `--layer-aux`。

硬规则：
1. **可点击控件永不被桌宠、气泡、滚动条、装饰层覆盖。** 桌宠默认位与任何控件中心点的重叠面积必须为 0。
2. 浮层只引用 `--layer-*`；组件内部可用局部 z-index，但不得跨出自身 stacking context。
3. 悬浮层与滚动内容：内容可以滚到浮层下方，但浮层之外的**可交互区域**不得被浮层遮住；若必须覆盖，浮层打开时内容区要预留等价 padding（参考 `.chat-thread` 的 `--composer-dock-h`）。
4. 顶栏安全区：内容滚动视口 top 必须 ≥ 栏下沿 + 4px；栏带内可见内容 = 0。

---

## 7. 动效

### 7.1 时长（`foundation.css:152-197`）

| 令牌 | 值 | 用途 |
|---|---|---|
| `--dur-fast` | 120ms | 悬停、颜色、焦点、按压 |
| `--dur-base` | 200ms | 默认过渡、揭示、小位移 |
| `--dur-enter` | 280ms | 入场、抽屉、弹窗 |
| `--dur-slow` | 1200ms | 唯一慢速「呼吸」渐变 |
| `--dur-pulse` | 1800ms | 唯一环境循环周期 |
| `--dur-ambient-*` | 500–142000ms | 具名环境循环；新增必须登记 |

### 7.2 缓动（`foundation.css:215-221`）

| 令牌 | 值 | 用途 |
|---|---|---|
| `--ease-standard` | `cubic-bezier(.2,0,0,1)` | 进出 |
| `--ease-out` | `cubic-bezier(.2,.7,.2,1)` | 入场/揭示 |
| `--ease-in` | `cubic-bezier(.4,0,1,1)` | 退场 |
| `--ease-spring` | `cubic-bezier(.34,1.56,.64,1)` | 唯一允许过冲 |

### 7.3 动效验收

| 对象 | 期望 | 验收方式 | 算没做到 |
|---|---|---|---|
| 悬停 | ≤120ms，只动 `background/border-color/color/box-shadow/transform` | computed `transition-duration` | 动 `width/height/margin/top/left` |
| 入场 | 200–280ms，`--ease-out` | computed | >400ms 或线性 |
| 同屏循环 | 同时最多 1 个无限循环 | 统计 `animation-iteration-count: infinite` | 同屏 ≥2 个循环争夺注意力 |
| 降级 | `prefers-reduced-motion: reduce` 下无位移/循环 | 媒体模拟后 computed `animation:none` | 仍在漂移/闪烁 |
| 流式 | 光标静态 2px 竖线，不闪烁 | computed `animation: none` | 1s 闪烁光标 |

---

## 8. 焦点与可点击区域

| 场景 | 最小命中 | 来源 | 说明 |
|---|---|---|---|
| 桌面常规按钮 | 32×32 | `.btn--icon` `base.css:175-180` | 文字按钮高度约 35.6px |
| 对话输入区图标 | 34×34 | `ChatComposer.vue:2069-2076` | 比全局大 2px |
| 顶栏按钮 | 36×36 | `.sidebar-toggle` `base.css:1981-1986` | 聊天顶栏高 52/48/40 |
| 触屏抽屉/顶栏 | 44×44 | `base.css:1783-1791` | coarse pointer |
| 消息悬停工具 | 28×28 | `.msg-action` `chat-surface-v2.css:302-307` | 密集区下限 |
| 产线窄条开关 | 22×22 可见，命中区为整行按钮 | `LineDock.vue:429-445` | **22px 低于 24px，列入差距清单** |

焦点环：
- 基线 `--focus-ring: 0 0 0 3px color-mix(accent 40%)`（`foundation.css:242`）。
- 主题已把不透明度抬到 **78%**（`dark/tokens.css:77`、`marguerite-night/tokens.css:60`），以 `ui-overlap-audit.md` 的对比度表为准（对 `--bg` ≥3.99）。
- 输入框内部用 `--focus-ring-inset`，避免外发光被 `overflow:hidden` 裁掉。

验收：
- 键盘 Tab 到每个可交互元素，焦点环必须可见（对背景 ≥3:1），且不被父级 `overflow:hidden` 裁切。
- `:focus-visible` 不得只改颜色而无环。
- **算没做到**：`outline:none` 且无替代环；焦点环被裁；命中区 <24×24 且无整行替代。

---

## 9. 外壳尺寸与断点

| 项 | 值 | 来源 |
|---|---|---|
| 侧栏默认宽 | 260px | `base.css:247` |
| 侧栏图标轨 | 64px | `base.css:310-312` |
| 侧栏抽屉 | `min(280px, 100vw - 24px)` | `base.css:291-297` |
| 内容区内边距 | 18px（`--sp-4`），外边距 4px | `base.css:1988-2004` |
| 聊天内容区 | `padding: 0 0 4px 4px`，无右边距 | `base.css:2006-2017` |
| 聊天标题栏 | 高 48px，左右 padding 20px，右保留 `--topbar-right-reserve` | `chat-view.css:77-94` |
| 顶栏三档 | 52 / 48 / 40px | `base.css:1845-1849` |
| 顶栏安全区 | 内容视口 top = 54px（栏下沿 50 + 4） | `ui-overlap-audit.md` |
| 移动 tabbar | 56px | `foundation.css:150` |
| 断点 | `767.98px`、`640px`、`820px`、`1100px`、`max-height:640px` | 各样式文件 |
| 聊天落地列 | `min(100% - 48px, 45rem)` | `chat-view.css:21` |
| 输入列 | 820px | `chat-view.css:19` |
| 对话阅读带 | 704px | `chat-surface-v2.css:41` |

验收：
- 1024 宽：图标轨折叠按钮完整落在 64px 内（审计 #3 已修）。
- 960×600：滚动到底时栏带内可见内容为 0。
- 768：需出现移动 tabbar，侧栏为抽屉，不得横向溢出（`scrollWidth == innerWidth`）。
- 375：输入区只保留输入框 + 发送键，其余进「更多」。

---

## 10. 主题令牌对照

主题清单（`themes/registry.ts` + 各 `manifest.ts`）：`light`、`dark`、`arctic`、`crt-green`、`ember`、`ink`、`liquid-glass`、`marguerite-night`、`miami`、`synthwave`、`terminal`、`vapor`，另有 `out-of-register`（expressive skin）。

`marguerite-night` 关键值（截图实况主题）：

| 角色 | 值 |
|---|---|
| `--bg` | `#070b1a` |
| `--bg-surface` | `#0d1430` |
| `--bg-surface-2` | `#121c42` |
| `--bg-elevated` | `#182450` |
| `--bg-hover` | `#1d2a5c` |
| `--text` | `#eef2ff` |
| `--text-muted` | `#b9c6ea` |
| `--text-dim` | `#8a99c4` |
| `--border` | `#27376d` |
| `--border-strong` | `#33457f` |
| `--border-focus` | `#9fd8ff` |
| `--accent` | `#a8c7ff` |
| `--accent-hover` | `#c2d8ff` |
| `--accent-foreground` | `#06122e` |
| `--ok` | `#7fe0a8` |
| `--warn` | `#f2cc7a` |
| `--danger` | `#ff8b9a` |
| `--info` | `#8fd0ff` |
| `--queued` | `#c9b3ff` |
| 展示字 | `Fraunces / Noto Serif SC / Songti SC / SimSun, serif` |
| 焦点环 | `2px accent@78% + 18px secondary@40%` |

对比度（实测/计算，背景取输入卡实色 `#080F25`）：

| 前景 | 对比度 | 结论 |
|---|---|---|
| `--text` `#eef2ff` | 16.99:1 | 通过 |
| `--text-muted` `#b9c6ea` | 11.15:1 | 通过 |
| 白名单提示实测 `#8796C0`（≈`--text-dim`） | 6.47:1 | 通过 |
| `--accent` `#a8c7ff` | 11.11:1 | 通过 |
| `--warn` `#f2cc7a` | 12.39:1 | 通过 |
| `--danger` `#ff8b9a` | 8.51:1 | 通过 |
| `--ok` `#7fe0a8` | 11.88:1 | 通过 |

全 12 主题矩阵（含焦点环、border、syntax）见 `ui-overlap-audit.md` §「12 主题实数矩阵」，本文不复制完整表，避免两处漂移；引用时以该节为准。

主题验收：
- 每主题正文/次要/三级文字 ≥4.5:1；非文字控件边界/焦点环 ≥3:1。
- `marguerite-night` 下卡片圆角 20、按钮 12；`liquid-glass` 下 22/26、14；不得把基线 14 写死。
- 深浅主题切换后，不得出现硬编码颜色残留（`node scripts/check-webui-colors.mjs`）。

---

## 11. 通用机器验收协议

每个页面/组件提示词的验收都按以下四层执行：

1. **存在性**：选择器存在且可见（`getBoundingClientRect().width > 0`）。
2. **几何**：宽/高/位置/间距与文档值一致（±0.5px）；阅读列不漂移。
3. **样式**：computed 颜色、字号、行高、圆角、边框、阴影与令牌一致；对比度达标。
4. **行为**：悬停/按下/焦点/禁用/加载/失败/空/超长/窄屏逐态触发，命中测试 `elementFromPoint` 返回自身或子元素。

统一「算没做到」清单：
- 任何一态缺失或不可触发。
- 任何浮层压住可点击控件（命中测试返回浮层）。
- 任何文本溢出容器且无 `ellipsis/line-clamp/scroll` 策略。
- 任何长英文/长数字撑破布局。
- 任何主题下对比度低于下限。
- 任何动效在 `prefers-reduced-motion` 下仍在位移/循环。
- 用裸值（非令牌）实现颜色、圆角、时长。

---

## 12. 本文的未取得项

| 项 | 原因 |
|---|---|
| 各页面在 375/768/1024/1440 下的真实首屏截图读数（逐页） | 本次只对对话页截图取证；其余页面引用 `ui-overlap-audit.md` 的实测，未逐页重测 |
| 主题 `marguerite-night` 下所有组件的最终 computed 值 | world.css 覆写面较大，逐组件实测需起 dev server；本文以源码与截图抽样为准 |
| 桌宠真实可点击区域与动画帧尺寸 | `components/pet/**` 本轮未运行、未改；只引用审计中的实测实例 |
| 输入区在 1024/960 下的精确高度预算 | 需运行态测量；截图仅覆盖 1920×1080 |
