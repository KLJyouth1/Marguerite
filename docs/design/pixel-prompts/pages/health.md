# 健康页（总览 / 引擎）· 逐像素提示词

> 路由：`/overview`（健康总览）、`/engine`（引擎健康）。
> 组件：`views/OverviewView.vue`、`views/EngineHealthView.vue`、`components/RouteHubShell.vue`。
> 数值来源：源码行号标注；未写明的标「未取得」。

---

## 1. 总览页 `/overview`

| 项 | 内容 |
|---|---|
| 对象 | `.ov-statusline` |
| 位置 | 页面顶部，直接坐在画布上，**不套填充卡** |
| 具体值 | `display:flex; flex-wrap:wrap`；`gap:8px 12px`；`padding:8px 0 4px`；状态字形 30×30、`radius:var(--radius-md)`、ok@12% 底；状态词 `var(--fs-xl)`=26px/700/1；计数 14px，数字 600 `tabular-nums`；新鲜度 12px `--text-dim` |
| 态 | ok / degraded（warn）/ action_required（danger）/ unavailable（danger）/ loading（surface-2 + dim） |
| 验收 | 状态词与 30px 字形中心对齐；计数可点且焦点环 2px accent；状态色与文字一致 |
| 禁止项 | 给状态行套整宽底板；状态词 19px；计数只给颜色不给词 |

### KPI 卡

- `.ov-kpis`：3 列网格、`gap:12px`、`margin-top:18px`；≤900 退 1 列（未取得断点，待运行态确认）。
- KPI 卡使用 `.control-stat`：`padding:18px`；`radius:var(--radius-card)`；数字 `var(--fs-2xl)`=32px/700 `tabular-nums`；标签 12px `--text-muted`；入场 280ms，三卡依次延迟 0/40/80ms。
- 验收：三卡等高；数字不跳宽；入场后无残留动画。
- 禁止项：KPI 数字 26px；用 5 种强调色；卡片间 8px。

### 健康发现列表

| 项 | 内容 |
|---|---|
| 对象 | `.health-findings` / `.health-finding` |
| 具体值 | 列表 `grid; gap:12px`；卡片 `background:var(--bg-surface)`；`border:1px solid var(--border)`；`radius:var(--radius-lg)`；状态点 8×8、`radius:full`；标题 14px/600；说明 12px `--text-muted` |
| 态 | error（danger 点）/ warn（warn 点）/ info（accent 点）/ ok（ok 点）；展开证据 / 修复步骤 / 复制 |
| 验收 | 状态点 8px；四种状态可区分且都有文字；展开不改变卡片宽度；长路径换行 |
| 禁止项 | 10px 以上状态点；错误只用红色；长路径撑破卡片 |

### 环境读数

- `.ov-readout`：无卡壳、`gap:6px 24px`、12px、`--text-dim`；键 12px、值 mono 12px；复制键 20×20；版本号右对齐 `margin-left:auto`。
- 验收：复制键命中 20×20 可接受（低于 24，列入组件差距）；版本不换行。
- 禁止项：六个填充胶囊；值用正文色抢注意力。

---

## 2. 引擎健康页 `/engine`

| 项 | 内容 |
|---|---|
| 对象 | 根容器 |
| 具体值 | `max-width:1100px`；`padding:24px 28px`；纵向间距 `var(--sp-4)`=18px |
| 卡片 | `padding:14px`；`border:1px solid var(--border)`；`radius:var(--radius-md)`；`background:var(--bg-surface)` |
| 表格 | `font-size:var(--fs-xs)`=12px；单元格 `padding:7px 8px`；表头 11px/600 `--text-muted`；行底 1px `--border`；数字 `tabular-nums` |
| 状态点 | 6×6；ok/warn/danger/info 四色；带文字标签 |
| 输入/按钮 | 输入 `padding:7px 10px`；按钮同 `.btn--sm`（5px 10px、12px） |
| 态 | 加载（骨架行）/ 空（说明 + 刷新）/ 失败（错误条 + 重试）/ 长错误折叠 |
| 验收 | 1440 下内容宽 ≤1100；表格可横向滚动且不撑破页面；失败详情可展开；状态点 + 文案 |
| 禁止项 | 表格 14px；卡片 padding 24；错误文本溢出单元格 |

### 诊断表

- 列：方法名（mono 12px）/ 状态 / 值 / 失败详情。
- 失败详情折叠区：`max-height:200px; overflow:auto`；`white-space:pre-wrap`。
- 验收：方法名不换行省略；详情展开后行高变化但列宽不变。
- 禁止项：失败详情默认全展开；值列被方法名挤到换行。

### MCP 区块（引擎页内）

- 表格列：服务器 / 状态 / 工具数 / 操作；状态 badge `padding:1px 8px`、pill、11px。
- 新增表单：输入 34px；按钮主/次并排；错误行在输入下方 4px。
- 验收：与 `/mcp` 页同一套行高、badge、按钮尺寸。
- 禁止项：两页同功能不同尺寸。

---

## 3. 响应式

| 断点 | 总览 | 引擎 |
|---|---|---|
| ≤900 | KPI 3→1 列 | 表格横向滚动 |
| ≤768 | 状态行换行，动作另起一行 | padding 24→16；卡片 14→12 |
| ≤480 | 状态词 26→22；计数换行 | 表格只保留方法/状态，详情进展开 |

禁止项：窄屏强行 3 列 KPI；表格压缩到文字重叠。

---

## 4. 主题与对比度

- 状态色必须同时有文字；ok/warn/danger 对卡片底 ≥4.5:1。
- 状态点对底 ≥3:1；焦点环 ≥3:1。
- `marguerite-night` 下卡片圆角 20（`--radius-card`），表格卡 12（`--radius-md`）。
- **算没做到**：健康页用红色大色块；状态点小于 6px；长错误文本被截断不可展开。

---

## 5. 机器验收

| # | 断言 | 通过条件 |
|---|---|---|
| H1 | 总览状态行 | 无填充卡；30px 字形 |
| H2 | KPI 列数 | 3（≥900）；1（<900） |
| H3 | KPI 数字 | 32px，tabular |
| H4 | 发现卡状态点 | 8px + 文字 |
| H5 | 引擎 max-width | 1100 |
| H6 | 引擎 padding | 24/28 |
| H7 | 表格字号 | 12px |
| H8 | 单元格 padding | 7/8 |
| H9 | 错误详情 | 可展开、可滚 |
| H10 | 768 宽 | 无横向溢出 |
