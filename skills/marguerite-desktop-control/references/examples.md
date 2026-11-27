# 连接与操作示例

以下所有调用都是 MCP `tools/call` 的 `arguments`；实际传输是 stdio 上的
行分隔 JSON-RPC 2.0。

## 0. 启动桌面端（带页面调试端口）

```powershell
$env:MARGUERITE_CDP_PORT = "9333"
& "C:\Program Files\Marguerite\marguerite-gui.exe"
```

已有桌面端在跑时，先退出再带环境变量重启；否则 CDP 不会开。
`MARGUERITE_CDP_PORT` 会由壳统一加到所有窗口；不要只给单个窗口写 `additionalBrowserArgs`。
也可以让插件代启：

```json
{"name": "md_launch", "arguments": {"confirm": true, "cdp_port": 9333}}
```

## 1. MCP 客户端配置

```json
{
  "mcpServers": {
    "marguerite-desktop-control": {
      "command": "python",
      "args": ["D:/Downloads/Marguerite/plugins/examples/marguerite-desktop-control/server.py"]
    }
  }
}
```

仓库内由清单启动时不需要这段；见插件 `README.md`。

## 2. 原始 stdio 握手

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"demo","version":"1.0"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"md_status","arguments":{}}}
```

## 3. 连接诊断

```json
{"name": "md_status", "arguments": {"probe_uia": true}}
```

关注：

```json
{
  "ok": true,
  "gateway": {"connected": true, "methods": 312},
  "ui": {"layer": "app-control", "cdp": {"connected": true, "app_control": true}}
}
```

`ui.layer` 不是 `app-control` 时不要做页面断言。

## 4. 枚举能力

```json
{"name": "md_list_capabilities", "arguments": {"max_elements": 200}}
```

只关心页面和按钮：

```json
{"name": "md_list_capabilities", "arguments": {"include": ["pages", "elements"], "max_elements": 80}}
```

返回里 `pages` 是路由，`elements[].testid/selector` 是后续点击的合法目标。

## 5. 当前界面快照

```json
{"name": "md_snapshot", "arguments": {"max_elements": 80}}
```

读 `state.url`、`state.path`、`state.alerts`、`state.errors`、`state.elements`。
`alerts` 非空通常意味着页面有错误提示，不要忽略。

## 6. 导航

```json
{"name": "md_act", "arguments": {"action": "navigate", "path": "/app-control"}}
```

等页面稳定：

```json
{"name": "md_wait_for", "arguments": {"selector": "[data-testid='ac-refresh']", "timeout_ms": 8000}}
```

## 7. 点击按钮

```json
{
  "name": "md_act",
  "arguments": {
    "action": "click",
    "target": {"testid": "ac-refresh"},
    "wait_ms": 800,
    "verify": {"noAlerts": true, "minElements": 1}
  }
}
```

返回 `ok=true` 且 `verification.ok=true` 才算按钮真的工作。
若 `changed=false`，说明点了但界面没变化，需要判断是否是幂等刷新（看 `result` 与 `state`）。

## 8. 输入并提交

```json
{"name": "md_act", "arguments": {"action": "fill", "target": {"selector": "[data-testid='composer-input']"}, "value": "你好，做一次自检"}}
```

```json
{"name": "md_act", "arguments": {"action": "press", "target": {"selector": "[data-testid='composer-input']"}, "key": "Enter", "wait_ms": 1200}}
```

优先用页面真实 testid；上面的 `composer-input` 只是占位，先用 `md_snapshot` 确认真实值。

## 9. 切换开关 / 选择

```json
{"name": "md_act", "arguments": {"action": "toggle", "target": {"text": "自动保存", "role": "switch"}, "verify": {"changed": true}}}
```

```json
{"name": "md_act", "arguments": {"action": "select", "target": {"testid": "mode-select"}, "value": "agent"}}
```

Toggle 只对 `checkbox/switch/radio` 生效；普通按钮请用 `click`。

## 10. 拖拽

```json
{
  "name": "md_act",
  "arguments": {
    "action": "drag",
    "target": {"testid": "kanban-card-1"},
    "to_target": {"testid": "kanban-column-done"},
    "wait_ms": 600,
    "verify": {"noAlerts": true}
  }
}
```

页面层用 CDP 原生鼠标事件（按下 → 分步移动 → 抬起）；UIA 层用鼠标按下-移动-抬起。
拖拽后必须读目标区域，确认元素真的移动了，而不是只看 `ok`。

## 11. 读取元素值与状态

```json
{"name": "md_act", "arguments": {"action": "read", "target": {"testid": "current-mode"}}}
```

返回：

```json
{"ok": true, "value": "standard", "element": {"name": "当前模式", "role": "text"}}
```

## 12. 网关只读 RPC

```json
{"name": "md_rpc", "arguments": {"method": "mode.get"}}
```

```json
{"name": "md_rpc", "arguments": {"method": "tools.catalog"}}
```

```json
{"name": "md_rpc", "arguments": {"method": "plans.capabilities"}}
```

## 13. 写 RPC（必须确认）

```json
{"name": "md_rpc", "arguments": {"method": "mode.switch", "params": {"kind": "agent"}, "confirm": true}}
```

`kind` 取值：`plan` / `agent` / `ensemble` / `bloom` / `omni-transcend`。
3×3 用户模式用 `userMode`（如 `standard_plan`、`standard_doit`），由后端派生运行时档位。

未带 `confirm` 会返回：

```json
{"ok": false, "code": "CONFIRM_REQUIRED", "error": "`mode.switch` 可能改变应用状态；确认副作用后以 confirm=true 重试。", "method": "mode.switch", "read_only": false}
```

切换后读回：

```json
{"name": "md_rpc", "arguments": {"method": "mode.get"}}
```

## 14. 编排

```json
{"name": "md_rpc", "arguments": {"method": "line.catalog"}}
{"name": "md_rpc", "arguments": {"method": "tactics.catalog"}}
{"name": "md_rpc", "arguments": {"method": "team.compositions.list"}}
{"name": "md_rpc", "arguments": {"method": "plans.capabilities"}}
```

启动一个计划（示例；参数以 `plans.capabilities` 返回的 schema 为准）：

```json
{"name": "md_rpc", "arguments": {"method": "plans.run", "params": {"planId": "…"}, "confirm": true}}
```

## 15. 跑内置测试

```json
{"name": "md_run_tests", "arguments": {"suite": "builtin:smoke"}}
```

```json
{"name": "md_run_tests", "arguments": {"suite": "builtin:routes"}}
```

```json
{"name": "md_run_tests", "arguments": {"suite": "builtin:all", "max_cases": 80, "out": "D:/tmp/marguerite-report.json"}}
```

`summary_text` 一行看结果；失败用例看 `cases[].reason`、`steps[].checks`、
`cases[].state`、`cases[].screenshot`。

## 16. 跑自定义用例

```json
{"name": "md_run_tests", "arguments": {"suite": "D:/Downloads/Marguerite/plugins/examples/marguerite-desktop-control/testcases/desktop-control.testcases.json"}}
```

只跑模式和编排：

```json
{"name": "md_run_tests", "arguments": {"suite": "…/desktop-control.testcases.json", "categories": ["mode", "orchestration"]}}
```

## 17. UIA 兜底

CDP 没开时：

```json
{"name": "md_status", "arguments": {"probe_uia": true}}
```

返回 `windows` 后选窗口，再枚举控件：

```json
{"name": "md_list_capabilities", "arguments": {"include": ["elements"], "max_elements": 100}}
```

UIA 点击：

```json
{"name": "md_act", "arguments": {"action": "click", "target": {"name": "刷新清单", "role": "button"}}}
```

UIA 输入：

```json
{"name": "md_act", "arguments": {"action": "fill", "target": {"automation_id": "composer-input"}, "value": "hello"}}
```

UIA 拖拽：

```json
{"name": "md_act", "arguments": {"action": "drag", "target": {"path": "0.2.1"}, "to_target": {"path": "0.2.5"}}}
```

UIA 没有 testid；先用 `md_snapshot` 拿 `path`，不要猜。

## 18. 截图

```json
{"name": "md_screenshot", "arguments": {"target": "page", "path": "D:/tmp/marguerite.png"}}
```

窗口截图（UIA）：

```json
{"name": "md_screenshot", "arguments": {"target": "window", "window_title": "Marguerite"}}
```

## 19. 智能体对话式用法

> 连上 Marguerite，先看当前状态；然后枚举应用自控页的按钮，点一次“刷新清单”，
> 读回元素数量和告警。最后跑 `builtin:smoke`，把失败项和截图给我。

对应动作序列：

```text
md_status
md_list_capabilities {include:["pages","elements"]}
md_act {action:"navigate", path:"/app-control"}
md_wait_for {selector:"[data-testid='ac-refresh']"}
md_snapshot
md_act {action:"click", target:{testid:"ac-refresh"}, verify:{noAlerts:true}}
md_run_tests {suite:"builtin:smoke"}
```

## 20. 常见失败与处理

| 返回 | 处理 |
|---|---|
| `GATEWAY_UNREACHABLE` | 桌面端没启动或端口不同；启动后重试，或设 `MARGUERITE_GATEWAY_URL` |
| `CDP_UNAVAILABLE` | 带 `MARGUERITE_CDP_PORT=9333` 重启，或用 `md_launch` |
| `APP_CONTROL_UNAVAILABLE` | 确认页面是 `/control/`，并等 `readyState=complete` |
| `ELEMENT_NOT_FOUND` | 先 `md_snapshot`；不要用坐标猜 |
| `DISABLED` | 控件被禁用；这是预期失败，不要强点 |
| `WAIT_TIMEOUT` | 看 `observed`；检查路由、接口、渲染 |
| `CONFIRM_REQUIRED` | 确认副作用后带 `confirm:true` |
