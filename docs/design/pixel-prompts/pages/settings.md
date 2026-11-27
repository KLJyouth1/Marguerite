# 设置 · 逐像素提示词

> 组件：`components/settings/SettingsDialog.vue` + `components/settings/**`；样式：`styles/control-visual-system.css`、`assets/base.css`。
> 形态：居中对话框，不是独立路由页。

---

## 1. 遮罩与对话框

| 项 | 内容 |
|---|---|
| 对象 | `.settings-overlay` / `.settings-modal` |
| 位置 | 视口居中 |
| 具体值 | 遮罩 `position:fixed; inset:0`；`background:rgba(0,0,0,.45)`；`backdrop-filter:blur(30px) saturate(110%)`；`z-index:var(--layer-modal-scrim)`=800 |
| 对话框 | `width:min(820px, calc(100vw - 48px))`；`height:min(560px, calc(100vh - 48px))`；`max-height:calc(100vh - 48px)`；`border:1px solid var(--border)`；`radius:var(--radius-panel)`；`background:var(--bg-surface)`；`shadow:var(--shadow-xl)`；`z-index:var(--layer-modal)`=810；`overflow:hidden` |
| 态 | 打开（280ms `--ease-out`，scale .98→1、opacity 0→1）/ 关闭 / Esc / 点击遮罩 / 内部滚动 / 移动全屏 |
| 验收 | 1440×900 下 820×560 居中；1024×768 下 ≤976×720；375 宽全屏贴边、`radius:0`；焦点 trapped；关闭后焦点归还 |
| 禁止项 | 宽高超出视口；遮罩点击不关闭；打开时背景可滚；无 Esc；关闭时焦点丢失 |

---

## 2. 内部骨架

| 项 | 内容 |
|---|---|
| 对象 | `.settings-shell` / `.settings-sidebar` / `.settings-content` |
| 具体值 | `display:flex`；高 100%；左导航宽 150px、`padding:14px 10px`、右边框 1px、`background:var(--bg-elevated)`；内容 `flex:1; min-width:0; padding:20px; overflow-y:auto` | <!-- WALL-CLAIM-OK: 高 100% 是 CSS 布局值，不是覆盖率结论 -->
| 头部 | 标题 19px/600；关闭键 32×32；头部高 56px；底边框 1px |
| 底部 | 高 56px；右对齐操作；顶部 1px 边框；`padding:0 20px` |
| 态 | 左导航项：默认 / 悬停 / 当前（accent 12% 底 + accent 文字 + 2px 左条）/ 聚焦 / 禁用 |
| 验收 | 内容区滚动条只在内容列；左导航不滚；当前项左条 2px；关闭键命中 32×32 |
| 禁止项 | 整窗滚动；左导航被内容挤压；当前项只靠字重 |

---

## 3. 设置分区与表单

| 对象 | 具体值 | 态/验收 |
|---|---|---|
| 分区标题 | 14px/600；`margin:0 0 4px`；说明 12px `--text-muted`；分区间距 24px | 不出现 19px 分区标题；说明不超 2 行 |
| 表单行 `.settings-row` | `display:flex; justify-content:space-between; gap:16px`；`min-height:44px`；`padding:10px 0`；底边 1px `--border` | 标签不换行；控件右对齐；最后一行无底边 |
| 输入框 `.control-input` | `min-height:34px`；`padding:7px 10px`；`radius:var(--radius-control)`；14px；focus 边框 `--border-focus` + 环 | 与按钮同高；错误边框 danger + 下方 4px 文案 |
| 下拉 `.control-select` | 高 34px；右侧 chevron 12px；菜单 `radius:md`、`shadow:lg` | 菜单不越界；键盘可选 |
| 开关 `.control-switch` | 轨道 36×20；圆点 16；行程 16px；120ms | 命中 ≥36×20（高度低于 24，需外层扩大）；键盘空格切换 |
| 数字/滑杆 | 数字宽度 `5ch`；滑杆高 4px、thumb 14px | 数值不跳宽；键盘步进 |
| 危险操作 | danger 文字或 danger 边框；二次确认 | 不与主操作并排；确认文案含对象名 |

---

## 4. 设置内容族

仓库实际设置分区（以 `components/settings` 目录为准）：

| 分区 | 关键控件 | 验收重点 |
|---|---|---|
| 通用/外观 | 主题卡、语言、字号、动效 | 主题卡 2 列网格；选中态边框 accent；预览不闪 |
| 模型与推理 | 模型列表、默认档位、自定义模型表单 | 行高 ≥44；不可用模型有原因；保存后立即生效 |
| 智能体/专家 | 主智能体选择、专家卡 | 卡宽一致；长名省略；切换有确认 |
| 工具与权限 | 开关组、路径/命令白名单 | 开关命中 ≥36×20；危险开关二次确认 |
| MCP/技能 | 服务器表、技能开关 | 见 `mcp.md` / `skills-channels.md` |
| 数据与存储 | 导出、清理、备份 | 危险按钮 danger；进度可见 |
| 关于/更新 | 版本、更新通道、检查更新 | 版本号等宽；检查中按钮 loading |

未取得：每个分区的最终 DOM 选择器与逐项尺寸；需运行态 `getComputedStyle` 补齐。

---

## 5. 窄屏

| 断点 | 变化 | 验收 |
|---|---|---|
| ≤768 | 左导航变顶部横向 tab；对话框 `width:100vw; height:100dvh; radius:0` | tab 可横滚；内容仍可滚；关闭键固定可见 |
| ≤480 | 表单行纵向排列；标签在上、控件在下 | 控件占满宽；不出现横向滚动 |

禁止项：窄屏仍用 150px 左导航；关闭键被内容顶出视口；表单两列挤压。

---

## 6. 主题与对比度

- 对话框必须实底（`--bg-surface`）或 ≥92% 暗纱；遮罩模糊不得让下层文字仍可读成噪音。
- 分区标题/正文/说明 ≥4.5:1；开关轨道与圆点 ≥3:1；焦点环 ≥3:1。
- `marguerite-night` 下对话框圆角 24（`--radius-panel`），不是基线 18。
- **算没做到**：设置项文字 11px；遮罩透明度 <0.35；主题切换后表单仍用旧色。

---

## 7. 机器验收

| # | 断言 | 通过条件 |
|---|---|---|
| ST1 | 对话框尺寸 | 820×560（1440）；≤视口-48 |
| ST2 | 圆角 | 24（night）/18（基线） |
| ST3 | 左导航宽 | 150px |
| ST4 | 内容 padding | 20px |
| ST5 | 行高 | ≥44px |
| ST6 | 输入/选择 | 34px，与按钮同高 |
| ST7 | 开关命中 | ≥36×20 + 外层 ≥24 高 |
| ST8 | 焦点 | trap + 归还 |
| ST9 | 375 宽 | 全屏、无横向溢出 |
| ST10 | 暗纱 | ≥92% 或实底 |
