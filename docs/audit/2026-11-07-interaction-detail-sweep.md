# 界面交互细节全量走查（2026-11-07）

## 1. 范围、方法与证据口径

- **路由真源**：`webui/src/router/sharedRoutes.ts`、`webRoutes.ts`、`desktopRoutes.ts`；不是只挑侧栏可见页面。
- **Web 实测**：Chromium，1440×1000，zh-Hans；当前 `webui/src` 由 Vite 提供，隔离 Rust 网关 `127.0.0.1:18911`，前端 `127.0.0.1:5174`。配置、会话、知识库与令牌均在 `E:\agent-work\interaction-detail-sweep\home\`，未写用户真实数据目录。
- **自动遍历**：57 个 Web URL（含重定向、别名与 404）逐一打开、等待真实渲染、截图、采集 H1 / 表单 / 禁用控件 / live region / 溢出 / 前 6 次 Tab 焦点，并监听 console、pageerror 与 HTTP 失败。
- **结果**：57/57 得到界面响应；本轮遍历 `console error=0`、`pageerror=0`、`HTTP 4xx/5xx=0`。这只证明首屏及所执行操作，**不等于每个后端动作都成功**。
- **逐项复现**：对状态丢失、危险操作与键盘问题再用独立浏览器上下文操作；交互问题保存前后截图与 WebM。机器可读证据：`E:\agent-work\interaction-detail-sweep\route-sweep.json`、`state-repro.json`。
- **代码复核**：对可疑点回读视图及直接子组件；代码证据与界面证据分开标注，不把“看起来像问题”写成已复现。
- **桌面边界**：`/pet-overlay`、`/task-overlay`、`/conversation-float` 是桌面平台注册的无壳窗口，不包含在上述 57 个 Web URL 中；Tauri 真机尚未启动，当前不能声称这三个窗口已通过真机走查。

严重度：**阻断主流程**＝会丢用户成果、造成不可逆破坏或使主任务无法继续；**明显摩擦**＝可继续但需重复输入、重复定位或绕路；**打磨项**＝反馈、可访问性与文案质量问题。

## 2. 已确认问题

### 阻断主流程

#### I-001 规则编辑器离开页面即丢未保存草稿

- **位置**：`webui/src/views/RulesView.vue:131-199,249`；路由 `/rules`。
- **判据**：2（状态保活）。
- **复现**：新建规则 → 填名称与正文、不保存 → 进入“任务记录” → 浏览器返回。
- **实际**：返回后编辑器回到“从左侧选择一条规则，或新建一条”，正文节点已不存在；`draft` 仅存在组件内，路由也没有 keep-alive/草稿存储。
- **证据**：`screenshots/issue-rules-route-draft-before.png`、`issue-rules-route-draft-result.png`、`videos/issue-rules-route-draft.webm`；`state-repro.json` 中 `actual=null, lost=true`。

#### I-002 工作区编辑器未保存标签可一键直接关闭，离开也会丢全部修改

- **位置**：`webui/src/views/WorkspaceEditorView.vue:60-77,163-174,348-355`；路由 `/editor`。
- **判据**：2、3（状态保活；覆盖/丢弃无确认）。
- **复现**：用 `?path=D:/Downloads/Marguerite/webui/package.json&root=D:/Downloads/Marguerite` 打开文件 → 在编辑器写入哨兵文本、不保存 → 点标签 `×`。
- **实际**：没有任何对话框，标签数从 1 变 0，未保存内容立即消失。`tabs` / `activePath` 也只保存在组件内，路由离开或刷新同样丢失。
- **证据**：`screenshots/issue-editor-dirty-close-before.png`、`issue-editor-dirty-close-result.png`、`videos/issue-editor-dirty-close.webm`；`dialogs=[]`。

#### I-003 知识页新增草稿离开即清空

- **位置**：`webui/src/views/KnowledgePagesView.vue:8-15,159-170`；路由 `/knowledge`。
- **判据**：2。
- **复现**：在“新建”填标题和正文 → 进入“任务记录” → 返回。
- **实际**：标题与正文均为空字符串；`form` 没有持久化，视图未保活。
- **证据**：`screenshots/issue-knowledge-route-draft-before.png`、`issue-knowledge-route-draft-result.png`、`videos/issue-knowledge-route-draft.webm`。

### 明显摩擦

#### I-004 MCP 新增/编辑服务器表单离开即丢失

- **位置**：`webui/src/views/McpView.vue:125-167,345-356,421-443,755-757`；路由 `/mcp`。
- **判据**：2。
- **复现**：添加服务器 → 填 name 与 command → 进入“任务记录” → 返回。
- **实际**：表单整个关闭，`formOpen=0`，已填 name 无法读取；搜索与 chip 筛选也只在组件内。
- **证据**：`screenshots/issue-mcp-route-form-before.png`、`issue-mcp-route-form-result.png`、`videos/issue-mcp-route-form.webm`。

#### I-005 任务记录筛选条件刷新后归零

- **位置**：`webui/src/views/SessionsView.vue:57-85,204-237,617-620`；路由 `/sessions`。
- **判据**：2。
- **复现**：搜索“走查筛选条件” → 选择“自动化” chip → 刷新页面。
- **实际**：搜索词由哨兵文本变为空，自动化 chip 的 `aria-pressed` 由 `true` 变为 `false`。keep-alive 只覆盖 SPA 切换，覆盖不了刷新。
- **证据**：`screenshots/issue-sessions-refresh-filter-before.png`、`issue-sessions-refresh-filter-result.png`、`videos/issue-sessions-refresh-filter.webm`。

#### I-006 项目关系图谱删除没有确认或撤销

- **位置**：`webui/src/views/GraphView.vue:76-105,263-275`；路由 `/graph`。
- **判据**：3。
- **复现路径**：分析或载入一个项目图谱 → 点“删除项目图谱”或已保存行的“删除”。
- **实际（代码确认）**：`removeProjectGraph` 直接调用 `graph.project.delete`，没有确认、快照或撤销；与规则删除的具名确认形成明显反差。本轮没有为证明这一点而额外删除真实数据，隔离环境也未预置可删图谱。
- **证据**：上述源码；`screenshots/route-graph.png` 记录操作入口。

#### I-007 图谱节点和相关实体只用鼠标可操作

- **位置**：`webui/src/views/GraphView.vue:40-53,64-66`。
- **判据**：8。
- **复现路径**：有图谱数据后，仅按 Tab 尝试选择实体或相关实体。
- **实际（代码确认）**：`<g @click>` 与 `<span @click>` 没有 `tabindex`、按钮角色或键盘事件，不能从键盘触发 `pick()`。
- **证据**：上述源码；全路由焦点采样见 `route-sweep.json`。

#### I-008 知识页读取失败没有可执行重试，全部知识页列表也没有规模控制

- **位置**：`webui/src/views/KnowledgePagesView.vue:127-137,175-185`。
- **判据**：4、9。
- **复现路径**：让 `pages.list` 失败；或知识页数量持续增长后打开“全部知识页”。
- **实际（代码确认）**：失败仅渲染 `pagesError` 文本，没有重试按钮，且 `load()` 只在挂载时调用；全部条目直接 `v-for`，没有分页或虚拟滚动。失败时清空旧列表虽能避免“错误伪装为空”，但也使旧内容无法保留。
- **证据**：上述源码；`screenshots/route-knowledge.png`。

#### I-009 多页禁用按钮只有原始 RPC 键或“按钮变灰”，缺少可行动理由

- **位置（实测例子）**：`/task` 的 `plans.analyze` / `pause` / `resume` / `abandon`，`/computer-use` 的 `desktop.launch`，`/fleet` 的 `router.decision`，`/evolve` 的 `selfevolve.cycle`，`/mcp` 的 `plugins.mcp.call`，`/editor` 的 `codeintel.search` 等。
- **判据**：5、10。
- **复现**：空数据首屏打开上述路由，查看禁用按钮的可访问名称与 `title` / `aria-describedby`。
- **实际**：`route-sweep.json` 中这些控件 `title=""`、`aria-describedby=""`、`data-disabled-reason=""`；部分名称直接是 RPC 方法键，用户不知道该填什么、缺少什么前置条件或去哪里解决。
- **证据**：`screenshots/route-task.png`、`route-computer-use.png`、`route-mcp.png`、`route-editor.png`；逐控件字段见 `route-sweep.json`。
- **并发边界**：`TaskWorkspaceView.vue`、`ComputerUseView.vue`、`EngineHealthView.vue` 等已有其他会话 WIP，本任务不在这些文件上叠加修改。

#### I-010 工作区文件树只加滚动容器，没有分页或虚拟化

- **位置**：`webui/src/views/WorkspaceEditorView.vue:35-51,288-303`。
- **判据**：9。
- **复现**：在工作区根展开含大量文件的目录（实测 `webui/`）。
- **实际**：所有 `treeEntries` 一次性渲染，长目录只能滚动；没有分页、虚拟窗口或按批加载，且 `node_modules` 等大目录会放大 DOM 与渲染成本。
- **证据**：`screenshots/route-editor.png`、`issue-editor-dirty-close-result.png`；上述源码。

### 打磨项

#### I-011 多个必填/前置条件禁用没有就地解释

- **位置**：`RulesView.vue:80-86`（名称为空时保存变灰）、`KnowledgePagesView.vue:13,21,37,105-109`、`McpView.vue:42-44,161-163`。
- **判据**：5。
- **实际（代码确认）**：部分禁用只绑定字段是否为空，没有 `title` 或关联说明；空态虽部分给出下一步，但按钮本身不说明缺哪个条件。
- **证据**：`route-sweep.json` 的 `disabledControls` 与对应路由截图。

#### I-012 桌面浮窗部分禁用控件缺少原因（源码复核，待真机确认）

- **位置**：`webui/src/views/TaskOverlayView.vue:34-41` 的“结果”按钮、`ConversationFloatView.vue:56-60` 的新建提交按钮。
- **判据**：5。
- **实际（代码确认）**：前者在没有未读结果时禁用，后者在不能创建时禁用，均没有 `title` 或关联原因说明；相对地，`PetOverlayView.vue:69-78` 的设置项已经提供 `settingsUnavailableHint`，说明同类问题不是必须接受的系统限制。
- **边界**：`ConversationFloatView.vue` 的新建按钮已补标题必填原因并通过浏览器验收；`TaskOverlayView.vue` 有他人未提交的 `onOpenResult` 修复，本任务不叠加修改。桌面三浮窗尚未做 Tauri 真机验证，不能把源码或 Chromium 模拟结论写成真机结论。

#### I-013 对话浮窗发送失败会清空草稿并留下未获接受的用户气泡

- **位置**：`webui/src/views/ConversationFloatView.vue:361-390`；桌面路由 `/conversation-float`。
- **判据**：4、10。
- **复现**：新建浮窗任务 → 输入一句消息 → 让 `chat.send` 返回可重试故障。
- **实际（修前浏览器确认）**：`draft` 在 RPC 前清空，失败后用户原文丢失；同时乐观追加的用户消息仍显示为 `done`，若只恢复草稿再重试会重复消息。
- **证据**：`logs/desktop-float-red.log`（`PASS=0 FAILED=2`，其中草稿断言收到空字符串）；`logs/desktop-float-green.log` 与 `conversation-float-send-failure-recovery.png` 记录修后结果。

## 3. 全路由覆盖表

“已实测”指该 URL 已打开并完成首屏 DOM、截图和焦点采样；不表示该页面所有后端写操作都被执行。截图均位于 `E:\agent-work\interaction-detail-sweep\screenshots\`。

| 路由 | 首屏结果 | 证据文件 | 关联问题 |
|---|---|---|---|
| `/splash` | 启动页 | `route-splash.png` | 焦点细节继续观察 |
| `/chat` | 新建任务 | `route-chat.png` | 输入框/引用面板由另一会话负责 |
| `/chat/new` | 新任务草稿 | `route-chat--new.png` | 同上 |
| `/task` | 任务工作区 | `route-task.png` | I-009 |
| `/sessions` | 任务记录 | `route-sessions.png` | I-005 |
| `/overview` | 状态总览 | `route-overview.png` | 本轮未新增确认项 |
| `/usage` | 用量 | `route-usage.png` | 禁用理由归 I-011 同类 |
| `/logs` | 日志 | `route-logs.png` | 本轮未新增确认项 |
| `/approvals` | 重定向到任务记录 | `route-approvals.png` | I-005 |
| `/agents` | 智能体 | `route-agents.png` | 本轮未新增确认项 |
| `/skills` | 技能与渠道 / 技能 | `route-skills.png` | 渠道草稿已有专门守卫 |
| `/channels` | 技能与渠道 / 渠道 | `route-channels.png` | 已有 dirty guard，不重复改 |
| `/cron` | 定时任务 | `route-cron.png` | 批量与表单 composable 有 WIP |
| `/changelog` | 更新日志 | `route-changelog.png` | 本轮未新增确认项 |
| `/health` | 重定向到总览 | `route-health.png` | — |
| `/computer-use` | 电脑操控 | `route-computer-use.png` | I-009；WIP |
| `/fleet` | 模型舰队 | `route-fleet.png` | I-009 |
| `/evolve` | 自进化 | `route-evolve.png` | I-009 |
| `/plugins` | 插件 | `route-plugins.png` | WIP，未叠加修改 |
| `/graph` | 关系图谱 | `route-graph.png` | I-006、I-007 |
| `/poker` | 德州扑克 | `route-poker.png` | 本轮未新增确认项 |
| `/games` | 内置小游戏 | `route-games.png` | 本轮未新增确认项 |
| `/brain` | 共享大脑 | `route-brain.png` | 本轮未新增确认项 |
| `/engine` | 引擎健康 | `route-engine.png` | I-009；WIP |
| `/mcp` | MCP 服务器 | `route-mcp.png` | I-004、I-009、I-011 |
| `/tools` | 工具 | `route-tools.png` | WIP，未叠加修改 |
| `/ops` | Ops 运维 | `route-ops.png` | I-011 同类 |
| `/harness` | Harness 台账 | `route-harness.png` | 本轮未新增确认项 |
| `/tactics` | 战术推演 | `route-tactics.png` | 本轮未新增确认项 |
| `/team-board` | 团队看板 | `route-team-board.png` | 本轮未新增确认项 |
| `/artifacts` | 我的文件 | `route-artifacts.png` | WIP，未叠加修改 |
| `/review` | 代码审查 | `route-review.png` | WIP，未叠加修改 |
| `/miniapp` | 小程序开发 | `route-miniapp.png` | WIP，未叠加修改 |
| `/rules` | 规则 | `route-rules.png` | I-001、I-011 |
| `/memory` | 记忆 | `route-memory.png` | 多个子面板 WIP |
| `/expert-center` | 智能体与专家中心 | `route-expert-center.png` | I-011 同类 |
| `/editor` | 内置工作区编辑器 | `route-editor.png` | I-002、I-009、I-010 |
| `/browser-cockpit` | 浏览器驾驶舱 | `route-browser-cockpit.png` | WIP，未叠加修改 |
| `/app-control` | 应用自控 | `route-app-control.png` | 本轮未新增确认项 |
| `/terminal` | 终端沙箱 | `route-terminal.png` | WIP，未叠加修改 |
| `/ssh-collab` | 企业协同 SSH | `route-ssh-collab.png` | WIP，未叠加修改 |
| `/capabilities-hub` | 能力中心 | `route-capabilities-hub.png` | 本轮未新增确认项 |
| `/control-center` | 智能中枢 | `route-control-center.png` | 本轮未新增确认项 |
| `/local-models` | 本地模型中心 | `route-local-models.png` | WIP，未叠加修改 |
| `/knowledge` | 知识页 | `route-knowledge.png` | I-003、I-008、I-011 |
| `/island` | 岛屿工作台 | `route-island.png` | 本轮未新增确认项 |
| `/island-game` | 岛屿开放世界 | `route-island-game.png` | 本轮未新增确认项 |
| `/pet` | 桌宠 | `route-pet.png` | 本轮未新增确认项 |
| `/wallpaper` | 皮肤中心 / 壁纸 | `route-wallpaper.png` | 本轮未新增确认项 |
| `/device-twin` | 设备数字孪生 | `route-device-twin.png` | WIP，未叠加修改 |
| `/settings` | 设置覆盖层 | `route-settings.png` | 多个设置面板 WIP |
| `/config` | 重定向到设置 | `route-config.png` | — |
| `/setup` | 重定向到设置自动段 | `route-setup.png` | — |
| `/models` | 重定向到本地模型 | `route-models.png` | 同 `/local-models` |
| `/capabilities` | 重定向到能力中心 | `route-capabilities.png` | — |
| `/cache` | 重定向到智能中枢 | `route-cache.png` | — |
| `/definitely-not-a-route` | 404 页面 | `route-definitely-not-a-route.png` | 有返回入口 |

## 4. 分批修复计划与记录

### 第一批：状态丢失与未保存成果（I-001～I-005）

- 规则：保存/恢复草稿与选中项；切换规则或新建时，未保存内容不得静默被覆盖。
- 工作区编辑器：保存/恢复打开标签、当前标签和未保存正文；关闭 dirty 标签前给出具名确认。
- 知识页：保存/恢复新增草稿与检索输入。
- MCP：保存/恢复新增/编辑表单、表单打开状态和筛选输入。
- 任务记录：保存/恢复搜索词和筛选 chip。
- 每项先有会失败的组件/行为用例，再写最小实现；同批定向回归、真实浏览器复测后一次提交。

状态：**已修复并通过本批定向验证**。

### 第二批：危险操作、失败恢复与键盘（I-006～I-008）

- 图谱删除具名确认，节点与相关实体键盘可达。
- 知识页读取失败保留可重试入口，并限制长列表一次性渲染。
- 每批仍保持 3～5 项，不顺手重构无关代码。

状态：**已修复并通过本批定向验证**。

### 第三批：禁用理由与列表规模（I-009～I-011）

- 优先处理无 WIP 的 MCP、规则、知识页、工作区编辑器；WIP 文件只登记，不制造合并冲突。
- 对禁用原因采用就地说明或可访问描述；原始 RPC 键不作为唯一用户指令。
- 文件树长列表采用现有仓库模式做最小规模控制，并先用失败用例钉住。

状态：**已修复并通过本批定向验证**。

### 第四批：桌面浮窗失败恢复（I-012～I-013）

- 对话浮窗：空标题禁用原因；发送未获后端接受时恢复草稿并撤回乐观用户气泡。
- 宠物/任务浮窗：只跑既有定向回归，不为凑批次制造修改；TaskOverlay 的他人 WIP 保持不动。

状态：**对话浮窗已修复并通过定向验证；TaskOverlay 保留工作线边界，Tauri 真机未覆盖**。

## 5. 验证记录

每批记录改动界面、判据编号、失败用例的改前红证据、改后绿证据与真实浏览器复测；未完成项不写“已修复”。

### 第一批验证

| 界面 | 判据 | 修复与实测结果 |
|---|---|---|
| 规则 `/rules` | 2 | 会话级保存/恢复选中项与草稿；dirty 草稿不会被刷新覆盖，切换/新建需确认。返回后正文恢复。 |
| 工作区编辑器 `/editor` | 2、3 | 恢复标签、当前标签、目录与未保存正文；关闭 dirty 标签出现含文件名的确认，取消后标签数仍为 1、正文不变。 |
| 知识页 `/knowledge` | 2 | 新增草稿、普通检索、混合检索与导入路径输入均可恢复。 |
| MCP `/mcp` | 2 | 表单开关、编辑对象、普通字段、搜索与筛选可恢复；路由 KeepAlive 保留内存中的 env。 |
| 任务记录 `/sessions` | 2 | 刷新后搜索词和 chip 选中状态保留。 |

- **改前红**：`logs/batch1-red.log`，`PASS=0 FAILED=6`，六项分别命中草稿未恢复、无关闭确认和筛选归零。
- **安全反例改前红**：`logs/batch1-secret-red.log`，`PASS=0 FAILED=1`；MCP env 在刷新后被错误恢复。修后普通字段仍恢复，env 仅随 KeepAlive 内存跨页，`sessionStorage` 不含哨兵密钥。
- **改后绿**：`logs/batch1-green-final.log`，`PASS=7 FAILED=0 UNVERIFIED=0`，Playwright 真实 Chromium、真实隔离网关。
- **类型与架构**：`logs/batch1-typecheck-final.log`，`npm run typecheck` 退出码 0。
- **相关既有回归**：`logs/batch1-unit-final.log`，3 个文件、10 个用例全部通过（sharedRoutes 8、WorkspaceEditor focus 1、Sessions deletion 1）。
- **修后界面证据**：`after-evidence.json` 与 `screenshots/fixed-{rules-draft,knowledge-draft,editor-dirty-close-cancelled,sessions-filter,mcp-form}.png`；编辑器确认文本为“package.json: 有尚未保存的编辑，现在关闭将丢失它们。”。
- **格式**：本批目标文件 `git diff --check` 退出码 0。
- **尚未覆盖**：本批不是全量 Web 单测，也不是仓库 `--clean --all` 完成声明；全量门禁在最终验证阶段执行并单独记录。

### 第二批验证

| 界面 | 判据 | 修复与实测结果 |
|---|---|---|
| 图谱 `/graph` | 3 | 当前图谱和已保存行的删除都先经全局 ConfirmModal；正文含项目路径，取消后 `graph.project.delete` 调用数为 0、图谱仍在。 |
| 图谱 `/graph` | 8 | SVG 节点具备按钮角色、Tab 焦点、Enter/Space 与焦点样式；相关实体改为原生按钮，键盘可选中 Alpha→Beta。 |
| 知识页 `/knowledge` | 4 | `pages.list` 失败改用 ErrorState；真实 Chromium 中第一次故障、点重试后第二次成功，旧错误消失。 |
| 知识页 `/knowledge` | 9 | 全部知识页首屏最多 20 条，按需“加载更多”；25 条夹具从 20→25，末尾不再显示加载按钮。 |

- **改前红**：`logs/batch2-red.log`，2 个文件、4 个用例全部失败，分别命中无删除确认、节点无键盘角色、无重试、25 条一次性渲染。
- **组件改后绿**：`logs/batch2-green-final.log`，2 个文件、4 个用例全部通过。
- **真实 Chromium**：`logs/batch2-e2e-evidence.log`，`PASS=2 FAILED=0 UNVERIFIED=0`；WebSocket 故障注入用于确定性复现，页面仍运行当前 Vue 源码。
- **跨批回归**：`logs/batch2-combined-e2e.log`，第一批与第二批合计 `PASS=9 FAILED=0 UNVERIFIED=0`。
- **修后截图**：`webui/test-results/interaction-recovery-graph-*/graph-after-cancel.png`、`interaction-recovery-knowl-*/knowledge-after-pagination.png`。
- **类型门禁边界**：本批新增 TS 错误已修复；最终 `npm run typecheck` 仍被其他在途聊天改动的 `chat.effort.alwaysThinking` / `chat.effort.unsupportedLevel` 缺失键阻断。单独 `vue-tsc --noEmit` 剩 `AssistantMessage.route-feedback.test.ts` 与 `useChatSend.attachments.test.ts` 两处聊天工作线错误，本批文件没有剩余报错。证据：`logs/batch2-typecheck-final.log`、`batch2-vue-tsc.log`。
- **提交状态**：与第一批相同，提交一致性审计的其他工作线未跟踪引用目标尚未收口；未绕 hook，未将他人 WIP 混入提交。

### 第三批验证

| 界面 | 判据 | 修复与实测结果 |
|---|---|---|
| MCP `/mcp` | 5、10 | 无服务器时“全部探测”指向添加入口；插件调用缺名称/工具名时给出必填原因，不再只有 RPC 方法名。 |
| 规则 `/rules` | 5 | 名称为空时保存按钮直接说明必填原因。 |
| 知识页 `/knowledge` | 5 | 新增标题、检索词、混合检索词、导入路径与不支持能力均解释禁用原因。 |
| Ops `/ops` | 5 | 文件、日志、进程三组输入和按钮在未选主机时说明前置条件；路径/进程名为空也有对应提示。 |
| 工作区编辑器 `/editor` | 5、8、9 | 保存/上级/检索说明禁用原因；120 项目录按 50→100→120 分批渲染；标签激活与关闭拆成独立按钮，Enter 关闭 dirty 标签会先确认，取消后正文保留。 |

- **改前红**：`logs/batch3-red.log`，`PASS=0 FAILED=5`，五项全部命中目标缺陷。
- **修中根因**：第一轮编辑器打开失败截图显示 `t is not a function`；原因是 `v-for="t in tabs"` 与新加 `t('workbench.closeItem')` 变量遮蔽。仅将循环变量改为 `tab`，未改文件接口或其他逻辑；`logs/batch3-editor-green.log` 随后两项均通过。
- **改后绿**：`logs/batch3-green-final.log`，`PASS=5 FAILED=0 UNVERIFIED=0`。
- **相关单测**：`logs/batch3-combined-unit.log`，5 个文件、14 个用例全部通过。
- **修后截图**：`webui/test-results/interaction-clarity-editor-*/editor-after-120-entries.png`。
- **类型门禁边界**：架构守卫全部通过；`vue-tsc` 仍被其他在途 `AssistantMessage.vue` 两处及 `AssistantMessage.route-feedback.test.ts` 一处 `effortNotice` 类型漂移阻断，本批文件没有剩余报错。证据：`logs/batch3-typecheck.log`。
- **提交状态**：与前三批共用文件按批次保留 staged/unstaged 差异；引用闭包未收口前不强行提交、不绕 hook。

### 第四批验证

| 界面 | 判据 | 修复与实测结果 |
|---|---|---|
| 对话浮窗 `/conversation-float` | 4、5、10 | 空标题显示“Title is required…”；`chat.send` 故障后草稿原文恢复，未获接受的乐观用户气泡被撤回，不会留下假成功或重试重复。 |
| 宠物浮窗 `/pet-overlay` | 5、8 | 未改产品代码；既有 menu/telemetry/drag/usePetOverlay 回归通过，设置项禁用原因已有覆盖。 |
| 任务浮窗 `/task-overlay` | 3、8 | 未改产品代码；既有 10 条交互回归通过，他人 `onOpenResult` WIP 未触碰。 |

- **改前红**：`logs/desktop-float-red.log`，`PASS=0 FAILED=2`；必填说明为空，发送失败后的草稿为空。
- **改后绿**：`logs/desktop-float-green.log`，`PASS=2 FAILED=0 UNVERIFIED=0`。
- **三浮窗既有单测**：`logs/desktop-overlay-unit.log`，5 个文件、30 个用例全部通过。
- **四批合并回归**：`logs/all-interaction-e2e.log`，`PASS=16 FAILED=0 UNVERIFIED=0`。
- **修后截图**：`webui/test-results/desktop-conversation-float-*/conversation-float-send-failure-recovery.png`，可见错误条、空白消息区和恢复后的原文。
- **验证边界**：对话浮窗使用桌面平台注入 + 真实 Chromium 路由，不是 Tauri 真机；宠物/任务浮窗是组件单测。未获得 `marguerite-gui.exe`，所以没有声称桌面真机通过。
- **类型门禁边界**：架构守卫通过；`vue-tsc` 仍有其他工作线 4 个错误（`effortNotice` 三处、`ChatContextAutoStatus.vue` 缺失一处），本批文件没有剩余报错。证据：`logs/desktop-float-typecheck.log`。

### 全量闸门与未完成边界

- 已实际运行 `bash scripts/verify.sh --clean --all`，日志：`logs/verify-clean-all.log`，退出码 **1**，汇总 **26 PASS / 8 FAIL / 14 NOT_RUN**。
- 阶段A当次仍有 **8 个唯一未跟踪引用目标**（其他 Harness/Model/聊天/Workbench 工作线），所以 core、pyengine、完整 Web 单测、GUI 与 workspace 构建共 14 项均为 **NOT_RUN**，不计入通过，也没有执行 Cargo clean/编译。
- 静态失败项：提交一致性、硬编码、接线审计、门禁强度、设计权威棘轮、断言强度、假数据守卫等；日志检索未发现本任务修改/新增文件。单独 `npm run typecheck` 的 4 个错误也全部位于其他聊天工作线。
- 因上述阻塞，**不声称仓库全量完成或全量通过**。本任务只确认四批定向修复与 **16/16 浏览器行为、14/14 相关单测、30/30 浮窗既有单测**。
- 各批提交同样被提交一致性闭包阻塞；未使用 `--no-verify`，未提交或回滚他人 WIP。
