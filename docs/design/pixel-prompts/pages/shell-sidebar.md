# 侧边栏 · 逐像素提示词

> 组件：`App.vue`、`SidebarConversations.vue`、`SidebarResizer.vue`；样式：`assets/base.css`、`styles/sidebar*.css`。
> 宽度常量：`utils/sidebarLayout.ts:3-5`（min 240 / default 260 / max 480）。

---

## 1. 容器与宽度

| 项 | 内容 |
|---|---|
| 对象 | `.sidebar` |
| 位置 | 视口左侧，独立列；移动端为抽屉 |
| 具体值 | 默认宽 260px；可拖拽范围 240–480px；`--sidebar-width` 驱动；`height:100%`；`background:var(--sidebar-bg)`；右边框 1px `var(--sidebar-border)`；`z-index` 低于抽屉/弹窗 |
| 态 | 展开 / 拖拽中 / 图标轨 64px / 隐藏 / 移动抽屉 |
| 验收 | 240–480 内拖动实时跟手；≤1024 不挤压内容区；折叠后图标轨 64±0.5 |
| 禁止项 | 宽度小于 240（除图标轨）；拖拽时内容区重排抖动；侧栏盖住顶栏 |

---

## 2. 品牌区与折叠按钮

| 项 | 内容 |
|---|---|
| 对象 | `.sidebar-brand`、`.sidebar-dock-toggle` |
| 具体值 | 品牌行高 52px；左右 padding 12px；Logo 18px；字标 13px/600；折叠按钮 28×28、`radius:var(--radius-sm)`、图标 18px |
| 态 | 默认 / 悬停 `--sidebar-item-hover` / 聚焦 `--focus-ring` / 图标轨只显示 Logo |
| 验收 | 折叠按钮完整落在侧栏内（1024 宽审计已修）；点击命中 ≥28×28 |
| 禁止项 | 折叠按钮被裁一半；logo 与折叠键重叠 |

---

## 3. 新建任务

| 项 | 内容 |
|---|---|
| 对象 | `.sidebar-new-session` |
| 具体值 | 宽 `calc(100% - 24px)`；`min-height:36px`；`padding:8px 12px`；`radius:var(--radius-control)`；主色渐变；文字 13px/600；右侧 `Ctrl+Shift+K` kbd 11px、`padding:1px 5px`、`radius:4px`、`background:rgba(0,0,0,.18)` |
| 态 | 默认 / 悬停（亮度 +4%）/ 按下（0.98）/ 聚焦（焦点环）/ 图标轨（仅 + 图标，kbd 隐藏） |
| 验收 | kbd 完整可见且不超出按钮右内边距；240 宽下 kbd 仍完整；按钮高度 36±0.5 |
| 禁止项 | kbd 被侧栏右缘裁切（截图疑似裁切，需运行态复核）；图标轨仍显示 kbd |

---

## 4. 主导航

| 项 | 内容 |
|---|---|
| 对象 | `.sidebar-fn-item` |
| 具体值 | `min-height:34px`；`padding:7px 12px`；`gap:10px`；`radius:var(--radius-md)`；图标 16px；文字 13px/500；行间距 2px |
| 态 | 默认 `--sidebar-text` / 悬停 `--sidebar-item-hover` / 当前页 `--sidebar-item-active` + 文字 strong + 左侧 2px accent 条 / 聚焦环 / 图标轨（图标居中，tooltip） |
| 验收 | 当前项左条 2px；图标与文字中心线对齐；34px 行高；图标轨 tooltip 不被裁切 |
| 禁止项 | 只用背景色表示当前页；行高 28；图标 20px 混用 |

---

## 5. 项目区与会话列表

| 项 | 内容 |
|---|---|
| 对象 | `.sidebar-history`、`.sidebar-history-list`、`.sidebar-history-item` |
| 具体值 | 列表 `flex:1; min-height:160px; overflow-y:auto; padding:4px 8px 8px`；会话行 `min-height:38px`；`padding:8px 10px`；`margin:1px 4px`；`radius:var(--radius-md)`；标题 12px/500/1.35、单行省略；当前项 `--sidebar-item-active`、字重 500 |
| 态 | 默认 / 悬停 / 当前 / 置顶 / 拖拽排序 / 多选 / 空（「暂无任务」）/ 加载骨架 / 读取失败（重试） |
| 验收 | 行高 38±0.5；标题省略不撑宽；列表最小高 160；空态居中 12px；拖拽指示线 2px accent |
| 禁止项 | 会话行高随标题变化；列表无限压缩到 0；空态用 14px 标题 |

### 5.1 项目分组

- 分组标题 11px/600/大写间距 0.06em/`--sidebar-text-soft`；右侧 `+ / 搜索 / 更多` 三个 24×24 图标，悬停才显形。
- 验收：三个按钮不挤压标题；分组折叠箭头 12px；折叠状态持久化。
- 禁止项：操作按钮常驻导致标题截断；分组标题换行。

### 5.2 智能体筛选 chip

- `padding:3px 10px`；`radius:pill`；`font-size:12px`；accent@12% 底、accent@32% 边框；悬停 18%。
- 验收：chip 高度 ≥22；可一键清除；长名称省略。
- 禁止项：chip 撑破侧栏；清除按钮热区 <24。

---

## 6. 底部设置与图标轨

| 项 | 内容 |
|---|---|
| 对象 | `.sidebar-foot`、`.sidebar-icon-anchor` |
| 具体值 | 底部行高 44px；设置项 34px；图标 16px；图标轨宽 64px、每个锚点 40×40、`radius:var(--radius-md)`；图标轨浮出菜单宽 220px、`radius:var(--radius-md)`、`shadow:lg`、z=720 |
| 态 | 默认 / 悬停 / 聚焦 / 图标轨浮出 / 抽屉打开 |
| 验收 | 图标轨按钮完整落在 64px 内；浮出菜单不被视口裁切；设置入口距底 8px |
| 禁止项 | 图标轨按钮 44px 溢出；浮出菜单盖住内容区主按钮 |

---

## 7. 移动抽屉

| 项 | 内容 |
|---|---|
| 对象 | `.sidebar--drawer` |
| 具体值 | 宽 `min(280px, 100vw - 24px)`；遮罩 z=700、`background:rgba(0,0,0,.45)`；抽屉 z=710；`radius:0 var(--radius-panel) var(--radius-panel) 0`；入场 280ms `--ease-out` |
| 态 | 关闭 / 打开 / 拖拽关闭 / 点击遮罩关闭 / Esc 关闭 |
| 验收 | 抽屉不超出视口；遮罩点击关闭；焦点 trapped；关闭后焦点回触发按钮 |
| 禁止项 | 抽屉盖住顶栏关闭键；打开时背景可滚动；无 Esc |

---

## 8. 主题与对比度

- 侧栏使用 `--sidebar-*` 独立色组；不得复用正文 `--bg-surface`。
- 正文/次要/三级文字 ≥4.5:1；当前项背景与默认项差 ≥1.15:1；边框 ≥1.2:1。
- `marguerite-night` 下侧栏背景 `#090E1A`（截图取样），与主画布 `#141729` 有明确分层。
- **算没做到**：侧栏与内容区同色无边；当前项只靠字重；图标轨浮出菜单文字 <12px。

---

## 9. 机器验收

| # | 断言 | 通过条件 |
|---|---|---|
| S1 | 默认宽 | 260±0.5 |
| S2 | 拖拽范围 | 240–480 |
| S3 | 图标轨 | 64±0.5 |
| S4 | 新建按钮高 | 36±0.5 |
| S5 | 导航行高 | 34±0.5 |
| S6 | 会话行高 | 38±0.5 |
| S7 | 列表最小高 | ≥160 |
| S8 | 移动抽屉宽 | ≤280，且 ≤100vw-24 |
| S9 | 抽屉焦点 | 打开 trapped，关闭归还 |
| S10 | 1024 宽 | 折叠键完整可见 |
