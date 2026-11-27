# MCP 页 · 逐像素提示词

> 路由：`/mcp`。组件：`views/McpView.vue`、`components/ControlSwitch.vue`、`components/EmptyState.vue`。
> 数值来源：`McpView.vue` 行号；未声明的写「未取得」并说明原因。
> 本文只写规格，不改源码。

---

## 1. 页面骨架

| 项 | 内容 |
|---|---|
| 对象 | `.control-stage.mcp-stage` |
| 位置 | 内容区内，水平居中 |
| 是什么 | 标题区 + 服务器表 + 新增/编辑表单 + 插件 MCP 进程 + 工具清单 |
| 具体值 | `max-width:1200px`；`margin:0 auto`；`padding:24px 28px`；卡片纵向 `margin-top:16px`；块间距 16px |
| 态 | 加载 / 有数据 / 空 / 加载失败 / 筛选无结果 / 表单打开 / 保存中 |
| 验收 | 1440 下内容宽 ≤1200；左右 padding 28；卡片间距 16±0.5；页面只有外层滚动 |
| 禁止项 | 用 14px 卡片间距；内容贴边；卡片嵌套卡片超过两层 |

窄屏（`@media max-width:767.98px`）：`.mcp-stage` padding `18px 14px`；`.mcp-form` 单列；`.mcp-search` `flex:1 1 100%`。

---

## 2. 标题区与工具条

| 对象 | 具体值 | 态/验收 |
|---|---|---|
| 标题块 | 标题用 `.control-stage__title`；副标题 `.control-stage__subtitle`；标题/副标题间距 7px | 副标题不换行超过 2 行；1440 下与操作区同一基线 |
| 刷新按钮 | `.btn .btn--ghost`；图标 16px；`padding:7px 14px`；14px/600；radius `--radius-control`（night=12） | `busy` 时 disabled；点击后 1 帧内显示禁用态；命中 ≥32×32 |
| 新增服务器 | `.btn .btn--primary`；同上尺寸；accent 底、`--accent-foreground` 字 | 与刷新按钮间距 8px；不因加载消失 |
| 工具条 `.mcp-toolbar` | `display:flex; flex-wrap:wrap; align-items:center; gap:10px; margin-top:14px` | 1440 下搜索 + chips + 计数同一行；1024 下可换行 |
| 搜索 `.mcp-search` | `min-width:260px`；`padding:7px 11px`；`radius:var(--radius-md)`；`gap:8px`；`background:var(--bg)`；边框 1px hairline | 输入 12px；focus 边框 accent；清空后回到全部结果 |
| 筛选 chip `.mcp-chip` | `padding:5px 12px`；`radius:pill`；12px；默认 dim；active accent@12% 底 + accent 边框/文字 | 高度约 26px；4 个 chip 可换行；active 与 hover 可区分 |
| 计数 `.mcp-count` | 11px `--text-dim`；`tabular-nums` | 格式「已启用 N/M」；不换行 |

禁止项：搜索框与 chip 不同行基线；active chip 只改背景不改文字；计数用 12px 抢视觉。

---

## 3. 服务器表

| 项 | 内容 |
|---|---|
| 对象 | `.mcp-card` + `.mcp-table` |
| 具体值 | 卡片 `margin-top:16px; padding:16px; border:1px solid var(--hairline); radius:var(--radius-md)`（night=12）；背景 `var(--card)`；卡头 `flex; wrap; gap:10px`；标题 14px/700；表格 `width:100%; border-collapse:collapse; margin-top:10px; font-size:12px` |
| 列 | 名称 / 传输方式 / 启用 / 参数 / 环境变量键 / 探测结果 / 操作（7 列） |
| 单元格 | `padding:7px 8px`；`text-align:left`；`vertical-align:top`；底边 1px hairline；表头 12px/600 `--text-dim` |
| 代码 | `.mcp-code` 11px mono、`word-break:break-all`；`.mcp-env` 11px mono、`--text-muted` |
| 传输方式 | `.mcp-kind` `padding:1px 7px`、11px、pill、`--bg-hover` 底、`--text-dim` 字 + 6px 右距 |
| 操作 | `.mcp-actions` `flex; gap:6px; flex-wrap:wrap`；按钮 `.btn--sm .btn--ghost`（5px 10px、12px）；删除 `.mcp-danger` 用 danger 文字 |
| 态 | 行悬停不改变行高；探测中按钮 disabled；删除有确认对话框；复制成功/失败有 note |

验收：
- 表格总宽 = 卡片内容宽；只在表格容器内横向滚动，不撑破页面。
- 单元格 7/8，表头 12px；代码 11px；长 URL/长参数 `break-all` 后不溢出。
- 操作按钮换行后仍右对齐；删除按钮与普通按钮有 ≥8px 视觉间隔或分隔。
- 1440 下「操作」列不被挤成 2 行；如空间不足，低频操作进「更多」。

禁止项：表格 14px；单元格 padding 12；长参数撑破卡片；删除按钮与编辑按钮同色。

---

## 4. 空态 / 筛选空态

| 项 | 内容 |
|---|---|
| 对象 | `EmptyState`（`test-id="mcp-empty"` / `"mcp-empty-filter"`） |
| 具体值 | `.empty-panel` `padding:40px var(--sp-4)`；居中；`gap:12px`；图标 28px `--text-dim`；标题 14px/600；说明 12px/1.6 `--text-muted`；说明 `max-width:640px` |
| 态 | 无服务器（插件图标 + 新增动作）/ 筛选无结果（搜索图标 + 清空提示，无新增动作） |
| 验收 | 空态高度 ≥240；新增按钮在说明下方 12px；筛选空态不显示「新增服务器」 |
| 禁止项 | 两种空态共用同一文案；空态用 19px 标题；空态卡加边框 |

---

## 5. 新增 / 编辑表单

| 项 | 内容 |
|---|---|
| 对象 | `.mcp-card` 内 `.mcp-form` |
| 具体值 | `display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:10px; margin-top:12px`；字段 `display:flex; flex-direction:column; gap:4px`；标签 11px `--text-dim`；全宽字段 `grid-column:1/-1` |
| 输入 | `.mcp-input` `padding:7px 10px`；`radius:var(--radius-sm)`；边框 1px hairline；背景 `var(--bg)`；12px；focus 边框 accent；disabled `opacity:.6` |
| 文本域 | `.mcp-textarea` 同上；`resize:vertical`；mono；`rows=3` |
| 提示 | `.mcp-field__hint` 11px/1.5 `--text-dim` |
| 操作 | `.mcp-form__actions` 全宽、`justify-content:flex-end; gap:8px; margin-top:4px`；取消 ghost、保存 primary；保存中 disabled + 文案「保存中…」 |
| 结果 | `.mcp-form__result` 全宽、`padding:8px 12px`、`radius:var(--radius-sm)`、12px；成功 ok@10%、失败 danger@10% |
| 态 | 新增（名称可编辑）/ 编辑（名称 disabled）/ 校验失败（名称空、URL 与 command 都空、env 行格式错）/ 保存中 / 保存成功 / 保存失败 |

验收：
- 名称空 → 行内错误「名称不能为空」，不关闭表单。
- URL 与 command 都空 → 「URL 与 command 至少提供一项」。
- env 格式错 → 指出具体行号；错误文本在字段下方 4px。
- 编辑态 env 占位「已设置（留空表示不改）」，不回显旧值。
- 保存中按钮宽度不变；成功后表单关闭并出现 note。

禁止项：保存失败关表单；env 回显明文；把 URL 与 command 做成互斥单选（两者均可作为传输方式，至少一项）。

---

## 6. 插件 MCP 进程表

| 项 | 内容 |
|---|---|
| 对象 | 第 3 张 `.mcp-card` |
| 列 | 插件 / 声明 / 命令 / 超时 / 状态 / 工具 / 操作 |
| 具体值 | 表格同 §3；状态 badge `padding:1px 8px`、11px、pill；运行中 ok@12% + ok 文字；已停止默认 `--bg-hover` + dim |
| 操作 | 未运行显示「启动」primary sm；运行中显示「停止」ghost sm；`pluginBusy` 时 disabled |
| 调用条 | `.mcp-call` `flex; wrap; gap:8px; margin-top:8px`；输入 `flex:1 1 180px; min-height:34px; padding:0 8px; radius:sm`；按钮 `plugins.mcp.call`，name/tool 为空时 disabled |
| 态 | 无插件 / 已声明未运行 / 启动中 / 运行中 / 启动失败 / 停止失败 / 调用返回 |
| 验收 | 启动后状态在 1 帧内变「运行中」或显示 busy；失败时保留行并显示原因；调用结果不覆盖表格 |
| 禁止项 | 启动中仍可重复点启动；状态只给色点；调用条在窄屏溢出 |

---

## 7. 工具清单

| 项 | 内容 |
|---|---|
| 对象 | 第 4 张 `.mcp-card` |
| 具体值 | `.mcp-tools` `margin-top:12px; padding-top:10px; border-top:1px solid hairline`；头部 `flex; gap:8px; flex-wrap:wrap; font-size:12px`；列表 `gap:4px; margin-top:8px`；行 `flex; gap:10px; align-items:baseline; font-size:12px`；描述 11px `--text-muted`、`word-break:break-word` |
| 态 | 未探测（灰 badge「未探测」）/ 探测中 / 0 工具（「该服务器报告 0 个工具」）/ 有工具 / 陈旧快照 / 探测失败 |
| 验收 | 工具名 mono 12px；描述 11px；长描述换行不溢出；每个服务器一块，块间距 12px |
| 禁止项 | 工具名与描述同字号；0 工具显示成空白；陈旧快照不提示 |

---

## 8. 八种状态与判据（本轮重点）

| # | 状态 | 现状/触发 | 显示要求 | 判据（通过条件） | 禁止 |
|---|---|---|---|---|---|
| M1 | 服务未配置 | `servers=[]`；`EmptyState test-id=mcp-empty` | 插件图标 + 「尚未配置任何 MCP 服务器」+ 说明 + 「新增服务器」 | 空态高度 ≥240；新增按钮可点；页面无表格残影 | 显示空表头；把空态做成一行灰字 |
| M2 | 已配置未启动 | 行存在；`enabled=false`；无 probe 结果 | 开关 off；探测列灰 badge「未探测」；操作可编辑/删除/探测 | 开关 `aria-checked=false`；行仍可见；不显示绿色工具数 | 把「未启动」显示成「失败」；隐藏该行 |
| M3 | 启动中 | `probing[name]=true` 或 `pluginBusy` | 按钮文案「探测中…」/「启动中…」并 disabled；行内出现进行态 | 同一行只能有一个进行态；按钮宽度不变；≥200ms 后才允许显示，避免闪烁 | 仍显示「未探测」；可重复点击；进度条假循环 |
| M4 | 就绪 | `probe.ok=true` | 绿色 badge「{n} 个工具」；工具清单列出名称/描述 | badge 为 ok@12% + ok 边框；工具数与实际列表项数一致；可重新探测 | 绿色 badge 但工具列表为空却不说明；工具数缓存超过 60s 不提示 |
| M5 | 就绪但调用失败 | `probe.ok=true`，后续 `tools/call` 返回错误（当前仅 `pluginCallResult` 有文本） | 必须降级为 warn：badge「可连接 · 调用失败」+ 错误码/原因 + 重试；不得仍显示纯绿 | 同一行同时出现「连接成功」与「调用失败」两个事实；错误可展开；重试可点 | 只显示绿色「N 个工具」；把调用失败吞掉；把整行标成断开 |
| M6 | 连接断开 | `probe.ok=false`（超时/拒绝/进程退出） | 红色 badge，文字优先用 `code`，无 code 用「探测失败」；`title` 给完整错误；行保留、可重试 | badge 为 danger@12% + danger 边框；错误码/原因可读；重试按钮可点；不得自动删除行 | 把断开行静默移除；只显示红点；错误只放 title 不可键盘访问 |
| M7 | 工具数超预算被裁剪 | 后端返回 `count` 大于实际下发列表（当前前端无预算逻辑） | warn badge「{shown}/{total} 工具 · 已裁剪」+ 一行说明「超出预算，仅展示前 N 个」；不得显示成就绪绿 | 显示 shown/total 两个数；说明含预算原因；提供「查看全部」或调整预算入口 | 只显示总数；裁剪后不提示；把裁剪当失败 |
| M8 | 需 DSN（第三态） | 目标服务需要 DSN 才能启动/探测；当前 `McpServer` 无 DSN 字段（`McpView.vue:275-282`），**未取得**实现 | 表单增加 secret 字段；行状态为中性「待配置 DSN」；探测按钮 disabled 并给原因；保存后进入 M3 | 未填 DSN 时不得发起探测；DSN 只写不回显；状态不是红也不是绿；提供「配置 DSN」入口 | 把缺 DSN 显示成连接失败；明文回显 DSN；允许空 DSN 探测 |

补充说明：
- M5/M7/M8 当前源码没有完整实现。M5 只有插件调用结果文本；M7 无预算字段；M8 无 DSN 字段。文档给出目标契约，状态标「待修/未取得」，不伪造现有读数。
- M3 当前只在按钮上换文案，行内 badge 不变；目标要求行内也有进行态。

---

## 9. 主题与对比度

| 角色 | `marguerite-night` | 要求 |
|---|---|---|
| 页面底 | `--bg` `#070b1a` | — |
| 卡片底 | `--card`（≈`--bg-surface` `#0d1430`） | 与页面底差 ≥1.15:1 |
| 卡片边框 | `--hairline` | ≥1.2:1 |
| 正文 | `--text` | ≥4.5:1 |
| 次要 | `--text-dim` | ≥4.5:1 |
| ok badge | `--ok` on ok@12% | ≥4.5:1 |
| danger badge | `--danger` on danger@12% | ≥4.5:1 |
| warn badge（M5/M7） | `--warn` on warn@12% | ≥4.5:1 |
| 焦点环 | `--focus-ring`（night 78%） | ≥3:1 |

卡片圆角：`--radius-md`；`marguerite-night` = **12px**，不是基线 10px。表格卡与表单卡同圆角。

**算没做到**：M5 仍显示纯绿；M6 只有红点无文字；M7 只显示总数；M8 缺 DSN 却允许探测；任何 badge 文字 <11px。

---

## 10. 机器验收

| # | 断言 | 通过条件 |
|---|---|---|
| MC1 | 页面宽 | ≤1200；padding 24/28 |
| MC2 | 卡片 | padding 16；margin-top 16；radius 12（night） |
| MC3 | 表格 | 12px；单元格 7/8；代码 11px；无横向溢出 |
| MC4 | 搜索 | min-width 260；高约 32；focus accent |
| MC5 | chip | 高约 26；active accent 底+边框+文字 |
| MC6 | 开关 | 36×20；checked=accent；focus 环 |
| MC7 | 表单 | 2 列；gap 10；输入 12px；focus accent |
| MC8 | M1 空态 | ≥240 高；新增可点 |
| MC9 | M2 | 开关 off；badge「未探测」；行不消失 |
| MC10 | M3 | 进行态唯一；按钮 disabled；无假进度 |
| MC11 | M4 | 绿色工具数与列表项数一致 |
| MC12 | M5 | 同时显示可连接 + 调用失败；warn 色；可重试 |
| MC13 | M6 | danger badge + 可读错误 + 重试 |
| MC14 | M7 | shown/total + 裁剪说明 + 入口 |
| MC15 | M8 | 缺 DSN 时探测 disabled + 原因；不回显 |
| MC16 | 768 宽 | 表单单列；搜索全宽；无横向溢出 |
