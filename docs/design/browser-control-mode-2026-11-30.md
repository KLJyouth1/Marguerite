# 浏览器控制模式设计稿 — Marguerite 桌面端

- 日期：2026-11-30
- 状态：设计稿 + 新组件（staged，未推送，未接线）
- 灵感来源：Noah 发来的两张 Muse 产品截图（Chrome 里 Muse 扩展侧栏、
  Muse 桌面应用）。**只借鉴通用交互模式**（代理侧栏、任务卡片、控制权
  交接、顶部控制提示条、任务与心跳栏），**绝不复制 Muse 的图片、字体、
  代码、文案与商标**；Mallow 仍是 Marguerite 自己的原创角色
  （纯 SVG/CSS 圆形奶油色娃娃，`DollCompanion.vue`）。
- 对应实现（同批 staged，未改仓库既有文件）：
  `webui/src/composables/useAgentControl.ts`、
  `webui/src/components/marguerite/BrowserControlPanel.vue`、
  `WebAppTester.vue`、`TaskHeartbeatBar.vue`（测试见各 `*.test.ts`，
  说明见 `review/BROWSER-CONTROL-README.md`）。

## 0. 从截图里借鉴了什么（只借鉴模式）

### 截图 1 — Chrome 里的 Muse 扩展侧栏

| 截图里的通用模式 | Marguerite 的对应设计 |
|---|---|
| 顶部常驻提示条“已开始调试此浏览器”+“取消” | 顶部控制提示条：只要不在 `idle` 就常驻，显眼显示谁在控制，带“接管控制 / 停止”按钮（`BrowserControlPanel` 的 `control-strip`） |
| 右侧代理面板标题“Muse 正在 1 个标签页中运行” | 面板横幅：`Mallow 正在控制浏览器` / `你正在控制浏览器`，状态变化即刻可视化 |
| 任务卡片：标题 + 页面缩略图 +“打开标签页”按钮 | 任务卡片：标题 + 状态 + 详情 +（可选）进度条 +“打开标签页”按钮；无后端结果的任务标 `未接线`，不用缩略图冒充实况 |
| 标签页上的“点击接管控制权”提示 | 接管按钮常驻可见；接管是本地同步动作，点下即刻生效，不等待后端 |
| 底部任务行“浏览器 · 将指定 JSON 内容填入文… + 回复” | 任务卡片即任务的唯一事实来源；状态只来自 props/后端，不由前端编造 |

截图 1 还提供了一个反面教训：当时 is-a.dev 文件编辑器实际是空的
（占位文字 `Enter file contents here`），而侧栏里的任务叙述像是
“内容已填好”。**Marguerite 的规则是：只展示可验证的状态。**
任务卡片显示“进行中”不等于“已完成”；“已完成”只能由执行方
（后端命令 / runner）返回后才能写，见 §1.5 的诚实规则。

### 截图 2 — Muse 桌面应用

| 截图里的通用模式 | Marguerite 的对应设计 |
|---|---|
| 左侧图标导航 + 中间对话 + 右侧上下文栏 | 三栏布局沿用 ModesView 已有的结构；右侧上下文栏放 `TaskHeartbeatBar`，不另起一套导航 |
| 右侧栏“2 项预定任务”（标题 + 日期时间） | 预定任务列表：标题 + 预定时间 + 状态 +“立即运行” |
| 右侧栏“Heartbeat 每 30 分钟” | Heartbeat 区：间隔、上次运行、下次运行、节流后的“立即运行心跳”、暂停/恢复 |
| 右侧栏“今天”任务列表（标题 + 详情 + 时间，可勾选） | 今日任务列表：标题 + 详情 + 时间 + 完成切换（只发事件，不伪造执行） |
| 顶部浮动胶囊“浏览器 等待中 · github.com · 须采取行动 + 停止任务” | 控制提示条（§1.3）：运行中任务的常驻胶囊 + 停止按钮 |
| 右侧栏顶部角色头像 + 名字 +“核对提交” | Mallow 娃娃（`DollCompanion`，按控制状态换表情）+ 当前任务行；**不用 Muse 的角色形象** |

## 1. 内置浏览器控制模式

### 1.1 形态

Tauri WebView 内嵌浏览器 + 右侧 Mallow 代理侧栏。主区是内嵌的
web 内容，侧栏是 `BrowserControlPanel`：娃娃（状态可见）+ 控制横幅
+ 控制权交接按钮组 + 任务卡片列表。控制提示条在非 `idle` 时横跨
面板顶部常驻。

### 1.2 控制权状态机（前端本地，`useAgentControl.ts`）

状态：`idle` | `running` | `paused` | `user-control`。

```
idle --start--> running --pause--> paused --resume--> running
running/paused --take-control--> user-control --hand-back--> running（有任务）/ idle（无任务）
running/paused/user-control --stop--> idle（清空当前任务）
```

- 纯转换函数 `transitionControl(state, event, hadActiveTask)`：无 Vue
  依赖，可无组件单测；非法转换是空操作（`changed: false` + reason），
  不抛错、不改状态。
- `useAgentControl()`：响应式包装；`dollState` 映射
  （running→working、paused→thinking、user-control→listening、
  idle→idle）；`bannerText`；最近 50 条历史记录；`onChange` 回调
  （宿主借此通知后端）。
- **接管与停止是本地同步动作，永不等待后端。** 用户点“接管控制”
  或“停止任务”的瞬间，本地状态立即切换并可视化；宿主再通过
  `control-changed` 事件去通知后端，后端失败不影响“用户已接管”
  这一事实。这是安全底线，不是优化项。
- 重复接管幂等：已在 `user-control` 时再接管，状态不变。
- 交还不凭空恢复任务：接管前无进行中任务时，交还回到 `idle`。

### 1.3 控制权交接必须显眼

- 控制提示条（`control-strip`）：非 `idle` 时常驻，带呼吸圆点、
  横幅文案、“接管控制 / 停止”按钮。用户在任何位置都能一眼看到
  “谁在控制”，一键拿回。
- 按钮组常驻可见，不藏进菜单：开始控制 / 暂停 / 继续 / 接管控制 /
  交还给 Mallow / 停止任务，按状态显示其中相关的几个。
- 娃娃即状态指示：Mallow 的表情随控制状态变化（工作 / 思考 /
  倾听 / 待机），与横幅文案双通道表达同一状态。

### 1.4 任务卡片

`AgentTaskItem`：`id / title / detail? / status / progress?`。
状态 7 种：`queued / running / paused / done / failed / stopped /
not-wired`。状态只来自 props（宿主/后端），组件不推断、不升级：
没有后端结果的任务就是 `not-wired`，显示“未接线”，不写成进行中
或已完成。`progress` 只有 running/paused 的任务才有意义，未知为 null。

### 1.5 哪些是前端状态机、哪些需后端命令支撑

| 能力 | 归属 | 本批状态 |
|---|---|---|
| 控制权状态机、横幅、任务卡片渲染、Heartbeat 节流 | 前端本地 | ✅ 已实现（本批组件） |
| 真正打开/控制标签页、点击、输入、读取页面 | Tauri 后端命令（待实现，命名建议见下） | ❌ 未实现 |
| 测试执行（打开 web 应用、跑断言） | 后端命令或浏览器驱动 + runner 注入 | ❌ 未实现（占位状态机） |
| 预定任务 / Heartbeat 的实际调度与执行 | 后端/宿主调度器 | ❌ 未实现（本批只展示计划与上次运行时间） |

拟议的后端命令名（**仅命名，未实现、无任何 invoke 调用**）：
`browser_control_start` / `browser_control_stop` /
`browser_control_takeover` / `browser_control_handback` /
`browser_tab_open` / `webapp_test_run`。
实现时遵循 `toolchain_probe` 的诚实写法（见 §5）：invoke + 超时 +
返回体校验，失败一律显式表达，绝不把未知写成另一种状态。

### 1.6 诚实展示规则（不可违反）

1. `backendWired=false`（默认）时，面板第一眼就显示未接线说明；
   “开始控制”与“打开标签页”禁用并写明原因；绝不显示
   “已控制浏览器”之外的任何真实控制断言。
2. 不伪造“已控制浏览器”“测试已通过”状态；所有未接线能力明确 <!-- WALL-CLAIM-OK: 设计稿内部的范围表述，非实现覆盖率结论；实现完成度以 verify.sh 门禁实测为准 -->
   标为未接线；不声称已实测真浏览器（本批只在 jsdom harness 里测
   了状态机与渲染，未做真机验证）。
3. “进行中”≠“已完成”；“已完成”只能由执行方返回后才能写。
4. 后端失败时，本地已接管/已停止的状态不受影响；失败原因原样
   展示，不翻译成成功。

### 1.7 安全边界（后端实现时必须遵守）

- 用户接管/停止永远优先于任何进行中的 agent 动作；后端收到
  takeover/stop 后必须立即停手，不得“把当前步骤做完再停”。
- 控制期间 agent 不得在用户不知情时操作登录、支付、提交表单、
  修改密码类敏感动作；此类动作须经用户逐项确认（走审批卡片，
  与 ModesView 已有的审批流一致）。
- 控制范围限于用户明确指定的标签页/任务；不得静默控制其他
  标签页；每次开始控制都要在提示条写明当前目标。

## 2. Web 应用测试（`WebAppTester.vue`）

流程：打开 web 应用 → 按断言清单逐项检查 → 出报告。

- 断言 `WebAppAssertion`：`id / label / kind / expected?`，
  kind 为 `navigation / element / console / network / custom`。
- 结果 `AssertionResult`：`pending / passed / failed / skipped /
  not-run` + `actual? / message?`。
- 执行器是宿主注入的 `runner(assertions, targetUrl)`（`WebAppTestRunner`）。
  **未注入 runner = 未接线**：点“运行测试”只显示“测试执行器未接线”，
  报告为 null，断言全部保持 `not-run`，不产生任何通过/失败。
- 注入 runner 后才真正跑：返回结果经 `mapRunnerResults` 校验映射
  （未知 id 丢弃、非法状态降为 `not-run`、重复 id 取第一项）；
  `summarizeResults` 只数已映射的断言，`pending`/缺失的算未跑，
  绝不并入通过；runner 抛错时 runState 为 `error` 并原样显示错误，
  不编造报告。
- 报告：通过 / 失败 / 跳过 / 未跑计数 + 运行时间戳 + 结论句
  （有失败 →“有断言未通过，请先修复再重新运行”）。

与 CodingWorkspace 的关系：测试器是独立组件，不改
`CodingWorkspace.vue`（避免与并行一路的 iOS 开关改动冲突）。
集成点见 §6：CodingWorkspace 的 web 目标卡片内嵌 `WebAppTester`，
目标地址取当前 web 应用地址，runner 由宿主在后端命令
`webapp_test_run` 落地后注入。

## 3. 任务与心跳栏（`TaskHeartbeatBar.vue`）

三栏，复用截图 2 右侧上下文栏的通用模式：

1. **预定任务**：标题 + 预定时间 + 状态
   （`scheduled / running / done / missed / cancelled`）+“立即运行”
   （进行中的禁用）。只发 `run-task-now` 事件，不执行任务。
2. **Heartbeat**：间隔（默认 30 分钟）、上次运行（无则写“尚未运行过”，
   不编造）、下次运行、节流后的“立即运行心跳”、暂停/恢复。
   节流用 `shouldFireHeartbeat(lastRunAt, now, interval)`：
   未到间隔禁用按钮并显示剩余分钟；恰满间隔可点；时钟回拨不触发；
   间隔 ≤ 0 永不触发。组件接受 `nowMs` prop 以便确定性测试。
3. **今日任务**：标题 + 详情 + 时间 + 完成切换（发
   `toggle-today-task` 事件，状态只来自 props）。

本组件不调度、不执行任何任务。预定任务与 Heartbeat 的实际调度
与执行是后端/宿主调度器的事，落地前栏里只展示“计划 + 上次运行
时间”，不声称任务已跑过。

## 4. 三模式复用同一套设计语言

“代理侧栏 + 控制交接”是跨模式的共享语言，不是 coding 专属：

| 位置 | 侧栏内容 | 控制交接 |
|---|---|---|
| Video 模式 | Mallow（琥珀贝雷帽）+ 视频生成任务卡片 | 同一套状态机；生成中的镜头任务可接管/停止 |
| Coding 模式 | Mallow（薄荷耳机）+ 编码/测试任务卡片 + `WebAppTester` | 同一套状态机；web 应用测试任务可接管/停止 |
| Office 模式 | Mallow（墨蓝领结）+ 文档生成/导出任务卡片 | 同一套状态机；导出任务可接管/停止 |
| Home | Mallow（花朵发夹）+ `TaskHeartbeatBar` | 心跳与预定任务的查看与暂停 |

共享的是**结构与交互**（同一份 `useAgentControl`、同一组按钮、
同一条横幅、同一个娃娃状态映射），不是视觉：每模式仍用自己的
`tokens.ts` 配色、字体与圆角（video 琥珀 / coding 薄荷 /
office 墨蓝 / home 粉），accent 只用于交互元素（约 5% 占比纪律
不变）。`modeCssVars(mode)` 注入 CSS 变量，三件组件都这样做。

## 5. 与现有状态机的关系（不重复、不冲突）

| 现有机制 | 关系 | 不冲突的理由 |
|---|---|---|
| `toolchain_probe`（Tauri 命令 + `useToolchainProbe.ts`） | **写法范例**。本批的诚实规则（invoke+超时+校验、失败显式表达、未知不写成他态）直接复用它的模式；拟议的浏览器控制后端命令照此写 | 探测是“查环境”，控制是“动浏览器”，命令与状态各自独立；`useAgentControl` 不调用 `toolchain_probe` |
| `packs.execute`（core RPC，尚未实现） | **未来执行通道之一**。WebAppTester 的 runner 落地时可走 pack 动作（如 `webapp-test` pack）或直连 Tauri 命令，二选一由后端定；本批不假设它存在 | 本批 runner 是注入式接口，不依赖 `packs.execute`；它实现之前测试器保持 `not-wired`，不伪装 |
| MCP 授权状态机（`authorized` 只在类型里保留，无代码路径写入；`canCallService()` 全 false；沙箱只滴滴/麦当劳） | **权限门**。浏览器控制本身不授予任何服务调用权；控制期间 agent 要调某个 MCP 服务时，必须先过 MCP 授权状态机，未授权 → 明确拒绝并提示，不静默调用 | 控制权（谁在操作浏览器）与授权（能调哪个服务）是两个正交的状态机；本批不写任何授权状态，不伪造 `authorized` |
| ModesView 的审批流（Coding Run/Test、Office 导出先过审批卡片） | **同一条安全线**。浏览器控制里的敏感动作（提交、支付、登录）同样先过审批卡片 | 审批是动作级门禁，控制权是会话级状态，两者叠加不互斥 |
| `useVideoGeneration` / OfficeStudio 的 `useCapabilityPacks().run()` | 任务卡片的数据源之一：生成/导出任务完成后由宿主把真实状态推进任务卡片 | 任务卡片只展示、不执行；执行仍走各自原有通道 |

## 6. 集成点（只写设计稿，不改既有文件）

本次刻意**只新增文件**，不直接改 `CodingWorkspace.vue` /
`ModesView.vue` 的已 staged 副本，避免与并行一路的 iOS 开关
改动冲突。集成由宿主在合并时按以下点位接线：

1. **ModesView 右侧 rail**（三模式共用）：挂 `BrowserControlPanel`
   （`backendWired` 先传 `false`，后端命令落地后再传 `true`）
   与 `TaskHeartbeatBar`；`control-changed` 事件接后端通知；
   `open-tab` 事件接标签页打开。Mallow 在 ModesView 里已有，
   面板里的娃娃与 header 娃娃共用同一控制状态（都读
   `useAgentControl` 的 `dollState`）。
2. **CodingWorkspace 的 web 目标卡片内**：嵌 `WebAppTester`，
   `targetUrl` 取当前 web 应用地址，`assertions` 由宿主按项目生成，
   `runner` 待 `webapp_test_run` 落地后注入；落地前保持未接线展示。
3. **Home 模式**：`TaskHeartbeatBar` 为主，预定任务与 Heartbeat
   的数据由宿主从调度器/本地存储提供（`marguerite.modes.project.v1`
   同类 key，另起 `marguerite.tasks.v1`，本批不写存储逻辑）。

## 7. 遗留风险与下一步

1. **WebView 真实控制需 Tauri 后端命令，尚未实现。** 本批只有
   前端状态机；`backendWired` 默认 false。下一步：按 §1.5 的命令
   名实现后端 + capability allowlist + Windows 真机验证。
2. **测试执行器需后端或浏览器驱动，当前为 honest 占位状态机。**
   runner 注入前 `WebAppTester` 只能展示断言清单，不能跑。
3. **预定任务 / Heartbeat 无调度器。** 栏是展示层；调度、持久化、
   跨重启恢复都待后端/宿主实现。
4. **i18n**：三件组件的文案目前是中文硬编码，与仓库现有组件
   （如 McpCatalog 的已知缺口）同款技术债；待仓库级 i18n 补齐时
   一并抽 key，不在本批另起一套。
5. **仓库级验证待完整检出**：本批只在独立 harness 跑了 vitest
   49/49 与 vue-tsc 0 报错；`npm run typecheck`（含架构守卫）与
   全量门禁须在完整检出上跑。
6. **真机验证待 Windows**：真实浏览器控制、微信路径同类实测、
   `cargo check / cargo test` 均须在 Windows 本机做，VM 上无法验证。
