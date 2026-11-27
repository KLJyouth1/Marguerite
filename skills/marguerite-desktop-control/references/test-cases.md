# 测试用例清单

覆盖连接、能力、页面、界面、按钮、功能、模式、编排、端到端与安全边界。
“可执行”列给出对应文件/套件；标 `manual` 的需要人工判断或会改变用户状态。

## 判据（先统一口径）

| 结果 | 判据 |
|---|---|
| PASS | 工具 `ok=true`，该步骤所有 `checks[].ok=true`，且回读状态符合预期 |
| FAIL | `ok=false`，或任一 check 为 false；必须保留 `reason`、`state`、失败截图 |
| SKIP | 方法/能力不存在或环境不满足；**SKIP 不等于 PASS**，不得计入通过 |
| BLOCKED | 桌面端未启动、CDP 未开、token 错；记录 `hints` 后停止，不伪造结果 |

每个用例至少保留：`id`、`category`、`status`、`duration_ms`、`reason`、`steps[].checks`、
`state`（URL/标题/告警/错误/元素数）、失败截图。

## A. 连接与安全

| ID | 目的 | 步骤 | 预期 | 可执行 |
|---|---|---|---|---|
| conn.status | 网关连通 | `md_status` | `gateway.connected=true`，`protocol=3` | `desktop-control.testcases.json#conn.status` |
| conn.app-control | AppControl 已安装 | eval `typeof window.MargueriteAppControl` | `"object"` | `#conn.app-control` |
| conn.uia | UIA 可用 | `md_status(probe_uia=true)` | `ui.uia.available=true` | `#conn.uia` |
| conn.bad-token | 错 token 不崩 | 用错 token `md_connect` | 明确 `GATEWAY_*` 错误，不泄露 token | manual |
| conn.bad-port | 错端口可诊断 | `MARGUERITE_GATEWAY_URL=http://127.0.0.1:1` | `GATEWAY_UNREACHABLE` + hints | manual |
| safety.write-gate | 写 RPC 必须确认 | `md_rpc("mode.switch")` 不带 confirm | `CONFIRM_REQUIRED` | `destructive.testcases.json#mode.write-gate` |
| safety.loopback | 非回环默认拒绝 | 指向非 127.0.0.1 地址 | 拒绝并提示 `MARGUERITE_ALLOW_REMOTE` | manual |

## B. 能力枚举

| ID | 目的 | 步骤 | 预期 | 可执行 |
|---|---|---|---|---|
| capability.methods | 方法清单 | `md_status` 或 `md_list_capabilities(include=["methods"])` | 方法数 ≥ 100（真实产品） | `#capability.methods` |
| capability.routes | 路由清单 | eval `routes()` | ≥ 20 条 | `#capability.routes` |
| capability.inventory | 元素清单 | eval `inventory().length` | ≥ 5，含 `selector` | `#capability.inventory` |
| capability.tools | 工具目录 | RPC `tools.catalog` | `ok=true` | `#capability.tools` |
| capability.skills | 技能清单 | RPC `skills.list` | `ok=true` | `#capability.skills` |
| capability.plugins | MCP/插件 | RPC `plugins.mcp.list` | `ok=true`，含已装服务 | `#capability.plugins` |
| capability.features | 功能聚合 | `md_list_capabilities(include=["features"])` | `tools/skills/agents/experts/plugins/market` 均有结果 | `builtin:capabilities` |
| capability.error-isolation | 单项失败不拖垮全部 | 断开某服务后枚举 | 失败项进 `errors[]`，其余仍返回 | manual |

## C. 页面

| ID | 目的 | 步骤 | 预期 | 可执行 |
|---|---|---|---|---|
| page.chat | 聊天页 | 导航 `/chat`，快照 | URL 含 `/chat`，`.chat-textarea` 存在 | `#page.chat` |
| page.task | 任务工作区 | 导航 `/task` | 渲染成功，元素 ≥1 | `#page.task` |
| page.sessions | 任务记录 | 导航 `/sessions` | 渲染成功 | manual |
| page.app-control | 应用自控 | 导航 `/app-control` | `ac-refresh`、`ac-elements` 存在 | `#page.app-control` |
| page.control-center | 智能中枢 | 导航 `/control-center` | `.cc-pills` 存在 | `#page.control-center` |
| page.plugins | 插件管理 | 导航 `/plugins` | 渲染成功 | `#page.plugins` |
| page.engine | 引擎健康 | 导航 `/engine` | 渲染成功 | `#page.engine` |
| page.tactics | 战术推演 | 导航 `/tactics` | 渲染成功 | `#page.tactics` |
| page.team-board | 团队看板 | 导航 `/team-board` | 渲染成功，成员区存在 | manual |
| page.unknown | 未知路由 | 导航 `/__mdc_missing__` | 不白屏；有 404/回退提示 | manual |
| page.refresh | 刷新保持路由 | 在当前页按 F5/重新导航 | 路由不丢失（`keepAlive` 页） | manual |

## D. 界面 / UI 状态

| ID | 目的 | 步骤 | 预期 | 可执行 |
|---|---|---|---|---|
| ui.ready | 加载完成 | eval `document.readyState` | `"complete"` | `#ui.ready` |
| ui.snapshot | 快照结构 | `md_snapshot` | 含 URL/title/elements/alerts/errors | `#ui.snapshot` |
| ui.no-page-errors | 无未捕获错误 | eval `(window.__mdcErrors||[]).length` | `0` | `#ui.no-page-errors` |
| ui.alerts | 无错误告警 | `md_snapshot` | `alerts=[]`（业务允许的提示除外） | 纳入各页断言 |
| ui.filter.fill | 筛选框输入 | fill `ac-filter` | 回读值一致 | `#ui.filter.fill` |
| ui.filter.clear | 筛选框清空 | fill `""` | 回读为空 | `#ui.filter.clear` |
| ui.sidebar | 侧栏导航 | 快照找导航链接 | 至少 5 个站内链接 | manual |
| ui.responsive | 窄窗布局 | 窗口缩到 900px 后快照 | 无横向溢出/关键按钮仍可见 | manual |
| ui.console | 控制台错误 | `md_eval` 读错误缓冲 | 无新增 error | manual |

## E. 按钮与控件

| ID | 目的 | 步骤 | 预期 | 可执行 |
|---|---|---|---|---|
| button.refresh | 刷新清单 | 点 `ac-refresh` | `ok=true`，无 alert，元素仍 ≥1 | `#button.refresh` |
| button.select-row | 行内“详情” | 点第一行详情 | `ac-click` 出现，详情面板渲染 | `#button.select-row` |
| button.read | “读取”按钮 | 选中后点 `ac-read` | `ok=true`，日志有记录 | `#button.read` |
| button.ac-fill | 填充输入 | fill `ac-fill-value` | 回读 `mdc-test` | `#button.ac-fill` |
| button.chat-send-empty | 空输入禁用 | 读 `.chat-send-btn.disabled` | `true` | `#button.chat-send-empty` |
| button.orch-mode-panel | 模式面板开合 | 点 `chat-orchestration-btn-mode` 两次 | 开→`.orch-mode` 出现；关→消失 | `#button.orch-mode-panel` |
| button.orch-team-panel | 团队面板开合 | 点 `chat-orchestration-btn-team` 两次 | 开→`.orch-popover`；关→消失 | `#button.orch-team-panel` |
| button.disabled-click | 禁用控件不执行 | 点禁用的发送按钮 | `DISABLED`，无副作用 | manual |
| button.keyboard | 键盘提交 | 输入后按 Enter | 触发发送/或明确被拦截原因 | manual |
| button.copy | 复制清单 | 点 `ac-copy` | 剪贴板成功或明确权限错误 | manual |

## F. 功能（真实 RPC）

| ID | 目的 | 步骤 | 预期 | 可执行 |
|---|---|---|---|---|
| feature.tools | 工具目录 | `tools.catalog` | `ok=true`，返回工具数组 | `#feature.tools` |
| feature.skills | 技能 | `skills.list` | `ok=true` | `#feature.skills` |
| feature.agents | 智能体 | `agents.list` | `ok=true` | `#feature.agents` |
| feature.experts | 专家 | `experts.list` | `ok=true` | `#feature.experts` |
| feature.market | 市场 | `market.list` | `ok=true` | `#feature.market` |
| feature.usage | 用量 | `usage.status` | `ok=true` | `#feature.usage` |
| feature.sessions | 会话 | `sessions.list` | `ok=true` | manual |
| feature.logs | 日志 | `logs.tail` | `ok=true`，有行数上限 | manual |
| feature.plugins-mcp | MCP 列表 | `plugins.mcp.list` | 已装服务可见 | `builtin:capabilities` |
| feature.health | 健康检查 | `health` | `ok=true` | `builtin:smoke` |

## G. 模式

| ID | 目的 | 步骤 | 预期 | 可执行 |
|---|---|---|---|---|
| mode.get | 读取模式 | `mode.get` | `ok=true`，有当前模式 | `#mode.get` |
| mode.spec | 模式规格 | `mode.spec` | `ok=true`，含工具/风险字段 | `#mode.spec` |
| mode.control-center-ui | 模式卡片 | 导航 `/control-center` | `.cc-pills` 存在 | `#mode.control-center-ui` |
| mode.chat-selector | 聊天页入口 | `/chat` 快照 | 模式按钮存在 | `#mode.chat-selector` |
| mode.capability-panel | 能力面板 | 点模式按钮 | 面板出现，能力项可读 | `#button.orch-mode-panel` |
| mode.switch-confirm | 确认后切换 | `mode.switch` + `confirm=true` | `ok=true`，回读一致 | `destructive.testcases.json#mode.switch-agent` |
| mode.switch-gate | 未确认拒绝 | 不带 confirm | `CONFIRM_REQUIRED` | `destructive.testcases.json#mode.write-gate` |
| mode.restore | 切回原模式 | 记录原值→切换→切回 | 最终 `mode.get` 等于原值 | manual |
| mode.invalid | 非法模式 | `mode.switch("__bad__")` | 明确参数错误，不崩溃 | manual |

## H. 编排

| ID | 目的 | 步骤 | 预期 | 可执行 |
|---|---|---|---|---|
| orchestration.plans | 计划能力 | `plans.capabilities` | `ok=true` | `#orchestration.plans` |
| orchestration.lines | 产线目录 | `line.catalog` | `ok=true` | `#orchestration.lines` |
| orchestration.tactics | 战术目录 | `tactics.catalog` | `ok=true` | `#orchestration.tactics` |
| orchestration.compositions | 团队编制 | `team.compositions.list` | `ok=true` | `#orchestration.compositions` |
| orchestration.chat-buttons | 聊天页入口 | `/chat` 快照 | agents/team/swarm 三按钮存在 | `#orchestration.chat-buttons` |
| orchestration.team-panel | 团队面板 | 点团队按钮 | 面板出现，团队列表可读 | `#button.orch-team-panel` |
| orchestration.line-run | 启动产线 | `line.plan` → `orchestrate.run`（confirm） | 返回运行 id；状态可回读 | manual |
| orchestration.plan-run | 启动计划 | `plans.run`（confirm） | 有 runId，进度可查 | manual |
| orchestration.tactics-sim | 战术推演 | `tactics.simulate` | 有确定性结果/种子 | manual |
| orchestration.failure | 缺参/非法编排 | 传空参运行 | 明确参数错误，不悬挂 | manual |

## I. 端到端

| ID | 目的 | 步骤 | 预期 | 可执行 |
|---|---|---|---|---|
| e2e.app-control-loop | 自控页闭环 | 导航→刷新→读元素 | 元素数>0，无 alert | `#e2e.app-control-loop` |
| e2e.route-scan | 三路由巡检 | `scan(["/chat","/app-control","/control-center"])` | 3 条结果，均有 ok 字段 | `#e2e.route-scan` |
| e2e.all-routes | 全路由巡检 | `md_run_tests(suite="builtin:routes")` | 失败路由数为 0 | `builtin:routes` |
| e2e.smoke | 冒烟 | `builtin:smoke` | 全部 pass | `builtin:smoke` |
| e2e.chat-mode-panel | 聊天→模式面板→回读 | 导航→点模式→快照 | 面板开合正常 | `#button.orch-mode-panel` |
| e2e.restart | 重启后复用连接 | 重启桌面端→`md_status(force=true)` | 自动重连，旧连接不悬挂 | manual |
| e2e.report | 报告落盘 | `md_run_tests(out=...)` | `report_path` 存在且含失败现场 | `builtin:smoke` |

## 运行建议

```text
1. md_status
2. md_run_tests {"suite":"desktop-control.testcases.json"}   # 非破坏性
3. md_run_tests {"suite":"builtin:routes"}                    # 全路由
4. md_run_tests {"suite":"destructive.testcases.json"}        # 仅在允许改模式时
```

失败先看 `cases[].steps[].checks`，再看 `cases[].state` 与截图；不要用“重跑一次”掩盖失败。
