# 任务与编排 · 逐像素提示词

> 路由：`/task`、`/tasks`；对话内：`.orch-run`、`.agent-card`。
> 组件：`views/TaskWorkspaceView.vue`、`components/task/TaskHeader.vue`、`components/task/StepList.vue`、`components/chat/OrchestrationRunCard.vue`、`components/chat/SubagentCard.vue`。
> 数值来源：源码行号已标注；未写明的标「未取得」。

---

## 1. 页面骨架 `/task`

| 项 | 内容 |
|---|---|
| 对象 | `.task-view` |
| 位置 | 内容区内，可滚动 |
| 是什么 | 任务头 + 交付闸门 + 模式影响 + 步骤列表 + 操作台 |
| 具体值 | `display:grid`；`gap:var(--sp-4)`=18px；`padding:var(--sp-4)`=18px；`align-content:start`；`overflow-y:auto`；`background:var(--bg)` |
| 态 | 无任务（空态）/ 有任务 / 运行中 / 阻塞 / 完成 / 失败 |
| 验收 | 一级块间距 18px；页面左右内边距 18px；滚动只发生在 `.task-view`，无嵌套双滚动 |
| 禁止项 | 卡片间距 12/24 混用；任务头吸顶时盖住内容 |

---

## 2. 任务头 `TaskHeader`

| 项 | 内容 |
|---|---|
| 对象 | `.task-header` |
| 位置 | 页面顶部 |
| 具体值 | `padding:16px`；`border:1px solid var(--border)`；`radius:var(--radius-card)`；`background:var(--bg-surface)`；标题 `font-size:var(--fs-lg)`=19px / 600 / 行高 1.3；副标题 `var(--fs-xs)`=12px / `--text-muted`；状态徽章 `min-height:22px`、`padding:1px 8px`、`radius:pill`、`font-size:11px` |
| 态 | 草稿（accent）/ 运行（accent + 静态点）/ 等待审批（warn）/ 完成（ok）/ 失败（danger）/ 取消（dim） |
| 验收 | 标题单行省略；状态徽章与标题基线差 ≤2px；窄屏标题不挤压徽章 |
| 禁止项 | 用颜色替代状态文字；标题换行导致头部高度跳动 |

---

## 3. 步骤列表 `StepList`

| 项 | 内容 |
|---|---|
| 对象 | `.task-step` / `.step-list` |
| 具体值 | 行 `min-height:44px`；`padding:8px 12px`；`gap:10px`；`border-radius:var(--radius-md)`；序号 20×20、`radius:full`、11px/600；标题 14px/550；说明 12px/`--text-muted`；连接线 1px `--border` |
| 态 | pending（空心序号）/ running（accent 实心 + 静态环）/ done（ok + 勾）/ failed（danger + 叉）/ skipped（dim + 横线）/ 等待审批（warn） |
| 验收 | 序号中心与标题首行中心对齐；行高 ≥44；完成态有文字可读的「完成」而非只有颜色 |
| 禁止项 | 循环脉冲点；连接线穿过文字；状态只靠颜色 |

---

## 4. 操作台 `task-ops`

| 项 | 内容 |
|---|---|
| 对象 | `.task-ops` |
| 具体值 | `padding:16px`；`border:1px solid var(--border)`；`radius:var(--radius-card)`；`background:var(--bg-surface)`；标题 14px/600；行 `display:flex; gap:8px; flex-wrap:wrap`；输入 `min-height:32px`、`padding:6px 10px`、`radius:var(--radius-control)`；按钮同 `.btn` |
| 态 | 默认 / 输入聚焦 / 提交中（按钮 loading）/ 校验失败（输入 danger 边框 + 行内错误）/ 禁用 |
| 验收 | 输入与按钮同高；错误文本在输入下方 4px；提交中按钮宽度不变 |
| 禁止项 | 提交中隐藏按钮；错误只用 toast；输入高度 28 以下 |

---

## 5. 编排运行卡 `.orch-run`

| 项 | 内容 |
|---|---|
| 对象 | `.orch-run` |
| 位置 | 对话转写区，正文同列 |
| 具体值 | `width:min(100%, 820px)`；`max-width:var(--chat-col-start)`；`margin-block:0 10px`；`margin-inline:var(--chat-gutter) auto`；`padding:18px`；`border:1px solid accent@24%`；`border-left:2px solid accent@55%`；`radius:var(--radius-md)`；`background:accent@4%`；`shadow:sm`；`font-size:12px`；成员行高 48px；行距 8px；指标间距 12px |
| 态 | `running` accent / `completed` ok / `failed` danger / `partial` warn（边框、状态、进度条全部 warn） |
| 验收 | 左边缘与 `.msg-ai-text` 差 ≤2px；宽 ≤820；`partial` 不得出现 ok 绿；成员行高 48±1；超过 5 行折叠 |
| 禁止项 | `margin:0 auto` 居中；`partial` 用成功绿；分母未知时画 0%；状态胶囊与正文标题矛盾 |

### 5.1 卡头三行

| 行 | 选择器 | 具体值 | 态/验收 |
|---|---|---|---|
| 身份行 | `.orch-run__headline` | `display:flex; gap:8px`；徽章 `padding:1px 8px`、11px、pill；状态 `padding:1px 8px`、11px；耗时 11px `tabular-nums`；折叠键 `padding:2px` | 目标长时状态不被挤成省略号；折叠箭头 90° 旋转 120ms |
| 目标行 | `.orch-run__goal` | 14px/600/1.45；`line-clamp:2`；`word-break:break-word` | 两行后省略；不把状态挤走 |
| 进度行 | `.orch-run__meter` | `gap:8px`；轨道高 4px、pill、`text-dim@22%`；填充 accent/ok/danger/warn；比例 11px `tabular-nums`、右对齐、`min-width:30px` | 不确定态 38% 光条 1800ms 循环；确定态宽度过渡 120ms |

### 5.2 成员行

| 项 | 内容 |
|---|---|
| 对象 | 成员行 / 阻塞行 |
| 具体值 | 成员行高 48px；阻塞行 72px；名称 12px/600；角色 11px `--text-dim`；状态徽章 11px；工具数 11px `tabular-nums` |
| 态 | 排队 / 运行 / 完成 / 失败 / 阻塞 / 取消 |
| 验收 | 5 行后折叠；展开不改变卡片宽度；失败行可点开原因 |
| 禁止项 | 成员行高随内容变化；失败原因被折叠后不可达 |

截图实况：卡内出现「已完成，但 5 名成员失败」+「进行」+ 5/5 满格，三者互相矛盾（G-03）。

---

## 6. 子代理卡 `.agent-card`

| 项 | 内容 |
|---|---|
| 对象 | `.agent-card` |
| 位置 | 对话内子代理结果 |
| 具体值 | `max-width:560px`；`padding:10px 12px`；`gap:6px`；`border:1px solid var(--border)`；`border-left:3px solid var(--text-dim)`；`radius:var(--radius-md)`；`background:var(--bg-surface)`；`shadow:xs`；标题 12px/650；摘要 12px/1.55；时间 12px `tabular-nums`；徽章 11px/700/大写/`padding:2px 7px` |
| 态 | ok（ok 左边）/ err（danger 左边）/ run（accent 左边）；悬停显示时间；触屏常显；摘要 3 行截断；展开「更多」 |
| 验收 | 左边条 3px；摘要超 3 行出现「展开」；展开后卡宽不变；时间在悬停 120ms 内淡入 |
| 禁止项 | 用状态色给摘要文字上色；摘要无限展开；时间常驻占位导致标题截断 |

---

## 7. 状态与异常矩阵

| 场景 | 期望 | 验收 |
|---|---|---|
| 无任务 | 空态卡：标题 + 一句说明 + 新建入口 | 空态卡与任务卡同列宽、同左基线 |
| 任务恢复失败 | 顶部错误条 danger@7%、左边 2px danger、重试按钮 | 不遮挡任务头；重试可点 |
| 编排部分失败 | 全卡 warn，标题明确「部分成员失败」 | 不出现「进行」 |
| 长目标 | 2 行截断 + tooltip 全文 | 不撑高卡头 |
| 窄屏 ≤768 | 成员行仍 48px；指标换行；卡 padding 14 | 无横向滚动 |
| 超多成员 | 5 行后折叠「查看全部 N 名」 | 展开后页面可滚，不内嵌滚动 |

---

## 8. 机器验收

| # | 断言 | 通过条件 |
|---|---|---|
| T1 | `.task-view` 一级块间距 | 18±0.5px |
| T2 | 任务卡 padding | 16px |
| T3 | 步骤行高 | ≥44px |
| T4 | `.orch-run` 左边缘 | 与正文差 ≤2px |
| T5 | `.orch-run` 宽度 | ≤820px |
| T6 | `partial` 颜色 | 边框/状态/填充均为 warn |
| T7 | 成员行高 | 48±1px |
| T8 | 5 行折叠 | 第 6 行起进入折叠 |
| T9 | `.agent-card` 左边条 | 3px |
| T10 | 窄屏 | 无横向溢出 |
