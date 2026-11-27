---
name: marguerite-desktop-control
description: 直连 Marguerite 桌面端做界面自动化与验收：先复用网关 WS RPC 与页面自带的 window.MargueriteAppControl（CDP），再降级到 Windows UI Automation；枚举页面/按钮/能力/模式/编排，执行点击/输入/切换/拖拽，回读状态并逐项输出通过/失败/原因。用于桌面端 UI 测试、功能回归、路由巡检、按钮与编排验证；不用于外部网页抓取或纯后端压测。
version: 1.0.0
author: marguerite
intent:
  - 桌面端测试
  - UI 自动化
  - 点击按钮
  - 页面巡检
  - 功能回归
  - 编排验证
  - 模式切换测试
  - 应用自控
allowed-tools: [md_status, md_connect, md_list_capabilities, md_snapshot, md_act, md_eval, md_rpc, md_wait_for, md_screenshot, md_run_tests, md_launch]
---

# Marguerite 桌面端操控与测试

这一页只做三件事：**连上桌面端、按语义操作、拿证据验收**。具体参数与示例在
`references/`，不在这里堆。

## 何时用

- 要验证桌面端某个页面/按钮/开关/输入框是否真的工作。
- 要按页面、功能、能力、模式、编排逐项跑回归，得到通过/失败清单。
- 要枚举“现在有哪些页面、按钮、能力、模式、编排可以调用”。
- 要在真实界面上复现问题，并保留操作前后的界面状态。

不用于：外部网页抓取（用 `browser-ops`）、纯后端压测、绕过权限或读取不该读的界面内容。

## 连接顺序（必须按这个顺序复用，不要一上来就点像素）

1. **网关 WS RPC**：`ws://127.0.0.1:18790/ws`，token 从实例指针或 `gateway-token` 自动读取。
   用于 `health`、`mode.get`、`tools.catalog`、`plans.capabilities`、`line.catalog`、
   `tactics.catalog`、`team.compositions.list` 等真实功能。
2. **CDP + `window.MargueriteAppControl`**：这是本仓库 `/app-control` 页已经安装的语义化接口：
   `inventory / click / fill / read / press / waitFor / navigate / routes / scan`。
   元素寻址优先 `data-testid`，其次 `#id`、`aria-label`、结构路径。
3. **Windows UI Automation**：CDP 未开启时的兜底。WebView2 会把 DOM 暴露为
   `Document` / `Button` / `Hyperlink` / `Edit` 等 UIA 控件；用 **name + control_type** 定位，
   例如 `{"name":"市场","control_type":"Hyperlink"}`。快照 `path` 是遍历序号，页面一变就失效，
   只适合一次性调试。没有语义选择器，不要假装有。

先调用 `md_status`。只有 `ui.layer = "app-control"` 才做页面级断言；
`ui.layer = "dom"` 说明 CDP 通了但页面没装 AppControl；`ui.layer = "uia"` 说明只能做系统级控件操作。
当前壳提供 `MARGUERITE_CDP_PORT=9333` 开关：设置后会给所有窗口统一加调试参数，
`md_launch` 也会自动设置；不设置时自动落到 UIA。

## 工具与参数（速查）

| 工具 | 关键参数 | 作用 |
|---|---|---|
| `md_status` | `force?`, `probe_uia?` | 诊断三层连接；不改状态 |
| `md_connect` | `url?`, `token?`, `cdp_url?`, `cdp_port?` | 显式重连并返回各层状态 |
| `md_list_capabilities` | `include?`, `max_elements?` | 枚举方法/页面/元素/功能/模式/编排 |
| `md_snapshot` | `max_elements?` | 读 URL、标题、告警、控制台错误、可交互元素 |
| `md_act` | `action`, `target?`, `value?`, `to_target?`, `path?`, `key?`, `modifiers?`, `wait_ms?`, `verify?` | 点击/输入/切换/选择/按键/悬停/拖拽/滚动/导航/读取 |
| `md_eval` | `expression`, `await_promise?`, `timeout_ms?` | 在页面执行 JS（仅 CDP） |
| `md_rpc` | `method`, `params?`, `confirm?`, `timeout_ms?` | 直接调网关 RPC；写方法必须 `confirm=true` |
| `md_wait_for` | `target?`, `text?`, `url_contains?`, `value_equals?`, `timeout_ms?` | 等条件成立，超时给最后观察值 |
| `md_screenshot` | `target?`(`page`/`window`/`screen`), `path?` | 截图留证 |
| `md_run_tests` | `suite?`, `file?`, `paths?`, `categories?`, `max_cases?`, `out?` | 逐项执行测试，输出通过/失败/原因/现场 |
| `md_launch` | `confirm`, `exe?`, `port?`, `cdp_port?` | 以调试端口启动桌面端 |

`target` 支持两种写法：

```json
{"testid": "ac-refresh"}
{"selector": "button[aria-label='发送']", "index": 0}
"testid:ac-refresh"
"#composer-input"
```

详细字段、返回结构与断言见 [`references/tools.md`](references/tools.md)。

## 标准工作流

1. **连**：`md_status`；失败按 `hints` 修，不要猜。
2. **看**：`md_list_capabilities` 拿页面/元素/能力/模式/编排；或 `md_snapshot` 看当前页。
3. **做**：`md_act` 单步操作；一次只做一个动作，带 `verify`。
4. **验**：操作后看 `changed`、`diff`、`verification`、`state`；不要凭“命令返回 200”断言生效。
5. **跑**：需要成批验收时用 `md_run_tests`（内置套件或 JSON 用例文件）。
6. **留证**：失败保留 `reason`、`state`、`screenshot`、`report_path`，再改代码或重试。

## 操作纪律（违反会产出假结果）

1. **快照优于猜测**：点击前必须有真实 `testid`/`selector`；`ELEMENT_NOT_FOUND` 时先 `md_snapshot`，不要用坐标盲点。
2. **一次一个动作**：点击后等 `wait_ms`（默认 350ms）再读状态；页面切换用 `md_wait_for` 等条件，不要死等。
3. **禁用控件不点**：`disabled=true` 或 `aria-disabled=true` 时点击应失败；不要在测试里把“点了没反应”记成通过。
4. **写操作显式确认**：`md_rpc` 的 `mode.switch`、`orchestrate.run`、`plans.run` 等必须 `confirm=true`；测试 JSON 里也要写 `"confirm": true`。
5. **不伪造通过**：`[SKIP]` 不等于通过；方法缺失、CDP 未连、页面没渲染都要如实记失败或跳过，并写原因。
6. **失败留现场**：保留 `state`（URL/标题/告警/错误/元素）与截图；不要只写“失败了”。

## 测试执行

内置套件：

- `builtin:smoke`：网关健康、方法清单、AppControl 可用、聊天页、应用自控页、模式读取。
- `builtin:routes`：用 `window.MargueriteAppControl.scan()` 逐路由巡检；判据是“有 alert、有未捕获错误、无可交互元素”。
- `builtin:capabilities`：方法总数、路由清单、元素枚举、工具目录、技能清单。
- `builtin:orchestration`：`plans.capabilities`、`line.catalog`、`tactics.catalog`、`team.compositions.list`、`mode.get`。
- `builtin:all`：以上合并。

自定义用例：

```json
{
  "suite": "desktop-regression",
  "cases": [
    {
      "id": "page.chat.send",
      "category": "button",
      "title": "聊天页发送按钮可见",
      "steps": [
        {"action": "navigate", "path": "/chat", "expect": {"urlContains": "/chat"}},
        {"action": "snapshot", "expect": {"selectorExists": "[data-testid='composer-send']", "noAlerts": true}}
      ]
    }
  ]
}
```

`md_run_tests` 返回：

- `summary`：`total/passed/failed/skipped/by_category`，`ok` 与 `complete`。
- `cases[]`：每个用例的 `status`、`reason`、`steps[]`（含 `checks`、`result`、`state`）、失败截图。
- `report_path`：完整 JSON 报告落盘位置。

用例清单见 [`references/test-cases.md`](references/test-cases.md)，
可执行文件在 `plugins/examples/marguerite-desktop-control/testcases/`。

## 失败判读

| 返回 | 含义 | 下一步 |
|---|---|---|
| `GATEWAY_UNREACHABLE` | 桌面端没起/端口不对/token 错 | 启动桌面端；设 `MARGUERITE_GATEWAY_URL`；查 `gateway-token` |
| `CDP_UNAVAILABLE` | 没开 WebView2 调试 | 设 `MARGUERITE_CDP_PORT=9333` 重启桌面端，或用 `md_launch` |
| `APP_CONTROL_UNAVAILABLE` | 页面不是 `/control/` 或 AppControl 未安装 | 导航到 `/app-control` 确认；等 `readyState=complete` |
| `ELEMENT_NOT_FOUND` | 选择器不匹配 | `md_snapshot` 取真实 `testid`/`selector` |
| `CONFIRM_REQUIRED` | 写方法未确认 | 确认副作用后 `confirm=true` |
| `WAIT_TIMEOUT` | 条件未在期限内成立 | 看 `observed`，检查路由/接口/渲染 |

## 输出约定

- 单步操作：给 `ok`、`layer`、`changed`、`diff`、`verification`、`state`。
- 批量测试：先给 `summary_text` 一行汇总，再列失败用例的 `id/reason/state/screenshot`。
- 不得用“应该/大概/看起来”代替 `ok:true` 与 `checks` 全绿。

## 文件索引

- 插件源码与安装：[`plugins/examples/marguerite-desktop-control/README.md`](../../plugins/examples/marguerite-desktop-control/README.md)
- 工具参数与返回：[`references/tools.md`](references/tools.md)
- 连接/操作/测试调用示例：[`references/examples.md`](references/examples.md)
- 测试用例清单：[`references/test-cases.md`](references/test-cases.md)
- 可执行用例：`plugins/examples/marguerite-desktop-control/testcases/*.json`
