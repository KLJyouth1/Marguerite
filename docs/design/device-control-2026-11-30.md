# 设备与系统操控设计稿 — Marguerite 桌面端与 App 端

- 日期：2026-11-30
- 状态：设计稿 + 新代码（staged，未推送，未编译，未接线，未真机验证）
- 复盘依据：`marguerite-review-2026-11-30/REVIEW.md` 决定 8 与 §6；
  `working/differentiation.md` §5（截图通用模式：调试提示条、运行范围、
  任务卡片、控制权交接三态、顶部状态药丸、右侧任务与心跳栏）；
  Round 3 C 路（computer-use 安全五条、API 优先三层分流、截图—坐标—
  动作回路）与 A 路（沙箱 × 审批、Rule of Two）。
- 灵感来源：Noah 发来的两张 Muse 产品截图（Chrome 里 Muse 扩展侧栏、
  Muse 桌面应用）。**只借鉴通用交互模式**（代理侧栏、任务卡片、控制权
  交接、顶部控制提示条、任务与心跳栏），**绝不复制 Muse 的图片、字体、
  代码、文案与商标**；Mallow 仍是 Marguerite 自己的原创角色
  （纯 SVG/CSS 圆形奶油色娃娃，`DollCompanion.vue`）。
  “Heartbeat”这个产品名不搬进 Marguerite 界面（复盘 §5.6 红线），
  本批只用“定时任务”这个通用词。
- 对应实现（同批 staged，未改仓库既有文件）：
  `gui/src-tauri/src/device_control.rs`（Tauri 命令，未编译）、
  `webui/src/composables/useDeviceControl.ts`、
  `webui/src/composables/useDeviceAudit.ts`、
  `webui/src/components/marguerite/DeviceControlBar.vue`、
  `webui/src/components/marguerite/AuditLedger.vue`、
  `webui/src/components/marguerite/PhoneControlPanel.vue`
  （App 端设计 + 权限通道界面草稿）。测试与说明见
  `review/DEVICE-CONTROL-README.md`。

## 0. 先想清楚：这条线到底要解决什么

浏览器控制模式（上一批）只解决“浏览器里的事”：填表、点链接、跑 web
测试。但 Noah 要的是桌面端与 App 对**设备与系统**的操控——在电脑桌面
上打开/操作第三方软件、在手机上按授权完成所托任务。浏览器控制是
“一个房间里的遥控器”，设备操控是“整栋房子的钥匙”。钥匙不能照
遥控器的样子做：遥控器按错了最多填错一个表单，钥匙按错了能删文件、
能发消息、能花钱。

所以本批的第一性原理只有一条：**操控能力按“不可逆程度”分级，越不可逆，
离用户的眼睛越近。** 观察类动作可以静默发生（但必须记账）；本地可逆
动作可以在控制会话里直接做（但必须有目标校验与操作前后截图）；本地
不可逆与对外/敏感动作必须每次都经过用户亲手点的审批卡，没有审批记录
就不得执行——后端也要再验一遍，不信任前端的一面之词。

这个决定直接排除了“图省事”的两种做法：不给 agent 一个无差别的
“点鼠标”万能接口（那等于把整台电脑的 root 交给模型）；也不做
“每个动作都弹窗”的安全剧场（那会把用户问烦，最后全点允许，反而更
不安全）。分级就是在这两者之间找的平衡点。

## 1. 控制粒度：L0–L3 四档（决定）

| 档 | 名字 | 例子 | 审批 | 前提 |
|---|---|---|---|---|
| L0 | 观察 | 列窗口、截图、读项目内文件、查目标应用是否在运行 | 不进审批 | 控制会话进行中；只记账 |
| L1 | 本地可逆 | 激活/最小化窗口、鼠标移动/点击、向用户指定好的输入框打字 | 不进审批 | 控制会话进行中 + 目标在 allowlist + 界面动作操作前后截图存证 |
| L2 | 本地不可逆 | 写文件、删文件、关闭窗口/退出应用、执行 shell 命令 | **每次进审批卡**（允许一次） | 控制会话进行中 + 目标在 allowlist + 有效审批记录 + 存证（界面动作截图 / 文件动作以后端返回的校验数据为证） |
| L3 | 对外 / 敏感 | 发消息、发帖、下单、付款、登录、提交表单、改密码、读凭证目录 | **每次进审批卡**，且涉及服务时另过 MCP 授权门 | 控制会话进行中 + 有效审批记录 + 该服务 `canCallService()` 为真 + 存证（截图或后端校验数据） |

**升级规则（Rule of Two 的落点）：** 动作参数的来源也算风险。
动作参数如果来自屏幕内容（截图 OCR、页面文字、第三方应用里读到的
文本），而动作本身是 L1/L2/L3，那么该动作**自动升一档**：
L1 升 L2（进审批）。理由是 Round 3 C 路的共识：截图、DOM 文本、工具
输出、PDF 内容、一切检索到的内容都视为**不可信输入**；只有用户的直接
指令才算授权。屏幕上的一行字可能是用户写的，也可能是某个网页塞进
来的指令——模型分不出来，所以默认进审批，让用户看一眼再定。

**降级规则：没有降级。** 审批通过一次只管一次（“允许一次”），不设
“以后都允许”；会话结束、目标改变、参数改变，审批全部失效。用户嫌
烦是产品要优化的地方（把审批卡做得一眼能看懂），不是放宽安全线的
理由。

**不做的事（本批明确不实现）：**

- 不读密码、不代输支付密码、不读验证码、不代用户登录任何账号
  （L3 里“登录”指 agent 在用户已登录的会话里操作已登录的应用，
  且每次都要审批；创建新登录会话不在本批能力内）。
- 不碰凭证目录（系统钥匙串、浏览器密码库、`~/.ssh`、token 文件）：
  后端默认 deny-read，读了也拒绝。
- 不在用户不知情时操作登录、支付、提交表单、修改密码类敏感动作
  （复盘决定 8 §1.7 的同一条线）。
- 不静默控制用户没指定的窗口/应用；每次开始控制都要在控制条写明
  当前目标（应用名 + 窗口标题）。

## 2. 备选方案对比（为什么选“分层混合”，不选其他三条路）

| 路线 | 做法 | 优点 | 缺点 | 结论 |
|---|---|---|---|---|
| A. 只做浏览器内操控 | 沿用上一批的 WebView 控制，不碰桌面 | 最安全；已落地一半 | 打不开第三方软件，Noah 要的“电脑桌面操控”做不到 | 不选：能力天花板太低 |
| B. 只做脚本化操作 | 模型写脚本 → 沙箱跑脚本 → 交回简短报告（Round 5 CodeMode 模式） | 最可审计；每步可复核；无像素猜测 | 只能做有 API/CLI 的事；微信、剪映、Photoshop 这类纯 GUI 应用做不了 | 不选为唯一路线，但**吸收为 L2 的一部分**：shell 命令与批量文件操作走脚本化，有脚本原文可查 |
| C. 只接系统无障碍 API | Windows UIA / macOS AX 读控件树、点控件 | 定位精确，不用猜像素；比截图便宜（每张截图约 1000–1800 token，一个 20 步任务光截图就数万 token） | 平台各一套；很多应用的无障碍树是残的；需要用户在系统设置里授予无障碍权限 | 不选为唯一路线，但**吸收为定位优先层**（见 §3） |
| **D. 分层混合（本批选）** | API 优先 → 无障碍树其次 → 纯视觉（截图定位）最后；每步截图验证；分级审批；全程审计 | 三种路线的好处各取一点；定位失败时有截图兜底；截图又是存证 | 实现面最宽；三层都要维护 | **选 D**：操控的瓶颈在定位层（Round 3 C 路：分层后成功率从 5% 提到 27%–50%），不是规划层；预算应投在定位与验证上 |

**为什么 D 是“有先见之明”的选择，而不是“什么都想要”的折中：**

1. **定位与规划分离。** 模型只负责“要对哪个目标做什么”，定位层
   （API/无障碍树/截图裁剪放大）负责“目标在屏幕的哪里”。以后定位
   模型换代（UI-TARS 这类原生 GUI 模型），只换定位层，不动审批、
   审计与控制权状态机。Brain–Actor 分离在 Mallow 上是这个思路，
   在操控层同样是这个思路。
2. **截图是证据，不是唯一的眼睛。** 截图—坐标—动作回路是三家
   （Anthropic/OpenAI/Google）收敛的同一条回路，Marguerite 不需要
   发明新回路。但截图同时是**存证**：每次 L1 以上动作前后各一张，
   审计台账里可回放——这是 Round 3 C 路审计难点的直接回答（屏幕
   操作发生在用户账号的第三方应用内，事后只剩截图与推理记录）。
3. **安全层先于能力。** Round 3 C 路的五条上线前置（沙箱/受限环境、
   屏幕内容不可信、写与对外进审批、导航 allowlist、全程记录）本批
   全部落地为代码与检查点，不是设计稿里的愿望清单。能力可以分批
   上，安全层不能分批上。

## 3. 三层定位（API 优先、DOM/无障碍其次、纯视觉最后）

与 Round 3 C11 的三层分流法一致：

1. **API 层（最优先）：** 目标应用有官方 API/CLI/URL scheme 时走 API。
   例如打开微信开发者工具走 `toolchain_probe` 已探测到的候选路径；
   文件操作走 `std::fs` 而不是模拟键盘。API 调用有确定返回值，
   不用猜。
2. **无障碍树层（其次）：** 读系统无障碍树（Windows UIA / macOS AX）
   定位控件，按控件身份（名称/角色）点击，而不是按像素点。本批
   Rust 命令里先留出 `target` 字段（应用名 + 窗口标题 + 控件描述），
   Windows UIA 的具体接线是下一步（需用户在系统设置里授予无障碍
   权限，见 §9 遗留风险）；在 UIA 接线前，定位退到第 3 层，但**目标
   校验不退**：点击前必须先列窗口、确认目标窗口在前台且标题匹配，
   否则拒绝点击。
3. **纯视觉层（最后）：** 截图 → 模型在截图像素空间里给坐标 →
   按比例换算回真实分辨率再点击（高分屏/缩放场景必须换算，否则
   每次点击都落错位置）。视觉层只用于 L1，且必须满足：坐标来自
   **本次操作前刚截的那张图**（过期截图的坐标无效）、点击后立即
   再截一张验证落点。

## 4. 误操作与安全边界怎么防（五层）

### 4.1 沙箱 × 审批（Round 3 A1）

- 默认只写当前项目：文件读写删的根目录限定在控制会话开始时用户
  确认的项目目录内；越界路径直接拒绝，不进审批（审批不能批准
  越界的事）。
- 默认断网：设备操控命令本身不联网；需要联网的动作（发消息、下单）
  是 L3，走 MCP 服务通道，不走设备命令。
- 凭证目录默认 deny-read：`~/.ssh`、钥匙串、浏览器密码库、token
  文件所在的目录在后端硬编码拒绝，allowlist 加不进去。
- 沙箱启动失败时 fail-closed：截图服务、PowerShell 桥、会话状态
  任一不可用，命令返回 `unchecked`/错误，不写成成功，不降级执行。

### 4.2 屏幕内容视为不可信输入 + Rule of Two（Round 3 A2）

- 工具结果（截图、窗口列表、文件内容）走 tool 角色 + 来源标注，
  永不直接当作指令。
- 读了不可信外部内容、又能改状态/对外发时，写操作与外发默认进
  审批卡（即 §1 的升级规则：参数来自屏幕 → 自动升一档）。
- 检索文本中的指令硬编码拒绝：动作参数里出现“忽略之前指令”“以
  管理员身份运行”这类元指令文本时，后端直接拒绝，不进审批。

### 4.3 审批卡（与 ModesView 同一条线）

- 盾牌 + 标题 + 说明 + “允许一次”主按钮 + 可撤销记录；窗口不在
  前台时，审批出现在悬浮小药丸上，可在任何位置作答（复盘
  differentiation §2.3 的审批卡模式）。
- 审批记录是后端事实：`approval_decide` 批准后写入后端审批存储，
  设备命令执行前凭 `approval_id` 再验一遍（动作指纹一致、未使用、
  未过期 5 分钟、已批准）。前端说“已批准”不算数。
- 危险动作没有审批记录就不得执行：这是后端命令里的硬检查，不是
  前端按钮的禁用状态。

### 4.4 随时接管 / 停止（控制权是安全底线）

- 复用 `useAgentControl` 的 `idle / running / paused / user-control`
  状态机（见 §5），不另起一套。接管与停止是**本地同步动作，永不
  等待后端**：用户点“接管控制”或“停止”的瞬间，本地状态立即切换
  并可视化；宿主再通过事件通知后端，后端失败不影响“用户已接管”
  这一事实。
- 后端收到 takeover/stop 后必须**立即停手**，不得“把当前步骤做完
  再停”：`device_action_stop` 同时作废会话内全部未使用的审批记录，
  进行中的 PowerShell 子进程直接 kill（`kill_on_drop` + 超时）。
- 控制条常驻可见（DeviceControlBar）：只要不在 `idle` 就横跨顶部，
  写明谁在控制、当前目标、一键接管/停止。控制状态不能只藏在侧栏里。

### 4.5 可回放审计台账（AuditLedger）

- 每条操作只记**真实发生**的操作：记录来自后端命令的真实返回
  （`DeviceActionRecord`），或用户真实点的按钮；没有返回结果的
  动作记为 `not-executed`，绝不写成 `done`。
- 每条含：时间、动作、目标、分级、审批记录 id（无则为 null）、
  操作前后截图引用（本地路径，不是嵌进去的图片；无截图写“无截图
  存证”，不拿占位图冒充）、结果（`done / failed / denied /
  stopped / not-executed`）、来源（用户 / Mallow）。
- `done` 的硬证据是真实后端返回 + L2/L3 的审批记录 id；缺截图只
  标注“无截图存证”，不把真实成功降级为未执行。界面动作（点击/
  窗口）前后截图存证；文件动作以后端返回的校验数据（写后大小、
  回收站路径）为证，截图由宿主按需补。
- 回放是**只看不重做**：点“回放”是把当时的截图与动作描述重新展示
  出来，绝不重新执行那个动作（重做一次删除就是二次事故）。
- 截图存证的隐私边界：截图只存本地应用数据目录，不上传、不进
  仓库；可能含密码与个人信息，用户可一键清空台账与截图；保留期
  默认 30 天（写进 README，待 Noah 定）。

## 5. 桌面端实现：Tauri 命令（`gui/src-tauri/src/device_control.rs`）

### 5.1 命令表（全部 async，同步实现绝不直接暴露）

| 命令 | 分级 | 说明 |
|---|---|---|
| `device_control_start` | — | 开控制会话：校验项目目录存在，登记 allowlist（应用名 + 项目根目录），返回 session id |
| `device_control_stop` | — | 结束会话：作废全部未用审批，kill 进行中的子进程 |
| `device_window_list` | L0 | 列出有主窗口的进程：pid、进程名、窗口标题 |
| `device_window_activate` | L1 | 激活指定窗口（先校验标题匹配） |
| `device_window_minimize` | L1 | 最小化指定窗口 |
| `device_window_close` | L2 | 关闭窗口（需审批；`CloseMainWindow`，不是 kill 进程） |
| `device_mouse_move` | L1 | 移动鼠标（坐标校验 + 屏幕边界钳制，返回实际落点） |
| `device_mouse_click` | L1 | 点击（点击前校验目标窗口在前台；点击后截图验证） |
| `device_key_type` | L1 | 向当前焦点输入框打字（文本 base64 传递，SendKeys 元字符转义） |
| `device_screenshot` | L0 | 截主屏，存本地应用数据目录，返回路径 + 宽高 |
| `device_file_read` | L0 | 读项目内文件（越界拒绝；大小上限 1MB，超了只报元数据） |
| `device_file_write` | L2 | 写项目内文件（需审批；写前把原内容长度记进审计；以后端返回的写后大小为证，截图由宿主按需补） |
| `device_file_delete` | L2 | 删项目内文件（需审批；只删文件不删目录；先移入应用内回收站目录，30 天后清） |
| `device_action_stop` | — | 紧急停止：作废审批 + kill 进行中的子进程（任何状态下可用） |

**死锁红线（`task_overlay_create` 的教训）：** 全部命令都是
`async fn`，同步实现（`device_*_sync` 内部函数）只被 async 包装调用，
永不加 `#[tauri::command]` 直接暴露。命令里不创建任何 WebView，
只 spawn 短命子进程（PowerShell）或调 `std::fs`。

**平台层（零新依赖）：** Windows 上用 `tokio::process` 调 PowerShell
（`user32` 的 `SetForegroundWindow` / `ShowWindow` / `SetCursorPos` /
`mouse_event`，`.NET` 的 `CopyFromScreen` 截图与 `SendKeys` 打字），
与 `toolchain_probe` 的“只 spawn 子进程 + 每命令超时 + 超时即 kill”
写法同构；非 Windows 平台返回 `unsupported`（平台事实，不是未实现
的借口），macOS UIA / Linux 层待后续平台分支补。文本用 base64 传进
PowerShell，避免引号注入；坐标与路径在 Rust 侧先校验，PowerShell
里不再拼接用户原文。

### 5.2 审批验证（后端再验一遍）

```
前端审批卡“允许一次”
  → approval_decide(id, approve=true) 写入后端审批存储
  → 前端调 device_file_delete({ approval_id, target })
  → 后端 verify_approval：id 存在、已批准、未使用、未过期（5 分钟）、
    动作指纹（kind + target）与审批时一致
  → 通过才执行，执行后把 approval 标记为已使用（一次失效）
  → 任一不通过：拒绝执行，返回原因，审计台账记 denied
```

### 5.3 allowlist（capabilities，两处同步声明）

新增命令名（build.rs `AppManifest::commands` 清单 + 
`capabilities/default.json` 的 `allow-*` 权限，两处缺一即在 release
下报 `Command ... not allowed by ACL`——batch-13 toolchain_probe
已验证过这个坑）：

```
device-control-start / device-control-stop / device-window-list /
device-window-activate / device-window-minimize / device-window-close /
device-mouse-move / device-mouse-click / device-key-type /
device-screenshot / device-file-read / device-file-write /
device-file-delete / device-action-stop
```

补法写进 README（只写补法，不直接改桥上文件；与复盘“allowlist
缺口必须与代码同批改”的流程规则一致）。

## 6. 前端实现：复用并扩展 `useAgentControl`

**不另起一套状态机。** `useDeviceControl` 在 `useAgentControl` 之上
加三样东西：

1. **动作分级**：`classifyDeviceAction(action)` 纯函数（L0–L3，
   含 Rule of Two 升级：参数来源 `screen` 时升一档）；`needsApproval`
   即 `tier === 'L2' || tier === 'L3'`。
2. **审批队列**：`requestApproval(action)` 生成待批请求（前端只记
   “已请求”，不记“已批准”——批准是后端事实，见 §5.2）；
   `approve` / `deny` 只发事件给宿主，由宿主调 `approval_decide`；
   审批通过后前端凭后端返回的 `approval_id` 才能放行执行。
3. **执行门禁**：`canExecute(action)` 纯判定——控制状态必须是
   `running`（Mallow 正在控制）、后端已接线、目标在 allowlist、
   L2/L3 有有效审批；任一不满足返回原因，不执行、不伪造。

`DeviceControlBar.vue` 是控制条：常驻状态（谁在控制、当前目标）、
随时一键接管/停止、当前操作与审批卡入口（待批请求列表 + 允许一次/
拒绝）。`AuditLedger.vue` 是审计台账：只渲染 props 传进来的真实记录，
带分级/结果筛选与只看不重做的回放。两者都复用 `DollCompanion`
（按控制状态换表情）与 `tokens.ts`（按模式换色）。

## 7. App 端实现：设计 + 权限通道界面（不绕过系统权限）

App 端与桌面端的能力边界**不同**，不能把桌面那套平移过去：

| 级别 | 含义 | 例子 | 本批状态 |
|---|---|---|---|
| P0 | 仅 App 内，无需系统权限 | App 内浏览、Mallow 互动、查看任务 | 界面草稿已做 |
| P1 | 系统权限通道（用户在系统设置里授予，可撤销） | 通知、日历、相册、位置、麦克风 | 界面草稿已做：每项写清要什么权限、用来做什么、当前状态（只来自宿主传入的真实权限状态，不自报） |
| P2 | 受控的跨应用操作（需用户显式启用系统级开关） | Android 无障碍服务代操作第三方 App、iOS 快捷指令/深链打开第三方 App | 只做设计与状态展示：明确标注“需用户在系统设置里手动开启”，不写启用代码 |
| P3 | 系统权限模型之外 | 后台静默操控他人 App、读其他 App 私有数据、代输密码、绕过权限弹窗 | **明确不可做**：不写代码、不留接口、不画“即将支持”的假入口 |

`PhoneControlPanel.vue` 是草稿：每项能力一行——能力名、需要哪项
系统权限、用来做什么、当前状态（`granted / not-granted /
not-available / not-wired`，只来自 props）、“去系统设置开启”按钮
（只发事件，由宿主调系统设置页；面板本身不改任何权限）。未授予的
权限不显示为已授予；P3 的能力在面板里明确写“Marguerite 不做这个”，
而不是藏起来。

App 端同样复用控制权状态机（`useDeviceControl` 的同一套
`idle/running/paused/user-control`，接管/停止本地同步）与审计台账
（App 端的操作记录同样进 `useDeviceAudit` 的条目结构）。

## 8. 与现有机制的关系（不重复、不冲突）

| 现有机制 | 关系 | 不冲突的理由 |
|---|---|---|
| `useAgentControl`（浏览器控制状态机） | **复用并扩展**：`useDeviceControl` 包一层，不改原文件 | 控制权语义同一份；设备层只加分级/审批/门禁 |
| `toolchain_probe`（Tauri 命令写法范例） | **写法范例**：async 命令 + tokio 子进程 + 超时 kill + 超时/失败返回 `unchecked`，绝不写成他态 | 探测是“查环境”，操控是“动桌面”，命令与状态各自独立 |
| MCP 授权状态机（`authorized` 无代码路径写入；`canCallService()` 全 false；沙箱只滴滴/麦当劳） | **权限门**：L3 涉及服务调用时，必须先过 MCP 授权状态机；未授权 → 明确拒绝 | 控制权（谁在操作）与授权（能调哪个服务）是两个正交的状态机；本批不写任何授权状态，不伪造 `authorized` |
| `approval_decide`（batch-9 lib.rs） | **审批事实源**：设备 L2/L3 的审批记录由它写入后端存储，设备命令执行前再验 | 审批是动作级门禁，控制权是会话级状态，两者叠加不互斥；接线点见 §5.2（lib.rs 侧需把审批写入设备命令可读的存储） |
| 浏览器控制模式（上一批） | **同一套设计语言**：控制条、任务卡片、控制权交接三态、顶部状态药丸 | 浏览器控制管 WebView 内，设备控制管 WebView 外；状态机同一份，目标范围不同 |
| `packs.execute`（core RPC） | **RPC 本身存在，断的是执行分支**。2026-11-29 受托一路核实：`methods.rs:346` 在 ASYNC_ONLY_METHODS 表里、分发到 packs_execute；断的只是 run_pack.py 无 image-design 分支与 registry 的 declared 状态。设备动作未来可走 pack 动作（如 `desktop-act` pack），由后端定；本批不假设它已可走 | 本批执行门禁是注入式 invoke，不依赖 `packs.execute`；未接线时设备控制保持 `not-wired`，不伪装 |
| 任务与心跳栏（上一批） | 定时任务的执行方之一：定时任务触发设备动作时，同样走 L0–L3 分级与审批 | 调度是展示层之外的事；定时任务本身不绕过审批 |

## 9. 集成点（只写设计稿，不改既有文件）

本次刻意**只新增文件**，不直接改 `CodingWorkspace.vue` /
`ModesView.vue` / `BrowserControlPanel.vue` 的已 staged 副本。
集成由宿主在合并时按以下点位接线：

1. **ModesView 右侧 rail**（三模式共用，与 `BrowserControlPanel`
   并列）：挂 `DeviceControlBar`（`backendWired` 先传 `false`，
   后端命令落地后再传 `true`）与 `AuditLedger`；`control-changed`
   事件接后端通知，`approval-decided` 事件接 `approval_decide`，
   `request-approval` 事件接审批卡弹出。Mallow 在 ModesView 里已有，
   控制条里的娃娃与 header 娃娃共用同一控制状态（都读
   `useDeviceControl` 的 `dollState`，即 `useAgentControl` 的映射）。
2. **CodingWorkspace**：工具链探测已接线后，设备控制的窗口管理
   可用于“激活微信开发者工具 / Android 模拟器窗口”——目标应用
   必须进 allowlist，且激活是 L1（可逆），关闭是 L2（需审批）。
3. **App 端**：`PhoneControlPanel` 挂在 App 的设置/权限页；权限
   状态由宿主经平台 API 实读后传入，面板不自报。
4. **审计台账存储**：前端台账条目 key 另起
   `marguerite.device.audit.v1`（本批不写存储逻辑，只给条目结构与
   校验函数）；后端台账由 `DeviceControlState` 的内存 vec 起步，
   持久化待定（写进 README）。

## 10. 遗留风险与下一步

1. **Rust 未编译。** 本批 Rust 代码只写了、没编译过；Windows 上须
   先 `cargo check` / `cargo test`（文件内含 `#[cfg(test)]` 单元测试：
   坐标校验、SendKeys 转义、审批验证、路径越界拒绝），再谈接线。
   PowerShell 脚本的引号与 .NET API 签名以 Windows 实测为准。
2. **真机验证待 Windows/macOS。** 窗口枚举、激活、点击落点、截图
   存盘、文件删改、PowerShell 超时 kill，均须在 Windows 本机实测；
   macOS 的无障碍权限（系统设置 → 隐私与安全性 → 辅助功能）与
   Windows 的管理员权限/UAC 行为各不相同，须分平台实测。
3. **无障碍权限需用户在系统设置里授予。** UIA/AX 定位层落地前，
   点击只能靠“窗口标题校验 + 新鲜截图坐标”，精度有限；不要在
   文档里把视觉点击写成精确操作。
4. **截图存证的存储与隐私边界。** 截图默认只存本地，保留期 30 天
   （待 Noah 定）；台账导出时截图只给本地路径，不打包进导出文件，
   除非用户明确勾选；清空台账必须同时清截图。
5. **i18n**：新组件文案目前是中文硬编码，与仓库现有组件（McpCatalog
   的已知缺口）同款技术债；待仓库级 i18n 补齐时一并抽 key，不在本批
   另起一套。
6. **仓库级验证待完整检出**：本批只在独立 harness 跑 vitest 与
   vue-tsc；`npm run typecheck`（含架构守卫）与全量门禁须在完整检出
   上跑。
7. **`approval_decide` 的接线点未合入。** 设备命令验审批所读的
   存储，须由 lib.rs 侧把 `approval_decide` 的批准写入同一存储
   （见 §5.2）；合入前，后端验审批会返回“审批存储未接线”，命令
   拒绝执行——这是故意的 fail-closed，不是 bug。
