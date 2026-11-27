# 顶栏 · 逐像素提示词

> 组件：`App.vue`、`components/shell/TopbarStatusBand.vue`；样式：`assets/base.css`、`styles/shell-a11y.css`。
> 权威：`docs/design/ui-overlap-audit.md` 的「顶栏策略 B」优先于本文。

---

## 1. 两种顶栏

| 形态 | 选择器 | 定位 | 高度 | 用途 |
|---|---|---|---|---|
| 全局浮栏 | `.topbar` | `position:absolute; inset:12px 12px auto` | 36px（栏体），三档变量 52/48/40 | 非对话页，透明胶囊浮在内容上 |
| 对话栏 | `.topbar--chat` | `position:relative` | `var(--shell-topbar-h,52px)`，三档 52/48/40 | 对话页，实底，与内容同一网格 |

全局浮栏：
- `padding:0`；`gap:12px`；`border:0`；`background:transparent`；`pointer-events:none`；`z-index:var(--layer-aux)`。
- 左右簇 `.topbar-left/.topbar-right` 才 `pointer-events:auto`。
- 验收：栏带内可见内容 = 0；内容视口 top=54；栏下沿=50；clearance=+4（审计修后读数）。

对话栏：
- `grid-template-columns:auto minmax(0,1fr) auto auto`（**四列**，防四个子元素自动换行）；`margin:4px 0 0 4px`；`padding:0 20px 0 12px`；`border:1px solid var(--border)`；`border-right:0`；`radius:var(--radius-lg) 0 0 0`；`background:var(--bg-surface)`；`gap:8px`。
- 验收：连接胶囊、语言、主题菜单全部在第一行；不得溢出到对话转写区（审计曾出现 56px 下溢）。

禁止项：
- 给全局浮栏加不透明底板；
- 对话栏只声明 3 列却放 4 个子元素；
- 用 `position:fixed` 另起一套高度。

---

## 2. 左簇

| 对象 | 具体值 | 态/验收 |
|---|---|---|
| 侧栏折叠键 `.sidebar-dock-toggle` | 36×36；`radius:var(--radius-md)`；图标 18px | 悬停 `--bg-elevated`；聚焦环；1024 宽完整可见 |
| 返回键 | `.btn--icon` 32×32 | 仅子页面出现；不挤压标题 |
| 标题 | 13px/600；单行省略；`min-width:0` | 375 宽仍可读；不把右侧簇挤出 |
| 路由操作 `.topbar-route-header` | 自适应宽；`gap:8px` | 不换行；操作数 >3 时收进「更多」 |
| 模式徽章 | 高 24；`padding:1px 8px`；11px；pill | 长文案省略；不压标题 |

---

## 3. 右簇与状态胶囊

| 项 | 内容 |
|---|---|
| 对象 | `.topbar-right`、`.status-band`、`.status-chip` |
| 具体值 | 右簇 `display:flex; gap:8px; margin-left:auto`；状态带高 = `--shell-topbar-h`；chip 高 28px；`gap:5px`；`padding:0 var(--sp-2)`=8px；`radius:pill`；字体 11px；状态点 6×6 |
| 态 | 已连接（ok 点）/ 连接中（accent 静态环）/ 断连（danger 点 + 文案）/ 禁用（dim）/ 悬停（`--bg-elevated`）/ 聚焦环 |
| 验收 | chip 高 28±0.5；右缘距栏右 0；不超出 4 列网格；`embedded` 时背景透明 |
| 禁止项 | 连接状态只给色点不给文字；chip 高 24/32 混用；语言/主题菜单压住状态胶囊 |

### 3.1 窗口控制

- 最小化/最大化/关闭各 36×28；图标 12px；关闭悬停 `--danger` 底、白字。
- 验收：三键总宽 ≤108；不与状态胶囊重叠；关闭键右缘距视口 0。
- 禁止项：自绘窗口键盖住系统标题栏拖拽区。

### 3.2 主题菜单

- `top:calc(100%+6px); right:0`；`min-width:150px`；`padding:4px`；`radius:var(--radius-md)`；`shadow:lg`；项 `7px 10px`、14px、`radius:sm`。
- 验收：不超出视口；当前主题有勾选；Esc/外部点击关闭。
- 禁止项：菜单被顶栏 `overflow:hidden` 裁切。

---

## 4. 安全区与滚动

- 非对话页：`.main` 内容视口 `margin-block-start:54px; padding-block-start:6px`。
- 对话页：`.content--chat` 排除该 margin，`top=56` 为布局值。
- 滚动条槽：全局 6px；右缘浮条 56px。
- 验收（审计口径）：滚动到底，栏带 `y=0..50` 内可见内容面积 = 0；任何控件不被栏覆盖。
- 禁止项：用栏的模糊/渐变遮住滚动文字；内容从栏下 0px 处开始。

---

## 5. 主题与对比度

| 角色 | `marguerite-night` |
|---|---|
| 栏底 | `--bg-surface` `#0d1430`（对话栏实底） |
| 全局浮栏 | 透明，文字直接压内容 → 必须有 ≥82% 暗纱或改实底 |
| 标题 | `--text` 16.99:1 |
| 次要 chip | `--text-muted` 11.15:1 |
| 断连 | `--danger` 8.51:1 |

**算没做到**：透明栏文字压在浅色内容上低于 4.5:1；状态点对比 <3:1；主题切换后栏底硬编码。

---

## 6. 机器验收

| # | 断言 | 通过条件 |
|---|---|---|
| B1 | 全局栏高 | 36px；三档变量 52/48/40 |
| B2 | 内容安全区 | top=54；栏带内容=0 |
| B3 | 对话栏列数 | 4 列，无第二行 |
| B4 | 状态 chip | 28±0.5px |
| B5 | 窗口控制 | 总宽 ≤108，右缘贴边 |
| B6 | 主题菜单 | 不越界、可 Esc |
| B7 | 1024 宽 | 折叠键完整 |
| B8 | 375 宽 | 无横向溢出，标题仍可读 |
