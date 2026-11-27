# 工具与参数（md_* 全量）

本页是 [`SKILL.md`](../SKILL.md) 的展开版：逐个工具给出参数、返回与边界。
所有工具都返回 JSON；MCP 层同时把它放进 `content[0].text` 与 `structuredContent`。

## 公共概念

### `target`：元素定位

```json
{"testid": "ac-refresh"}
{"selector": "button[aria-label='发送']", "index": 0}
{"text": "保存", "role": "button", "exact": true}
{"name": "刷新", "role": "button"}
{"path": "0.2.1"}                         // 仅 UIA：快照里的 path
{"automation_id": "ac-refresh"}            // 仅 UIA
```

字符串简写：`testid:foo`、`#id`、`.class`、CSS 选择器、裸 `data-testid`。

### `layer`：实际使用的层

| 值 | 含义 |
|---|---|
| `app-control` | CDP + `window.MargueriteAppControl`，语义化、可断言 |
| `dom` | CDP 已连，但页面没有 AppControl；退回原始 DOM |
| `uia` | Windows UI Automation；无 DOM 语义 |
| `none` | 都不可用 |

### 常见错误码

`GATEWAY_UNREACHABLE`、`GATEWAY_TIMEOUT`、`CDP_UNAVAILABLE`、`CDP_NO_PAGE`、
`APP_CONTROL_UNAVAILABLE`、`ELEMENT_NOT_FOUND`、`DISABLED`、`NOT_EDITABLE`、
`CONFIRM_REQUIRED`、`WAIT_TIMEOUT`、`EVAL_ERROR`、`WINDOW_NOT_FOUND`、`UIA_UNAVAILABLE`。

---

## `md_status`

诊断连接，不改状态。

| 参数 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `force` | boolean | false | 强制重连 |
| `probe_uia` | boolean | false | 额外枚举 Windows 顶层窗口（较慢） |

返回：

```json
{
  "ok": true,
  "gateway": {"connected": true, "protocol": 3, "methods": 312, "token_source": "C:/Users/…/gateway-token", "error": null},
  "ui": {
    "cdp": {"connected": true, "base_url": "http://127.0.0.1:9333", "app_control": true, "target": {"title": "Marguerite", "url": "http://localhost:18790/control/"}},
    "uia": {"available": true},
    "layer": "app-control"
  },
  "hints": []
}
```

`ok` 只表示网关可用；页面层是否可用看 `ui.layer`。

---

## `md_connect`

显式建立/重建连接。

| 参数 | 类型 | 说明 |
|---|---|---|
| `url` | string | 网关地址，默认 `http://127.0.0.1:18790` |
| `token` | string | 覆盖自动读取的 token |
| `cdp_url` | string | CDP 基址，如 `http://127.0.0.1:9333` |
| `cdp_port` | integer | CDP 端口；默认探测 9333/9222/9229/8315 |
| `probe_uia` | boolean | 连接后枚举窗口 |

返回同 `md_status`。

---

## `md_list_capabilities`

枚举“现在有什么可以操作/调用”。

| 参数 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `include` | string[] | 全部 | `methods`/`pages`/`elements`/`features`/`modes`/`orchestration` |
| `max_elements` | integer | 120 | 元素上限 |

返回结构：

```json
{
  "ok": true,
  "method_count": 312,
  "methods": ["health", "status", "mode.get", "…"],
  "method_groups": {"sessions": 48, "market": 14, "…": 0},
  "pages": ["/chat", "/task", "/app-control", "…"],
  "nav": [{"name": "聊天", "path": "/chat", "href": "/chat"}],
  "elements": [{"testid": "ac-refresh", "role": "button", "name": "刷新", "selector": "[data-testid=\"ac-refresh\"]"}],
  "features": {
    "tools": {"ok": true, "payload": {"tools": ["…"]}},
    "skills": {"ok": true, "payload": {"skills": ["…"]}},
    "agents": {"ok": true},
    "experts": {"ok": true},
    "plugins": {"ok": true},
    "market": {"ok": true}
  },
  "modes": {"ok": true, "payload": {"mode": "standard", "userModes": ["…"]}},
  "orchestration": {
    "plans": {"ok": true}, "lines": {"ok": true},
    "tactics": {"ok": true}, "compositions": {"ok": true}
  },
  "errors": []
}
```

某项探测失败不会让整个工具失败；失败原因进 `errors[]`。

---

## `md_snapshot`

读取当前界面状态。

| 参数 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `max_elements` | integer | 400 | 元素上限 |

返回：

```json
{
  "ok": true,
  "state": {
    "source": "app-control",
    "url": "http://localhost:18790/control/app-control",
    "path": "/app-control",
    "title": "Marguerite",
    "heading": "应用自控",
    "alerts": [],
    "errors": [],
    "elementCount": 57,
    "elements": [
      {
        "testid": "ac-refresh", "role": "button", "name": "刷新清单",
        "selector": "[data-testid=\"ac-refresh\"]",
        "disabled": false, "value": null, "checked": null,
        "rect": {"x": 1200, "y": 40, "width": 96, "height": 32}
      }
    ]
  },
  "text": "页面正文（截断 4000 字）",
  "routes": ["/chat", "/task", "…"]
}
```

`source` 可能是 `app-control`、`dom`、`uia`。UIA 模式下元素字段是
`path/name/automationId/controlType/patterns/rect`，没有 `selector`。

---

## `md_act`

对界面元素执行动作，并回读前后状态。

| 参数 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `action` | string | 必填 | `click`/`input`/`fill`/`toggle`/`select`/`press`/`hover`/`drag`/`scroll`/`navigate`/`read` |
| `target` | object/string | — | 目标元素；`navigate` 不需要 |
| `value` | any | — | 输入值、选择值、按键名、导航路径 |
| `to_target` | object/string | — | `drag` 的目标元素 |
| `path` | string | — | `navigate` 的目标路径 |
| `key` | string | `Enter` | `press` 的按键名 |
| `modifiers` | string[] | `[]` | `ctrl`/`shift`/`alt`/`meta` |
| `wait_ms` | integer | 350 | 操作后等待 |
| `verify` | object | — | 断言（见下） |
| `max_elements` | integer | 160 | 回读元素上限 |

返回：

```json
{
  "ok": true,
  "action": "click",
  "layer": "app-control",
  "result": {"ok": true, "selector": "[data-testid=\"ac-refresh\"]", "name": "刷新清单"},
  "changed": true,
  "diff": {"urlChanged": false, "elementCount": [57, 58], "alertsAdded": []},
  "verification": {"ok": true, "checks": [{"name": "selectorExists", "ok": true}]},
  "state": {"url": "…", "elementCount": 58, "elements": ["…前 25 个"]},
  "duration_ms": 412
}
```

### `verify` 断言

| 键 | 值 | 说明 |
|---|---|---|
| `ok` | bool | 动作结果是否成功 |
| `urlContains` / `urlNotContains` / `pathContains` | string | URL/路径包含 |
| `titleContains` | string | 标题包含（忽略大小写） |
| `textContains` / `textNotContains` | string | 页面正文/标题包含 |
| `noAlerts` | bool | 没有 `role=alert` |
| `selectorExists` / `selectorAbsent` | string | CSS 选择器存在/不存在 |
| `minElements` | integer | 可交互元素至少 N 个 |
| `minCount` | `{path,n}` | 结果 JSON 路径的数组/数字至少 N |
| `valueEquals` | any | 动作结果的值 |
| `jsonPath` | `{path,equals}` | 结果 JSON 路径等于 |
| `errorCode` | string | 期望错误码 |
| `changed` | bool | 前后状态是否变化 |
| `maxMs` | integer | 步骤耗时上限 |

### UIA 层的 `read` / `fill`

- `fill` 优先 `ValuePattern.SetValue`；控件不暴露 ValuePattern 时，先聚焦窗口/控件再 `SendKeys`，并返回 `method: "SendKeys"`。
- `read` 只有在控件暴露 ValuePattern 时才返回 `value`；否则 `value: null`，同时返回 `control_type` 与 `patterns`，不要把它当成“值等于空”。
- `toggle` 无 TogglePattern 时退回鼠标点击，返回 `method: "mouse"`；这表示“点了”，不表示一定能读到目标状态，仍需快照确认。

---

## `md_eval`

在控制台页面执行 JS（仅 CDP）。用于复合校验或直接调
`window.MargueriteAppControl`。

| 参数 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `expression` | string | 必填 | JS 表达式 |
| `await_promise` | boolean | true | 等待 Promise |
| `timeout_ms` | integer | 15000 | 上限 180000 |

返回：`{"ok": true, "value": …, "type": "…"}`；异常返回 `EVAL_ERROR`。

示例：

```json
{"expression": "window.MargueriteAppControl.routes()"}
{"expression": "JSON.stringify(window.MargueriteAppControl.inventory().slice(0,5))"}
```

---

## `md_rpc`

直接调用网关 RPC。

| 参数 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `method` | string | 必填 | RPC 方法名 |
| `params` | object | `{}` | 参数 |
| `confirm` | boolean | false | 非只读方法必须为 true |
| `timeout_ms` | integer | 15000 | 上限 120000 |

返回：`{"ok": true, "method": "…", "payload": …, "read_only": true}`。

只读白名单包含 `health/status/mode.get/tools.catalog/skills.list/plans.capabilities/line.catalog/tactics.catalog/team.compositions.list/sessions.list/usage.*/memory.*/market.list/…`。
`mode.switch`、`orchestrate.run`、`plans.run`、`chat.send` 等必须 `confirm=true`。

示例：

```json
{"method": "mode.get"}
{"method": "mode.switch", "params": {"kind": "agent"}, "confirm": true}
{"method": "line.catalog"}
```

`kind` 取 `plan`/`agent`/`ensemble`/`bloom`/`omni-transcend`；3×3 用户模式用 `userMode`。

---

## `md_wait_for`

等待条件成立。

| 参数 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `target` / `selector` | object/string | — | 等元素出现 |
| `text` | string | — | 等页面文本包含 |
| `url_contains` | string | — | 等 URL 包含 |
| `value_equals` | any | — | 等目标元素值等于 |
| `timeout_ms` | integer | 5000 | 上限 120000 |
| `interval_ms` | integer | 120 | 轮询间隔 |

返回：`{"ok": true, "elapsed_ms": 320, "observed": {...}}`；超时返回
`WAIT_TIMEOUT` 与最后 `observed`。

---

## `md_screenshot`

| 参数 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `target` | string | `page` | `page`（CDP）/`window`/`screen`（UIA） |
| `path` | string | 临时报告目录 | PNG 路径 |
| `full_page` | boolean | false | 页面整页截图 |
| `window_title` | string | `Marguerite` | UIA 窗口过滤 |

返回：`{"ok": true, "path": "…png", "bytes": 12345, "target": "page"}`。

---

## `md_run_tests`

| 参数 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `suite` | string | `builtin:smoke` | 内置套件名或用例文件路径 |
| `file` | string | — | 用例 JSON 文件；显式传入时优先于 `suite` |
| `paths` | string[] | 自动 | `builtin:routes` 的路由子集 |
| `categories` | string[] | 全部 | 只跑指定类别 |
| `max_cases` | integer | 60 | 上限 200 |
| `out` | string | 临时报告目录 | 报告 JSON 路径 |
| `screenshot_on_failure` | boolean | true | 失败截图 |

返回：

```json
{
  "ok": false,
  "complete": false,
  "suite": "builtin:smoke",
  "duration_ms": 4210,
  "summary": {
    "total": 6, "passed": 5, "failed": 1, "skipped": 0,
    "by_category": {"capability": {"total": 2, "passed": 2, "failed": 0}},
    "ok": false, "complete": false
  },
  "cases": [
    {
      "id": "page.chat",
      "category": "page",
      "title": "聊天页可导航并渲染",
      "status": "fail",
      "duration_ms": 700,
      "reason": "urlContains 不满足",
      "steps": [
        {"index": 1, "action": "navigate", "ok": false, "checks": [{"name": "urlContains", "ok": false, "expected": "/chat", "actual": "…/app-control"}]}
      ],
      "state": {"path": "/app-control", "elementCount": 12},
      "screenshot": "C:/…/fail-page.chat-….png"
    }
  ],
  "summary_text": "suite=… total=6 passed=5 failed=1 …",
  "report_path": "C:/…/report-….json"
}
```

`ok` 只看失败/错误；`complete` 还要求 skipped=0。**`complete=false` 不得声称全部通过。**

### 内置套件

| 套件 | 内容 |
|---|---|
| `builtin:smoke` | 网关健康、方法清单、AppControl、聊天页、应用自控页、模式读取 |
| `builtin:routes` | 逐路由巡检（alert/未捕获错误/无可交互元素判失败） |
| `builtin:capabilities` | 方法数、路由数、元素枚举、工具目录、技能清单 |
| `builtin:orchestration` | 计划/产线/战术/编制/模式 |
| `builtin:all` | 以上合并 |

### 用例文件格式

```json
{
  "suite": "desktop-regression",
  "cases": [
    {
      "id": "mode.read",
      "category": "mode",
      "title": "读取当前模式",
      "steps": [
        {"action": "rpc", "method": "mode.get", "expect": {"ok": true}}
      ]
    }
  ]
}
```

步骤 `action` 支持：`status`、`rpc`、`eval`、`navigate`、`snapshot`、`click`/`input`/`fill`/`toggle`/`select`/`press`/`hover`/`drag`/`scroll`/`read`、`wait`、`screenshot`、`scan`、`assert`。

写步骤必须显式 `"confirm": true`；方法缺失时可用 `"skip_if_unavailable": true` 标为跳过（**跳过不算通过**）。

---

## `md_launch`

| 参数 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `confirm` | boolean | 必填 | 确认拉起新进程 |
| `exe` | string | 自动查找 | `marguerite-gui.exe` 路径 |
| `port` | integer | 18790 | 网关端口 |
| `cdp_port` | integer | 9333 | CDP 端口 |
| `wait_ms` | integer | 90000 | 等网关就绪 |

返回 `pid/exe/cdp_port/health/status`；找不到 exe 返回 `EXE_NOT_FOUND` 与搜索路径。
启动时会设置 `MARGUERITE_CDP_PORT`；当前壳只在该变量存在时才给所有窗口加调试参数。
