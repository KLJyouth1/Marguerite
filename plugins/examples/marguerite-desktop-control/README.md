# Marguerite Desktop Control

直连 Marguerite 桌面端的 MCP 插件。它把三类接口串成一条可验证的自动化链：

| 层 | 入口 | 用途 |
|---|---|---|
| 网关 | `ws://127.0.0.1:18790/ws` + token | 枚举 `features.methods`，读取/调用模式、编排、能力、会话等真实功能 |
| 页面 | CDP + `window.MargueriteAppControl` | 枚举页面/按钮，点击/填写/按键/等待/逐路由巡检（本仓库已有的“应用自控”接口） |
| 系统 | Windows UI Automation（`uia.ps1`） | CDP 未开启时枚举窗口/控件并 Invoke/Value/Toggle/Drag |

> 只连回环地址；默认拒绝非 `127.0.0.1` / `localhost` 目标（确需远程设 `MARGUERITE_ALLOW_REMOTE=1`）。

## 1. 安装

### 1.1 仓库内安装（推荐）

插件源码在本目录，清单在 `plugins/manifests/marguerite-desktop-control.plugin.json`。
从仓库根启动 Marguerite 时，`plugins/manifests/` 会被自动发现；在控制台的
`/plugins` 页或通过 `plugins.mcp.start` 启动：

```json
{"name": "marguerite-desktop-control"}
```

`plugins.mcp.start` 会按清单的 `mcp` 声明拉起：

```json
{"command": "python", "args": ["server.py"], "cwd": "../examples/marguerite-desktop-control"}
```

要求 `python` 在 `PATH` 中（Python ≥ 3.9；本插件只用标准库）。Windows 还需要
`powershell`（UIA 兜底与窗口截图）。

> Windows 若 `python` 不在 PATH，把命令改成 `py -3 server.py`，MCP 配置里的 `command` 同步改成 `py`、`args` 改成 `["-3", "server.py"]`。

### 1.2 安装到其他 MCP 客户端

任何支持 stdio MCP 的客户端都可以直接指向 `server.py`：

```json
{
  "mcpServers": {
    "marguerite-desktop-control": {
      "command": "python",
      "args": ["D:/Downloads/Marguerite/plugins/examples/marguerite-desktop-control/server.py"],
      "env": {
        "MARGUERITE_GATEWAY_URL": "http://127.0.0.1:18790",
        "MARGUERITE_CDP_URL": "http://127.0.0.1:9333"
      }
    }
  }
}
```

### 1.3 手工验证

```bash
cd plugins/examples/marguerite-desktop-control
python -m compileall -q server.py mdc
python selftest.py          # 假网关 + 假 CDP，31 项离线断言
```

`selftest.py` 不需要桌面端，也不会访问外网。

## 2. 配置

### 2.1 网关地址与 token

优先级：

1. `MARGUERITE_GATEWAY_URL`（默认 `http://127.0.0.1:18790`）
2. `MARGUERITE_GATEWAY_PORT`
3. `<数据目录>/instances/<port>.json` 实例指针（取最近存活进程）
4. token：`MARGUERITE_GATEWAY_TOKEN` → 指针里的 `tokenPath` → `<数据目录>/gateway-token`

数据目录候选：`MARGUERITE_DATA_DIR`、`MARGUERITE_HOME`、`~/.marguerite`、
`%LOCALAPPDATA%/Marguerite`、`%APPDATA%/Marguerite`。

token 只用于 WS 握手，不会出现在工具返回值里。

### 2.2 启用 WebView2 远程调试（页面层）

壳已提供环境变量开关（`gui/src-tauri/src/lib.rs`）：

```powershell
$env:MARGUERITE_CDP_PORT="9333"
& "C:\path\to\marguerite-gui.exe"
```

未设置时行为与正式构建一致，不会监听 9333；设置后壳会给**所有**窗口加同一组
`additionalBrowserArgs`（含默认 `--disable-features=...`）。必须所有窗口参数一致：
Tauri 2.12.5 没有把 per-window `dataDirectory` 传给 WebView2，不同参数共用同一
user-data 目录会被 WebView2 以 `HRESULT(0x8007139F)` 拒绝启动。

也可让插件代启：

```json
{"name":"md_launch","arguments":{"confirm":true,"cdp_port":9333}}
```

`md_launch` 会设置 `MARGUERITE_CDP_PORT`（并兼容旧的
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`）。`tauri.conf.json` 不需要、也不应该
写死调试端口。

插件默认探测 CDP 端口 `9333 → 9222 → 9229 → 8315`；也可显式设
`MARGUERITE_CDP_URL` / `MARGUERITE_CDP_PORT`，或调用 `md_connect` 的
`cdp_url` / `cdp_port`。

### 2.3 验证连接

```json
{"name": "md_status", "arguments": {"probe_uia": true}}
```

期望：

- `gateway.connected = true`，`gateway.methods >= 10`（真实产品通常更多）
- `ui.cdp.connected = true`，`ui.layer = "app-control"`
- 若 `ui.layer = "uia"`，说明 CDP 未开，仍可做窗口/控件级操作，但没有语义选择器与路由巡检。

### 2.4 UIA 目标写法（CDP 未启用时）

WebView2 会把 DOM 暴露成 UI Automation 树：`Document`（`value` 是当前 URL）、
`Button` / `Hyperlink` / `Edit` 等。推荐用 **name + control_type** 定位：

```json
{"action":"click","target":{"name":"市场","control_type":"Hyperlink"}}
{"action":"fill","target":{"name":"搜索市场","control_type":"Edit"},"value":"自动化测试"}
{"action":"read","target":{"name":"搜索市场","control_type":"Edit"}}
```

注意：

- `path`（如 `0.1.0.1...`）是遍历序号，页面一变化就失效，只适合一次性调试；
- 同名控件可能同时存在 Button 与 Edit，务必带 `control_type`；
- UIA 不支持按前端路由 `navigate`，请点击可见导航项；
- `fill` 会读回控件值确认，读不到就返回 `FILL_NOT_CONFIRMED`，不会假报成功。

## 3. 故障排查

| 现象 | 原因 | 处理 |
|---|---|---|
| `GATEWAY_UNREACHABLE` | 桌面端未启动、端口不同、token 错 | 启动桌面端；设 `MARGUERITE_GATEWAY_URL`；检查 `<数据目录>/gateway-token` |
| `CDP_UNAVAILABLE` | 未设 WebView2 调试参数，或当前 WRY 覆盖了环境变量 | 见 2.2；当前版本改用 UIA，不要声称已启用 CDP |
| WebView2 `0x8007139F` | 只给主窗口加 `additionalBrowserArgs`，与其它 webview 共用数据目录 | 用 `MARGUERITE_CDP_PORT` 让所有窗口参数一致；不要写死单窗口 args |
| `ui.layer = "dom"` | CDP 已连，但页面没有 `window.MargueriteAppControl` | 确认加载的是 `/control/` 控制台而非 `splash`；等页面 `readyState=complete` |
| `WINDOW_NOT_FOUND` | UIA 没找到 Marguerite 窗口 | 确认桌面端窗口已显示；用 `md_status(probe_uia=true)` 看窗口清单 |
| `CONFIRM_REQUIRED` | 调用了非只读 RPC | 确认副作用后传 `confirm: true` |
| `ELEMENT_NOT_FOUND` | testid/selector 不匹配 | 先 `md_snapshot` 拿真实 selector；不要猜 |

## 4. 安全边界

- 只允许回环目标；非回环需显式 `MARGUERITE_ALLOW_REMOTE=1`。
- `md_rpc` 的写方法必须 `confirm=true`；测试文件里的写步骤也必须显式 `confirm`。
- `md_eval` 在页面上下文执行 JS，能力等同于页面本身；不要执行不可信字符串。
- 截图可能包含敏感界面内容；报告默认写系统临时目录，可用 `out` 指定。

## 5. 目录

```
plugins/examples/marguerite-desktop-control/
├── server.py           # MCP stdio 入口（11 个工具）
├── mdc/                # 连接层、页面层、测试执行器
├── uia.ps1             # Windows UI Automation 兜底
├── live_uia_check.py   # 真实窗口 UIA 实机检查（6 步）
├── selftest.py         # 离线自测（假网关 + 假 CDP）
└── testcases/          # 可执行测试用例
skills/marguerite-desktop-control/
├── SKILL.md            # 技能入口
└── references/         # 工具参数、调用示例、测试用例清单
```

## 6. 实机验证记录（2026-11-21）

环境：Windows，`marguerite-gui 0.2.25` 调试构建，网关 `127.0.0.1:18790`。

| 项 | 结果 | 证据 |
|---|---|---|
| 网关握手 | 通过 | protocol 3，`features.methods` 526 |
| 完整用例 | 45/45 | `C:\temp\mdc-full-live-r3.json`，31.6s，`ui.layer=app-control` |
| 分类覆盖 | 全绿 | connection 3、capability 6、page 7、ui 5、button 7、feature 6、mode 4、orchestration 5、e2e 2 |
| UIA 实机 | 6/6 | `live_uia_check.py`：快照、点击市场、搜索框填写+读回、清空、侧栏收起、任务记录 |
| 写门禁 | 通过 | 未 `confirm` 的 `mode.switch` 返回 `CONFIRM_REQUIRED` |
| CDP 开关 | 通过 | `MARGUERITE_CDP_PORT=9333` 启动后 9333 与 `app-control` 均可用 |
| `md_launch` | 通过 | 冷启动约 71s；返回 `ok=true`、`app_control=true`，随后 smoke 6/6 |

复跑：

```powershell
$env:MARGUERITE_CDP_PORT="9333"
& "D:\Downloads\Marguerite\target\debug\marguerite-gui.exe"
cd plugins/examples/marguerite-desktop-control
python -c "import server; print(server.call_tool('md_run_tests', {'file':'testcases/desktop-control.testcases.json','out':'C:/temp/mdc-full-live.json'}))"
python live_uia_check.py
```

报告默认写到系统临时目录 `marguerite-desktop-control\reports\live-uia-*.json`。
