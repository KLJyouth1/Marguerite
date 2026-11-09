# WebUI 动作可寻址性全量普查与 Agent 命令契约

> 日期：2026-11-07。范围：`webui/src/views/**`、`components/chat/**`、`components/workbench/**`、`workbench/**`、`components/settings/**`、`components/setup/**`、`App.vue` 及其余全局组件。测试、临时目录、纯转发与静态/禁用元素按各分表口径排除。
>
> 证据边界：这是静态源码逐行普查，不是运行时全量点击测试。A 只表示存在真实 agent 工具实现与完整参数路径，不表示每个运行实例都放行，也不表示副作用已实测。全文未把前端 `rpc.call` 或网关方法存在直接当成 agent 已可调用。

## 三分类总表

| 范围 | A · 已可寻址 | F · 只存在于前端 | M · 完全缺失 | 合计 |
|---|---:|---:|---:|---:|
| views / settings / setup | 64 | 550 | 360 | 974 |
| Chat 面板 | 22 | 360 | 99 | 481 |
| Workbench 与全局组件 | 42 | 387 | 120 | 549 |
| **合计** | **128** | **1297** | **579** | **2004** |

三个数字是 **A=128、F=1297、M=579**；占比分别约 **6.39% / 64.72% / 28.89%**。它们描述当前静态覆盖，不是「模型可控制 2004 个按钮」的承诺。F 中大量草稿、焦点、滚动、指针和瞬时状态本来就不应进入工程命令；M 才是需要新增命令、适配或明确禁模的主要缺口。

### 分类定义与处置

| 类 | 严格定义 | 处置 |
|---|---|---|
| A · 已可寻址 | 能指到 ToolRegistry / 实际 agent 工具实现，且参数足以表达该动作 | 登记稳定命令与参数映射，复用真实执行器 |
| F · 只存在于前端 | 只改变路由、草稿、折叠、本地缓存、剪贴板、展示过滤或瞬时 UI | 项目语义迁入命令总线；视图语义走 UI bridge；瞬时状态不开放 |
| M · 完全缺失 | 有工程、后端、原生副作用或独立后端读取，但模型无完整命令 | RPC-only 加适配；无后端则新增；高风险或死按钮明确禁模/先接线 |

补充标签不改变三分类：**RPC-only** 表示后端已有方法但 agent 未直连；**UI-bridge 候选** 表示确需口语控制的纯视图语义。二者不另计入总数。

### 本轮交叉纠错的关键边界

- `AgentsView` 的刷新可由 Python `agents_list{}` 表达，AG-02 归 A。
- `MediaEditPanel` 的回滚可由 Rust `media action=rollback{project,version}` 表达，MEP-05 归 A。
- `CommandPalette` 的 `sessions.search{query,limit:12}` 可由 Python `sessions_list{limit} + session_search{query,limit:12}` 组合覆盖会话标题与消息全文，Workbench ID 154 归 A。
- `SessionInspectDrawer` 的「加载更早消息 / 重试历史加载」仍归 M：`sessions_history` 只有 `session_key,limit`，不能表达 `before,includeCanonical` 与真实订阅恢复，不能用近似读取冒充参数完备。
- 交叉审计同时执行升级与降级：kb/skill/fs/browser/window/cron 等真实工具补齐为 A；EH-19、ML-01/04、通用 blob 预览、精确坐标点击等假阳性降为 M，未装配的 MaterialSourcePicker 降为 F。


## 1. views / settings / setup

- 范围：`webui/src/views/**`（排除 `ChatView.vue` 与测试、临时 `.tmpdir`）、`webui/src/components/settings/**`、`webui/src/components/setup/**`（**存在**）。仅统计这些文件模板/脚本直接定义的动作；不进入被导入组件内部。共享定义只在源文件计一次；`v-for` 只计定义一次；同动作按钮与快捷键分开计并互注。
- 总数：**974** = **A 64 + F 550 + M 360**。范围内源文件 113，含动作文件 92、零动作文件 21。
- **ID 仅在所属组件/源文件作用域内唯一；跨组件请用 `file:line + ID` 定位。** 不同文件允许复用同一短 ID（如 CU/SS/SM），不视为不同动作合并。
- **A 已可寻址**：能指出 `ToolRegistry` / ACP `tools.invoke` / 实际 agent 工具路径，且参数完整。**F 只存在于前端**：路由、折叠、草稿、本地存储、纯展示状态。**M 完全缺失**：有前端 RPC 或原生副作用，但未暴露给 agent；前端 `rpc.call` 本身**不算** A。
- 入口缩写：钮=按钮/菜单项，键=快捷键，输=文本/数值输入，选=select/checkbox/radio，表=form submit，件=文件选择，拖=拖拽/指针，链=链接，折=details/折叠，布=画布。
- 处置：复用=可复用 agent 工具；新增=需注册 agent 命令/适配器；前端=前端状态不入工程；禁模=不应给模型直接控制。危险/幂等/撤销：低中高；是=幂等，否=非幂等，条=条件幂等；可=可撤销，无=不可撤销，—=只读或无需撤销。
- A 的注册证据总线：`core/src/tools/builtin.rs:140-177,2429-2493`（内建工具）、`core/src/orchestration/mod.rs:642-688`（主 Orchestrator 真实装配）、`core/src/cli/program.rs:1692-1704`（ACP 注册表）、`core/src/serve/acp/session.rs:260-309`（`tools.invoke {name,args}` 执行），以及 `pyengine/src/opensquilla/gateway/boot.py:3004-3046,3172-3184,3295-3304,3338-3342`（Python 生产注入）。这些装配面不自动合并；仅前端网关清单 `core/src/gateway/protocol.rs` 不作为 A 证据。

### views

#### webui/src/views/AgentsView.vue（A/F/M=1/20/4）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| AG-01 打开供应商设置 | 钮 L17 | `openSettingsSurface→router.push('/settings/provider')` | F | 前端 | 低·是·— |
| AG-02 刷新智能体 | 钮 L22 | `loadData→useAgentsData：agents.list{}`；Python ToolRegistry `agents_list{}`（`agents.py:68-81`） | A | 复用 | 低·是·— |
| AG-03 编辑新 ID | 输 L55 | `newId` 草稿 | F | 前端 | 低·是·— |
| AG-04 编辑新名称 | 输 L59 | `newName` 草稿 | F | 前端 | 低·是·— |
| AG-05 创建智能体 | 表 L52 | `onInlineAdd→agents.create{id,name?}`；agent 未暴露 | M | 新增 | 中·否·无 |
| AG-06 查看详情 | 钮 L102 | `openDrawer('view',id)` | F | 前端 | 低·是·— |
| AG-07 打开会话 | 钮 L109 | `openChat(id)→router /chat?session=agent:<id>:webchat:<rand>` | F | 前端 | 低·否·— |
| AG-08 复制内置智能体 | 钮 L117,244 | `customizeFromBuiltin(id)` 预填草稿 | F | 前端 | 低·是·— |
| AG-09 进入编辑 | 钮 L126,248 | `openDrawer('edit',id)/enterEditMode` | F | 前端 | 低·是·— |
| AG-10 删除智能体 | 钮 L135 | `deleteAgent→confirmModal→agents.delete{id}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| AG-11 关闭抽屉 | 钮 L170,182,242 | `requestCloseDrawer` | F | 前端 | 低·是·可 |
| AG-12 名称 | 输 L196 | `form.name` 草稿 | F | 前端 | 低·是·— |
| AG-13 描述 | 输 L200 | `form.description` 草稿 | F | 前端 | 低·是·— |
| AG-14 工具列表 | 输 L208 | `toolsInput` 草稿 | F | 前端 | 低·是·— |
| AG-15 技能列表 | 输 L212 | `skillsInput` 草稿 | F | 前端 | 低·是·— |
| AG-16 系统提示词 | 输 L216 | `form.system_prompt` 草稿 | F | 前端 | 低·是·— |
| AG-17 工作区 | 输 L220 | `form.workspace` 草稿 | F | 前端 | 低·是·— |
| AG-18 agentDir | 输 L224 | `form.agentDir` 草稿 | F | 前端 | 低·是·— |
| AG-19 启用 | 选 L227 | `form.enabled` 草稿 | F | 前端 | 低·是·— |
| AG-20 单条重读 | 钮 L243 | `refreshAgentFromGateway→agents.get{id}`；agent 未暴露 | M | 新增 | 低·是·— |
| AG-21 取消编辑 | 钮 L251 | `onCancelEdit` | F | 前端 | 低·是·可 |
| AG-22 保存 | 钮 L252 | `onSave→buildSavePayload→agents.update{...}`；agent 未暴露 | M | 新增 | 中·条·无 |
| AG-23 确认删除/放弃 | 钮 L277 | `onConfirmPrimary→confirmResolve(true)` | F | 前端 | 高·是·— |
| AG-24 取消确认 | 钮 L278 | `cancelConfirm→confirmResolve(false)` | F | 前端 | 低·是·可 |
| AG-25 高级能力折叠 | 折 L204 | 原生 `details` | F | 前端 | 低·是·可 |

#### webui/src/views/AppControlView.vue（A/F/M=0/11/3）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| AC-01 刷新元素 | 钮 L9 | `refresh→listInteractiveElements` DOM | F | 前端 | 低·是·— |
| AC-02 复制清单 | 钮 L12 | `copyInventory→clipboard` | F | 前端 | 低·是·— |
| AC-03 过滤元素 | 输 L28 | `filter` 本地过滤 | F | 前端 | 低·是·— |
| AC-04 查看元素详情 | 钮 L54 | `select(el)` | F | 前端 | 低·是·— |
| AC-05 点击页面元素 | 钮 L55,77 | `doClick→clickTarget(selector)`；可触发任意工程动作，无 agent 命令 | M | 禁模 | 高·否·无 |
| AC-06 读取元素 | 钮 L78 | `doRead→readTarget(selector)` DOM | F | 前端 | 低·是·— |
| AC-07 填值内容 | 输 L81 | `fillValue` 草稿 | F | 前端 | 低·是·— |
| AC-08 填入元素值 | 钮 L82 | `doFill→fillTarget(selector,value)`；无 agent 命令 | M | 禁模 | 高·否·无 |
| AC-09 按键值 | 输 L89 | `keyValue` 草稿 | F | 前端 | 低·是·— |
| AC-10 Ctrl 修饰 | 选 L90 | `keyCtrl` 草稿 | F | 前端 | 低·是·— |
| AC-11 发送按键 | 钮 L91 | `doPress→pressKey(key,ctrl?['ctrl']:[])`；无 agent 命令 | M | 禁模 | 高·否·无 |
| AC-12 全路由巡检 | 钮 L101 | `startScan→scanRoutes(router)` DOM/路由 | F | 前端 | 中·否·— |
| AC-13 复制巡检 | 钮 L118 | `copyScan→clipboard` | F | 前端 | 低·是·— |
| AC-14 清空动作日志 | 钮 L159 | `actionLog.splice(0)` | F | 前端 | 低·是·可 |

#### webui/src/views/ArtifactsView.vue（A/F/M=4/1/0）
| ID·动作 | 入口·位置 | 调用链→实际 agent 工具（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| AR-01 刷新产物 | 钮 L10 | `reload→fetchPage`；ToolRegistry `artifacts action=list {allSessions:true,limit:50}`（`workbench.rs:172-189`） | A | 复用 | 低·是·— |
| AR-02 产物详情 | 钮 L35 | `details`；`artifacts action=get {id}`（`:191-204`） | A | 复用 | 低·是·— |
| AR-03 系统打开产物 | 钮 L36 | `open`；`artifacts action=open {id}`（`:256-285`） | A | 复用 | 中·否·无 |
| AR-04 复制路径 | 钮 L39 | `copyPath→copyTextWithFallback` | F | 前端 | 低·是·— |
| AR-05 加载更多 | 钮 L48 | `loadMore`；`artifacts action=list {allSessions:true,limit:50,cursor}` | A | 复用 | 低·是·— |

#### webui/src/views/BrainView.vue（A/F/M=0/0/4）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| BR-01 执行 PSI 循环 | 钮 L71 | `runPsiCycle→brain.psi_cycle{input}`；agent 未暴露 | M | 新增 | 中·否·无 |
| BR-02 刷新大脑 | 钮 L72 | `refresh→brain.status/pages.list/kb.graph.view{}`；agent 未暴露 | M | 新增 | 低·是·— |
| BR-03 设置昼夜 | 钮 L74,75 | `setCircadian→brain.set_circadian{phase:day\|night}`；agent 未暴露 | M | 新增 | 中·是·可 |
| BR-04 正/负交互 | 钮 L76,77 | `interact→brain.interact{positive}`；agent 未暴露 | M | 新增 | 中·否·无 |

#### webui/src/views/BrowserCockpitView.vue（A/F/M=10/6/2）
| ID·动作 | 入口·位置 | 调用链→后端/实际 agent 工具（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| BC-01 专注模式 | 钮 L10 | `focusMode` 本地 | F | 前端 | 低·是·可 |
| BC-02 探测浏览器 | 钮 L19 | `loadStatus→browser.status{}`；仅前端 RPC | M | 新增 | 低·是·— |
| BC-03 关闭会话 | 钮 L22 | `closeSession`；agent `browser action=close`（`browser.rs:64-127`）；既有 CDP 会话须映射 `browser_id=sessionId`；截图须 `out`，evaluate 须 `js`，close 必须带 `browser_id` | A | 复用 | 中·是·无 |
| BC-04 编辑 URL | 输 L33 | `url` 草稿 | F | 前端 | 低·是·— |
| BC-05 导航 | 钮 L34 | `navigate`；agent `browser action=open {url}`（复用会话）；既有 CDP 会话须映射 `browser_id=sessionId`；截图须 `out`，evaluate 须 `js`，close 必须带 `browser_id` | A | 复用 | 中·否·无 |
| BC-06 打开页面 | 钮 L35 | `openPage`；agent `browser action=open {url}` | A | 复用 | 中·否·无 |
| BC-07 Enter 打开页面 | 键 L33 | 同 BC-06（按钮↔快捷键） | A | 复用 | 中·否·无 |
| BC-08 截图坐标点击 | 布 L42 | `onShotClick→browser.click{sessionId,x,y}`；agent 无同参数工具路径 | M | 新增 | 高·否·无 |
| BC-09 刷新截图 | 钮 L48 | `refreshShot`；agent `browser action=screenshot {out}`（`browser_actions.rs:147-163`）；既有 CDP 会话须映射 `browser_id=sessionId`；截图须 `out`，evaluate 须 `js`，close 必须带 `browser_id` | A | 复用 | 低·是·— |
| BC-10 DOM 快照 | 钮 L49 | `dumpDom`；agent `browser action=evaluate {js:document.documentElement.outerHTML...}`（`:90-107`）；既有 CDP 会话须映射 `browser_id=sessionId`；截图须 `out`，evaluate 须 `js`，close 必须带 `browser_id` | A | 复用 | 低·是·— |
| BC-11 JS 表达式 | 输 L57 | `expression` 草稿 | F | 前端 | 低·是·— |
| BC-12 执行 JS | 钮 L58 | `evaluate`；agent `browser action=evaluate {js:expression}`；既有 CDP 会话须映射 `browser_id=sessionId`；截图须 `out`，evaluate 须 `js`，close 必须带 `browser_id` | A | 复用 | 高·否·无 |
| BC-13 读取 a11y | 钮 L63 | `a11y`；agent `browser action=a11y {}`（`:165-182`）；既有 CDP 会话须映射 `browser_id=sessionId`；截图须 `out`，evaluate 须 `js`，close 必须带 `browser_id` | A | 复用 | 低·是·— |
| BC-14 采集网络 | 钮 L74 | `captureNetwork`；agent `browser action=evaluate {js:NETWORK_EXPR}`；既有 CDP 会话须映射 `browser_id=sessionId`；截图须 `out`，evaluate 须 `js`，close 必须带 `browser_id` | A | 复用 | 低·是·— |
| BC-15 清空网络 | 钮 L75 | `clearNetwork`；agent `browser action=evaluate {js:performance.clearResourceTimings()}`；既有 CDP 会话须映射 `browser_id=sessionId`；截图须 `out`，evaluate 须 `js`，close 必须带 `browser_id` | A | 复用 | 中·否·无 |
| BC-16 iframe URL | 输 L95 | `iframeUrl` 草稿 | F | 前端 | 低·是·— |
| BC-17 Enter 加载 iframe | 键 L95 | `goIframe` 本地 | F | 前端 | 中·否·无 |
| BC-18 加载 iframe | 钮 L96 | 同 BC-17（按钮↔快捷键） | F | 前端 | 中·否·无 |

#### webui/src/views/CapabilitiesHubView.vue（A/F/M=0/2/2）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| CH-01 刷新能力 | 钮 L12 | `load→plans.capabilities/capabilities.groups{}`；agent 未暴露 | M | 新增 | 低·是·— |
| CH-02 agent 自检 | 钮 L37 | `runSelfcheck→agent.selfcheck{}`；仅前端 RPC | M | 新增 | 低·是·— |
| CH-03 展开能力组 | 钮 L49 | `toggleGroup(id)` | F | 前端 | 低·是·可 |
| CH-04 打开能力分区 | 链 L84 | `RouterLink :to=s.href`（v-for 一次） | F | 前端 | 低·是·— |

#### webui/src/views/ChannelsView.vue（A/F/M=0/14/5）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| CV-01 刷新渠道 | 钮 L12,26 | `manualRefresh→channels.status{} + channels.pairings{name}`；agent 未暴露 | M | 新增 | 低·是·— |
| CV-02 返回渠道列表 | 钮 L56 | `requestLeaveDetail`（脏稿守卫） | F | 前端 | 低·是·可 |
| CV-03 复制 Bot ID | 钮 L87 | `copyBotId→clipboard` | F | 前端 | 低·是·— |
| CV-04 探测渠道 | 钮 L98,331 | `probeChannel→channels.probe{name}`；agent 未暴露 | M | 新增 | 中·否·— |
| CV-05 重启渠道 | 钮 L107,338 | `restartChannel→channels.restart{name}`；agent 未暴露 | M | 新增 | 高·否·无 |
| CV-06 启停渠道 | 钮 L112,324 | `toggleChannel→onboarding.channel.enable/disable{name}`；agent 未暴露 | M | 新增 | 高·是·可 |
| CV-07 删除渠道 | 钮 L115 | `removeChannel→onboarding.channel.remove{name}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| CV-08 进入配置编辑 | 钮 L126,190 | `enterEdit→editor.open(name)` | F | 前端 | 低·是·— |
| CV-09 跳转详情分区 | 钮 L172 | `goToSection(section)→scrollToSection` | F | 前端 | 低·是·— |
| CV-10 关闭无效深链 | 钮 L255 | `leaveDetail` | F | 前端 | 低·是·— |
| CV-11 点击渠道卡 | 钮 L295 | `openChannel(ch)` | F | 前端 | 低·是·— |
| CV-12 Enter 打开渠道卡 | 键 L296 | 同 CV-11（按钮↔快捷键） | F | 前端 | 低·是·— |
| CV-13 Space 打开渠道卡 | 键 L297 | 同 CV-11（按钮↔快捷键） | F | 前端 | 低·是·— |
| CV-14 新建渠道 | 钮 L408 | `openChannelCompose` | F | 前端 | 低·是·— |
| CV-15 按类型新建 | 钮 L419 | `openComposeWithType(type)`（v-for 一次） | F | 前端 | 低·是·— |
| CV-16 重选渠道类型 | 选 L455 | `requestComposeRepick`（脏稿守卫） | F | 前端 | 低·是·可 |
| CV-17 Esc 退出编辑/新建 | 键 L688-712 | `onDocumentKeydown`：先 blur，再 `requestExitCompose/Edit` | F | 前端 | 低·是·可 |
| CV-18 滚动高亮分区 | 拖 L1417 | `onSpyScroll` 只更新活动 tab | F | 前端 | 低·是·— |
| CV-19 技术详情折叠 | 折 L224 | 原生 `details` | F | 前端 | 低·是·可 |

#### webui/src/views/ComputerUseView.vue（A/F/M=6/20/5）
| ID·动作 | 入口·位置 | 调用链→后端/实际 agent 工具（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| CU-01 清空输出 | 钮 L9 | `clearOutput` 本地 | F | 前端 | 低·是·可 |
| CU-02 选择 computer_use 动作 | 选 L19 | `action=a.id`（v-for 一次） | F | 前端 | 低·是·— |
| CU-03 X 坐标 | 输 L41 | `x` 草稿 | F | 前端 | 低·是·— |
| CU-04 Y 坐标 | 输 L43 | `y` 草稿 | F | 前端 | 低·是·— |
| CU-05 横向滚动量 | 输 L47 | `dx` 草稿 | F | 前端 | 低·是·— |
| CU-06 纵向滚动量 | 输 L49 | `dy` 草稿 | F | 前端 | 低·是·— |
| CU-07 输入文本 | 输 L53 | `text` 草稿 | F | 前端 | 低·是·— |
| CU-08 按键 | 输 L63 | `key` 草稿 | F | 前端 | 低·是·— |
| CU-09 定位描述 | 输 L76 | `description` 草稿 | F | 前端 | 低·是·— |
| CU-10 视觉定位开关 | 选 L86 | `vision` 草稿 | F | 前端 | 低·是·— |
| CU-11 自动点击 | 选 L90 | `autoClick` 草稿 | F | 前端 | 高·是·— |
| CU-12 分块定位 | 选 L94 | `patchGrounding` 草稿 | F | 前端 | 低·是·— |
| CU-13 采集模式 | 选 L101 | `mode` 草稿 | F | 前端 | 低·是·— |
| CU-14 最大边长 | 输 L109 | `maxEdge` 草稿 | F | 前端 | 低·是·— |
| CU-15 执行 computer_use | 钮 L119 | `execute→buildComputerUseParams`；ToolRegistry `computer_use {action,x,y,dx,dy,text,key,description,auto_click,patch_grounding,mode,max_edge}`（`computer_use.rs:2429-2489`） | A | 复用 | 高·否·无 |
| CU-16 deskAppKind | 输 L172 | 草稿 | F | 前端 | 低·是·— |
| CU-17 deskWindow | 输 L173 | 草稿 | F | 前端 | 低·是·— |
| CU-18 deskActionKind | 输 L174 | 草稿 | F | 前端 | 低·是·— |
| CU-19 deskParams | 输 L175 | 草稿 | F | 前端 | 低·是·— |
| CU-20 deskSession | 输 L176 | 草稿 | F | 前端 | 低·是·— |
| CU-21 二次确认 | 选 L179 | `deskApproved` 草稿 | F | 前端 | 高·是·— |
| CU-22 desktop.list_apps | 钮 L183 | 前端 RPC `{}`；agent 未暴露同名工具 | M | 新增 | 低·是·— |
| CU-23 desktop.launch | 钮 L184 | ToolRegistry `desktop_launch {app_kind,window?}`（`:2268-2282`） | A | 复用 | 高·否·无 |
| CU-24 desktop.attach | 钮 L185 | ToolRegistry `desktop_attach {window?}`（`:2284-2314`） | A | 复用 | 中·是·无 |
| CU-25 desktop.windows | 钮 L186 | ToolRegistry `computer_use action=window_list {}` | A | 复用 | 低·是·— |
| CU-26 desktop.a11y | 钮 L187 | ToolRegistry `desktop_action {action:{kind:'snapshot',params:{}} ,window?}`（`:2316-2419`）；`desktop_action.action` 为 UiAction JSON 字符串 | A | 复用 | 低·是·— |
| CU-27 desktop.action | 钮 L188 | ToolRegistry `desktop_action {action:{kind,params},window?,approved,session_key?}`；`desktop_action.action` 为 UiAction JSON 字符串 | A | 复用 | 高·否·无 |
| CU-28 desktop.snapshots | 钮 L189 | 前端 RPC `{session_key?}`；agent 未暴露审计快照工具 | M | 新增 | 低·是·— |
| CU-29 desktop.stop | 钮 L190 | 前端 RPC `{}`；agent 未暴露急停工具 | M | 禁模 | 高·是·无 |
| CU-30 automation.set on | 钮 L191 | 前端 RPC `{enabled:true}`；agent 未暴露总开关 | M | 禁模 | 高·是·可 |
| CU-31 automation.set off | 钮 L192 | 前端 RPC `{enabled:false}`；agent 未暴露总开关 | M | 禁模 | 高·是·可 |

#### webui/src/views/ControlCenterView.vue（A/F/M=0/0/3）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| CC-01 显示任务球 | 钮 L383 | `showTaskBall→taskBall.show{}`；agent 未暴露 | M | 新增 | 中·是·无 |
| CC-02 刷新中枢 | 钮 L384 | `refresh→mode.spec/mode.stage/cache.status/plans.capabilities/status{}`；agent 未暴露 | M | 新增 | 低·是·— |
| CC-03 切换运行模式 | 钮 L401 | `switchMode→switchActiveMode→mode.switch{kind}`（v-for 一次）；agent 未暴露 | M | 新增 | 高·是·可 |

#### webui/src/views/ConversationFloatView.vue（A/F/M=1/3/3）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| CF-01 关闭浮窗 | 钮 L12 | `onClose→Tauri currentWindow.close/window.close`；原生窗口操作，非 RPC；agent 可用 `window_manage{action:"list"} → {action:"close",title}` | A | 复用 | 中·是·无 |
| CF-02 新任务标题 | 输 L33 | `newTitle` 草稿 | F | 前端 | 低·是·— |
| CF-03 新任务提示词 | 输 L43 | `newPrompt` 草稿 | F | 前端 | 低·是·— |
| CF-04 创建任务 | 表 L25 | `onCreateTask→taskBall.createTask{title,prompt}`；agent 未暴露 | M | 新增 | 中·否·无 |
| CF-05 对话草稿 | 输 L97 | `draft` 草稿 | F | 前端 | 低·是·— |
| CF-06 发送消息 | 表 L96 | `onSend→chat.send{sessionKey,message,clientRequestId,clientMessageId,queueMode:'followup'}`；agent 未暴露 | M | 新增 | 中·否·无 |
| CF-07 Enter 发送 | 键 L105 | 同 CF-06（表单↔快捷键；Shift+Enter/IME 排除） | M | 新增 | 中·否·无 |

#### webui/src/views/CronView.vue（A/F/M=2/11/1）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| CR-01 搜索自动化 | 输 L11 | `cronJobs.searchText` 本地过滤 | F | 前端 | 低·是·— |
| CR-02 刷新自动化 | 钮 L13 | `refreshCron→cron.list{}`；agent 可用 `cron{action:"list"}` | A | 复用 | 低·是·— |
| CR-03 批量模式 | 钮 L16 | `toggleBulkMode` | F | 前端 | 低·是·可 |
| CR-04 打开总览 | 钮 L19 | `overviewOpen=true` | F | 前端 | 低·是·可 |
| CR-05 打开模板库 | 钮 L21 | `openTemplateGallery` | F | 前端 | 低·是·可 |
| CR-06 新建自动化 | 钮 L24,45 | `cronForm.openPanel(null)` | F | 前端 | 低·是·— |
| CR-07 关闭总览 | 钮 L49,57 | `overviewOpen=false` | F | 前端 | 低·是·可 |
| CR-08 定位即将运行任务 | 钮 L70 | `onHorizonClick(id)` | F | 前端 | 低·是·— |
| CR-09 全选可见 | 钮 L78 | `selectAllVisible` | F | 前端 | 低·是·可 |
| CR-10 清空选择 | 钮 L79 | `clearBulkSelection` | F | 前端 | 低·是·可 |
| CR-11 批量启停 | 钮 L81,84 | `bulkSetEnabled→逐条 cron.update{id,enabled}`；agent 未暴露 | M | 新增 | 高·是·可 |
| CR-12 批量删除 | 钮 L87 | `bulkDeleteSelected→逐条 cron.remove{id}`；agent 可用 `cron{action:"remove",job_id:id}`；批量逐项调用 | A | 复用 | 高·否·无 |
| CR-13 关闭模板库 | 钮 L138,146 | `templateGalleryOpen=false` | F | 前端 | 低·是·可 |
| CR-14 使用模板 | 钮 L155 | `useAutomationTemplate→cronForm.openPanel(null,template)`（v-for 一次） | F | 前端 | 低·是·— |

#### webui/src/views/EngineHealthView.vue（A/F/M=1/19/19）
| ID·动作 | 入口·位置 | 调用链→后端/实际 agent 工具（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| EH-01 全面刷新 | 钮 L9 | `loadAll→runtime.status/models.profiles.list/plans.capabilities/mcp.servers.list/long_running.list/health{}`；agent 未暴露 | M | 新增 | 低·是·— |
| EH-02 DeepSeek messages | 输 L72 | `deepseekMessages` 草稿 | F | 前端 | 低·是·— |
| EH-03 DeepSeek render | 钮 L74 | `deepseekOp→model.deepseek.render{messages}`；agent 未暴露 | M | 新增 | 低·是·— |
| EH-04 DeepSeek raw | 输 L76 | `deepseekRaw` 草稿 | F | 前端 | 低·是·— |
| EH-05 DeepSeek parse | 钮 L78 | `deepseekOp→model.deepseek.parse{raw}`；agent 未暴露 | M | 新增 | 低·是·— |
| EH-06 token 预算 | 输 L87 | `budgetTokensCap` 草稿 | F | 前端 | 低·是·— |
| EH-07 USD 预算 | 输 L88 | `budgetUsdCap` 草稿 | F | 前端 | 低·是·— |
| EH-08 读取会话预算 | 钮 L89 | `sessionBudgetOp→session.budget.get{}`；agent 未暴露 | M | 新增 | 低·是·— |
| EH-09 设置会话预算 | 钮 L90 | `sessionBudgetOp→session.budget.set{tokens_cap?,usd_cap?}`；agent 未暴露 | M | 新增 | 中·是·可 |
| EH-10 registry.register | 钮 L99 | `registryOp→registry.register{}`；agent 未暴露 | M | 新增 | 中·否·无 |
| EH-11 registry.unregister | 钮 L100 | `registryOp→registry.unregister{}`；agent 未暴露 | M | 新增 | 高·否·无 |
| EH-12 registry.status | 钮 L101 | `registryOp→registry.status{}`；agent 未暴露 | M | 新增 | 低·是·— |
| EH-13 合约会话键 | 输 L110 | `contractSession` 草稿 | F | 前端 | 低·是·— |
| EH-14 合约报告 | 钮 L111 | `loadContractReport→prompt.contract.report{session,limit:10}`；agent 未暴露 | M | 新增 | 低·是·— |
| EH-15 设主模型 | 钮 L157 | `setActive→models.profiles.set_active{id}`；agent 未暴露 | M | 新增 | 高·是·可 |
| EH-16 设 Copilot | 钮 L158 | `setCopilot→models.profiles.set_copilot{id}`；agent 未暴露 | M | 新增 | 中·是·可 |
| EH-17 删除模型档案 | 钮 L159 | `removeModel→models.profiles.remove{id}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| EH-18 禁用 Copilot | 钮 L165 | `setCopilot('')→models.profiles.set_copilot{id:null}`；agent 未暴露 | M | 新增 | 中·是·可 |
| EH-19 打开模型配置 | 钮 L166 | `openModelConfig→models.config_path{}→ToolRegistry artifacts action=open {path}`（`workbench.rs:256-285`）；需先读 `models.config_path`，且 `artifacts.open` 不能自动得到未登记 path | M | 新增 | 中·否·无 |
| EH-20 新模型 ID | 输 L171 | `newModel.id` 草稿 | F | 前端 | 低·是·— |
| EH-21 provider | 选 L172 | `newModel.provider` 草稿 | F | 前端 | 低·是·— |
| EH-22 model | 输 L179 | `newModel.model` 草稿 | F | 前端 | 低·是·— |
| EH-23 baseUrl | 输 L180 | `newModel.baseUrl` 草稿 | F | 前端 | 低·是·— |
| EH-24 kind | 选 L181 | `newModel.kind` 草稿 | F | 前端 | 低·是·— |
| EH-25 添加模型 | 钮 L186 | `addModel→models.profiles.add{id,provider,model,baseUrl,label,kind,catalogId?,weightsPresent,runtimeSupports,requireGate,force?}`；agent 未暴露 | M | 新增 | 高·否·无 |
| EH-26 权重就位 | 选 L189 | `newModel.weightsPresent` 草稿 | F | 前端 | 低·是·— |
| EH-27 运行时支持 | 选 L190 | `newModel.runtimeSupports` 草稿 | F | 前端 | 低·是·— |
| EH-28 需要 gate | 选 L191 | `newModel.requireGate` 草稿 | F | 前端 | 低·是·— |
| EH-29 强制跳过 gate | 选 L192 | `newModel.force` 草稿 | F | 前端 | 高·是·— |
| EH-30 catalogId | 输 L193 | `newModel.catalogId` 草稿 | F | 前端 | 低·是·— |
| EH-31 探测 MCP | 钮 L231 | `probeMcp→mcp.servers.probe{name}`；agent 未暴露 | M | 新增 | 中·否·— |
| EH-32 删除 MCP | 钮 L232 | `removeMcp→mcp.servers.remove{name}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| EH-33 MCP 名称 | 输 L242 | `newMcp.name` 草稿 | F | 前端 | 低·是·— |
| EH-34 MCP URL | 输 L243 | `newMcp.url` 草稿 | F | 前端 | 低·是·— |
| EH-35 MCP command | 输 L244 | `newMcp.command` 草稿 | F | 前端 | 低·是·— |
| EH-36 添加 MCP | 钮 L245 | `addMcp→mcp.servers.add{name,url,command}`；agent 未暴露 | M | 新增 | 高·否·无 |
| EH-37 切换模式 | 钮 L301 | `switchMode→switchActiveMode→mode.switch{kind}`（v-for 一次）；agent 未暴露 | M | 新增 | 高·是·可 |
| EH-38 诊断失败折叠 | 折 L58 | 原生 `details` | F | 前端 | 低·是·可 |
| EH-39 打开运行时下载链接 | 链 L209 | `firstUrl(r.download)` 外链，非 RPC（v-for 一次）；agent 可用 `browser{action:"open",url}` | A | 复用 | 低·是·— |

#### webui/src/views/EvolveView.vue（A/F/M=0/2/9）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| EV-01 刷新 | 钮 L186 | `refresh→selfevolve.history/status/signals + evolve.history`；agent 未暴露 | M | 新增 | 低·是·— |
| EV-02 扫描并登记提案 | 钮 L219 | `sweep→selfevolve.sweep{limit:200}`；agent 未暴露 | M | 新增 | 中·否·无 |
| EV-03 只读分析 | 钮 L220 | `analyze→selfevolve.analyze{limit:200}`；agent 未暴露 | M | 新增 | 低·是·— |
| EV-04 回滚 | 钮 L221 | `rollback→selfevolve.rollback{reason}`；agent 未暴露 | M | 禁模 | 高·否·可 |
| EV-05 baseline JSON | 输 L229 | `cycleBaselineJson` 草稿 | F | 前端 | 低·是·— |
| EV-06 candidate JSON | 输 L230 | `cycleCandidateJson` 草稿 | F | 前端 | 低·是·— |
| EV-07 完整 cycle | 钮 L231 | `runCycle→selfevolve.cycle{baseline,candidate?}`；agent 未暴露 | M | 新增 | 高·否·无 |
| EV-08 批准提案 | 钮 L255 | `approve→selfevolve.approve{version}`（v-for 一次）；agent 未暴露 | M | 新增 | 高·是·可 |
| EV-09 拒绝提案 | 钮 L256 | `reject→selfevolve.reject{version,reason}`；agent 未暴露 | M | 新增 | 高·是·可 |
| EV-10 推进 canary | 钮 L274 | `toCanary→selfevolve.promote{version,stage:'canary'}`；agent 未暴露 | M | 新增 | 高·否·可 |
| EV-11 推进 live | 钮 L292 | `toLive→selfevolve.promote{version,stage:'live'}`；agent 未暴露 | M | 禁模 | 高·否·可 |

#### webui/src/views/ExpertCenterView.vue（A/F/M=1/12/12）
| ID·动作 | 入口·位置 | 调用链→后端/实际 agent 工具（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| EX-01 全量刷新 | 钮 L9,88 | `loadAll→experts.list/agents.list/mode.spec/mode.swarm.get/memory.behavior.summary/agent.profile.auto/team.compositions.list`；agent 未暴露整包命令 | M | 新增 | 低·是·— |
| EX-02 主智能体对话 | 钮 L54 | `startMainChat→router /chat/new?agent=main` | F | 前端 | 低·是·— |
| EX-03 人格卡折叠 | 钮 L60 | `personaOpen` | F | 前端 | 低·是·可 |
| EX-04 管理智能体 | 钮 L62 | `openAgents→router /agents` | F | 前端 | 低·是·— |
| EX-05 shards | 输 L130 | `swarmShards` 草稿 | F | 前端 | 低·是·— |
| EX-06 subExperts | 输 L134 | `swarmSubExperts` 草稿 | F | 前端 | 低·是·— |
| EX-07 保存编队 | 钮 L136 | `saveSwarm→mode.swarm.set{maxSwarmShards,maxSubExperts}`；agent 未暴露 | M | 新增 | 高·是·可 |
| EX-08 重置编队 | 钮 L137 | `resetSwarm→confirm→mode.swarm.set{0,0}`；agent 未暴露 | M | 新增 | 高·是·可 |
| EX-09 重读编队 | 钮 L151 | `loadSwarm→mode.swarm.get{}`；agent 未暴露 | M | 新增 | 低·是·— |
| EX-10 团队目标 | 输 L159 | `teamGoal` 草稿 | F | 前端 | 低·是·— |
| EX-11 启动团队 | 钮 L160 | `launchTeam→team.run{goal}`；agent 未暴露 | M | 新增 | 高·否·无 |
| EX-12 Enter 启动团队 | 键 L159 | 同 EX-11（按钮↔快捷键） | M | 新增 | 高·否·无 |
| EX-13 后台目标 | 输 L177 | `bgGoal` 草稿 | F | 前端 | 低·是·— |
| EX-14 后台启动团队 | 钮 L178 | `launchBackgroundTeam→team.run.background{goal}`；agent 未暴露 | M | 新增 | 高·否·无 |
| EX-15 Enter 后台启动 | 键 L177 | 同 EX-14（按钮↔快捷键） | M | 新增 | 高·否·无 |
| EX-16 组合名称 | 输 L194 | `compName` 草稿 | F | 前端 | 低·是·— |
| EX-17 组合目标 | 输 L195 | `compGoal` 草稿 | F | 前端 | 低·是·— |
| EX-18 组合成员 | 输 L196 | `compMembers` 草稿 | F | 前端 | 低·是·— |
| EX-19 保存组合 | 钮 L197 | `saveComp→team.compositions.save{name,goal,members}`；agent 未暴露 | M | 新增 | 中·是·可 |
| EX-20 载入组合到草稿 | 钮 L204 | `loadComp(c)` | F | 前端 | 低·是·— |
| EX-21 重跑组合 | 钮 L205 | `rerunComp→team.run.background{goal:roster+c.goal}`；agent 未暴露 | M | 新增 | 高·否·无 |
| EX-22 开工澄清卡 | 钮 L206 | `openKickoffClarify→chat.clarify{sessionKey,teamId}`；agent 未暴露 | M | 新增 | 中·否·无 |
| EX-23 删除组合 | 钮 L207 | `removeComp→team.compositions.remove{name}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| EX-24 重读组合 | 钮 L212 | `loadComps`；ToolRegistry `team_board action=compositions {}`（`workbench.rs:370-417`） | A | 复用 | 低·是·— |
| EX-25 引用专家 | 钮 L276 | `citeExpert→clipboard @label` | F | 前端 | 低·是·— |


#### webui/src/views/FleetView.vue（A/F/M=0/1/4）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| FL-01 刷新舰队 | 钮 L10 | `loadFleet→fleet.list + memory.layers.status/kb.status/tools.catalog`；agent 未暴露整包命令 | M | 新增 | 低·是·— |
| FL-02 路由任务 | 输 L70 | `task` 草稿 | F | 前端 | 低·是·— |
| FL-03 推荐角色 | 钮 L76 | `route→fleet.route{task}`；agent 未暴露 | M | 新增 | 低·是·— |
| FL-04 Enter 推荐角色 | 键 L74 | 同 FL-03（按钮↔快捷键） | M | 新增 | 低·是·— |
| FL-05 路由预演 | 钮 L79 | `previewRouterDecision→router.decision{query}`；agent 未暴露 | M | 新增 | 低·是·— |

#### webui/src/views/GamesView.vue（A/F/M=0/1/2）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| GA-01 刷新游戏 | 钮 L9 | `load→games.list/plans.capabilities{}`；agent 未暴露 | M | 新增 | 低·是·— |
| GA-02 输入走法 | 输 L44 | `inputs[g.id]` 草稿（v-for 一次） | F | 前端 | 低·是·— |
| GA-03 执行游戏 | 钮 L49 | `play→games.play{game,moves}`（v-for 一次）；agent 未暴露 | M | 新增 | 中·否·无 |

#### webui/src/views/GraphView.vue（A/F/M=1/3/8）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| GR-01 刷新图谱 | 钮 L11 | `load→kb.graph.view{}`；agent 未暴露 | M | 新增 | 低·是·— |
| GR-02 知识标题 | 输 L21 | `seedTitle` 草稿 | F | 前端 | 低·是·— |
| GR-03 知识正文 | 输 L22 | `seedText` 草稿 | F | 前端 | 低·是·— |
| GR-04 灌入知识 | 钮 L23 | `ingest→kb.ingest{title,text}`；agent 可用 `kb_ingest{title,text}` | A | 复用 | 中·否·无 |
| GR-05 选中实体/相关实体 | 布 L40,65 | `pick→kb.graph.related{entity:id}`（两处同语义）；agent 未暴露 | M | 新增 | 低·是·— |
| GR-06 项目路径 | 输 L75 | `projectPath` 草稿 | F | 前端 | 低·是·— |
| GR-07 分析项目 | 钮 L76 | `analyzeProject→graph.project.analyze{project,maxFiles:200}`；agent 未暴露 | M | 新增 | 中·否·无 |
| GR-08 Enter 分析项目 | 键 L75 | 同 GR-07（按钮↔快捷键） | M | 新增 | 中·否·无 |
| GR-09 保存项目图 | 钮 L77 | `saveProjectGraph→graph.project.save{project,nodes,edges}`；agent 未暴露 | M | 新增 | 中·是·可 |
| GR-10 删除当前项目图 | 钮 L78 | `deleteCurrentProjectGraph→graph.project.delete{project}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| GR-11 载入已存项目图 | 钮 L103 | `loadProjectGraph→graph.project.view{project}`（v-for 一次）；agent 未暴露 | M | 新增 | 低·是·— |
| GR-12 删除已存项目图 | 钮 L104 | `removeProjectGraph→graph.project.delete{project}`（v-for 一次）；agent 未暴露 | M | 禁模 | 高·否·无 |

#### webui/src/views/HarnessView.vue（A/F/M=0/4/4）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| HA-01 全部刷新 | 钮 L9 | `loadAll→harness.ledger.status/query/skills.coverage/sessions.insights`；agent 未暴露 | M | 新增 | 低·是·— |
| HA-02 复盘窗口 | 选 L33 | `loadInsights→sessions.insights{limit}`；agent 未暴露 | M | 新增 | 低·是·— |
| HA-03 会话过滤 | 选 L131 | `sessionFilter` 本地过滤 | F | 前端 | 低·是·— |
| HA-04 运行条数 | 选 L138 | `loadQuery→harness.ledger.query{limit}`；agent 未暴露 | M | 新增 | 低·是·— |
| HA-05 选中运行 | 钮 L164 | `selectRunRow(runId)`（v-for 一次） | F | 前端 | 低·是·— |
| HA-06 回放摘要 | 钮 L199 | `runReplay→harness.ledger.replay{runId}`；agent 未暴露 | M | 新增 | 低·是·— |
| HA-07 复制摘要 | 钮 L241 | `copyDigest→clipboard` | F | 前端 | 低·是·— |
| HA-08 跳过清单折叠 | 钮 L298 | `skippedOpen` | F | 前端 | 低·是·可 |

#### webui/src/views/IslandView.vue（A/F/M=0/12/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| IS-01 在工作台打开 | 钮 L322 | `openInWorkbench→requestIslandWorkbenchOpen` DOM CustomEvent | F | 前端 | 低·是·— |
| IS-02 键盘相机 | 键 L335 | `onStageKeydown→keyboardCameraCommand→island.applyCameraCommand`（方向/Shift/±/0） | F | 前端 | 低·是·可 |
| IS-03 Esc 关详情 | 键 L335 | `onStageKeydown Escape→selectedId=null` | F | 前端 | 低·是·可 |
| IS-04 选择标签/地块 | 布 L361,378 | `pickLabel(anchor)→focusEntity`（同语义两处） | F | 前端 | 低·是·— |
| IS-05 关闭详情 | 钮 L385 | `selectedId=null`（与 IS-03 按钮↔快捷键） | F | 前端 | 低·是·可 |
| IS-06 打开会话 | 钮 L512 | `openChat→router /chat?session=...` | F | 前端 | 低·是·— |
| IS-07 聚焦选中 | 钮 L516,538 | `focusSelected→island.focusEntity(selectedId??core)` | F | 前端 | 低·是·— |
| IS-08 重置视角 | 钮 L537 | `resetView→island.resetView` | F | 前端 | 低·是·可 |
| IS-09 自动昼夜 | 选 L540 | `autoDayNight→watch→setAutoDayNight` | F | 前端 | 低·是·可 |
| IS-10 手动昼夜 | 输 L545 | `dayProgress→watch→setDayProgress` | F | 前端 | 低·是·可 |
| IS-11 施工时间轴 | 输 L549 | `constructionDay` 驱动本地实体 | F | 前端 | 低·是·可 |
| IS-12 岛屿皮肤 | 选 L553 | `specId→watch→重建 Island3D` | F | 前端 | 低·是·可 |

#### webui/src/views/IslandGameView.vue（A/F/M=0/7/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| IG-01 世界/经典视图 | 钮 L252,260 | `viewMode=world3d\|classic`（同选择两处） | F | 前端 | 低·是·可 |
| IG-02 推进委托 | 钮 L283 | `advance→advanceQuest(save,id)→persistSave(localStorage)`（v-for 一次） | F | 前端 | 低·是·可 |
| IG-03 交付委托 | 钮 L286 | `turnIn→completeQuest(save,id)→persistSave` | F | 前端 | 低·是·可 |
| IG-04 轮换编队精灵 | 钮 L303 | `cycleElf(slot-1)→persistSave`（v-for 一次） | F | 前端 | 低·是·可 |
| IG-05 世界描述 | 输 L318 | `draft` 草稿 | F | 前端 | 低·是·— |
| IG-06 热加载世界 | 钮 L320 | `generate→specFromDescription→validateWorldSpec→scene.setWorld` | F | 前端 | 低·否·可 |
| IG-07 回滚世界 | 钮 L321 | `rollback→previousWorld→scene.setWorld` | F | 前端 | 低·是·可 |

#### webui/src/views/KnowledgePagesView.vue（A/F/M=0/6/7）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| KP-01 新页标题 | 输 L10 | `form.title` 草稿 | F | 前端 | 低·是·— |
| KP-02 新页标签 | 输 L11 | `form.tags` 草稿 | F | 前端 | 低·是·— |
| KP-03 新页正文 | 输 L12 | `form.content` 草稿 | F | 前端 | 低·是·— |
| KP-04 添加知识页 | 钮 L13 | `addPage→pages.add{title,content,tags}`；agent 未暴露 | M | 新增 | 中·否·无 |
| KP-05 普通检索词 | 输 L20 | `query` 草稿 | F | 前端 | 低·是·— |
| KP-06 普通检索 | 钮 L21 | `doSearch→pages.search{q,topK:10}`；agent 未暴露 | M | 新增 | 低·是·— |
| KP-07 Enter 普通检索 | 键 L20 | 同 KP-06（按钮↔快捷键） | M | 新增 | 低·是·— |
| KP-08 混合检索词 | 输 L36 | `hybridQuery` 草稿 | F | 前端 | 低·是·— |
| KP-09 混合检索 | 钮 L37 | `doHybridSearch→kb.search.hybrid{query,topK:5}`；agent 未暴露 | M | 新增 | 低·是·— |
| KP-10 Enter 混合检索 | 键 L36 | 同 KP-09（按钮↔快捷键） | M | 新增 | 低·是·— |
| KP-11 文件导入路径 | 输 L99 | `importPath` 草稿 | F | 前端 | 低·是·— |
| KP-12 导入文件 | 钮 L104 | `importFile→kb.ingest_file{path}`；agent 未暴露 | M | 新增 | 中·否·无 |
| KP-13 删除文档 | 钮 L118 | `deleteDoc→confirm→kb.delete{doc_id}`（v-for 一次）；agent 未暴露 | M | 禁模 | 高·否·无 |

#### webui/src/views/LocalModelsView.vue（A/F/M=0/7/12）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| LM-01 全量刷新 | 钮 L9 | `refreshAll→models.local.system/catalog/status/finetune.list/ollama + usage.cost`；agent 未暴露 | M | 新增 | 低·是·— |
| LM-02 重探 Ollama | 钮 L69 | `loadOllamaLive→models.local.ollama{}`；agent 未暴露 | M | 新增 | 低·是·— |
| LM-03 部署在线 Ollama 模型 | 钮 L110 | `deployOllama→models.local.ollama.deploy{model,activate:true}`（v-for 一次）；agent 未暴露 | M | 新增 | 高·否·无 |
| LM-04 推荐意图 | 选 L124 | `runRecommend→models.local.recommend{intent,ramGB,cores,gpu,os}`；agent 未暴露 | M | 新增 | 低·是·— |
| LM-05 下载模型 | 钮 L142,176 | `download→models.local.download{id}`（同语义两处）；agent 未暴露 | M | 新增 | 高·否·无 |
| LM-06 部署模型 | 钮 L143,177 | `deploy→models.local.deploy{id}`（同语义两处）；agent 未暴露 | M | 新增 | 高·否·无 |
| LM-07 全量 gate 检查 | 钮 L153 | `checkAllGates→逐个 models.gate.check`；agent 未暴露 | M | 新增 | 中·否·— |
| LM-08 权重就位声明 | 选 L156 | `gateWeights` 草稿 | F | 前端 | 低·是·— |
| LM-09 运行时支持声明 | 选 L157 | `gateRuntime` 草稿 | F | 前端 | 低·是·— |
| LM-10 单模型 gate | 钮 L181 | `checkGate→models.gate.check{id,weightsPresent,runtimeSupports}`（v-for 一次）；agent 未暴露 | M | 新增 | 低·是·— |
| LM-11 启停本地模型 | 钮 L186 | `toggleStart→models.local.start/stop{id}`；agent 未暴露 | M | 新增 | 高·是·可 |
| LM-12 移除本地模型 | 钮 L188 | `remove→confirm→models.local.remove{id,removeProfile:true}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| LM-13 微调基座 | 选 L206 | `ftForm.baseId` 草稿 | F | 前端 | 低·是·— |
| LM-14 数据集路径 | 输 L212 | `ftForm.dataset` 草稿 | F | 前端 | 低·是·— |
| LM-15 微调方法 | 选 L215 | `ftForm.method` 草稿 | F | 前端 | 低·是·— |
| LM-16 epochs | 输 L222 | `ftForm.epochs` 草稿 | F | 前端 | 低·是·— |
| LM-17 learning rate | 输 L225 | `ftForm.lr` 草稿 | F | 前端 | 低·是·— |
| LM-18 启动微调 | 钮 L227 | `startFinetune→models.local.finetune{baseId,dataset,method,epochs,lr}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| LM-19 取消微调 | 钮 L241 | `cancelFinetune→models.local.finetune.cancel{id}`（v-for 一次）；agent 未暴露 | M | 禁模 | 高·否·无 |

#### webui/src/views/LogsView.vue（A/F/M=0/9/1）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| LG-01 级别过滤 | 钮 L66 | `toggleLevel(level)`（v-for 一次） | F | 前端 | 低·是·可 |
| LG-02 搜索日志 | 输 L77 | `searchText` 本地高亮/过滤 | F | 前端 | 低·是·— |
| LG-03 自动跟随 | 选 L85 | `autoFollow` 本地 | F | 前端 | 低·是·可 |
| LG-04 重试加载 | 钮 L97,119 | `retryLoad→logs.status{} + logs.tail{limit:500,cursor,level:null}`；agent 未暴露 | M | 新增 | 低·是·— |
| LG-05 点击日志详情 | 钮 L142 | `openDetail(line)`（v-for 一次） | F | 前端 | 低·是·可 |
| LG-06 Enter/Space 打开详情 | 键 L143 | 同 LG-05（按钮↔快捷键） | F | 前端 | 低·是·可 |
| LG-07 关闭详情 | 钮 L174,191 | `closeDetail`（遮罩与按钮同语义） | F | 前端 | 低·是·可 |
| LG-08 Esc 关闭详情 | 键 L696,720 | 同 LG-07（按钮↔快捷键） | F | 前端 | 低·是·可 |
| LG-09 Tab 详情焦点循环 | 键 L720 | `onDetailKeydown Tab` 焦点圈定 | F | 前端 | 低·是·— |
| LG-10 返回总览 | 链 L6 | `RouterLink /overview` | F | 前端 | 低·是·— |

#### webui/src/views/McpView.vue（A/F/M=0/15/10）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| MC-01 全量刷新 | 钮 L9 | `loadAll→mcp.servers.list + plugins.mcp.list`；agent 未暴露 | M | 新增 | 低·是·— |
| MC-02 打开新增 | 钮 L12 | `openAdd` | F | 前端 | 低·是·— |
| MC-03 搜索服务器 | 输 L23 | `serverSearch` 本地过滤 | F | 前端 | 低·是·— |
| MC-04 服务器过滤 | 钮 L32 | `serverFilter=f.id`（v-for 一次） | F | 前端 | 低·是·— |
| MC-05 全量探测 | 钮 L42,234 | `probeAll→mcp.tools.list{}`（同语义两处）；agent 未暴露 | M | 新增 | 中·否·— |
| MC-06 启停服务器 | 选 L70 | `toggleServer→mcp.servers.setEnabled{name,enabled}`（v-for 一次）；agent 未暴露 | M | 新增 | 高·是·可 |
| MC-07 单服务器探测 | 钮 L93 | `probeOne→mcp.servers.probe{name}`（v-for 一次）；agent 未暴露 | M | 新增 | 中·否·— |
| MC-08 编辑服务器 | 钮 L96 | `openEdit(s)` | F | 前端 | 低·是·— |
| MC-09 复制新条目 | 钮 L97 | `duplicateServer(s)` | F | 前端 | 低·是·— |
| MC-10 复制配置 JSON | 钮 L98 | `copyServer→clipboard`（不含 env 值） | F | 前端 | 低·是·— |
| MC-11 删除服务器 | 钮 L99 | `removeServer→confirm→mcp.servers.remove{name}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| MC-12 取消表单 | 钮 L129,160 | `formOpen=false`（同语义两处） | F | 前端 | 低·是·可 |
| MC-13 服务器名称 | 输 L134 | `form.name` 草稿 | F | 前端 | 低·是·— |
| MC-14 URL | 输 L138 | `form.url` 草稿 | F | 前端 | 低·是·— |
| MC-15 command | 输 L142 | `form.command` 草稿 | F | 前端 | 低·是·— |
| MC-16 args | 输 L146 | `form.args` 草稿 | F | 前端 | 低·是·— |
| MC-17 env | 输 L152 | `form.env` 草稿（敏感值不落报告） | F | 前端 | 低·是·— |
| MC-18 保存服务器 | 钮 L161 | `saveServer→mcp.servers.add/update{name,url,command,args,env?}`；agent 未暴露 | M | 新增 | 高·否·无 |
| MC-19 刷新 MCP 插件 | 钮 L173 | `loadPlugins→plugins.mcp.list{}`；agent 未暴露 | M | 新增 | 低·是·— |
| MC-20 启动插件 | 钮 L209 | `startPlugin→plugins.mcp.start{name}`（v-for 一次）；agent 未暴露 | M | 新增 | 高·否·无 |
| MC-21 停止插件 | 钮 L212 | `stopPlugin→plugins.mcp.stop{name}`（v-for 一次）；agent 未暴露 | M | 新增 | 高·否·无 |
| MC-22 插件名 | 输 L222 | `pluginCallName` 草稿 | F | 前端 | 低·是·— |
| MC-23 工具名 | 输 L223 | `pluginCallTool` 草稿 | F | 前端 | 低·是·— |
| MC-24 调用参数 JSON | 输 L224 | `pluginCallArgs` 草稿 | F | 前端 | 低·是·— |
| MC-25 调用插件工具 | 钮 L225 | `callPluginTool→plugins.mcp.call{name,tool,arguments}`；不能证明落入 ACP 当前 ToolRegistry | M | 新增 | 高·否·无 |

#### webui/src/views/MiniappView.vue（A/F/M=0/2/4）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| MI-01 生成工程 | 钮 L13 | `generate→miniapp.scaffold{platform,brief}`；agent 未暴露 | M | 新增 | 高·否·无 |
| MI-02 诊断工程 | 钮 L16 | `diagnose→miniapp.diagnose{root}`；agent 未暴露 | M | 新增 | 低·是·— |
| MI-03 修复工程 | 钮 L19 | `fix→miniapp.fix{root}→miniapp.diagnose{root}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| MI-04 选择平台 | 选 L29 | `platform=p`（v-for 一次） | F | 前端 | 低·是·— |
| MI-05 需求简述 | 输 L45 | `brief` 草稿 | F | 前端 | 低·是·— |
| MI-06 Enter 生成工程 | 键 L51 | 同 MI-01（按钮↔快捷键） | M | 新增 | 高·否·无 |

#### webui/src/views/NotFoundView.vue（A/F/M=0/2/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| NF-01 去对话 | 钮 L8 | `go('/chat')→router.push` | F | 前端 | 低·是·— |
| NF-02 去任务记录 | 钮 L11 | `go('/sessions')→router.push` | F | 前端 | 低·是·— |

#### webui/src/views/OpsView.vue（A/F/M=0/7/5）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| OP-01 刷新主机 | 钮 L9 | `loadAll→ops.list_hosts{} + ops.status{host}`；agent 未暴露 | M | 新增 | 低·是·— |
| OP-02 导出诊断 | 钮 L12 | `exportDiagnostics→clipboard JSON` | F | 前端 | 低·是·— |
| OP-03 选择主机 | 钮 L25 | `selectHost→refreshStatus→ops.status{host}`（v-for 一次）；agent 未暴露 | M | 新增 | 低·是·— |
| OP-04 去 SSH 协同 | 钮 L51 | `goSshCollab→router` | F | 前端 | 低·是·— |
| OP-05 去终端 | 钮 L54 | `goTerminal→router` | F | 前端 | 低·是·— |
| OP-06 文件路径 | 输 L65 | `filesPath` 草稿 | F | 前端 | 低·是·— |
| OP-07 列文件 | 钮 L66 | `loadFiles→ops.list_files{host,path}`；agent 未暴露 | M | 新增 | 低·是·— |
| OP-08 日志路径 | 输 L85 | `logsPath` 草稿 | F | 前端 | 低·是·— |
| OP-09 日志行数 | 输 L86 | `logsMaxLines` 草稿 | F | 前端 | 低·是·— |
| OP-10 查看日志 | 钮 L87 | `loadLogs→ops.tail_logs{host,path,max_lines}`；agent 未暴露 | M | 新增 | 低·是·— |
| OP-11 进程名 | 输 L96 | `processName` 草稿 | F | 前端 | 低·是·— |
| OP-12 检查进程 | 钮 L97 | `loadProcess→ops.inspect_process{host,process}`；agent 未暴露 | M | 新增 | 低·是·— |

#### webui/src/views/OverviewView.vue（A/F/M=0/7/3）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| OV-01 滚动到健康区 | 钮 L18 | `scrollToHealth` DOM | F | 前端 | 低·是·— |
| OV-02 深度体检 | 钮 L28 | `loadHealth→doctor.status{agentId:'main',deep:true}`；agent 未暴露 | M | 新增 | 中·否·— |
| OV-03 交给 agent 诊断 | 钮 L38 | `diagnoseWithAgent→router /chat/new prefill+autosend`；`autosend:true` 会真实发起新回合，agent 无完整 `chat.send` 等价命令 | M | 新增 | 中·否·— |
| OV-04 刷新总览 | 钮 L46 | `refresh→loadData + providers.status/doctor.status/usage`；agent 未暴露整包命令 | M | 新增 | 低·是·— |
| OV-05 打开用量 | 钮 L55 | `router.push('/usage')` | F | 前端 | 低·是·— |
| OV-06 打开任务记录 | 钮 L61 | `router.push('/sessions')` | F | 前端 | 低·是·— |
| OV-07 打开渠道 | 钮 L67 | `router.push('/channels')` | F | 前端 | 低·是·— |
| OV-08 复制修复命令 | 钮 L94 | `copyCommand→copyTextWithFallback(command)`（v-for 一次） | F | 前端 | 低·是·— |
| OV-09 打开发现项设置 | 钮 L150 | `openFindingSettings→router.push(link)`（v-for 一次） | F | 前端 | 低·是·— |
| OV-10 发现详情折叠 | 折 L164 | 原生 `details`（v-for 一次） | F | 前端 | 低·是·可 |

#### webui/src/views/PetOverlayView.vue（A/F/M=2/6/3）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| PO-01 右键打开菜单 | 钮 L13 | `onContextMenu→openMenuAt` | F | 前端 | 低·是·可 |
| PO-02 手柄拖窗 | 拖 L20 | `onHandlePointerDown→Tauri startDragging/pet_overlay_move{x,y}`；非 RPC；agent 可用 `computer_use{action:"window_move",title,x,y}` | A | 复用 | 中·否·无 |
| PO-03 舞台拖窗 | 拖 L36 | `onStagePointerDown/Move→Tauri startDragging/pet_overlay_move{x,y}`；非 RPC；agent 可用 `computer_use{action:"window_move",title,x,y}` | A | 复用 | 中·否·无 |
| PO-04 键盘打开菜单 | 键 L37 | `onStageKeydown`（Enter/Space/Menu/Shift+F10） | F | 前端 | 低·是·可 |
| PO-05 双击抚摸 | 布 L38 | `onPet→pet.triggerAction{action:'pet'}`；agent 未暴露 | M | 新增 | 低·否·无 |
| PO-06 菜单互动 | 钮 L61 | `onInteract→onPet→pet.triggerAction{action:'pet'}`（与 PO-05 入口不同）；agent 未暴露 | M | 新增 | 低·否·无 |
| PO-07 隐藏桌宠 | 钮 L67 | `hideMe→setPetOverlayEnabled(false)/Tauri pet_overlay_hide`；非 agent RPC | M | 禁模 | 中·是·无 |
| PO-08 展开能力卡 | 钮 L92 | `capabilityOpen` | F | 前端 | 低·是·可 |
| PO-09 外点关闭菜单 | 钮 L714 | `onOutsideMenu` | F | 前端 | 低·是·可 |
| PO-10 Esc 关闭菜单 | 键 L625,716 | `onMenuKeydown Escape→closeMenu(true)` | F | 前端 | 低·是·可 |
| PO-11 菜单上下导航 | 键 L625,716 | `onMenuKeydown ArrowUp/Down` 循环焦点 | F | 前端 | 低·是·— |

#### webui/src/views/PetView.vue（A/F/M=0/3/5）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| PV-01 桌面悬浮窗开关 | 钮 L9 | `toggleOverlay→setPetOverlayEnabled`→桌面桥 show/hide；非 agent RPC | M | 禁模 | 中·是·可 |
| PV-02 刷新宠物 | 钮 L12 | `load→pet.status/list{}`；agent 未暴露 | M | 新增 | 低·是·— |
| PV-03 渲染模式 | 钮 L25,33 | `setRenderMode('svg'\|'3d')→localStorage` | F | 前端 | 低·是·可 |
| PV-04 预设视角 | 钮 L43 | `setView(opt.key)→pet3d.setView`（v-for 一次） | F | 前端 | 低·是·可 |
| PV-05 自动旋转 | 选 L46 | `toggleAutoRotate→pet3d.setAutoRotate` | F | 前端 | 低·是·可 |
| PV-06 抚摸 | 钮 L130 | `onPet→pet.triggerAction{action:'pet'}`；agent 未暴露 | M | 新增 | 低·否·无 |
| PV-07 投喂 | 钮 L131 | `onFeed→pet.triggerAction{action:'feed'}`；agent 未暴露 | M | 新增 | 低·否·无 |
| PV-08 选择皮肤 | 钮 L145 | `selectSkin→pet.setSkin{skin}`（v-for 一次）；agent 未暴露 | M | 新增 | 中·是·可 |

#### webui/src/views/PluginsView.vue（A/F/M=1/21/26）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| PL-01 搜索旧插件清单 | 输 L11 | `search` 本地过滤 | F | 前端 | 低·是·— |
| PL-02 全量刷新 | 钮 L13 | `loadAll→plugins.list/status/coverage/market.list/harness/sources + 私有资产`；agent 未暴露整包命令 | M | 新增 | 低·是·— |
| PL-03  dock 到工作台 | 钮 L16 | `dockInWorkbench→openViewPanel` | F | 前端 | 低·是·— |
| PL-04 主 tab | 钮 L31 | `activeTab=tab.id`（v-for 一次） | F | 前端 | 低·是·— |
| PL-05 刷新覆盖率 | 钮 L45,216 | `loadCoverage→plugins.coverage{}`（同语义两处）；agent 未暴露 | M | 新增 | 低·是·— |
| PL-06 打开安装编辑器 | 钮 L46 | `openInstall` | F | 前端 | 低·是·— |
| PL-07 管理搜索 | 输 L62 | `pluginSearch` 本地过滤 | F | 前端 | 低·是·— |
| PL-08 管理过滤 | 钮 L71 | `pluginFilter=f.id`（v-for 一次） | F | 前端 | 低·是·— |
| PL-09 启停插件 MCP | 钮 L114,265 | `startMcp/stopMcp→plugins.mcp.start/stop{name}`（同语义两处）；agent 未暴露 | M | 新增 | 高·否·无 |
| PL-10 插件详情 | 钮 L121 | `openDetail→plugins.detail{name}`（v-for 一次）；agent 未暴露 | M | 新增 | 低·是·— |
| PL-11 启停插件 | 钮 L122,271,480 | `togglePlugin→plugins.setEnabled{name,enabled}`（同语义三处）；agent 未暴露 | M | 新增 | 高·是·可 |
| PL-12 热重载插件 | 钮 L125,274,483 | `reloadPlugin→plugins.reload{name}`（同语义三处）；agent 未暴露 | M | 新增 | 高·否·无 |
| PL-13 删除插件 | 钮 L126,485 | `deletePlugin/deleteDetail→confirm→plugins.delete{name}`（同语义两处）；agent 未暴露 | M | 禁模 | 高·否·无 |
| PL-14 刷新装配 | 钮 L170 | `loadAssembly→plugins.status{}`；agent 未暴露 | M | 新增 | 低·是·— |
| PL-15 全量审计 | 钮 L287 | `runAudit→market.audit{}`；agent 未暴露 | M | 新增 | 低·是·— |
| PL-16 批量安装 | 钮 L288 | `batchInstall→market.install.batch{names}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| PL-17 读私有市场 | 钮 L298 | `loadPrivateMarket→platform.license/assetsList`；非网关 RPC，agent 未暴露 | M | 新增 | 低·是·— |
| PL-18 下载私有资产 | 钮 L309 | `downloadPrivate→downloadPrivateAsset(asset.id)→Blob 下载`；非网关 RPC | M | 禁模 | 高·否·无 |
| PL-19 本地市场查询 | 输 L320 | `marketQuery` 草稿 | F | 前端 | 低·是·— |
| PL-20 本地市场检索 | 钮 L321 | `searchLocalMarket→market.search{q}`；agent 未暴露 | M | 新增 | 低·是·— |
| PL-21 Enter 本地检索 | 键 L320 | 同 PL-20（按钮↔快捷键） | M | 新增 | 低·是·— |
| PL-22 市场分面 | 钮 L322 | `loadMarketCategories→market.categories{}`；agent 未暴露 | M | 新增 | 低·是·— |
| PL-23 升级名称 | 输 L323 | `upgradeName` 草稿 | F | 前端 | 低·是·— |
| PL-24 新清单路径 | 输 L324 | `upgradePath` 草稿 | F | 前端 | 低·是·— |
| PL-25 市场升级 | 钮 L325 | `upgradeMarket→market.upgrade{name,path}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| PL-26 远程 URL | 输 L334 | `remoteUrl` 草稿 | F | 前端 | 低·是·— |
| PL-27 按 URL 安装 | 钮 L342,577 | `installFromUrl/installManifestFromUrl→market.install_url{url}`（同 RPC 两处）；agent 未暴露 | M | 禁模 | 高·否·无 |
| PL-28 Enter 按 URL 安装 | 键 L339 | 同 PL-27（按钮↔快捷键） | M | 禁模 | 高·否·无 |
| PL-29 搜索远程索引 | 钮 L345 | `searchRemote→market.remote.search{}`；agent 未暴露 | M | 新增 | 中·否·— |
| PL-30 安装远程项 | 钮 L358 | `installRemote→remoteArtifactUrl→market.install_url{url}`（v-for 一次）；agent 未暴露 | M | 禁模 | 高·否·无 |
| PL-31 市场 tab | 钮 L383 | `marketTab=tab.id`（v-for 一次） | F | 前端 | 低·是·— |
| PL-32 安装清单项 | 钮 L402 | `installManifest→market.install{name}`（v-for 一次）；agent 未暴露 | M | 禁模 | 高·否·无 |
| PL-33 导出清单项 | 钮 L403 | `exportManifest→market.export{name}`（v-for 一次）；agent 未暴露 | M | 新增 | 低·是·— |
| PL-34 刷新来源 | 钮 L437 | `refreshSources→market.sources{}`；agent 未暴露 | M | 新增 | 低·是·— |
| PL-35 导入文本 | 输 L451 | `importText` 草稿 | F | 前端 | 低·是·— |
| PL-36 导入风险确认 | 选 L453 | `importAck` 草稿 | F | 前端 | 高·是·— |
| PL-37 导入清单 | 钮 L454 | `importManifest→market.import{content,ack}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| PL-38 刷新市场 | 钮 L455 | `refreshMarket→market.list{}`；agent 未暴露 | M | 新增 | 低·是·— |
| PL-39 关闭详情 | 钮 L463,471 | `closeDetail`（遮罩与按钮同语义） | F | 前端 | 低·是·可 |
| PL-40 复制清单 | 钮 L543 | `copyManifest→clipboard` | F | 前端 | 低·是·— |
| PL-41 打开清单编辑 | 钮 L484 | `openEdit(detail)` | F | 前端 | 低·是·— |
| PL-42 清单原文 | 输 L569 | `editorRaw` 草稿 | F | 前端 | 低·是·— |
| PL-43 编辑风险确认 | 选 L572 | `editorAck` 草稿 | F | 前端 | 高·是·— |
| PL-44 编辑器 URL | 输 L576 | `installUrl` 草稿 | F | 前端 | 低·是·— |
| PL-45 关闭编辑器 | 钮 L555,562,582 | `closeEditor`（遮罩/图标/取消同语义） | F | 前端 | 低·是·可 |
| PL-46 保存清单 | 钮 L583 | `saveManifest→market.import{content:editorRaw,ack:editorAck}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| PL-47 打开来源 URL | 链 L444 | `s.url` 外链（v-for 一次），非 RPC；agent 可用 `browser{action:"open",url}` | A | 复用 | 低·是·— |
| PL-48 打开适配 UI | 链 L505 | `RouterLink v-for=u in detail.adaptation.ui`（定义一次） | F | 前端 | 低·是·— |

#### webui/src/views/PokerView.vue（A/F/M=0/4/8）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| PK-01 刷新牌桌 | 钮 L14 | `refresh→poker.state{roomId}`；agent 未暴露 | M | 新增 | 低·是·— |
| PK-02 房间名 | 输 L24 | `roomName` 草稿 | F | 前端 | 低·是·— |
| PK-03 小盲 | 输 L26 | `sb` 草稿 | F | 前端 | 低·是·— |
| PK-04 大盲 | 输 L27 | `bb` 草稿 | F | 前端 | 低·是·— |
| PK-05 建桌并开局 | 钮 L29 | `createAndStart→poker.create{name,smallBlind,bigBlind}→join×3→start→auto→state`；agent 未暴露 | M | 新增 | 中·否·无 |
| PK-06 下一手 | 钮 L79 | `nextHand→poker.start/auto/state{roomId}`；agent 未暴露 | M | 新增 | 中·否·无 |
| PK-07 弃牌 | 钮 L82 | `act('fold')→poker.action{roomId,seat,action,amount:null}→auto`；agent 未暴露 | M | 新增 | 中·否·无 |
| PK-08 过牌 | 钮 L83 | `act('check')` 同上 `{action:'check'}`；agent 未暴露 | M | 新增 | 中·否·无 |
| PK-09 跟注 | 钮 L84 | `act('call')` 同上 `{action:'call'}`；agent 未暴露 | M | 新增 | 中·否·无 |
| PK-10 加注额 | 输 L85 | `raiseTo` 草稿 | F | 前端 | 低·是·— |
| PK-11 加注 | 钮 L86 | `act('raise',Number(raiseTo))→poker.action{...,action:'raise',amount}`；agent 未暴露 | M | 新增 | 中·否·无 |
| PK-12 全下 | 钮 L87 | `act('all_in')`；agent 未暴露 | M | 新增 | 高·否·无 |

#### webui/src/views/ReviewReportView.vue（A/F/M=0/3/3）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| RV-01 选择审查会话 | 选 L24 | `onPickSession→router query→load→review.diff{session}`；agent 未暴露 | M | 新增 | 低·是·— |
| RV-02 生成/重试审查 | 钮 L39,61,87 | `load→review.diff{session}`（同语义三处）；agent 未暴露 | M | 新增 | 中·否·— |
| RV-03 导出 Markdown | 钮 L42 | `exportMarkdown→Blob/a.download` 本地 | F | 前端 | 低·是·— |
| RV-04 打开连接设置 | 钮 L58 | `openSettings→router /settings` | F | 前端 | 低·是·— |
| RV-05 打开引擎页 | 钮 L84 | `openEngine→router /engine` | F | 前端 | 低·是·— |
| RV-06 应用单条修复 | 钮 L116 | `applyOne→review.applyFix{session,ids:[id]}→load`（v-for 一次）；agent 未暴露 | M | 禁模 | 高·否·无 |

#### webui/src/views/RulesView.vue（A/F/M=0/5/4）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| RU-01 刷新规则 | 钮 L9 | `load→rules.list{}`；agent 未暴露 | M | 新增 | 低·是·— |
| RU-02 新建规则 | 钮 L12 | `startNew` 本地草稿 | F | 前端 | 低·是·— |
| RU-03 选择规则 | 钮 L29 | `select→rules.get{id}`（v-for 一次）；agent 未暴露 | M | 新增 | 低·是·— |
| RU-04 规则名 | 输 L51 | `draft.name` 草稿 | F | 前端 | 低·是·— |
| RU-05 作用域 | 选 L57 | `draft.scope` 草稿 | F | 前端 | 低·是·— |
| RU-06 启用 | 选 L63 | `draft.enabled` 草稿 | F | 前端 | 低·是·— |
| RU-07 规则正文 | 输 L70 | `draft.content` 草稿 | F | 前端 | 低·是·— |
| RU-08 保存规则 | 钮 L81 | `save→rules.save{id?,name,scope,enabled,content}`；agent 未暴露 | M | 新增 | 中·是·无 |
| RU-09 删除规则 | 钮 L84 | `remove→window.confirm→rules.delete{id}`；agent 未暴露 | M | 禁模 | 高·否·无 |

#### webui/src/views/SandboxView.vue（A/F/M=0/6/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SB-01 播放/暂停 | 钮 L192 | `playing=!playing` | F | 前端 | 低·是·可 |
| SB-02 速度 | 选 L197 | `speed` 本地（v-for 选项一次） | F | 前端 | 低·是·可 |
| SB-03 时间轴 | 输 L203 | `simTime→onScrub→scene.setTime` | F | 前端 | 低·是·可 |
| SB-04 昼夜 | 输 L207 | `dayFactor→watch→scene.setDayFactor` | F | 前端 | 低·是·可 |
| SB-05 下雨 | 选 L210 | `rainOn→watch→scene.setRain` | F | 前端 | 低·是·可 |
| SB-06 重置时间 | 钮 L213 | `resetView→simTime=0→scene.setTime(0)` | F | 前端 | 低·是·可 |

#### webui/src/views/sandbox/SandboxScene.ts（A/F/M=0/4/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SS-01 轨道旋转 | 拖 L436,465 | `onPointerDown('orbit')→onPointerMove→camYaw/camPitch` | F | 前端 | 低·是·可 |
| SS-02 右键/Shift 平移 | 拖 L446,468 | `onPointerDown('pan')→onPointerMove→camTarget` | F | 前端 | 低·是·可 |
| SS-03 点选/取消列车 | 布 L477,493 | `onPointerUp→pickAt→onSelect({kind:'train',index}\|null)` | F | 前端 | 低·是·可 |
| SS-04 滚轮缩放 | 布 L439,488 | `onWheel→camDist=clamp(camDist+deltaY*.02)` | F | 前端 | 低·是·可 |

#### webui/src/views/SessionsView.vue（A/F/M=0/4/4）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SE-01 选择导入文件 | 件 L16 | `onImportFile→file.text→sessions.import{payload}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| SE-02 打开导入选择器 | 钮 L22 | `pickImport→importInput.click()` | F | 前端 | 低·是·— |
| SE-03 导出全部 | 钮 L31 | `exportAll→sessions.export{}→downloadText`；agent 未暴露 | M | 新增 | 低·是·— |
| SE-04 分享 Markdown | 钮 L40 | `shareMarkdown→sessions.export{format:'markdown'}→下载+clipboard`；agent 未暴露 | M | 新增 | 低·是·— |
| SE-05 刷新会话 | 钮 L50 | `refresh→loadSessions/loadAgents/refreshApprovals/refreshCost`；含 REST `/api/approvals`（非 RPC），agent 未暴露整包命令 | M | 新增 | 低·是·— |
| SE-06 类型过滤 | 钮 L66 | `filter=chip.id`（v-for 一次） | F | 前端 | 低·是·— |
| SE-07 搜索会话 | 输 L77 | `search` 本地过滤 | F | 前端 | 低·是·— |
| SE-08 清空过滤 | 钮 L128 | `clearFilters` | F | 前端 | 低·是·可 |

#### webui/src/views/SkillsView.vue（A/F/M=1/16/12）
| ID·动作 | 入口·位置 | 调用链→后端/实际 agent 工具（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SK-01 过滤技能 | 输 L14 | `filterText` 本地过滤 | F | 前端 | 低·是·— |
| SK-02 展开创建 | 钮 L21 | `showCreate` | F | 前端 | 低·是·可 |
| SK-03 打开技能总览 | 钮 L25 | `skillsOverviewOpen=true` | F | 前端 | 低·是·可 |
| SK-04 启停技能 | 钮 L58 | `toggleSkill→skills.setEnabled{name,enabled:true}`（v-for 一次）；agent 未暴露 | M | 新增 | 高·是·可 |
| SK-05 删除技能 | 钮 L61 | `deleteSkill→confirm→skills.uninstall{name}`（v-for 一次）；agent 未暴露 | M | 禁模 | 高·否·无 |
| SK-06 关闭总览 | 钮 L69,75 | `skillsOverviewOpen=false`（遮罩与按钮同语义） | F | 前端 | 低·是·可 |
| SK-07 重载技能 | 钮 L74 | `manualReload→skills.reload{}→loadData`；agent 未暴露 | M | 新增 | 中·否·无 |
| SK-08 主 tab | 钮 L94 | `activeTab=tab.id`（v-for 一次） | F | 前端 | 低·是·— |
| SK-09 创建名称 | 输 L108 | `createForm.name` 草稿 | F | 前端 | 低·是·— |
| SK-10 创建描述 | 输 L112 | `createForm.description` 草稿 | F | 前端 | 低·是·— |
| SK-11 创建触发词 | 输 L116 | `createForm.triggers` 草稿 | F | 前端 | 低·是·— |
| SK-12 创建模板 | 输 L120 | `createForm.prompt_template` 草稿 | F | 前端 | 低·是·— |
| SK-13 取消创建 | 钮 L123 | `showCreate=false` | F | 前端 | 低·是·可 |
| SK-14 创建技能 | 钮 L124 | `createSkill`；ToolRegistry `create_skill {name,description,prompt_template,triggers?}`（`skill_tools.rs:340-353`） | A | 复用 | 中·否·无 |
| SK-15 启动 Lab 快捷任务 | 钮 L143,157,171 | `launchShortcut(key)→router prefill+autosend`（同语义三处）；`autosend:true` 会真实发起新回合，agent 无完整 `chat.send` 等价命令 | M | 新增 | 中·否·— |
| SK-16 探测 MCP 工具 | 钮 L205 | `probeMcpTools→mcp.tools.list{}→refreshToolSources`；agent 未暴露 | M | 新增 | 中·否·— |
| SK-17 打开宝塔凭据 | 钮 L228 | `baotaCredOpen=true` | F | 前端 | 低·是·可 |
| SK-18 启停工具 | 钮 L277 | `toggleTool→tools.patch.set{disabled}`（v-for 一次）；agent 未暴露 | M | 新增 | 高·是·可 |
| SK-19 自动提案总开关 | 选 L308 | `toggleAutoPropose('enabled',v)→exec.proposals.settings.set{enabled:v}`；agent 未暴露 | M | 新增 | 高·是·可 |
| SK-20 梦境完成提案 | 选 L319 | `toggleAutoPropose('on_dream_complete',v)→settings.set{on_dream_complete:v}`；agent 未暴露 | M | 新增 | 高·是·可 |
| SK-21 自动启用提案 | 选 L328 | `toggleAutoPropose('auto_enable',v)→settings.set{auto_enable:v}`；agent 未暴露 | M | 禁模 | 高·是·可 |
| SK-22 自动启用风险档 | 选 L340 | `setAutoEnableRisk→settings.set{auto_enable_max_risk:value}`；agent 未暴露 | M | 禁模 | 高·是·可 |
| SK-23 刷新待审数 | 钮 L353 | `refreshPendingCount→exec.proposals.pending_count{}`；agent 未暴露 | M | 新增 | 低·是·— |
| SK-24 关闭技能编辑 | 钮 L433,440,458 | `editOpen=false`（遮罩/图标/取消同语义） | F | 前端 | 低·是·可 |
| SK-25 编辑描述 | 输 L445 | `editForm.description` 草稿 | F | 前端 | 低·是·— |
| SK-26 编辑触发词 | 输 L449 | `editForm.triggers` 草稿 | F | 前端 | 低·是·— |
| SK-27 编辑模板 | 输 L453 | `editForm.prompt_template` 草稿 | F | 前端 | 低·是·— |
| SK-28 保存技能编辑 | 钮 L459 | `saveSkillEdit→skills.update{name,description,prompt_template,triggers}`；agent 未暴露 | M | 新增 | 高·否·无 |
| SK-29 自动提案区折叠 | 折 L291 | 原生 `details` | F | 前端 | 低·是·可 |

#### webui/src/views/SplashView.vue（A/F/M=0/2/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SP-01 点击进入 | 钮 L265,324 | `enter→router.replace('/chat')`（根/按钮同语义） | F | 前端 | 低·是·— |
| SP-02 Esc 跳过 | 键 L150,168 | 同 SP-01（按钮↔快捷键） | F | 前端 | 低·是·— |

#### webui/src/views/SshCollabView.vue（A/F/M=4/7/2）
| ID·动作 | 入口·位置 | 调用链→后端/实际 agent 工具（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SH-01 刷新主机 | 钮 L8 | `load→collab.ssh.list{}`；ToolRegistry `ssh_hosts {}`（`ssh.rs:47-84`） | A | 复用 | 低·是·— |
| SH-02 探测主机 | 钮 L22 | `probe→collab.ssh.probe{name}`（v-for 一次）；agent 可用 `ssh_exec{name,command:"echo ok",timeoutSec:5}` | A | 复用 | 中·否·— |
| SH-03 删除主机 | 钮 L23 | `remove→confirm→collab.ssh.remove{name}`（v-for 一次）；agent 未暴露 | M | 禁模 | 高·否·无 |
| SH-04 主机别名 | 输 L33 | `form.name` 草稿 | F | 前端 | 低·是·— |
| SH-05 host | 输 L34 | `form.host` 草稿 | F | 前端 | 低·是·— |
| SH-06 user | 输 L35 | `form.user` 草稿 | F | 前端 | 低·是·— |
| SH-07 port | 输 L36 | `form.port` 草稿 | F | 前端 | 低·是·— |
| SH-08 key | 输 L37 | `form.key` 草稿 | F | 前端 | 低·是·— |
| SH-09 添加主机 | 钮 L38 | `add→collab.ssh.add{name,host,user,port,key}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| SH-10 执行主机 | 选 L44 | `execHost` 草稿（v-for 选项一次） | F | 前端 | 低·是·— |
| SH-11 执行命令 | 输 L48 | `execCmd` 草稿 | F | 前端 | 低·是·— |
| SH-12 执行 SSH 命令 | 钮 L49 | `runExec→confirm→collab.ssh.exec{name,command}`；ToolRegistry `ssh_exec{name,command,timeoutSec?}`（`ssh.rs:86-137`） | A | 复用 | 高·否·无 |
| SH-13 Enter 执行 SSH 命令 | 键 L48 | 同 SH-12（按钮↔快捷键） | A | 复用 | 高·否·无 |

#### webui/src/views/TacticsView.vue（A/F/M=2/13/0）
| ID·动作 | 入口·位置 | 调用链→后端/实际 agent 工具（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| TA-01 重置场景 | 钮 L9 | `resetForm→defaultScenarioForm` | F | 前端 | 低·是·可 |
| TA-02 执行推演 | 钮 L12 | `run→buildSimulateParams`；ToolRegistry `tactics action=plan {scenario:JSON,trials?,seed?,max_fail_probability?}`（`tactics_tool.rs:468-518`） | A | 复用 | 中·否·— |
| TA-03 任务 ID | 输 L38 | `task.id` 草稿（v-for 一次） | F | 前端 | 低·是·— |
| TA-04 工作量 workK | 输 L41 | `task.workK` 草稿 | F | 前端 | 低·是·— |
| TA-05 依赖 | 输 L49 | `task.dependsOn` 草稿 | F | 前端 | 低·是·— |
| TA-06 删除任务 | 钮 L61 | `removeTask(index)`（v-for 一次） | F | 前端 | 低·是·可 |
| TA-07 添加任务 | 钮 L69 | `addTask` | F | 前端 | 低·是·可 |
| TA-08 token 预算 | 输 L76 | `form.budgetTokens` 草稿 | F | 前端 | 低·是·— |
| TA-09 截止时间 | 输 L80 | `form.deadlineMs` 草稿 | F | 前端 | 低·是·— |
| TA-10 trials | 输 L84 | `form.trials` 草稿 | F | 前端 | 低·是·— |
| TA-11 最大失败率 | 输 L88 | `form.maxFailProbability` 草稿 | F | 前端 | 低·是·— |
| TA-12 seed | 输 L92 | `form.seed` 草稿 | F | 前端 | 低·是·— |
| TA-13 模型先验 | 输 L101 | `form.priors[field]` 草稿（v-for 一次） | F | 前端 | 低·是·— |
| TA-14 回放 runId | 输 L252 | `runId` 草稿 | F | 前端 | 低·是·— |
| TA-15 反事实回放 | 钮 L258 | `runReplay`；ToolRegistry `tactics action=replay {run_id,trials?,seed?,max_fail_probability?}`（`:520-543`） | A | 复用 | 低·是·— |


#### webui/src/views/TaskOverlayView.vue（A/F/M=0/3/6）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| TO-01 右键/长按菜单 | 钮 L15,63 | `onContextMenu/onPointerDown→menuOpen=true`（右键与长按同语义） | F | 前端 | 低·是·可 |
| TO-02 空白处关菜单 | 钮 L16 | `onRootClick→menuOpen=false` | F | 前端 | 低·是·可 |
| TO-03 新建任务浮窗 | 钮 L32 | `onNewTask→taskBall.focusConversation{}`；agent 未暴露 | M | 新增 | 中·否·无 |
| TO-04 打开最近结果 | 钮 L40 | `onOpenResult→taskBall.openResult{session}→taskBall.focusConversation{session}`；agent 未暴露 | M | 新增 | 中·否·无 |
| TO-05 隐藏任务球 | 钮 L47 | `onHideBall→taskBall.hide{}`；agent 未暴露 | M | 禁模 | 中·是·无 |
| TO-06 点击球体唤浮窗 | 钮 L60 | `onBallClick→taskBall.focusConversation{session?}`；agent 未暴露 | M | 新增 | 中·否·无 |
| TO-07 Enter 唤浮窗 | 键 L61 | 同 TO-06（按钮↔快捷键） | M | 新增 | 中·否·无 |
| TO-08 Space 唤浮窗 | 键 L62 | 同 TO-06（按钮↔快捷键） | M | 新增 | 中·否·无 |
| TO-09 Esc 关菜单 | 键 L258,271 | `onKeydown Escape→menuOpen=false` | F | 前端 | 低·是·可 |

#### webui/src/views/TaskWorkspaceView.vue（A/F/M=0/3/8）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| TW-01 计划 prompt | 输 L168 | `planPrompt` 草稿 | F | 前端 | 低·是·— |
| TW-02 计划分析 | 钮 L169 | `planOp→plans.analyze{prompt,sessionKey?}`；agent 未暴露 | M | 新增 | 低·是·— |
| TW-03 计划落库 | 钮 L170 | `planOp→plans.create{prompt,sessionKey?}`；agent 未暴露 | M | 新增 | 中·否·无 |
| TW-04 planRunId | 输 L173 | `planRunId` 草稿 | F | 前端 | 低·是·— |
| TW-05 计划清单 | 钮 L174 | `planChecklist→plans.checklist{runId,sessionKey?}`；agent 未暴露 | M | 新增 | 低·是·— |
| TW-06 taskId | 输 L177 | `taskId` 草稿 | F | 前端 | 低·是·— |
| TW-07 暂停长任务 | 钮 L178 | `taskOp→long_running.pause{taskId}`；agent 未暴露 | M | 新增 | 高·是·可 |
| TW-08 续跑长任务 | 钮 L179 | `taskOp→long_running.resume{taskId}`；agent 未暴露 | M | 新增 | 高·否·无 |
| TW-09 建检查点 | 钮 L180 | `taskOp→long_running.checkpoint{taskId}`；agent 未暴露 | M | 新增 | 中·否·可 |
| TW-10 回放检查点 | 钮 L181 | `taskOp→tasks.checkpoint.replay{taskId}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| TW-11 放弃检查点 | 钮 L182 | `taskOp→tasks.checkpoint.abandon{taskId}`；agent 未暴露 | M | 禁模 | 高·否·无 |

#### webui/src/views/TeamBoardView.vue（A/F/M=1/2/1）
| ID·动作 | 入口·位置 | 调用链→后端/实际 agent 工具（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| TB-01 网格/看板视图 | 钮 L10,19 | `setViewMode('grid'\|'kanban')→saveTeamBoardViewMode(localStorage)` | F | 前端 | 低·是·可 |
| TB-02 刷新团队 | 钮 L29 | `refresh→useTeamBoard`；ToolRegistry `team_board action=members {session?}`（`workbench.rs:370-407`） | A | 复用 | 低·是·— |
| TB-03 治理会话过滤 | 输 L45 | `govSession` 草稿 | F | 前端 | 低·是·— |
| TB-04 读取治理事件 | 钮 L46 | `loadGovernance→governance.events{limit:40,session?}`；agent 未暴露 | M | 新增 | 低·是·— |

#### webui/src/views/TerminalView.vue（A/F/M=8/3/0）
| ID·动作 | 入口·位置 | 调用链→后端/实际 agent 工具（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| TE-01 专注模式 | 钮 L21 | `focusMode` 本地 | F | 前端 | 低·是·可 |
| TE-02 中断进程 | 钮 L26 | `interrupt`；ToolRegistry `terminal action=key {terminalId,sequence:'ctrl-c'}`（`terminal.rs:1190-1200`）；agent 规范参数必须显式使用 `terminal_id` | A | 复用 | 高·否·无 |
| TE-03 重启终端 | 钮 L29 | `restart→kill+spawn`；`terminal action=kill` 后 `action=spawn {root/roots?}`；agent 规范参数必须显式使用 `terminal_id` | A | 复用 | 高·否·无 |
| TE-04 终止终端 | 钮 L32 | `kill`；`terminal action=kill {terminalId}`（`:1242-1251`）；agent 规范参数必须显式使用 `terminal_id` | A | 复用 | 高·否·无 |
| TE-05 命令草稿 | 输 L59 | `command` 草稿 | F | 前端 | 低·是·— |
| TE-06 发送命令 | 表 L59 | `send`；`terminal action=input {terminalId,data}`（`:1178-1188`）；agent 规范参数必须显式使用 `terminal_id` | A | 复用 | 高·否·无 |
| TE-07 Ctrl+C 中断 | 键 L70 | 同 TE-02（按钮↔快捷键）；agent 规范参数必须显式使用 `terminal_id` | A | 复用 | 高·否·无 |
| TE-08 查询终端状态 | 钮 L84 | `refreshTerminalStatus`；`terminal action=status {terminalId}`（`:1230-1240`）；agent 规范参数必须显式使用 `terminal_id` | A | 复用 | 低·是·— |
| TE-09 后端命令草稿 | 输 L86 | `backendCommand` 草稿 | F | 前端 | 低·是·— |
| TE-10 指定后端执行 | 表 L86 | `runBackend(false)→terminal.backend.exec{cmd,cwd?}`此后端命令；agent 可用 `shell_exec{command:cmd,cwd?}` | A | 复用 | 高·否·无 |
| TE-11 自动后端执行 | 钮 L96 | `runBackend(true)→terminal.backend.auto{cmd,cwd?}`；agent 可用 `shell_exec{command:cmd,cwd?}`；只复用执行命令语义，不克隆前端 backend 自动选择 | A | 复用 | 高·否·无 |

#### webui/src/views/ToolsView.vue（A/F/M=0/12/5）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| TV-01 全量加载 | 钮 L10 | `loadAll→tools.catalog/tools.patch.get/mcp.tools.list{cachedOnly:true}`；agent 未暴露 | M | 新增 | 低·是·— |
| TV-02 探测 MCP | 钮 L13 | `probeMcp→mcp.tools.list{}`；agent 未暴露 | M | 新增 | 中·否·— |
| TV-03 打开未决台账 | 钮 L16 | `openLedger→router query ledger=unresolved` | F | 前端 | 低·是·— |
| TV-04 刷新台账 | 钮 L45 | `loadLedger→tools.ledger.list{state:unknown\|started,limit:100}`；agent 未暴露 | M | 新增 | 低·是·— |
| TV-05 关闭台账 | 钮 L48 | `closeLedger→router.replace` | F | 前端 | 低·是·— |
| TV-06 开始核销 | 钮 L82 | `startResolve(row)`（v-for 一次） | F | 前端 | 低·是·— |
| TV-07 核销结论 | 选 L85 | `ledgerResolution` 草稿 | F | 前端 | 低·是·— |
| TV-08 核销理由 | 输 L90 | `ledgerReason` 草稿 | F | 前端 | 低·是·— |
| TV-09 确认核销 | 钮 L95 | `confirmResolve→tools.ledger.resolve{idem_key,resolution,reason}`；agent 未暴露 | M | 新增 | 高·否·无 |
| TV-10 取消核销 | 钮 L97 | `cancelResolve` | F | 前端 | 低·是·可 |
| TV-11 搜索工具 | 输 L111 | `search` 本地过滤 | F | 前端 | 低·是·— |
| TV-12 来源过滤 | 钮 L120 | `sourceFilter=f.id`（v-for 一次） | F | 前端 | 低·是·— |
| TV-13 状态过滤 | 钮 L130 | `statusFilter=f.id`（v-for 一次） | F | 前端 | 低·是·— |
| TV-14 启停工具 | 选 L162,206 | `toggleTool/toggleActiveTool→tools.patch.set{disabled}`（同语义两处）；agent 未暴露 | M | 新增 | 高·是·可 |
| TV-15 工具详情 | 钮 L167 | `openDetail(tool)`（v-for 一次） | F | 前端 | 低·是·— |
| TV-16 关闭详情 | 钮 L181,188 | `activeTool=null`（遮罩与按钮同语义） | F | 前端 | 低·是·可 |
| TV-17 打开 MCP 页 | 链 L170 | `RouterLink /mcp` | F | 前端 | 低·是·— |

#### webui/src/views/UsageView.vue（A/F/M=0/2/1）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| US-01 USD/CNY | 钮 L19,25 | `setCurrency→localStorage` | F | 前端 | 低·是·可 |
| US-02 导出 CSV | 钮 L29 | `exportCsv→buildUsageCsv→Blob 下载` 本地 | F | 前端 | 低·是·— |
| US-03 刷新用量 | 钮 L32 | `refresh→loadData + loadHeatmap(true)→usage.query/usage.status/usage.daily{days:84}`；agent 未暴露 | M | 新增 | 低·是·— |

#### webui/src/views/WallpaperView.vue（A/F/M=0/8/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| WA-01 清除壁纸 | 钮 L9 | `clearWallpaper→clearWallpaperFromBody/clearStoredWallpaper` | F | 前端 | 低·是·可 |
| WA-02 沉浸预览 | 钮 L12 | `immersive=true` | F | 前端 | 低·是·可 |
| WA-03 应用预设 | 钮 L23 | `applyPreset→applyWallpaperGuarded+persistPreset`（v-for 一次） | F | 前端 | 低·是·可 |
| WA-04 选择图片 | 件 L36 | `onImagePick→FileReader→applyToBody+persistImage` | F | 前端 | 低·否·可 |
| WA-05 选择视频 | 件 L40 | `onVideoPick→URL.createObjectURL`（仅本会话） | F | 前端 | 低·否·可 |
| WA-06 应用本地背景 | 钮 L50 | `applyToBody(localWallpaper)→applyWallpaperGuarded` | F | 前端 | 低·是·可 |
| WA-07 遮罩强度 | 输 L60,68 | `onVeilInput→persistWallpaperVeil+applyWallpaperVeil/applyToBody`（v-model+input 同一次） | F | 前端 | 低·是·可 |
| WA-08 退出沉浸 | 钮 L75 | `immersive=false` | F | 前端 | 低·是·可 |

#### webui/src/views/WorkspaceEditorView.vue（A/F/M=10/7/1）
| ID·动作 | 入口·位置 | 调用链→后端/实际 agent 工具（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| WE-01 专注模式 | 钮 L16 | `focusMode` 本地 | F | 前端 | 低·是·可 |
| WE-02 刷新目录 | 钮 L21 | `loadTree`；ToolRegistry `list_dir {path}`（`builtin.rs:147`） | A | 复用 | 低·是·— |
| WE-03 保存全部 | 钮 L24 | `saveAll→逐个 saveTab`；`write_file {path,content,projectPath?}` | A | 复用 | 高·否·可 |
| WE-04 上级目录 | 钮 L37 | `goUp→loadTree(parent)`；`list_dir {path}` | A | 复用 | 低·是·— |
| WE-05 打开目录/文件 | 钮 L43 | `onEntry`：目录 `list_dir{e.path}`；文件 `read_file {path,projectPath?}`（v-for 一次） | A | 复用 | 低·是·— |
| WE-06 切换标签 | 钮 L66 | `activePath=t.path`（v-for 一次） | F | 前端 | 低·是·— |
| WE-07 关闭标签 | 钮 L69 | `closeTab(t.path)`（v-for 一次） | F | 前端 | 低·是·可 |
| WE-08 编辑文件内容 | 输 L73,76 | `activeContent→markDirty`（v-model+input 同一次） | F | 前端 | 低·是·可 |
| WE-09 保存当前文件 | 钮 L81 | `saveTab`；`write_file {path,content,projectPath?}` | A | 复用 | 高·否·可 |
| WE-10 codeQuery | 输 L93 | `codeQuery` 草稿 | F | 前端 | 低·是·— |
| WE-11 建索引 | 钮 L94 | `codeIntelOp('codeintel.index')`；ToolRegistry `code_intel {action:'index',workspace?}`（`code_intel.rs:7-40`） | A | 复用 | 中·否·— |
| WE-12 混合检索 | 钮 L95 | `codeIntelOp('codeintel.search')`；`code_intel {action:'search',query,workspace?,max?}` | A | 复用 | 低·是·— |
| WE-13 符号查询 | 钮 L96 | `codeIntelOp('codeintel.symbols')`；`code_intel {action:'symbols',query,workspace?,max?}` | A | 复用 | 低·是·— |
| WE-14 复用查询 | 输 L108 | `reuseQuery` 草稿 | F | 前端 | 低·是·— |
| WE-15 复用类型 | 选 L115 | `reuseKind` 草稿 | F | 前端 | 低·是·— |
| WE-16 复用检索 | 钮 L123 | `reuseSearch→code.reuse.search{workspace?,query,kind?,limit:20}`；agent 可用 `reuse_search{workspace?,query,kind?,limit:20}` | A | 复用 | 低·是·— |
| WE-17 Enter 复用检索 | 键 L113 | 同 WE-16（按钮↔快捷键）；agent 可用 `reuse_search{workspace?,query,kind?,limit:20}` | A | 复用 | 低·是·— |
| WE-18 重建复用索引 | 钮 L126 | `rebuildReuse→code.reuse.rebuild{workspace?}`；agent 未暴露 | M | 新增 | 中·否·— |

### components/settings

#### webui/src/components/settings/AssistantPanel.vue（A/F/M=0/1/4）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| AS-01 重试加载 | 钮 L308,330 | `load→assistant.scope.get + assistant.prefs.list`（同语义两处）；agent 未暴露 | M | 新增 | 低·是·— |
| AS-02 设置作用域 | 钮 L343,353 | `setScope(global\|project)→assistant.scope.set{scope,workspace?}`；agent 未暴露 | M | 新增 | 中·是·可 |
| AS-03 项目工作区路径 | 输 L359 | `workspaceDraft` 草稿 | F | 前端 | 低·是·— |
| AS-04 取消钉住 | 钮 L398 | `unpin→assistant.prefs.unpin{text}`（v-for 一次）；agent 未暴露 | M | 新增 | 中·是·可 |
| AS-05 钉住偏好 | 钮 L439 | `pin→assistant.prefs.pin{text}`（v-for 一次）；agent 未暴露 | M | 新增 | 中·否·无 |

#### webui/src/components/settings/BudgetPanel.vue（A/F/M=0/2/2）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| BP-01 token 阈值 | 输 L142 | `formTokens` 草稿 | F | 前端 | 低·是·— |
| BP-02 USD 阈值 | 输 L150 | `formUsd` 草稿 | F | 前端 | 低·是·— |
| BP-03 保存预算 | 钮 L159 | `save→usage.budget.set{session,thresholdTokens?,thresholdUsd?}→usage.budget.get`；agent 未暴露 | M | 新增 | 中·是·可 |
| BP-04 清空预算 | 钮 L160 | `clearBudget→usage.budget.set{session,thresholdTokens:0,thresholdUsd:0}`；agent 未暴露 | M | 新增 | 高·是·可 |

#### webui/src/components/settings/CrossProjectMemoryPanel.vue（A/F/M=0/1/2）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| CP-01 跨项目查询 | 输 L287 | `query` 草稿 | F | 前端 | 低·是·— |
| CP-02 提交查询 | 表 L285 | `search→memory.cross_project.search{query,limit:8}`；agent 未暴露 | M | 新增 | 低·是·— |
| CP-03 展开命中上下文 | 钮 L325 | `toggleExpand`：折叠本地；展开 `memory.cross_project.expand{project,file,line}`（v-for 一次）；agent 未暴露 | M | 新增 | 低·是·可 |

#### webui/src/components/settings/CustomProvidersSection.vue（A/F/M=0/17/8）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| CU-01 打开新建 | 钮 L651 | `openCreate` | F | 前端 | 低·是·— |
| CU-02 刷新供应商 | 钮 L663 | `load→providers.custom.list{}`；agent 未暴露 | M | 新增 | 低·是·— |
| CU-03 激活供应商 | 钮 L712 | `activate→onboarding.llmProfile.activate{profileId}`（v-for 一次）；agent 未暴露 | M | 新增 | 高·否·无 |
| CU-04 打开编辑 | 钮 L719 | `openEdit(row)` | F | 前端 | 低·是·— |
| CU-05 启停供应商 | 钮 L729 | `toggleEnabled/setEnabled→providers.custom.setEnabled{id,enabled,force}`（v-for 一次）；agent 未暴露 | M | 新增 | 高·是·可 |
| CU-06 删除预检 | 钮 L736 | `beginDelete→providers.custom.remove{id,dryRun:true}`（v-for 一次）；agent 未暴露 | M | 新增 | 中·是·— |
| CU-07 label | 输 L784 | `form.label` 草稿 | F | 前端 | 低·是·— |
| CU-08 protocol | 选 L797 | `form.protocol` 草稿 | F | 前端 | 低·是·— |
| CU-09 baseUrl | 输 L812 | `form.baseUrl` 草稿 | F | 前端 | 低·是·— |
| CU-10 modelsText | 输 L837 | `form.modelsText` 草稿 | F | 前端 | 低·是·— |
| CU-11 apiKey | 输 L862 | `form.apiKey` 草稿（不入报告值） | F | 前端 | 低·是·— |
| CU-12 headersText | 输 L876 | `form.headersText` 草稿 | F | 前端 | 低·是·— |
| CU-13 proxy | 输 L900 | `form.proxy` 草稿 | F | 前端 | 低·是·— |
| CU-14 timeoutSecs | 输 L913 | `form.timeoutSecs` 草稿 | F | 前端 | 低·是·— |
| CU-15 保存后激活 | 选 L938 | `form.activate` 草稿 | F | 前端 | 低·是·— |
| CU-16 开始验证 | 钮 L998 | `startValidation→providers.validate{protocol,baseUrl,model,apiKey?,headers,proxy,timeoutSecs,providerId,requestId}`；agent 未暴露 | M | 新增 | 中·否·— |
| CU-17 取消验证 | 钮 L998（同按钮验证中） | `cancelValidation→providers.validate.cancel{requestId}`；agent 未暴露 | M | 新增 | 中·是·无 |
| CU-18 关闭编辑器 | 钮 L772,1007 | `closeEditor`（同语义两处） | F | 前端 | 低·是·可 |
| CU-19 Esc 关闭编辑器 | 键 L758,578 | 同 CU-18（按钮↔快捷键） | F | 前端 | 低·是·可 |
| CU-20 保存供应商 | 钮 L1016 | `requestSave→save→providers.custom.upsert{id?,label,protocol,baseUrl,models,apiKey?,headers,proxy,timeoutSecs,enabled:true,activate}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| CU-21 取消确认 | 钮 L1076 | `confirmState=null` | F | 前端 | 低·是·可 |
| CU-22 Esc 取消确认 | 键 L1039,588 | 同 CU-21（按钮↔快捷键） | F | 前端 | 低·是·可 |
| CU-23 确认保存/删除/停用 | 钮 L1079 | `onConfirmPrimary`：save→upsert；delete→providers.custom.remove{id,force:true}；disable→setEnabled{force:true}；agent 未暴露 | M | 禁模 | 高·否·无 |
| CU-24 编辑器 Tab 焦点循环 | 键 L758,561 | `onEditorKeydown/trapFocus Tab` | F | 前端 | 低·是·— |
| CU-25 确认框 Tab 焦点循环 | 键 L1039,561 | `onConfirmKeydown/trapFocus Tab` | F | 前端 | 低·是·— |

#### webui/src/components/settings/DataMigrationPanel.vue（A/F/M=0/10/17）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| DM-01 刷新迁移来源 | 钮 L936 | `refreshSources`：gateway `migration.sources.list{}`；桌面则原生 `migrationSummary`；均非 agent 工具 | M | 新增 | 低·是·— |
| DM-02 修复档案合并 | 钮 L956 | `repairProfileConsolidation→desktopBridge.retryProfileConsolidation`；非 RPC | M | 禁模 | 高·否·无 |
| DM-03 恢复技术详情折叠 A | 折 L960 | 原生 `details` | F | 前端 | 低·是·可 |
| DM-04 选择旧数据目录 | 钮 L974 | `chooseLegacyAgentDataLocation` 桌面桥；非 RPC | M | 禁模 | 高·否·无 |
| DM-05 恢复技术详情折叠 B | 折 L978 | 原生 `details` | F | 前端 | 低·是·可 |
| DM-06 技术关注折叠 | 折 L984 | 原生 `details` | F | 前端 | 低·是·可 |
| DM-07 上次结果技术详情 | 折 L1003 | 原生 `details` | F | 前端 | 低·是·可 |
| DM-08 重查上次来源 | 钮 L1014 | `recheckLastSource→desktopBridge.migrationSummary{source}`；非 RPC | M | 新增 | 中·否·— |
| DM-09 迁移后重启 | 钮 L1024 | `restartAfterMigration→platform.gateway.retryStartup/getStatus`；非 RPC | M | 禁模 | 高·否·无 |
| DM-10 打开备份目录 | 钮 L1032 | `revealBackups→desktopBridge.revealRecoveryPath{target:'backups'}`；非 RPC | M | 禁模 | 中·否·无 |
| DM-11 忽略上次结果 | 钮 L1036 | `dismissLastResult→desktopBridge.migrationDismissLastResult`；非 RPC | M | 新增 | 中·是·无 |
| DM-12 浏览迁移来源 | 钮 L1062,1111 | `browseSource(kind)→desktopBridge.migrationBrowseSource{kind}`（同语义两处）；非 RPC | M | 禁模 | 中·否·无 |
| DM-13 预览迁移候选 | 钮 L1084 | `previewCandidate`：gateway `migration.sources.preview{candidateId}`；桌面 `migrationSummary{source}`；均非 agent 工具 | M | 新增 | 低·是·— |
| DM-14 候选技术详情 | 折 L1149 | 原生 `details` | F | 前端 | 低·是·可 |
| DM-15 允许覆盖 | 选 L1181 | `overwrite` 草稿 | F | 前端 | 高·是·— |
| DM-16 迁移摘要技术详情 | 折 L1186 | 原生 `details` | F | 前端 | 低·是·可 |
| DM-17 重置预览 | 钮 L1211 | `resetPreview` | F | 前端 | 低·是·可 |
| DM-18 执行迁移 | 钮 L1220 | `runMigration→desktopBridge.migrationRun{overwrite,previewId}`；非 RPC，写用户档案 | M | 禁模 | 高·否·无 |
| DM-19 打开“重置当前设置”清理 | 钮 L1243 | `openCleanup('reset-current-settings')→inspectDesktopCleanup{mode}`；非 RPC | M | 禁模 | 高·否·无 |
| DM-20 打开“删除当前档案”清理 | 钮 L1252 | `openCleanup('delete-current-profile')`；非 RPC | M | 禁模 | 高·否·无 |
| DM-21 打开“删除全部用户数据”清理 | 钮 L1261 | `openCleanup('delete-all-user-data')`；非 RPC | M | 禁模 | 高·否·无 |
| DM-22 清理风险确认 | 选 L1301 | `cleanupAcknowledged` 草稿 | F | 前端 | 高·是·— |
| DM-23 清理确认文本 | 输 L1310 | `cleanupConfirmation` 草稿 | F | 前端 | 高·是·— |
| DM-24 打开清理目标目录 | 钮 L1318 | `revealCleanupLocation→desktopBridge.revealDesktopUserData`；非 RPC | M | 禁模 | 中·否·无 |
| DM-25 取消清理 | 钮 L1326 | `cancelCleanup→discardDesktopCleanup{previewId}`；非 RPC | M | 新增 | 低·是·可 |
| DM-26 执行清理 | 钮 L1336 | `applyCleanup→applyDesktopCleanup{previewId,acknowledged,confirmation}`；非 RPC，可删用户数据 | M | 禁模 | 高·否·无 |
| DM-27 重开清理预览 | 钮 L1340 | `openCleanup(cleanupReport.mode)`；非 RPC | M | 禁模 | 高·否·无 |

#### webui/src/components/settings/DesktopRuntimePanel.vue（A/F/M=0/0/6）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| DR-01 刷新运行时状态 | 钮 L227 | `loadStatus→platform.gateway.getStatus`；桌面桥非 RPC | M | 新增 | 低·是·— |
| DR-02 显示日志 | 钮 L231 | `revealLog→platform.gateway.revealLog`；桌面桥非 RPC | M | 禁模 | 中·否·无 |
| DR-03 重启网关 | 钮 L235 | `restartGateway→platform.gateway.retryStartup`；非 RPC | M | 禁模 | 高·否·无 |
| DR-04 重读桌面偏好 | 钮 L316 | `loadDesktopPreferences→platform.settings.getDesktopPreferences`；非 RPC | M | 新增 | 低·是·— |
| DR-05 保存关窗行为 | 选 L292 | `saveCloseBehavior→saveDesktopPreferences{mainWindowCloseBehavior:value}`；非 RPC | M | 禁模 | 高·是·可 |
| DR-06 保存预览模式 | 选 L362 | `savePreviewMode→saveDesktopPreferences{workbenchPreviewMode:value}`；非 RPC | M | 禁模 | 中·是·可 |

#### webui/src/components/settings/GlassLab.vue（A/F/M=0/4/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| GL-01 重置玻璃参数 | 钮 L13 | `onReset→resetGlassParams` 本地持久化 | F | 前端 | 低·是·可 |
| GL-02 选择玻璃场景 | 钮 L20 | `setGlassScene(scene)`（v-for 一次） | F | 前端 | 低·是·可 |
| GL-03 调整玻璃参数 | 输 L35,46 | `onInput(def.key)→setGlassParam(key,value)`（v-for 一次） | F | 前端 | 低·是·可 |
| GL-04 导出 JSON 折叠 | 折 L52 | 原生 `details` | F | 前端 | 低·是·可 |

#### webui/src/components/settings/KnowledgeBasePanel.vue（A/F/M=3/4/1）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| KB-01 展开灌入 | 钮 L160 | `showIngest` | F | 前端 | 低·是·可 |
| KB-02 灌入标题 | 输 L166 | `ingestTitle` 草稿 | F | 前端 | 低·是·— |
| KB-03 灌入正文 | 输 L167 | `ingestText` 草稿 | F | 前端 | 低·是·— |
| KB-04 提交灌入 | 钮 L170 | `doIngest→kb.ingest{title,text}`；agent 可用 `kb_ingest{title,text}` | A | 复用 | 中·否·无 |
| KB-05 检索词 | 输 L177 | `query` 草稿 | F | 前端 | 低·是·— |
| KB-06 检索 | 钮 L184 | `search→kb.search{query,topK:8}`；agent 可用 `kb_search{query,top_k:8}` | A | 复用 | 低·是·— |
| KB-07 Enter 检索 | 键 L182 | 同 KB-06（按钮↔快捷键）；agent 可用 `kb_search{query,top_k:8}` | A | 复用 | 低·是·— |
| KB-08 删除文档 | 钮 L210 | `removeDoc→kb.delete{doc_id}`（v-for 一次）；agent 未暴露 | M | 禁模 | 高·否·无 |

#### webui/src/components/settings/LicensePanel.vue（A/F/M=0/3/4）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| LI-01 邮箱 | 输 L174 | `email` 草稿 | F | 前端 | 低·是·— |
| LI-02 密码 | 输 L184 | `password` 草稿（不入报告值） | F | 前端 | 低·是·— |
| LI-03 邀请码 | 输 L194 | `inviteCode` 草稿 | F | 前端 | 低·是·— |
| LI-04 提交激活表单 | 表 L171 | `activate→platform.license.activate{email,password?\|inviteCode?}`；非网关 RPC | M | 禁模 | 高·否·无 |
| LI-05 点击激活 | 钮 L203 | 同 LI-04（表单↔按钮两个入口） | M | 禁模 | 高·否·无 |
| LI-06 刷新许可证 | 钮 L215 | `refresh→platform.license.refresh`；非网关 RPC | M | 新增 | 中·否·— |
| LI-07 注销许可证 | 钮 L225 | `logout→platform.license.logout`；非网关 RPC | M | 禁模 | 高·否·无 |

#### webui/src/components/settings/MemoryLayersPanel.vue（A/F/M=0/5/10）
| ID·动作 | 入口·位置 | 调用链→后端/实际 agent 工具（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| ML-01 刷新经验台账 | 钮 L471 | `loadRecent→memory.list{limit:20}`；ToolRegistry `memory_list {kind:'pitfall',limit:20}`（`memory_tools.rs:92-118`；种类是 UI 已写死 pitfall 的近似映射）；UI 要全类型最近 20 条；`memory_list` 必须指定单一 kind，分类型读取不等价 | M | 新增 | 低·是·— |
| ML-02 经验标题 | 输 L476 | `recentTitle` 草稿 | F | 前端 | 低·是·— |
| ML-03 经验正文 | 输 L477 | `recentBody` 草稿 | F | 前端 | 低·是·— |
| ML-04 保存经验 | 钮 L478 | `saveMemory`；ToolRegistry `memory_save {title,body,kind:'pitfall',signature?}`（`:15-56`）；UI 含 `source:"user"` 等元数据；Rust/Python `memory_save` 均不能完整表达 | M | 新增 | 中·条·可 |
| ML-05 注入快照 | 钮 L490 | `loadInject→memory.inject.last{}`；agent 未暴露 | M | 新增 | 低·是·— |
| ML-06 刷新治理条目 | 钮 L565 | `loadEntries→memory.entries{limit:50,offset:0,kind?,status?}`；agent 未暴露 | M | 新增 | 低·是·— |
| ML-07 类型过滤 | 选 L603 | 同 ML-06 带 `kind`；agent 未暴露 | M | 新增 | 低·是·— |
| ML-08 状态过滤 | 选 L610 | 同 ML-06 带 `status`；agent 未暴露 | M | 新增 | 低·是·— |
| ML-09 验证/取消验证 | 钮 L654 | `validateEntry→memory.validate{id,validated:!entry.validated}`（v-for 一次）；agent 未暴露 | M | 新增 | 中·是·可 |
| ML-10 删除条目 | 钮 L662 | `deleteEntry→confirm→memory.delete{id}`（v-for 一次）；agent 未暴露 | M | 禁模 | 高·否·无 |
| ML-11 选择记忆层 | 钮 L681 | `selectLayer(id)`（v-for 一次） | F | 前端 | 低·是·— |
| ML-12 sensory sessionKey | 输 L689 | `sessionKey` 草稿 | F | 前端 | 低·是·— |
| ML-13 层内查询 | 输 L694 | `query` 草稿 | F | 前端 | 低·是·— |
| ML-14 层内检索 | 钮 L700 | `search→SEARCH_METHODS[layer]{query,limit:20,sessionKey?/category:'user'}`；四层通用命令未暴露，仅长期记忆可另用 `memory_search` | M | 新增 | 低·是·— |
| ML-15 Enter 层内检索 | 键 L698 | 同 ML-14（按钮↔快捷键） | M | 新增 | 低·是·— |

#### webui/src/components/settings/MemoryLearningGroup.vue（A/F/M=0/0/2）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| MG-01 Dream 开关 | 选 L108 | `onDreamChange→ml.setDream→config.patch.safe{patches:{'memory.dream.enabled':on,'memory.dream.auto_schedule':on}}`；agent 未暴露 | M | 禁模 | 高·是·可 |
| MG-02 自学习开关 | 选 L128 | `onSelfLearningChange→ml.setSelfLearning→config.patch.safe{patches:{'squilla_router.self_learning.enabled':on}}`；agent 未暴露 | M | 禁模 | 高·是·可 |

#### webui/src/components/settings/MultimodalCapabilitiesPanel.vue（A/F/M=0/4/3）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| MM-01 重试加载 | 钮 L17 | `load→models.profiles.list{}`；agent 未暴露 | M | 新增 | 低·是·— |
| MM-02 选择模型档案 | 选 L27 | `onProfileChange(id)→applyProfile` | F | 前端 | 低·是·— |
| MM-03 能力开关组 | 选 L47 | `form[item.key]=$event`（v-for 一次） | F | 前端 | 低·是·— |
| MM-04 端点/自定义参数 | 输 L64,75 | `form[field.key]`（input/textarea 同语义参数编辑） | F | 前端 | 低·是·— |
| MM-05 保存能力 | 钮 L87 | `save→models.profiles.set_capabilities{id,capabilities:{declared:true,text:true,image_*,video_*,audio_*}}`；agent 未暴露 | M | 新增 | 高·否·无 |
| MM-06 重置能力 | 钮 L94 | `reset→models.profiles.set_capabilities{id,reset:true}`；agent 未暴露 | M | 新增 | 高·是·可 |
| MM-07 高级参数折叠 | 折 L54 | 原生 `details` | F | 前端 | 低·是·可 |

#### webui/src/components/settings/ProfileCard.vue（A/F/M=0/1/1）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| PF-01 对话原文 | 输 L76 | `raw` 草稿 | F | 前端 | 低·是·— |
| PF-02 分析画像 | 钮 L84 | `analyze→agent.profile.analyze{messages:[{role,content}]}`；agent 未暴露 | M | 新增 | 中·否·— |

#### webui/src/components/settings/RecentActivityPanel.vue（A/F/M=0/0/1）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| RA-01 刷新活动 | 钮 L146 | `refresh→activity.recent{limit:50}`；agent 未暴露 | M | 新增 | 低·是·— |

#### webui/src/components/settings/SandboxSettingsPanel.vue（A/F/M=4/6/23）
| ID·动作 | 入口·位置 | 调用链→后端/实际 agent 工具（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SS-01 重试加载策略 | 钮 L34 | `load→sandbox.policy.get/defaults/run_mode.preference.get`；agent 未暴露 | M | 新增 | 低·是·— |
| SS-02 选择安全模式 | 钮 L50 | `selectSafeMode→setDefaultRunMode('safe')→sandbox.run_mode.preference.set{runMode:'safe'}；安装链另调 sandbox.setup.*`；agent 未暴露 | M | 新增 | 高·否·无 |
| SS-03 选择完整模式 | 钮 L58 | `selectFullMode→setDefaultRunMode('full')→sandbox.run_mode.preference.set{runMode:'full'}`；agent 未暴露 | M | 禁模 | 高·是·可 |
| SS-04 切换文件/命令/网络/运行时 | 钮 L83,88,93,98 | `activeView=files\|commands\|network\|runtimes` | F | 前端 | 低·是·— |
| SS-05 返回总览 | 钮 L164 | `activeView='overview'` | F | 前端 | 低·是·— |
| SS-06 浏览器 URL | 输 L133 | `browserUrl` 草稿 | F | 前端 | 低·是·— |
| SS-07 打开/导航浏览器 | 钮 L138 | `openBrowser`；agent `browser action=open {url}` | A | 复用 | 中·否·无 |
| SS-08 Enter 打开浏览器 | 键 L136 | 同 SS-07（按钮↔快捷键） | A | 复用 | 中·否·无 |
| SS-09 浏览器截图 | 钮 L141 | `captureBrowser`；agent `browser action=screenshot {out}`；既有 CDP 会话须映射 `browser_id=sessionId`；截图须 `out`，evaluate 须 `js`，close 必须带 `browser_id` | A | 复用 | 低·是·— |
| SS-10 关闭浏览器 | 钮 L144 | `closeBrowser`；agent `browser action=close {}`；既有 CDP 会话须映射 `browser_id=sessionId`；截图须 `out`，evaluate 须 `js`，close 必须带 `browser_id` | A | 复用 | 中·是·无 |
| SS-11 运行时总开关 | 选 L175 | `flushSectionSave('runtimes')→sandbox.policy.update{basePolicyVersion,policy.runtimes.enabled}`；agent 未暴露 | M | 禁模 | 高·是·可 |
| SS-12 编辑自定义禁写路径 | 输 L192,194 | `scheduleSectionSave('files')→sandbox.policy.update{basePolicyVersion,policy.files.customDenyWritePaths}`（v-for 一次）；agent 未暴露 | M | 新增 | 高·否·无 |
| SS-13 禁写路径失焦保存 | 输 L195 | `flushSectionSave('files')`（与 SS-12 编辑↔失焦两个入口）；agent 未暴露 | M | 新增 | 高·否·无 |
| SS-14 删除禁写路径 | 钮 L197 | `removeAt(...,'files')→flushSectionSave`（v-for 一次）；agent 未暴露 | M | 禁模 | 高·否·无 |
| SS-15 新禁写路径 | 输 L204 | `newFilePath` 草稿 | F | 前端 | 低·是·— |
| SS-16 添加禁写路径 | 钮 L211 | `addTextRule(...,'files')→flushSectionSave`；agent 未暴露 | M | 新增 | 高·否·无 |
| SS-17 Enter 添加禁写路径 | 键 L206 | 同 SS-16（按钮↔快捷键） | M | 新增 | 高·否·无 |
| SS-18 递归删除备份 | 选 L223 | `flushSectionSave('files')→policy.files.recursiveDeleteBackupEnabled`；agent 未暴露 | M | 禁模 | 高·是·可 |
| SS-19 备份配额编辑 | 输 L230,235 | `backupQuotaGiB→scheduleSectionSave('files')→policy.files.backupQuotaBytes`；agent 未暴露 | M | 新增 | 高·否·无 |
| SS-20 备份配额失焦保存 | 输 L236 | `flushSectionSave('files')`（与 SS-19 编辑↔失焦）；agent 未暴露 | M | 新增 | 高·否·无 |
| SS-21 系统工具策略 | 选 L246 | `flushSectionSave('commands')→policy.commands.systemTools`；agent 未暴露 | M | 禁模 | 高·是·可 |
| SS-22 阻断全部网络 | 选 L270 | `flushSectionSave('network')→policy.network.blockAllNetwork`；agent 未暴露 | M | 禁模 | 高·是·可 |
| SS-23 Python | 选 L294 | `flushSectionSave('runtimes')→policy.runtimes.python`；agent 未暴露 | M | 禁模 | 高·是·可 |
| SS-24 Node.js | 选 L295 | `flushSectionSave('runtimes')→policy.runtimes.node`；agent 未暴露 | M | 禁模 | 高·是·可 |
| SS-25 Git Bash | 选 L296 | `flushSectionSave('runtimes')→policy.runtimes.gitBash`；agent 未暴露 | M | 禁模 | 高·是·可 |
| SS-26 RuleEditor 前缀草稿 | 输 L662,665 | 同文件 render component：`emit update:modelValue`；共享定义仅计一次 | F | 前端 | 低·是·— |
| SS-27 RuleEditor 添加前缀 | 钮 L673 | `emit add→addPrefix→flushSectionSave('commands')`；agent 未暴露 | M | 新增 | 高·否·无 |
| SS-28 RuleEditor Enter 添加 | 键 L666 | 同 SS-27（按钮↔快捷键） | M | 新增 | 高·否·无 |
| SS-29 RuleEditor 删除前缀 | 钮 L659 | `emit remove→removeAt(...,'commands')`（v-for 一次）；agent 未暴露 | M | 禁模 | 高·否·无 |
| SS-30 TextRuleEditor 域名草稿 | 输 L695,698 | 同文件共享定义：`emit update:modelValue` | F | 前端 | 低·是·— |
| SS-31 TextRuleEditor 添加域名 | 钮 L706 | `emit add→addTextRule(...,'network')`；agent 未暴露 | M | 新增 | 高·否·无 |
| SS-32 TextRuleEditor Enter 添加 | 键 L699 | 同 SS-31（按钮↔快捷键） | M | 新增 | 高·否·无 |
| SS-33 TextRuleEditor 删除域名 | 钮 L692 | `emit remove→removeAt(...,'network')`（v-for 一次）；agent 未暴露 | M | 禁模 | 高·否·无 |

#### webui/src/components/settings/SettingsAdvancedPanel.vue（A/F/M=0/10/1）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SA-01 折叠实时回合 | 选 L166 | `setFold→localStorage marguerite.chat.foldLiveTurn` | F | 前端 | 低·是·可 |
| SA-02 开机自启动 | 选 L180 | `setAutostart→Tauri autostart_set{enabled}→autostart_status`；非 RPC | M | 禁模 | 高·是·可 |
| SA-03 reveal 最小毫秒 | 输 L196,200 | `revealMin→commitReveal→localStorage` | F | 前端 | 低·是·可 |
| SA-04 reveal 最大毫秒 | 输 L207,211 | `revealMax→commitReveal→localStorage` | F | 前端 | 低·是·可 |
| SA-05 审批轮询 | 选 L223 | `setApprovalPoll→localStorage` | F | 前端 | 低·是·可 |
| SA-06 RunTrace | 选 L236 | `setRunTrace→localStorage` | F | 前端 | 低·是·可 |
| SA-07 宝塔 Lab | 选 L252 | `setBaota→localStorage` | F | 前端 | 低·是·可 |
| SA-08 Desktop Control Lab | 选 L263 | `setDesktopControl→localStorage；关闭时联动 FPS=false` | F | 前端 | 低·是·可 |
| SA-09 FPS Assistant Lab | 选 L274 | `setFpsAssistant→localStorage；开启时联动 Desktop=true` | F | 前端 | 低·是·可 |
| SA-10 打开智能体配置 | 钮 L288 | `emit open-agent-configuration` | F | 前端 | 低·是·— |
| SA-11 打开数据维护 | 钮 L305 | `emit open-data-maintenance` | F | 前端 | 低·是·— |

#### webui/src/components/settings/SettingsAppearancePanel.vue（A/F/M=0/18/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| AP-01 主题 | 选 L312 | `pickTheme→appStore.setTheme`（v-for 一次） | F | 前端 | 低·是·可 |
| AP-02 环境音开关 | 选 L331 | `onAmbienceToggle→ambience.setEnabled` | F | 前端 | 低·是·可 |
| AP-03 环境音量 | 输 L343 | `onAmbienceVolume→ambience.setVolume` | F | 前端 | 低·是·可 |
| AP-04 语言 | 选 L377 | `pickLocale→appStore.setLocale`（v-for 一次） | F | 前端 | 低·是·可 |
| AP-05 工具详情显示 | 选 L410 | `pickToolDetailDisplay`（v-for 一次） | F | 前端 | 低·是·可 |
| AP-06 对话字号 | 选 L443 | `pickChatFontScale`（v-for 一次） | F | 前端 | 低·是·可 |
| AP-07 启动动画 | 选 L476 | `pickBootAnimation`（v-for 一次） | F | 前端 | 低·是·可 |
| AP-08 路由视觉特效 | 选 L495 | `setRouterVisualEffectsEnabled` | F | 前端 | 低·是·可 |
| AP-09 编辑器特效 | 选 L511 | `setComposerFxEnabled` | F | 前端 | 低·是·可 |
| AP-10 侧栏宽度预设 | 选 L541 | `chooseSidebarWidth`（v-for 一次） | F | 前端 | 低·是·可 |
| AP-11 减少侧栏宽度（点击） | 钮 L572 | `onCustomStepClick(-1)` | F | 前端 | 低·否·可 |
| AP-12 减少侧栏宽度（按住） | 拖 L566 | `startCustomStepRepeat(-1)`（与 AP-11 点击↔长按） | F | 前端 | 低·否·可 |
| AP-13 自定义宽度草稿 | 输 L578 | `customSidebarWidthDraft` | F | 前端 | 低·是·— |
| AP-14 Enter 应用宽度 | 键 L589 | `applyCustomSidebarWidth`（与 AP-17 按钮↔快捷键） | F | 前端 | 低·是·可 |
| AP-15 增加侧栏宽度（点击） | 钮 L605 | `onCustomStepClick(1)` | F | 前端 | 低·否·可 |
| AP-16 增加侧栏宽度（按住） | 拖 L599 | `startCustomStepRepeat(1)`（与 AP-15 点击↔长按） | F | 前端 | 低·否·可 |
| AP-17 应用自定义宽度 | 钮 L612 | 同 AP-14 | F | 前端 | 低·是·可 |
| AP-18 背景音乐 | 选 L638 | `setBgmEnabled` | F | 前端 | 低·是·可 |


#### webui/src/components/settings/SettingsDialog.vue（A/F/M=0/10/2）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SD-01 设置搜索 | 输 L23 | `railQuery` 本地过滤 | F | 前端 | 低·是·— |
| SD-02 Enter 选首个分区 | 键 L28 | `selectFirstRailMatch→selectSection(first.id)` | F | 前端 | 低·是·— |
| SD-03 清空搜索按钮 | 钮 L37 | `clearRailSearch` | F | 前端 | 低·是·可 |
| SD-04 Esc 清空搜索 | 键 L29 | 同 SD-03（按钮↔快捷键） | F | 前端 | 低·是·可 |
| SD-05 选择设置分区 | 钮 L62 | `selectSection(s.id)→setSection+router.replace`（v-for 一次） | F | 前端 | 低·是·— |
| SD-06 关闭设置（遮罩/按钮） | 钮 L3,89 | `requestClose`（脏稿确认） | F | 前端 | 低·是·可 |
| SD-07 Esc 关闭设置 | 键 L786 | 同 SD-06（按钮↔快捷键） | F | 前端 | 低·是·可 |
| SD-08 Ctrl/⌘+F 搜索 | 键 L786 | `onDocumentKeydown→railSearchRef.focus/select` | F | 前端 | 低·是·— |
| SD-09 Tab 焦点循环 | 键 L803 | `onDocumentKeydown Tab` 焦点圈定 | F | 前端 | 低·是·— |
| SD-10 放弃未保存修改 | 钮 L272 | `discardChanges→loadData`（重读配置）；agent 未暴露 | M | 新增 | 中·是·可 |
| SD-11 保存全部脏分区 | 钮 L280 | `saveDirtySections`：按脏项依次 `savePrivacy/saveBehavior/saveModelStrategy/saveSearch/saveMemory/saveImage/saveAudio`（`useSetupCatalog.ts:2217-2277`）；agent 未暴露整包命令 | M | 禁模 | 高·否·无 |
| SD-12 复制配置路径 | 钮 L292 | `copyDisplayPath→copyConfigPath/copyCommand` 本地 | F | 前端 | 低·是·— |

#### webui/src/components/settings/SettingsDoctorPanel.vue（A/F/M=0/2/2）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| DC-01 普通体检/重试 | 钮 L20,35 | `load(false)→doctor.status{agentId:'main',deep:false}`（同语义两处）；agent 未暴露 | M | 新增 | 低·是·— |
| DC-02 深度体检 | 钮 L24 | `load(true)→doctor.status{agentId:'main',deep:true}`；agent 未暴露 | M | 新增 | 中·否·— |
| DC-03 打开发现项设置 | 钮 L55 | `openFindingSettings→router.push(link)`（v-for 一次） | F | 前端 | 低·是·— |
| DC-04 发现详情折叠 | 折 L59 | 原生 `details`（v-for 一次） | F | 前端 | 低·是·可 |

#### webui/src/components/settings/SettingsExtensionsPanel.vue（A/F/M=0/5/1）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SX-01 页内桌宠开关 | 选 L12 | `persistPetEnabled→writePetEnabled` 本地 | F | 前端 | 低·是·可 |
| SX-02 桌面悬浮窗开关 | 选 L27 | `persistPetOverlay→setPetOverlayEnabled`→桌面桥；非 agent RPC | M | 禁模 | 中·是·可 |
| SX-03 选择皮肤 | 钮 L43 | `selectPetSkin→setCurrentSkin` 本地（v-for 一次） | F | 前端 | 低·是·可 |
| SX-04 打开宠物预览 | 链 L58 | `RouterLink /pet` | F | 前端 | 低·是·— |
| SX-05 复制 SSH 示例 | 钮 L92 | `copySshCommand→clipboard` | F | 前端 | 低·是·— |
| SX-06 打开扩展目的地 | 链 L110 | `RouterLink v-for=cta in ctas`（定义一次） | F | 前端 | 低·是·— |

#### webui/src/components/settings/SettingsHubPanel.vue（A/F/M=0/2/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SH-01 打开能力包 | 钮 L21 | `openPacks→packs.openPanel{reason:'settings-entry'}` | F | 前端 | 低·是·可 |
| SH-02 打开目的地卡 | 链 L29 | `RouterLink v-for=item in group.items`（定义一次） | F | 前端 | 低·是·— |

#### webui/src/components/settings/SettingsKeyboardPanel.vue（A/F/M=0/6/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| KB-01 取消录制按钮 | 钮 L106 | `stopRecording` | F | 前端 | 低·是·可 |
| KB-02 开始重绑 | 钮 L113 | `startRecording(def.id)→window keydown capture`（v-for 一次） | F | 前端 | 低·是·可 |
| KB-03 重置快捷键 | 钮 L114 | `reset(def.id)→shortcuts.resetBinding`（v-for 一次） | F | 前端 | 低·是·可 |
| KB-04 启用快捷键 | 选 L115 | `onToggle→shortcuts.setEnabled`（v-for 一次） | F | 前端 | 低·是·可 |
| KB-05 录制新组合键 | 键 L32,43 | `onRecordKey→eventToBinding→shortcuts.setBinding+setEnabled(true)` | F | 前端 | 低·是·可 |
| KB-06 Esc 取消录制 | 键 L48 | 同 KB-01（按钮↔快捷键） | F | 前端 | 低·是·可 |

#### webui/src/components/settings/SettingsMemoryPanel.vue（A/F/M=0/7/8）
| ID·动作 | 入口·位置 | 调用链→后端/实际 agent 工具（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SM-01 最近导入详情折叠 | 折 L941,1089,1371 | 原生 `details`（同语义多状态复用，定义一次） | F | 前端 | 低·是·可 |
| SM-02 撤销最近导入 | 钮 L968,1116,1404 | `undoRecent→memory.import.undo{schemaVersion:1,agentId:'main',receiptId,clientRequestId,expectedProvider/Model/IsLocal}`；agent 未暴露 | M | 禁模 | 高·否·可 |
| SM-03 提示词展开 | 钮 L991 | `promptOpen` | F | 前端 | 低·是·可 |
| SM-04 复制导出提示词 | 钮 L1001 | `copyPrompt→copyTextWithFallback` | F | 前端 | 低·是·— |
| SM-05 粘贴导入原文 | 输 L1020,1026 | `rawText→handleRawInput` 本地草稿 | F | 前端 | 低·是·— |
| SM-06 生成导入预览 | 钮 L1048,1071 | `requestPreview→memory.import.start{schemaVersion:1,agentId:'main',rawText,uiLocale,exportPromptVersion,expectedProvider/Model/IsLocal,clientRequestId}`（同语义两处）；agent 未暴露 | M | 新增 | 中·否·— |
| SM-07 取消分析 | 钮 L1158 | `cancelImport→memory.import.cancel{schemaVersion:1,agentId:'main',jobId,clientRequestId}`；agent 未暴露 | M | 新增 | 中·是·无 |
| SM-08 重试分析 | 钮 L1191 | `retryImport→memory.import.retry{schemaVersion:1,agentId:'main',jobId,clientRequestId,expectedProvider/Model/IsLocal}`；agent 未暴露 | M | 新增 | 中·否·— |
| SM-09 放弃分析任务 | 钮 L1200 | `discardJob→memory.import.discard{schemaVersion:1,agentId:'main',jobId}`；agent 未暴露 | M | 新增 | 中·是·可 |
| SM-10 文件 diff 折叠 | 折 L1261 | 原生 `details`（v-for 一次） | F | 前端 | 低·是·可 |
| SM-11 返回编辑/放弃预览 | 钮 L1310,1335 | `backFromPreview→discardJob/discardPreview`（同语义两处）；agent 未暴露 | M | 新增 | 中·是·可 |
| SM-12 应用预览 | 钮 L1318 | `applyPreview→memory.import.apply{schemaVersion:1,agentId:'main',previewId,candidateHash,idempotencyKey}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| SM-13 再次导入 | 钮 L1395 | `resetForAnother` 本地重置 | F | 前端 | 低·是·可 |
| SM-14 重试上一操作 | 钮 L1424 | `retryLastOperation` 按 `lastOperation` 调 info/copy/preview/apply/undo；agent 未暴露整包命令 | M | 新增 | 中·条·无 |
| SM-15 错误后返回 | 钮 L1431 | `state=preview?undo?stale-undo:preview:input` 本地 | F | 前端 | 低·是·可 |

#### webui/src/components/settings/SettingsPlanPanel.vue（A/F/M=0/0/5）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SP-01 计划审批开关 | 选 L126 | `setBool('require_approval',v)→config.plan.set{require_approval:v}`；agent 未暴露 | M | 禁模 | 高·是·可 |
| SP-02 自动拆解开关 | 选 L142 | `setBool('auto_decompose',v)→config.plan.set{auto_decompose:v}`；agent 未暴露 | M | 禁模 | 高·是·可 |
| SP-03 最大步数 | 输 L158,168 | `setNumber('max_steps',n)→config.plan.set{max_steps:n}`；agent 未暴露 | M | 新增 | 中·是·可 |
| SP-04 步超时秒数 | 输 L179,189 | `setNumber('step_timeout_secs',n)→config.plan.set{step_timeout_secs:n}`；agent 未暴露 | M | 新增 | 中·是·可 |
| SP-05 心跳间隔 | 输 L199,209 | `setNumber('heartbeat_interval_s',n)→config.plan.set{heartbeat_interval_s:n}`；agent 未暴露 | M | 新增 | 中·是·可 |

#### webui/src/components/settings/SettingsPrivacyPanel.vue（A/F/M=0/2/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| PR-01 自动捕获记忆 | 选 L39 | `emit updateMemoryAutoCapture`→父级本地草稿；保存时 `config.patch.safe memoryPatches` | F | 前端 | 低·是·可 |
| PR-02 禁用网络观测 | 选 L54 | `emit updateDisableNetworkObservability`→父级本地草稿；保存时 `config.patch.safe privacy.*` | F | 前端 | 低·是·可 |

#### webui/src/components/settings/SettingsUpdatePanel.vue（A/F/M=0/0/5）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| UP-01 检查桌面更新 | 钮 L108 | `update.check→platform.updates.check`；非网关 RPC | M | 新增 | 中·否·— |
| UP-02 打开下载器 | 钮 L119 | `openDownloader→update.launchDownloader`；非网关 RPC | M | 禁模 | 高·否·无 |
| UP-03 下载/显示安装包 | 钮 L137 | `update.download→platform.updates.download`；非网关 RPC | M | 禁模 | 高·否·无 |
| UP-04 重启安装 | 钮 L154 | `update.relaunch→platform.updates.relaunch`；非网关 RPC | M | 禁模 | 高·否·无 |
| UP-05 稍后提醒 | 钮 L164 | `update.dismiss→platform.updates.dismiss`；非网关 RPC | M | 新增 | 低·是·可 |

#### webui/src/components/settings/SetupConnectionPanel.vue（A/F/M=0/4/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| CN-01 网关 URL | 输 L131 | `wsUrl` 草稿 | F | 前端 | 低·是·— |
| CN-02 网关 token | 输 L149 | `wsToken` 草稿（不入报告值） | F | 前端 | 低·是·— |
| CN-03 连接/重连 | 钮 L165 | `connect→rpc.disconnect→rpc.connect(url,token)→waitForConnection`；是前端 socket 控制，不是后端 RPC 方法 | F | 前端 | 中·否·无 |
| CN-04 断开 | 钮 L175 | `disconnect→rpc.disconnect` 前端 socket | F | 前端 | 中·是·无 |

#### webui/src/components/settings/TaskCostPanel.vue（A/F/M=0/1/3）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| TC-01 runId | 输 L90 | `runId` 草稿 | F | 前端 | 低·是·— |
| TC-02 查询成本 | 钮 L97 | `query→usage.taskCost{runId}`；agent 未暴露 | M | 新增 | 低·是·— |
| TC-03 Enter 查询成本 | 键 L95 | 同 TC-02（按钮↔快捷键） | M | 新增 | 低·是·— |
| TC-04 最近 ID 查询 | 钮 L101 | `query(entry.run_id\|\|entry.task_id)→usage.taskCost{runId}`（v-for 一次）；agent 未暴露 | M | 新增 | 低·是·— |

#### webui/src/components/settings/TaskQueuePanel.vue（A/F/M=0/3/8）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| TQ-01 任务标题 | 输 L168 | `newTitle` 草稿 | F | 前端 | 低·是·— |
| TQ-02 任务目标 | 输 L169 | `newGoal` 草稿 | F | 前端 | 低·是·— |
| TQ-03 优先级 | 输 L170 | `newPriority` 草稿 | F | 前端 | 低·是·— |
| TQ-04 入队 | 钮 L171 | `enqueue→queue.enqueue{title,goal,priority}`；agent 未暴露 | M | 新增 | 中·否·无 |
| TQ-05 Enter 入队 | 键 L168,169 | 同 TQ-04（按钮↔快捷键，两字段同一入口定义） | M | 新增 | 中·否·无 |
| TQ-06 刷新队列 | 钮 L180 | `refresh→queue.list{}`；agent 未暴露 | M | 新增 | 低·是·— |
| TQ-07 恢复暂停任务 | 钮 L211 | `runOp('resume')→queue.resume{id}`（v-for 一次）；agent 未暴露 | M | 新增 | 高·否·无 |
| TQ-08 启动排队任务 | 钮 L212 | `runOp('start')→queue.start{id}`（v-for 一次）；agent 未暴露 | M | 新增 | 高·否·无 |
| TQ-09 上移/下移 | 钮 L213,214 | `moveStep('up'\|'down')→queue.move{id,direction}`（同语义两个方向）；agent 未暴露 | M | 新增 | 中·是·可 |
| TQ-10 取消任务 | 钮 L215 | `runOp('cancel')→confirm→queue.cancel{id}`（v-for 一次）；agent 未暴露 | M | 禁模 | 高·否·无 |
| TQ-11 暂停运行任务 | 钮 L217 | `runOp('pause')→queue.pause{id}`（v-for 一次）；agent 未暴露 | M | 新增 | 高·是·可 |

#### webui/src/components/settings/TierLedgerPanel.vue（A/F/M=0/0/2）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| TL-01 自动/锁定档位 | 钮 L193,201 | `lock('auto'\|tier)→model.tier.set{tier}`（auto+动态档一次）；agent 未暴露 | M | 新增 | 高·是·可 |
| TL-02 刷新档位台账 | 钮 L212 | `load→model.tier.get{}`；agent 未暴露 | M | 新增 | 低·是·— |

#### webui/src/components/settings/TrustCalibrationPanel.vue（A/F/M=0/3/4）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| TR-01 信任等级 | 选 L152 | `grantLevel` 草稿 | F | 前端 | 高·是·— |
| TR-02 工具目标 | 输 L157 | `grantTool` 草稿 | F | 前端 | 高·是·— |
| TR-03 模式目标 | 输 L158 | `grantMode` 草稿 | F | 前端 | 高·是·— |
| TR-04 授予信任 | 钮 L159 | `grant→trust.grant{level,tool,mode?}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| TR-05 全部撤销 | 钮 L169 | `revokeAll→confirm→trust.revoke_all{}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| TR-06 刷新信任 | 钮 L170 | `refresh→trust.list{}`；agent 未暴露 | M | 新增 | 低·是·— |
| TR-07 撤销单条 | 钮 L193 | `revoke→confirm→trust.revoke{id}`（v-for 一次）；agent 未暴露 | M | 禁模 | 高·否·无 |

#### webui/src/components/settings/UpdateSourcePanel.vue（A/F/M=0/2/4）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| US-01 更新仓库 | 输 L62 | `repoInput` 草稿 | F | 前端 | 低·是·— |
| US-02 更新分支 | 输 L75 | `branchInput` 草稿 | F | 前端 | 低·是·— |
| US-03 保存更新源 | 钮 L91 | `saveSource→update.config.set{repo,branch}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| US-04 检查更新 | 钮 L111 | `checkUpdate→update.check{}→update.config.get`；agent 未暴露 | M | 新增 | 中·否·— |
| US-05 同步 dry-run | 钮 L184 | `syncDryRun→update.syncContent{apply:false}`；agent 未暴露 | M | 新增 | 低·是·— |
| US-06 应用同步 | 钮 L248 | `applySync→confirm→update.syncContent{apply:true}`；agent 未暴露 | M | 禁模 | 高·否·无 |

### components/setup

#### webui/src/components/setup/SetupBehaviorPanel.vue（A/F/M=0/2/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SB-01 自动会话标题 | 选 L43 | `emit updateAutoSessionTitles`→父级本地草稿；保存时 `config.patch.safe` | F | 前端 | 低·是·可 |
| SB-02 回合结束通知 | 选 L57 | `setTurnNotify→useTurnNotifyPreference(localStorage)` | F | 前端 | 低·是·可 |

#### webui/src/components/setup/SetupCapabilitiesPanel.vue（A/F/M=0/10/1）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SC-01 展开能力区 | 钮 L237 | `toggle(capability.id)`（v-for 一次） | F | 前端 | 低·是·可 |
| SC-02 搜索供应商 | 选 L287 | `onSearchProviderSelect→emit updateField(search.provider)+searchProviderChange` | F | 前端 | 低·是·— |
| SC-03 搜索 API Key | 输 L322 | `emit updateField(search.apiKey)`（不入报告值） | F | 前端 | 低·是·— |
| SC-04 图像生成开关 | 选 L354 | `emit updateField(image.enabled)` | F | 前端 | 低·是·可 |
| SC-05 图像供应商 | 选 L369 | `onImageProviderSelect→emit imageProviderChange` | F | 前端 | 低·是·— |
| SC-06 使用图像推荐 | 钮 L440 | `emit useImageRecommendation(providerId)` | F | 前端 | 低·是·— |
| SC-07 图像主模型 | 选 L459 | `emit updateField(image.primary)`（SetupModelCombobox 的语义绑定，非内部按钮盘点） | F | 前端 | 低·是·— |
| SC-08 打开图像密钥编辑 | 钮 L485 | `imageKeyEditorOpen=true` | F | 前端 | 低·是·可 |
| SC-09 图像 API Key | 输 L504 | `emit updateField(image.apiKey)`（不入报告值） | F | 前端 | 低·是·— |
| SC-10 音频 API Key | 输 L534 | `emit updateField(audio.apiKey)`（不入报告值） | F | 前端 | 低·是·— |
| SC-11 重置能力 | 钮 L546 | `emit resetCapability→onboarding.capability.reset{capabilityId:name}`；agent 未暴露 | M | 禁模 | 高·否·无 |

#### webui/src/components/setup/SetupCommandBlock.vue（A/F/M=0/1/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SC-01 复制命令 | 钮 L5 | `emit copy(formattedCommand)`；`useCliInvocation.format` 仅格式化 | F | 前端 | 低·是·— |

#### webui/src/components/setup/SetupModelCombobox.vue（A/F/M=0/8/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| SM-01 输入模型 | 输 L409 | `onInput→emit update(value)` | F | 前端 | 低·是·— |
| SM-02 输入框展开目录 | 钮 L410,411 | `focus/click→openList`（聚焦/点击同语义） | F | 前端 | 低·是·可 |
| SM-03 下拉开关 | 钮 L418,428 | `toggleList` | F | 前端 | 低·是·可 |
| SM-04 点击选择模型 | 钮 L458,468 | `selectModel(model.id)→emit update+close`（v-for 一次） | F | 前端 | 低·是·可 |
| SM-05 Enter 选择模型 | 键 L340 | 同 SM-04（按钮↔快捷键） | F | 前端 | 低·是·可 |
| SM-06 使用已输入值 | 钮 L523,532 | 自由文本行 `close()`，保留当前 `value` | F | 前端 | 低·是·可 |
| SM-07 Esc 关闭目录 | 键 L316 | `onKeydown Escape→close` | F | 前端 | 低·是·可 |
| SM-08 上下键导航 | 键 L316,328 | `onKeydown ArrowUp/Down→activeIndex+scrollActiveOptionIntoView` | F | 前端 | 低·是·— |

#### webui/src/components/setup/SetupModelStrategyPanel.vue（A/F/M=0/24/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| MS-01 去供应商配置 | 钮 L466,485 | `emit goToSection('provider')`（同语义两处） | F | 前端 | 低·是·— |
| MS-02 选择路由策略卡 | 选 L508 | `emit updateStrategy(card.id)`（v-for 一次） | F | 前端 | 低·是·— |
| MS-03 路由明细折叠 | 折 L548 | 原生 `details` | F | 前端 | 低·是·可 |
| MS-04 默认档位 | 选 L571 | `emit updateRouterDefaultTier(value)` | F | 前端 | 低·是·— |
| MS-05 迁移旧 Ensemble | 钮 L603 | `emit migrateEnsembleLegacy→ensembleForm.migrateLegacyToCustom` | F | 前端 | 低·否·可 |
| MS-06 导入档位候选 | 钮 L781 | `emit importEnsembleTierCandidates→ensembleForm.importTierCandidates` | F | 前端 | 低·是·可 |
| MS-07 候选操作折叠 | 折 L810 | 原生 `details`（v-for 一次） | F | 前端 | 低·是·可 |
| MS-08 开始替换候选 | 钮 L818 | `startCandidateReplacement(candidate)`（v-for 一次） | F | 前端 | 低·是·— |
| MS-09 提升为聚合器 | 钮 L827,1081 | `promoteAggregator(candidate)→emit setEnsembleAggregator`（同语义两处） | F | 前端 | 低·是·可 |
| MS-10 删除候选 | 钮 L836 | `emit removeEnsembleCandidate(candidate)`（v-for 一次） | F | 前端 | 低·是·可 |
| MS-11 替换供应商 | 选 L863 | `changeReplacementProvider` | F | 前端 | 低·是·— |
| MS-12 取消替换 | 钮 L896 | `cancelCandidateReplacement` | F | 前端 | 低·是·可 |
| MS-13 确认替换 | 钮 L904 | `submitCandidateReplacement→emit replaceEnsembleCandidate` | F | 前端 | 低·是·可 |
| MS-14 新候选供应商 | 选 L921 | `changeCandidateProvider` | F | 前端 | 低·是·— |
| MS-15 关闭阵容编辑 | 钮 L950,1122 | `closeLineupEditors`（同语义两处） | F | 前端 | 低·是·可 |
| MS-16 提交新候选 | 钮 L959 | `submitCandidate→emit addEnsembleCandidate(provider,model,'')` | F | 前端 | 低·是·可 |
| MS-17 打开候选编辑 | 钮 L971 | `openCandidateEditor` | F | 前端 | 低·是·可 |
| MS-18 聚合器选择开关 | 钮 L1038,1059 | `toggleAggregatorPicker`（同语义两处） | F | 前端 | 低·是·可 |
| MS-19 聚合器供应商 | 选 L1093 | `changeAggregatorProvider` | F | 前端 | 低·是·— |
| MS-20 提交聚合器 | 钮 L1131 | `submitAggregator→emit setEnsembleAggregator` | F | 前端 | 低·是·可 |
| MS-21 Ensemble 高级折叠 | 折 L1152 | 原生 `details` | F | 前端 | 低·是·可 |
| MS-22 最少成功提议数 | 选 L1175 | `emit updateEnsembleMinSuccessful(Number(value))` | F | 前端 | 低·是·— |
| MS-23 全失败策略 | 选 L1204 | `emit updateEnsembleAllFailedPolicy(value)` | F | 前端 | 低·是·— |
| MS-24 固定供应商 | 选 L1247 | `changeFixedProvider→emit updateFixedProvider` | F | 前端 | 低·是·— |

#### webui/src/components/setup/SetupPresetCard.vue（A/F/M=0/2/1）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| PC-01 查看路由 | 钮 L60 | `emit goToSection('modelStrategy')` | F | 前端 | 低·是·— |
| PC-02 展开预设 | 钮 L74 | `expanded=!expanded` | F | 前端 | 低·是·可 |
| PC-03 应用预设 | 钮 L81 | `emit apply→applyProviderPreset→onboarding.provider.configure{...presetId}→config.patch providerPatches`；agent 未暴露 | M | 禁模 | 高·否·无 |

#### webui/src/components/setup/SetupProviderCatalogDialog.vue（A/F/M=0/9/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| PD-01 关闭选择器按钮 | 钮 L160 | `close()` | F | 前端 | 低·是·可 |
| PD-02 Esc 关闭选择器 | 键 L153,105 | 同 PD-01（按钮↔快捷键） | F | 前端 | 低·是·可 |
| PD-03 外点关闭选择器 | 拖 L112,128 | `onDocumentPointerDown→close(false)` | F | 前端 | 低·是·可 |
| PD-04 搜索供应商 | 输 L170 | `query` 本地过滤 | F | 前端 | 低·是·— |
| PD-05 键盘移动候选 | 键 L182,96 | `onInputKeydown ArrowUp/Down/Home/End→move` | F | 前端 | 低·是·— |
| PD-06 Enter 选择候选 | 键 L182,101 | `choose(filtered[activeIndex].providerId)` | F | 前端 | 低·是·可 |
| PD-07 选择自定义 | 钮 L207 | `emit selectCustom` | F | 前端 | 低·是·— |
| PD-08 点击选择供应商 | 钮 L234,266 | `choose(provider.providerId)`（两个列表同语义，定义一次） | F | 前端 | 低·是·可 |
| PD-09 清空搜索 | 钮 L276 | `query=''` | F | 前端 | 低·是·可 |

#### webui/src/components/setup/SetupProviderCredentialCard.vue（A/F/M=0/7/3）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| CR-01 显示凭据 | 钮 L285（未 reveal 状态） | `emit reveal→onboarding.provider.credential.reveal{providerId}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| CR-02 隐藏凭据 | 钮 L285（已 reveal 状态） | `emit hideReveal→providerForm.hideRevealedCredential` 本地 | F | 前端 | 低·是·可 |
| CR-03 开始替换凭据 | 钮 L293 | `emit replace→providerForm.startCredentialReplace` | F | 前端 | 低·是·可 |
| CR-04 删除凭据 | 钮 L302,352 | `emit removeCredential→onboarding.provider.credential.clear 或 onboarding.llmProfile.credential.clear{providerId}`（同语义两处）；agent 未暴露 | M | 禁模 | 高·否·无 |
| CR-05 新 API Key | 输 L327 | `emit updateField('api_key',value)`（不入报告值） | F | 前端 | 低·是·— |
| CR-06 显示/隐藏新 Key | 钮 L334 | `showApiKey=!showApiKey` | F | 前端 | 低·是·可 |
| CR-07 取消替换 | 钮 L343 | `emit cancelReplace` | F | 前端 | 低·是·可 |
| CR-08 测试连接 | 钮 L370,401 | `emit testConnection→probeProviderConnection→providerForm.probeConnection`；探测走 onboarding.provider.probe/llmProfile.probe（按 active/stored），agent 未暴露 | M | 新增 | 中·否·— |
| CR-09 凭据来源折叠 | 折 L434,435 | `detailsOpen=!detailsOpen` | F | 前端 | 低·是·可 |
| CR-10 API Key 环境变量 | 输 L446 | `emit updateField('api_key_env',value)` | F | 前端 | 低·是·— |

#### webui/src/components/setup/SetupProviderPanel.vue（A/F/M=0/12/5）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| PP-01 添加/关闭供应商选择器 | 钮 L707 | `toggleAddPicker` | F | 前端 | 低·是·可 |
| PP-02 选择已配置供应商 | 钮 L777,813 | `selectConfigured(providerId)→emit selectConfiguredProvider`（同语义两处） | F | 前端 | 低·是·— |
| PP-03 测试已配置供应商 | 钮 L807 | `testConfigured→probeConfiguredProvider→onboarding.provider.probe 或 onboarding.llmProfile.probe{providerId,model}`；agent 未暴露 | M | 新增 | 中·否·— |
| PP-04 删除供应商档案 | 钮 L826,1256 | `removeConfigured→confirm→onboarding.llmProfile.remove 或 active.remove{providerId,replacementProviderId?}`（同语义两处）；agent 未暴露 | M | 禁模 | 高·否·无 |
| PP-05 展开/收起供应商列表 | 钮 L839 | `listExpanded=!listExpanded` | F | 前端 | 低·是·可 |
| PP-06 激活供应商 | 钮 L876 | `activateConfigured→onboarding.llmProfile.activate{providerId,routerAction?,imageGenerationIntent}`；agent 未暴露 | M | 禁模 | 高·否·无 |
| PP-07 去模型路由 | 钮 L915,1085 | `emit goToSection('modelStrategy')`（同语义两处） | F | 前端 | 低·是·— |
| PP-08 强制刷新模型清单 | 钮 L961 | `emit refreshModels→providerForm.discoverModels{forceRefresh:true,storedProfile/draftProfile}`；agent 未暴露 | M | 新增 | 中·否·— |
| PP-09 高级供应商选项折叠 | 折 L969 | 原生 `details` | F | 前端 | 低·是·可 |
| PP-10 上下文窗口 | 输 L1017 | `emit updateContextWindow(value)` 本地草稿 | F | 前端 | 低·是·— |
| PP-11 全局设置折叠 | 折 L1028 | 原生 `details` | F | 前端 | 低·是·可 |
| PP-12 LLM 超时 | 输 L1047 | `emit updateLlmTimeout(Number(value))` 本地草稿 | F | 前端 | 低·是·— |
| PP-13 取消/关闭编辑器 | 钮 L1128,1266 | `cancelAndClose→emit cancelProviderEdit+closeAddPicker`（同语义两处） | F | 前端 | 低·是·可 |
| PP-14 Esc 关闭编辑器 | 键 L1108,256 | 同 PP-13（按钮↔快捷键） | F | 前端 | 低·是·可 |
| PP-15 编辑器 Tab 焦点循环 | 键 L1108,263 | `onEditorDialogKeydown Tab` | F | 前端 | 低·是·— |
| PP-16 图像生成 opt-in | 选 L1182 | `emit updateImageGenerationOptIn` 本地草稿 | F | 前端 | 低·是·可 |
| PP-17 保存供应商 | 钮 L1276 | `emit saveProvider→onboarding.llmProfile.upsert{...} 或 onboarding.provider.configure{...}+config.patch`；agent 未暴露 | M | 禁模 | 高·否·无 |

#### webui/src/components/setup/SetupProviderRecommendation.vue（A/F/M=1/0/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| PR-01 打开注册页 | 链 L51,75 | `href=https://tokenrhythm.studio/register target=_blank`（响应式两处同语义）；非 RPC；agent 可用 `browser{action:"open",url}` | A | 复用 | 低·是·— |

#### webui/src/components/setup/SetupTierTable.vue（A/F/M=0/4/0）
| ID·动作 | 入口·位置 | 调用链→后端（参数） | 类 | 处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|
| ST-01 档位供应商 | 选 L152,157 | `emit updateTierField(tier.name,'provider',value)`（v-for 一次） | F | 前端 | 低·是·— |
| ST-02 档位模型 | 选 L183,190 | `emit updateTierField(tier.name,'model',val)`（v-for 一次） | F | 前端 | 低·是·— |
| ST-03 思考档 | 选 L192 | `emit updateTierField(tier.name,'thinkingLevel',value)`（v-for 一次） | F | 前端 | 低·是·— |
| ST-04 图像支持 | 选 L195 | `emit updateTierField(tier.name,'supportsImage',v)`（v-for 一次） | F | 前端 | 低·是·— |

### 零动作文件（21）

以下文件已纳入分母但不产生计数行；仅容器、静态展示、类型/纯函数或无直接用户动作。

#### views（17）
- `webui/src/views/ChangelogView.vue`
- `webui/src/views/MemoryView.vue`（仅挂载设置面板，面板动作已在各自源文件计数）
- `webui/src/views/OverviewHubView.vue`
- `webui/src/views/SkillsChannelsHubView.vue`
- `webui/src/views/web/SettingsView.vue`
- `webui/src/views/chat/active-snapshot.ts`
- `webui/src/views/chat/chat-view.types.ts`
- `webui/src/views/chat/index.ts`
- `webui/src/views/chat/read-auth-token.ts`
- `webui/src/views/chat/useChatViewState.ts`
- `webui/src/views/harness/harnessViewModel.ts`
- `webui/src/views/harness/insightsViewModel.ts`
- `webui/src/views/sandbox/cardModel.ts`
- `webui/src/views/sandbox/pickLogic.ts`
- `webui/src/views/sandbox/rng.ts`
- `webui/src/views/sandbox/schedule.ts`
- `webui/src/views/sandbox/textures.ts`

#### components/settings（3）
- `webui/src/components/settings/ExpertsPanel.vue`
- `webui/src/components/settings/GatewayStatusBlock.vue`
- `webui/src/components/settings/settingsDestinations.ts`

#### components/setup（1）
- `webui/src/components/setup/ChannelBrandMark.vue`

### 不计入的静态/禁用/被导入项

- `PetOverlayView.vue:71-78`：设置菜单项明确 `disabled`，只说明悬浮窗无设置入口，不计。
- `AgentsView.vue:192`：`form.id` 在编辑态永久 `disabled`，不计；同文件 `:click.stop` 只阻止冒泡，不是独立动作。
- `LogsView.vue:718`：`onShowResult() {}` 是满足 RunTrace 合约的空实现，不计。
- `SetupProviderCredentialCard.vue:271-277`：凭据遮蔽值是 `readonly` 展示框，不计。
- `OverviewHubView.vue` / `SkillsChannelsHubView.vue`：tab 按钮在 `RouteHubShell` 内，不在本范围源文件直接定义，故不计；各目标视图自己的动作仍已盘点。
- `TaskWorkspaceView.vue` 的 `TaskHeader`、`StepList`，`SessionsView.vue` 的 `SessionsTaskInput`/会话行，`CronView.vue` 的 `CronJobList/CronJobPanel/CronRunHistory`，以及各设置页被导入的通用对话框内部按钮：均不在本表重复展开；本表只保留当前文件直接绑定的原生/本地动作与同文件 render component 定义。
- 本范围未发现“拖拽排序工程实体”的直接实现；`TaskQueuePanel` 的排序是按钮形式且已有前端 `queue.move` RPC，但仍因 agent 未暴露而归 M。`PetOverlayView`/`SandboxScene` 的拖窗/相机操作只改变本地视图或原生窗口，不冒充工程命令。

### 不确定项与保守处理

1. `McpView.vue:225`（`plugins.mcp.call`）与插件市场动态工具：静态代码不能证明这些工具会进入**当前 ACP 会话**的 `ToolRegistry`，故归 M，而不拿“ACP 可动态扩工具”冒充已可寻址。
2. `MemoryLayersPanel.vue:471`：ML-01 已归 M。UI 是全类型最近读取，而 `memory_list{kind}` 必须指定单一类型；分类型限额不等于全类型最近 20 条。ML-04 也因 `source` 等元数据无完整 agent schema 而归 M。
3. `browser action=screenshot` 的 agent 工具写文件，而页面读取 data URL；二者都是截图能力，但返回载体不同，表中按“可完成截图动作”复用，未声称响应字节完全同形。
4. `desktop.windows` 用 `computer_use window_list`、`desktop.a11y` 用 `desktop_action snapshot` 表达，属于语义等价工具路径；`desktop.snapshots` 审计快照是另一能力，仍归 M。
5. 外部链接、Tauri/desktop bridge、平台 license/update API、`fetch('/api/approvals')` 均未自动视作 RPC；已分别标 F 或 M，并在调用链注明“非 RPC/非 agent RPC”。
6. 本普查是静态源码证据，不是运行时能力探测：ACP 会话可按配置退化（空注册表、工具补丁、权限 scoped）。A 表示存在真实注册与调用路径，不保证每个运行实例都放行；实际执行仍受策略、审批和工作区限制。

### 独立复验

- 文件枚举口径：仅 `.vue`/`.ts`，排除 `*.test.*`、`*.spec.*`、`.tmpdir` 与 `ChatView.vue`；得 113 个源文件。
- 逐表复算：92 个含动作文件；每行按倒数第 3 列（A/F/M）汇总，得 **A64 / F550 / M360 = 974**；每个文件的表头计数与逐行计数一致。
- ID 复算：按“文件 + 动作 ID”定位；不同文件的短 ID 重名是允许的作用域复用，合并计数时不按全局 ID 去重。
- 可重复检查：用脚本按 `^### <path>（A/F/M=x/y/z）` 切分文件，再匹配 `^| <ID>...|`，从行尾读取分类列并比较表头；同时断言总数等于三类之和、无追加占位符残留。
- 本段为只读源码普查；后续仅把结果整理为调研文档，未修改产品代码、未 commit。未以构建/测试运行替代源码调用链与 ToolRegistry 注册证据。


## 2. Chat 面板

### 计数与判定口径

按「语义动作 + 入口模态」计数：同一语义的按钮与快捷键分别计数；`v-for` 只算定义一次；纯转发组件不重复计数；禁用或空 handler 的静态元素不计。

| 三分类 | 数量 |
|---|---:|
| **A · 已可寻址**：能直接指出 ToolRegistry / ACP `tools.invoke` / 实际 agent 工具实现路径，且必要参数完备 | **22** |
| **F · 只存在于前端**：折叠、导航、草稿、本地缓存、展示过滤、浏览器/宿主预览与复制等 | **360** |
| **M · 完全缺失**：真实用户动作没有已暴露的 agent 命令；包括仅有前端 RPC 的动作，以及 REST-only 动作 | **99** |
| **总计** | **481** |

**校验：22 + 360 + 99 = 481。**

#### 最终校正说明

- `rpc.call` 或 `core/src/gateway/{protocol,methods}.rs` 仅证明前端 RPC 可达，**不证明 agent 能调用**。除表内 22 项外，原先按前端 RPC 判为可寻址的动作均改为 **M**，并注明「有 RPC，需注册 agent 命令/适配器」。
- 已读材料中，能直接指到实际 agent 工具实现的包括 `core/src/tools/workbench.rs` 的 `artifacts` / `team_board`，以及 `core/src/tools/media.rs` / `media_edit.rs` 的 `media action=rollback`。与本范围动作一一对应且语义完整的共有 22 项；完整映射逐项见表，以下只列关键证据：
  1. `RS-16`：`artifacts.list{sessionKey,...}`；
  2. `AIE-01`、`RS-19`、`RS-23`：`artifacts{action:"open",id|path}`；
  3. `MEP-05`：`media action=rollback{project,version}`。
- `team_board` 的名册读取不能代替「选择团队」这一本地草稿动作，故 `CTP-01` 归 F。`SL-03` 已按 `artifacts list → write_file → artifacts register` 完整链路归 A，不是仅凭 register 判 A。
- 通用「打开预览」归 F；只有明确的「系统程序打开」使用上述工具路径。`STP-01` 虽在展开时读取 RPC，但动作本体是折叠，故归 F。
- 处置缩写：`复用`＝可复用已暴露 agent 工具；`注册适配`＝有前端 RPC，需注册 agent 命令/适配器；`新增命令`＝需补统一后端及 agent 命令；`前端状态`＝不进入工程；`不控`＝不应由模型控制。
- 危险/幂等/撤销：`I`＝幂等；`N`＝非幂等；`P`＝条件幂等。撤销列写 `无需`、`同键`、`恢复旧值`、`中止`、`人工` 或具体逆操作。
- 文件路径均相对 `webui/src/`；表内省略该前缀。

### 一、ChatView 与输入、发送、快捷键

#### `views/ChatView.vue`（27）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| CV-01 | 拖入附件·拖放 | ChatView.vue:19 | onChatDrop→addAttachments | `POST /api/v1/files/upload{file,mime}`；小附件可随 `chat.send.attachments` | **M·新增命令** 统一上传 RPC | 中·N·移除草稿 |
| CV-02 | 粘贴附件·剪贴板 | ChatView.vue:6105 | onDocumentPaste→addAttachments | 同 CV-01 | **M·新增命令** | 中·N·移除草稿 |
| CV-03 | 复制选中消息·按钮 | ChatView.vue:124 | copySelectedMessages→copyTextWithFallback | — | F·不控 | 低·I·无需 |
| CV-04 | 导出选中 Markdown·按钮 | ChatView.vue:134 | exportSelectedMessages→buildChatMarkdown→downloadText | — | F·不控 | 低·I·无需 |
| CV-05 | 重跑选中回合·按钮 | ChatView.vue:144 | rerunSelectedTurn→regenerateMessage→onComposerSend | `chat.send{sessionKey,message,forkBeforeMessageId,clientRequestId,clientMessageId}`；仅前端 RPC | **M·注册适配** | 高·P·chat.abort |
| CV-06 | 生成分享 PNG 预览·按钮 | ChatView.vue:154 | saveShareImage→chatShareExport.buildShareImage | — | F·不控 | 低·I·无需 |
| CV-07 | 退出分享模式·按钮 | ChatView.vue:159 | endShareMode | — | F·前端状态 | 低·I·同键 |
| CV-08 | 滚动会话/自动伸缩 composer·滚动 | ChatView.vue:178 | onThreadScroll→composerRetraction.observe | — | F·前端状态 | 低·I·反向滚动 |
| CV-09 | 键盘滚动会话·快捷键 | ChatView.vue:183 | onThreadScrollKeydown→markThreadScrollIntent | — | F·前端状态 | 低·I·反向滚动 |
| CV-10 | 撤销上下文压缩·按钮 | ChatView.vue:414 | requestContextRollback | `context.rollback{sessionKey}`；仅前端 RPC | **M·注册适配** | 中·P·重新 compact |
| CV-11 | 补全斜杠候选·菜单 | ChatView.vue:716 | completeSlashCmd | — | F·前端状态 | 低·I·继续输入 |
| CV-12 | 跳到最新·按钮 | ChatView.vue:703 | jumpToLatest→scrollToBottom | — | F·前端状态 | 低·I·反向滚动 |
| CV-13 | 计划问卷滚轮交接·滚轮 | ChatView.vue:745 | handlePlanQuestionnaireWheel→handoffPlanQuestionnaireWheel | — | F·前端状态 | 低·I·无需 |
| CV-14 | 点击背板关闭产物编辑器·背板 | ChatView.vue:999 | editingArtifact=null | — | F·前端状态 | 低·I·同键 |
| CV-15 | Esc 关闭产物编辑器·快捷键 | ChatView.vue:998 | editingArtifact=null | — | F·前端状态 | 低·I·同键 |
| CV-16 | Esc 退出分享模式·快捷键 | ChatView.vue:5693 | onDocumentKeydown→endShareMode | — | F·前端状态 | 低·I·同键 |
| CV-17 | Esc 停止执行·快捷键 | ChatView.vue:5716 | onDocumentKeydown→onComposerStop | `chat.abort{sessionKey,source}` 或 `plans.cancel{runId}`；仅前端 RPC | **M·注册适配** | 中·I·plans.resume/人工 |
| CV-18 | Esc 取回待发送队列·快捷键 | ChatView.vue:5722 | onDocumentKeydown→popAllPendingIntoComposer | — | F·前端状态 | 低·I·重新入队 |
| CV-19 | 指挥台停止回合·菜单 | ChatView.vue:4827 | onCommandDeckActivate→onComposerStop | 同 CV-17 | **M·注册适配** | 中·I·plans.resume/人工 |
| CV-20 | 指挥台聚焦待审批·菜单 | ChatView.vue:4830 | focusOldestPendingApproval→appStore.requestApprovalFocus | — | F·前端状态 | 低·I·无需 |
| CV-21 | 指挥台查看改动·菜单 | ChatView.vue:4833 | fileChangesOpen=true | — | F·前端状态 | 低·I·同键 |
| CV-22 | 指挥台打开设置·菜单 | ChatView.vue:4837 | router.push('/settings') | — | F·不控 | 低·I·无需 |
| CV-23 | 命令面板聚焦输入框·命令 | ChatView.vue:5332 | registerChatCommands['focus-composer']→focusComposer | — | F·前端状态 | 低·I·无需 |
| CV-24 | 命令面板跳到最新·命令 | ChatView.vue:5333 | registerChatCommands['jump-latest']→jumpToLatest | — | F·前端状态 | 低·I·反向滚动 |
| CV-25 | 命令面板选择消息·命令 | ChatView.vue:5334 | registerChatCommands['select-messages']→startShareMode | — | F·前端状态 | 低·I·Esc |
| CV-26 | 命令面板导出 Markdown·命令 | ChatView.vue:5335 | registerChatCommands['export-markdown']→exportMarkdown→downloadText | — | F·不控 | 低·I·无需 |
| CV-27 | 命令面板复制最后回复·命令 | ChatView.vue:5336 | registerChatCommands['copy-last-reply']→copyLastAssistantReply | — | F·不控 | 低·I·无需 |

#### `components/chat/ChatComposer.vue`（33）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| CC-01 | 重试失败附件·按钮 | ChatComposer.vue:32 | emit retryAttachment→useChatAttachments.retryAttachment | 大文件走 `POST /api/v1/files/upload` | **M·新增命令** | 中·N·移除草稿 |
| CC-02 | 移除附件·按钮 | ChatComposer.vue:35 | emit removeAttachment→pendingAttachments.splice | — | F·前端状态 | 低·I·重新选择 |
| CC-03 | 移除 @ 上下文引用·按钮 | ChatComposer.vue:57 | removeRef→removeContextRef | 发送时快照进 `chat.send.contextRefs` | F·前端状态 | 低·I·重新引用 |
| CC-04 | 取消计划修订·按钮 | ChatComposer.vue:81 | emit cancelReplan→chatPlans.cancelReplan | — | F·前端状态 | 低·I·同键 |
| CC-05 | 教学 chip 打开命令·按钮 | ChatComposer.vue:120 | emit openCommands→handleSlashInput | — | F·前端状态 | 低·I·Esc |
| CC-06 | 教学 chip 打开文件树·按钮 | ChatComposer.vue:127 | emit openFileTree→focusSidebarTab('files') | — | F·前端状态 | 低·I·同键 |
| CC-07 | 教学 chip 打开技能·按钮 | ChatComposer.vue:134 | emit openSkills→router.push('/skills') | — | F·不控 | 低·I·无需 |
| CC-08 | 教学 chip 打开插件·按钮 | ChatComposer.vue:141 | emit openPlugins→router.push('/plugins') | — | F·不控 | 低·I·无需 |
| CC-09 | 聚焦展开 composer·指针/焦点 | ChatComposer.vue:156 | emit expand→onComposerUserExpand | — | F·前端状态 | 低·I·滚动收起 |
| CC-10 | 移动端选择附件·按钮 | ChatComposer.vue:182 | fileInputEl.click→onFileInputChange | `POST /api/v1/files/upload`；小附件随 `chat.send` | **M·新增命令** | 中·N·移除草稿 |
| CC-11 | 移动端打开文件树·按钮 | ChatComposer.vue:192 | emit openFileTree | — | F·前端状态 | 低·I·同键 |
| CC-12 | 移动端录音/停止·按钮 | ChatComposer.vue:204 | triggerVoice→toggleVoiceInput | `POST /api/audio/transcribe{file,mime}` | **M·新增命令** 语音转写 RPC | 中·N·删除转写草稿 |
| CC-13 | 移动端工作台·按钮 | ChatComposer.vue:214 | emit openFileTree | — | F·前端状态 | 低·I·同键 |
| CC-14 | 打开“+”菜单·按钮 | ChatComposer.vue:237 | toggleAddMenu→activePopover | — | F·前端状态 | 低·I·同键 |
| CC-15 | 关闭编码模式·按钮 | ChatComposer.vue:265 | emit setCodingModeEnabled(false)→setCodingModeEnabled | `config.patch.safe{patches:{'skills.coding_mode':false}}`；仅前端 RPC | **M·注册适配** | 中·I·恢复旧值 |
| CC-16 | 打开子智能体面板·按钮 | ChatComposer.vue:309 | toggleAgentPanel | — | F·前端状态 | 低·I·同键 |
| CC-17 | 打开团队面板·按钮 | ChatComposer.vue:335 | toggleTeamPanel | — | F·前端状态 | 低·I·同键 |
| CC-18 | 打开蜂群面板·按钮 | ChatComposer.vue:357 | toggleSwarmPanel | — | F·前端状态 | 低·I·同键 |
| CC-19 | 打开能力面板·按钮 | ChatComposer.vue:380 | toggleModePanel | — | F·前端状态 | 低·I·同键 |
| CC-20 | 打开更多菜单·按钮 | ChatComposer.vue:400 | toggleMoreActions；可触发 `sessions.promptCacheKeepalive.status{key}` | 状态读取仅有前端 RPC；菜单本身本地 | F·前端状态 | 低·I·同键 |
| CC-21 | 更多菜单打开工作台·菜单 | ChatComposer.vue:417 | openWorkbenchFromMore→emit openFileTree | — | F·前端状态 | 低·I·同键 |
| CC-22 | 更多菜单录音·菜单 | ChatComposer.vue:429 | triggerVoice→toggleVoiceInput | 同 CC-12 | **M·新增命令** | 中·N·删除转写草稿 |
| CC-23 | 导出会话 Markdown·菜单 | ChatComposer.vue:439 | exportConversation→exportMarkdown→downloadText | — | F·不控 | 低·I·无需 |
| CC-24 | 打开提示缓存保活·菜单 | ChatComposer.vue:454 | openPromptCacheKeepalive | — | F·前端状态 | 低·I·同键 |
| CC-25 | 移动端展开更多·按钮 | ChatComposer.vue:484 | mobileMoreOpen=!mobileMoreOpen | — | F·前端状态 | 低·I·同键 |
| CC-26 | 停止执行·按钮 | ChatComposer.vue:499 | emit stop→onComposerStop | `chat.abort{sessionKey,source}` 或 `plans.cancel{runId}`；仅前端 RPC | **M·注册适配** | 中·I·plans.resume/人工 |
| CC-27 | 发送/排队/steer·按钮 | ChatComposer.vue:512 | submitFromButton→onComposerSend | `chat.send{...}`；或 `orchestrate.run{...}`；或 `line.run{...}`；修订为 `plans.revise{...}`；均仅前端 RPC | **M·注册适配** | 高·P·chat.abort/plans.cancel |
| CC-28 | 文件选择完成·文件框 | ChatComposer.vue:543 | emit fileChange→onFileInputChange→addAttachments | 同 CC-10 | **M·新增命令** | 中·N·移除草稿 |
| CC-29 | @ 候选下一项·快捷键 | ChatComposer.vue:802 | mentionPopoverEl.move(1) | — | F·前端状态 | 低·I·同键 |
| CC-30 | @ 候选上一项·快捷键 | ChatComposer.vue:807 | mentionPopoverEl.move(-1) | — | F·前端状态 | 低·I·同键 |
| CC-31 | Enter 选中 @ 候选·快捷键 | ChatComposer.vue:812 | mentionPopoverEl.selectActive→applyMention | 后续 `chat.send.contextRefs[{kind,id,label,path?}]` | F·前端状态 | 低·I·移除引用 |
| CC-32 | Tab 选中 @ 候选·快捷键 | ChatComposer.vue:812 | 同 CC-31 | 同 CC-31 | F·前端状态 | 低·I·移除引用 |
| CC-33 | Esc 关闭 @ 候选·快捷键 | ChatComposer.vue:817 | mentionQuery=null | — | F·前端状态 | 低·I·同键 |

#### `composables/chat/useChatComposerShortcuts.ts`（11）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| KBD-01 | 斜杠菜单下一项·快捷键 | useChatComposerShortcuts.ts:90 | slashIdx+1 | — | F·前端状态 | 低·I·同键 |
| KBD-02 | 斜杠菜单上一项·快捷键 | useChatComposerShortcuts.ts:95 | slashIdx-1 | — | F·前端状态 | 低·I·同键 |
| KBD-03 | Enter 激活斜杠候选·快捷键 | useChatComposerShortcuts.ts:100 | activateSlashCmd→selectSlashCmd | 效果见 SL-02～SL-08 | F·前端状态 | 由所达命令决定 |
| KBD-04 | Tab 补全斜杠候选·快捷键 | useChatComposerShortcuts.ts:100 | completeSlashCmd | — | F·前端状态 | 低·I·继续输入 |
| KBD-05 | Esc 关闭斜杠菜单·快捷键 | useChatComposerShortcuts.ts:112 | closeSlashMenu | — | F·前端状态 | 低·I·同键 |
| KBD-06 | Esc 清空草稿·快捷键 | useChatComposerShortcuts.ts:119 | inputText='' | — | F·前端状态 | 低·N·输入历史/手动恢复 |
| KBD-07 | Alt+↑ 取回队尾·快捷键 | useChatComposerShortcuts.ts:127 | popPendingTail | — | F·前端状态 | 低·I·重新入队 |
| KBD-08 | Alt+↓ 草稿入队·快捷键 | useChatComposerShortcuts.ts:134 | enqueuePendingInput | — | F·前端状态 | 低·I·编辑/删除队列项 |
| KBD-09 | ↑ 上一条输入历史·快捷键 | useChatComposerShortcuts.ts:141 | cycleHistory(-1) | — | F·前端状态 | 低·I·↓/Esc |
| KBD-10 | ↓ 下一条输入历史·快捷键 | useChatComposerShortcuts.ts:144 | cycleHistory(1) | — | F·前端状态 | 低·I·↑/Esc |
| KBD-11 | Enter 发送·快捷键 | useChatComposerShortcuts.ts:148 | sendCurrentInput→onComposerSend | 同 CC-27，仅前端 RPC | **M·注册适配** | 高·P·chat.abort/plans.cancel |

#### `composables/chat/useChatSlashCommands.ts`（8）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| SL-01 | `/new` 新会话·文本命令 | useChatSlashCommands.ts:628 | newSession→goToDraft | 首次发送由 `chat.send.intent='new_chat'` 落库 | F·前端状态 | 低·I·无需 |
| SL-02 | `/reset` 清空会话·文本命令 | useChatSlashCommands.ts:633 | rpc.call→resetCurrentSession | `sessions.reset{key}`；仅前端 RPC | **M·注册适配** | 高·N·无通用撤销 |
| SL-03 | `/handoff [说明]` 写交接单·文本命令 | useChatSlashCommands.ts:647 | artifacts.list→composeHandoffMarkdown→workspace.file.write→artifacts.register | `artifacts.list{sessionKey,limit:50}`；`workspace.file.write{path:'handoff/<ts>.md',content}`；`artifacts.register{session_key,path,kind:'handoff'}`；agent 可用 `artifacts{action:"list",session_key,limit:50} → write_file{path,content} → artifacts{action:"register",session_key,path,kind:"handoff"}` | **A·复用** | 中·N·删除新交接文件 |
| SL-04 | `/compact` 压缩上下文·文本命令 | useChatSlashCommands.ts:697 | rpc.call→showCompactionToast | `sessions.contextCompact{key,wait:false}`；仅前端 RPC | **M·注册适配** | 中·N·`context.rollback` |
| SL-05 | `/usage` 查询用量·文本命令 | useChatSlashCommands.ts:725 | rpc.call | `usage.status{}`；仅前端 RPC | **M·注册适配** | 低·I·无需 |
| SL-06 | `/meta <skill> [-- 请求]`·文本命令 | useChatSlashCommands.ts:736 | runMetaInvocation→dispatchHiddenSend | `meta.run{name,sessionKey,clientRequestId,launchText}`；随后 `chat.send{sessionKey,message:launchText,clientRequestId,clientMessageId}`；仅前端 RPC | **M·注册适配** | 高·P·meta.drafts.discard/chat.abort |
| SL-07 | `/plan [提示]`·文本命令 | useChatSlashCommands.ts:567 | activatePlanMode→dispatchPlanPrompt（可带提示） | `plans.setMode{sessionKey,mode:'plan',expectedRevision}`；提示随 `chat.send`；仅前端 RPC | **M·注册适配** | 中·P·切回 default/chat.abort |
| SL-08 | `/coding [on\|off\|status]`·文本命令 | useChatSlashCommands.ts:586 | setCodingModeEnabled | `config.patch.safe{patches:{'skills.coding_mode':boolean}}`；仅前端 RPC | **M·注册适配** | 中·I·恢复旧值 |

### 二、运行模式、模型、路由与编排

#### 小组件

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| CPM-01 | 关闭 Plan 模式·按钮 | ChatComposerPlanMode.vue:28 | emit setMode('default')→chatPlans.setMode | `plans.setMode{sessionKey,mode:'default',expectedRevision}`；草稿由后续 `chat.send.collaborationMode` 携带；仅前端 RPC | **M·注册适配** | 中·I·切回 plan |
| CPC-01 | 上下文压力触发压缩·按钮 | ChatContextPressureChip.vue:18 | emit compact→requestManualCompact | `context.compact{sessionKey}`；仅前端 RPC | **M·注册适配** | 中·N·context.rollback |
| CRM-01 | 选择 safe/full·单选 | ChatComposerRunMode.vue:29 | selectRunMode→setComposerRunMode | `sandbox.run_mode.preference.set{runMode}`；需要安装时续 `sandbox.setup.ensure{}`；仅前端 RPC | **M·注册适配** | 高·I·恢复旧模式 |
| CRM-02 | 关闭运行模式面板·按钮 | ChatComposerRunMode.vue:14 | emit close | — | F·前端状态 | 低·I·同键 |
| CRM-03 | Esc 关闭运行模式面板·快捷键 | ChatComposerRunMode.vue:9 | emit close | — | F·前端状态 | 低·I·同键 |
| CMR-01 | 选择模型路由·单选 | ChatComposerModelRouting.vue:29 | selectMode→setComposerModelRoutingMode | `models.routing.set{mode:direct\|router\|ensemble\|bloom\|omni}`；联动 `mode.switch{kind}`；仅前端 RPC | **M·注册适配** | 中·I·恢复旧路由 |
| CMR-02 | 关闭路由面板·按钮 | ChatComposerModelRouting.vue:14 | emit close | — | F·前端状态 | 低·I·同键 |
| CMR-03 | Esc 关闭路由面板·快捷键 | ChatComposerModelRouting.vue:10 | emit close | — | F·前端状态 | 低·I·同键 |
| CP-01 | 打开模式预设·按钮 | ChatComposerPresets.vue:115 | toggle | — | F·前端状态 | 低·I·同键 |
| CP-02 | 自动模型开关·按钮 | ChatComposerPresets.vue:143 | toggleAutoModel→setModelRoutingMode(off/上次档) | 同 CMR-01 | **M·注册适配** | 中·I·恢复旧路由 |
| CP-03 | 打开高级设置·按钮 | ChatComposerPresets.vue:156 | openAdvancedFromPresets→runModePanelOpen=true | — | F·前端状态 | 低·I·同键 |
| CP-04 | Esc 关闭预设·快捷键 | ChatComposerPresets.vue:86 | close | — | F·前端状态 | 低·I·同键 |
| MM-01 | 选择 3×3 用户模式·网格按钮 | ModeMatrix.vue:94 | pick→switchUserMode | `mode.switch{userMode}`；仅前端 RPC | **M·注册适配** | 高·I·恢复旧模式 |
| RMP-01 | 打开统一运行面板·按钮 | RunModePanel.vue:12 | toggleOpen | — | F·前端状态 | 低·I·同键 |
| RMP-02 | 关闭统一运行面板·按钮 | RunModePanel.vue:42 | close | — | F·前端状态 | 低·I·同键 |
| RMP-03 | Esc 关闭统一运行面板·快捷键 | RunModePanel.vue:34 | close | — | F·前端状态 | 低·I·同键 |
| RMP-04 | 选择 default/plan·单选 | RunModePanel.vue:84 | selectPlan→chatPlans.setMode | 同 CPM-01（反向亦可 plan） | **M·注册适配** | 中·I·恢复旧模式 |
| RMP-05 | 审批旁路开关·开关 | RunModePanel.vue:116 | emit setApprovalBypass→setElevatedMode→syncElevatedMode | `POST /api/elevated-mode{sessionKey,mode:'bypass'\|'off'}`；无同名 WS RPC | **M·新增命令** | 高·I·立即 off |
| CES-01 | 打开推理档位·按钮 | ChatEffortSlider.vue:23 | toggle | — | F·前端状态 | 低·I·同键 |
| CES-02 | 拖动选择推理档·指针 | ChatEffortSlider.vue:53 | onPointer*→emit update:modelValue→setComposerEffort | `session.thinking.set{sessionKey,effort}`；下次 `chat.send.effort`；仅前端 RPC | **M·注册适配** | 中·I·恢复旧档 |
| CES-03 | 点选推理档·按钮 | ChatEffortSlider.vue:93 | pick→setComposerEffort | 同 CES-02 | **M·注册适配** | 中·I·恢复旧档 |
| CES-04 | 键盘/Home/End 调档·快捷键 | ChatEffortSlider.vue:77 | onThumbKeydown→setComposerEffort | 同 CES-02 | **M·注册适配** | 中·I·恢复旧档 |
| CES-05 | Esc 关闭档位·快捷键 | ChatEffortSlider.vue:226 | close | — | F·前端状态 | 低·I·同键 |

#### `ChatHeaderActions.vue`（17）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| CHA-01 | 宽栏复制会话键·按钮 | ChatHeaderActions.vue:19 | emit copy-session-key→useCopyFeedback→copyTextWithFallback | — | F·不控 | 低·I·无需 |
| CHA-02 | 宽栏打开交付物·按钮 | ChatHeaderActions.vue:36 | emit open-deliverables→openDeliverables | — | F·前端状态 | 低·I·同键 |
| CHA-03 | 宽栏打开文件改动·按钮 | ChatHeaderActions.vue:49 | emit open-file-changes→fileChangesOpen=true | — | F·前端状态 | 低·I·同键 |
| CHA-04 | 宽栏进入分享模式·按钮 | ChatHeaderActions.vue:62 | emit start-share→startShareMode | — | F·前端状态 | 低·I·Esc |
| CHA-05 | 宽栏压缩上下文·按钮 | ChatHeaderActions.vue:75 | emit compact-context→requestManualCompact | `context.compact{sessionKey}`；仅前端 RPC | **M·注册适配** | 中·N·context.rollback |
| CHA-06 | 紧凑主按钮（交付物/分享）·按钮 | ChatHeaderActions.vue:94 | invoke(primaryAction)→openDeliverables/startShareMode | — | F·前端状态 | 低·I·同键 |
| CHA-07 | 打开会话动作菜单·按钮 | ChatHeaderActions.vue:110 | toggleMenu→openMenu | — | F·前端状态 | 低·I·同键 |
| CHA-08 | ↓ 打开菜单并定位首项·快捷键 | ChatHeaderActions.vue:111 | openMenu('first') | — | F·前端状态 | 低·I·同键 |
| CHA-09 | ↑ 打开菜单并定位末项·快捷键 | ChatHeaderActions.vue:112 | openMenu('last') | — | F·前端状态 | 低·I·同键 |
| CHA-10 | 菜单打开交付物·菜单 | ChatHeaderActions.vue:133 | invoke('deliverables',true) | — | F·前端状态 | 低·I·同键 |
| CHA-11 | 菜单进入分享模式·菜单 | ChatHeaderActions.vue:145 | invoke('share',true) | — | F·前端状态 | 低·I·Esc |
| CHA-12 | 菜单打开文件改动·菜单 | ChatHeaderActions.vue:159 | invoke('file-changes',true) | — | F·前端状态 | 低·I·同键 |
| CHA-13 | 菜单压缩上下文·菜单 | ChatHeaderActions.vue:170 | invoke('compact-context',true) | `context.compact{sessionKey}`；仅前端 RPC | **M·注册适配** | 中·N·context.rollback |
| CHA-14 | 菜单复制会话键·菜单 | ChatHeaderActions.vue:180 | invoke('copy-session-key',true) | — | F·不控 | 低·I·无需 |
| CHA-15 | 菜单方向键/Home/End 导航·快捷键 | ChatHeaderActions.vue:338 | onMenuKeydown→items[nextIndex].focus | — | F·前端状态 | 低·I·同键 |
| CHA-16 | Esc 关闭会话动作菜单·快捷键 | ChatHeaderActions.vue:342 | closeMenu(true) | — | F·前端状态 | 低·I·同键 |
| CHA-17 | Tab 关闭会话动作菜单·快捷键 | ChatHeaderActions.vue:347 | menuOpen=false | — | F·前端状态 | 低·I·同键 |

#### `ChatModelPicker.vue`（8）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| CMP-01 | 打开模型选择器·按钮 | ChatModelPicker.vue:25 | toggle→load/loadLocal | `models.local.ollama{}`；档案读取由 useLlmProfiles | F·前端状态 | 低·I·同键 |
| CMP-02 | 关闭选择器·按钮 | ChatModelPicker.vue:43 | close | — | F·前端状态 | 低·I·同键 |
| CMP-03 | Esc 关闭选择器·快捷键 | ChatModelPicker.vue:39 | close | — | F·前端状态 | 低·I·同键 |
| CMP-04 | 刷新本地 Ollama·按钮 | ChatModelPicker.vue:61 | loadLocal | `models.local.ollama{}`；仅前端 RPC | **M·注册适配** | 低·I·无需 |
| CMP-05 | 展开/取消自定义表单·按钮 | ChatModelPicker.vue:72 | toggleCustomForm | — | F·前端状态 | 低·I·同键 |
| CMP-06 | 保存并启用自定义模型·表单 | ChatModelPicker.vue:81 | submitCustom→upsert→activate | `onboarding.llmProfile.upsert{providerId,model,baseUrl,label,kind:'custom',wireApi?,apiKey?}`；`onboarding.llmProfile.activate{providerId,model}`；仅前端 RPC | **M·注册适配** | 高·I·恢复旧档案/配置 |
| CMP-07 | 激活已有模型档案·按钮 | ChatModelPicker.vue:136 | activate | `onboarding.llmProfile.activate{profileId,providerId,model}`；仅前端 RPC | **M·注册适配** | 中·I·激活旧档案 |
| CMP-08 | 部署并激活本地模型·按钮 | ChatModelPicker.vue:158 | deployLocal | `models.local.ollama.deploy{model,activate:true}`；仅前端 RPC | **M·注册适配** | 中·I·恢复旧档案 |

#### 编排选择器

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| CAP-01 | 选择子智能体角色·多选按钮 | ChatAgentPicker.vue:44 | toggleRole→applyAgents | 本地 OrchestrationState；执行时 `orchestrate.run{form:'subagent',agents,...}` | F·前端状态 | 中·I·同键 |
| CSP-01 | 蜂群开关·开关 | ChatSwarmPopover.vue:114 | emit update:swarmOn→applySwarmOn | 本地草稿；执行时 `orchestrate.run{form:'swarm',swarm_on,...}` | F·前端状态 | 高·I·同键 |
| CSP-02 | 蜂群并行规模·按钮 | ChatSwarmPopover.vue:129 | emit update:swarmSize→applySwarmSize | 本地草稿；执行时 `orchestrate.run.swarmSize` | F·前端状态 | 高·I·恢复旧值 |
| CTP-01 | 选择自定义/专家团队·多选按钮 | ChatTeamPicker.vue:104 | toggle→applyTeams；候选 `team.compositions.list{}` | 点击只 `emit("toggleTeam",key)`，改本地编排草稿；候选 compositions 读取是独立动作 | F·前端状态 | 高·I·同键 |
| CTP-02 | 清空团队·按钮 | ChatTeamPicker.vue:147 | emit clearTeams→applyTeams([]) | 本地草稿，form 回落 single | F·前端状态 | 中·I·重选 |
| CMCP-01 | 选择能力·多选按钮 | ChatModeCapabilityPanel.vue:64 | toggleCapability→applyCapabilities | 本地草稿；执行时 `orchestrate.run.capabilities` | F·前端状态 | 高·I·同键 |
| CAM-01 | “+”菜单选择附件·菜单 | ChatComposerAddMenu.vue:20 | run('attachFiles')→onFileInputChange | 同 CC-10 | **M·新增命令** | 中·N·移除草稿 |
| CAM-02 | “+”菜单打开命令·菜单 | ChatComposerAddMenu.vue:33 | run('openCommands') | — | F·前端状态 | 低·I·Esc |
| CAM-03 | “+”菜单打开产物·菜单 | ChatComposerAddMenu.vue:44 | run('openArtifacts')→focusSidebarTab('artifacts') | — | F·前端状态 | 低·I·同键 |
| CAM-04 | “+”菜单打开文件树·菜单 | ChatComposerAddMenu.vue:54 | run('openFileTree') | — | F·前端状态 | 低·I·同键 |
| CAM-05 | “+”菜单打开技能·菜单 | ChatComposerAddMenu.vue:64 | run('openSkills') | — | F·不控 | 低·I·无需 |
| CAM-06 | “+”菜单打开插件·菜单 | ChatComposerAddMenu.vue:74 | run('openPlugins') | — | F·不控 | 低·I·无需 |
| CAM-07 | “+”菜单启用 Plan·菜单 | ChatComposerAddMenu.vue:91 | activatePlanMode→chatPlans.setMode('plan') | 同 CPM-01（mode=plan） | **M·注册适配** | 中·I·切回 default |
| CAM-08 | Esc 关闭“+”菜单·快捷键 | ChatComposerAddMenu.vue:12 | emit close | — | F·前端状态 | 低·I·同键 |

#### `ChatComposerContextBar.vue`（12）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| CCB-01 | 选择主项目·按钮 | ChatComposerContextBar.vue:25 | emit chooseProject→chooseProjectPath→openWorkspace | `workspaces.open{path}`；仅前端 RPC | **M·注册适配** | 中·I·重开旧项目 |
| CCB-02 | 关闭草稿项目·按钮 | ChatComposerContextBar.vue:46 | emit closeProject→clearDraft/requestFreshTask | — | F·前端状态 | 低·I·重选项目 |
| CCB-03 | 移除附加项目根·按钮 | ChatComposerContextBar.vue:67 | emit removeProjectRoot→projectRoots.removeExtraId | 后续 `chat.send.workspaceIds` | F·前端状态 | 低·I·重新添加 |
| CCB-04 | 打开附加项目多选·按钮 | ChatComposerContextBar.vue:80 | projectRootsOpen=true；确认后 applySelection | 后续 `chat.send.workspaceIds` | F·前端状态 | 低·I·同键 |
| CCB-05 | 展开只读分支列表·按钮 | ChatComposerContextBar.vue:94 | branchesOpen=!branchesOpen；数据来自 `workspace.status` | 列表只读，无 checkout | F·前端状态 | 低·I·同键 |
| CCB-06 | safe/full 快捷切换·按钮 | ChatComposerContextBar.vue:131 | emit toggleRunMode→setComposerRunMode | 同 CRM-01 | **M·注册适配** | 高·I·恢复旧模式 |
| CCB-07 | 选择本地工作位置·按钮 | ChatComposerContextBar.vue:150 | chooseLocation('local')→可打开返回确认 | — | F·前端状态 | 低·I·同键 |
| CCB-08 | 配置远程工作位置·按钮 | ChatComposerContextBar.vue:150 | chooseLocation('remote')→remoteOpen=true | — | F·前端状态 | 低·I·同键 |
| CCB-09 | 返回本地网关·按钮 | ChatComposerContextBar.vue:196 | backToLocal→localStorage.removeItem→location.reload | 仅本地连接配置，不是模型 RPC | F·不控 | 中·I·重新配置远程 |
| CCB-10 | 取消远程配置·按钮/背板 | ChatComposerContextBar.vue:163 | remoteOpen=false | — | F·前端状态 | 低·I·同键 |
| CCB-11 | 连接远程网关·表单 | ChatComposerContextBar.vue:165 | connectRemote→保存 wsUrl/token→location.reload | 仅 localStorage/sessionStorage；新 WS 由页面重连 | F·不控 | 高·I·返回本地 |
| CCB-12 | Esc 关闭分支列表·快捷键 | ChatComposerContextBar.vue:405 | branchesOpen=false | — | F·前端状态 | 低·I·同键 |

### 三、审批、澄清、恢复与计划

#### 审批/升级/澄清

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| AC-01 | 延长审批时限·按钮 | ApprovalCard.vue:133 | emit extend→extendInterrupt | `exec\|plugin.approval.extend{id,seconds}`；仅前端 RPC | **M·注册适配** | 中·I·等待原 deadline |
| AC-02 | 允许一次·按钮 | ApprovalCard.vue:139 | emit allow-once→resolveApproval/resolveInterrupt | `exec\|plugin.approval.resolve{id,namespace,approved:true,choice:'allow_once'}`；前端实际用等价 `POST /api/approvals/resolve`；未见 agent 暴露 | **M·注册适配** | 高·P·chat.abort；首裁决获胜 |
| AC-03 | 同类允许·按钮 | ApprovalCard.vue:147 | emit allow-always→resolveApproval/resolveInterrupt | `...resolve{approved:true,choice:'allow_same_type'}`；未见 agent 暴露 | **M·注册适配** | 高·P·chat.abort/恢复更严模式 |
| AC-04 | 拒绝·按钮 | ApprovalCard.vue:155 | emitDeny→resolveApproval/resolveInterrupt | `...resolve{approved:false,choice:'deny'}`；未见 agent 暴露 | **M·注册适配** | 中·P·重新发起任务 |
| EC-01 | 中止升级操作·按钮 | EscalationCard.vue:46 | emit ack('abort')→chatEscalations.resolve | `escalation.ack{id,decision:'abort'}`；仅前端 RPC | **M·注册适配** | 中·I·重新发起任务 |
| EC-02 | 继续升级操作·按钮 | EscalationCard.vue:53 | emit ack('continue')→chatEscalations.resolve | `escalation.ack{id,decision:'continue'}`；仅前端 RPC | **M·注册适配** | 高·P·chat.abort |
| CL-01 | 选择枚举答案·单选/按钮 | ClarifyCard.vue:91 | selectChoice→values | 提交时进入 `chat.clarify_submit.fields` | F·前端状态 | 低·I·改选 |
| CL-02 | 选择/填写“其他”·单选/输入 | ClarifyCard.vue:115 | selectOther/updateOther→otherValues/values | 同上 | F·前端状态 | 低·I·改选 |
| CL-03 | 上一题·按钮 | ClarifyCard.vue:208 | goPrevious→activeFieldIndex-1 | — | F·前端状态 | 低·I·下一题 |
| CL-04 | 下一题·按钮 | ClarifyCard.vue:226 | goNext→activeFieldIndex+1 | — | F·前端状态 | 低·I·上一题 |
| CL-05 | 提交澄清·按钮 | ClarifyCard.vue:237 | onSubmit→submitClarify | `chat.clarify_submit{sessionKey,fields,request_id?,run_id?}`；仅前端 RPC | **M·注册适配** | 中·P·后续任务中修正 |
| CL-06 | 忽略澄清·按钮 | ClarifyCard.vue:255 | emit dismiss→dismissClarify | 仅清本地 pending；未通知后端 | F·前端状态 | 中·I·重新加载可恢复 |

#### 计划卡与运行带

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| PC-01 | 展开/收起计划·按钮 | PlanCard.vue:36 | toggleBody→read/writePlanDisclosureExpansion | — | F·前端状态 | 低·I·同键 |
| PC-02 | 点击开始重命名步骤·伪按钮 | PlanCard.vue:132 | startRename→renamingStepId/renameDraft | — | F·前端状态 | 低·I·Esc |
| PC-03 | Enter 开始重命名·快捷键 | PlanCard.vue:133 | startRename | — | F·前端状态 | 低·I·Esc |
| PC-04 | Space 开始重命名·快捷键 | PlanCard.vue:134 | startRename | — | F·前端状态 | 低·I·Esc |
| PC-05 | Enter 保存步骤标题·快捷键 | PlanCard.vue:119 | commitRename→emit step-update→planStepEditUpdate | `plans.step.update{sessionKey,planRevisionId,stepId,stepTitle,clientRequestId}`；仅前端 RPC | **M·注册适配** | 中·P·plans.rollback/再次改名 |
| PC-06 | Esc 取消重命名·快捷键 | PlanCard.vue:120 | cancelRename | — | F·前端状态 | 低·I·同键 |
| PC-07 | 删除计划步骤·按钮 | PlanCard.vue:159 | emit step-remove→planStepEditRemove | `plans.step.remove{sessionKey,planRevisionId,stepId,clientRequestId}`；仅前端 RPC | **M·注册适配** | 高·P·plans.rollback |
| PC-08 | 打开新增步骤·按钮 | PlanCard.vue:196 | addingStep=true | — | F·前端状态 | 低·I·取消 |
| PC-09 | 保存新增步骤·按钮 | PlanCard.vue:179 | commitAdd→emit step-add→planStepEditAdd | `plans.step.add{sessionKey,planRevisionId,stepTitle,details?,deps?,clientRequestId}`；仅前端 RPC | **M·注册适配** | 中·P·plans.step.remove/plans.rollback |
| PC-10 | Enter 保存新增步骤·快捷键 | PlanCard.vue:172 | commitAdd | 同 PC-09 | **M·注册适配** | 中·P·同 PC-09 |
| PC-11 | 取消新增步骤·按钮 | PlanCard.vue:186 | addingStep=false | — | F·前端状态 | 低·I·同键 |
| PC-12 | Esc 取消新增步骤·快捷键 | PlanCard.vue:173 | addingStep=false | — | F·前端状态 | 低·I·同键 |
| PC-13 | 复用上次计划·按钮 | PlanCard.vue:217 | emit reuse-last→chatPlans.implement(target,false) | `plans.implement{sessionKey,revisionId:reuseCandidate.revisionId,clientRequestId}`；仅前端 RPC | **M·注册适配** | 高·P·plans.cancel |
| PC-14 | 当前任务实施计划·按钮 | PlanCard.vue:228 | emitAction implement-current→chatPlans.implement(...,false) | `plans.implement{sessionKey,revisionId,clientRequestId}`；仅前端 RPC | **M·注册适配** | 高·P·plans.cancel |
| PC-15 | 新任务实施计划·按钮 | PlanCard.vue:236 | emitAction implement-new→chatPlans.implement(...,true) | `plans.implement{sessionKey:newKey,revisionId,clientRequestId,intent:'new_chat'}`；仅前端 RPC | **M·注册适配** | 高·P·plans.cancel |
| PC-16 | 进入计划修订·按钮 | PlanCard.vue:244 | emitAction replan→beginReplan→focusComposer | 本地进入修订；提交时 `plans.revise{sessionKey,planRevisionId,prompt,clientRequestId}` | F·前端状态 | 低·I·取消修订 |
| PRR-01 | 摘要展开运行步骤·按钮/触控 | PlanRunRibbon.vue:32 | onSummaryClick→toggleActivation | — | F·前端状态 | 低·I·同键 |
| PRR-02 | 鼠标悬停展开·指针 | PlanRunRibbon.vue:15 | onPointerEnter/Leave | — | F·前端状态 | 低·I·移出 |
| PRR-03 | 焦点展开·焦点 | PlanRunRibbon.vue:17 | onFocusIn/Out | — | F·前端状态 | 低·I·移焦 |
| PRR-04 | Enter/Space 展开·快捷键 | PlanRunRibbon.vue:31 | onSummaryKeydown→合成 click→toggleActivation | — | F·前端状态 | 低·I·同键 |
| PRR-05 | Esc 收起运行步骤·快捷键 | PlanRunRibbon.vue:19 | onEscape→dismissed=true | — | F·前端状态 | 低·I·同键 |
| PRR-06 | 回滚到上一版计划·按钮 | PlanRunRibbon.vue:239 | emit rollback→chatPlans.rollbackRun | `plans.rollback{runId,sessionKey,reason:'user_requested',clientRequestId}`；仅前端 RPC | **M·注册适配** | 高·P·重新实施新修订 |
| PRR-07 | 取消计划运行·按钮 | PlanRunRibbon.vue:273 | onEndPlan→chatPlans.cancelRun | `plans.cancel{runId}`；仅前端 RPC | **M·注册适配** | 中·I·plans.resume（若可续） |
| PRR-08 | 从检查点继续·按钮 | PlanRunRibbon.vue:297 | emit resume→chatPlans.resumeRun | `plans.resume{runId,sessionKey,clientRequestId}`；仅前端 RPC | **M·注册适配** | 高·P·plans.cancel |

#### 恢复与重试

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| CSR-01 | 重试历史/实时订阅·按钮 | ChatSessionRecoveryStatus.vue:33 | requestRetry→retryHistory/retryLive | `chat.history{key,before?,prepend?,retry?}`；`sessions.messages.subscribe{key,...}`；仅前端 RPC | **M·注册适配** | 低·I·无需 |
| CSN-01 | 继续等待·按钮 | ChatStallNotice.vue:14 | emit wait→stallWatchdog.dismiss | — | F·前端状态 | 低·I·新进展后重置 |
| CSN-02 | 中断长等待·按钮 | ChatStallNotice.vue:22 | emit interrupt→onStop | `chat.abort{sessionKey,source:'webui_stop'}`；仅前端 RPC | **M·注册适配** | 中·I·重新发送 |
| CTRB-01 | 从断点续跑·按钮 | ChatTurnRecoveryBanner.vue:21 | emit resume→resumeInterruptedCheckpoint→chatSend.resumeInterruptedTurn | `chat.retry{sessionKey}`；仅前端 RPC | **M·注册适配** | 高·P·chat.abort |
| CTRB-02 | 取消网络等待·按钮 | ChatTurnRecoveryBanner.vue:31 | emit cancel→onStop | `chat.abort{sessionKey,source:'webui_stop'}`；仅前端 RPC | **M·注册适配** | 中·I·重新发送 |
| CFO-01 | 分叉失败重试·按钮 | ChatForkTransitionOverlay.vue:50 | emit retry→retryForkTransition | `chat.history` / `sessions.messages.subscribe`；仅前端 RPC | **M·注册适配** | 低·I·无需 |
| CFO-02 | 返回父会话·按钮 | ChatForkTransitionOverlay.vue:56 | emit returnToParent→router.push | 仅路由/预览状态 | F·前端状态 | 低·I·重新分叉 |
| SM-01 | 沙箱暂停后恢复·按钮 | SystemMessage.vue:38 | onResume→resumeSandbox | `sandbox.resume{sessionKey}`；仅前端 RPC | **M·注册适配** | 中·I·重新发送 |
| SM-02 | 失败轮次重试·按钮 | SystemMessage.vue:45 | emit retry→retryAuthFailure→chatSend.retryLastSend | `chat.send` 幂等重放；无内存记录时仅回填草稿；未见 agent 暴露 | **M·注册适配** | 高·P·chat.abort |
| SM-03 | 打开鉴权设置·按钮 | SystemMessage.vue:55 | emit open-settings→router.push('/settings/provider') | — | F·不控 | 低·I·无需 |
| SM-04 | 失败轮次改计划·按钮 | SystemMessage.vue:61 | emit replan→beginPlanRevision | 仅进入本地修订；提交见 CC-27 | F·前端状态 | 低·I·取消修订 |
| SM-05 | 查看失败日志·按钮 | SystemMessage.vue:67 | emit view-logs→router.push('/logs') | — | F·不控 | 低·I·无需 |
| SM-06 | 展开错误技术细节·原生折叠 | SystemMessage.vue:71 | `<details>` | — | F·前端状态 | 低·I·同键 |

### 四、消息、活动与来源

#### `AssistantMessage.vue`（12）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| AM-01 | 消息体选择分享·卡片点击 | AssistantMessage.vue:12 | onMessageClick→emit toggleShare | — | F·前端状态 | 低·I·同键 |
| AM-02 | 勾选分享消息·按钮 | AssistantMessage.vue:22 | emit toggleShare | — | F·前端状态 | 低·I·同键 |
| AM-03 | 悬停查看用量明细·悬停 | AssistantMessage.vue:241 | metaHovered=true | — | F·前端状态 | 低·I·移出 |
| AM-04 | 固定用量明细·按钮 | AssistantMessage.vue:253 | metaPinned=!metaPinned | — | F·前端状态 | 低·I·同键 |
| AM-05 | Esc 关闭用量明细·快捷键 | AssistantMessage.vue:243 | closeMetaDetails | — | F·前端状态 | 低·I·同键 |
| AM-06 | 复制助手消息·按钮 | AssistantMessage.vue:320 | onCopyClick→copyMessage→copyTextWithFallback | — | F·不控 | 低·I·无需 |
| AM-07 | 引用助手消息·按钮 | AssistantMessage.vue:331 | emit quote→quoteMessage→prefillComposer | — | F·前端状态 | 低·I·删除引用 |
| AM-08 | 查看完整消息·按钮 | AssistantMessage.vue:342 | emit showFullMessage→fullMessageModal.open | — | F·前端状态 | 低·I·同键 |
| AM-09 | 重新生成·按钮 | AssistantMessage.vue:346 | emit regenerate→regenerateMessage→onComposerSend | 同 CV-05，仅前端 RPC | **M·注册适配** | 高·P·chat.abort |
| AM-10 | 路由点赞·按钮 | AssistantMessage.vue:358 | onFeedbackClick('up')→routeFeedback.submit | `router.feedback.submit{decisionId,rating:'up'\|'neutral'}`；仅前端 RPC | **M·注册适配** | 低·I·再次点击撤销 |
| AM-11 | 路由点踩·按钮 | AssistantMessage.vue:370 | onFeedbackClick('down')→routeFeedback.submit | `router.feedback.submit{decisionId,rating:'down'\|'neutral'}`；仅前端 RPC | **M·注册适配** | 低·I·再次点击撤销 |
| AM-12 | 分叉会话·按钮 | AssistantMessage.vue:383 | emit fork→forkConversation→forkRpcRequest | `sessions.forkThroughTurn{key,throughTurnId}`；无 turnId 时 `sessions.fork{key}`；仅前端 RPC | **M·注册适配** | 中·N·无删除子会话通用撤销 |

#### 活动/文本/来源

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| AD-01 | 展开/收起活动·按钮 | ActivityDisclosure.vue:16 | open=!open→writeAssistantActivityExpansion | — | F·前端状态 | 低·I·同键 |
| AN-01 | 展开长叙述·原生折叠 | ActivityNarration.vue:2 | `<details>` | — | F·前端状态 | 低·I·同键 |
| AT-01 | 查看工具原始结果·按钮 | ActivityToolDetails.vue:28 | showRawDetails→emit showResult→showToolResultModal | — | F·前端状态 | 低·I·关闭弹窗 |
| AAT-01 | 展开工具批次·原生折叠 | AssistantActivityTimeline.vue:43 | `<details>` | — | F·前端状态 | 低·I·同键 |
| RP-01 | 展开/收起思考·原生折叠 | ReasoningPart.vue:25 | `<details :open>` | — | F·前端状态 | 低·I·同键 |
| RP-02 | 复制思考文本·按钮 | ReasoningPart.vue:42 | copyTrace→copyTextWithFallback | — | F·不控 | 低·I·无需 |
| SHP-01 | 展开状态历史·原生折叠 | StatusHistoryPart.vue:2 | `<details>` | — | F·前端状态 | 低·I·同键 |
| TP-01 | 展开/收起代码块·动态按钮 | TextPart.vue:198 | toggle listener→codeCollapseState | — | F·前端状态 | 低·I·同键 |
| TP-02 | 复制代码块·动态按钮 | TextPart.vue:171 | copyTextWithFallback(codeText) | — | F·不控 | 低·I·无需 |
| TP-03 | 侧边浏览器打开链接·动态按钮 | TextPart.vue:244 | requestBrowserWorkbenchOpen(anchor.href) | 仅 `window.CustomEvent`，非模型 RPC；agent 可用 `browser{action:"open",url}` | **A·复用** | 低·I·关闭工作台 |
| TP-04 | 定位引用来源·引用 pill | TextPart.vue:261 | decorateCitations.onActivate→emit citation→sourcesRow.focusSource | — | F·前端状态 | 低·I·无需 |
| TP-05 | 打开普通 Markdown 链接·链接 | TextPart.vue:224 | 清洗后 `a[href]`；桌面另可侧边打开 | 外部 URL，非工程动作；agent 可用 `browser{action:"open",url}` | **A·复用** | 低·I·无需 |
| SR-01 | 展开来源列表·按钮 | SourcesRow.vue:7 | open=!open | — | F·前端状态 | 低·I·同键 |
| SR-02 | 打开来源链接·链接 | SourcesRow.vue:26 | `target=_blank` | 外部 URL；agent 可用 `browser{action:"open",url}` | **A·复用** | 低·I·无需 |
| TIC-01 | 展开工具调用·按钮 | ToolInvocationCard.vue:71 | open=!open | — | F·前端状态 | 低·I·同键 |
| TIC-02 | 复制工具参数·按钮 | ToolInvocationCard.vue:91 | copyBlock('args') | — | F·不控 | 低·I·无需 |
| TIC-03 | 复制工具输出·按钮 | ToolInvocationCard.vue:114 | copyBlock('output') | — | F·不控 | 低·I·无需 |
| TIC-04 | 打开工具输出链接·链接 | ToolInvocationCard.vue:124 | `target=_blank` | 外部 URL；agent 可用 `browser{action:"open",url}` | **A·复用** | 低·I·无需 |
| TRM-01 | 原始/树形视图切换·按钮 | ToolResultModal.vue:18 | rawMode=!rawMode | — | F·前端状态 | 低·I·同键 |
| TRM-02 | 换行/保留行宽切换·按钮 | ToolResultModal.vue:27 | wrapLines=!wrapLines | — | F·前端状态 | 低·I·同键 |
| TRM-03 | 复制工具结果·按钮 | ToolResultModal.vue:37 | copyContent | — | F·不控 | 低·I·无需 |
| TRM-04 | 展开 JSON 节点·动态原生折叠 | ToolResultModal.vue:279 | nodeHtml 生成 `<details>` | — | F·前端状态 | 低·I·同键 |
| FMM-01 | 复制完整消息·按钮 | FullMessageModal.vue:15 | copy→copyTextWithFallback | — | F·不控 | 低·I·无需 |

#### `UserMessage.vue`（8）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| UM-01 | 消息体选择分享·卡片点击 | UserMessage.vue:8 | onMessageClick→emit toggleShare | — | F·前端状态 | 低·I·同键 |
| UM-02 | 勾选分享消息·按钮 | UserMessage.vue:18 | emit toggleShare | — | F·前端状态 | 低·I·同键 |
| UM-03 | 下载消息附件·按钮 | UserMessage.vue:47 | downloadAttachment→fetchDisplayAttachmentBlob→downloadBlob | `GET` 附件下载 URL；仅读宿主字节 | F·不控 | 低·I·失败可重试 |
| UM-04 | 展开长消息·按钮 | UserMessage.vue:93 | expanded=!expanded | — | F·前端状态 | 低·I·同键 |
| UM-05 | 复制用户消息·按钮 | UserMessage.vue:116 | onCopyClick→copyMessage | — | F·不控 | 低·I·无需 |
| UM-06 | 引用用户消息·按钮 | UserMessage.vue:127 | emit quote→quoteMessage | — | F·前端状态 | 低·I·删除引用 |
| UM-07 | 查看完整用户消息·按钮 | UserMessage.vue:138 | emit showFullMessage | — | F·前端状态 | 低·I·同键 |
| UM-08 | 编辑用户消息·按钮 | UserMessage.vue:149 | emit edit→editMessage | 仅截断本地显示并回填草稿；发送后才 `chat.send.forkBeforeMessageId` | F·前端状态 | 中·I·放弃编辑可恢复原历史视图 |

#### 编排执行卡

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| ORC-01 | 展开/收起编排运行·按钮 | OrchestrationRunCard.vue:251 | open=!open | — | F·前端状态 | 低·I·同键 |
| ORC-02 | 返回成员分工·按钮 | OrchestrationRunCard.vue:286 | selectedMemberId=null | — | F·前端状态 | 低·I·同键 |
| ORC-03 | 查看成员详情·按钮 | OrchestrationRunCard.vue:374 | selectedMemberId=m.id | — | F·前端状态 | 低·I·返回 |
| ORC-04 | 展开最终答复·按钮 | OrchestrationRunCard.vue:420 | openReply=!openReply | — | F·前端状态 | 低·I·同键 |
| SAC-01 | 卡片聚焦子智能体·卡片点击 | SubagentCard.vue:2 | onFocus→emit focus→openSubagentInSidebar | — | F·前端状态 | 低·I·清过滤 |
| SAC-02 | 按钮聚焦子智能体·按钮 | SubagentCard.vue:15 | onFocus | — | F·前端状态 | 低·I·清过滤 |
| SAC-03 | 展开子智能体摘要·按钮 | SubagentCard.vue:28 | expanded=!expanded | — | F·前端状态 | 低·I·同键 |
| SAC-04 | 复制子会话键·按钮 | SubagentCard.vue:38 | copySession→copyTextWithFallback | — | F·不控 | 低·I·无需 |
| SAC-05 | 查看子智能体 JSON·原生折叠 | SubagentCard.vue:44 | `<details>` | — | F·前端状态 | 低·I·同键 |
| RFX-01 | 展开路由候选明细·按钮 | RouterFxStrip.vue:24 | toggleInspector | — | F·前端状态 | 低·I·同键 |

### 五、产物、媒体与编辑器

#### 产物卡与灯箱

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| ACH-01 | 卡片主体打开产物·按钮 | ArtifactChip.vue:53 | onBodyClick(previewable)→emit open→openFile/openArtifact | 通用打开含本地预览/新 tab/Workbench；不统一为系统打开 | F·不控 | 低·I·关闭预览 |
| ACH-02 | 卡片主体下载产物·按钮 | ArtifactChip.vue:53 | onBodyClick(!previewable)→emit download→downloadArtifact | `GET` 产物下载 URL；仅读字节到本机 | F·不控 | 低·I·无需 |
| ACH-03 | 专用打开按钮·按钮 | ArtifactChip.vue:74 | emit open | 同 ACH-01，通用预览而非统一系统打开 | F·不控 | 低·I·关闭预览 |
| ACH-04 | 专用下载按钮·按钮 | ArtifactChip.vue:84 | emit download | 同 ACH-02 | F·不控 | 低·I·无需 |
| CAL-01 | 打开图片预览·按钮 | ChatArtifactList.vue:20 | openPreview→emit open→openArtifact→lightbox | — | F·不控 | 低·I·关闭预览 |
| CAL-02 | 重试缩略图·按钮 | ChatArtifactList.vue:47 | retryPreview→controller.retry | `GET variant=thumb`；宿主预览读取 | F·不控 | 低·I·无需 |
| CAL-03 | 下载产物·按钮 | ChatArtifactList.vue:56 | emit download→downloadArtifact | `GET` 产物下载 URL | F·不控 | 低·I·无需 |
| AIL-01 | 关闭图片灯箱·按钮/背板 | ArtifactImageLightbox.vue:9 | closePreview→controller.close | — | F·前端状态 | 低·I·同键 |
| AIL-02 | 上一张图片·按钮 | ArtifactImageLightbox.vue:39 | showPreviousImage→controller.show | — | F·前端状态 | 低·I·下一张 |
| AIL-03 | 下一张图片·按钮 | ArtifactImageLightbox.vue:89 | showNextImage | — | F·前端状态 | 低·I·上一张 |
| AIL-04 | 重试全图加载·按钮 | ArtifactImageLightbox.vue:58 | retryFull→fullController.retry | `GET` 全图；宿主预览读取 | F·不控 | 低·I·无需 |
| AIL-05 | 下载当前图片·按钮 | ArtifactImageLightbox.vue:95 | downloadActive→fetchArtifactBlob→downloadBlob | `GET` 产物下载 URL | F·不控 | 低·I·无需 |
| AIL-06 | Esc 关闭灯箱·快捷键 | ArtifactImageLightbox.vue:284 | onLightboxKeydown→closePreview | — | F·前端状态 | 低·I·同键 |
| AIL-07 | ← 上一张·快捷键 | ArtifactImageLightbox.vue:292 | showPreviousImage | — | F·前端状态 | 低·I→ |
| AIL-08 | → 下一张·快捷键 | ArtifactImageLightbox.vue:299 | showNextImage | — | F·前端状态 | 低·I← |
| AA-01 | 加载/播放音频·按钮 | AudioArtifactCard.vue:33 | loadAudio→useInlineMediaArtifact.load | `GET` 音频字节，生成 blob URL | F·不控 | 低·I·释放预览 |
| AA-02 | 原生音频播放控制·媒体控件 | AudioArtifactCard.vue:17 | `<audio controls>` | — | F·不控 | 低·I·暂停 |
| AA-03 | 下载音频·按钮 | AudioArtifactCard.vue:46 | emit download | `GET` 音频下载 URL | F·不控 | 低·I·无需 |
| VAC-01 | 原生视频播放控制·媒体控件 | VideoArtifactCard.vue:8 | `<video controls>`；loaded 后自动 play | — | F·不控 | 低·I·暂停 |
| VAC-02 | 重试视频预览·按钮 | VideoArtifactCard.vue:36 | retryPreview→controller.load/重挂播放器 | `GET` 视频字节 | F·不控 | 低·I·无需 |
| VAC-03 | 下载视频·按钮 | VideoArtifactCard.vue:45 | emit download | `GET` 视频下载 URL | F·不控 | 低·I·无需 |
| VAC-04 | 加载视频预览·按钮 | VideoArtifactCard.vue:61 | loadPreview→controller.load | `GET` 视频字节 | F·不控 | 低·I·取消/卸载 |
| VAC-05 | 取消/卸载预览·按钮 | VideoArtifactCard.vue:93 | unloadPreview→controller.release | — | F·前端状态 | 低·I·重新加载 |

#### `ArtifactInlineEditor.vue`（10）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| AIE-01 | 用系统程序打开·按钮 | ArtifactInlineEditor.vue:14 | emit open-system→artifactActions.openInSystem | 前端系统打开产物；agent `artifacts{action:"open",id\|path}`，不需要 `sessionKey` | **A·复用** | 低·I·关闭系统程序 |
| AIE-02 | 关闭内联编辑器·按钮 | ArtifactInlineEditor.vue:22 | emit close | — | F·前端状态 | 低·I·同键 |
| AIE-03 | 收起/展开大纲·按钮 | ArtifactInlineEditor.vue:51 | outlineCollapsed=!outlineCollapsed | — | F·前端状态 | 低·I·同键 |
| AIE-04 | 大纲跳转·按钮 | ArtifactInlineEditor.vue:63 | scrollToLine(node.line) | — | F·前端状态 | 低·I·反向滚动 |
| AIE-05 | 拖拽调整大纲宽度·指针 | ArtifactInlineEditor.vue:74 | startResize/onResize/stopResize | — | F·前端状态 | 低·I·反向拖拽 |
| AIE-06 | ← 缩窄大纲·快捷键 | ArtifactInlineEditor.vue:75 | nudgeOutline(-16) | — | F·前端状态 | 低·I→ |
| AIE-07 | → 加宽大纲·快捷键 | ArtifactInlineEditor.vue:76 | nudgeOutline(16) | — | F·前端状态 | 低·I← |
| AIE-08 | 重试读取正文·按钮 | ArtifactInlineEditor.vue:85 | loadContent→actions.loadTextContent | `GET` 产物下载 URL；仅读取 | F·不控 | 低·I·无需 |
| AIE-09 | 撤销未保存修改·按钮 | ArtifactInlineEditor.vue:108 | resetDraft→draft=original | — | F·前端状态 | 低·I·重新编辑 |
| AIE-10 | 保存正文·按钮 | ArtifactInlineEditor.vue:113 | save→actions.saveTextContent | `artifacts.edit_inline{id,content,expectedSha256?,sessionKey}`；仅前端 RPC/REST fallback，未证实 agent 工具暴露 | **M·注册适配** | 高·P·用 original 人工恢复 |

#### `DeliverablesDrawer.vue`（10）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| DD-01 | 关闭交付物抽屉·按钮/背板 | DeliverablesDrawer.vue:2 | emit close→closeDeliverables | — | F·前端状态 | 低·I·同键 |
| DD-02 | 打开产物预览·按钮 | DeliverablesDrawer.vue:34 | openPreview→active/loadFull | `GET` 产物字节；本地预览 | F·不控 | 低·I·关闭预览 |
| DD-03 | 关闭预览·按钮/背板 | DeliverablesDrawer.vue:74 | closePreview→active=null | — | F·前端状态 | 低·I·同键 |
| DD-04 | 上一张·按钮 | DeliverablesDrawer.vue:98 | showPreviousImage | — | F·前端状态 | 低·I·下一张 |
| DD-05 | 下一张·按钮 | DeliverablesDrawer.vue:154 | showNextImage | — | F·前端状态 | 低·I·上一张 |
| DD-06 | 重试全图·按钮 | DeliverablesDrawer.vue:117 | retryFull | `GET` 全图 | F·不控 | 低·I·无需 |
| DD-07 | 下载当前产物·按钮 | DeliverablesDrawer.vue:160 | emit download→downloadArtifact | `GET` 下载 URL | F·不控 | 低·I·无需 |
| DD-08 | Esc 关闭抽屉/预览·快捷键 | DeliverablesDrawer.vue:397 | onDocumentKeydown→closePreview/emit close | — | F·前端状态 | 低·I·同键 |
| DD-09 | ← 上一张·快捷键 | DeliverablesDrawer.vue:406 | showPreviousImage | — | F·前端状态 | 低·I→ |
| DD-10 | → 下一张·快捷键 | DeliverablesDrawer.vue:413 | showNextImage | — | F·前端状态 | 低·I← |

### 六、文件树、文件改动与回退

#### `FileExplorerPanel.vue`（20）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| FX-01 | 刷新目录·按钮 | FileExplorerPanel.vue:17 | refresh→loadDir(force) | `sandbox.path.list{path}`；根解析可用 `workspace.status{}`；agent 可用 `list_dir{path}` | **A·复用** | 低·I·无需 |
| FX-02 | 根目录新建文件·按钮 | FileExplorerPanel.vue:20 | askNewFile(rootAbs)→submitDialog | `workspace.file.write{path:<root/name>,content:'',projectPath}`；agent 可用 `write_file{path,content:""}` | **A·复用** | 中·N·workspace.file.delete |
| FX-03 | 根目录新建文件夹·按钮 | FileExplorerPanel.vue:23 | askNewFolder(rootAbs)→submitDialog | `sandbox.path.create-directory{name,parentPath,basePath}`；agent 可用 `make_dir{path}` | **A·复用** | 中·N·workspace.file.delete{recursive:true} |
| FX-04 | 全部折叠·按钮 | FileExplorerPanel.vue:26 | collapseAll→expanded.clear | — | F·前端状态 | 低·I·重新展开 |
| FX-05 | 单击选择/折叠目录·树行 | FileExplorerPanel.vue:49 | onRowClick→selected/toggleDir→loadDir | 目录懒读 `sandbox.path.list{path}`；选中态本地 | F·前端状态 | 低·I·同键 |
| FX-06 | 双击打开文件/折叠目录·树行 | FileExplorerPanel.vue:50 | onRowDblClick→openInEditor/toggleDir | `requestEditorWorkbenchOpen` 为 CustomEvent；目录读取同上 | F·不控 | 低·I·关闭编辑器 |
| FX-07 | 打开右键菜单·右键 | FileExplorerPanel.vue:51 | openMenu→menu | — | F·前端状态 | 低·I·外部点击 |
| FX-08 | Enter 打开文件/折叠目录·快捷键 | FileExplorerPanel.vue:52 | onRowDblClick | 同 FX-06；**异常：树行无 tabindex，原生键盘难聚焦** | F·不控 | 低·I·关闭编辑器 |
| FX-09 | 菜单打开文件·菜单 | FileExplorerPanel.vue:89 | menuOpen→openInEditor | 同 FX-06 | F·不控 | 低·I·关闭编辑器 |
| FX-10 | 目录内新建文件·菜单 | FileExplorerPanel.vue:92 | menuNewFile→askNewFile→submitDialog | 同 FX-02（目标为所选目录）；agent 可用 `write_file{path,content:""}` | **A·复用** | 中·N·删除新文件 |
| FX-11 | 目录内新建文件夹·菜单 | FileExplorerPanel.vue:95 | menuNewFolder→submitDialog | 同 FX-03；agent 可用 `make_dir{path}` | **A·复用** | 中·N·递归删除 |
| FX-12 | 重命名·菜单 | FileExplorerPanel.vue:99 | menuRename→submitDialog | `workspace.file.rename{path,newName,projectPath}`；agent 可用 `move_file{src,dst}` | **A·复用** | 高·N·改回旧名 |
| FX-13 | 删除文件/目录·菜单+确认 | FileExplorerPanel.vue:102 | menuDelete→confirm→rpc.call | `workspace.file.delete{path,projectPath,recursive:isDir}`；agent 可用 `delete_file_permanent{path}` | **A·复用** | 高·N·无通用撤销 |
| FX-14 | 复制绝对路径·菜单 | FileExplorerPanel.vue:106 | menuCopyPath→navigator.clipboard.writeText | — | F·不控 | 低·I·无需 |
| FX-15 | 在文件管理器显示·菜单 | FileExplorerPanel.vue:109 | menuReveal | `workspace.file.reveal{path,projectPath}`；仅前端 RPC | **M·注册适配** | 低·I·关闭文件管理器 |
| FX-16 | 取消新建/重命名·按钮/背板 | FileExplorerPanel.vue:117 | closeDialog | — | F·前端状态 | 低·I·同键 |
| FX-17 | 表单新建文件·表单确认 | FileExplorerPanel.vue:118 | submitDialog(mode=newFile) | 同 FX-02；agent 可用 `write_file{path,content:""}` | **A·复用** | 中·N·删除新文件 |
| FX-18 | 表单新建文件夹·表单确认 | FileExplorerPanel.vue:118 | submitDialog(mode=newFolder) | 同 FX-03；agent 可用 `make_dir{path}` | **A·复用** | 中·N·递归删除 |
| FX-19 | 表单重命名·表单确认 | FileExplorerPanel.vue:118 | submitDialog(mode=rename) | 同 FX-12；agent 可用 `move_file{src,dst}` | **A·复用** | 高·N·改回旧名 |
| FX-20 | Esc 关闭菜单/对话框·快捷键 | FileExplorerPanel.vue:591 | onDocKeydown→closeMenu/closeDialog | — | F·前端状态 | 低·I·同键 |

#### 文件改动卡/抽屉

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| FCC-01 | 展开文件 diff·按钮 | FileChangeCard.vue:8 | expanded=!expanded | — | F·前端状态 | 低·I·同键 |
| FCC-02 | 接受单文件改动·按钮 | FileChangeCard.vue:36 | accept→emit accept→acceptedKeys | 仅确认保留磁盘改动；**无 accept RPC，磁盘不因此改变** | F·前端状态 | 低·I·仅本地确认 |
| FCC-03 | 拒绝并回滚单文件·按钮 | FileChangeCard.vue:45 | emit reject→onReject | `workspace.file_changes.revert{path,kind,before}`；agent 可用 `write_file{path,content:before} 或 delete_file{path}，按变更 kind 组合` | **A·复用** | 高·P·用 after 人工恢复 |
| FCD-01 | 展开 diff 查看器·按钮 | FileChangeDiffViewer.vue:55 | toggle→openPaths | 数据 `sessions.fileChanges{session}`；fallback `artifacts.list{sessionKey,limit:50}` | F·前端状态 | 低·I·同键 |
| FCD-02 | 在编辑器打开改动·按钮 | FileChangeDiffViewer.vue:84 | openInEditor→requestEditorWorkbenchOpen | 仅 CustomEvent | F·不控 | 低·I·关闭编辑器 |
| FCDr-01 | 接受全部改动·按钮 | FileChangesDrawer.vue:19 | onAcceptAll→acceptChange | 仅本地 acceptedKeys；无 accept RPC | F·前端状态 | 低·I·仅本地确认 |
| FCDr-02 | 关闭改动抽屉·按钮/背板 | FileChangesDrawer.vue:2 | emit close | — | F·前端状态 | 低·I·同键 |
| FCDr-03 | Esc 关闭改动抽屉·快捷键 | FileChangesDrawer.vue:78 | useDialogA11y→emit close | — | F·前端状态 | 低·I·同键 |

#### `TurnChangeSummary.vue` 与建议

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| TCS-01 | 展开本轮改动·按钮 | TurnChangeSummary.vue:15 | expanded=!expanded | — | F·前端状态 | 低·I·同键 |
| TCS-02 | 查看改动·按钮 | TurnChangeSummary.vue:27 | emit view→fileChangesOpen=true | — | F·前端状态 | 低·I·同键 |
| TCS-03 | 保留并隐藏汇总·按钮 | TurnChangeSummary.vue:30 | dismiss→dismissed=true | — | F·前端状态 | 低·I·下轮重置 |
| TCS-04 | 打开回滚确认·按钮 | TurnChangeSummary.vue:38 | confirming=true | — | F·前端状态 | 低·I·取消 |
| TCS-05 | 取消回滚·按钮 | TurnChangeSummary.vue:48 | confirming=false | — | F·前端状态 | 低·I·同键 |
| TCS-06 | 确认回滚本轮·按钮 | TurnChangeSummary.vue:57 | confirmRevert→store.revertAll | 先 `workspace.file_changes.list{limit:200}`，再逐文件 `workspace.file_changes.revert{path,kind,before}`；仅前端 RPC | **M·注册适配** | 高·P·部分失败；人工恢复 after |
| TS-01 | 查看改动建议·按钮 | TurnSuggestions.vue:14 | emit view→fileChangesOpen=true | — | F·前端状态 | 低·I·同键 |
| TS-02 | “运行测试”建议·按钮 | TurnSuggestions.vue:23 | emit runTests→prefillComposerFromTurnSuggestion | 仅把测试提示填入 composer，不自动发送 | F·前端状态 | 低·I·删除提示 |
| TS-03 | 回退建议·按钮 | TurnSuggestions.vue:33 | emit revert→requestTurnRevert→活动卡 requestRevert | 仅打开 TCS-04 的确认，不直接回滚 | F·前端状态 | 低·I·取消 |

#### `features/turn-changeset`

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| TCL-01 | 展开回合变更集·按钮 | features/turn-changeset/TurnChangeSetList.vue:17 | expanded=!expanded | — | F·前端状态 | 低·I·同键 |
| TCL-02 | 打开全部回滚确认·按钮 | features/turn-changeset/TurnChangeSetList.vue:39 | askRevert() | — | F·前端状态 | 低·I·取消 |
| TCL-03 | 打开单文件回滚确认·按钮 | features/turn-changeset/TurnChangeSetList.vue:97 | askRevert(entry.path) | — | F·前端状态 | 低·I·取消 |
| TCL-04 | 取消回滚·按钮 | features/turn-changeset/TurnChangeSetList.vue:118 | cancelRevert | — | F·前端状态 | 低·I·同键 |
| TCL-05 | 确认全部/单文件回滚·按钮 | features/turn-changeset/TurnChangeSetList.vue:126 | confirmRevert→useTurnChangeSet.revert(paths?) | 同 TCS-06；无 before 的 artifact 条目只 skipped，不假删除；仅前端 RPC | **M·注册适配** | 高·P·人工恢复 after |
| STP-01 | 展开会话时间轴·按钮 | features/turn-changeset/SessionTimelinePanel.vue:24 | toggle→timeline.load | 动作本体是折叠；展开时读 `sessions.timeline{sessionKey}` | F·前端状态 | 低·I·同键 |
| STP-02 | 缩小时间轴·按钮 | features/turn-changeset/SessionTimelinePanel.vue:43 | zoomBy(-1) | — | F·前端状态 | 低·I·放大 |
| STP-03 | 放大时间轴·按钮 | features/turn-changeset/SessionTimelinePanel.vue:45 | zoomBy(1) | — | F·前端状态 | 低·I·缩小 |
| STP-04 | 适配宽度·按钮 | features/turn-changeset/SessionTimelinePanel.vue:46 | fitToWidth | — | F·前端状态 | 低·I·缩放恢复 |
| STP-05 | 框选/单击时间窗·指针 | features/turn-changeset/SessionTimelinePanel.vue:79 | onPointerDown/Move/Up→selection | 本地时间窗；单击取 ±5 秒 | F·前端状态 | 低·I·清除范围 |
| STP-06 | 聚焦事件·按钮 | features/turn-changeset/SessionTimelinePanel.vue:112 | focusEvent | — | F·前端状态 | 低·I·清范围 |
| STP-07 | 只看该段·按钮 | features/turn-changeset/SessionTimelinePanel.vue:157 | applyScope→timeline.load(selection) | `sessions.timeline{sessionKey,since,until}`（毫秒向下取整）；仅前端 RPC | **M·注册适配** | 低·I·清除范围 |
| STP-08 | 回退该段·按钮 | features/turn-changeset/SessionTimelinePanel.vue:166 | revertScope→timeline.revertRange | `sessions.timeline.revert{sessionKey,since,until}`；仅前端 RPC | **M·注册适配** | 高·P·人工恢复 after |
| STP-09 | 清除范围并重载·按钮 | features/turn-changeset/SessionTimelinePanel.vue:185 | clearScope→timeline.load(null) | `sessions.timeline{sessionKey}`；仅前端 RPC | **M·注册适配** | 低·I·无需 |

### 七、侧栏、侧聊天与工作区

#### `RightSidebar.vue`（26）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| RS-01 | 拖拽侧栏宽度·指针 | RightSidebar.vue:40 | startResize→usePanelResize | localStorage 宽度偏好 | F·前端状态 | 低·I·反向拖拽 |
| RS-02 | 键盘调整侧栏宽度·快捷键 | RightSidebar.vue:41 | onResizeKeydown | 同上 | F·前端状态 | 低·I·反向键 |
| RS-03 | 点击主/次标签·标签 | RightSidebar.vue:53 | selectTab→shellStore.setRightTab/activeSecondaryTab | localStorage/ shell store | F·前端状态 | 低·I·切回 |
| RS-04 | Enter 选标签·快捷键 | RightSidebar.vue:54 | selectTab | 同上 | F·前端状态 | 低·I·切回 |
| RS-05 | Space 选标签·快捷键 | RightSidebar.vue:55 | selectTab | 同上 | F·前端状态 | 低·I·切回 |
| RS-06 | 关闭次级标签·按钮 | RightSidebar.vue:66 | closeTab→openSecondaryTabs | — | F·前端状态 | 低·I·更多菜单重开 |
| RS-07 | 升级宽工作台·按钮 | RightSidebar.vue:85 | emit openWorkbench→openInspectorWorkbench | workbenchStore/shellStore，非模型 RPC | F·不控 | 低·I·回落检查器 |
| RS-08 | 打开侧聊天·按钮 | RightSidebar.vue:99 | openSideChat→selectTab('sideChat') | — | F·前端状态 | 低·I·切回 |
| RS-09 | 打开更多标签菜单·按钮 | RightSidebar.vue:112 | addMenuOpen=!addMenuOpen | — | F·前端状态 | 低·I·同键 |
| RS-10 | 重开已关标签·菜单 | RightSidebar.vue:132 | reopenTab→selectTab | — | F·前端状态 | 低·I·再关闭 |
| RS-11 | 加宽/收窄侧栏·按钮 | RightSidebar.vue:143 | toggleWide→setWidth(420/default) | localStorage | F·前端状态 | 低·I·同键 |
| RS-12 | 关闭侧栏·按钮/遮罩 | RightSidebar.vue:13 | emit close | — | F·前端状态 | 低·I·同键 |
| RS-13 | Esc 关闭模态侧栏·快捷键 | RightSidebar.vue:546 | useDialogA11y→emit close | — | F·前端状态 | 低·I·同键 |
| RS-14 | 展开任务结果·按钮 | RightSidebar.vue:212 | toggleRunRow→openRunRows | — | F·前端状态 | 低·I·同键 |
| RS-15 | 清除子智能体过滤·按钮 | RightSidebar.vue:261 | subagentFilter='' | — | F·前端状态 | 低·I·重新聚焦 |
| RS-16 | 重载产物·按钮 | RightSidebar.vue:299 | emit retryArtifacts→reloadSidebarArtifacts | **A·复用**：`core/src/tools/workbench.rs` 的 artifacts list；参数 `{session_key,...}` | **A·复用** | 低·I·无需 |
| RS-17 | 空产物时聚焦输入·按钮 | RightSidebar.vue:314 | emit compose→focusComposer | — | F·前端状态 | 低·I·无需 |
| RS-18 | 应用内打开/编辑产物·按钮 | RightSidebar.vue:343 | emit openArtifact→onSidebarOpenArtifact | 本地 workbench/inline editor | F·不控 | 低·I·关闭预览 |
| RS-19 | 系统程序打开产物·按钮 | RightSidebar.vue:351 | emit openArtifactSystem→artifactActions.openInSystem | 前端系统打开产物；agent `artifacts{action:"open",id\|path}`，不需要 `sessionKey` | **A·复用** | 低·I·关闭系统程序 |
| RS-20 | 打开产物更多菜单·按钮 | RightSidebar.vue:362 | toggleMenu | — | F·前端状态 | 低·I·同键 |
| RS-21 | 菜单预览产物·菜单 | RightSidebar.vue:368 | previewArtifact→emit openArtifact | 同 RS-18 | F·不控 | 低·I·关闭预览 |
| RS-22 | 菜单编辑产物·菜单 | RightSidebar.vue:373 | editArtifact→emit openArtifact | 同 RS-18 | F·不控 | 低·I·关闭编辑器 |
| RS-23 | 菜单系统打开产物·菜单 | RightSidebar.vue:378 | openArtifactSystemAction | 前端系统打开产物；agent `artifacts{action:"open",id\|path}`，不需要 `sessionKey` | **A·复用** | 低·I·关闭系统程序 |
| RS-24 | 复制产物路径·菜单 | RightSidebar.vue:383 | copyArtifactPath→navigator.clipboard | — | F·不控 | 低·I·无需 |
| RS-25 | 展开侧栏·边缘按钮 | RightSidebar.vue:436 | emit open | — | F·前端状态 | 低·I·同键 |
| RS-26 | Esc 关闭标签/产物菜单·快捷键 | RightSidebar.vue:792 | addMenuOpen=false；RightSidebar.vue:1015 关闭 openMenuKey | — | F·前端状态 | 低·I·同键 |

#### `SharePreviewModal.vue`（6）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| SPM-01 | 关闭分享预览·按钮/背板 | SharePreviewModal.vue:2 | emit close→closeSharePreview | — | F·前端状态 | 低·I·同键 |
| SPM-02 | Esc 关闭分享预览·快捷键 | SharePreviewModal.vue:158 | onDocumentKeydown→emit close | — | F·前端状态 | 低·I·同键 |
| SPM-03 | 浅色分享主题·按钮 | SharePreviewModal.vue:57 | emit setTheme('light')→onShareSetTheme→buildShareImage | — | F·不控 | 低·I·切回旧主题 |
| SPM-04 | 深色分享主题·按钮 | SharePreviewModal.vue:68 | emit setTheme('dark')→onShareSetTheme→buildShareImage | — | F·不控 | 低·I·切回旧主题 |
| SPM-05 | 复制分享图片·按钮 | SharePreviewModal.vue:81 | emit copy→onShareCopy→copyImageToClipboard | — | F·不控 | 低·I·无需 |
| SPM-06 | 下载分享图片·按钮 | SharePreviewModal.vue:90 | emit download→onShareDownload→downloadBlob | — | F·不控 | 低·I·无需 |

#### `SideChatPanel.vue`（6）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| SC-01 | 新侧聊天·按钮 | SideChatPanel.vue:35 | startNewChat→createKey/persistKey | 仅新 side session key；首轮 `chat.send` 自动创建 | F·前端状态 | 中·N·旧侧会话仍保留 |
| SC-02 | 停止侧聊天·按钮 | SideChatPanel.vue:46 | stop | `chat.abort{sessionKey:sideKey,source:'webui_stop'}`；仅前端 RPC | **M·注册适配** | 中·I·重新发送 |
| SC-03 | 附加主会话上下文·开关 | SideChatPanel.vue:61 | toggleContextAttachment | 下一次 `chat.send.contextRefs:[{kind:'session',id:mainKey}]` | F·前端状态 | 中·I·同键 |
| SC-04 | 重试侧聊天失败轮·按钮 | SideChatPanel.vue:104 | retry→dispatch(lastAttempt) | `chat.send{sessionKey:sideKey,message,clientRequestId,clientMessageId,queueMode:'followup',contextRefs?}`；仅前端 RPC | **M·注册适配** | 高·P·chat.abort |
| SC-05 | 发送侧聊天·表单 | SideChatPanel.vue:150 | submit→send | 同 SC-04 | **M·注册适配** | 高·P·chat.abort |
| SC-06 | Enter 发送侧聊天·快捷键 | SideChatPanel.vue:158 | onComposerKeydown→submit | 同 SC-04 | **M·注册适配** | 高·P·chat.abort |

#### 工作区/专家/交接

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| ES-01 | 采用空态建议·按钮 | EmptyStateChips.vue:31 | emit pick→applyLandingSuggestion | 仅预填 composer | F·前端状态 | 低·I·删除草稿 |
| ES-02 | 打开最近项目·按钮 | EmptyStateChips.vue:52 | selectRecentWorkspace→projectWorkspaces.openWorkspace→requestFreshTask | `workspaces.open{path}`；仅前端 RPC | **M·注册适配** | 中·I·重开旧项目 |
| ESP-01 | 打开专家会话菜单·按钮 | ExpertSessionPicker.vue:75 | toggle | — | F·前端状态 | 低·I·同键 |
| ESP-02 | 新专家会话·菜单 | ExpertSessionPicker.vue:95 | startSession→newWebchatSessionKey→router.push | 仅新路由会话键；首轮 `chat.send` 落库 | F·前端状态 | 中·N·旧会话保留 |
| ESP-03 | Esc 关闭专家菜单·快捷键 | ExpertSessionPicker.vue:54 | close(true) | — | F·前端状态 | 低·I·同键 |
| HNC-01 | 引用交接单·按钮 | HandoffNoticeCard.vue:13 | emit use→applyHandoffNotice→appendComposerText | 仅把 `handoff/<name>` 引用写入草稿 | F·前端状态 | 低·I·删除草稿 |
| HNC-02 | 编辑器打开交接单·按钮 | HandoffNoticeCard.vue:19 | emit open→openHandoffInEditor→router.push('/editor') | — | F·不控 | 低·I·关闭编辑器 |

### 八、产线（Line）

#### `ShapeRail.vue`（13；均为本地 spec 草稿）

执行时可通过 `line.preflight{spec,modeKey}` 或 `line.run{spec,modeKey,confirmed,sessionKey,predictedP90Ms?}` 表达；下列编辑本身只写本地持久化 spec，**没有独立的 spec.set RPC，也未证实 agent 工具适配**。

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| SRail-01 | 应用产线配方·按钮 | line/ShapeRail.vue:12 | emit apply-recipe→onRecipe→setSpec | 执行时完整 `spec` 可上送；本地配方偏好 | F·前端状态 | 中·I·重选旧配方 |
| SRail-02 | 阶段左移·按钮 | line/ShapeRail.vue:34 | move→setSpec | 同上 | F·前端状态 | 中·I·右移 |
| SRail-03 | 阶段右移·按钮 | line/ShapeRail.vue:43 | move→setSpec | 同上 | F·前端状态 | 中·I·左移 |
| SRail-04 | 删除阶段·按钮 | line/ShapeRail.vue:52 | remove→setSpec | 同上 | F·前端状态 | 中·I·重新添加 |
| SRail-05 | 选择阶段形状·按钮 | line/ShapeRail.vue:68 | pickPattern→setStagePattern→setSpec | 同上 | F·前端状态 | 高·I·改回旧形状 |
| SRail-06 | 并行度减一·按钮 | line/ShapeRail.vue:84 | setWidth(width-1) | 同上 | F·前端状态 | 高·I·加一 |
| SRail-07 | 数字输入并行度·数字框 | line/ShapeRail.vue:96 | onWidthInput→setWidth | 同上 | F·前端状态 | 高·I·恢复旧值 |
| SRail-08 | 并行度加一·按钮 | line/ShapeRail.vue:103 | setWidth(width+1) | 同上 | F·前端状态 | 高·I·减一 |
| SRail-09 | 打开名册·按钮 | line/ShapeRail.vue:122 | emit open-roster→rosterStageId | — | F·前端状态 | 低·I·关闭抽屉 |
| SRail-10 | 是否汇总·开关 | line/ShapeRail.vue:134 | patch{synthesize}→setSpec | 同本组说明 | F·前端状态 | 中·I·同键 |
| SRail-11 | 编辑阶段备注·输入 | line/ShapeRail.vue:145 | patch{note}→setSpec | 同本组说明 | F·前端状态 | 低·I·清空备注 |
| SRail-12 | 添加阶段·按钮 | line/ShapeRail.vue:171 | add→createStage→setSpec | 同本组说明 | F·前端状态 | 中·I·删除阶段 |
| SRail-13 | 打开判据·按钮 | line/ShapeRail.vue:176 | emit open-criteria→criteriaOpen=true | — | F·前端状态 | 低·I·关闭抽屉 |

#### `RosterSheet.vue`、`CriteriaSheet.vue`

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| ROS-01 | 选择团队/角色·复选 | line/RosterSheet.vue:18 | toggle→toggleRoster→writeStage | 本地 `stage.roster`；执行时进入 `line.run.spec` | F·前端状态 | 高·I·同键 |
| ROS-02 | 选择蜂群切面·复选 | line/RosterSheet.vue:49 | toggleFacet→writeStage | 本地 `stage.facets` | F·前端状态 | 中·I·同键 |
| ROS-03 | 清空名册·按钮 | line/RosterSheet.vue:63 | clearCast→roster=[],width=1 | 本地 spec | F·前端状态 | 高·I·重选 |
| ROS-04 | 完成名册·按钮 | line/RosterSheet.vue:66 | emit close | — | F·前端状态 | 低·I·同键 |
| CS-01 | 编辑验收条款·输入 | line/CriteriaSheet.vue:23 | setClause→setSpec | 本地 `spec.acceptance`；执行时入 `line.run.spec` | F·前端状态 | 中·I·恢复旧文案 |
| CS-02 | 删除验收条款·按钮 | line/CriteriaSheet.vue:29 | removeClause→setSpec | 同上 | F·前端状态 | 中·I·重新添加 |
| CS-03 | 添加验收条款·按钮 | line/CriteriaSheet.vue:35 | addClause→setSpec | 同上 | F·前端状态 | 中·I·删除条款 |
| CS-04 | 最大失败概率·滑块 | line/CriteriaSheet.vue:58 | setCriteria{maxFailProbability} | 本地 `spec.criteria` | F·前端状态 | 中·I·恢复旧值 |
| CS-05 | 使用默认失败概率·可点文本 | line/CriteriaSheet.vue:60 | setCriteria(default) | 同上 | F·前端状态 | 中·I·恢复旧值 |
| CS-06 | token 预算·数字框 | line/CriteriaSheet.vue:75 | setCriteria{budgetTokens:number\|null} | 同上 | F·前端状态 | 高·I·恢复旧值/清空 |
| CS-07 | 截止时间·数字框 | line/CriteriaSheet.vue:86 | setCriteria{deadlineMs:number\|null} | 同上 | F·前端状态 | 高·I·恢复旧值/清空 |

#### 产线停靠、预演、回执

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| LD-01 | 从旧挡位生成产线·按钮 | line/LineDock.vue:45 | useLegacyGear→armNextFromLegacy | 仅本地 spec/armed | F·前端状态 | 高·I·恢复旧 spec |
| LD-02 | 挂线开关·开关 | line/LineDock.vue:80 | toggleArm→line.armed | localStorage；无独立 arm RPC | F·前端状态 | 高·I·同键 |
| LD-03 | 展开装配台·按钮 | line/LineDock.vue:93 | open=!open→localStorage | — | F·前端状态 | 低·I·同键 |
| LC-01 | 装配台挂线开关·开关 | line/LineComposer.vue:19 | toggleArm→emit update:armed→line.armed | 同 LD-02 | F·前端状态 | 高·I·同键 |
| LC-02 | 重算预演·按钮 | line/LineComposer.vue:100 | emit preflight-refresh→line.refreshPreflight | `line.preflight{spec,modeKey}`；并行 `line.plan{spec,modeKey}`；仅前端 RPC | **M·注册适配** | 低·I·无需 |
| LRC-01 | 展开阶段回执·按钮 | line/LineRunCard.vue:52 | toggle(row.key) | — | F·前端状态 | 低·I·同键 |
| LRC-02 | 请求复盘·按钮 | line/LineRunCard.vue:164 | requestRetro→emit load-retro→line.loadRetro | `line.retro{runId}`；仅前端 RPC | **M·注册适配** | 低·I·无需 |
| FWC-01 | 重试复盘·按钮 | line/FiveWhyCard.vue:17 | requestRetry→emit retry→onLoadRetro | `line.retro{runId}`；仅前端 RPC | **M·注册适配** | 低·I·无需 |
| FWC-02 | 关闭复盘·按钮 | line/FiveWhyCard.vue:170 | emit close→retroOpen=false | — | F·前端状态 | 低·I·同键 |

### 九、媒体剪辑与提示缓存

#### `features/media-edit/MediaEditPanel.vue`（5）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| MEP-01 | 展开/收起剪辑面板·按钮 | features/media-edit/MediaEditPanel.vue:24 | expanded=!expanded | 项目数据 `media.edit.state{sessionKey?,projectPath?}` | F·前端状态 | 低·I·同键 |
| MEP-02 | 选择片段·时间线/计划按钮 | features/media-edit/MediaEditPanel.vue:84 | selectSegment(id) | — | F·前端状态 | 低·I·再点取消 |
| MEP-03 | 引用片段到输入框·按钮 | features/media-edit/MediaEditPanel.vue:118 | referenceSegment→segmentReferenceText→handleMediaEditReference | 仅追加文本到 composer | F·前端状态 | 低·I·删除引用 |
| MEP-04 | 预览当前版本·按钮 | features/media-edit/MediaEditPanel.vue:221 | openPreview→emit openArtifact | 本地产物预览 | F·不控 | 低·I·关闭预览 |
| MEP-05 | 回滚到历史版本·按钮 | features/media-edit/MediaEditPanel.vue:254 | rollbackTo→useMediaEditProject.rollback | 前端 `media.edit.rollback{projectId,version,projectPath}`；Rust ToolRegistry `media action=rollback{project,version}`，后端新建版本；`projectPath` 必须对应当前注册工作区根 | **A·复用** | 高·N·再回滚到先前版本 |

#### `PromptCacheKeepaliveDialog.vue`（4）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| PCK-01 | 编辑保活启用草稿·开关 | PromptCacheKeepaliveDialog.vue:34 | draftEnabled=ControlSwitch v-model | 保存时才调用 RPC；仅本地草稿 | F·前端状态 | 中·I·同键 |
| PCK-02 | 关闭/取消保活对话框·按钮/背板 | PromptCacheKeepaliveDialog.vue:4 | close→emit close | — | F·前端状态 | 低·I·同键 |
| PCK-03 | Esc 关闭保活对话框·快捷键 | PromptCacheKeepaliveDialog.vue:327 | useDialogA11y→close | — | F·前端状态 | 低·I·同键 |
| PCK-04 | 保存保活配置·按钮 | PromptCacheKeepaliveDialog.vue:175 | save→rpc.call→emit saved | `sessions.promptCacheKeepalive.set{key,enabled,ttlSeconds,idleTimeoutSeconds}`；读取为 `.status{key}`；仅前端 RPC | **M·注册适配** | 高·I·恢复旧配置/禁用 |

### 十、其余卡片与本地动作

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| APB-01 | 打开智能体页·按钮 | AgentPersonaBadge.vue:47 | openAgents→router.push('/agents') | — | F·不控 | 低·I·无需 |
| DRC-01 | 展开交付回执·按钮 | DeliveryReceiptCard.vue:21 | open=!open | — | F·前端状态 | 低·I·同键 |
| DRC-02 | 展开单个改动·按钮 | DeliveryReceiptCard.vue:67 | toggleChange→openedChangePath | — | F·前端状态 | 低·I·同键 |
| DRC-03 | 刷新交付回执·按钮 | DeliveryReceiptCard.vue:130 | load | `task.receipt{sessionKey,limit:50,since?,until?}`；仅前端 RPC | **M·注册适配** | 低·I·无需 |
| MFP-01 | 打开记忆楼层·按钮 | MemoryFloorsPopover.vue:12 | toggleOpen | — | F·前端状态 | 低·I·同键 |
| MFP-02 | 关闭记忆楼层·按钮 | MemoryFloorsPopover.vue:35 | close | — | F·前端状态 | 低·I·同键 |
| MFP-03 | Esc 关闭记忆楼层·快捷键 | MemoryFloorsPopover.vue:24 | close | — | F·前端状态 | 低·I·同键 |
| MFP-04 | 重试读取楼层·按钮 | MemoryFloorsPopover.vue:44 | load | `memory.layers.switches.get{}`；仅前端 RPC | **M·注册适配** | 低·I·无需 |
| MFP-05 | 切换单层记忆·开关 | MemoryFloorsPopover.vue:70 | toggle→persist | `memory.layers.switches.set{layers:{id:boolean}}`；仅前端 RPC | **M·注册适配** | 中·I·恢复旧值 |
| MFP-06 | 全开可切楼层·按钮 | MemoryFloorsPopover.vue:85 | setAll(true) | `memory.layers.switches.set{layers:{id:true,...}}`；锁定层除外；仅前端 RPC | **M·注册适配** | 中·I·恢复旧值 |
| MFP-07 | 全关可切楼层·按钮 | MemoryFloorsPopover.vue:88 | setAll(false) | `memory.layers.switches.set{layers:{id:false,...}}`；锁定层保持；仅前端 RPC | **M·注册适配** | 中·I·恢复旧值 |
| CSH-01 | 关闭通用内容抽屉·按钮/背板 | ContentSheet.vue:2 | emit close；useDialogA11y | — | F·前端状态 | 低·I·同键 |
| CSH-02 | Esc 关闭通用内容抽屉·快捷键 | ContentSheet.vue:46 | useDialogA11y→emit close | — | F·前端状态 | 低·I·同键 |

#### `ConversationMinimap.vue`（7）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| CM-01 | 点击回合标记导航·按钮 | ConversationMinimap.vue:34 | navigateTo→emit navigate/navigateEnd | — | F·前端状态 | 低·I·反向滚动 |
| CM-02 | 悬停/指针透镜预览·指针 | ConversationMinimap.vue:35 | showHoverPreview/onListPointerMove | — | F·前端状态 | 低·I·移出 |
| CM-03 | 焦点预览·焦点 | ConversationMinimap.vue:36 | showFocusPreview | — | F·前端状态 | 低·I·移焦 |
| CM-04 | 方向键/Home/End 移动标记·快捷键 | ConversationMinimap.vue:668 | marker.focus→showFocusPreview | — | F·前端状态 | 低·I·同键 |
| CM-05 | Enter/Space 导航·快捷键 | ConversationMinimap.vue:674 | navigateTo(index,true) | — | F·前端状态 | 低·I·反向滚动 |
| CM-06 | Esc 关闭预览·快捷键 | ConversationMinimap.vue:678 | hovered/focused/pointerLens=null | — | F·前端状态 | 低·I·同键 |
| CM-07 | 滚动/移出关闭预览·滚动/指针 | ConversationMinimap.vue:13 | closeHoverPreview | — | F·前端状态 | 低·I·重新悬停 |

#### `ComposerMentionPopover.vue`（2）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| CMPo-01 | 点击 @ 候选·按钮 | ComposerMentionPopover.vue:168 | pick→emit select→applyMention/addContextRef | 候选来自 `context.references{q,workspaceId,limit:6}`、`experts.list{}`、`agents.list{}`；选中本身仅本地 | F·前端状态 | 低·I·移除引用 |
| CMPo-02 | 悬停高亮候选·悬停 | ComposerMentionPopover.vue:167 | active=i | — | F·前端状态 | 低·I·移动 |

#### `PendingQueue.vue`（9）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| PQ-01 | 立即发送队列项·按钮 | PendingQueue.vue:37 | emit sendNow→sendPendingNow | 空闲时 `chat.send`；忙时仅调整为下一队首；仅前端 RPC | **M·注册适配** | 高·P·chat.abort |
| PQ-02 | steer 队列项·按钮 | PendingQueue.vue:48 | emit steer→steerPendingMessage | `sessions.steer.v2{key,message,expected_turn_id,client_request_id,client_message_id,surface_id:'webui',_source}`；不支持时回退队列；仅前端 RPC | **M·注册适配** | 高·P·chat.abort |
| PQ-03 | 删除队列项·按钮 | PendingQueue.vue:59 | emit remove→removePendingChip | — | F·前端状态 | 低·N·重新输入 |
| PQ-04 | 打开队列更多·按钮 | PendingQueue.vue:73 | toggleMenu | — | F·前端状态 | 低·I·同键 |
| PQ-05 | 编辑队列项·菜单 | PendingQueue.vue:87 | chooseEdit→editPendingMessage | — | F·前端状态 | 低·I·重新入队 |
| PQ-06 | 清空队列·菜单 | PendingQueue.vue:92 | chooseClear→clearPendingQueue | — | F·前端状态 | 中·N·重新输入 |
| PQ-07 | 队列项上移·按钮 | PendingQueue.vue:105 | emit move(index,-1)→movePendingMessage | — | F·前端状态 | 低·I·下移 |
| PQ-08 | 队列项下移·按钮 | PendingQueue.vue:115 | emit move(index,1) | — | F·前端状态 | 低·I·上移 |
| PQ-09 | Esc 关闭队列菜单·快捷键 | PendingQueue.vue:266 | openMenuIndex=null | — | F·前端状态 | 低·I·同键 |

### 十一、MetaSkill 与记忆运行

#### `MetaPreflightCard.vue`、`MetaRibbon.vue`

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| MPC-01 | 使用默认值并继续·按钮 | MetaPreflightCard.vue:129 | onAction('defaults')→metaRuns.onPreflightAction | `meta.runs.confirm_preflight{sessionKey,runId,run_id,interpretedRequest,fields,useDefaults:true}`；再隐藏 `chat.send`；仅前端 RPC | **M·注册适配** | 高·P·chat.abort |
| MPC-02 | 忽略预检·按钮 | MetaPreflightCard.vue:138 | onAction('dismiss')→setPreflightPhase(cancelled) | 仅本地取消，不重放 | F·前端状态 | 低·I·恢复运行可再现 |
| MPC-03 | 确认并启动·按钮 | MetaPreflightCard.vue:149 | onAction('continue') | 同 MPC-01，但 useDefaults=false | **M·注册适配** | 高·P·chat.abort |
| MR-01 | 折叠运行带·按钮 | MetaRibbon.vue:22 | collapsed=!collapsed | — | F·前端状态 | 低·I·同键 |
| MR-02 | 点击步骤 chip 定位·按钮 | MetaRibbon.vue:50 | onChipClick→scrollToStepCard | — | F·前端状态 | 低·I·反向滚动 |
| MR-03 | Enter 定位步骤·快捷键 | MetaRibbon.vue:51 | onChipClick | — | F·前端状态 | 低·I·反向滚动 |
| MR-04 | Space 定位步骤·快捷键 | MetaRibbon.vue:52 | onChipClick | — | F·前端状态 | 低·I·反向滚动 |
| MR-05 | 重跑/步骤 replay·按钮 | MetaRibbon.vue:66 | onActionClick(retry-run/retry-step/retry-with-partial-context) | `meta.runs.replay{sessionKey,runId,run_id,mode,action?,stepId?,prepareLive?:true}`；二次提交 `{...,replayToken}`；随后隐藏 `chat.send`；仅前端 RPC | **M·注册适配** | 高·P·chat.abort；付费动作先人工复核 |
| MR-06 | 换技能/看详情/提示型营救·按钮 | MetaRibbon.vue:66 | onActionClick(switch-skill/show-detail/TOAST_ACTIONS) | 仅聚焦、滚动或 toast；不发 replay | F·前端状态 | 低·I·无需 |

#### `MetaSkillSetupCard.vue`（5）

| 动作 ID | 名称·入口 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数 | 分类·处置 | 危险·幂等·撤销 |
|---|---|---|---|---|---|---|
| MSC-01 | 取消/隐藏 setup·按钮 | MetaSkillSetupCard.vue:188 | emit cancel→cancelSetup | 有待恢复启动时 `meta.drafts.discard{sessionKey,clientRequestId}`；仅隐藏时本地；未见 agent 暴露 | **M·注册适配** | 高·P·草稿可恢复；接受后不可撤 |
| MSC-02 | 配置所需服务商·按钮 | MetaSkillSetupCard.vue:201 | emit configure→openMetaSetupProviderSettings | 路由 + durable handoff，不是直接 RPC | F·不控 | 高·I·返回可恢复 |
| MSC-03 | 重试 readiness/安装/启动·按钮 | MetaSkillSetupCard.vue:213 | emit retry→retrySetup | `meta.run{...}`、`meta.setup.plan{name}`、`meta.setup.status{...}` 或 `meta.setup.install{...}`（按阶段）；仅前端 RPC | **M·注册适配** | 高·P·安装作业可轮询；启动可 abort |
| MSC-04 | 安装并继续·按钮 | MetaSkillSetupCard.vue:222 | emit confirm→startInstall | `meta.setup.install{name/actionIds,...}`；随后 `meta.setup.status`，最终 `meta.run` + `chat.send`；仅前端 RPC | **M·注册适配** | 高·P·无通用卸载；启动可 abort |
| MSC-05 | 打开依赖来源链接·链接 | MetaSkillSetupCard.vue:53 | `href=action.source,target=_blank` | 外部 HTTPS；非工程 RPC；agent 可用 `browser{action:"open",url}` | **A·复用** | 低·I·无需 |

### 十二、计数复核与异常项

#### 零直接入口文件

以下文件只有转发或静态展示，未计入 481：

- `components/chat/ToolCallTimeline.vue`：仅把事件转交范围外 `RunTrace`。
- `components/chat/parts/InterruptPart.vue`：仅转交 `ApprovalCard` / `ClarifyCard`，动作已在实际控件源文件计数。
- `components/chat/line/LineRunPanel.vue`：仅装配 `LineRunCard` / `FiveWhyCard`。
- `components/chat/line/PreflightCard.vue`：纯预演展示，无动作入口。

#### 禁用、空 handler 或静态元素（未计数）

1. **时间轴“重跑失败节点”**：`features/turn-changeset/SessionTimelinePanel.vue:176` 的 `rerunScope` 在 `:540` 是空函数；按钮通常由 `capabilities.rerun=false` 禁用。按规则不单独计数。若补能力，应新增 `sessions.timeline.rerun{sessionKey,since,until,eventIds?}` 并同步注册 agent 适配器，危险高、非幂等、撤销为 `chat.abort`。
2. **保活说明按钮**：`PromptCacheKeepaliveDialog.vue:47,83` 两枚字段 help 按钮无 click handler，仅靠 CSS hover/focus 显示 tooltip，未计数。
3. **云端工作位置**：`ChatComposerContextBar.vue:139-155` 的 cloud 选项原生 disabled，未计数；本地/远程分别计入 CCB-07/CCB-08。
4. **静态分支选项**：`ChatComposerContextBar.vue:103-116` 只有只读 `role=option`，无 checkout handler，未计数。
5. **不可回退产物锁**：`TurnChangeSetList.vue:101-108` 是静态锁图标，未计数；没有 before 正文的 artifact 在真实回滚中也只记 `skipped`。
6. **纯展示运行态**：`PlanRunRibbon.vue:313-333` 的静态 summary 没有 handler，未计数；`ExecutionTodoMarker` 等 likewise。
7. **按钮外观的 tooltip/链接字段**：普通表单输入、自由文本框不逐个计数，只有直接提交/即时 patch 的控件才计入；因此 Clarify 的 bool/text 字段只计“选择/其他/提交”，而未把每次击键算成动作。

### 不确定项与复验方法

1. **A 类仅覆盖已读材料能直接指向 agent 工具实现的 22 项。** 本次没有把 `core/src/gateway/methods.rs` 当成 ToolRegistry，也没有把前端 `rpc.call` 当成 ACP `tools.invoke`。其余未证实完整 agent 参数的前端 RPC 动作均保守列为 M，并写「有 RPC，需注册 agent 命令/适配器」。
2. **`core/src/tools/workbench.rs` 的证据边界。** 已读片段能确认 artifacts list/get/register/open 与 team_board members/compositions 的工具实现路径；前端 RPC 名 `open_in_system` 不等于工具 action 名。未据此断言所有 artifacts RPC 都对 agent 暴露；`artifacts.edit_inline` 尤其仍列 M。复验应沿该文件的注册/导出路径确认工具名、schema 和调用方式，而不能只看函数存在。
3. **审批动作有等价 WS RPC，但未证实 agent 暴露。** `useChatApprovals.ts` 实际走 `POST /api/approvals/resolve`；`pyengine/.../rpc_approvals.py` 有 `exec|plugin.approval.resolve{approved,id,choice}`。因未读到 ToolRegistry/ACP 注册，AC-01～04 全部 M。复验需分别查 exec/plugin 的 agent 注册，不可只证明 REST 可用。
4. **REST-only 缺口。** 附件上传、语音转写、审批旁路分别只有 `POST /api/v1/files/upload`、`POST /api/audio/transcribe`、`POST /api/elevated-mode`，需同时补后端统一命令与 agent 注册；小附件虽能随 `chat.send.attachments` 上行，但 `chat.send` 本身也未证实为 agent 工具，故不因此升 A。
5. **本地编排与产线配置没有独立偏好写 RPC。** 子智能体、团队、蜂群、能力、Line spec/roster/criteria 都是本地草稿；只有执行/预演时才把完整参数送入 `orchestrate.run`、`line.preflight` 或 `line.run`。即使未来把这些 RPC 注册给 agent，若目标是“只改默认配置而不执行”，仍需单独偏好命令。
6. **副作用与撤销是初判，未执行破坏性实测。** 尤其 `workspace.file.delete{recursive:true}`、`sessions.reset`、文件/时间范围回滚、`media.edit.rollback`、`meta.setup.install`、模型自定义 upsert。复验必须使用一次性临时目录和隔离会话，并保存 before/after 与请求 ID；不要在真实用户工程上验证撤销。
7. **覆盖核对方式。** 可用只读检索重新生成候选集，再逐项与本表 `file:line` 对账：在指定视图、chat 组件和两个 features 目录搜索 `@...=`、`<button|<summary|<details|<form|role="button"|tabindex="0"`，在 composables 搜索 `addEventListener|keydown|keyup|dragstart|drop`；对 `ToolCallTimeline` / `InterruptPart` 等转发组件沿 emit 到真实控件源文件计数，避免父子重复。
8. **本表不涵盖 WorkbenchHost/Workbench 通用组件或 settings。** `requestEditorWorkbenchOpen`、`requestBrowserWorkbenchOpen`、Tauri `platform.files.openArtifact` 等仅用于追踪落点，未把其实现细节算作聊天面板新增 agent 工具。

## 3. Workbench 与全局组件

- 日期：2026-11-07
- 方法：只读源码逐文件核查；未改产品代码、未 commit。
- 总数：**549**。三分类：**A 已可寻址 42 / F 只存在于前端 387 / M 完全缺失 120**。
- 范围：`components/workbench/**`、`workbench/**`、`App.vue`、`components/**`；排除 `views/**`、`components/chat/**`、`components/settings/**`、`components/setup/**` 及 chat 专属快捷键/composables/stores。根级 `SetupField.vue`、`OnboardingOverlay.vue` 因不在排除目录内而保留。
- 计数：同文件同语义同入口形态记 1；`v-for` 只记定义一次；按钮与快捷键分别计数；共享组件只在定义文件计一次。父级仅转发子组件事件时不重复计数。同语义的重复按钮（如工具栏与错误态重试）合并；原生 `<details>` 折叠按文件/语义区计一次。
- 分类：A=模型已有注册工具/命令且参数可完整表达；F=只改变本地 UI、草稿、路由、剪贴板或本地缓存；M=有实际后端/原生副作用或独立后端读取，但模型无对应命令。单纯 `fetch`、Tauri `invoke`、WebSocket `rpcStore.call` 不自动算 A。
- 危险：低=本地/只读；中=配置、外部资源或内容写入；高=执行、删除、进程/系统控制。幂等/撤销为静态初判，不代表后端另有事务保证。
- 路径均相对 `webui/src/`。RPC 栏先写实际前端调用，分号后写模型可复用工具；`模型无` 表示未找到注册工具/命令。F 的 `—` 表示该动作本身无后端调用。

| ID | 动作名称 | 入口类型 | file:line | handler→store/composable 调用链 | 后端 RPC/事件及参数（含模型映射） | 分类 | 处置 | 危险 | 幂等与撤销初判 |
|---|---|---|---|---|---|---|---|---|---|
| 001 | 新增面板菜单开关 | 按钮 | components/workbench/WorkbenchAddMenu.vue:28 | `toggle`→本地 `open/stage` | — | F | 前端状态不入工程 | 低 | 幂等；再点关闭 |
| 002 | 新建终端面板 | 菜单 | components/workbench/WorkbenchAddMenu.vue:52 | `pickTerminal`→emit→`openTerminal`→`sandbox.terminal.spawn{cwd?,root(s)?,shell?,cols?,rows?}` | 模型 `terminal(action=spawn)` | A | 复用 | 高 | 非幂等（新 PTY）；kill 可撤销 |
| 003 | 进入浏览器地址表单 | 菜单 | components/workbench/WorkbenchAddMenu.vue:56 | `startBrowser`→本地 `stage='browser'` | — | F | 前端状态不入工程 | 低 | 幂等；返回可撤销 |
| 004 | 进入编辑器路径表单 | 菜单 | components/workbench/WorkbenchAddMenu.vue:60 | `startEditor`→本地 `stage='editor'` | — | F | 前端状态不入工程 | 低 | 幂等；返回可撤销 |
| 005 | 新建运行态面板 | 菜单 | components/workbench/WorkbenchAddMenu.vue:64 | `pickRuntime`→emit→`openRuntime`→workbench store | — | F | 前端状态不入工程 | 低 | 幂等（同 scope 复用 tab）；关 tab 撤销 |
| 006 | 提交浏览器地址并打开 | 表单 | components/workbench/WorkbenchAddMenu.vue:69,90 | `submit`→emit `{url}`→`openBrowserUrl`→`browser.open{url}` | 模型 `browser(action=open,url)` | A | 复用 | 中 | 非幂等（导航）；可再导航/close |
| 007 | 提交文件路径并打开编辑器 | 表单 | components/workbench/WorkbenchAddMenu.vue:69,90 | `submit`→emit `{path}`→`openEditor`→workbench store | — | F | 前端状态不入工程 | 低 | 同路径幂等复用 tab；关 tab 撤销 |
| 008 | 新增菜单返回根级 | 按钮 | components/workbench/WorkbenchAddMenu.vue:87 | 本地 `stage='root'` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 009 | Esc 关闭新增菜单 | 快捷键 | components/workbench/WorkbenchAddMenu.vue:227 | `onKeydown`→`close(true)` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 010 | 外点关闭新增菜单 | 指针 | components/workbench/WorkbenchAddMenu.vue:219 | `onPointerDown`→`close()` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 011 | 空工作台快捷打开终端 | 按钮 | components/workbench/AppWorkbench.vue:49 | `openTerminal`→`createTerminalWorkbenchItem`→`sandbox.terminal.spawn` | 模型 `terminal(action=spawn)` | A | 复用 | 高 | 非幂等；kill 可撤销 |
| 012 | 切换关联产物预览 tab | select | components/workbench/AppWorkbench.vue:60 | `selectNavigationArtifact`→store `openItem` | — | F | 前端状态不入工程 | 低 | 幂等；再选可撤销 |
| 013 | 刷新产物预览 | 工具按钮 | components/workbench/AppWorkbench.vue:127 → provider `refresh` | `performPanelAction`→`ArtifactPreviewRuntime.refresh`→重取 artifact blob | 模型 `artifacts(action=get,id)` / `read_file(path)`；通用预览刷新需要 blob；`artifacts.get` 只有元数据，`read_file` 只读文本 | M | 新增命令 | 低 | 幂等（重读） |
| 014 | 切换完整/离线预览模式 | select | components/workbench/AppWorkbench.vue:94 → provider `preview-mode` | `performPanelSelection`→`set-preview-mode-{full,offline}`→替换 preview lease | 前端 lease；模型无 | M | 新增命令 | 中 | 可切回；非原子替换 |
| 015 | 当前预览模式设为默认 | select 动作项 | components/workbench/AppWorkbench.vue:109 → provider `set-default-preview-mode` | `performPanelSelection`→`savePreviewPreferences` | 本地/Tauri 偏好；模型无独立工程命令需求 | F | 前端状态不入工程 | 低 | 可重设覆盖 |
| 016 | 允许/禁止远程资源 | 工具按钮 | components/workbench/AppWorkbench.vue:127 → provider `toggle-remote-resources` | `performPanelAction`→确认→重建 native surface | Tauri native surface；模型无 | M | 新增命令（高确认） | 高 | 可切回；旧 surface 不可回滚 |
| 017 | 系统方式打开产物 | 工具按钮 | components/workbench/AppWorkbench.vue:127 → provider `open-external` | `performPanelAction`→`openArtifactExternally`→`artifacts.open_in_system{id 或 path}` | 模型 `artifacts(action=open,id 或 path)` | A | 复用 | 中 | 外部程序可关闭；非幂等 |
| 018 | 下载产物到本机 | 工具按钮 | components/workbench/AppWorkbench.vue:127 → provider `download` | `performPanelAction`→`fetchArtifactBlob`→`downloadBlob` | 前端 REST/blob；模型无浏览器下载命令 | M | 新增命令 | 低 | 重复下载产生副本；可删除文件 |
| 019 | 激活工作台 tab | tab | components/workbench/WorkbenchHost.vue:56 | store `activateItem(id)`→runtime suspend/resume | — | F | 前端状态不入工程 | 低 | 幂等；再选可撤销 |
| 020 | 键盘遍历工作台 tab | 快捷键 | components/workbench/WorkbenchHost.vue:57,305 | `onTabKeydown`→store `activateItem`（Left/Right/Home/End） | — | F | 前端状态不入工程 | 低 | 幂等；反向键可撤销 |
| 021 | 关闭当前 tab（含 provider 清理） | 按钮 | components/workbench/WorkbenchHost.vue:66 | `closeWorkbenchItem`→store `closeItem`→runtime dispose（terminal kill/browser.close/lease revoke） | UI 动作为主；各资源清理可分别复用模型 `terminal kill`/`browser close` | F | 前端状态不入工程；资源另复用 | 中 | 不可恢复 tab；外部资源按 provider 可重建 |
| 022 | 收起工作台 | 按钮 | components/workbench/WorkbenchHost.vue:87 | `collapseWorkbench`→store `setExpanded(false)` | — | F | 前端状态不入工程 | 低 | 幂等；新增菜单可重开 |
| 023 | 移动态 Esc 收起工作台 | 快捷键 | components/workbench/WorkbenchHost.vue:265 | `useDialogA11y`→`collapseWorkbench` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 024 | 拖拽调整工作台宽度 | 拖拽 | components/workbench/WorkbenchResizer.vue:17 | pointer→`preview/commit`→Host `commitWidth`→store `setWidth`→localStorage | — | F | 前端状态不入工程 | 低 | 持久覆盖；reset 可撤销 |
| 025 | 双击重置工作台宽度 | 双击 | components/workbench/WorkbenchResizer.vue:22 | `resetToDefault`→Host `resetWidth`→store `resetWidth` | — | F | 前端状态不入工程 | 低 | 幂等；可再拖回 |
| 026 | 键盘调整工作台宽度 | 快捷键 | components/workbench/WorkbenchResizer.vue:23,267 | `onKeydown`（ arrows/Home/End，Shift 大步长）→`commitDiscreteWidth`→store `setWidth` | — | F | 前端状态不入工程 | 低 | 反向键/reset 可撤销 |
| 027 | 取消工作台拖拽并回滚 | 快捷键/取消事件 | components/workbench/WorkbenchResizer.vue:229,237,267 | Esc/pointercancel/blur→`rollback`→恢复 startWidth | — | F | 前端状态不入工程 | 低 | 幂等；已回滚 |
| 028 | 编辑/查看模式切换 | 按钮 | components/workbench/EditorPanel.vue:23 | `toggleEdit`→本地 `mode` | — | F | 前端状态不入工程 | 低 | 幂等；再点切换 |
| 029 | 差异/正文模式切换 | 按钮 | components/workbench/EditorPanel.vue:34,71 | `toggleDiff`→本地 `mode` | — | F | 前端状态不入工程 | 低 | 幂等；再点切换 |
| 030 | 重新读取当前文件 | 按钮 | components/workbench/EditorPanel.vue:41,79 | `reload`→`readFile`→`workspace.file.read{path,projectPath?}` | 模型 `read_file(path)` | A | 复用 | 低 | 幂等；未保存草稿会被确认后丢弃 |
| 031 | 保存当前文件 | 按钮 | components/workbench/EditorPanel.vue:50 | `save`→冲突回读→`workspace.file.write{path,projectPath?,content}` | 模型 `write_file(path,content)` | A | 复用 | 中 | 同内容幂等；可再写旧内容（版本备份依后端） |
| 032 | 冲突后强制覆盖保存 | 按钮 | components/workbench/EditorPanel.vue:80 | `save({force:true})`→`workspace.file.write{...,content}` | 模型 `write_file(path,content)`；不应静默绕过人工冲突确认 | A | 复用但需人工确认 | 高 | 同内容幂等；旧磁盘内容可能被覆盖 |
| 033 | 修改编辑器草稿 | 编辑输入 | components/workbench/EditorPanel.vue:108 → CodeMirror `update:model-value` | `onEditorInput`→本地 `draft`（未落盘） | — | F | 前端状态不入工程 | 低 | 可撤销/重载放弃 |
| 034 | Ctrl/Cmd+S 保存 | 快捷键 | components/workbench/CodeMirrorEditor.vue:144 → EditorPanel.vue:109 | CodeMirror `save`→`save()`→`workspace.file.write` | 模型 `write_file(path,content)` | A | 复用 | 中 | 同内容幂等；可再写旧内容 |
| 035 | 光标/选区导航 | 编辑器快捷键族 | components/workbench/CodeMirrorEditor.vue:154 | `defaultKeymap`（char/group/syntax/page/doc 移动与 Shift 选区）→本地 draft | — | F | 前端状态不入工程 | 低 | 可反向移动/撤销选区 |
| 036 | 行上移/下移与复制 | 编辑器快捷键族 | components/workbench/CodeMirrorEditor.vue:154 | Alt/Shift-Alt arrows→`moveLineUp/Down`、`copyLineUp/Down`→本地 draft | — | F | 前端状态不入工程 | 低 | undo 可撤销 |
| 037 | 向上/向下添加光标 | 编辑器快捷键族 | components/workbench/CodeMirrorEditor.vue:154 | Mod-Alt arrows→`addCursorAbove/Below`→本地 selection | — | F | 前端状态不入工程 | 低 | simplifySelection 可撤销 |
| 038 | 简化/选择全部/行/父语法节点 | 编辑器快捷键族 | components/workbench/CodeMirrorEditor.vue:154 | Escape/Mod-a/Alt-l/Mod-i→本地 selection | — | F | 前端状态不入工程 | 低 | 可重选 |
| 039 | 插入换行/空白行 | 编辑器快捷键族 | components/workbench/CodeMirrorEditor.vue:154 | Enter/Mod-Enter→`insertNewlineAndIndent`、`insertBlankLine`→本地 draft | — | F | 前端状态不入工程 | 低 | undo 可撤销 |
| 040 | 缩进/反缩进 | 编辑器快捷键族 | components/workbench/CodeMirrorEditor.vue:154,157 | Mod-[、Mod-]、Mod-Alt-\\、Tab/Shift-Tab→本地 draft | — | F | 前端状态不入工程 | 低 | undo 可撤销 |
| 041 | 删除字符/词组/整行 | 编辑器快捷键族 | components/workbench/CodeMirrorEditor.vue:154 | Backspace/Delete/Mod-Backspace/Shift-Mod-k→本地 draft | — | F | 前端状态不入工程 | 低 | undo 可撤销 |
| 042 | 切换行/块注释 | 编辑器快捷键族 | components/workbench/CodeMirrorEditor.vue:154 | Mod-/、Alt-A→`toggleComment`、`toggleBlockComment`→本地 draft | — | F | 前端状态不入工程 | 低 | 再按/undo 可撤销 |
| 043 | 跳转匹配括号 | 编辑器快捷键 | components/workbench/CodeMirrorEditor.vue:154 | Shift-Mod-\\→`cursorMatchingBracket`→本地 selection | — | F | 前端状态不入工程 | 低 | 可再跳回 |
| 044 | 切换 Tab 焦点模式 | 编辑器快捷键 | components/workbench/CodeMirrorEditor.vue:154 | Ctrl-m→`toggleTabFocusMode`→本地编辑行为 | — | F | 前端状态不入工程 | 低 | 再按切换 |
| 045 | 撤销/重做文档历史 | 编辑器快捷键族 | components/workbench/CodeMirrorEditor.vue:155 | Mod-z/Mod-y→`historyKeymap`→本地 draft | — | F | 前端状态不入工程 | 低 | 互为撤销 |
| 046 | 撤销/重做选区历史 | 编辑器快捷键族 | components/workbench/CodeMirrorEditor.vue:155 | Mod-u/Alt-u→`undoSelection/redoSelection`→本地 selection | — | F | 前端状态不入工程 | 低 | 互为撤销 |
| 047 | 打开/关闭搜索面板 | 编辑器快捷键族 | components/workbench/CodeMirrorEditor.vue:156 | Mod-f/Escape→`openSearchPanel/closeSearchPanel`→本地搜索 UI | — | F | 前端状态不入工程 | 低 | 幂等 |
| 048 | 查找下一个/上一个 | 编辑器快捷键族 | components/workbench/CodeMirrorEditor.vue:156 | F3/Mod-g→`findNext/findPrevious`→本地搜索位置 | — | F | 前端状态不入工程 | 低 | 反向可撤销 |
| 049 | 选择全部匹配/下一处匹配 | 编辑器快捷键族 | components/workbench/CodeMirrorEditor.vue:156 | Mod-Shift-l/Mod-d→`selectSelectionMatches/selectNextOccurrence`→本地 selection | — | F | 前端状态不入工程 | 低 | 可重选 |
| 050 | 跳转指定行 | 编辑器快捷键 | components/workbench/CodeMirrorEditor.vue:156 | Mod-Alt-g→`gotoLine`→本地搜索/光标 | — | F | 前端状态不入工程 | 低 | 可再跳回 |
| 051 | 自动闭合/删除括号对 | 编辑输入/Backspace | components/workbench/CodeMirrorEditor.vue:153,172 | `closeBrackets` + `closeBracketsKeymap`→本地 draft | — | F | 前端状态不入工程 | 低 | undo 可撤销 |
| 052 | 补全开始/导航/接受/关闭 | 编辑器快捷键族 | components/workbench/CodeMirrorEditor.vue:38,153 | autocomplete 默认键（Ctrl-Space、arrows、Enter、Escape）→本地补全状态 | — | F | 前端状态不入工程 | 低 | 可关闭/undo |
| 053 | 选择 shell 并重启终端 | select | components/workbench/TerminalPanel.vue:31 | `onShellChange`→`terminal-set-shell`→`persistShell`→kill+spawn `{shell}` | 模型 `terminal(action=spawn,shell)`（先 kill）；agent 规范参数必须显式使用 `terminal_id` | A | 复用 | 高 | 旧 PTY 不可恢复；新 shell 可再切回 |
| 054 | 中断前台进程 | 按钮 | components/workbench/TerminalPanel.vue:57 | `terminal-interrupt`→`sandbox.terminal.key{terminalId,sequence:'ctrl-c'}` | 模型 `terminal(action=key,sequence='ctrl-c')`；agent 规范参数必须显式使用 `terminal_id` | A | 复用 | 高 | 进程相关；不可保证撤销 |
| 055 | Ctrl+C 中断前台进程 | 快捷键 | components/workbench/TerminalPanel.vue:136 | `interrupt`→同上 key RPC | 模型 `terminal(action=key,sequence='ctrl-c')`；agent 规范参数必须显式使用 `terminal_id` | A | 复用 | 高 | 进程相关；不可保证撤销 |
| 056 | 清空终端显示 | 按钮 | components/workbench/TerminalPanel.vue:66 | `clearScreen`→runtime 本地 `buffer=''`（未清服务端历史） | — | F | 前端状态不入工程 | 低 | 后续输出仍追加；刷新可重读游标外内容有限 |
| 057 | Ctrl+L 清空终端显示 | 快捷键 | components/workbench/TerminalPanel.vue:137 | 同上 | — | F | 前端状态不入工程 | 低 | 同 056 |
| 058 | 重启终端 | 按钮 | components/workbench/TerminalPanel.vue:75,100 | `terminal-restart`→`sandbox.terminal.kill{terminalId}`→`spawn` | 模型 `terminal(action=kill)` + `spawn`；agent 规范参数必须显式使用 `terminal_id` | A | 复用 | 高 | 旧进程不可恢复；可重复重启 |
| 059 | 终止终端 | 按钮 | components/workbench/TerminalPanel.vue:85 | `terminal-kill`→`sandbox.terminal.kill{terminalId}` | 模型 `terminal(action=kill,terminal_id)`；agent 规范参数必须显式使用 `terminal_id` | A | 复用 | 高 | 进程不可恢复；可新建 |
| 060 | 点击输出区聚焦输入 | 指针 | components/workbench/TerminalPanel.vue:110 | `focusInput`→DOM focus | — | F | 前端状态不入工程 | 低 | 幂等 |
| 061 | 提交终端命令 | 表单/按钮 | components/workbench/TerminalPanel.vue:120 | `submit`→`terminal-input{terminalId,data}` | 模型 `terminal(action=input,terminal_id,data)`；agent 规范参数必须显式使用 `terminal_id` | A | 复用 | 高 | 命令不可通用撤销；重复执行有重复副作用 |
| 062 | 上下键浏览命令历史 | 快捷键 | components/workbench/TerminalPanel.vue:134 | `historyStep(±1)`→本地 `historyIndex/command` | — | F | 前端状态不入工程 | 低 | 反向键/重新输入可撤销 |
| 063 | 面板尺寸同步到 PTY | ResizeObserver/拖拽 | components/workbench/TerminalPanel.vue:306 | `scheduleResize`→`terminal-resize{terminalId,cols,rows}` | 模型 `terminal(action=resize,cols,rows)`；agent 规范参数必须显式使用 `terminal_id` | A | 复用 | 低 | 尺寸可再改；幂等同值跳过 |
| 064 | 打开/导航 CDP 页面 | 按钮 | components/workbench/BrowserCdpPanel.vue:22 | `openPage`→`browser.open{url}` 或 `browser.navigate{sessionId,url}` | 模型 `browser(action=open,url)`（可复用 browser_id）；导航既有会话时使用 `browser_id=sessionId` | A | 复用 | 中 | 非幂等（导航）；可回退/close |
| 065 | Enter 打开/导航 CDP 页面 | 快捷键 | components/workbench/BrowserCdpPanel.vue:20 | 同上 | 模型 `browser(action=open,url)`；导航既有会话时使用 `browser_id=sessionId` | A | 复用 | 中 | 同 064 |
| 066 | 刷新 CDP 截图 | 按钮 | components/workbench/BrowserCdpPanel.vue:26 | `refreshShot`→`browser.screenshot{sessionId}` | 模型 `browser(action=screenshot,browser_id,out)`；agent 截图为 `browser{action:"screenshot",browser_id:sessionId,out}` | A | 复用 | 低 | 幂等重拍；产生输出文件（模型侧） |
| 067 | 重新探测浏览器能力 | 按钮 | components/workbench/BrowserCdpPanel.vue:56 | `loadStatus`→`browser.status{}` | 前端 `browser.status`；模型无同名工具 | M | 新增只读命令 | 低 | 幂等 |
| 068 | 用户接管/交还浏览器控制权 | 按钮 | components/workbench/BrowserCdpPanel.vue:37 | `toggleOwnership`→`browser.control.set{owner,reason?,session}`；交还另 `sessions.steer.v2{key,message,client_request_id}` | 前端 control/steer；模型无 | M | 新增命令（接管需互斥确认） | 高 | owner 可切回；插话不可撤回 |
| 069 | 截图坐标点击页面 | 画布点击 | components/workbench/BrowserCdpPanel.vue:70 | `onShotClick`→`browser.click{sessionId,x,y}`→refreshShot | 模型 `browser(action=vision_click,hint)` 或 DOM click；原动作是精确视口 `{x,y}` 点击；CSS selector、语义 hint 与物理屏幕坐标均不等价 | M | 新增命令 | 中 | 页面动作不可通用撤销 |
| 070 | 交还时发送接管摘要 | 按钮（同 068 的第二阶段） | components/workbench/BrowserCdpPanel.vue:256,270 | `steerAgent`→`sessions.steer.v2{key,message,client_request_id}` | 前端 steer；模型无 | M | 新增命令 | 高 | 插话不可撤回；request id 去重 |
| 071 | 原生浏览器预览后退 | 按钮 | components/workbench/BrowserPreviewPanel.vue:9 | `emitAction('back')`→`browser-action`；全仓无消费 runtime | 事件无消费者；模型无本面板命令 | M | 新增命令/接线或移除死面板 | 中 | 未接线；无实际撤销语义 |
| 072 | 原生浏览器预览前进 | 按钮 | components/workbench/BrowserPreviewPanel.vue:18 | `emitAction('forward')`→无消费者 | 同上 | M | 新增命令/接线 | 中 | 未接线 |
| 073 | 原生预览刷新/错误重试 | 按钮 | components/workbench/BrowserPreviewPanel.vue:26,67 | `emitAction('reload')`→无消费者 | 事件无消费者；模型无本面板命令 | M | 新增命令/接线 | 低 | 未接线 |
| 074 | 原生预览地址导航 | 表单 | components/workbench/BrowserPreviewPanel.vue:3 | `navigate`→`browser-action{action:'navigate',url}`→无消费者 | 同上 | M | 新增命令/接线 | 中 | 未接线 |
| 075 | 复制预览 URL | 按钮 | components/workbench/BrowserPreviewPanel.vue:46 | `copyUrl`→`copyTextWithFallback` | — | F | 前端状态不入工程 | 低 | 幂等；覆盖剪贴板可再复制 |
| 076 | 原生预览外部打开 | 按钮 | components/workbench/BrowserPreviewPanel.vue:54 | `emitAction('open-external')`→无消费者 | 事件无消费者；模型无本面板命令 | M | 新增命令/接线 | 中 | 未接线 |
| 077 | 打开产物集单项预览 | 按钮 | components/workbench/ArtifactCollectionPanel.vue:16 | `openArtifact`→`ArtifactCollectionRuntime`→`openArtifact`→store/lightbox | — | F | 前端状态不入工程 | 低 | 幂等；关预览撤销 |
| 078 | 重新加载产物预览 | 按钮 | components/workbench/ArtifactPreviewPanel.vue:23,101 | `reloadPreview`→`useArtifactPreviewResource.reload`→重取 blob | 模型 `artifacts(action=get,id)` / `read_file`；通用预览刷新需要 blob；`artifacts.get` 只有元数据，`read_file` 只读文本 | M | 新增命令 | 低 | 幂等重读 |
| 079 | 外部打开当前产物 | 按钮 | components/workbench/ArtifactPreviewPanel.vue:32 | `artifact-external-open`→`openArtifactExternally`→`artifacts.open_in_system` | 模型 `artifacts(action=open,id 或 path)` | A | 复用 | 中 | 外部程序可关闭 |
| 080 | 下载当前产物 | 按钮 | components/workbench/ArtifactPreviewPanel.vue:41,109 | `artifact-download`→`fetchArtifactBlob`→`downloadBlob` | 前端 REST/blob；模型无 | M | 新增命令 | 低 | 可删除下载副本 |
| 081 | PDF 预览退出/收起 | 按钮/Escape message | components/workbench/ArtifactPreviewPanel.vue:143,344 | `requestWorkbenchCollapse`→`request-collapse`→store `setExpanded(false)` | — | F | 前端状态不入工程 | 低 | 可重开 |
| 082 | 租约阻塞后重试预览 | 按钮 | components/workbench/ArtifactPreviewPanel.vue:23,101 → `preview-retry` | `reloadPreview`→runtime `retryLeasePreview`→撤销并重建 lease | 前端 lease revoke/create；模型无 | M | 新增命令 | 中 | 可重试；旧 lease 不可复用 |
| 083 | 目标进度刷新 | 按钮 | components/workbench/GoalPanel.vue:8 | `loadGoal`→`goal.get{goalId}` | 前端 goal.get；模型无 goal 工具 | M | 新增只读命令 | 低 | 幂等 |
| 084 | 创建目标 | 按钮 | components/workbench/GoalPanel.vue:26 | `createGoal`→`goal.create{objective}` | 前端 goal.create；模型无 | M | 新增命令 | 中 | 新建非幂等；complete 可终态化但不可删除 |
| 085 | Enter 创建目标 | 快捷键 | components/workbench/GoalPanel.vue:24 | 同上 | 同上 | M | 新增命令 | 中 | 同 084 |
| 086 | 编辑目标 objective | 按钮 | components/workbench/GoalPanel.vue:27 | `editGoal`→`goal.edit{goalId,objective,expectedRevision}` | 前端 goal.edit；模型无 | M | 新增命令 | 中 | revision 防重放；可再编辑 |
| 087 | Enter 编辑目标 | 快捷键 | components/workbench/GoalPanel.vue:24 | 同上 | 同上 | M | 新增命令 | 中 | 同 086 |
| 088 | 标记目标 blocked | 按钮 | components/workbench/GoalPanel.vue:39 | `blockGoal`→`goal.blocked{goalId,reason,expectedRevision}` | 前端 goal.blocked；模型无 | M | 新增命令 | 中 | resume 可撤销 |
| 089 | Enter 标记 blocked | 快捷键 | components/workbench/GoalPanel.vue:37 | 同上 | 同上 | M | 新增命令 | 中 | 同 088 |
| 090 | 开始目标轮次 | 按钮 | components/workbench/GoalPanel.vue:40 | `beginRound`→`goal.begin_round{goalId,expectedRevision}` | 前端 goal.begin_round；模型无 | M | 新增命令 | 高 | 执行不可通用撤销；可 complete 停止后续 |
| 091 | 暂停目标 | 按钮 | components/workbench/GoalPanel.vue:63 | `perform('goal.pause')`→`goal.pause{goalId,expectedRevision}` | 前端 goal.pause；模型无 | M | 新增命令 | 中 | resume 可撤销 |
| 092 | 恢复目标 | 按钮 | components/workbench/GoalPanel.vue:64 | `perform('goal.resume')`→`goal.resume{goalId,expectedRevision}` | 前端 goal.resume；模型无 | M | 新增命令 | 中 | pause 可撤销 |
| 093 | 完成目标 | 按钮 | components/workbench/GoalPanel.vue:65 | `perform('goal.complete')`→`goal.complete{goalId,expectedRevision}` | 前端 goal.complete；模型无 | M | 新增命令 | 中 | 终态不可直接撤销（需新建目标） |
| 094 | 运行态聚合刷新 | 按钮 | components/workbench/RuntimePanel.vue:25 | `load`→并行 `mode.get/mode.spec/sandbox.status/workspace.status/context.status/tools.catalog/sandbox.terminal.list/task.receipt` | 前端聚合 RPC；模型无同构聚合命令 | M | 新增只读命令 | 低 | 幂等 |
| 095 | 任务流重新订阅 | 按钮 | components/task/TaskHeader.vue:53 | `refresh`→`useTaskWorkspaceStore.refresh`→解订再订阅事件 | — | F | 前端状态不入工程 | 低 | 幂等；状态保留 |
| 096 | 打开步骤产物 | 按钮 | components/task/StepList.vue:140 | emit `open-artifact{path}`→宿主 `artifacts.open_in_system` | 模型 `artifacts(action=open,path)` | A | 复用 | 中 | 外部程序可关闭 |
| 097 | 步骤人工审查通过 | 按钮 | components/task/StepList.vue:146 | emit `review(stepId,'approved')`→`createStepReview.setReview`→localStorage | — | F | 前端状态不入工程；不阻断后端流水线 | 低 | 可改为 flagged/再写覆盖 |
| 098 | 步骤人工审查打回 | 按钮 | components/task/StepList.vue:151 | emit `review(stepId,'flagged')`→同上 | — | F | 前端状态不入工程 | 低 | 可改为 approved |
| 099 | 切换应用侧栏 | 按钮 | App.vue:37,248 | `toggleDock`→`appStore.toggleSidebar`→本地布局 | — | F | 前端状态不入工程 | 低 | 再点/快捷键可撤销 |
| 100 | 新建普通任务草稿 | 按钮 | App.vue:65 | `startNewChatInstant`→`maybeGuideProjectThenDraft`→`freshTaskDraft`→`/chat/new` | — | F | 前端状态不入工程 | 低 | 幂等；换草稿可撤销 |
| 101 | 主导航跳转 | router-link（v-for） | App.vue:76 | `handleNavClick`→router push→本地路由 | — | F | 前端状态不入工程 | 低 | 可返回 |
| 102 | 图标轨/完整侧栏切换 | 按钮 | App.vue:139 | `toggleIconRail`→`appStore.toggleSidebarIconRail`/本窗 override | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 103 | 打开设置 | 按钮 | App.vue:150 | `openSettings`→router `/settings` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 104 | 禅模式切换 | 按钮 | App.vue:264 | `appStore.toggleZenMode`→侧栏/工作台展开态保存与恢复 | — | F | 前端状态不入工程 | 低 | 再点恢复 |
| 105 | 桌面顶栏拖拽移动窗口 | 拖拽区 | App.vue:288 | `data-tauri-drag-region`→Tauri 原生窗口移动 | Tauri native；agent 可用 `computer_use{action:"window_move",title,x,y}` | A | 复用 | 中 | 位置可再拖回；无应用撤销 |
| 106 | 顶部通知/状态下拉开关 | 按钮 | App.vue:330 | `toggleTopSheet`→`shellStore.openTopSheet/closeTopSheet` | — | F | 前端状态不入工程 | 低 | 再点/Esc 可撤销 |
| 107 | 侧车离线审批去连接设置 | 按钮 | App.vue:343 | `openConnectionSettings`→`/settings/connection` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 108 | 顶栏溢出菜单开关 | 按钮 | App.vue:370 | 本地 `topbarOverflowOpen` | — | F | 前端状态不入工程 | 低 | 再点/外点/Esc 可撤销 |
| 109 | 溢出菜单打开文件工作台 | 菜单 | App.vue:386 | `openChatWorkbenchFromTopbar`→`requestChatWorkbenchOpen('files')`→window event | — | F | 前端状态不入工程 | 低 | 关 tab 撤销 |
| 110 | 顶栏状态汇总打开对应面 | 按钮（组件定义） | components/shell/TopbarStatusBand.vue:82 | emit `open-status`→App 根据审批跳会话或 sessions | — | F | 前端状态不入工程 | 低 | 可返回 |
| 111 | 新建任务快捷键 | 全局快捷键 | App.vue:2219 → stores/shortcuts.ts:96 | `bindingMatches(new-chat)`→`startNewChatInstant`；默认禁用，可改键 | — | F | 前端状态不入工程 | 低 | 幂等；再按新建草稿 |
| 112 | Quick Open 快捷键 | 全局快捷键 | App.vue:2225 → stores/shortcuts.ts:90 | `bindingMatches(quick-open)`→`fileQuickOpenOpen=!open` | — | F | 前端状态不入工程 | 低 | 再按/Esc 关闭 |
| 113 | 命令面板快捷键 | 全局快捷键 | App.vue:2233 → stores/shortcuts.ts:83 | `bindingMatches(command-palette)`→`commandPaletteOpen=!open` | — | F | 前端状态不入工程 | 低 | 再按/Esc 关闭 |
| 114 | Esc 关闭顶栏溢出菜单 | 快捷键 | App.vue:2249 | 本地 `topbarOverflowOpen=false` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 115 | Esc 关闭主题菜单并回焦 | 快捷键 | App.vue:2254 | 本地 `themeMenuOpen=false`→`themeMenuRef.focusButton()` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 116 | Esc 关闭移动侧栏抽屉 | 快捷键 | App.vue:2265 | `closeSidebarDrawer`→`appStore.setSidebarOpen(false)` | — | F | 前端状态不入工程 | 低 | 可重开 |
| 117 | Ctrl/Cmd+B 左栏开关 | 全局快捷键 | App.vue:2437 → composables/shell/shellShortcuts.ts:51 | `toggleLeft`→`toggleDock('shortcut')`→`appStore.toggleSidebar` | — | F | 前端状态不入工程 | 低 | 再按恢复 |
| 118 | Ctrl/Cmd+J 底栏三态循环 | 全局快捷键 | App.vue:2438 → shellShortcuts.ts:52 | `shellStore.cycleDock`（hidden→compact→expanded→hidden） | — | F | 前端状态不入工程 | 低 | 循环可撤销 |
| 119 | Ctrl/Cmd+Shift+E 检查器开关 | 全局快捷键 | App.vue:2439 → shellShortcuts.ts:53 | `onShellToggleInspector`→workbench 收起或 `shellStore.toggleRight/openInspector` | — | F | 前端状态不入工程 | 低 | 再按恢复 |
| 120 | Ctrl/Cmd+Shift+J 底部大面板 | 全局快捷键 | App.vue:2440 → shellShortcuts.ts:54 | `onShellToggleBottomPanel`→路由/打开或关闭 bottomSheet | — | F | 前端状态不入工程 | 低 | 再按/Esc 关闭 |
| 121 | Ctrl/Cmd+Shift+N 顶部下拉 | 全局快捷键 | App.vue:2441 → shellShortcuts.ts:55 | `toggleTopSheet`→`shellStore` | — | F | 前端状态不入工程 | 低 | 再按关闭 |
| 122 | 外点关闭顶栏溢出菜单 | 指针 | App.vue:2451 | document click→本地 `topbarOverflowOpen=false` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 123 | 通用 switch 改动 | checkbox | components/ControlSwitch.vue:70,86 | `onChange`→emit `{checked}`→父级草稿 | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 124 | 通用 switch Enter 切换 | 快捷键 | components/ControlSwitch.vue:71,87 | `onEnter`→emit `!checked` | — | F | 前端状态不入工程 | 低 | 再按切换 |
| 125 | 通用模态遮罩关闭 | 遮罩点击 | components/ModalShell.vue:16 | emit `overlay`→父级 close | — | F | 前端状态不入工程 | 低 | 幂等 |
| 126 | 通用确认框确认 | 按钮 | components/ConfirmModal.vue:21 | `onConfirm`→`resolveConfirm(true)`→调用方后续动作 | — | F | 前端状态不入工程 | 低 | 只关闭确认态；后续由各动作决定 |
| 127 | 通用确认框取消 | 按钮/遮罩 | components/ConfirmModal.vue:2,17 | `onCancel`→`resolveConfirm(false)` | — | F | 前端状态不入工程 | 低 | 无副作用 |
| 128 | 通用确认框 Esc 取消 | 快捷键 | components/ConfirmModal.vue:56 → useDialogA11y.ts:143 | `onCancel`→`resolveConfirm(false)` | — | F | 前端状态不入工程 | 低 | 无副作用 |
| 129 | 通用表格点击排序 | 表头点击 | components/DataTable.vue:21 | `toggleSort(col.key)`→本地 `sortKey/sortDir` | — | F | 前端状态不入工程 | 低 | 再点反向/换列 |
| 130 | 通用表格键盘排序 | 快捷键 | components/DataTable.vue:22 | Enter/Space→`toggleSort` | — | F | 前端状态不入工程 | 低 | 同 129 |
| 131 | Route Hub 标签导航 | router-link（v-for） | components/RouteHubShell.vue:15 | RouterLink `tab.path`→本地路由/activePath | — | F | 前端状态不入工程 | 低 | 可返回 |
| 132 | 移动底栏 Chat | router-link | components/MobileTabBar.vue:8 | router `/chat` + emit nav→关闭抽屉 | — | F | 前端状态不入工程 | 低 | 可返回 |
| 133 | 移动底栏 Sessions | router-link | components/MobileTabBar.vue:17 | router `/sessions` + emit nav | — | F | 前端状态不入工程 | 低 | 可返回 |
| 134 | 移动底栏 Overview | router-link | components/MobileTabBar.vue:27 | router `/overview` + emit nav | — | F | 前端状态不入工程 | 低 | 可返回 |
| 135 | 移动底栏 More 抽屉 | 按钮 | components/MobileTabBar.vue:40 | emit `more`→App `openSidebarDrawer` | — | F | 前端状态不入工程 | 低 | 再点关闭 |
| 136 | 打开应用右键菜单 | 右键 | components/AppContextMenu.vue:82 | `onContextMenu`→本地 `open/pos/canCopy` | — | F | 前端状态不入工程 | 低 | 外点/Esc 可撤销 |
| 137 | 右键复制选区 | 菜单 | components/AppContextMenu.vue:21 | `copySelection`→`navigator.clipboard.writeText` | — | F | 前端状态不入工程 | 低 | 幂等；覆盖剪贴板可再复制 |
| 138 | 右键全选 | 菜单 | components/AppContextMenu.vue:30 | `selectAll`→DOM Selection body | — | F | 前端状态不入工程 | 低 | 可重选 |
| 139 | 右键重新加载 UI | 菜单 | components/AppContextMenu.vue:40 | `reloadUi`→`window.location.reload()` | — | F | 前端状态不入工程 | 低 | 未保存前端草稿按各 store 持久度决定 |
| 140 | 右键打开设置 | 菜单 | components/AppContextMenu.vue:49 | `openSettings`→router `/settings` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 141 | 关闭应用右键菜单 | 外点/Esc/blur | components/AppContextMenu.vue:95,102,143 | `close`→本地 `open=false` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 142 | 主题菜单开关 | 按钮 | components/ThemeMenu.vue:10 | 本地 `open` model | — | F | 前端状态不入工程 | 低 | 再点/外点关闭 |
| 143 | 选择基本主题 | 菜单（v-for） | components/ThemeMenu.vue:22 | `pickTheme`→emit→App `appStore.setTheme`→localStorage | — | F | 前端状态不入工程 | 低 | 可再选原主题 |
| 144 | 更多主题设置 | 菜单 | components/ThemeMenu.vue:33 | emit→App `onOpenMoreThemes`→`/settings/appearance` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 145 | 外点关闭主题菜单 | 指针 | components/ThemeMenu.vue:108 | `useDocumentEvent(click)`→本地 `open=false` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 146 | 语言菜单开关 | 按钮 | components/LanguageSwitcher.vue:72 | 本地 `menuOpen` | — | F | 前端状态不入工程 | 低 | 再点/外点关闭 |
| 147 | 选择界面语言 | 菜单（v-for） | components/LanguageSwitcher.vue:86 | `pick(code)`→`appStore.setLocale`→localStorage/i18n | — | F | 前端状态不入工程 | 低 | 可再选原语言 |
| 148 | Esc 关闭语言菜单 | 快捷键 | components/LanguageSwitcher.vue:53 | `useDocumentEvent(keydown)`→关闭并回焦 | — | F | 前端状态不入工程 | 低 | 幂等 |
| 149 | 命令面板关闭 | 按钮/遮罩 | components/CommandPalette.vue:7,41 | `close`→emit `update:open=false` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 150 | 命令面板 Esc 关闭 | 快捷键 | components/CommandPalette.vue:160 → useDialogA11y.ts:143 | `close` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 151 | 命令结果上下移动 | 快捷键 | components/CommandPalette.vue:33,1056 | `move(±1)`→`activeIndex` | — | F | 前端状态不入工程 | 低 | 反向键可撤销 |
| 152 | Enter 执行当前命令项 | 快捷键 | components/CommandPalette.vue:1063 | `runItem(active)`→先 close 再执行命令 | — | F | 前端状态不入工程；实际动作按各项分类 | 低 | 关闭可撤销，命令副作用各异 |
| 153 | 点击执行命令项 | 按钮（v-for） | components/CommandPalette.vue:69 | `runItem(item)`→同上 | — | F | 前端状态不入工程；实际动作按各项分类 | 低 | 同 152 |
| 154 | 会话/消息搜索 | 搜索框防抖 | components/CommandPalette.vue:877 | `runSearch`→`sessions.search{query,limit:12}` | 前端 sessions.search；agent 可用 `sessions_list{limit} + session_search{query,limit:12}`；分别覆盖会话标题与消息全文 | A | 复用 | 低 | 幂等只读 |
| 155 | 命令：新建任务 | 命令项 | components/CommandPalette.vue:349 | emit `new-chat`→App `startNewChatInstant` | — | F | 前端状态不入工程 | 低 | 可换草稿 |
| 156 | 命令：打开设置 | 命令项 | components/CommandPalette.vue:357 | emit `open-settings`→App `openSettings` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 157 | 命令：轮换主题 | 命令项 | components/CommandPalette.vue:365 | emit `toggle-theme`→`appStore.cycleTheme` | — | F | 前端状态不入工程 | 低 | 循环/再选可撤销 |
| 158 | 命令：背景音乐开关 | 命令项 | components/CommandPalette.vue:376 | `setBgmEnabled(!enabled)`→本地音频偏好/engine | — | F | 前端状态不入工程 | 低 | 再执行切换 |
| 159 | 命令：任务进度面板 | 命令项 | components/CommandPalette.vue:389 | `requestTaskWorkbenchOpen()`→window `marguerite:open-task`→store openItem | — | F | 前端状态不入工程 | 低 | 同 scope 幂等；关 tab 撤销 |
| 160 | 命令：工作台终端 | 命令项 | components/CommandPalette.vue:402 | `requestTerminalWorkbenchOpen('')`→`openTerminal`→`sandbox.terminal.spawn` | 模型 `terminal(action=spawn)` | A | 复用 | 高 | 新 PTY；kill 可撤销 |
| 161 | 命令：工作台浏览器 | 命令项 | components/CommandPalette.vue:412 | `requestBrowserWorkbenchOpen('https://example.com')`→`browser.open{url}` | 模型 `browser(action=open,url)` | A | 复用 | 中 | 可 close/再导航 |
| 162 | 命令：能力包面板 | 命令项 | components/CommandPalette.vue:424 | `useCapabilityPacks().openPanel({reason:'palette'})` | — | F | 前端状态不入工程 | 低 | 关闭可撤销 |
| 163 | 命令：切换运行时模式 | 命令项（v-for） | components/CommandPalette.vue:508,519 | `switchActiveMode(kind)`→`mode.switch{kind}` | 前端 mode.switch；模型无注册工具 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 可切回原模式；失败保留旧值 |
| 164 | 命令：选择项目工作区 | 命令项（动态） | components/CommandPalette.vue:583,606 | `selectWorkspace`→`workspaces.open{path,trusted:true}`→fresh draft/route | 前端 workspaces.open；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 信任目录可影响工具根；需移除工作区撤销 |
| 165 | 命令：激活模型 profile | 命令项（动态） | components/CommandPalette.vue:621,704 | `activateModel`→`onboarding.llmProfile.activate{profileId?,providerId,model}` | 前端 onboarding；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 可激活原 profile；配置写盘 |
| 166 | 命令：选择团队 | 命令项（动态） | components/CommandPalette.vue:717,733,766 | `selectTeam`→`persistOrchestration`→localStorage→fresh draft | — | F | 前端状态不入工程 | 低 | 可重选；未启动任务 |
| 167 | 命令：选择 Agent 草稿 | 命令项（动态） | components/CommandPalette.vue:782,789 | `selectAgent(id)`→freshTaskDraft→`/chat/new?agent=id` | — | F | 前端状态不入工程 | 低 | 可换 Agent |
| 168 | 命令：选择会话/消息 | 命令项（动态） | components/CommandPalette.vue:915,927,945 | emit `select-session(key,messageId?)`→App `switchToSession`→router | — | F | 前端状态不入工程 | 低 | 可返回 |
| 169 | 命令：页面导航 | 命令项（动态） | components/CommandPalette.vue:254,268,296,317 | `navTo(path)`→router push | — | F | 前端状态不入工程 | 低 | 可返回 |
| 170 | 命令：新增渠道 compose | 命令项 | components/CommandPalette.vue:337 | `navTo('/channels?compose=1')` | — | F | 前端状态不入工程 | 低 | 退出 compose 可撤销 |
| 171 | Quick Open 关闭 | 按钮/遮罩 | components/FileQuickOpen.vue:7,42 | `close`→emit close | — | F | 前端状态不入工程 | 低 | 幂等 |
| 172 | Quick Open Esc 关闭 | 快捷键 | components/FileQuickOpen.vue:299 | `close` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 173 | Quick Open 上下选择 | 快捷键 | components/FileQuickOpen.vue:289 | `move(±1)`→`activeIndex` | — | F | 前端状态不入工程 | 低 | 反向键可撤销 |
| 174 | Quick Open Enter 打开命中 | 快捷键 | components/FileQuickOpen.vue:296 | `choose(active)`→emit `open(path)`→App `/editor?path&root` | — | F | 前端状态不入工程 | 低 | 可返回；不直接读文件 |
| 175 | Quick Open 点击打开命中 | 按钮（v-for） | components/FileQuickOpen.vue:73 | 同上 | — | F | 前端状态不入工程 | 低 | 同 174 |
| 176 | Quick Open 文件搜索 | 搜索框防抖 | components/FileQuickOpen.vue:213 | `runSearch`→`sandbox.path.search{basePath,query,limit:20}` | 模型 `find_files/glob_file_search`（root+query）；规范可用 `find_files{name:query,max:20}` 或 `glob_file_search{pattern,max:20}`，basePath 必须是注册根；完全等价仍待适配 | A | 复用 | 低 | 幂等只读 |
| 177 | 侧栏拖拽调宽/拖窄收起 | 拖拽 | components/SidebarResizer.vue:20,265 | pointer→`preview/commit 或 collapse`→App width 或 `setSidebarOpen(false)`→localStorage | — | F | 前端状态不入工程 | 低 | reset/重开可撤销 |
| 178 | 双击重置侧栏宽度 | 双击 | components/SidebarResizer.vue:25 | `resetToDefault`→App `resetSidebarWidthPreference` | — | F | 前端状态不入工程 | 低 | 可再拖回 |
| 179 | 键盘调整侧栏宽度 | 快捷键 | components/SidebarResizer.vue:26,356 | arrows/Home/End→`commitDiscreteWidth`→App `setSidebarWidthPreference` | — | F | 前端状态不入工程 | 低 | 反向键/reset 可撤销 |
| 180 | 取消侧栏拖拽 | 快捷键/取消事件 | components/SidebarResizer.vue:286,296,321 | Esc/pointercancel/blur→`rollbackActiveDrag` | — | F | 前端状态不入工程 | 低 | 已回滚 |
| 181 | 侧栏新建项目入口 | 按钮 | components/SidebarConversations.vue:845 | emit `new-project`→App `openProjectCreator`→本地 dialog | — | F | 前端状态不入工程 | 低 | 关 dialog 可撤销；实际创建另计 |
| 182 | 侧栏搜索/命令面板入口 | 按钮 | components/SidebarConversations.vue:859 | emit `search`→App `openCommandPalette` | — | F | 前端状态不入工程 | 低 | 可关闭 |
| 183 | 全选/清空可见会话 | 按钮 | components/SidebarConversations.vue:870 | `toggleVisibleSelection`→本地 `selectedKeys` | — | F | 前端状态不入工程 | 低 | 再点反选 |
| 184 | 批量删除会话 | 按钮 | components/SidebarConversations.vue:881 → App.vue:1950 | 确认→emit keys→`sessions.delete{keys}` | 前端 sessions.delete；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 删除不可通用撤销；重复键去重 |
| 185 | 完成/退出批量选择 | 按钮 | components/SidebarConversations.vue:891 | `exitSelectionMode`→清空本地选择 | — | F | 前端状态不入工程 | 低 | 无副作用 |
| 186 | Esc 退出批量选择 | 快捷键 | components/SidebarConversations.vue:584 | `exitSelectionMode` | — | F | 前端状态不入工程 | 低 | 无副作用 |
| 187 | 进入批量选择 | 按钮 | components/SidebarConversations.vue:901 | `toggleSelectionMode` | — | F | 前端状态不入工程 | 低 | 可退出 |
| 188 | 清除 Agent 过滤 chip | 按钮 | components/SidebarConversations.vue:912 | `clearAgentFilter`→本地 filter | — | F | 前端状态不入工程 | 低 | 可再选过滤 |
| 189 | 侧栏错误重试会话列表 | 按钮 | components/SidebarConversations.vue:926 → App.vue:2100 | emit `refresh`→`loadSidebarData`→`sessions.list` + `workspaces.list` | 前端只读 RPC；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | 幂等只读 |
| 190 | 折叠会话族分组 | 按钮（v-for） | components/SidebarConversations.vue:954 | `toggleSection(family)`→`writeSidebarCollapsedState`→localStorage | — | F | 前端状态不入工程 | 低 | 再点展开 |
| 191 | 折叠项目分组 | 按钮（v-for） | components/SidebarConversations.vue:1023 | `toggleProject`→本地折叠缓存 | — | F | 前端状态不入工程 | 低 | 再点展开 |
| 192 | 项目下新建任务 | 按钮（v-for） | components/SidebarConversations.vue:1043 → App.vue:1720 | `startProjectTask`→freshTaskDraft(workspaceId)→`/chat/new?project` | — | F | 前端状态不入工程 | 低 | 可换项目/普通草稿 |
| 193 | 项目/会话更多菜单开关 | 按钮（v-for） | components/SidebarConversations.vue:1055,1219 | `toggleMenu(key)`→本地菜单位置/焦点 | — | F | 前端状态不入工程 | 低 | 再点/外点/Esc 关闭 |
| 194 | 更多菜单上下导航 | 快捷键 | components/SidebarConversations.vue:673 | `onMenuKeydown` arrows→菜单项焦点 | — | F | 前端状态不入工程 | 低 | 反向键可撤销 |
| 195 | Esc 关闭更多菜单 | 快捷键 | components/SidebarConversations.vue:674 | `closeMenu`→回焦 trigger | — | F | 前端状态不入工程 | 低 | 幂等 |
| 196 | 打开会话 | 按钮（v-for） | components/SidebarConversations.vue:1094 → App.vue:1867 | `onSelectRow`→emit `select`→`switchToSession`→router | — | F | 前端状态不入工程 | 低 | 可返回 |
| 197 | 批量模式勾选单会话 | 按钮（v-for） | components/SidebarConversations.vue:1094 | `onSelectRow`→`setRowSelected`→本地 Set | — | F | 前端状态不入工程 | 低 | 再点取消 |
| 198 | 项目置顶/取消置顶 | 菜单 | components/SidebarConversations.vue:1164 → App.vue:1736 → useProjectWorkspaces.ts:244 | `projectWorkspaces.setPinned`→`workspaces.pin{workspaceId,pinned}`→reload | 前端 workspaces.pin；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 再写反向值可撤销 |
| 199 | 打开项目重命名 | 菜单 | components/SidebarConversations.vue:1174 → App.vue:1745 | `openProjectEditor`→本地 `editingProjectId` | — | F | 前端状态不入工程 | 低 | 关 dialog 可撤销；实际保存另计 |
| 200 | 删除项目全部任务历史 | 菜单 | components/SidebarConversations.vue:1184 → App.vue:1762 → useProjectWorkspaces.ts:163 | 确认→`workspaces.history.delete{workspaceId}`→清理会话/审批 | 前端 workspaces.history.delete；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 历史不可恢复；结果含 deletedSessionKeys |
| 201 | 移除项目并暂停相关 cron | 菜单 | components/SidebarConversations.vue:1194 → App.vue:1788 → useProjectWorkspaces.ts:200 | 确认（先 `cron.list{}` 计数）→`workspaces.remove{workspaceId}` | 前端 workspaces.remove；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 可重新 open 目录但历史绑定不保证恢复 |
| 202 | 会话置顶/取消置顶 | 菜单 | components/SidebarConversations.vue:1237 → App.vue:1512 | `onPinSidebarSession`→localStorage pinned/order | — | F | 前端状态不入工程 | 低 | 再选反向可撤销 |
| 203 | 进入会话重命名 | 菜单 | components/SidebarConversations.vue:1246 | `startRename`→本地 `renamingKey/draft` | — | F | 前端状态不入工程 | 低 | Esc 可取消 |
| 204 | Enter 提交会话重命名 | 快捷键 | components/SidebarConversations.vue:1083 → App.vue:1883 | `commitRename`→`sessions.patch{key,displayName}`→reload | 前端 sessions.patch；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 可再次改名；空值不提交 |
| 205 | 失焦提交会话重命名 | 表单 blur | components/SidebarConversations.vue:1085 → 同上 | `onRenameBlur`→`commitRename`→同上 | 同上 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 同 204；Enter/Esc 防重复提交 |
| 206 | Esc 取消会话重命名 | 快捷键 | components/SidebarConversations.vue:1084 | `cancelRename`→清空本地 draft | — | F | 前端状态不入工程 | 低 | 无副作用 |
| 207 | 清空会话消息与模型上下文 | 菜单 | components/SidebarConversations.vue:1255 → App.vue:2004 | 确认→`sessions.reset{key}`→清审批/未读→reload | 前端 sessions.reset；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 消息不可恢复；保留壳/项目/产物 |
| 208 | 删除单个会话 | 菜单 | components/SidebarConversations.vue:1264 → App.vue:1979 | 确认→`sessions.delete{keys:[key]}`→清理并刷新 | 前端 sessions.delete；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 不可恢复；当前会话删除后开新草稿 |
| 209 | 按 Agent 过滤 | 按钮（v-for） | components/SidebarConversations.vue:1288 | `toggleAgentFilter`→本地 `agentFilter` | — | F | 前端状态不入工程 | 低 | 再点/chip 可撤销 |
| 210 | 拖拽排序会话 | 拖拽 | components/SidebarConversations.vue:462,989 → App.vue:1493 | pointer→emit `{draggedKey,targetKey,position}`→`onReorderSidebarSession`→localStorage | — | F | 前端状态不入工程 | 低 | 可再拖回；仅同 scope 可排序 |
| 211 | 展开/收起更多最近会话 | 按钮 | components/SidebarConversations.vue:1302,1309 | 本地 `recentsExpanded` | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 212 | 状态带打开连接设置 | 按钮 | components/shell/TopbarStatusBand.vue:27 → App.vue:2059 | emit `open-connection`→`/settings/connection` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 213 | 状态带打开模型设置 | 按钮 | components/shell/TopbarStatusBand.vue:40 → App.vue:1072 | emit `open-model`→`/settings/provider` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 214 | 状态带筛选运行中任务 | 按钮 | components/shell/TopbarStatusBand.vue:54 → App.vue:1076 | emit `filter-running`→`/sessions` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 215 | 状态带打开待审批会话 | 按钮 | components/shell/TopbarStatusBand.vue:67 → App.vue:2037 | emit `open-approvals`→`openBlockedApprovalSession`→router | — | F | 前端状态不入工程 | 低 | 可返回 |
| 216 | 顶部下拉关闭 | 按钮/外点 | components/shell/TopDropPanel.vue:36,206 | emit `close`→App `closeTopSheet`→shellStore | — | F | 前端状态不入工程 | 低 | 幂等 |
| 217 | 顶部下拉 Esc 关闭 | 快捷键 | components/shell/TopDropPanel.vue:216 | 同上 | — | F | 前端状态不入工程 | 低 | 幂等 |
| 218 | 顶部下拉打开单项审批 | 按钮（v-for） | components/shell/TopDropPanel.vue:90 → App.vue:1105 | emit approval→`requestApprovalFocus`→`switchToSession` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 219 | 顶部下拉打开任务记录 | 按钮 | components/shell/TopDropPanel.vue:115 → App.vue:1111 | emit `open-sessions`→`/sessions` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 220 | 顶部下拉打开连接设置 | 按钮 | components/shell/TopDropPanel.vue:121 → App.vue:1116 | emit `open-connection`→`/settings/connection` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 221 | 底栏展开/收起 | 按钮 | components/shell/DockHost.vue:39 | `toggle`→emit `update:mode`（compact/expanded）→shell store | — | F | 前端状态不入工程 | 低 | 再点/Ctrl+J 可撤销 |
| 222 | 底栏标签切换 | tab（v-for） | components/shell/DockHost.vue:91 | emit `update:tab`→shell store `setDockTab`→localStorage | — | F | 前端状态不入工程 | 低 | 再选可撤销 |
| 223 | 底栏上拉大面板 | 按钮 | components/shell/DockHost.vue:112 | emit `open-pull-up`→`shellStore.openBottomSheet` | — | F | 前端状态不入工程 | 低 | 可关闭 |
| 224 | 底栏隐藏 | 按钮 | components/shell/DockHost.vue:140 | `close`→emit `update:mode='hidden'` | — | F | 前端状态不入工程 | 低 | Ctrl+J 可恢复 |
| 225 | 底部大面板关闭 | 按钮/遮罩 | components/shell/BottomSheetHost.vue:24,69 | emit `close`→`shellStore.closeBottomSheet` | — | F | 前端状态不入工程 | 低 | 可重开 |
| 226 | 底部大面板 Esc 关闭 | 快捷键 | components/shell/BottomSheetHost.vue:153 | 同上 | — | F | 前端状态不入工程 | 低 | 幂等 |
| 227 | 底部大面板标签切换 | tab（v-for） | components/shell/BottomSheetHost.vue:55 | emit `update:tab`→shell store | — | F | 前端状态不入工程 | 低 | 再选可撤销 |
| 228 | 原生窗口最小化 | 按钮 | components/shell/TitleBarControls.vue:131 | `getWindowHandle`→Tauri `minimize()` | Tauri native；agent 可用 `window_manage{action:"minimize",title}` | A | 复用 | 中 | 可还原；无应用撤销 |
| 229 | 原生窗口最大化/还原 | 按钮 | components/shell/TitleBarControls.vue:144 | Tauri `toggleMaximize()`→`syncMaximized` | Tauri native；agent 可用 `window_manage{action:"maximize"\|"restore",title}` | A | 复用 | 中 | 再点还原 |
| 230 | 原生窗口关闭 | 按钮 | components/shell/TitleBarControls.vue:156 | Tauri `close()` | Tauri native；agent 可用 `window_manage{action:"close",title}` | A | 复用 | 高 | 进程退出不可撤销 |
| 231 | Alt+P 溯源抽屉开关 | 全局快捷键 | components/shell/ProvenanceDrawer.vue:312 | `onKeydown`→`toggle`→openDrawer/close | — | F | 前端状态不入工程 | 低 | 再按/Esc 关闭 |
| 232 | Esc 关闭溯源抽屉 | 快捷键 | components/shell/ProvenanceDrawer.vue:17,320 | `close`→恢复焦点 | — | F | 前端状态不入工程 | 低 | 幂等 |
| 233 | 溯源抽屉关闭按钮 | 按钮 | components/shell/ProvenanceDrawer.vue:46 | `close` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 234 | 溯源数据刷新 | 按钮 | components/shell/ProvenanceDrawer.vue:36,64 → useProvenance.ts:194 | `refresh`→`assistant.brief.get{}` | 前端 assistant.brief.get；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | 幂等只读 |
| 235 | 忘记一条记忆事实 | 按钮（v-for） | components/shell/ProvenanceDrawer.vue:146 → useProvenance.ts:231 | `deleteFact(id)`→`assistant.facts.delete{id}`→重取 brief | 前端 assistant.facts.delete；模型无删除工具 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 记忆删除不可通用撤销；可重新学习 |
| 236 | 复制溯源摘要 | 按钮 | components/shell/ProvenanceDrawer.vue:215 | `copySummary`→`summaryText`→clipboard | — | F | 前端状态不入工程 | 低 | 幂等 |
| 237 | 注意力架展开/收起 | 按钮 | components/ui/AttentionShelf.vue:14,51 → AttentionLayer.vue:109 | emit `toggle`→本地 `expanded` | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 238 | Alt+. 注意力架开关 | 全局快捷键 | components/ui/AttentionLayer.vue:146 | `onKeydown`→`toggle` | — | F | 前端状态不入工程 | 低 | 再按切换 |
| 239 | 打开注意力项对应审批/路由 | 按钮（v-for） | components/ui/AttentionShelf.vue:60 → AttentionLayer.vue:113 | `onAction('open',item)`→`requestApprovalFocus` 或 router push | — | F | 前端状态不入工程 | 低 | 可返回；不在此直接批准 |
| 240 | 指挥台激活动作 | 按钮（v-for） | components/shell/CommandDeck.vue:31 | emit `activate(action.id)`→宿主 handler | — | F | 前端状态不入工程；宿主动作另按实际分类 | 低 | 由宿主动作决定 |
| 241 | 指挥台 Enter/Space 激活 | 快捷键 | components/shell/CommandDeck.vue:32 | 同上 | — | F | 前端状态不入工程 | 低 | 同 240 |
| 242 | 工具调用全部展开/收起 | 按钮 | components/run/RunTrace.vue:76 | `toggleAllTools`→emit 多组 toggle→caller/open sets | — | F | 前端状态不入工程 | 低 | 再点反向 |
| 243 | 展开更早工具调用 | 按钮 | components/run/RunTrace.vue:98 | `showAllRows=true`→本地显示上限 | — | F | 前端状态不入工程 | 低 | 不可逆同页状态但无工程影响 |
| 244 | 工具组展开/收起 | 按钮（v-for） | components/run/RunTrace.vue:118 | `toggleGroupDisclosure`→emit `toggleGroup`→open-state composable | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 245 | 单次工具调用展开/收起 | 按钮（v-for） | components/run/RunTrace.vue:157,218 | `toggleItemDisclosure`→emit `toggleItem` | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 246 | 查看工具输入/结果全文 | 按钮（render function） | components/run/RunTrace.vue:500,540 → `forwardShowResult` | emit `showResult(content,title,context)`→宿主结果面板 | — | F | 前端状态不入工程 | 低 | 关闭结果可撤销 |
| 247 | 复制代码块 | 动态按钮 | components/run/RunTrace.vue:710,723 | `decorateCodeBlocks`→`copyTextWithFallback(code)`→按钮 copied 状态 | — | F | 前端状态不入工程 | 低 | 幂等；覆盖剪贴板可再复制 |
| 248 | 首次向导开始使用 | 按钮 | components/OnboardingOverlay.vue:314 | `goToProviderStep`→本地 step + `onboarding.catalog` 读取 | 前端只读 catalog；动作仅步骤切换 | F | 前端状态不入工程 | 低 | 可返回 |
| 249 | 打开设置/高级设置 | 按钮/遮罩 | components/OnboardingOverlay.vue:282,317,352,427,449 | `skipToSettings`→dismiss + `/settings/auto`；provider 步骤另 `/settings/providers` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 250 | 返回欢迎步骤 | 按钮 | components/OnboardingOverlay.vue:327 | 本地 `step='welcome'` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 251 | 选择模型供应商 | 按钮（v-for） | components/OnboardingOverlay.vue:344 | `selectProvider(providerId)`→本地 provider/env/model 草稿 | — | F | 前端状态不入工程 | 低 | 返回可重选 |
| 252 | 返回供应商选择 | 按钮 | components/OnboardingOverlay.vue:361 | 本地 `step='provider'` | — | F | 前端状态不入工程 | 低 | 可重选 |
| 253 | 验证并保存供应商 | 按钮 | components/OnboardingOverlay.vue:422 | `verifyAndSave`→`onboarding.provider.configure{provider,model?,api_key 或 api_key_env}`→`onboarding.provider.probe{providerId,modelName?,baseUrl?,credential}` | 前端 configure/probe；模型无 | M | 有 RPC，需注册 agent 命令/适配器（凭据禁入日志） | 高 | 配置可重写；保存与 probe 分离，probe 失败不回滚 |
| 254 | 完成首次向导 | 按钮 | components/OnboardingOverlay.vue:446 | `finishWizard`→清 dismissal→`onboarding.status` 刷新 | — | F | 前端状态不入工程 | 低 | 可再从 banner 进设置 |
| 255 | Esc 暂关首次向导 | 快捷键 | components/OnboardingOverlay.vue:88 → useDialogA11y.ts:143 | `dismiss`→按 readiness signature 写 localStorage | — | F | 前端状态不入工程 | 低 | 状态改变会重新出现 |
| 256 | 环境变量替代输入折叠 | `<details>` | components/OnboardingOverlay.vue:384 | 原生 details 展开/收起 | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 257 | 关闭设置提醒 banner | 按钮 | components/SidebarSetupBanner.vue:91 | `dismiss`→本地 signature（会话内） | — | F | 前端状态不入工程 | 低 | readiness 改变会重新出现 |
| 258 | 去完成设置 | 按钮 | components/SidebarSetupBanner.vue:98 | `openSetup`→`/settings/auto` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 259 | 查看 readiness | 按钮 | components/SidebarSetupBanner.vue:101 | `openReadiness`→`/overview` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 260 | 按渠道消除待重启提示 | 按钮（v-for） | components/PendingRestartBanner.vue:39 → usePendingRestart.ts:103 | `dismiss(channel)`→localStorage pending set | — | F | 前端状态不入工程 | 低 | 状态对账可重建；不会重启网关 |
| 261 | 打开版本发布页 | 外链 | components/UpdateBanner.vue:231 | `releaseUrl`→新标签页 | 模型 `browser(action=open,url)` | A | 复用 | 低 | 新页面可关闭 |
| 262 | 按版本关闭更新提示 | 按钮 | components/UpdateBanner.vue:243 | `dismiss`→localStorage 记录版本 | — | F | 前端状态不入工程 | 低 | 新版本会重新提示 |
| 263 | 重启桌面侧车/网关 | 动态按钮 | components/GatewayFailureBanner.vue:173,235 | `restartGateway`→`restartDesktopSidecar`→`rpc.reconnect` | Tauri sidecar；模型无 | M | 有原生命令，需注册 agent 命令/适配器；不应默认开放 | 高 | 进程可再启动；在途任务可能中断 |
| 264 | 重连网关 WebSocket | 动态按钮 | components/GatewayFailureBanner.vue:178,235 | `reconnect`→`rpc.reconnect`→resetClock | — | F | 前端状态不入工程 | 低 | 幂等重连；不保证在途调用 |
| 265 | 重新加载 UI | 动态按钮 | components/GatewayFailureBanner.vue:182,235 | `reload`→`location.reload()` | — | F | 前端状态不入工程 | 低 | 本地草稿按持久度决定 |
| 266 | 打开日志页 | 动态按钮 | components/GatewayFailureBanner.vue:186,235 | `openLogs`→`/logs` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 267 | 打开连接设置 | 动态按钮 | components/GatewayFailureBanner.vue:190,235 | `openConnectionSettings`→`/settings/connection` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 268 | 关闭网关故障 banner | 按钮 | components/GatewayFailureBanner.vue:242 | `dismiss`→本次运行内隐藏 | — | F | 前端状态不入工程 | 低 | 重连成功可重新武装 |
| 269 | 展开故障详情 | `<details>` | components/GatewayFailureBanner.vue:221 | 原生 details | — | F | 前端状态不入工程 | 低 | 再点收起 |
| 270 | 展开/收起侧车退出详情 | 按钮 | components/HostExitCard.vue:22 | 本地 `detailsOpen` | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 271 | 重启辅助引擎 | 按钮 | components/HostExitCard.vue:30 → utils/desktopSidecar | `restart`→`restartDesktopSidecar`→等待 WS→`refresh` | Tauri sidecar；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 高 | 进程可恢复；在途调用可能丢失 |
| 272 | 关闭侧车退出 banner | 按钮 | components/HostExitCard.vue:37 | `dismiss`→本次退出实例内隐藏 | — | F | 前端状态不入工程 | 低 | 恢复/再次退出会重新武装 |
| 273 | 桌面更新弹层开关 | 按钮 | components/DesktopUpdateIndicator.vue:141 | `toggle`→本地 `open`/定位 | — | F | 前端状态不入工程 | 低 | 外点可关闭 |
| 274 | 启动可视化下载器 | 按钮 | components/DesktopUpdateIndicator.vue:174 → useDesktopUpdate.ts:127 | `openDownloader`→`platform.updates.launchDownloader` | Tauri/native update；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 高 | 外部安装程序可取消；启动不可撤回 |
| 275 | 下载更新/显示安装包 | 按钮 | components/DesktopUpdateIndicator.vue:185,207 → useDesktopUpdate.ts:150 | `download`→`platform.updates.download()` | Tauri/native update；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 高 | 下载可产生文件；重复调用状态机约束 |
| 276 | 重启以安装更新 | 按钮 | components/DesktopUpdateIndicator.vue:196 → useDesktopUpdate.ts:151 | `relaunch`→`platform.updates.relaunch()` | Tauri/native update；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 高 | 当前进程退出不可撤销 |
| 277 | 稍后更新（原生 snooze） | 按钮 | components/DesktopUpdateIndicator.vue:218 → useDesktopUpdate.ts:152 | `dismiss`→本地弹层 + `platform.updates.dismiss()` | 原生 snooze 状态；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 中 | 到期后重新提示；非单纯 UI |
| 278 | 外点关闭更新弹层 | 指针 | components/DesktopUpdateIndicator.vue:123 | document click→本地 `open=false` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 279 | 跳过当前版本 | 按钮 | components/UpdateDialog.vue:523 | `ignoreVersion`→`setIgnored`→localStorage→`dismiss` | — | F | 前端状态不入工程 | 低 | 可清键重新提示；其他版本不受影响 |
| 280 | 稍后/关闭更新对话框 | 按钮/遮罩 | components/UpdateDialog.vue:513,526,563,594,631,733 | `snooze/dismiss`→本地 `visible/phase` | — | F | 前端状态不入工程 | 低 | 可再次检查打开 |
| 281 | 开始/重试更新自检 | 按钮 | components/UpdateDialog.vue:529,566,767 | `startPreflight`→`update_preflight`；通过则自动 `doDownload` | Tauri update；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 高 | 自检可重试；通过后会下载，不可当作纯读 |
| 282 | 下载/重试下载更新 | 按钮（自动/错误重试） | components/UpdateDialog.vue:258,767 | `doDownload`→`download_update` + `update://download-progress` | Tauri update；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 高 | 下载文件可清理；重复受状态机限制 |
| 283 | 安装已下载更新 | 按钮 | components/UpdateDialog.vue:297,610,689 | `doInstall`→`install_downloaded_update`；先保存 UI snapshot | Tauri update；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 高 | 安装/退出不可通用撤销；有 rollback 入口 |
| 284 | 显示安装包路径 | 按钮 | components/UpdateDialog.vue:602,740 | `reveal(path)`→`reveal_path{path}` | Tauri reveal；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 低 | 仅打开文件管理器 |
| 285 | 立即重启应用 | 按钮 | components/UpdateDialog.vue:634 | `doRestart`→`restart_app` | Tauri restart；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 高 | 进程退出不可撤销 |
| 286 | 归档并关闭恢复状态 | 按钮 | components/UpdateDialog.vue:664 | `dismissRecovery`→`dismiss_update_recovery`→`dismiss` | Tauri update recovery；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 中 | 归档后恢复提示不再出现；需重新失败才重建 |
| 287 | 导出更新诊断包 | 按钮 | components/UpdateDialog.vue:672,749 | `exportDiagnostics`→`export_diagnostics_bundle`→localStorage 时间戳 | Tauri diagnostics；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 中 | 重复导出新文件；可删除 |
| 288 | 回滚更新 | 按钮 | components/UpdateDialog.vue:681,758 | `doRollback`→`rollback_update` | Tauri rollback；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 高 | 回到旧版；新版本状态不保证可再回到 |
| 289 | 打开更新支持渠道 | 按钮 | components/UpdateDialog.vue:728 | `openSupport`→`open_url{url}` | 模型 `browser(action=open,url)` | A | 复用 | 低 | 新页面可关闭 |
| 290 | 支持诊断菜单开关 | 按钮 | components/SupportDiagnosticsMenu.vue:12 | `toggleMenu`→`openMenu/closeMenuAndRestoreFocus` | — | F | 前端状态不入工程 | 低 | 再点/外点/Esc 关闭 |
| 291 | 上下键打开诊断菜单 | 快捷键 | components/SupportDiagnosticsMenu.vue:13 | `openMenu(first 或 last)`→菜单项焦点 | — | F | 前端状态不入工程 | 低 | 可关闭 |
| 292 | 诊断菜单键盘导航 | 快捷键 | components/SupportDiagnosticsMenu.vue:27,237 | arrows/Home/End→菜单项焦点；Tab 关闭 | — | F | 前端状态不入工程 | 低 | 可反向移动 |
| 293 | Esc 关闭诊断菜单 | 快捷键 | components/SupportDiagnosticsMenu.vue:241,374 | `closeMenuAndRestoreFocus` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 294 | 打开日志页 | 菜单 | components/SupportDiagnosticsMenu.vue:35 | `openLogs`→`/logs` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 295 | 复制 readiness 报告 | 菜单 | components/SupportDiagnosticsMenu.vue:51 | `copyReadinessReport`→`doctor.status{agentId:'main',deep:true}`→脱敏路径→clipboard | 前端 doctor.status；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | 幂等；覆盖剪贴板可再复制 |
| 296 | 打开诊断包确认框 | 菜单 | components/SupportDiagnosticsMenu.vue:65 | `openBundleDialog`→本地 `bundleDialogOpen` | — | F | 前端状态不入工程 | 低 | 可取消 |
| 297 | 打开 GitHub Issues | 按钮 | components/SupportDiagnosticsMenu.vue:83 | `openIssues`→Tauri `open_url` 或 `window.open` | 模型 `browser(action=open,url)` | A | 复用 | 低 | 新页面可关闭 |
| 298 | 确认下载诊断包 | 菜单确认 | components/SupportDiagnosticsMenu.vue:94,298 | `downloadBundle{includeContent}`→Tauri `export_diagnostics_bundle` 或 POST `/api/v1/diagnostics/bundle{include_content,days:1}`→downloadBlob | 原生/REST；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 文件可删除；重复导出新文件 |
| 299 | 勾选包含日志正文 | checkbox | components/DiagnosticsBundleDialog.vue:58 | 本地 `includeContent`；每次打开重置 false | — | F | 前端状态不入工程 | 低 | 再点切换；确认才生效 |
| 300 | 取消诊断包确认 | 按钮/遮罩 | components/DiagnosticsBundleDialog.vue:2,24,78 | emit `close` | — | F | 前端状态不入工程 | 低 | 无副作用 |
| 301 | Esc 取消诊断包确认 | 快捷键 | components/DiagnosticsBundleDialog.vue:124 → useDialogA11y.ts:143 | emit `close` | — | F | 前端状态不入工程 | 低 | 无副作用 |
| 302 | 诊断包确认按钮 | 按钮 | components/DiagnosticsBundleDialog.vue:81 | emit `confirm{includeContent}`→`downloadBundle`（298） | 同 298；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 文件可删除；重复导出新文件 |
| 303 | 错误边界重新加载 | 按钮 | components/ErrorBoundary.vue:14 | `reload`→`window.location.reload()` | — | F | 前端状态不入工程 | 低 | 本地状态按持久度决定 |
| 304 | 复制错误详情 | 按钮 | components/ErrorBoundary.vue:22 | `copyDetails`→`copyTextWithFallback` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 305 | 打开并显示日志目录 | 按钮 | components/ErrorBoundary.vue:29 | `openLogs`→`platform.gateway.revealLog()` | Tauri/platform；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 低 | 只打开目录 |
| 306 | 关闭错误边界 | 按钮 | components/ErrorBoundary.vue:31 | `clearError`→清空本地错误状态 | — | F | 前端状态不入工程 | 低 | 相同错误可再次触发 |
| 307 | 展开错误详情 | `<details>` | components/ErrorBoundary.vue:7 | 原生 details | — | F | 前端状态不入工程 | 低 | 再点收起 |
| 308 | 通用空状态主操作 | 按钮 | components/EmptyState.vue:18 | emit `action`→调用方 handler（定义层无 RPC） | — | F | 前端状态不入工程；宿主动作无法在本文件确定 | 低 | 由宿主决定 |
| 309 | 通用错误重试 | 按钮 | components/ErrorState.vue:8 | 调用 prop `onRetry`（定义层仅转发） | — | F | 前端状态不入工程；宿主调用链不确定 | 低 | 由宿主决定 |
| 310 | 历史加载失败重试 | 按钮 | components/HistoryLoadSentinel.vue:27 | `requestRetry`→emit `retry`→宿主历史 loader | — | F | 前端状态不入工程；宿主 RPC 不在定义文件 | 低 | 可再次重试 |
| 311 | 滚动到哨兵自动加载更早 | IntersectionObserver | components/HistoryLoadSentinel.vue:95,124 | `requestEarlier`→emit `loadEarlier`；cursor 去重 | — | F | 前端状态不入工程；宿主 RPC 不在定义文件 | 低 | 同 cursor 不重复；可继续翻页 |
| 312 | 关闭实体状态卡 | 按钮 | components/EntityStateCard.vue:42 | emit `close` | — | F | 前端状态不入工程 | 低 | 可重开由宿主决定 |
| 313 | 关闭单条 toast | 按钮（v-for） | components/ToastHost.vue:26 → useToasts | `dismissToast(id)`→本地通知队列 | — | F | 前端状态不入工程 | 低 | 幂等 |
| 314 | 背景音乐播放/暂停 | 按钮 | components/BgmControl.vue:146,185 → useBgm.toggle | `onToggle`→本地 audio engine | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 315 | 音乐面板开关 | 按钮 | components/BgmControl.vue:164 | 本地 `menuOpen` | — | F | 前端状态不入工程 | 低 | 外点/Esc 可撤销 |
| 316 | 上一首 | 按钮 | components/BgmControl.vue:176 → useBgm.prev | `onPrev`→本地 playlist | — | F | 前端状态不入工程 | 低 | next 可撤销 |
| 317 | 下一首 | 按钮 | components/BgmControl.vue:197 → useBgm.next | `onNext`→本地 playlist | — | F | 前端状态不入工程 | 低 | prev 可撤销 |
| 318 | 循环模式切换 | 按钮 | components/BgmControl.vue:208 → useBgm.setRepeat | `onRepeat`：off→all→one→off | — | F | 前端状态不入工程 | 低 | 循环可撤销 |
| 319 | 随机播放开关 | 按钮 | components/BgmControl.vue:219 → useBgm.setShuffle | `onShuffle`→本地偏好 | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 320 | 拖动播放进度 | range input | components/BgmControl.vue:236 → useBgm.seek | `onSeekInput`→`fractionToSeek`→本地播放位置 | — | F | 前端状态不入工程 | 低 | 可再拖回；synth 禁用 |
| 321 | 选择曲目 | 菜单（v-for） | components/BgmControl.vue:248,263 → useBgm.selectTrack | `pickTrack(id)`→本地 playlist→关闭菜单 | — | F | 前端状态不入工程 | 低 | 可再选原曲 |
| 322 | 调整音量 | range input | components/BgmControl.vue:283 → useBgm.setVolume | `onVolumeInput`→本地音量/偏好 | — | F | 前端状态不入工程 | 低 | 可再调回 |
| 323 | 打开本地音频文件选择器 | 按钮 | components/BgmControl.vue:291 | `chooseLocalFile`→隐藏 file input click | — | F | 前端状态不入工程 | 低 | 可取消选择器 |
| 324 | 选中并播放本地音频 | file input change | components/BgmControl.vue:303 → useBgm.playLocalFile | `onLocalFilePicked(file)`→本地 object URL/播放 | — | F | 前端状态不入工程 | 低 | 可改选内置曲；文件不删除 |
| 325 | Esc 关闭音乐面板 | 快捷键 | components/BgmControl.vue:127 | 本地 `menuOpen=false`→回焦 | — | F | 前端状态不入工程 | 低 | 幂等 |
| 326 | 复制 CLI 命令 | 按钮（v-for） | components/overview/AdvancedCliSteps.vue:26,49 → useCliInvocation.format | `copyStep`→`copyTextWithFallback(format(command))`→toast | — | F | 前端状态不入工程 | 低 | 幂等；覆盖剪贴板可再复制 |
| 327 | 高级 CLI 步骤折叠 | `<details>` | components/overview/AdvancedCliSteps.vue:8 | 原生 details | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 328 | 选择图像/视频生成类型 | 分段按钮 | components/multimodal/MaterialSourcePicker.vue:17 | 本地 `tool` 与参数字段集 | — | F | 前端状态不入工程 | 低 | 可再选 |
| 329 | 选择素材源类型 | radio（v-for） | components/multimodal/MaterialSourcePicker.vue:29 | 本地 `kind`→清空 sourceValue | — | F | 前端状态不入工程 | 低 | 可再选；旧输入被清除 |
| 330 | 输入素材源/生成参数草稿 | 输入（v-for） | components/multimodal/MaterialSourcePicker.vue:44,68 | `sourceValue/values`→`buildToolArgs`→本地 preview | — | F | 前端状态不入工程 | 低 | 可编辑/undo |
| 331 | 启动图像/视频生成载荷 | 按钮 | components/multimodal/MaterialSourcePicker.vue:85 | `launch`→emit `{toolName,source,args,preview}`；宿主可组织提示词 | 组件只 `emit("launch",payload)`；全 `webui/src` 无生产宿主引用，未发起 RPC 或真实生成 | F | 前端状态不入工程；生产宿主接线后另评 | 高 | 生成不可通用撤销；产物可删除 |
| 332 | Enter 启动生成载荷 | 快捷键 | components/multimodal/MaterialSourcePicker.vue:51 | 同上 | 组件只 `emit("launch",payload)`；全 `webui/src` 无生产宿主引用，未发起 RPC 或真实生成 | F | 前端状态不入工程；生产宿主接线后另评 | 高 | 同 331 |
| 333 | 跳过/继续启动演出 | 按钮 | components/boot/BootOrchestra.vue:250,258 | `dismiss`→写 seen→定时卸载 | — | F | 前端状态不入工程 | 低 | 外观设置选 Full 可重播 |
| 334 | Enter/Esc 退出启动演出 | 全局快捷键 | components/boot/BootOrchestra.vue:167 | `onKey`→`dismiss`；编辑区 Enter 不拦截 | — | F | 前端状态不入工程 | 低 | 同 333 |
| 335 | 沙箱设置转后台 | 按钮 | components/sandbox/SandboxSetupDialog.vue:37 | emit `background`→宿主仅关闭等待 UI | — | F | 前端状态不入工程；后台任务是否继续由宿主决定 | 低 | 关闭可撤销；任务状态另行跟踪 |
| 336 | 取消沙箱设置 | 按钮/遮罩 | components/sandbox/SandboxSetupDialog.vue:7,41 | `cancel`→emit `cancel`（pending 时不发） | — | F | 前端状态不入工程；宿主取消语义不确定 | 低 | 由宿主决定 |
| 337 | 确认/重试沙箱设置 | 按钮 | components/sandbox/SandboxSetupDialog.vue:49 → stores/sandboxSetup.ts:77 | emit `confirm`→`startSafeSetup`→`sandbox.setup.ensure`→`sandbox.capability.status`（或 setup.status）→可选 `sandbox.run_mode.preference.set{runMode:'safe'}` | 前端 sandbox setup；模型无 | M | 有 RPC，需注册 agent 命令/适配器（提权操作须人工） | 高 | 系统设置不可通用撤销；失败可重试 |
| 338 | Setup 通用布尔字段更新 | checkbox | components/SetupField.vue:19 → ControlSwitch | `onBoolChange`→emit `{name,checked}`→父级草稿 | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 339 | Setup 通用 select 更新 | select | components/SetupField.vue:28 | `onInputChange`→emit `{name,value}` | — | F | 前端状态不入工程 | 低 | 可再选 |
| 340 | Setup 通用文本/数字/密钥字段更新 | 输入 | components/SetupField.vue:41 | `onInputChange`→emit `{name,value}` | — | F | 前端状态不入工程 | 低 | 可编辑；密钥不落本报告 |
| 341 | 项目选择器关闭 | 按钮/遮罩 | components/ProjectWorkspacePickerDialog.vue:6,21,72,88,100,165,288 | `closeDialog`→`invalidateAndClose`→emit close | — | F | 前端状态不入工程 | 低 | 在途请求 epoch 失效；无副作用 |
| 342 | 多选附加项目根 | 按钮（v-for） | components/ProjectWorkspacePickerDialog.vue:46 | `toggleRoot(id)`→本地 `multiSelection`；主根禁用 | — | F | 前端状态不入工程 | 低 | 再点取消 |
| 343 | 应用多选项目根 | 按钮 | components/ProjectWorkspacePickerDialog.vue:77 | `applySelection`→emit `apply(ids)` | — | F | 前端状态不入工程；宿主绑定语义另行处理 | 低 | 可重开修改 |
| 344 | 重试原生目录选择器 | 按钮 | components/ProjectWorkspacePickerDialog.vue:91,724 | `retryNativePicker`→`runNativePicker`→Tauri picker | Tauri picker；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 中 | 取消/重选可撤销 |
| 345 | 最近列表加载中改为选目录 | 按钮 | components/ProjectWorkspacePickerDialog.vue:107,544 | `browseFoldersWhileLoading`→`runNativePicker`（无原生则 `sandbox.path.list`） | 原生/前端 path.list；模型无选择器 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 可取消；旧请求失效 |
| 346 | 选择最近项目 | 单击/Space | components/ProjectWorkspacePickerDialog.vue:134,137 | `selectRecent(path)`→本地 `recentSelectedPath` | — | F | 前端状态不入工程 | 低 | 可改选 |
| 347 | 确认最近项目目录 | 双击/主按钮 | components/ProjectWorkspacePickerDialog.vue:135,179,484 | `chooseRecent(path)`→emit `choose(path)`→宿主 `workspaces.open` | 前端 workspaces.open；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 信任目录可影响工具根；可 remove 撤销绑定 |
| 348 | Enter 确认最近项目目录 | 快捷键 | components/ProjectWorkspacePickerDialog.vue:123,136 | 同上 | 同上 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 同 347 |
| 349 | 最近项目 Space 仅选中 | 快捷键 | components/ProjectWorkspacePickerDialog.vue:137 | `selectRecent(path)` | — | F | 前端状态不入工程 | 低 | 可改选 |
| 350 | 从最近列表浏览文件夹 | 按钮 | components/ProjectWorkspacePickerDialog.vue:171,553 | `browseFolders`→`runNativePicker({keepOpenOnCancel:true})` | 原生 picker；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 中 | 取消回最近列表；可选其他目录 |
| 351 | 浏览父目录 | 按钮 | components/ProjectWorkspacePickerDialog.vue:194 | `browse(parentDirectory)`→`sandbox.path.list{sessionKey,kind:'workspace',path}` | UI 导航；模型无 UI 动作 | F | 前端状态不入工程 | 低 | 可再进入子目录返回 |
| 352 | 输入路径并 Enter 浏览 | 快捷键 | components/ProjectWorkspacePickerDialog.vue:205 | `browse(locationDraft)`→`sandbox.path.list{...,path,basePath?}` | UI 导航；模型无 UI 动作 | F | 前端状态不入工程 | 低 | 可再输入返回 |
| 353 | 打开系统目录选择器 | 按钮 | components/ProjectWorkspacePickerDialog.vue:212,647 | `openSystemPicker`→`sandbox.path.pick{sessionKey,kind:'workspace',initialPath?}`→emit choose | 前端 sandbox.path.pick；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 取消/重选可撤销；choose 后信任另计 |
| 354 | 展开新建目录表单 | 按钮 | components/ProjectWorkspacePickerDialog.vue:227,583 | `beginCreateDirectory`→本地 `creatingDirectory`→focus | — | F | 前端状态不入工程 | 低 | 可取消 |
| 355 | 创建目录并进入 | 表单 | components/ProjectWorkspacePickerDialog.vue:235,596 | `createDirectory`→`sandbox.path.create-directory{sessionKey,parentPath,name,kind:'workspace'}`→`browse(createdPath)` | 模型 `make_dir(path)` | A | 复用 | 中 | 重复同名通常后端约束；可删除空目录（人工） |
| 356 | 取消新建目录 | 按钮/Esc | components/ProjectWorkspacePickerDialog.vue:244,257,590 | `cancelCreateDirectory`→清空本地表单 | — | F | 前端状态不入工程 | 低 | 无副作用 |
| 357 | 选择目录项 | 单击 | components/ProjectWorkspacePickerDialog.vue:277,475 | `selectDirectory(path)`→本地 `selectedDirectory` | — | F | 前端状态不入工程 | 低 | 可改选 |
| 358 | 双击/Enter 进入目录 | 双击/快捷键 | components/ProjectWorkspacePickerDialog.vue:278,279 | `browse(entry.path)`→`sandbox.path.list` | UI 导航；模型无 UI 动作 | F | 前端状态不入工程 | 低 | 父目录可返回 |
| 359 | Space 选择目录项 | 快捷键 | components/ProjectWorkspacePickerDialog.vue:280 | `selectDirectory(path)` | — | F | 前端状态不入工程 | 低 | 可改选 |
| 360 | 重试最近工作区列表 | 按钮 | components/ProjectWorkspacePickerDialog.vue:295,538 | `retryRecentList`→`workspaces.list` | 前端 workspaces.list；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | 幂等只读 |
| 361 | 确认当前目录为项目 | 按钮 | components/ProjectWorkspacePickerDialog.vue:303,640 | `choose`→emit `choose(selected)`→宿主 `workspaces.open` | 前端 workspaces.open；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 信任根可 remove；路径选择可重改 |
| 362 | Esc 关闭项目选择器 | 快捷键 | components/ProjectWorkspacePickerDialog.vue:789 → useDialogA11y.ts:143 | `closeDialog` | — | F | 前端状态不入工程 | 低 | 无副作用 |
| 363 | 关闭新建项目对话框 | 按钮/遮罩 | components/ProjectWorkspaceCreateDialog.vue:2,19,60 | `close`→emit close | — | F | 前端状态不入工程 | 低 | 无副作用 |
| 364 | 编辑新项目名草稿 | 输入 | components/ProjectWorkspaceCreateDialog.vue:37 | `updateName`→emit `update:name`→父级 `projectCreateName` | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 365 | 选择新项目源目录 | 按钮 | components/ProjectWorkspaceCreateDialog.vue:48 → ProjectWorkspaceDialogs.vue:111 | `chooseProjectSourceDirectory`→Tauri picker 或打开 ProjectWorkspacePicker | 原生/前端选择器动作；仅打开选择 UI | F | 前端状态不入工程 | 低 | 可取消；实际选择另计 |
| 366 | 信任并创建项目 | 表单 | components/ProjectWorkspaceCreateDialog.vue:10,114 → ProjectWorkspaceDialogs.vue:140 | 确认信任→`workspaces.open{path,trusted:true}`→需要时 `workspaces.update{workspaceId,name}` | 前端 workspaces.open/update；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 可 remove/再改名；目录不删除 |
| 367 | 保存项目重命名 | 按钮 | components/ProjectWorkspaceEditDialog.vue:22 → App.vue:1750 → useProjectWorkspaces.ts:242 | `save(name)`→`workspaces.update{workspaceId,name}`→`editingProjectId=''` | 前端 workspaces.update；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 可再次改名；失败保持编辑器 |
| 368 | Enter 保存项目重命名 | 快捷键 | components/ProjectWorkspaceEditDialog.vue:14 | 同上 | 同上 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 同 367 |
| 369 | 取消项目重命名 | 按钮/遮罩 | components/ProjectWorkspaceEditDialog.vue:2,21 | emit `close`→清空 `editingProjectId` | — | F | 前端状态不入工程 | 低 | 无副作用 |
| 370 | 退出新增渠道 compose | 按钮/遮罩 | components/channels/ChannelComposeSurface.vue:129,132,192 | emit `exit`→宿主关闭/触发丢弃确认 | — | F | 前端状态不入工程 | 低 | 未保存草稿可丢弃；实际确认另计 |
| 371 | 更换渠道类型 | 按钮 | components/channels/ChannelComposeSurface.vue:161 | emit `change`→返回 gallery | — | F | 前端状态不入工程 | 低 | 可重选 |
| 372 | 保留渠道编辑草稿 | 按钮 | components/channels/ChannelComposeSurface.vue:179 | emit `keepEditing`→关闭丢弃确认 | — | F | 前端状态不入工程 | 低 | 无副作用 |
| 373 | 确认丢弃渠道草稿 | 按钮 | components/channels/ChannelComposeSurface.vue:182 | emit `confirmDiscard`→宿主丢弃草稿/退出 | — | F | 前端状态不入工程 | 低 | 草稿不可恢复（仅本地） |
| 374 | 测试当前渠道草稿 | 按钮 | components/channels/ChannelComposeSurface.vue:188 → useChannelEditor.ts:373 | `testDraft`→`probeChannelEntry`→`onboarding.channel.probe{entry}` | 前端 probe；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 幂等探测；可产生外部连接日志 |
| 375 | 保存渠道草稿 | 按钮 | components/channels/ChannelComposeSurface.vue:195 → useChannelEditor.ts:432 | `save`→probe→`onboarding.channel.upsert{entry}` | 前端 upsert；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 同名 upsert 幂等覆盖；可再编辑/删除 |
| 376 | 重试渠道目录加载 | 按钮 | components/channels/ChannelTypeGallery.vue:74 → useChannelEditor.ts:183 | emit `retry`→`loadCatalog`→`onboarding.catalog` | 前端 catalog；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | 幂等只读 |
| 377 | 选择渠道类型 | 按钮（v-for） | components/channels/ChannelTypeGallery.vue:83 → useChannelEditor.ts:266 | emit `pick(type)`→`startCompose(type)`→本地 spec 草稿 | — | F | 前端状态不入工程 | 低 | 可换类型 |
| 378 | 重试渠道配置加载 | 按钮 | components/channels/ChannelConfigEditor.vue:216 → useChannelEditor.ts:213 | emit `retry`→`open(name)`→`channels.get{name}` + catalog | 前端 channels.get；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | 幂等只读；草稿被服务端状态替换 |
| 379 | 展开渠道高级字段 | `<details>` | components/channels/ChannelConfigEditor.vue:249 | 原生 details | — | F | 前端状态不入工程 | 低 | 再点收起 |
| 380 | 探测失败后仍保存渠道 | 按钮 | components/channels/ChannelConfigEditor.vue:301 → useChannelEditor.ts:450 | `saveAnyway`→`commit(form.payload())`→`onboarding.channel.upsert` | 前端 upsert；模型无 | M | 有 RPC，需注册 agent 命令/适配器（高风险确认） | 高 | 同名覆盖；失败 probe 不再阻挡 |
| 381 | 开始替换已存密钥 | 按钮 | components/channels/ChannelConfigRow.vue:121 → useChannelEditor.ts:323 | `replaceSecret(name)`→本地 replacing=true | — | F | 前端状态不入工程 | 低 | 可取消；原密钥未改 |
| 382 | 输入替换密钥草稿 | password input | components/channels/ChannelConfigRow.vue:142 | `onInput`→emit update→`editor.updateField` | — | F | 前端状态不入工程 | 低 | 可清空/取消；不落报告 |
| 383 | 保留原密钥并取消替换 | 按钮 | components/channels/ChannelConfigRow.vue:148 → useChannelEditor.ts:328 | `cancelSecretReplace(name)`→恢复 stored 状态 | — | F | 前端状态不入工程 | 低 | 原密钥保留 |
| 384 | 渠道布尔字段更新 | switch | components/channels/ChannelConfigRow.vue:165 → ControlSwitch | emit `update(name,value)`→`editor.updateField` | — | F | 前端状态不入工程 | 低 | 再点切换；保存才落盘 |
| 385 | 二选一字段更新 | 分段按钮（v-for） | components/channels/ChannelConfigRow.vue:185 | 同上 | — | F | 前端状态不入工程 | 低 | 可再选 |
| 386 | 多选一字段更新 | select | components/channels/ChannelConfigRow.vue:194 | `onInput`→同上 | — | F | 前端状态不入工程 | 低 | 可再选 |
| 387 | 文本/数字字段更新 | 输入 | components/channels/ChannelConfigRow.vue:215 | `onInput`→同上 | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 388 | 编辑条保留草稿 | 按钮 | components/channels/ChannelEditorActionBar.vue:44 | emit `keepEditing` | — | F | 前端状态不入工程 | 低 | 无副作用 |
| 389 | 编辑条确认丢弃 | 按钮 | components/channels/ChannelEditorActionBar.vue:47 | emit `confirmDiscard` | — | F | 前端状态不入工程 | 低 | 草稿不可恢复 |
| 390 | 编辑条测试连接 | 按钮 | components/channels/ChannelEditorActionBar.vue:55 → useChannelEditor.testDraft | emit `test`→`onboarding.channel.probe{entry}` | 前端 probe；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 幂等探测；外部连接可能记录 |
| 391 | 编辑条放弃修改 | 按钮 | components/channels/ChannelEditorActionBar.vue:58 → useChannelEditor.discard | `discard`→用 `loadedEntry` 重置表单 | — | F | 前端状态不入工程 | 低 | 草稿被服务端基线覆盖 |
| 392 | 编辑条保存修改 | 按钮 | components/channels/ChannelEditorActionBar.vue:61 → useChannelEditor.save | `save`→probe→`onboarding.channel.upsert` | 前端 upsert；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 同名覆盖；可再编辑 |
| 393 | 刷新渠道成员 | 按钮 | components/channels/ChannelMembersPanel.vue:48,73 → useChannelMembers.ts:171 | `reload`→`channels.pairings{channelName}` + `config.get{path:'channel_admin_senders'}` | 前端 pairings/config；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | 幂等只读 |
| 394 | 成员搜索过滤 | search input | components/channels/ChannelMembersPanel.vue:63 → useChannelMembers.search | 本地 `search`→computed 过滤 | — | F | 前端状态不入工程 | 低 | 清空可撤销 |
| 395 | 批准时设为管理员 checkbox | checkbox（v-for） | components/channels/ChannelMembersPanel.vue:99 → useChannelMembers.ts:136 | `setAsAdminChecked`→本地 `adminOverrides` | — | F | 前端状态不入工程 | 低 | 再点切换；批准才生效 |
| 396 | 批准配对（可带管理员） | 按钮（v-for） | components/channels/ChannelMembersPanel.vue:108 → useChannelMembers.ts:193 | 确认→`channels.pairing.approve{channelName,pairingId,asAdmin}`→reload | 前端 approve；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 可 revoke 撤销访问；adminGranted 失败单独提示 |
| 397 | 设置/移除渠道管理员 | 按钮（v-for） | components/channels/ChannelMembersPanel.vue:138,148,180 → useChannelMembers.ts:233,276 | 确认→`channels.admin.set{channelName,senderId,admin}`→reload | 前端 admin.set；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 反向 set 可撤销权限 |
| 398 | 撤销已批准访问 | 按钮（v-for） | components/channels/ChannelMembersPanel.vue:157 → useChannelMembers.ts:297 | 确认→`channels.pairing.revoke{channelName,pairingId}`→reload | 前端 revoke；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | reapprove 可恢复 |
| 399 | 重新批准已撤销配对 | 按钮（v-for） | components/channels/ChannelMembersPanel.vue:202 → useChannelMembers.ts:193 | 确认→`channels.pairing.approve`（reapprove）→reload | 前端 approve；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 可再次 revoke |
| 400 | Alert 中切换管理员意向 | checkbox | components/channels/ChannelAlerts.vue:86 | `setChecked`→宿主 `setAsAdmin` 或本地 `adminOverride` | — | F | 前端状态不入工程 | 低 | 再点切换；批准才生效 |
| 401 | Alert 中批准配对 | 按钮 | components/channels/ChannelAlerts.vue:95 → 宿主 members.approve | 确认→`channels.pairing.approve{channelName,pairingId,asAdmin}` | 前端 approve；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 可 revoke 撤销 |
| 402 | Alert 中拒绝配对 | 按钮 | components/channels/ChannelAlerts.vue:102 → 宿主 reject | `channels.pairing.revoke{channelName,pairingId}`（宿主实现） | 前端 revoke；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 可重新申请/批准 |
| 403 | Alert 中重启渠道 | 按钮 | components/channels/ChannelAlerts.vue:110 → 宿主 restart | `channels.restart{name}`（宿主实现） | 前端 channels.restart；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 进程可重启；在途消息可能失败 |
| 404 | Alert 中修复凭据 | 按钮 | components/channels/ChannelAlerts.vue:117 | emit `fixCredentials`→进入编辑态 | — | F | 前端状态不入工程 | 低 | 可退出编辑；保存另计 |
| 405 | 复制飞书配置辅助材料 | 按钮（v-for） | components/channels/FeishuSetupAids.vue:46 | `copyAid`→`navigator.clipboard.writeText(aid.content)` | — | F | 前端状态不入工程 | 低 | 幂等；覆盖剪贴板可再复制 |
| 406 | 打开飞书配置辅助链接 | 外链（v-for） | components/channels/FeishuSetupAids.vue:51 | `aidHref`（替换 app_id/domain）→新标签页 | 模型 `browser(action=open,url)` | A | 复用 | 低 | 新页面可关闭 |
| 407 | Cron 卡片/表格视图切换 | 分段按钮 | components/cron/CronJobList.vue:9,10 → useCronJobs.viewMode | emit `update:viewMode`→本地视图 | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 408 | 勾选 Cron 任务 | checkbox（v-for） | components/cron/CronJobList.vue:36,91 | emit `toggle-selection(id)`→宿主 selectedJobIds | — | F | 前端状态不入工程 | 低 | 再点取消 |
| 409 | 查看 Cron 运行历史 | 按钮（v-for） | components/cron/CronJobList.vue:39,92 → useCronRuns.watch | emit `select(job.id)`→`cron.runs{id,limit:10}` | 历史读取发生在宿主；定义层仅选择 | F | 前端状态不入工程 | 低 | 可关闭；实际读取另按 RPC 注册情况 |
| 410 | 重绑失效 Cron 工作区 | 按钮（v-for） | components/cron/CronJobList.vue:55,97 | emit `edit(job)`→打开编辑抽屉 | — | F | 前端状态不入工程 | 低 | 可取消；保存另计 |
| 411 | 立即运行/重试 Cron | 按钮（v-for） | components/cron/CronJobList.vue:60,101 → useCronJobs.ts:187 | `runJob(id)`→`cron.run{id}`→完成事件刷新 | 前端 cron.run；agent 可用 `cron{action:"run",job_id:id}` | A | 复用 | 高 | 执行不可通用撤销；runningJobIds 防同任务并发 |
| 412 | 编辑 Cron 任务 | 按钮（v-for） | components/cron/CronJobList.vue:65,103 → useCronForm.openPanel | emit `edit(job)`→本地表单 | — | F | 前端状态不入工程 | 低 | 可取消；保存另计 |
| 413 | 暂停/恢复 Cron | 按钮（v-for） | components/cron/CronJobList.vue:68,102 → useCronJobs.ts:173 | `toggleJob`→`cron.update{id,enabled:!enabled}`→refresh | 前端 cron.update；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 再写反向 enabled 可撤销 |
| 414 | 删除 Cron 任务 | 按钮（v-for） | components/cron/CronJobList.vue:71,104 → useCronJobs.ts:209 | `removeJob(id)`→`cron.remove{id}`→refresh | 前端 cron.remove；agent 可用 `cron{action:"remove",job_id:id}` | A | 复用 | 高 | 删除不可通用撤销；可重建但 id 不保证 |
| 415 | Cron 列表排序 | 表头点击（v-for） | components/cron/CronJobList.vue:83 → useCronJobs.onSort | emit `sort(col)`→本地 sortCol/Asc | — | F | 前端状态不入工程 | 低 | 再点反向 |
| 416 | 关闭 Cron 编辑抽屉 | 按钮/遮罩 | components/cron/CronJobPanel.vue:5,19,185 → useCronForm.closePanel | emit `close`→本地 `panelOpen=false` | — | F | 前端状态不入工程 | 低 | 未保存草稿丢失 |
| 417 | 打开高级 cron 时间设置 | 按钮 | components/cron/CronJobPanel.vue:46,257 | `openAdvancedSchedule`→展开 details→focus cron 输入 | — | F | 前端状态不入工程 | 低 | 可收起 |
| 418 | 选择 Cron 任务载荷类型 | select | components/cron/CronJobPanel.vue:52 → useCronForm.onPayloadKindChange | `form.payloadKind`→同步 sessionTarget/targetKey 默认值 | — | F | 前端状态不入工程 | 低 | 可再选；相关字段默认值被更新 |
| 419 | 创建/更新 Cron 任务 | 按钮 | components/cron/CronJobPanel.vue:184 → useCronForm.ts:187 | `saveJob`→`cron.create` 或 `cron.update`（完整 schedule/payload/delivery/workspace 参数） | 前端 cron.create/update；模型无完整参数工具 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 更新可覆盖；创建非幂等，可删除重建 |
| 420 | 选择计划类型 cron/every/at | select | components/cron/CronJobPanel.vue:31 | 本地 `form.type`→保存时构造对应 schedule | — | F | 前端状态不入工程 | 低 | 可再选 |
| 421 | 选择友好重复频率 | select | components/cron/CronJobPanel.vue:40 → `setFriendlyCron` | `friendlyScheduleKind`→生成 cron 字符串或 custom | — | F | 前端状态不入工程 | 低 | 可再选；cron 草稿被重写 |
| 422 | 选择星期 | select | components/cron/CronJobPanel.vue:42 → `friendlyWeekday` | 生成 weekly cron | — | F | 前端状态不入工程 | 低 | 可再选 |
| 423 | 选择每月日期 | select（v-for） | components/cron/CronJobPanel.vue:43 → `friendlyMonthDay` | 生成 monthly cron | — | F | 前端状态不入工程 | 低 | 可再选 |
| 424 | 输入每日时间 | time input | components/cron/CronJobPanel.vue:44 → `friendlyTime` | `setFriendlyCron`→本地 cron 草稿 | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 425 | 输入间隔数量 | number input | components/cron/CronJobPanel.vue:48 → `friendlyEveryAmount` | 数量×单位秒→`form.every` | — | F | 前端状态不入工程 | 低 | 可编辑；最小 1 |
| 426 | 选择间隔单位 | select | components/cron/CronJobPanel.vue:48 → `syncFriendlyEvery` | minutes/hours/days→重算秒数 | — | F | 前端状态不入工程 | 低 | 可再选；数值被换算 |
| 427 | 输入一次性执行时间 | datetime-local | components/cron/CronJobPanel.vue:49 → `friendlyAt` | `atScheduleValueFromLocalInput`→`form.at` | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 428 | 选择 Cron 项目工作区 | select（v-for option） | components/cron/CronJobPanel.vue:60 | `form.workspaceId`；必需时保存校验 | — | F | 前端状态不入工程 | 低 | 可再选；保存才绑定 |
| 429 | 输入 cron 表达式并预览 | 输入 | components/cron/CronJobPanel.vue:85 → useCronForm.renderCronExplain | emit `cronInput`→parse/explain/nextRuns→本地预览 | — | F | 前端状态不入工程 | 低 | 可编辑；旧预览定时器取消 |
| 430 | 输入时区 | 输入 | components/cron/CronJobPanel.vue:86 | 本地 `form.tz`→保存时 payload.tz/schedule.tz | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 431 | 输入 Agent ID | 输入 | components/cron/CronJobPanel.vue:87 | 本地 `form.agentId`→保存默认 main | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 432 | 选择会话目标 | select | components/cron/CronJobPanel.vue:88 → useCronForm.onSessionTargetChange | `form.sessionTarget`→current 时补 active session key | — | F | 前端状态不入工程 | 低 | 可再选 |
| 433 | 输入目标 session key | 输入 | components/cron/CronJobPanel.vue:89 | 本地 `form.targetSessionKey`→保存时校验/映射 | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 434 | 选择唤醒方式 | select | components/cron/CronJobPanel.vue:94 | `form.wakeMode`（now/next-heartbeat） | — | F | 前端状态不入工程 | 低 | 可再选 |
| 435 | 选择投递方式 | select | components/cron/CronJobPanel.vue:105 | `form.deliveryMode`→显示对应字段 | — | F | 前端状态不入工程 | 低 | 可再选 |
| 436 | 输入投递 channel | 输入 | components/cron/CronJobPanel.vue:115 | `form.deliveryChannel` | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 437 | 输入投递接收人 | 输入 | components/cron/CronJobPanel.vue:119 | `form.deliveryTo` | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 438 | 输入投递 account ID | 输入 | components/cron/CronJobPanel.vue:123 | `form.deliveryAccount` | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 439 | 输入投递 webhook URL | url input | components/cron/CronJobPanel.vue:128 | `form.deliveryWebhookUrl` | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 440 | 输入投递 webhook token | password input | components/cron/CronJobPanel.vue:132 | `form.deliveryWebhookToken` | — | F | 前端状态不入工程 | 低 | 可编辑；不落报告 |
| 441 | 投递 best-effort 开关 | switch | components/cron/CronJobPanel.vue:136 → ControlSwitch | `form.deliveryBestEffort` | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 442 | 选择失败投递方式 | select | components/cron/CronJobPanel.vue:145 | `form.fdMode` | — | F | 前端状态不入工程 | 低 | 可再选 |
| 443 | 输入失败投递 channel | 输入 | components/cron/CronJobPanel.vue:153 | `form.fdChannel` | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 444 | 输入失败投递接收人 | 输入 | components/cron/CronJobPanel.vue:157 | `form.fdTo` | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 445 | 输入失败投递 account ID | 输入 | components/cron/CronJobPanel.vue:161 | `form.fdAccount` | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 446 | 输入失败 webhook URL | url input | components/cron/CronJobPanel.vue:165 | `form.fdWebhookUrl` | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 447 | 输入失败 webhook token | password input | components/cron/CronJobPanel.vue:169 | `form.fdWebhookToken` | — | F | 前端状态不入工程 | 低 | 可编辑；不落报告 |
| 448 | Cron 启用状态草稿 | switch | components/cron/CronJobPanel.vue:179 → ControlSwitch | `form.enabled`→保存时生效 | — | F | 前端状态不入工程 | 低 | 再点切换；保存才生效 |
| 449 | 运行时设置折叠 | `<details>` | components/cron/CronJobPanel.vue:82 | 原生 details | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 450 | 高级投递设置折叠 | `<details>` | components/cron/CronJobPanel.vue:90 | 原生 details | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 451 | 失败投递设置折叠 | `<details>` | components/cron/CronJobPanel.vue:140 | 原生 details | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 452 | 关闭 Cron 运行历史 | 按钮 | components/cron/CronRunHistory.vue:8 | emit `close` | — | F | 前端状态不入工程 | 低 | 可重开 |
| 453 | 打开 Cron 对应会话 | 按钮（v-for） | components/cron/CronRunHistory.vue:29 | emit `openChat(sessionKey)`→宿主 router | — | F | 前端状态不入工程 | 低 | 可返回 |
| 454 | 提交新任务文本 | 按钮 | components/sessions/SessionsTaskInput.vue:15 | `submit`→emit text→宿主发起任务 | 宿主 chat.send；模型无独立“用户新建会话”工具 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 新任务不可撤回；可 abort |
| 455 | Enter 提交新任务文本 | 快捷键 | components/sessions/SessionsTaskInput.vue:9 | 同上 | 同上 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 同 454 |
| 456 | 打开会话检查器 | 按钮（v-for） | components/sessions/SessionsLedger.vue:17 | emit `open(item)`→本地 drawer | — | F | 前端状态不入工程 | 低 | 可关闭 |
| 457 | 导出单会话 | 按钮（v-for） | components/sessions/SessionsLedger.vue:64 → SessionsView exportSession | `sessions.export{sessionId:item.key}`→下载 | 前端 sessions.export；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 导出文件可删除；重复导出可覆盖/新副本 |
| 458 | 删除会话记录 | 按钮（v-for） | components/sessions/SessionsLedger.vue:72 → SessionsView removeSession | 确认→`sessions.delete{keys:[key]}` | 前端 sessions.delete；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 不可恢复 |
| 459 | 打开待审批会话 | 按钮 | components/sessions/SessionsAttentionStrip.vue:26 | emit `open-approvals`→宿主打开最早阻断会话 | — | F | 前端状态不入工程 | 低 | 可返回 |
| 460 | 打开用量页 | 按钮 | components/sessions/SessionsAttentionStrip.vue:10,50 | emit `open-usage`→`/usage` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 461 | 复制 session key | 按钮 | components/sessions/SessionInspectDrawer.vue:24 | `copyKey`→`copyTextWithFallback(item.key)` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 462 | 关闭会话检查器 | 按钮/遮罩 | components/sessions/SessionInspectDrawer.vue:3,34 | emit `close` | — | F | 前端状态不入工程 | 低 | 无副作用 |
| 463 | Esc 关闭会话检查器 | 快捷键 | components/sessions/SessionInspectDrawer.vue:606 | emit `close` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 464 | 修改会话 thinking 强度 | select | components/sessions/SessionInspectDrawer.vue:58,426 → useSessions.patchReasoningSettings | `persistReasoning`→`sessions.patch{key,reasoningEffort}`；空值=null 继承 | 前端 sessions.patch；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 可再选/清为继承；失败回滚控件 |
| 465 | 修改会话上下文长度 | number input change | components/sessions/SessionInspectDrawer.vue:79,431 → 同上 | `persistReasoning`→`sessions.patch{key,contextWindow}`；空/0/非法=null | 前端 sessions.patch；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 可再改/清空继承；失败回滚 |
| 466 | 加载更早消息 | 哨兵/按钮 | components/sessions/SessionInspectDrawer.vue:126,541 → useSessionInspect.loadEarlier | `onLoadEarlier`→`chat.history{sessionKey,before,limit:20,includeCanonical:true}` | 前端 chat.history；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | cursor 去重；可继续翻页 |
| 467 | 重试历史加载 | 按钮 | components/sessions/SessionInspectDrawer.vue:127,557 → useSessionInspect.retryHistory | `onHistoryRetry`→失败 request 重试或整页 reload | 前端 chat.history；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | 幂等只读；保留滚动锚点 |
| 468 | 关闭工具结果全文 | 按钮 | components/sessions/SessionInspectDrawer.vue:158 | 本地 `resultView=null` | — | F | 前端状态不入工程 | 低 | 可重开 |
| 469 | 在 Chat 打开当前会话 | 按钮 | components/sessions/SessionInspectDrawer.vue:170 | emit `open-chat(item)`→`/chat?session=key` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 470 | 中止运行/排队会话 | 按钮 | components/sessions/SessionInspectDrawer.vue:178,585 → useSessionInspect.abortSession | 确认→`sessions.abort{key}`→emit aborted | 前端 sessions.abort；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 进程/回合不可恢复；无 aborted 时如实提示 |
| 471 | 恢复会话帧与压缩交接 | 按钮 | components/sessions/SessionInspectDrawer.vue:186,284 | `resumeSession`→`sessions.resume{key}`→toast frameCount/resumable | 前端 sessions.resume；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 中 | 可重复读取/生成恢复信息；任务是否继续需后端状态 |
| 472 | 只读回放会话 | 按钮 | components/sessions/SessionInspectDrawer.vue:192,298 | `replaySession`→`sessions.replay{key}`→toast frameCount/readOnly | 前端 sessions.replay；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | 幂等只读（按响应） |
| 473 | 编辑技能注册表查询草稿 | search input | components/skills/SkillsRegistryPanel.vue:14 | emit `update:registryQuery`→父级查询文本 | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 474 | 搜索技能注册表 | 按钮 | components/skills/SkillsRegistryPanel.vue:18 → useSkillRegistry.search | emit `search`→`skills.search{query,limit:20}` | 前端 skills.search；agent 可用 `search_skills{query,limit:20} + skill_search_community{query,source:"all",limit:20}` | A | 复用 | 低 | 幂等只读 |
| 475 | Enter 搜索技能注册表 | 快捷键 | components/skills/SkillsRegistryPanel.vue:15 | 同上 | 同上；agent 可用 `search_skills{query,limit:20} + skill_search_community{query,source:"all",limit:20}` | A | 复用 | 低 | 同 474 |
| 476 | 编辑 GitHub 技能地址草稿 | url input | components/skills/SkillsRegistryPanel.vue:31 | emit `update:githubUrl` | — | F | 前端状态不入工程 | 低 | 可编辑 |
| 477 | 从 GitHub 安装技能 | 按钮 | components/skills/SkillsRegistryPanel.vue:35 → useSkillRegistry.installGithub | emit `installGithub`→`skills.install{identifier,source}` | 前端 skills.install；agent 可用 `skill_install_community{identifier:githubUrl,source:"github"}` | A | 复用 | 高 | 下载/写入技能文件；可 uninstall |
| 478 | Enter 从 GitHub 安装技能 | 快捷键 | components/skills/SkillsRegistryPanel.vue:32 | 同上 | 同上；agent 可用 `skill_install_community{identifier:githubUrl,source:"github"}` | A | 复用 | 高 | 同 477 |
| 479 | 打开技能卡详情 | 按钮（v-for） | components/skills/SkillCard.vue:7 | emit `open(skill)`→本地 dialog | — | F | 前端状态不入工程 | 低 | 可关闭 |
| 480 | 打开已安装技能 tile | 按钮（v-for） | components/skills/SkillTile.vue:62 | emit `open` | — | F | 前端状态不入工程 | 低 | 可关闭 |
| 481 | 安装注册表技能 tile | 按钮（v-for） | components/skills/SkillTile.vue:107 → SkillsRegistryPanel emit install | emit `install`→`skills.install{identifier,source}` | 前端 skills.install；agent 可用 `skill_install_community{identifier,source,force?}` | A | 复用 | 高 | 可 uninstall；busy 防重复 |
| 482 | 技能分组折叠 | `<details>` | components/skills/SkillGroup.vue:2 | 原生 details | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 483 | 关闭技能详情 | 按钮/遮罩 | components/skills/SkillDetailDialog.vue:6,20,333 | `requestClose`→清空选择 | — | F | 前端状态不入工程 | 低 | 可重开 |
| 484 | 原生 dialog cancel 关闭技能详情 | 快捷键/原生 cancel | components/skills/SkillDetailDialog.vue:7 | `@cancel.prevent=requestClose` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 485 | 安装技能依赖 | 按钮（v-for） | components/skills/SkillDetailDialog.vue:160 → useSkillRegistry.installDeps | `installDeps(name,installId)`→`skills.deps.install{name,install_id}` | 前端 deps.install；agent 可用 `install_skill_deps{skill_name:name,install_id,confirmed:true}`；仅覆盖工具支持的 brew/node/go/uv 依赖 | A | 复用 | 高 | 包管理副作用；可重装，卸载依依赖管理器 |
| 486 | 打开技能主页 | 外链 | components/skills/SkillDetailDialog.vue:168 | `skill.homepage`→新标签页 | 模型 `browser(action=open,url)` | A | 复用 | 低 | 新页面可关闭 |
| 487 | 启用/禁用技能 | switch | components/skills/SkillDetailDialog.vue:187 → SkillsView.toggleSkill | `skills.setEnabled{name,enabled}`→刷新目录 | 前端 setEnabled；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 再写反向 enabled 可撤销 |
| 488 | 打开 YAML 技能编辑 | 按钮 | components/skills/SkillDetailDialog.vue:192 | emit `edit(skill)`→本地编辑表单 | — | F | 前端状态不入工程 | 低 | 可取消；实际 update 另计 |
| 489 | 删除已安装技能 | 按钮 | components/skills/SkillDetailDialog.vue:198 → SkillsView.uninstallSkill | 确认→`skills.uninstall{name}` | 前端 uninstall；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 文件删除不可通用撤销；可重装 |
| 490 | 自动启用技能组折叠 | `<details>` | components/skills/AutoEnabledSkills.vue:2 | 原生 details | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 491 | 禁用自动启用技能 | 按钮（v-for） | components/skills/AutoEnabledSkills.vue:21 → useSkillProposals.disableAutoEnabled | `exec.proposals.auto_enabled.disable{name}` | 前端 proposals.disable；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 可再次接受/启用（若后端允许） |
| 492 | 待审技能提案组折叠 | `<details>` | components/skills/PendingSkillProposals.vue:2 | 原生 details | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 493 | 查看技能提案 | 按钮（v-for） | components/skills/PendingSkillProposals.vue:25 → useSkillProposals.show | `exec.proposals.show{proposal_id}`→本地详情 | 前端只读 show；定义层选择动作 | F | 前端状态不入工程 | 低 | 可关闭 |
| 494 | 接受技能提案 | 按钮（v-for） | components/skills/PendingSkillProposals.vue:26 → useSkillProposals.accept | `exec.proposals.accept{proposal_id}`；特定冲突再 `force:true` | 前端 accept；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 写入技能/可能自动启用；可 disable/uninstall |
| 495 | 拒绝技能提案 | 按钮（v-for） | components/skills/PendingSkillProposals.vue:27 → useSkillProposals.reject | `exec.proposals.reject{proposal_id}` | 前端 reject；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 提案状态不可通用撤销；可重新生成 |
| 496 | 关闭提案详情 | 按钮 | components/skills/ProposalDetailPanel.vue:5 | emit `close` | — | F | 前端状态不入工程 | 低 | 可重开 |
| 497 | 技能统计过滤 | 按钮（v-for） | components/skills/SkillsStats.vue:13 | emit `select(tile.key)`→本地过滤 | — | F | 前端状态不入工程 | 低 | 再选可撤销 |
| 498 | 打开待审提案列表 | 按钮 | components/skills/SkillsStats.vue:28 | emit `showProposals`→滚动/打开提案区 | — | F | 前端状态不入工程 | 低 | 可返回 |
| 499 | 关闭宝塔凭据对话框 | 按钮/遮罩 | components/skills/BaotaCredentialsDialog.vue:9,22 | emit `close` | — | F | 前端状态不入工程 | 低 | 无副作用 |
| 500 | 保存宝塔凭据 | 表单 | components/skills/BaotaCredentialsDialog.vue:33,137 | `save`→`baota.credentials.set{base_url,username,password}` | 前端 credentials.set；模型无 | M | 有 RPC，需注册 agent 命令/适配器（凭据禁入日志） | 高 | 可覆盖/清除；密码不写回本报告 |
| 501 | 清除宝塔凭据 | 按钮 | components/skills/BaotaCredentialsDialog.vue:71,160 | `clear`→`baota.credentials.clear{}`→清空本地密码 | 前端 credentials.clear；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 清除后需重配；不可恢复旧凭据 |
| 502 | 激活运行节点卡 | 按钮（v-for） | components/fleet/RunNodeCard.vue:40 | `$emit('activate')`→宿主填充任务/路由 | — | F | 前端状态不入工程；宿主后续动作另行判定 | 低 | 由宿主决定 |
| 503 | 用量图 tokens/cost 切换 | 分段按钮 | components/usage/UsageChart.vue:9,15 | emit `update:chartMode`→本地图表模型 | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 504 | 用量图时间范围切换 | 分段按钮（v-for） | components/usage/UsageChart.vue:25 | emit `setRange(r)`→本地过滤 | — | F | 前端状态不入工程 | 低 | 再选可撤销 |
| 505 | 打开用量图对应会话 | 按钮（v-for） | components/usage/UsageChart.vue:54 | emit `openSession(sessionKey)`→宿主 router | — | F | 前端状态不入工程 | 低 | 可返回 |
| 506 | 用量表排序 | 表头点击（v-for） | components/usage/UsageSessionsTable.vue:15 | emit `sort(col.key)`→本地排序 | — | F | 前端状态不入工程 | 低 | 再点反向 |
| 507 | 打开用量表对应会话 | 链接（v-for） | components/usage/UsageSessionsTable.vue:45 | emit `openSession(row.sessionKey)`→宿主 router | — | F | 前端状态不入工程 | 低 | 可返回 |
| 508 | 展开会话模型分解 | 按钮（v-for） | components/usage/UsageSessionsTable.vue:73 | emit `toggleModelExpand(row)`→本地 expandedSessions | — | F | 前端状态不入工程 | 低 | 再点收起 |
| 509 | 拖拽桌宠并惯性落点 | 拖拽 | components/pet/DesktopPet.vue:23,616 → petPose.stepInertia | pointer→`pos`→`persistPosition`（localStorage） | — | F | 前端状态不入工程 | 低 | 可再拖回；落点持久化 |
| 510 | 轻点抚摸桌宠 | 单击 | components/pet/DesktopPet.vue:26,705 → usePetRpc.triggerAction | `reactToRegion`→`callAffectionAction('pet')`→`pet.triggerAction{action:'pet'}` | 前端 pet.triggerAction；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | 好感度不可通用撤销；失败回滚乐观值 |
| 511 | 双击抚摸/跳跃桌宠 | 双击 | components/pet/DesktopPet.vue:27,732 | `petBounce`→`callAffectionAction('pet')`→同上 | 同上 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | 同 510；affectionInFlight 防重复 |
| 512 | 打开桌宠互动菜单 | 右键 | components/pet/DesktopPet.vue:28,763 | `onContextMenu`→本地 `menuOpen` | — | F | 前端状态不入工程 | 低 | 外点可关闭 |
| 513 | 投喂桌宠 | 菜单 | components/pet/DesktopPet.vue:106,748 | `feedPet`→`callAffectionAction('feed')`→`pet.triggerAction{action:'feed'}` | 前端 pet.triggerAction；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | 好感度/能量不可通用撤销；失败回滚 |
| 514 | 桌宠跳舞 | 菜单 | components/pet/DesktopPet.vue:107,784 | `triggerAction('dance')`→本地 behavior/renderer | — | F | 前端状态不入工程 | 低 | 定时恢复 idle |
| 515 | 桌宠转圈 | 菜单 | components/pet/DesktopPet.vue:108,794 | `triggerAction('spin')`→本地 behavior/renderer | — | F | 前端状态不入工程 | 低 | 定时恢复 idle |
| 516 | 桌宠开心/庆祝 | 菜单 | components/pet/DesktopPet.vue:109,798 | `triggerAction('excited')`→本地效果 + `fireMoodAction('celebrate')`→`pet.triggerAction{action:'celebrate'}` | 前端 mood 持久化；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | 心情随时间/下次动作改变；不可精确撤销 |
| 517 | 桌宠睡觉 | 菜单 | components/pet/DesktopPet.vue:110,806 | `triggerAction('sleep')`→本地效果 + `fireMoodAction('doze')`→`pet.triggerAction{action:'doze'}` | 前端 mood 持久化；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | 可 wake/其他动作 |
| 518 | 桌宠散步 | 菜单 | components/pet/DesktopPet.vue:111,820 | `walkToRandom`→本地 `pos` 与安全区行为 | — | F | 前端状态不入工程 | 低 | 可再拖回；位置随后持久化 |
| 519 | PSI 状态面板开关 | 菜单 | components/pet/DesktopPet.vue:112,257 | `togglePsiPanel`→本地 `showPsi` | — | F | 前端状态不入工程 | 低 | 再点切换 |
| 520 | 能力卡钉住/关闭切换 | 脉冲条/菜单 | components/pet/DesktopPet.vue:60,113,1239 | `toggleCapabilityCard`→本地 `capabilityPinned/Hover` | — | F | 前端状态不入工程 | 低 | 再点/close/Esc 可撤销 |
| 521 | 关闭桌宠能力卡 | 按钮 | components/pet/PetCapabilityCard.vue:22 → DesktopPet.closeCapabilityCard | emit `close`→清空 pinned/hover | — | F | 前端状态不入工程 | 低 | 可重开 |
| 522 | 悬停打开/延迟收起能力卡 | pointer enter/leave | components/pet/DesktopPet.vue:92,1202 → PetCapabilityCard.vue:11 | `onStageEnter/Leave`→定时 `capabilityHover` | — | F | 前端状态不入工程 | 低 | 移出/close 可撤销 |
| 523 | Esc 关闭桌宠能力卡 | 全局快捷键 | components/pet/DesktopPet.vue:1259 | `onGlobalKeydown`→`closeCapabilityCard` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 524 | 侧栏抚摸桌宠 | 按钮 | components/pet/SidebarPetModule.vue:37,142 → usePetRpc | `interact`→`pet.triggerAction{action:'pet'}`→更新 status | 前端 pet.triggerAction；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 低 | 好感度不可通用撤销 |
| 525 | 切换独立桌宠悬浮窗 | 按钮 | components/pet/SidebarPetModule.vue:46 → usePetOverlay.togglePetOverlay | `toggleOverlay`→Tauri `petOverlayToggle`（或 show/hide）→写本地偏好 | Tauri 窗口；模型无 | M | 有原生命令，需注册 agent 命令/适配器 | 中 | 再点隐藏；悬浮窗可关闭 |
| 526 | 打开完整桌宠页 | 按钮 | components/pet/SidebarPetModule.vue:54 | `openFull`→`/pet` + emit navigate | — | F | 前端状态不入工程 | 低 | 可返回 |
| 527 | 能力卡指针进入/离开 | pointer enter/leave | components/pet/PetCapabilityCard.vue:11 | emit `enter/leave`→DesktopPet 定时 hover | — | F | 前端状态不入工程 | 低 | 延迟收起可撤销 |
| 528 | 数字孪生六态切换 | tab（v-for） | components/device-twin/DeviceTwinStage.vue:24,207 | `goState`→VSM transition + kinematics 联锁 | — | F | 前端状态不入工程 | 低 | 可切回；inspect 禁用 |
| 529 | 调用真实设备服务 | 按钮 | components/device-twin/DeviceTwinStage.vue:34,155 | `callDevice`→`devices.call{entity_id,action}` | 前端 devices.call；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 设备动作不可通用撤销；busy 防重入 |
| 530 | 拖拽旋转数字孪生视角 | 拖拽 | components/device-twin/scene/DeviceTwinScene.ts:290,306 | pointer→`yawGoal/pitchGoal`→frame 缓动 | — | F | 前端状态不入工程 | 低 | 可再拖回 |
| 531 | 滚轮缩放数字孪生 | 滚轮 | components/device-twin/scene/DeviceTwinScene.ts:294,336 | `handleWheel`→`distanceGoal` clamp | — | F | 前端状态不入工程 | 低 | 反向滚轮可撤销 |
| 532 | 点击选中数字孪生部件 | 画布点击 | components/device-twin/scene/DeviceTwinScene.ts:323,341 → DeviceTwinStage.handleSelect | `pickAt`→raycast partId→`scene.select` + `selectedMeta`/inspect | — | F | 前端状态不入工程 | 低 | 再选/空白可撤销 |
| 533 | 点击画布锁定 3D 漫游指针 | 画布点击 | components/island/IslandWorld3D.vue:225 → world3d/scene.ts:281 | `onCanvasClick`→`requestPointerLock` | — | F | 前端状态不入工程 | 低 | Esc 退出 pointer lock |
| 534 | WASD/方向键移动 3D 角色 | 快捷键族 | components/island/world3d/scene.ts:225,397,437 | `keys`→每帧速度/位置，岛内半径约束 | — | F | 前端状态不入工程 | 低 | 反向移动可撤销；松键停止 |
| 535 | PointerLock 鼠标视角 | 鼠标移动 | components/island/world3d/scene.ts:228,406 | `onMouseMove`→yaw/pitch clamp | — | F | 前端状态不入工程 | 低 | 反向移动可撤销 |
| 536 | E 拾取道具并派发 Agent 委托 | 快捷键 | components/island/world3d/scene.ts:397 → IslandWorld3D.handlePickup → useWorld3dBridge.flush | `pickupFocused`→`dispatchPickup`→`chat.send{message,sessionKey,clientRequestId,clientMessageId,_source}` | 前端 chat.send；模型无“用户拾取触发新回合”注册工具 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 新回合不可撤回；clientMessageId 去重，断线保留 outbox |
| 537 | 选择 3D 模型档位 | 按钮（v-for） | components/island/IslandWorld3D.vue:286 | `selectTier`→`scene.setProfile` + emit `tier-change` | — | F | 前端状态不入工程 | 低 | 可再选原档位；引擎快照可覆盖 |
| 538 | NPC 对话生成 | 按钮 | components/island/IslandWorld3D.vue:306 → world3d/agentBinding.npcReplyFor | `talkToNpc`→确定性本地 `npcLines` | — | F | 前端状态不入工程；非模型实时生成 | 低 | 幂等（同 topic/tier）；可换题 |
| 539 | Enter 触发 NPC 对话 | 快捷键 | components/island/IslandWorld3D.vue:304 | 同上 | — | F | 前端状态不入工程 | 低 | 同 538 |
| 540 | 运行时模式菜单开关 | 按钮 | components/ModeBadge.vue:159 | `toggleMenu`→本地 `open` | — | F | 前端状态不入工程 | 低 | 再点/外点/Esc 可撤销 |
| 541 | 选择 3×3 用户模式格位 | 菜单（v-for） | components/ModeBadge.vue:192 → useActiveMode.switchUserMode | `pick(key)`→`mode.switch{userMode:key}`→广播 `session.event.mode.changed` | 前端 mode.switch；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 可切回原格位；失败保留旧值 |
| 542 | 右键轮换运行时模式 | 右键 | components/ModeBadge.vue:160 → useActiveMode.switchUserMode | `cycleMode`→kind 映射 userMode→`mode.switch{userMode:next}` | 前端 mode.switch；模型无 | M | 有 RPC，需注册 agent 命令/适配器 | 高 | 循环可切回；失败保留旧值 |
| 543 | 打开智能中枢 | 菜单 | components/ModeBadge.vue:201 | `goControlCenter`→`/control-center` | — | F | 前端状态不入工程 | 低 | 可返回 |
| 544 | 外点/Esc 关闭模式菜单 | 指针/快捷键 | components/ModeBadge.vue:129,135 | `closeMenu`→本地 `open=false` | — | F | 前端状态不入工程 | 低 | 幂等 |
| 545 | 原生预览停止加载 | 按钮 | components/BrowserPreviewPanel.vue:26 | `emitAction('stop')`→`browser-action`；全仓无消费 runtime | 事件无消费者；模型无本面板命令 | M | 新增命令/接线；当前为未注册死面板 | 中 | 未接线；无实际停止语义 |
| 546 | 通用 switch Space 切换 | 原生 checkbox 快捷键 | components/ControlSwitch.vue:70,86 | 原生 Space 触发 change→`onChange`→emit `{checked}` | — | F | 前端状态不入工程 | 低 | 再按切换 |
| 547 | 矩形选区/拖放代码文本 | 鼠标拖拽 | components/workbench/CodeMirrorEditor.vue:27,166 | `rectangularSelection` + `dropCursor`→本地 selection/draft | — | F | 前端状态不入工程 | 低 | undo 可撤销 |
| 548 | 折叠/展开代码块 | 折叠槽点击 | components/workbench/CodeMirrorEditor.vue:40,165 | `foldGutter`→本地折叠状态 | — | F | 前端状态不入工程 | 低 | 再点展开 |
| 549 | 桌宠视线追踪 | 鼠标移动 | components/pet/DesktopPet.vue:1175,1296 | `onMouseMove`→`petScene.lookAt`→本地注视偏移 | — | F | 前端状态不入工程 | 低 | 移出/离开可恢复 |

### 异常与不确定项（不影响上表计数口径）

1. `BrowserPreviewPanel.vue` 的 `browser-action` 在已读全仓引用中没有消费方，属于未接线面板；071–076 与 545 因此不是“模型可调用”，而是需要新增 runtime/命令或删除死面板。当前生产浏览器提供方使用的是 `BrowserCdpPanel.vue`。
2. `MaterialSourcePicker.vue` 在已读生产组件中没有宿主引用，只 `emit("launch",payload)`，未发起 RPC 或真实生成，所以 331–332 归 F；工具虽注册，不等于当前 UI 已形成端到端生成闭环。
3. 通用 `EmptyState`、`ErrorState`、`HistoryLoadSentinel`、`CommandDeck`、`RunNodeCard` 的宿主 handler 在 views 中，按任务要求不展开 views 内部动作；上表只对定义文件中的转发意图归为 F，实际后端可寻址性标为“宿主不确定”。
4. 关闭 Workbench tab 会调用不同 provider 的 dispose；其 UI 动作归为 F，但终端/浏览器/预览租约清理分别可由 `terminal kill`、`browser close` 和后续专用租约命令承担。未把 tab 本身误报为已有模型 RPC。
5. `sandbox.terminal.resize` 是 ResizeObserver 自动触发，但源头可以是用户拖拽，因此保留为一个动作；Workbench resizer 本身仍只是 F。画布操作（数字孪生、岛屿、桌宠）均只改变本地场景，未误记为后端命令。
6. `OnboardingOverlay`、`SetupField` 位于根级而非 `components/setup/**`，按路径口径纳入，共 12 项（Onboarding 9 项 + SetupField 3 项）。若团队改用“按业务域排除 setup”，应扣除 ID 248–256 与 338–340：总数变为 537，A 42 / F 376 / M 119。
7. `SidebarConversations.vue:996` 的“项目信息”按钮没有 click handler（CSS tooltip），以及各 disabled 的静态按钮均未计数；这是有意的展示元素，不当作缺失命令。
8. 幂等/撤销仅作静态初判。涉及文件覆盖、会话删除、配置写入、进程执行、提权设置、外部安装与设备控制时，均需运行时确认、审批和后端事实复核，不能用本表替代真实回滚测试。
9. 计数复验：表内 ID 应连续 001–549，且每行恰有一个 A/F/M 分类。可用 `python -c` 解析 Markdown 行，分别统计 `| A |`、`| F |`、`| M |`，再验证三者之和等于 549；不要按旧索引或人工心算。


## 4. Agent 侧命令契约

### 4.1 稳定名字与执行器

1. **A 类**：逐行「后端 RPC/事件及参数」列中的真实工具名与 action 就是当前可核验的执行合同；接入统一 catalog 时可增加稳定别名，但不得改写成另一个私有 handler。
2. **M 类且已有 RPC**：建议沿用该 RPC 的领域名作为稳定命令名，参数以逐行所列字段为最小 schema；只有注册到 agent executor 后才能从 M 升为 A。
3. **M 类且无后端**：行内审计 ID 只是定位符，不是已存在命令。必须先定义领域命令、schema、错误码与真实执行器，再登记 catalog。
4. **F 类**：草稿与纯展示状态不伪装成后端命令；需要 agent 控制的导航、过滤、面板和偏好通过下列 UI bridge 命令表达。焦点、滚动、指针轨迹、动画帧等不开放。
5. 所有命令使用 `extra=forbid`、`command_id`、`request_key`、`expected_revision`（工程对象）与显式 `dry_run`；危险等级、幂等和撤销初判已在逐行末列给出，实施时仍需后端事实复核。

下表只有 `tools.invoke` 是已核实的现有 ACP 方法；`ui.*` 与 `workbench.*` 均为**建议新增的统一合同**，不是当前已注册能力。A 类当前真实工具名与 action 以逐行证据为准。

| 稳定命令 | 入参 schema（公共包络之外） | 风险 | 幂等 | 撤回 |
|---|---|---|---|---|
| `tools.invoke`（现有 ACP 方法） | `{name,args}`；只允许当前 ToolRegistry 已登记工具，不是任意网关 RPC | 继承目标工具 | 继承目标工具与 request key | 继承目标工具 |
| `ui.workbench.open` | `{kind,scope,payload}` | low UI | 同 scope/kind 复用 tab | 关闭新建 tab |
| `ui.workbench.activate` | `{item_id}` | low UI | 同 ID 幂等 | 激活前一 tab |
| `ui.workbench.close` | `{item_id}` | medium | 重复关闭返回同回执 | 可重建 tab；外部进程按各自语义 |
| `ui.workbench.set_expanded` | `{value:boolean}` | low UI | 同值幂等 | 设置互逆值 |
| `ui.workbench.set_width` | `{width}` | low UI | 同值幂等 | `reset` 或旧值 |
| `ui.view.navigate` | `{route}` | low UI | 同路由幂等 | 返回上一路由 |
| `ui.filter.set` | `{view,filter}` | low UI | 同值幂等 | 清空或恢复旧过滤 |
| `ui.dialog.dismiss` | `{dialog_id,owned_only:true}` | low UI | 重复关闭幂等 | 通常无需；系统审批不开放 |
| `workbench.catalog` | `{scope?}` | read | read_only | 无需 |
| `workbench.preview` | `{name,args,scope,expected_revision?}` | read/preview | 同 plan hash 返回原预演 | 无副作用 |
| `workbench.execute` | `{name,args,scope,request_key,dry_run:false,approval_token?}` | 按目标命令 | keyed/versioned/remote_non_idempotent | 按目标命令回执 |
| `workbench.status` / `cancel` / `rollback` | `{command_id 或对象 ID,expected_revision?}` | status 低；后两者按目标命令 | status 只读；cancel/rollback 需键与版本 | 不作通用撤回承诺 |

公共请求与回执、许愿主链 `wish.* / script.* / storyboard.* / shot.* / asset.* / workflow.* / film.*` 的完整 schema、错误码、超时和审批边界见 [02-wish-workbench-ia.md §3](02-wish-workbench-ia.md#3-agent-命令总线与契约)。UI bridge 必须携带 `command_id + scope + expected_ui_revision` 并返回 ack；无活动客户端时返回 `UI_CLIENT_UNAVAILABLE`，不得谎称界面已改变。

### 4.2 工具边界

- ACP `tools.invoke` 只查询注入的 `ToolRegistry`，不存在可调用任意 gateway RPC 的通用工具。
- Rust ACP、主 Orchestrator 与 Python 工具注册表是不同装配面，不会自动合并；一个 Python 工具存在不等于 Rust ACP 同会话可见，反之亦然。ACP 装配仅 `register_builtin_tools`；`kb_* / reuse_search / ssh_* / search_skills` 等证据指向主 Orchestrator 或 Python 生产面，不能写成 ACP 已暴露。
- 前端 `rpc.call`、Tauri `invoke`、REST `fetch` 与 ToolRegistry 注册是四种不同证据。只有最后一类或另一条已证实 agent executor 路径才能判 A。
- 插件/动态 MCP 工具不能仅凭「可能加载」判 A；运行实例还受可见性、权限、审批、工作区和工具补丁限制。

## Sources

- [ACP tools.invoke](../../../core/src/serve/acp/session.rs#L260-L329) 与 [ToolRegistry](../../../core/src/mcp/registry.rs#L867-L948)。
- [Rust 内建工具装配](../../../core/src/tools/builtin.rs#L140-L177) 与 [主 Orchestrator 工具装配](../../../core/src/orchestration/mod.rs#L642-L688)。
- [Python agents_list](../../../pyengine/src/opensquilla/tools/builtin/agents.py#L68-L81)、[session_search](../../../pyengine/src/opensquilla/tools/builtin/session_search.py#L34-L82)、[sessions_history](../../../pyengine/src/opensquilla/tools/builtin/sessions.py#L673-L707)。
- [Rust media 动作白名单](../../../core/src/tools/media.rs#L653-L672) 与 [media_edit rollback](../../../core/src/tools/media_edit.rs#L2207-L2262)。
- [Rust skill/kb/reuse 工具](../../../core/src/tools/skill_tools.rs)、[browser](../../../core/src/tools/builtin/browser.rs)、[fs](../../../core/src/tools/builtin/fs.rs)、[file_ops](../../../core/src/tools/builtin/file_ops.rs)、[terminal](../../../core/src/tools/terminal.rs)、[computer_use](../../../core/src/tools/computer_use.rs)、[window_manage](../../../core/src/tools/builtin/win_auto.rs)、[ssh](../../../core/src/tools/ssh.rs)。
- [Python skill tools](../../../pyengine/src/opensquilla/tools/builtin/skill_tools.py)、[cron/admin](../../../pyengine/src/opensquilla/tools/builtin/admin.py)、[生产工具注入](../../../pyengine/src/opensquilla/gateway/boot.py#L3004-L3046)。
- [02-wish-workbench-ia.md](02-wish-workbench-ia.md)：统一命令包络、许愿主链契约、自然语言基准、状态机与质量门。