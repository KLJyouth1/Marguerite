# 后台电脑操控、鼠标集群与无限画布 Agent 工作流（设计稿）

日期：2026-12-05  
范围：Marguerite `desktop_automation` / `computer_use` / `Studio` 画布与时间线  
外部参考：Doubao 桌面工作、Editroom（MCP 时间线 + 独立 Agent 光标 + 可撤销）、@leaf_sanren 的三条 AI 剪辑工作流（Editroom / HyperFrames / 口播复刻）

## 0. 结论先行

当前 Marguerite 的像素级 `computer_use` 走的是 **前台桌面**：PowerShell 调 `SetCursorPos` + `mouse_event` + `keybd_event`，截图是整个物理屏幕。这意味着 Agent 一动鼠标，用户自己的鼠标就被抢走；多 Agent 并行时还会互相踩光标。这是与「豆包一样但不影响主桌面」的核心差距。

目标不是把鼠标移动做得更快，而是**把 Agent 的输入/观察面从用户桌面隔离出去**，并让多个 Agent 各自拥有可审计的逻辑光标。分三层落地：

| 层 | 隔离方式 | 适用 | 对用户桌面影响 |
|---|---|---|---|
| L0 元素级后台 | UI Automation / Win32 消息（`WM_SETTEXT`、`BM_CLICK`、UIA Invoke/SetValue）+ 单窗口 `PrintWindow` | 浏览器、Electron、Win32 标准控件、Office/WPS | 0（不移动光标、不抢前台） |
| L1 隐藏桌面 | `CreateDesktopW` + 专用线程 `SetThreadDesktop` + 子进程 `STARTUPINFO.lpDesktop` | 安装器、老 Win32、需要真实鼠标/键盘的应用 | 0（独立桌面，用户看不到） |
| L2 虚拟机/沙箱 | Windows Sandbox / Hyper-V / 远程桌面会话 | 不可信安装包、驱动、需要重启的应用 | 0（完全独立 OS） |

L0 是默认；只有 L0 明确不支持时才升级到 L1；不可信输入才进 L2。**任何层级都不允许在用户当前桌面上移动物理光标。**

## 1. 现状与缺口（代码坐标）

- `core/src/tools/computer_use.rs:395-431`：`SetCursorPos` + `mouse_event` + `keybd_event`；`screenshot` 走 `CopyFromScreen`（`computer_use.rs:323` 附近）。
- `core/src/desktop_automation/uia_driver.rs` + `windows_uia.rs`：已有 UIA 元素级 snapshot/find/invoke/set_value/type，**不移动光标**；这是 L0 的现成底座。
- `core/src/gateway/desktop.rs`：`desktop.*` RPC 面；可扩展 `desktop.session.*` 与 `desktop.cursor.*`。
- `webui/src/studio/components/StudioCanvas.vue` 已有无限画布视口（pan/zoom），`StudioTimeline.vue` 已有 EDL 多轨；但**没有 Agent 光标协议、没有画布命令日志/撤销、没有跨 Agent 的并发租约**。
- `pyengine/src/opensquilla/gateway/studio.py` + `studio_edl` 已有项目/EDL/revision 乐观锁；可作为画布命令的持久化后端。

## 2. L0：元素级后台操控（先做，收益最大）

### 2.1 动作矩阵

| 动作 | 后台实现 | 禁止条件 |
|---|---|---|
| 读窗口/控件树 | UIA `TreeWalker` + `ControlView` | 无 |
| 点击 | `InvokePattern` / `SelectionItemPattern` / `TogglePattern` | 控件无 pattern 且无 `BM_CLICK` |
| 输入文本 | `ValuePattern.SetValue` / `WM_SETTEXT` | 只读控件；密码框需显式策略 |
| 滚动 | `ScrollPattern` / `WM_MOUSEWHEEL` 到目标 HWND | 无 |
| 截图 | `PrintWindow(hwnd, PW_RENDERFULLCONTENT)` 或 DWM 缩略图；只截目标窗口 | 窗口最小化且无 DWM 缩略图 |
| 快捷键 | `PostMessage(WM_KEYDOWN/UP)` 到目标 HWND | 应用只认全局热键（明确报错，不假装成功） |

### 2.2 新 API

```json
{"method":"desktop.session.open","params":{"lane":"uia","app":"Antigravity","workspace":"D:/Downloads"}}
{"method":"desktop.cursor.attach","params":{"sessionId":"ds_...","label":"coder-a","color":"#4C8DFF"}}
{"method":"desktop.action","params":{"sessionId":"ds_...","cursorId":"cur_...","action":"click","target":{"role":"button","name":"安装"},"background":true}}
{"method":"desktop.capture","params":{"sessionId":"ds_...","windowId":"hwnd:...","mode":"window"}}
```

硬约束：`background:true` 时若动作只能前台完成，返回 `BACKGROUND_NOT_SUPPORTED` + 建议的替代动作；**不得静默 fallback 到 `SetCursorPos`**。

### 2.3 验收（可机器检查）

1. 在 `background:true` 的 click/type/screenshot 前后，用 `GetCursorPos` 断言物理光标坐标不变。
2. 前台窗口句柄/焦点不变（`GetForegroundWindow` 前后一致）。
3. 每个动作产生 `{sessionId,cursorId,action,target,result,elapsedMs}` 审计事件。
4. 目标窗口不可见/最小化时，截图必须返回明确错误而不是截用户屏幕。

## 3. L1：隐藏桌面与鼠标集群

### 3.1 会话模型

```text
DesktopCluster
  └── HiddenDesktopSession (CreateDesktopW("marguerite-<id>"))
        ├── WorkerThread (SetThreadDesktop + 消息泵)
        ├── Process (STARTUPINFO.lpDesktop = "marguerite-<id>")
        ├── Cursor (逻辑光标：id/label/color/position/owner)
        └── Capture (PrintWindow / 该桌面 DC)
```

- 每个 session 一个隐藏桌面、一个专用线程；子进程的窗口只出现在该桌面。
- 输入通过该线程的 `SendInput`/`PostMessage`；**不会进入用户输入队列**。
- 每个 session 可有多个 cursor（逻辑光标），但同一时刻只允许一个 cursor 持有输入租约；租约带 TTL 与撤销。
- 截图优先 `PrintWindow(PW_RENDERFULLCONTENT)`；隐藏桌面无显示器时用窗口渲染，不假设有屏幕尺寸。

### 3.2 鼠标集群调度

```text
TaskQueue → LeaseManager → Worker[desktop-1..N]
                │
                ├── 每个 worker 绑定一个 cursor/session
                ├── 同窗口同控件串行（element lease）
                └── 跨窗口并行（不同 desktop）
```

规则：
1. 同一窗口的写操作串行；只读快照可并行。
2. 跨桌面可并行；每个桌面一个输入线程，避免 `SetThreadDesktop` 竞争。
3. 任务超时/取消：先 `ReleaseCapture`，再 `TerminateProcess`（仅限本 session 创建的子进程）。
4. 所有桌面在 session 结束时销毁；崩溃恢复时按 `sessionId` 清理孤儿桌面/进程。

### 3.3 失败模式（明确报错，不假装）

- `CreateDesktopW` 失败（权限/会话）→ `HIDDEN_DESKTOP_UNAVAILABLE`，建议 L2。
- 应用检测到无交互桌面而拒绝启动 → `APP_REQUIRES_INTERACTIVE_DESKTOP`，建议 L2。
- 截图全黑 → `CAPTURE_UNSUPPORTED`（该应用用了硬件 overlay），建议 L2 或窗口级 `PrintWindow`。
- 用户锁屏/切换用户 → 桌面句柄失效，立即 fail-closed 并清理。

## 4. 无限画布 Agent 工作流（Video 模式）

### 4.1 从 Editroom 学到的四件事

1. **交回可编辑工程**，不是只交 MP4；
2. **MCP 是遥控器**：Agent 调工具改时间线，不是点像素；
3. **每个 Agent 有独立光标**，可并行但要有租约；
4. **所有 Magic 编辑可撤销**，失败可回退。

### 4.2 画布模型

- 节点：`source / clip / caption / grade / transition / audio / export / group`。
- 边：`flow`（数据依赖）、`reference`（审美/风格引用，不参与执行）。
- 每个节点有 `revision`、`params`、`ownerCursor`、`lock`。
- 命令：`node.add/remove/move/setParam`、`edge.connect/disconnect`、`group.create`、`timeline.apply`。
- 服务端以 `revision` 乐观锁 + 命令日志（可逆命令）持久化；撤销 = 反向命令，不是重放快照。

### 4.3 执行

1. 校验 DAG 无环、必填参数、媒体时长/帧率与 EDL 对齐；
2. 拓扑排序生成 `RenderPlan`，按节点类型分派 ffmpeg/字幕/TTS/转场；
3. 每个节点产出 `artifact + hash + probe`（时长/帧率/流），失败即停并给可读原因；
4. 导出前做「时间线一致性检查」：整数帧、无 1 帧缝隙、音轨链接、响度目标；
5. 返回可编辑工程 + 预览帧，不默认导出终版。

### 4.4 并发与光标

- 画布同一节点同时间只允许一个写租约；只读预览可共享。
- Agent 光标显示 `label/color/position/currentNode`；命令携带 `cursorId`，审计可追溯到 Agent。
- 冲突：后端返回 `REVISION_CONFLICT` + 当前 revision；客户端重放可逆命令或提示人工合并，不静默覆盖。

## 5. Code 模式的电脑操控

- Code 模式默认走 **L0 元素级**：编辑器/终端/浏览器用 UIA 或内置工具（read/write/exec）完成，不碰鼠标。
- 需要 GUI 的应用（安装器、设置页、IDE 弹窗）走 **L1 隐藏桌面**；每个并行 Agent 一个桌面/cursor。
- 鼠标集群只用于 L1；L0 不需要光标。
- 所有写操作带「执行前证据」（窗口标题/控件树/截图 hash）与「执行后回读」，失败不重试到用户桌面。

## 6. 分阶段落地

| 阶段 | 内容 | 验收 |
|---|---|---|
| P0 | 画布命令引擎（纯 TS）+ 撤销/重做 + DAG 校验 + Agent 光标注册表；L0 动作矩阵梳理与 `background` 契约 | 单测全绿；typecheck 0；不改变现有 Studio 行为 |
| P1 | L0 窗口级截图 + UIA 点击/输入 + 光标坐标不变断言；`desktop.session/cursor` RPC | 集成测试：前台焦点/光标不变 |
| P2 | L1 `CreateDesktopW` POC（单应用 + PrintWindow + 输入） | 手工验收：用户桌面无感；失败码明确 |
| P3 | 鼠标集群调度（租约/超时/清理）+ 多 Agent 画布并发 | 2 个隐藏桌面并行；无交叉输入 |
| P4 | L2 Windows Sandbox 适配（不可信安装包） | 沙箱内安装、宿主无残留 |

## 7. 不做与风险

- 不在用户桌面做「隐藏光标」伪装；不静默 fallback。
- 不承诺 L1 对所有应用有效；硬件 overlay/反作弊/驱动安装必须 L2。
- 画布撤销只保证命令可逆；外部副作用（已渲染文件）需显式清理策略。
- 多 Agent 并发以租约和 revision 为准，不靠「谁先点」。