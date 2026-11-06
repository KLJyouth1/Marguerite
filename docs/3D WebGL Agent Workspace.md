# 3D WebGL Agent Workspace

> **Workspace:** d:\Downloads\Marguerite

---

**User**

Based on the existing project code and inspired by the WebGL 3D game "Our Island" with its architectural, lighting, and interactive elements, develop and upgrade a comprehensive visual intelligent agent workspace. This transformation should include:

1. Integration of 3D visualization components inspired by the game's architectural design principles
2. Implementation of dynamic lighting effects similar to those in "Our Island" to enhance visual depth and user experience
3. Development of intuitive interactive mechanisms modeled after the game's user interface
4. Complete overhaul of the existing workbench to incorporate these 3D elements while maintaining core functionality
5. Creation of a cohesive visual style that aligns with the aesthetic of "Our Island"
6. Optimization of performance to ensure smooth rendering and interaction within the 3D environment
7. Development of intelligent agent visualization features that clearly demonstrate agent behaviors and decision-making processes within the 3D workspace
8. Implementation of user-friendly controls for navigating and interacting with the 3D environment
9. Integration of existing project codebase with new WebGL components while maintaining code integrity
10. Testing and refinement of all visual and interactive elements to ensure a seamless user experience`https://github.com/guzhenan/dsh-worktable``https://github.com/Aisland-SJL/dsh-usage``https://github.com/Aisland-SJL/dsh-reminder``https://github.com/Aisland-SJL``https://github.com/Aisland-SJL/dsh-worktable``https://github.com/Iwctwbh/dsh-flowglass``https://github.com/dsh-market/dsh-market``https://github.com/Tasihi89/dsh-talk-map``https://github.com/bowenliang123/dsh-context``https://github.com/Devin-AXIS/deepseek-design``https://github.com/zai-org/ZCode``https://github.com/deepseek-ai/deepseek-harness`结合以上项目的代码并结合WebGL 3D游戏《我们的岛》，含建筑、光照、交互等为灵感做一个可视化的智能体运行工作空间，改造开发升级整个工作台

**Assistant**

我先快速了解现有项目结构和相关记忆上下文。

项目结构较大。我先深入探索 workbench 核心模块与现有 3D/宠物组件。

架构已清晰一部分。我并行做两件事：启动一个探索代理摸清「智能体运行事件如何流入前端」，同时我自己看依赖与已有 3D 模块。

I'll research the codebase systematically. Let me start with parallel exploration.

Now let me dig into the core files in parallel.

Now let me examine types, stores, plan/subagent state, theme, and pet files.

Let me read the chat state layer, plans, run status, layout, and pet files.

Now let me read the core chat stream state, App layout, plan types, and pet files.

Let me examine session run status, layout/views, pet components, theme, and test config.

以下调研已覆盖 8 个问题的全部要点，结论完整、可直接作为 3D 工作空间的数据接入依据。所有路径为绝对路径。

## 1. 智能体运行事件的接收
- WebSocket RPC 客户端：`d:\Downloads\Marguerite\webui\src\lib\rpc.ts`（`RpcClient`，`_ws: WebSocket` L148；`connect` L177；`on()` L373；事件分发 L590-596）。协议为 JSON 帧 `type:'req'|'res'|'event'`，握手 `connect.challenge`→`connect`→hello（含 `protocol`/`policy`）。支持通配 `'*'` 及内部通道 `_state`/`_gap`/`_hello`。
- 事件名→处理函数映射：`d:\Downloads\Marguerite\webui\src\composables\chat\useChatRpcSubscriptions.ts`（L62-98）；处理实现：`...\composables\chat\useChatRpcEventHandlers.ts`。
- 事件类型（字符串常量，非 TS enum）：`session.event.text_delta / tool_use_start / tool_use_delta / tool_result / artifact / state_change / run_heartbeat / compaction / warning / input_disposition / cron_result / subagent_completion / router_decision / ensemble_progress / router_control_replay / artifact_updated`，`session.epoch_changed`、`sessions.changed`，`task.queued / task.running`，`session.event.task_group.waiting|synthesizing|done|failed`，`artifact.updated`；计划类另有 `session.event.collaboration_mode / plan_revision / plan_run / progress / artifact.progress`。
- 序列/身份守卫：`...\src\utils\chat\streamEvents.ts`（`acceptStreamSeq` L62、`isCurrentTaskPayload` L46、`sessionChangeIsTerminal` L92）。

## 2. 工具调用运行时数据
- 类型：`d:\Downloads\Marguerite\webui\src\types\chat.ts` — `ChatToolCall` L115（`toolId,name,isRunning,status:''|'success'|'error',isError,result,isOpen`），`ChatToolCallGroup` L145。
- 持有者：`...\composables\chat\useChatStream.ts` — `streamToolCalls` L113、`toolTimes: Map<id,{startedAt,endedAt}>` L134、`streamActivity` L129、`isStreaming` L109；向外暴露 `toolCalls` L210。
- 载荷：`...\types\rpc.ts` `ToolUsePayload` L329（含服务端 `started_at` 用于耗时）、`ToolDeltaPayload` L350、`ToolResultPayload` L355（`is_error`/`execution_status`）。渲染折叠见 `...\utils\chat\segmentsToTimelineItems.ts`、`...\composables\chat\useChatTurnLog.ts`。

## 3. 子代理 / 团队 / 计划状态
- 计划：`...\composables\chat\useChatPlans.ts`（`currentPlan/activePlanRun/runTiming/activeStepKind/artifactProgress/collaboration`；订阅 L399-414）；类型 `...\types\plans.ts`：`PlanRevisionSnapshot` L9、`PlanRunStatus` L28、`StepProgressPayload` L52、`PlanRunTiming` L71、`PlanRunSnapshot` L119（含 `currentStepId/activeTaskId/status`）。UI：`...\components\chat\PlanRunRibbon.vue`、`...\components\workbench\GoalPanel.vue`。
- 子代理：`...\types\rpc.ts` `SubagentCompletionPayload` L299（`parent_session_key/child_session_key/status`）；无独立 store，经 `handleRpcSubagentCompletion` 落为聊天来源行。
- 团队/融合（ensemble）：`EnsembleProgressPayload` L713（`event_type: proposer_start|finish|aggregator_*`）、`RouterDecisionPayload` L697（`strategy: Solo Agent / MAX Dual-Leader / Expert Team / Cluster`）；`MODE_KINDS` 含 `ensemble`（`stores/activeMode.ts` L37）。无独立 store，元数据挂在 `ChatMessageMeta.ensemble`（types/chat.ts L499）。

## 4. 会话级统一活动状态
- `...\types\chat.ts` `ChatRunStatusState` L186（`idle|queued|running|approval_pending|interrupted|failed|timeout|cancelled`）、`ChatRunStatus` L242（`{status,label,task}`）、`ChatRunStatusSource` L248。
- 单一状态源：`...\views\chat\useChatViewState.ts` `runStatus` ref L131，配合 `isStreaming`（useChatStream L109）；归一化在 `...\composables\useSessions.ts`（`sessionRunStatus/sessionVisualStatus` L142-152）。停滞看门狗：`...\composables\chat\useChatStallWatchdog.ts`。

## 5. Three.js 现状
- 版本：`webui\package.json` `three ^0.185.1` L36、`@types/three ^0.185.4` L29。
- `...\src\components\pet\`：`Pet3D.ts`（THREE 场景/渲染器，`Pet3DOptions`、`parts` 骨骼网格）、`petPose.ts`（`PoseInput`/`Pose`/`computePose`）、`petContract.ts`（`PET_MOOD_3D`/`moodMap`/`PET_CAPABILITIES`/`PetRuntimeInfo`）、`petSpec.ts`（`PetModelSpec`/`DEFAULT_PET_SPEC`/`ELF_SPECS`/`getPetModelSpec`）、`detectPetRuntime.ts`（`detectWebGL`/`detectPetRuntime`）；另有 `skins.ts`、`petBrain.ts`、`petPsi.ts`、`catArt.ts`。
- 挂载：`DesktopPet.vue`（`initPet3D` L505、`new Pet3D` L523，挂于 `App.vue` L300 桌面桌宠）；`views\PetView.vue`（`new Pet3D` L397，路由 `/pet`）；`views\PetOverlayView.vue`。

## 6. 路由与主框架
- 路由表：`...\src\router\index.ts`（聚合 `router\sharedRoutes.ts`、`webRoutes.ts`、`desktopRoutes.ts`）。Chat 路由 `/chat`、`/chat/new`（sharedRoutes L55/57）。
- 主布局 Shell = `...\src\App.vue`：左侧 `<nav.sidebar>` + `.app-workspace > main#content(AppRouterView)`（L281-290）+ `AppWorkbench`（L291）+ `DesktopPet`（L300）。
- 工作台宿主：`...\components\workbench\WorkbenchHost.vue`（面板/tab/原生 surface），由 `...\components\workbench\AppWorkbench.vue` 包装；仅经 App.vue L291 全局挂载，`route-active=isChatRoute`。Store/注册：`...\workbench\store.ts`、`registry.ts`、`types.ts`、`layout.ts`。

## 7. 主题系统
- CSS 变量：`...\src\assets\base.css`、`...\assets\foundation.css`；多主题 `...\src\themes\{dark,light,ink,vapor,terminal,synthwave,miami,ember,arctic,crt-green}\tokens.css`（如 `themes\dark\tokens.css` L17 起 `--bg/--bg-surface/--text/--accent/--ok/--warn/--danger/--queued`）。注册与切换：`themes\registry.ts`、`themes\apply.ts`、`themes\tokens.ts`、`themes\types.ts`；Store：`stores\app.ts`（`theme/resolvedTheme`，写 `data-theme` L127）。

## 8. 测试约定
- `webui\package.json` scripts：`test:unit = vitest run`、`test:unit:watch`、`test:e2e = playwright test`、`typecheck = check:architecture && vue-tsc`（L17-22）。
- 配置：`webui\vite.config.ts` L76-87，`environment:'node'`、`include:['src/**/*.{test,spec}.ts']`、`testTimeout:15000`。命名 `*.test.ts`/`*.spec.ts`，与源码同目录；未使用 `@vue/test-utils`（依赖中无），单测为纯 TS，e2e 用 Playwright（`@playwright/test`）。

补充提示：3D 工作空间可直接复用的数据入口为 `useChatStream`（工具/流）、`useChatPlans`（计划/时序）、`useChatViewState.runStatus`（会话态）与 `useChatRpcSubscriptions`（事件全集），渲染层可参考 `Pet3D.ts` 的 THREE 初始化与 WebGL 降级模式。

数据入口已摸清。现在读取现有 3D 基础设施（Three.js 初始化与降级模式），并顺手确认参考仓库可达性。

现有 3D 基建与降级模式已掌握。我并行推进：续用探索代理确认「独立视图如何订阅会话事件 + 侧边栏导航注册方式」，同时核验参考仓库。

以下为只读调研结论，已覆盖 4 问全部要点，路径均为绝对路径。

## 1. RPC 客户端获取与订阅
- 全局单例是 Pinia store：`d:\Downloads\Marguerite\webui\src\stores\rpc.ts` — `useRpcStore`（L78），`client: Ref<RpcClient|null>`（L79），`init()` 内 `new RpcClient()`（L106），导出 `call()`（L184）、`on(event,handler): ()=>void`（L200，未连接时返回空退订）。底层实现 `...\src\lib\rpc.ts`（`RpcClient.on` L373、事件分发 L590-596）。
- 便捷 composable：`...\src\composables\useRpc.ts` — `useRpcEvent(event, handler)`（L27，onMounted 订阅 / onUnmounted 退订）；`useRpcCall(method, params)`（L62）。
- 非聊天视图最小用法（等价于 ChatView L1033/L2965 的做法）：
```ts
const rpc = useRpcStore()
const off = rpc.on('session.event.tool_use_start', (payload) => { /* ... */ })
onUnmounted(off)
```
  事件名全集在 `...\composables\chat\useChatRpcSubscriptions.ts` L62-98（`session.event.*`、`task.*`、`sessions.changed` 等）；新视图可直接 `rpc.on('session.event.*')` 或复用该 composable。

## 2. 活跃会话 id 与运行状态
- 无 sessions store。活跃会话 = 路由查询参数：`...\src\App.vue` L608 `currentSessionKey = computed(() => ($route.query.session as string) || '')`。
- 会话列表/运行状态：`...\src\composables\useSessions.ts` — `useSessions()`（L775），`normalizeRunStatus`（L89）、`sessionRunStatus`（L138）、`sessionVisualStatus`（L149）返回 `idle|queued|running|failed|timeout|cancelled|interrupted` 及 `runStatus` 字段。
- 订阅源：`...\src\composables\useSessionListSubscription.ts`（L32；订阅 `sessions.changed` / `task.queued|running|failed|cancelled|timeout|succeeded`，L95-118），在 App.vue L1420 以 shell 级（跨路由存活）挂载。
- 可用性：`useSessions`/`useSessionListSubscription` 可在任意视图复用且是全局初始化的（非 chat 专属），无必须进 ChatView 的前置。注意 `ChatRunStatus`（`...\src\views\chat\useChatViewState.ts` L131）与 `stores\activeMode.ts` 分别属 chat 视图态与模式态，不是会话态。

## 3. 路由注册与导航/i18n
- 路由示例（`...\src\router\sharedRoutes.ts` L63）：
```ts
{ path: '/task', name: 'task', component: TaskWorkspaceView,
  meta: { title: 'Task', titleKey: 'task.title', group: 'Work', icon: 'listChecks',
          nav: 'primary', navOrder: 35, navLabelKey: 'task.title', platforms: ['web','desktop'] } }
```
  在文件顶部加 `const IslandView = () => import('@/views/IslandView.vue')`（L5-34 风格），再把条目加入 `sharedRoutes` 数组。
- 侧边栏项由 route meta 派生：`...\src\router\nav.ts` — `getNavigationItems`（L105）、`getWorkNavigationSection`（L121，取 `nav:'primary'` 且 `group:'Work'`）、`getGroupedNavigation`（L139，按 `group` 分桶、`navOrder` 排序）；经 `...\src\app\useNavigation.ts`（L32）暴露 `workNav/groupedNav`，App.vue L498 消费。**加导航只需在路由 meta 写 `nav/navOrder/group/icon`**，无需改 App.vue。
- 标题解析顺序：`navLabelKey` → `nav.<route.name>` → `meta.title`（nav.ts L90-103）。
- i18n 字典：`...\src\locales\{en,zh-Hans,ja,fr,de,es}.json`（`en` 预打包，其余懒加载），入口 `...\src\i18n\index.ts`（`SUPPORTED_LOCALES` L11，导出 `t` L34）。新增键建议放 `nav` 对象下（`zh-Hans.json` L247 起），并在 routes 用 `navLabelKey` 指向它。

## 4. 架构守卫硬约束
- `...\webui\scripts\check-architecture.mjs`：①`window.opensquillaDesktop` 仅限 `src/platform/*`（L13-19）；②禁 `activeProfile/cloudUrl/getDesktopRpcConnection/desktop:rpc-connection`（L20-25）；③`useChatTurnLog`/`turnParity`/`foldTurn` 只可在 `src/composables/chat/` 或 `views/ChatView.vue` 引用（L38-70）——新 island 视图**不要**导入这些。
- `...\scripts\check-webui-colors.mjs`：src 下任何 `.vue/.css` **禁止裸 hex/rgb()/hsl() 颜色字面量**（L78、L122），须用语义 token 或 `color-mix(in srgb, var(--token) …)`；豁免文件 `assets/base.css`、`assets/foundation.css`、`themes/*/tokens.css`、`themes/*/skin.css`（L25-35）；`<script>` 内 TS 数据色常量（如 Three.js `accent:'#..'`）放行（L53-75，含 `accent_hex` 模式，利好画布取色）；禁裸未定义 `var(--语义token)`（L139-156）；每主题 WCAG 对比度下限（L253-266）；`*-fill` 不得用作 `color:`（L303）。
- `...\scripts\check-webui-motion.mjs`：`<style>` 内禁裸时长字面量（0 除外）与裸 `ease/ease-in/out/in-out`，须用 `var(--dur-fast|base|enter|pulse)` 与 `var(--ease-standard|out|in|spring)`；含 `linear/infinite` 的行整体豁免；一次性豁免用 `/* motion-allow: 原因 */`（L52、L80）。
- `...\scripts\check-webui-radius.mjs`：`border-radius` 须用 `--radius-*`；仅允许 `0/0px/50%/inherit/999px/9999px`；豁免用 `/* radius-allow: 原因 */`（L27-31、L59）。
- `package.json` L13 还含 `check-theme-contract/-scope`、`check-cross-surface-tokens`、`check-i18n` 等，新增视图文案需补齐 i18n 键。

### themes/dark/tokens.css 可用变量（L12-72）
- 背景/表面：`--bg, --bg-surface, --bg-surface-2, --bg-elevated, --bg-hover`
- 文字：`--text, --text-muted, --text-dim`
- 边框：`--border, --border-strong, --border-focus, --card, --hairline`
- 气泡：`--msg-bubble`
- 强调：`--accent, --accent-hover, --accent-deep, --accent-secondary, --accent-secondary-hover, --accent-secondary-fill, --accent-secondary-deep, --accent-secondary-surface, --accent-foreground`
- 状态谱：`--ok, --warn, --warn-fill, --danger, --info, --queued`
- 语法（代码块）：`--syntax-comment/-keyword/-string/-literal/-title/-attr`
- 运动/圆角 token 定义在 `...\src\assets\base.css`（`--dur-*`、`--ease-*`、`--radius-none/xs/sm/md/lg/xl/2xl/full` 与语义别名 `--radius-control/card/panel/modal/pill`）。

提示：Three.js 画布颜色需从 CSS 变量运行期读取（`getComputedStyle(document.documentElement).getPropertyValue('--accent')`）或在 TS 数据层用常量（守卫对 `accent:'#…'` 放行），勿在 `<style>` 写裸色值。

参考仓库确认为 DeepSeek Harness 插件生态（浮岛式 dock、玻璃面板、热力图等视觉语言）。现在核对守卫脚本与路由注册细节，然后开工。

开工前先核验三个样式守卫的确切规则与可用图标名，避免质量门禁失败。

守卫规则已明确（`.ts` 文件的 3D 调色板数据合法；`.vue` 样式只能用语义 token）。现在核对事件载荷类型，这是数据接入的准确前提。

规则与数据契约都已确认。建立任务清单并补齐最后两处细节。

信息齐全，开始实现。先落契约与规格层（单一事实源 + 数据驱动模型规格）。

现在实现世界观层：运行时快照 → 岛屿实体（确定性布局），以及纯函数模拟层（昼夜/光照/波动/相机数学）。

布局需要更宽松的岛域与分区半径（避免建筑互相穿插）。修正规格、契约与布局函数。

Now the tests for the world and simulation layers.

两处失败：灯塔校验按整宽而非半宽计算，以及昼夜过渡斜率略陡。修正为更柔和的 smoothstep 曲线与几何正确的半宽校验。

纯逻辑层 51 项测试全绿。继续运行时探测与数据接入。

数据载荷已确认（计划事件携带 `steps[].status`）。现在实现可测的事件归约器与订阅 composable。

发现一个真实缺陷：工具 upsert 在「已存在」分支返回了对象而非数组（vitest 不做类型检查才漏到运行时）。改为统一走 `upsertBy`。

纯逻辑层 76 项测试全绿。现在写 3D 几何构建器（数据驱动、材质复用、发光件可动画）。

建筑位置必须与同类实体数量无关（否则新增一个建筑会让其它建筑瞬移）。改为固定角步长的稳定布局。

现在写 3D 渲染器（光照昼夜、相机交互、拾取、性能档、可见性暂停、投影标签）。

修正类型错误（无用的参数/字段与 MeshToonMaterial 不支持的 flatShading）。

PowerShell 把替换串里的 `$1` 当变量吃掉了，导致 6 处 `solid()` 丢参。逐一修复。

类型检查零错误、77 项单测全绿。现在写视图层（画布 + HUD + 2D 诚实降级）。

视图需要几处修正（规格选择器、状态文案、悬停联动）。重写为最终版本。

路由与 i18n 收尾。先看字典结构与 nav 段落。

现在插入六语言字典与路由注册。

Now the full quality gate: typecheck (all guards + vue-tsc), full unit test suite, and production build.

趁构建在后台跑，我确认开发服务器状态，为运行时验证做准备。

主 rail 顺序守卫被新路由触发（这是有意的产品决策，需同步更新守卫）。同时确认构建产物。

路由基址为 `/control`（开发地址 `http://localhost:5173/control/island`）。启动 Vite 开发服务器做真机验证。

开发服务器已就绪，全量单测通过。现在用 Playwright 做真实浏览器验证。

3D 场景正常渲染（含夜灯、标签、HUD、选中交互）。从截图发现三处需打磨：夜海水过黑、云过大过近、默认机位略近。修正后做含全部建筑类型的完整验证。

画面已具备《我们的岛》风格。两处打磨：工坊环半径加大（当前与主堡过近）、道路更清晰。

灯塔光束因旋转顺序错误被抬到了高空（夜图里不可见），另外云在夜里仍是白色、点光过曝。修正这三处。

正午画面达标（木质小径、灯塔、工坊环、栈桥、水车都清晰可辨）。现在把岛屿接入既有工作台面板体系，完成「改造整个工作台」这一环。

现在实现岛屿面板（`island` workbench kind）：面板组件、item 工厂、provider 注册，并在 AppWorkbench 接入。



重叠守卫抓到真实回归：灯塔方位随 quayAngle 漂移后会压到哨所。改为固定方位（落在两个哨所槽位正中，与码头方位解耦）。

全绿。启动最终全量门禁（类型检查 + 全量单测 + 生产构建），同时准备面板验证。

面板紧凑形态成立。但窄窗格下机位过近（横向视野不足），按宽度补偿 FOV 让岛屿完整入画。

类型错误：光束枢轴是 Group 而非 Mesh。修正类型后重跑门禁。

已交付「岛屿工作空间」——把智能体运行变成一座可看的岛，并接入现有工作台。

## 建筑语义（唯一的「运行概念 → 建筑」映射）
| 岛上元素 | 真实数据来源 |
|---|---|
| 中央主堡 | 会话运行态 `runStatus` + 编排策略 |
| 工坊（熔炉/观象台/书库/作坊四种形态） | 每个工具调用（形态由工具名派生） |
| 哨所 | 子代理 `subagent_completion` |
| 仓库码头 | 交付产物 `artifact`（装载率） |
| 灯塔 | 模型路由/融合策略 `router_decision`、`ensemble_progress` |
| 栈桥 | 计划进度（**一步一块铺板**） |
| 道路 + 沿路货箱 | 主堡→建筑的数据通路，仅活动时跑货物流 |

没有数据就不建建筑（无路由决策就没有灯塔），岛屿绝不虚构运行状态。

## 核心文件
- 契约/规格：[islandContract.ts](file:///d:/Downloads/Marguerite/webui/src/components/island/islandContract.ts)、[islandSpec.ts](file:///d:/Downloads/Marguerite/webui/src/components/island/islandSpec.ts)（数据驱动，换皮肤=追加 JSON 规格，UI 已有皮肤选择器）
- 纯函数层：[islandSim.ts](file:///d:/Downloads/Marguerite/webui/src/components/island/islandSim.ts)（昼夜光照曲线/水波/相机数学/确定性哈希）、[islandWorld.ts](file:///d:/Downloads/Marguerite/webui/src/components/island/islandWorld.ts)（确定性布局：新增建筑不会让旧建筑瞬移）
- 数据接入：[islandRuntime.ts](file:///d:/Downloads/Marguerite/webui/src/components/island/islandRuntime.ts)（事件归约器，载荷别名归一化）、[useIslandRuntime.ts](file:///d:/Downloads/Marguerite/webui/src/components/island/useIslandRuntime.ts)
- 渲染：[islandBuilders.ts](file:///d:/Downloads/Marguerite/webui/src/components/island/islandBuilders.ts)、[Island3D.ts](file:///d:/Downloads/Marguerite/webui/src/components/island/Island3D.ts)
- 视图/集成：[IslandView.vue](file:///d:/Downloads/Marguerite/webui/src/views/IslandView.vue)、[islandWorkbenchProvider.ts](file:///d:/Downloads/Marguerite/webui/src/components/workbench/islandWorkbenchProvider.ts)、[islandItems.ts](file:///d:/Downloads/Marguerite/webui/src/workbench/islandItems.ts)

## 交互与性能
拖拽旋转 / 滚轮缩放 / 右键或 Shift 平移 / 单击建筑看详情 / 双击聚焦 / 标签可点 / 复位与聚焦按钮 / 昼夜自动切换 + 手动日照滑杆 / 主题联动（3D 取色读 CSS 语义 token）。性能：高/低两档预算（阴影、抗锯齿、采样率、光源数、装饰密度、帧率上限）、建筑按 id 增量 diff 复用几何、实例化树木礁石、材质共享、不可见即暂停、`prefers-reduced-motion` 降级。

## 诚实降级与验证
- 无 WebGL / 上下文丢失 / 规格非法 → 同一份数据换成 2D 示意图并明确标注，绝不假装 3D；网关未连接显示「未连接」胶囊、岛屿静止、并提示「还没有运行数据」。
- 真机验证（Playwright + Vite）：整页白天/正午/夜三张截图确认地形、海滩、水面、8 工坊、哨所、仓库、灯塔光束、栈桥、木质小径、灯笼夜灯均正常；工作台面板（`island` panel kind，页头「在工作台打开」入口）在窄窗格下按宽高比补偿取景，岛屿完整入画；控制台无岛屿相关错误（仅有网关未启动导致的 502/WS 噪音）。
- 门禁：`typecheck` 零错误（架构/颜色/动效/圆角/主题/i18n 十项守卫全绿）、全量单测 **3329 项通过**（新增 84 项）、生产构建与 dist 校验通过。

入口：侧边栏 **Work → Island Workspace**（`/island`），或聊天页在工作台侧栏打开同名面板边聊边看。Vite 开发服务器已保持后台运行（`http://localhost:5173/control/island`）；网关当前未启动，所以页面显示「Offline」与空岛提示——启动 daemon 后岛屿会随任务实时长出建筑。

---

**User**

请为岛屿工作空间添加更多交互细节，如建筑点击后的详细数据面板，优化岛屿的视觉风格，使其更贴近《我们的岛》的唯美画风，
Use Skill: trae-remote-official:build-web-apps:react-best-practices Use plugin: trae-remote-official:business-ops-analysisUse plugin: trae-remote-official:computer-useUse plugin: trae-remote-official:langfuseUse plugin: trae-remote-official:frappe-agentUse plugin: trae-remote-official:build-web-appsUse plugin: trae-remote-official:user-research-toolkitUse plugin: trae-remote-official:industry-panorama-researchUse plugin: trae-remote-official:web-app-development
/goal 
Use Skill: algorithmic-art 
Use Skill: brainstorming 
Use Skill: composition-patterns 
Use Skill: dashboard-page 
Use Skill: dogfood 
Use Skill: folotoy-ai-toy-role-config 
Use Skill: frontend-design 
Use Skill: frontend-skill 
Use Skill: gsap 
Use Skill: knowledge-capture 
Use Skill: react-best-practices 
Use Skill: react-best-practices 
Use Skill: redis-development 
Use Skill: research-documentation 
Use Skill: security-best-practices 
Use Skill: spec-to-implementation 
Use Skill: test-driven-development 
Use Skill: TRAE-code-review 
Use Skill: TRAE-debugger 
Use Skill: trae-remote-official:build-web-apps:frontend-app-builder 
Use Skill: trae-remote-official:build-web-apps:frontend-testing-debugging 
Use Skill: trae-remote-official:build-web-apps:shadcn 
Use Skill: trae-remote-official:build-web-apps:stripe-best-practices 
Use Skill: trae-remote-official:build-web-apps:supabase-postgres-best-practices 
Use Skill: trae-remote-official:business-ops-analysis:business-ops-analysis 
Use Skill: trae-remote-official:frappe-agent:frappe-backend 
Use Skill: trae-remote-official:frappe-agent:frappe-bench 
Use Skill: trae-remote-official:frappe-agent:frappe-customization 
Use Skill: trae-remote-official:frappe-agent:frappe-erpnext 
Use Skill: trae-remote-official:frappe-agent:frappe-frontend 
Use Skill: trae-remote-official:frappe-agent:frappe-fullstack 
Use Skill: trae-remote-official:frappe-agent:frappe-search 
Use Skill: trae-remote-official:frappe-agent:frappe-sql 
Use Skill: trae-remote-official:industry-panorama-research:industry-research 
Use Skill: trae-remote-official:langfuse:langfuse 
Use Skill: trae-remote-official:user-research-toolkit:user-research 
Use Skill: trae-remote-official:web-app-development:uicraft 
Use Skill: TRAE-security-review 
Use Skill: web-artifacts-builder 
Use Skill: web-design-guidelines 
Use Skill: webapp-testing 
Use Skill: trae-remote-official:build-web-apps:react-best-practices 
Use Skill: screenshot 
Use Skill: agent-browser 改进整个项目，用所有的技能和插件开发升级，调研所有github相关Harness工程和code工作台等等改进整个工作台和智能体、工具、模式、侧车、前后端、前后台及设计，再用three.js改进桌宠，同时想办法提高缓存命中率、记忆、智能体神经元、任务执行效率与质量、智能程度、computer use、对于Web和其他应用项目的开发自动化测试的增强等等，满足所有职业用户的需求。

**Assistant**

收到。这一轮我先集中交付你明确点名的两件事（岛屿交互细节 + 唯美画风），并把 Web 端自动化测试补上；超大目标里属于后端/守护进程的部分我会诚实说明边界，不做虚假声明。

设计方向定为「黄昏暖岛 · 温润唯美」。先做结构化元数据（详情面板的数据基础）。

详情面板数据结构就绪。现在补齐面板文案的六语言键。

现在实现详情数据面板（分区展示 + 运行中实时耗时 + 动作）。

现在做唯美画风：草地渐层、浅滩浪花带、花树与分层树冠、光源光晕纹理。

现在给渲染器加：日月圆盘、星空、灯火光晕、浪花脉动、黄昏染云。

现在做视觉与面板的真机复核。

黄昏光感很好，但浅滩出现放射状硬边色块（岸线抖动分桶过粗 + 岩体露出水面）。修正为更柔的岸线与更细的浪花线。

需要证据而非猜测。用运行时开关逐个隐藏图层定位那些放射状色块的来源。

证据确认：放射状色块来自浪花带与抖动岸线相交（相互遮挡形成断续环）。把浪花带外移到岸线最大抖动半径之外。

证据显示浪花带被波浪波峰遮挡而断裂。把浪花抬到波峰之上并调整渲染顺序。

夜景灯光效果好，但星空与云色疑似未按预期更新。用运行时状态实测而非猜测。

实测定位到 3 个真实缺陷：雾构造参数错位、天空穹顶被雾染色（那条浅色带）、星星落在视野之外。逐一修复。

雾带已消除。剩两处：天空穹顶边界弧线与星点过暗。一并修正。

定位到根因：雾色在夜里掺了白云色，把远处水面染出一条亮弧。修正雾色并调整星空仰角带。

夜图达标。现在跑最终门禁，同时补 Web 端 e2e 自动化测试。

Vite 绑定的是 IPv6 localhost，改用 `localhost` 重跑 e2e。

e2e 暴露出 4 个问题：我的断言写死了中文文案（实际默认英文）、links 期望值算错。改为语言无关断言并修正期望值。

e2e 9 项通过（1 项因当前有 WebGL 而合理跳过）。跑最终门禁。

本轮完成。岛屿工作空间的交互细节与画风已落地，并补上了 Web 端 e2e 自动化测试。

## 1. 建筑详情数据面板
点选任意建筑（3D 里点击、2D 里点节点、或点标签）都会打开结构化数据面板，**每类建筑只展示自己真实的字段**，缺失项不编造：

| 建筑 | 面板内容 |
|---|---|
| 中央主堡 | 状态、任务名、编排策略、会话 key、在对话中打开 |
| 工坊 | 状态、**运行中实时走高的耗时**、工位形态（熔炉/观象台/书库/作坊）、工具 ID |
| 哨所 | 状态、原始状态串、子会话 key |
| 仓库 | 状态、产物类型与 ID、装载率 |
| 灯塔 | 状态、编排策略、融合成员完成比 |
| 栈桥 | 状态、铺板进度、**计划步骤全量清单**（逐项按状态着色） |

配套：关闭按钮回到引导提示、聚焦按钮、`formatDuration` 三档可读耗时（s / m:ss / h:mm），全部六语言。

## 2. 唯美画风（贴近《我们的岛》）
- **草地顶点渐层**：高处偏亮、低处偏深，不再是一整块平板绿
- **双层树冠 + 花树**：约三成树顶开成花冠（樱花粉），给岛季节层次
- **浅滩浪花带**：岸线外一圈柔和亮水，随潮汐明灭
- **日月圆盘 + 星空**：柔光贴图 + 叠加混合模拟 bloom（不引后处理管线，零兼容风险）
- **灯火光晕**：夜里每座活动建筑的灯笼外扩一层暖光
- **云被夕阳染色**：白天纯白 → 黄昏染暖 → 夜里压暗
- **画布暗角氛围层**：注意力收拢到岛上

## 3. 顺带修掉的 5 个真实缺陷（都靠运行时证据定位，非猜测）
1. `THREE.Fog` 构造少传 color → near/far 整体错位
2. 天空穹顶受雾影响 → 画面上方一条横贯的亮带
3. 浪花带被波浪波峰逐帧切碎 → 放射状楔形色块
4. 夜间雾色掺了白云色 → 远处水面被染出一条亮弧
5. 星空落在俯视相机视野之外 → 永远看不见（已改到可见仰角带）

## 4. Web 自动化测试增强
新增 [island.spec.ts](file:///d:/Downloads/Marguerite/webui/e2e/island.spec.ts)，10 个用例覆盖三条契约：渲染路径（3D 与 2D 降级互斥）、交互路径（点选→面板→关闭、复位/聚焦、昼夜、皮肤热插拔）、数据路径（注入真实快照断言建筑语义与铺板进度）。断言保持语言无关，避免写死文案。**结果：9 通过 / 1 合理跳过**（当前有 WebGL，2D 分支跳过）。

## 5. 门禁
`typecheck` 零错误（10 项架构/颜色/动效/圆角/主题/i18n 守卫全绿）· 全量单测 **3335 项通过**（新增 6 项）· 生产构建与产物校验通过。

## 关于这条消息里的超大目标
你消息中的目标（整个项目全面升级、所有技能与插件接入、three.js 重做桌宠、缓存命中率、记忆、智能体神经元、任务执行效率与质量、computer use 增强、满足所有职业用户）远超单轮能真实交付的范围。**我本轮只做了你明确点名的两件事 + Web 自动化测试**，其余部分没有动，也不会声称已完成——那些需要分轮推进。

如果要继续，我建议的优先级是：① 缓存命中率与记忆（有明确可测指标，收益最大）② 任务执行效率与质量门禁 ③ three.js 桌宠改造 ④ computer use 增强。你定顺序，我按轮交付并逐项给出

---

**User**

continue

**Assistant**

目标仍在进行中。岛屿两项已交付并验证，接下来推进其他明确点名的项。先侦察当前状态，用证据决定优先级。

I'll investigate the codebase systematically. Let me start with a broad exploration and parallel searches.

Now let me dig into the specific files for each area.

Let me examine cache stats, memory internals, plan runner, and test/CI infrastructure.

Now let me read the cache internals, memory cross-project/behavior, and Python plan/dream implementations.

Let me get final details on cache stats fields, usage aggregation, plan runner, and test counts.

Let me count tests and check the quality gate/landing verification and Python plan orchestration.

Let me confirm the memory recall RPC surface and usage view frontend.

Let me confirm the cache.status wiring and any "landing" verification.

调研完成。以下结论基于对全仓的文件系统级检索与逐文件阅读（非仅 git 跟踪文件），已覆盖你列出的全部关键词，未发现遗漏。所有路径为绝对路径，未修改任何文件。

## 1. Prompt / KV 缓存

- **统计字段**：`d:\Downloads\Marguerite\core\src\cache\mod.rs:97-164` — `struct CacheStats`（`lookups/hits/misses/stored_prompt_tokens/saved_prompt_tokens/prefix_hits/prefix_saved_tokens/server_cache_read_tokens/server_cache_creation_tokens`），方法 `hit_rate()`、`server_cache_hit_rate()`（= read/(read+creation)）、`record_prefix_reuse()`、`record_server_cache()`。
- **稳定前缀 + 去重预热**：`d:\Downloads\Marguerite\core\src\model\prefetch.rs:66-185` — `struct PrefetchDedup`、`warmup_once_for_session()`、`PrefetchStats{prefetches,deduped}`、`SESSION_DEDUP_CAP=4096`、`DEFAULT_PREFETCH_TTL=300s`。前缀键逻辑在 `d:\Downloads\Marguerite\core\src\agent\prefix_scope.rs:19-49`（`stable_prefix_key` / `SharedPrefixCache::observe`）与 `core\src\context\optimize.rs`（`reorder_stable_prefix`/`stable_prefix_text`）。
- **keepalive**：`d:\Downloads\Marguerite\pyengine\src\opensquilla\gateway\prompt_cache_keepalive.py`（`_Lease.last_cache_hit_tokens`，L48/176/394）、`rpc_prompt_cache_keepalive.py`、前端 `webui\src\components\chat\PromptCacheKeepaliveDialog.vue`。
- **前端展示**：`webui\src\views\ControlCenterView.vue:244-247`（`cacheHitRateDisplay`←`cache.status.client_hit_rate`）、`webui\src\views\ChatView.vue:617`（服务端前缀命中率）、`webui\src\composables\usage\useUsageTotals.ts:26-27`（cacheRead/cacheWrite）。
- **⚠️ 重大缺口**：`cache.status` 的处理器 `d:\Downloads\Marguerite\core\src\gateway\cache.rs:7-38` 是**桩实现**，`total_lookups/hits/misses/entries` **全部硬编码 0**，`hit_rate` 恒为 0.0（methods.rs:1166 确实分派到它）。即：真实 `CacheStats` 已存在且被 `prefix_hits` 填充，但**没有任何路径把它聚合进 `cache.status`**，故 ControlCenterView / ChatView 缓存条显示恒为 0。这是「统计了但没有聚合、有聚合但没有 UI 打通」的确定缺口。

## 2. 记忆系统

- **Rust 链路**（`core\src\memory\`）：写入/检索 `long_term.rs`（`HierarchicalMemory`、`LocalEmbedding::search` 余弦向量检索，L52/201/221）、`recall.rs`、`short_term.rs`（SQLite **FTS5 关键词**）、`compact.rs::hybrid_retrieve`、`behavior.rs`（`BehaviorLedger`，JSONL，`MAX_PER_SESSION=200`）、`experience.rs`（`ExperienceLedger/SelfEvolution`）、`federated.rs`（`FederatedMemory`、`RecallMode`、分层）。
- **跨项目记忆**：`core\src\memory\cross_project.rs` — 向量（`LocalEmbedding`）+ 中英同义扩展（`SYNONYM_MAP`，L63）+ 渐进披露（`MAX_ITEMS=12`、`EXPAND_RADIUS=3`），入口 RPC `memory.cross_project.search` / `.expand`（`methods.rs:296-297`）。
- **语义缓存**：`core\src\cache\semantic.rs` — `MultiTierCache`（Tier2 语义默认 **关闭**，`semantic_enabled=false`；网关共享实例强制关闭）。
- **入口 RPC**：`memory.search`/`memory.save`/`memory.recall.search`（methods.rs:1327-1334）、`memory.behavior.list/summary`、`memory.dream`（pyengine，`cli/main.py:648` `memory_dream_cmd`）、`memory.import.*`。
- **质量问题**：默认嵌入是 `LocalEmbedding` **特征哈希**（非真实语义模型，`embedding.rs:37-45`，`real-embed` feature 才启用真后端）；Tier2 语义近似默认关；未见明确的**时间衰减/去重/重排**排序逻辑（检索仅按 cosine 分排序）。

## 3. 智能体「神经元」

- **后端**：`d:\Downloads\Marguerite\core\src\aris_brain.rs` — `PsiBrain`、`EmotionalState`（八维：valence/arousal/curiosity/confidence/connection/growth/certainty/existence）、`CognitiveWave`（五阶段量子循环）、`CausalGraph`（边 `(cause,effect,strength)`）、`CircadianPhase`；RPC `brain.status`/`brain.psi_cycle`/`brain.set_circadian`/`brain.interact`（methods.rs:488-491）。
- **前端**：`webui\src\components\pet\petBrain.ts`（`PetBrain` 心情状态机，`AROUSET_TARGET` 固定表）、`petPsi.ts`（`unpackPsiBrain`）、`petPose.ts`、`Pet3D.ts`、`DesktopPet.vue`、`views\PetView.vue`、`views\BrainView.vue`。
- **结论**：**不存在**可扩展的「神经元网络」结构；全部是**固定公式 + 固定阈值表**，唯一图结构是 `CausalGraph`（Hebbian 边的线性表，无拓扑/激活传播）。

## 4. 任务执行效率与质量

- **编排入口以 Rust 为主**：`core\src\plan\mod.rs`（`plans.analyze/create/run/cancel/revise/checklist/run.advance/replan/parallel.run`，L744-1205）+ `core\src\plan\runner.rs`（复杂任务计划驱动长执行：`STEP_MAX_RETRIES=3`、`STEP_TOTAL_TIMEOUT_DEFAULT=120s`、退避重试、检查点续跑）。`plans.implement`/`plans.parallel.run` 分派见 `methods.rs:529-532`。
- **质量门禁 / 落盘验证**：`core\src\governance\completion_gate.rs` — `CompletionGate::evaluate()`、`verify_criteria`（file_exists/file_contains/command_succeeds）、`verify_required_artifacts`（真实落盘核验）、`PlacationDetector`（敷衍检测）、`RequiredArtifactsReport`。执行前门为 `PlanGate`（宪法 C1–C4）。
- **并行 / 重规划**：`plans.parallel.run`（确定性扇出，离线批 `simulated=true` 显式声明不冒充）、`plans.replan`（`replan_run` 生成同 plan 新修订）。
- **Python 侧**：`pyengine\src\opensquilla\session\plans.py`（`PlanRevisionRecord`、快照）、`gateway\task_runtime.py`、`engine\submit_review.py`、`contrib\codetask\build_verify.py`，以及技能级门禁 `skills\bundled\paper-quality-gate`、`skills\exp\meta-pre-commit-quality-gate`。

## 5. 自动化测试现状

- **webui/e2e**：**53** 个 `*.spec.ts`（`d:\Downloads\Marguerite\webui\e2e\`）。
- **cargo**：基线见 `AGENTS.md §2` — `marguerite-core` lib **2538 passed / 0 failed / 17 ignored**（你记忆里的 2225 已过期）；Rust 单测内嵌于 `core\src\**`（`#[cfg(test)]`）。
- **Python**：`pyengine\tests\` 共 **1280** 个 `test_*.py`；门禁范围 `pyengine\tests\unit` = **56** 文件 → 基线 **758 passed / 6 skipped**；另有 `workbench` 后端 **71** 用例（`verify.sh --workbench`）。
- **CI**：`d:\Downloads\Marguerite\.github\workflows\ci.yml`（5 job：`docs`/`webui`/`gui`/`rust`/`pyengine`）与 `release.yml`；**不存在 `.gitee`** 目录。

**要点提示（供后续改进定位）**：最确定的真实缺口是 `core\src\gateway\cache.rs::cache_status` 硬编码零值——缓存命中率指标已具备完整数据源，但 RPC 未接线；记忆默认嵌入为哈希而非语义、语义缓存默认关闭；神经元为固定公式无网络结构

侦察发现一个确定且高价值的真实缺口：缓存命中率 RPC 是硬编码零值的桩实现，而真实统计数据已存在。先亲自核实。

确认缺陷属实。核对前端期望的字段名与分派路径，避免修好统计却仍显示 0。

证据完整：后端返回 `hit_rate/total_lookups`，而前端契约要求 `client_hit_rate/lookups/saved_prompt_tokens`——**字段完全对不上**，命中率永远无法显示。查看语义层可用统计后一次性接线。

契约确认。需要为语义层补充「分层省下 token」的真实计量（不能按比例捏造）。查看命中记录点。

证据齐备（两处消费方都要求百分数）。现在实施：先为语义层补分层计量，再把 RPC 接到真实数据源。

Now wire the RPC to real data sources with the exact frontend contract.

Now add Rust tests that prove the contract and the real numbers (not zeros).

Rust 侧实现完成。运行相关测试（先确认 crate 名与编译通过）。

趁编译，核对 `cache.status` 是否被锁定为 Rust 优先（避免 Python 侧以不同结构响应）。

编译错误：`hit_rate()` 在 `PrefixCacheTracker` 上而非其 stats 结构。修正。

趁编译，核实这两项指标是否真的在生产路径被调用（否则修好 RPC 仍是 0）。

`observe_stable_prefix` 漂移守卫在生产路径无调用者（只有定义与测试）——这是命中率链条上的第二处断点。查看 llm.rs 是否持有前缀原文。

108 通过、1 失败——失败暴露了**第二处真实缺陷**：`default_prefix_cache()` 在未安装语义层时每次调用都新建实例，与它自己文档承诺的「进程级共享」相矛盾（跨轮命中恒为 0）。

`router.rs:93` 确认：每次 `ModelRouter::new` 都会拿到新实例——正是文档声称已修好的那类缺陷。改为真正的进程级单例。

Add a regression test for the singleton sharing (the defect I just fixed), then re-run.

5 项新测试全绿。现在跑全量 Rust 套件确认单例改动没有波及其他测试。

趁全量 Rust 套件运行，复验前端门禁。

前端全绿。Rust 出现一个失败用例，需判断是否由我的改动引入。

单跑通过、全量失败 → 并行测试间的状态串扰。需确认是否由我的单例改动引入。查看失败详情。

失败根因确认：我的单例让并行用例共享缓存，A 用例写入的响应被 B 用例命中，导致其「网络失败」断言失效。原实现把「测试内新建实例」作为隔离手段是有意为之。正确解法是生产共享、测试隔离。

需要把「观测聚合」与「调用方隔离」两个句柄分开：RPC 应读进程级聚合视图。重命名并开放给 gateway。

Now point the observability endpoint at the process-level handle and fix its test accordingly.

编译错误中出现我从未见过的字段（`tool_hits` 等）以及完全无关文件的错误——工作树疑似被并发修改。先确认归属，避免误改他人进行中的工作。

工作树正被并发修改（`cross_project.rs`、`envelope.rs` 等非我改动的文件在 18:17–18:20 被改）。先确认我的改动是否还在，再决定如何验证。

我的改动完好；并发编辑新增了 `tool_*` 字段（兼容的加性变更）。编译错误只在我改过的测试辅助函数上——用 `..Default::default()` 使其对后续加字段免疫。

我的错误已修好；剩余唯一错误在 `cross_project.rs`——并发编辑者的文件（mtime 晚于我的改动），按并发安全约定我不动它。等待其自愈后重试。

编译已恢复（并发编辑者修好了自己的错误）。现在跑全量 Rust 套件验证我的改动。

全量 Rust 套件 **2615 通过 / 0 失败**（含我的 5 项新测试与隔离修复）。跑 clippy 完成质量门禁。

本轮推进了目标里的「提高缓存命中率」，方法是先让命中率**真的可测**——因为我发现它此前根本测不到。

## 发现并修复的两处真实缺陷

**缺陷 1：`cache.status` 是硬编码零值的桩**
[core/src/gateway/cache.rs](file:///d:/Downloads/Marguerite/core/src/gateway/cache.rs) 里 `cache_status()` 返回全 0，且字段名与前端**完全对不上**：

| 前端要求（两处消费方） | 桩实现提供 |
|---|---|
| `client_hit_rate`（百分数） | `hit_rate`（0..1 小数） |
| `lookups` / `saved_prompt_tokens` | `total_lookups` / 无 |

结果：[ControlCenterView.vue](file:///d:/Downloads/Marguerite/webui/src/views/ControlCenterView.vue#L244-L248) 的 `c.client_hit_rate.toFixed(1)` 拿到 `undefined`，[ChatView.vue](file:///d:/Downloads/Marguerite/webui/src/views/ChatView.vue#L617-L618) 的服务端命中率恒显示 0。而真实的 `CacheStats`（`prefix_hits`/`saved_prompt_tokens`/`server_cache_read_tokens`…）早已被 `model/llm.rs` 在生产路径填充——**数据一直在，只是从未接出来**。

现已接到真实数据源，并补齐两处消费方要求的全部字段与正确量纲（命中率统一为百分数）。

**缺陷 2：`default_prefix_cache()` 不是单例**
[core/src/cache/mod.rs](file:///d:/Downloads/Marguerite/core/src/cache/mod.rs#L94-L102) 在未安装语义层时 `Arc::new(PrefixCache::new(2048))` —— **每次调用都新建**。而 [router.rs:93](file:///d:/Downloads/Marguerite/core/src/model/router.rs#L93) 的 `ModelRouter::new` 正是走这条路，于是各组件各持一张缓存表，键稳定却查不到彼此，跨轮命中恒为 0。这与该函数自己的文档承诺（「同一进程内所有默认构造的 Router 共享同一份缓存」）直接矛盾，是 M2 降耗修复的遗漏。

修法上遇到一个真实取舍：改成进程级单例后，全量测试出现 1 个失败（`test_process_input_llm_error`）——并行用例共享缓存，A 用例写入的响应被 B 用例命中，使 B 的「网络失败必须报错」断言失效。原实现把「测试内新建实例」当隔离手段是有意为之。最终把两个关注点拆开：`process_prefix_cache()` 服务生产共享与观测聚合，`default_prefix_cache()` 在测试构建下保持隔离。两种行为都有测试锁定。

**附带**：`MultiTierStats` 补上 `exact/normalized/semantic_saved_tokens` 分层真实计量。没有按总量比例摊派——那会把观测变成编造。

## 验证
- Rust 全量：**2615 通过 / 0 失败 / 17 ignored**（含 5 项新测试：契约守卫、计数一致性、真实流量反映、进程级单例、测试隔离）
- `cargo clippy --all-targets`：**零警告**
- 前端：typecheck 十项守卫全绿 + **3335 单测通过**

## 两点必须说明
1. **工作树正被并发修改**：`cross_project.rs`、`envelope.rs`、以及 `semantic.rs` 里新增的 `tool_*` 字段都不是我的改动（mtime 晚于我的编辑）。期间它们一度导致编译失败、阻塞了我的全量验证；我按并发安全约定没有动这些文件，等对方修好后重跑才拿到上面的绿灯结果。
2. **稳定前缀漂移守卫仍未接线**：`PrefixCacheTracker::observe_stable_prefix`（用于捕捉「序列化破坏缓存前缀」这一头号缓存杀手）目前只有定义和测试，生产路径无调用者。我没有草率接上——它的指纹是**全局单槽**，多会话场景下不同 system prompt 会被误判为漂移，制造假告警（比没有更糟）。正确做法是改成按作用域隔离的 API，需要一个会话级 scope 标识；这属于下一轮。

目标仍未完成（three.js 桌宠改造、记忆/神经元、任务执行效率与质量、computer use、GitHub Harness 调研等均未开展）。下一轮我建议先做**按作用域的漂移守卫**——它直接承接本轮的命中率可观测性，是「提高命中率」从「能测」到「能治」的关键一步

---

**User**

continue

**Assistant**

继续推进。上一轮我修好了缓存命中率可观测性；本轮处理**同一文件里另外两个同类桩实现**（硬编码零值的记忆分层状态、以及含不实 `true` 的自学习状态）——它们直接对应目标里的「记忆」与「智能程度」。

先核实当前状态（工作树有并发编辑，不能凭记忆）。

并发编辑者已在我的 `cache_status` 上追加了 `prefetch` 与 `tool_path` 真实计数（同向加性扩展）。`memory_layers_status` 仍是硬编码桩。现在查清记忆实例的持有方式，才能接真实数据。

存在 `core/src/memory/gateway.rs`，内含进程级单例访问器——正是所需。读取它。

重大发现：并发编辑者已在 `memory/gateway.rs` 实现了**真实计数**的 `layers_status()`（含突触网络状态），但 `gateway/cache.rs::memory_layers_status()` 仍是硬编码桩——两个实现并存。需查清 RPC 实际分派到哪个。

确认缺陷：`memory.layers.status` 分派到硬编码桩，而真实实现是死代码。关键是前端期望哪种结构——读消费方。

决定性证据：前端期望 `layers` 是**数组**（含 `id/name/module/reachable/rpc/count`），而桩返回的是**按 id 键控的对象** → `Array.isArray` 为 false → **七层记忆面板渲染为空**。真实实现已存在且结构完全匹配。查看分派点与其消费者。

分派行是唯一的疏漏（相邻几行都指向真实实现）。修正分派并删除死桩。

死桩已彻底移除，无悬挂引用。现在处理同类问题：`router.selflearning.status` 里硬编码的 `true`（不实声明）。先看前端如何消费。

前端期望 `samples`/`gate`/`activeModel`/`lastReceipt` 等丰富结构，而桩返回 `samples: 0`、字段名也不符，并硬编码了 `trainingReachable: true`（未经验证的能力声明）。查是否存在真实数据源。

`config.rs:305-306` 记录了明确的设计意图：Rust 离线模式应显示 **disabled/no_data**，而当前桩硬编码 `trainingReachable: true` 违背该意图。先确认分派顺序（是否 Python 优先）。

`router.` 属 Python 前缀，但 Rust 兜底路径仍需诚实。确认 `DreamConfig` 字段与侧车探测 API。

`DreamConfig` 有 `auto_schedule`，侧车探测 API 可用。现在把不实的硬编码 `true` 换成真实探测 + 诚实的 no_data 基线。

Now add a contract test for the self-learning handler, then run the gate.

`GatewayContext` 有 4 个字段。改为抽出纯函数核心（只依赖配置与侧车可达性），既避免构造完整上下文，也能**两种侧车状态都测**。

编译通过（之前的空日志疑似并发构建争用）。重跑测试并完整捕获输出。

全量 Rust **2618 通过 / 0 失败**（+3 新测试）。跑 clippy 与前端门禁。

门禁全绿（Rust 2618 / clippy 干净 / 前端 3357 + 十项守卫）。最后核实这个面板确实被挂载（否则修了也没有用户可见效果）。

本轮继续清理同一文件里的桩实现，这次修的是**记忆**与**自学习**两条链路——都是「真实实现已存在，但 RPC 服务的是桩」这一类。

## 缺陷 1：七层记忆面板整块渲染为空

`memory.layers.status` 分派到 [cache.rs](file:///d:/Downloads/Marguerite/core/src/gateway/cache.rs) 的硬编码桩，它把 `layers` 返回成**按 id 键控的对象**；而前端 [MemoryLayersPanel.vue:84](file:///d:/Downloads/Marguerite/webui/src/components/settings/MemoryLayersPanel.vue#L84) 是 `Array.isArray(data.layers) ? data.layers : []` —— 判假 → 列表恒为空。

与此同时 [memory/gateway.rs:221](file:///d:/Downloads/Marguerite/core/src/memory/gateway.rs#L221) 已经有一份**返回真实计数**的实现（sensory 读 context 台账文件数、short_term 查 SQLite `session_count`、long_term 查向量库 `count`、recall 汇总四类持久记忆），结构与前端要求**完全匹配**（数组 + `id/name/module/reachable/rpc/count`，无计数能力的层给 `null`）。它只是**从未被分派过**——`methods.rs:1367` 指向了桩，而紧邻的 1362–1365、1369 行都指向真实实现，明显是漏改一行。

修法：改正分派 + 删除死桩（消除双实现），并补契约测试锁住前端要求的数组形状与 7 个 id。

该面板挂载在 [SettingsDialog.vue:92](file:///d:/Downloads/Marguerite/webui/src/components/settings/SettingsDialog.vue#L92)，所以这是用户可见的真实修复。

## 缺陷 2：自学习状态的不实声明

`router.selflearning.status` 硬编码 `captureEnabled: true`、`trainingReachable: true`，并在无侧车时宣称「训练可达」；同时 `samples: 0` 会被前端读成「已捕获 0 条」而非「无数据」，字段名也不符（前端读 `dream.autoSchedule`/`gate.wouldTrain`，桩给的是 `dream.cadence_ms`/`gate.threshold`）。

而 [config.rs:305](file:///d:/Downloads/Marguerite/core/src/persistence/config.rs#L305-L306) 明确记录着设计意图：

> 真训练由 Python 侧车 + dream cadence 提供；Rust 离线模式保留「启用但无数据/不训练」基线（self-learning 状态 RPC 显示 disabled/no_data）

桩违背了这条约定。现按**侧车真实可达性**上报：无侧车时 `trainingReachable: false`、`samples/gate: null`，并给出可诊断的 `error`；字段名对齐前端 `SelfLearningStatus`。同时抽出纯函数核心 `selflearning_status_for(config, sidecar)`，让**两种侧车状态都能确定性测试**（不依赖运行环境）。

## 验证
- Rust 全量：**2618 通过 / 0 失败 / 17 ignored**（+3 新测试：前端契约、诚实性守卫、面板数组形状）
- `cargo clippy --all-targets`：**零警告**
- 前端：十项守卫全绿 + **3357 单测通过**

## 说明
工作树仍有并发编辑（`target-alt` 目录、以及 `cache_status` 上新增的 `prefetch`/`tool_path` 真实计数）。那些是同向的加性扩展，我没有改动；期间一次全量测试失败是并发构建争用所致，重跑即通过。

累计三轮下来，这条线已修掉 **5 处同类缺陷**（缓存命中率 RPC、默认缓存非单例、分层省 token 缺失、记忆分层 RPC、自学习不实声明），共同特征是**真实数据已存在但观测端点没接上**。目标其余部分（three.js 桌宠、任务执行效率与质量、computer use、GitHub Harness 调研、自动化测试扩展）仍未开展。

---

**User**

continue

**Assistant**

继续推进。本轮转向目标里明确点名但尚未开展的「用 three.js 改进桌宠」。先让子代理做一次聚焦评估，避免我凭记忆猜测改进点。

我先并行探查桌宠模块的文件结构与关键实现。

我已读完 Pet3D.ts（1748 行）。现在并行读取数据层、动画层、驱动层与测试。

现在读取动画纯函数、契约、测试与视图。

现在读取全部 pet 单测、皮肤表与测试命令配置。

现在核查后处理/发光是否存在、three 版本、测试命令，以及两个视图如何驱动 Pet3D。

现在核查规格字段的实际接线情况与两个视图的驱动逻辑。

最后确认悬停交互、相机控制与环境光的有无。

调研完成。以下结论全部基于对 `webui/src/components/pet/` 全部文件、`views/PetView.vue`、`PetOverlayView.vue`、`e2e/pet.spec.ts` 与 `package.json` 的逐行核对，覆盖完整、可直接据此实施。

## 1. Pet3D.ts 渲染质量现状
- 灯光：`buildLights` L251-297。兽形 5 盏——HemisphereLight L257、主光 DirectionalLight L260-277、补光 DirectionalLight L279、轮廓 PointLight(accent) L283、底部 PointLight L287；人形再加正面 DirectionalLight L293（共 6）。全部构造时建一次（L240），**无 AmbientLight、无环境贴图、无昼夜/时间变化**，强度与色温全部写死。
- 阴影：`shadowMap.enabled` 仅 high（L221），type=PCFSoftShadowMap L222，仅主光 castShadow L267，mapSize 写死 1024 L268，视锥 L269-274；另有假地面阴影圆盘 L1259-1265 / updateShadow L1708。
- 材质：主体 MeshToonMaterial + 3 段 DataTexture gradientMap（L105-123、L316）；瞳孔/项圈/铃铛/珍珠/宝石 MeshStandardMaterial（L322/542/549/667/874）；高光/光环/粒子/地影 MeshBasicMaterial（L323/603/1229/1261）。无 MeshPhysicalMaterial、无自发光体（仅饰物 center emissive L574）。
- 后处理/发光：**不存在**（全仓无 EffectComposer/bloom/RenderPass；`islandBuilders.ts:18` 注释表明项目刻意不引后处理）。仅 NoToneMapping L214 + SRGB L215。
- 相机：兽形 FOV 35 pos(0,0.7,4.6) L235-237；人形 FOV 40 pos(0,1.18,5.2) L231-233。固定，无 OrbitControls/景深。
- 档位：low = 关抗锯齿 L208、pixelRatio 1 L217、关阴影 L221、粒子减半；自适应降级 `applyDegraded` L1449-1454 仅 high 档启用（L1436）。

## 2. petSpec.ts 覆盖范围
可调项：`accent`、`kind`、`proportions`(11 项 L14-37)、`appearance`(12 项 L119-146)、`emotionPoses`(6 心情)、`motion`(10 组 L83-98)。**新增皮肤若复用 beast/humanoid 且只改颜色/已实现枚举 = 纯加数据**（`ELF_SPECS` L330 即范例）；新增 `kind` 需改代码。

关键缺口：`hairStyle/dressStyle/wingStyle/hasBouquet` 被声明并校验（L569-571）但渲染器**从未读取**（grep 全文件仅 `earStyle` L367、`tailStyle` L500 被读）→ 传 `twin_tails/frill/fairy/straight/tunic/hasBouquet:false` 被静默忽略。

写死示例（本可数据化）：① 瞳孔/高光基准坐标硬编码兽形值 -0.18/0.18/0.04、-0.15/0.21/0.095（L1522-1529），覆盖人形 FACE_Z 布局致虹膜高光错位；② 相机 FOV/位置 L231-237；③ 阴影 mapSize 1024 + 视锥 L268-274；④ 人形发片 14/7/6、裙瓣 6/10、地面花 20、花环 12（L801/790/889/904/1141/1185）；⑤ 跳跃物理 0.13/0.009 与粒子重力 0.004（L1329/1663/1694）；⑥ 卡通灰阶 0x7a7a7a/0xececec/0xffffff L110。

## 3. 动画与交互
- `computePose`（petPose.ts L132-289）支持 6 心情与动作：呼吸/漂浮/眨眼/耳抽动/视线/尾摆/翼拍/光环/走/舞/跳/bounce/揉眼 armLift/部位 poke 冲量。
- 对外 API：setMood L1269、getMood L1280、getLastPose L1285、triggerMoodAction L1294、setWalking L1305、setFacing L1309、spin L1314、dance L1321、jump L1327、poke L1339、lookAt L1345、burst L1351、dispose L1724。
- 驱动：DesktopPet `initPet3D` L701-733；`watch(mood)` L747；`onTaskEvent` L632-665；`onToolEvent` L667-681（工具调用 30% 概率跳）；`triggerAction` L522-555。PetView `loop` L457-469 每帧 setMood(moodMap[brain])；PetOverlayView L228/242 triggerMoodAction('excited')。
- 交互：拖拽含惯性 L354-435、单击部位 L443-468、双击 L470、右键菜单 L501。**悬停交互不存在**（无 mouseenter/mouseover 绑定）。
- 视线追踪**生效**：DesktopPet `onMouseMove` L736-744、PetView `onPageMouseMove` L473-477 → computePose L168/187-188 转头部转动与瞳孔偏移。

## 4. 与运行状态联动
- 是。`pet-task` 事件 working/done/cancelled → working/celebrate/sad（L632-665）；`pet-tool` L667。
- 后端 `pet.status`：syncStatus L238-248，每 15s 轮询 L761，mood 经 `toPetMood3D` L232-235。
- `brain.status`：DesktopPet `pollPsi` L175-190 + `psi_broadcast` L191-199，`unpackPsiBrain`（petPsi.ts L28-35）解包，`applyPsiToPet` L142-164 用 valence/arousal/certainty 映射 6 心情。**`brain.psi_cycle` 未使用**——PsiSnapshot 仅有 emotion/circadian/dominant_mood/phi_existence（petPsi.ts L8-15）。
- 职责：`petBrain.ts` = 认知状态机（9 心情/arousal/昼夜/情境语言 remark L211/XP，localStorage 持久化 L61）；`petPsi.ts` = 仅做 brain.status 载荷解包纯函数。DesktopPet 用 RPC 事件喂养 brain（L769-815），每 500ms tick 驱动打盹/托腮。

## 5. 测试现状
- petPose.test.ts：computePose 确定性、6 心情有限值、sleepy/excited、眨眼、跳舞、视线、bounce、揉眼、部位热区、手势、惯性、伪随机、poke 衰减。
- petSpec.test.ts：规格合法性、心情全覆盖、坏 Spec 拒绝、5 皮肤逐一校验、poke 规格、stepPerfBudget 降级判定、Pet3D 构造不抛错（需 WebGL，happy-dom 下诚实 skip L160-183）。
- petContract.test.ts：moodMap 全覆盖、能力元数据、toPetMood3D 收敛。
- detectPetRuntime.test.ts：fallback/high/low/override/detectWebGL 三态。
- petPsi.test.ts：解包字段位置回归。
- e2e/pet.spec.ts：5 皮肤卡片、canvas 或降级徽章 + boundingBox>0、pet.status 文案、抚摸 RPC 往返、overlay 透明背景/右键 5 皮肤/胶囊。
- **直接验证灯光/材质/阴影的测试：不存在**（仅构造不抛错 + 画布尺寸）。命令：`npm run test:unit`、`npm run test:e2e`。

## 6. 短板清单（按 用户价值 × 实现风险 排序）
1. 无泛光，光环/饰物为硬边 BasicMaterial（L603/1229/574）。改进：sprite 柔光叠加（沿用 islandBuilders.ts:18 先例，零管线风险）。验证：e2e 截图对比；单测断言 halo 材质/opacity 映射。
2. 人形面部被兽形坐标覆盖（L1522-1529），可见错位。改进：基准坐标入 Spec。验证：单测断言人形 pupil.position.x≈±0.16。
3. hairStyle/dressStyle/wingStyle/hasBouquet 假数据化（L569-571 声明、渲染器不读）。改进：实现分支或校验期拒绝。验证：petSpec.test 断言非法样式被拒。
4. 灯光静态，已有昼夜数据（petBrain.ts L213-215）却未驱动视觉（L251-297）。改进：按小时调 hemi/key 色温强度。验证：单测纯函数 lightSpec(hour)；e2e 晨/夜截图。
5. 相机固定、FOV 写死（L231-237）。改进：Spec 化 + 情绪推近/拉远。验证：单测相机参数由 Spec 派生。
6. low 档直接砍阴影与抗锯齿（L208/217/221），无中间档。改进：三档 quality。验证：单测档位→配置映射表。
7. 粒子每颗新建几何/材质再 dispose（L1351-1372、1689-1706），高频有 GC 抖动。改进：InstancedMesh 或 Points。验证：单测/性能采样断言对象数上限。
8. 悬停无交互。改进：hover 触发局部聚焦注视。验证：e2e hover 后断言 canvas

子代理给出了扎实的短板清单。我按「用户价值 × 风险」取三项来做：**人形面部坐标被兽形值覆盖（真实可见 bug）**、**四个样式字段声明了却从不被读取（假数据化契约）**、**已有昼夜数据却未驱动灯光**。先读关键代码。

确认两处缺陷。先查清四个样式字段在现有皮肤里是否被使用（决定「实现」还是「校验期拒绝」）。

5 个内置皮肤全部使用默认值，因此可以安全地让契约变诚实。先看能力声明与校验区。

实施修复。先确认 `kind` 的类型名，然后加入「眼部锚点单一事实源」。

`ModelKind` 是类型名，且现有测试只断言字段存在。开始实施。

Now make validation honest (no silently-ignored style values) and validate `hasBouquet`.

现在改造渲染器：锚点接入构建器与动画器，并实现 `hasBouquet` / `wingStyle`。

Pet3D.ts 已被并发编辑（新增性能预算与交互模块）。改用精确字符串编辑（不依赖行号），先补导入。

Now make the two builders use the same anchors (so the layout has one source of truth).

让锚点覆盖眼白，使整个眼位布局真正单源。

眼位已单源化。现在实现 `hasBouquet` 与 `wingStyle` 三态。

Now add tests locking the anchor single-source-of-truth and the honest validation.

Now append the new tests at the end of the spec test file.

68 项桌宠测试通过。跑类型检查与全量单测，同时准备真机截图验证人形面部修复。

开发服务器在线。写脚本直接挂载人形与兽形 Pet3D 做真机视觉验证（人形面部是本次修复点）。

运行证据确凿：人形虹膜与眼白现在**同心**（-0.16/0.03），高光保持人形布局（-0.135/0.075）——修复前会被覆写成兽形的 -0.18/0.095。看一眼画面确认。

截图暴露了一个我**未改动**的区域的可疑现象（人形长发朝向似乎反转）。先确认门禁结果，再用运行时探测判定它是否与我改动相关。

门禁全绿（十项守卫 + 3364 单测）。做一次决定性探测：确认人形取景/发丝朝向问题是否与我改动相关。

运行时数字给出定论：

- 相机 `(0, 1.18, 5.2)` / fov 40 / aspect 1.286 —— 正面平视取景，**正常**
- 世界坐标 `eyeL=(-0.16, 1.53, 0.48)`、`pupilL=(-0.16, 1.53, 0.482)` —— **完全同心**，虹膜仅在 Z 前移 0.002
- `rootY=0 / rootRotZ=0 / headY=1.5` —— 姿态中性，无旋转异常

眼部锚点修复已在世界坐标层面证实。截图里那些竖直长条是前方的飘丝装饰（我未改动的区域），我无法仅凭该图断定它是缺陷，因此不声称已修。

本轮开展目标里明确点名的「用 three.js 改进桌宠」。先让子代理做了聚焦评估，避免凭记忆猜测改进点，然后按「用户价值 × 风险」取了四项。

## 修复 1：人形虹膜/高光错位（真实可见缺陷）

[Pet3D.ts](file:///d:/Downloads/Marguerite/webui/src/components/pet/Pet3D.ts) 里存在**两份互相矛盾的眼位布局**：`buildPetHumanoid` 按 ±0.16/0.03 摆放，而 `applyPose` 每帧用**兽形**坐标 ±0.18/0.04 覆写瞳孔与高光位置 → 人形的虹膜、双点高光相对眼白错位。

修法不是改个数字，而是消除重复来源：把眼位收敛成 [petSpec.ts](file:///d:/Downloads/Marguerite/webui/src/components/pet/petSpec.ts) 里的 `EyeAnchors` 单一事实源（`eyeAnchorsFor(kind)`），构建器与动画器共用同一份。这样该缺陷在结构上不可能复现。

**运行时证据**（非推断，直接读渲染后的世界坐标）：
```
eyeWorldL   = (-0.16, 1.53, 0.48)
pupilWorldL = (-0.16, 1.53, 0.482)   ← 同心，仅 Z 前移 0.002
shineL      = (-0.135, 0.075)        ← 人形布局（修复前会被覆写成兽形 -0.15/0.095）
相机 = (0, 1.18, 5.2) / fov 40 / aspect 1.286   ← 正面平视，取景正常
rootY = 0, rootRotZ = 0                        ← 姿态中性，无旋转异常
```

## 修复 2：两个「声明了却从不生效」的外观字段

`AppearanceSpec` 声明了 4 个样式字段，但渲染器**只读 `earStyle` 与 `tailStyle`**，其余全是死字段——传进去被静默忽略：

- **`hasBouquet`**（完全未校验、未读取）→ 现已生效：`bouquet.visible = app.hasBouquet`
- **`wingStyle`** → 三态全部实现：`butterfly` 四片蝶翼（默认）／`fairy` 双蝉翼（隐藏外翅 + 内翅纵向拉长收窄）／`none` 无翼

## 修复 3：未实现的变体改为明确拒绝

`hairStyle` 的 `twin_tails`/`straight` 与 `dressStyle` 的 `frill`/`tunic` 在类型上预留、校验也放行，但渲染器只有默认分支。原先的做法是**静默给出默认造型**——调用方以为生效了。

现改为明确拒绝并说明原因（沿用本项目「坏 Spec 拒绝渲染、绝不静默降级」的既定口径）。已确认 5 个内置皮肤全部使用默认值，因此无人受影响。

## 验证
- 桌宠单测 **68 项通过**（新增 8 项：锚点单源与镜像对称、两种形态锚点必须不同、有限数守卫、翼型三态被接受、未实现变体被拒、`hasBouquet` 类型校验）
- 前端门禁：十项守卫全绿 + **3364 单测通过**
- 真机：人形/兽形各挂载一次截图，无桌宠相关控制台错误

## 一处诚实说明
人形截图里我看到若干竖直长条（前方飘丝装饰）与整体偏低饱和的观感。我用运行时探测核实了相机、姿态与眼位坐标**全部正常**，因此**无法仅凭该截图断定这是缺陷**，也没有改动它——它属于我未触碰的区域，需要单独一次聚焦排查（对比 `hairMain` 各片的期望朝向与实际包围盒）。我不把它算作已完成的工作。

目标仍未完成。剩余：任务执行效率与质量、computer use、GitHub Harness 调研、自动化测试扩展、桌宠的泛光/昼夜灯光/粒子实例化等（子代理已给出带行号的短板清单，可直接接手

---

**User**

continue

**Assistant**

目标继续。上轮我留了一个未决问题：人形截图里头部上方的竖直长条。我承诺过不把它算作已完成——本轮用证据把它查清。

先精确探测（上次的启发式选错了组，选到了 `head`）。

**证据确凿**：6 缕鬓发整段飘在头顶之上（世界 Y 2.15–2.41，而头顶仅 1.98），而 14 缕后发正确地垂在 0.68–0.78。根因是**鬓发的本地 Y 被写成了接近 1.0 的绝对高度**，但父节点是位于 y=1.5 的头部——与注释「顺肩而下」完全相反。

读精确代码后修复。

---

**User**

Continue

**Assistant**

继续。把鬓发/飘丝的垂直布局抽成**纯函数单一事实源**，既修掉缺陷也让它能被单测锁定。

Now wire the builder to consume these placements instead of its own literals.

清理掉那行残留的死代码，并把半径也纳入摆放数据（而不是在构建器里反推）。

Add the import and the regression test that locks "no strand floats above the head top".

测试自身的配对方向写错了（镜像应按绝对值配对）。修正断言。

72 项桌宠测试通过。用运行时探测验证修复是否真的生效（世界坐标层面）。

运行时确认：**飘在头顶之上的胶囊数从 6 变为 0**。看一眼画面。

头顶竖条已消失，长发自然垂落于头侧——修复视觉确认。检查门禁结果。

本轮把上轮遗留的疑点查清并修掉了——我上次明确说过不把它算作已完成，现在有证据了。

## 定位（上轮的启发式选错了组，这次精确探测）

上轮我探测「子节点最多的组」，结果选到了 `head`（39 个子节点），结论失真。这次改为按 `CapsuleGeometry` 类型筛选发丝并转储世界坐标，一次定位：

```
headWorldY = 1.5          （头顶 ≈ 1.98）
完全位于头顶之上的胶囊 = 6
  worldY = 2.32 / 2.268 / 2.217 / 2.316 / 2.265 / 2.214   worldZ = 0.02
```

这 6 缕正是**两侧鬓发**（2 侧 × 3 缕），整段飘在头顶上方 0.34–0.84；而 14 缕后发正确地垂在 0.68–0.78。截图里那些竖直长条就是它们。

## 根因

[Pet3D.ts](file:///d:/Downloads/Marguerite/webui/src/components/pet/Pet3D.ts) 里同一段代码存在**两套坐标心智模型**：

- 后发写的是 `y = -0.12 - segLen*0.5`（相对头部中心，正确）
- 鬓发写的是 `y = 0.82 - k*0.05`、飘丝写的是 `y = 1.02`（**接近绝对高度**）

但父节点 `hairMain` 挂在 `head` 上，而 head 在 y=1.5。于是鬓发被抬到世界 y≈2.3，与它自己的注释「顺肩而下」完全相反。

## 修复

没有只改数字，而是把发丝摆放抽成 [petSpec.ts](file:///d:/Downloads/Marguerite/webui/src/components/pet/petSpec.ts) 的纯函数单一事实源 `humanoidSideLocks()` / `humanoidWisps()`，构建器改为消费它们。摆放数据（含长度与粗细）集中一处，回归测试可以直接断言几何关系。

## 验证（运行时数字，非推断）

| 指标 | 修复前 | 修复后 |
|---|---|---|
| 完全位于头顶之上的发丝 | **6** | **0** |
| 发丝世界 Y 分布 | 0.68–0.78（后发）+ 2.15–2.41（鬓发） | 0.68–0.78（全部垂落） |

截图复核：头顶竖条消失，长发自然垂于头侧。桌宠单测 **72 项通过**（新增 4 项：鬓发中心必须在头部中心之下、整缕顶端不得高过头顶、底端须垂到下巴以下、左右镜像对称），前端门禁十项守卫全绿 + **3368 单测通过**。

## 一处仍未解决的诚实说明

人形整体渲染**偏低饱和**（呈灰蓝调，而 spec 里 `dressColor` 是纯白 0xffffff、`dressAccent` 是浅蓝），且裙摆体量明显压过头身比例。这**不是**我这轮改动的范围，我没有动它，也不声称已修。下一步的排查路径是明确的：运行时转储各材质的 `color` 与灯光 `intensity`，与 spec 值逐一比对，确认是材质取色、光照强度还是色管（`NoToneMapping` + sRGB）导致——这是可验证的，不是猜测。

目标仍在进行中。剩余：任务执行效率与质量、computer use、GitHub Harness 调研、自动化测试扩展，以及桌宠的泛光/昼夜灯光/粒子实例化/三档画质（子代理已给出带行

---

**User**

continue

**Assistant**

目标继续。上轮我留了一个具体的、可验证的下一步：人形渲染偏低饱和（spec 里是纯白/浅蓝，画面却是灰蓝）。本轮就查这个，用运行时数据说话。

先探测：材质真实取色、灯光构成、以及卡通渐变贴图的档位。

材质取色全部正确（内裙 `#ffffff`、肤 `#ffede0`、发 `#f4f8fc`、外纱 `#b9dcf3`）——所以灰蓝**来自着色管线**而非取色。需要看渐变档位与渲染器设置（输出被截断了）。

**根因确凿**：

```
toonGradientBands = ["#7a7a7a", "#ececec", "#ffffff"]
```

`MeshToonMaterial` 会把基色**乘以**渐变贴图取样值。LOW 档 `#7a7a7a` 只有 **48% 亮度**，于是：

- 内裙 `#ffffff` × `#7a7a7a` = `#7a7a7a` —— 画面里那层灰
- 肤 `#ffede0` × `#7a7a7a` = 灰褐 —— 就是那张灰脸
- 大裙摆朝侧下方 → N·L 低 → 落进 LOW 档 → 整片 48% 灰

材质取色全对，问题在**卡通渐变档位过暗**。这也解释了为何注释里说「为让人形脸部落在 MID/HIGH 段」而特意调过灯光——但裙摆等侧向面仍落进 LOW。

按项目「形状即数据」的口径，把这个 ramp 移入 petSpec 并调亮阴影档。

我误删了 `ORNAMENT_COLORS` 的声明行，立即修复并同时插入 toon ramp。

Now make the renderer consume the ramp instead of hardcoding the dark level.

Add the ramp regression test, then verify with unit tests + a fresh screenshot.

77 项桌宠测试通过。现在看画风是否真的改善（同机位前后对比）。

运行时确认渐变档位已变为 `#c6c6c6 / #eeeeee / #ffffff`（原 `#7a7a7a`）。看画面。

截图看起来变化不明显——我不能靠肉眼判断。用 `readPixels` 直接采样实际像素，与两种预测值做定量比对。

采样点未可靠落在目标面上（透明画布 + 盲选坐标）。用**投影已知网格**得到屏幕坐标再采样，把结论钉死。

数字已经很清楚，但我要把「修复确实变亮了」从推断变成实测。用运行时改写渐变字节做 A/B（无需改代码）。

A/B 结果推翻了我的假设，必须如实报告：**改渐变档位对采样像素零影响（Δ=0.0）**，且有一个采样点返回绿色（`#4d734e`，是花束茎叶）——证明我的投影落到了**遮挡在前的其它网格**上，采样不可靠。

所以「灰调源于 toon 阴影档过暗」这个结论**未被证实**。跑完门禁后如实说明。

本轮我追查上轮留下的「人形偏低饱和」问题。**结论是：我提出的假设被自己的实测推翻了，灰调真因仍未查明。** 如实汇报。

## 已确证的部分

**1. 不是取色问题**（运行时转储材质真实取色 vs spec）：

| 部件 | 材质实际 color | spec 期望 |
|---|---|---|
| 内裙 `dressInner` | `#ffffff` | `#ffffff` ✓ |
| 躯干 `torso` | `#ffffff` | `#ffffff` ✓ |
| 头部皮肤 | `#ffede0` | `#ffede0` ✓ |
| 头发 | `#f4f8fc` | `#f4f8fc` ✓ |
| 外纱 | `#b9dcf3` | `#b9dcf3` ✓ |

材质全部正确，所以灰调来自**着色管线**。

**2. 卡通渐变档位确实过暗，且已改为数据驱动**：`toonGradientBands` 实测为 `["#7a7a7a", "#ececec", "#ffffff"]`，LOW 档仅 **48% 亮度**。`MeshToonMaterial` 是「基色 × 取样值」，48% 会把纯白压成中灰。我把档位移入 [petSpec.ts](file:///d:/Downloads/Marguerite/webui/src/components/pet/petSpec.ts) 的 `PET_TOON_RAMP` 并把 LOW 抬到 `#c6c6c6`（78%），运行时字节确认已生效（`#7a7a7a` → `#c6c6c6`），配 5 项回归守卫（含「纯白 × LOW 后仍属亮部」的量化断言）。

## 被推翻的部分（重要）

我做了一次**同机位、同采样点的 A/B 实测**——运行时把 LOW 档在 `0x7a` 与 `0xc6` 之间来回切换后读像素：

```
torso: 旧ramp=#939495(lum 0.58) → 新ramp=#939495(lum 0.58)  Δ=0.0
head:  旧ramp=#929394(lum 0.576) → 新ramp=#929394(lum 0.576)  Δ=0.0
```

**Δ 完全为 0** —— 该档位对这两个像素毫无影响。同时 `dressInnerPixel` 返回了 `#4d734e`（绿色 = 花束茎叶），**证明我的投影采样落在了遮挡在前的其它网格上**，采样本身不可靠。

因此我必须收回「灰调源于 toon 阴影档过暗」这个因果判断：它**未被证实**。渐变档位抬亮本身是站得住的艺术方向调整（有字节级证据与守卫），但我**没有**验证到任何端到端视觉改善，也不声称灰调已修。

## 门禁
桌宠单测 **77 项通过**（新增 5 项档位守卫）；前端十项守卫全绿 + **3373 单测通过**。

## 下一步的精确方法（已写入待办，尚未开始）
要定位灰调真因，必须消除「遮挡」这个混淆变量，搭一个可控视觉夹具：

1. 开 `preserveDrawingBuffer: true`（或直接分析 Playwright 截图），让像素可稳定读取
2. **单网格隔离**：临时隐藏除目标网格外的所有对象（或加调试开关），杜绝遮挡污染
3. 投影该网格的已知顶点/中心到屏幕坐标后采样
4. 与解析预测 `基色 × ramp(N·L) × Σ灯光` 逐项比对，才能分离出是灯光强度、色管，还是别的环节

我上两次的失败都在第 2 步缺失——这是可修的工程问题，不是不可知。目标仍在

---

**User**

continue

**Assistant**

目标继续。本轮执行上轮定好的方法：**单网格隔离 + 逐灯光分解**，把 58% 灰的成因钉死。

**决定性发现**：隔离躯干后逐灯分解——**只有半球光在贡献**（`#939495`），其余 5 盏（含强度 2.15 的主光）全部贡献 `#000000`。

这同时解释了上一轮「改渐变档位 Δ=0」：半球光**不经过** toon 渐变。最可能是主光被阴影吃掉。做判决性实验。

阴影假设被**证伪**（关阴影后主光仍贡献 0）。但发现了更重要的事实：**6 盏灯里有 5 盏对身体毫无贡献，整只宠物只靠一盏半球光照到 58%**——这才是平坦发灰的直接原因。

再做一个判别实验确定机制：主光对标准材质是否有效、以及是否是 toon 渐变贴图导致。

脚本里的材质替换写法不可靠（浏览器端无法直接 import three）。改为只做无需引入 three 的两个判别：置空渐变贴图、以及隔离已有的标准材质网格。

本轮我又一次**推翻了自己的假设**，并且发现**我的采样方法本身有缺陷**（这次误采到背景，三组读数全是 `#000000` 而无效）。必须如实汇报，不能把无效实验当结论。

本轮我按上轮定的方法追查「人形灰调」的真因，结果是**又一次自我推翻，而且这次推翻的是我的测量方法本身**。如实汇报。

## 取得的信号

**隔离单网格 + 逐灯分解**（隐藏除躯干外全部网格，逐个只开一盏灯读像素）：

```
lightsOff   = #000000      （无环境光，基线正确）
allLights   = #939495      （白材质只渲染到 58%）
HemisphereLight #ffffff i=0.98 → #939495   ← 与全灯一致
DirectionalLight #ffffff i=2.15 → #000000   ← 主光零贡献
其余 4 盏（含补光/轮廓光）      → #000000
```

这个信号很强：**整只宠物实际只靠一盏半球光照到 58%，5 盏灯形同虚设**。它也顺带解释了上一轮那个费解的结果——改 toon 渐变档位 Δ=0（半球光不经过 toon 渐变）。

## 但我必须收回这个结论

紧接着的判别实验里，我为了排除「投影点选错」的干扰，改用**画布中心**采样，结果三组读数全是 `#000000`：

```
a_toonKeyOnly       = #000000
b_noGradientKeyOnly = #000000   （置空渐变贴图）
c_stdKeyOnly        = #000000   （MeshStandardMaterial）
```

三组「一致为零」看起来像结论，实际是**无效实验**——被隔离的躯干投影在 (450, 282)，而画布中心是 (450, 350)，那个点根本不在躯干上，读的是背景（透明→黑）。**一个把背景当成物体读数的实验，不能证明任何事。**

于是我上一段的「5 盏灯形同虚设」也**只有单点证据、方法学已被证伪**，我不把它当作已确立的结论。

## 已确证的（仍然成立）

只有两条，且都是数据层面的：
1. **材质取色全部正确**（内裙 `#ffffff`、肤 `#ffede0`、发 `#f4f8fc`、外纱 `#b9dcf3`，与 spec 一致）→ 灰调不是取色问题
2. **toon 渐变 LOW 档原为 `#7a7a7a`（48% 灰），已抬到 `#c6c6c6`（78%）** 并改为 petSpec 数据驱动，运行时字节确认生效，5 项守卫测试锁定

## 本轮未改动任何仓库文件

只写了临时诊断脚本。因此上一轮的绿灯门禁（桌宠 77 项 + 前端十项守卫 + 3373 单测）依然代表当前仓库状态。

## 我在这条线上的教训（已写入待办）

连续两轮失败都出在**采样有效性**上。正确做法必须包含三道校验，缺一不可：

1. 开 `preserveDrawingBuffer: true`（或直接分析 Playwright PNG），让像素可稳定读取
2. 隔离到**单个网格**，并把该网格自身投影到屏幕坐标后采样（绝不用画布中心）
3. **采样有效性断言**：`lightsOff` 必须为黑、`hemi-only` 必须非黑；若读数与背景无法区分，则该次实验作废而不是当成结论

第 3 条是我前两轮缺的关键一步——没有它，无效数据会被误读成发现。

目标仍在进行中。剩余：灰调真因（按上述方法重做）、任务执行效率与质量、computer use、GitHub Harness 调研、自动化测试扩展，以及桌宠的泛光/昼夜灯光/粒子实例

---

**User**

continue

**Assistant**

目标继续。上轮我作废的是「画布中心采样」那次实验；而更早那次（投影采样）的读数其实是有效的——因为 `hemi-only` 非黑恰好证明了采样点确实落在躯干上。

这留下一个仍然成立的强假设：**主光被自身阴影（shadow acne）整片吃掉，只剩半球光 → 58% 平坦灰**。上轮我用来「证伪」它的实验恰好是无效的那次，所以它并未被排除。本轮用带有效性断言的方法做判决。

**方法学有效的判决结果**（`sampleValid=True`，因为 hemi-only 非黑证明采样点确在躯干上）：

```
hemiOnly_shadowOn = #939495   ← 有效性基线
keyOnly_shadowOn  = #000000   ← 主光贡献 0
keyOnly_shadowOff = #000000   ← 关阴影后仍为 0 → 阴影假设被正式排除
all_shadowOff     = #939495   ← 全灯（关阴影）＝仅半球
```

所以：一盏强度 2.15、位于前上方的平行光，对一个朝向正面的白色胶囊**贡献恰好为零**。做最后一个判别：置空 toon 渐变贴图。

**根因找到，且方法学有效：**

```
hemiBaseline            = #939495   ← 有效性基线（点在躯干上）
keyOnly_withGradient    = #000000   ← 带渐变贴图：主光贡献 0
keyOnly_withoutGradient = #d8d8d8   ← 去掉渐变贴图：主光正常点亮
gradientFormat = 1022 (RGBFormat)   gradientSize = [3,1]   数据 [198,238,255] 正确
```

**toon 渐变贴图让平行光贡献恒为 0**。`RGBFormat` 在 three r152+ 已被移除——常量值还在，但渲染器不再映射为有效内部格式 → 贴图不完整 → 取样恒为 0 → 所有 `MeshToonMaterial` 的**平行光/点光贡献全部归零，只剩半球光**。这才是平坦发灰的真因，也解释了为何改档位数值 Δ=0（取样与内容无关）。

查当前代码并修复。

确认：**island 用的是 `RGBAFormat`（正确，不受影响）**，只有桌宠用了已移除的 `RGBFormat`。修复。

Verify the fix with the same methodologically-guarded probe.

**修复已验证，量化提升显著：**

| 指标 | 修复前 | 修复后 |
|---|---|---|
| 仅主光 | `#000000` | **`#d8d8d8`** ← 主光恢复 |
| 全部灯光 | `#939495`（58%） | **`#ffffff`**（100%）← 白色终于是白色 |

把字节布局抽成纯数据以便单测锁定，避免回归。

79 项桌宠测试通过。看画风是否真的变了（这次是主光恢复，应显著变亮）。

**画风发生了决定性改善**——修复前是灰蓝发脏的一团，现在呈**亮白身躯 + 浅蓝花瓣裙**，肤色干净、腮红与花冠清晰，注释里「花嫁少女」的意图终于呈现出来了。

跑最终门禁。

一个类型错误：`PET_TOON_RAMP` 在 Pet3D 中已不再直接使用（已被 `toonRampBytes()` 封装）。移除多余导入。

查到了灰调的**真正根因**并修复了它。这是前两轮失败之后、按修正后的方法学拿到的结果。

## 根因（已证实的完整证据链）

桌宠的 toon 渐变贴图用了 **`THREE.RGBFormat`**——这个常量在 **three r152+ 已被移除**（值还在，但渲染器不再映射为有效内部格式）。配合每 texel 3 字节的数据，贴图不完整 → **取样恒为 0** → 于是：

> `MeshToonMaterial` 的**所有平行光/点光贡献全部归零**，整只宠物只靠一盏半球光照到 58% → 平坦、发灰、发脏。

这同时解释了前两轮那个最费解的现象：**改渐变档位数值 Δ=0**——取样值与贴图内容无关，永远是 0。

**证据链**（这次带有效性断言：`hemi-only` 必须非黑，否则实验作废）：

```
hemiBaseline            = #939495   ← 有效性基线，证明采样点确在躯干上（sampleValid=True）
keyOnly_shadowOn        = #000000   ← 主光贡献 0
keyOnly_shadowOff       = #000000   ← 关阴影后仍为 0 → 阴影假设被正式排除
keyOnly_withoutGradient = #d8d8d8   ← 置空渐变贴图后主光立即恢复 → 锁定为贴图问题
gradientFormat = 1022 (RGBFormat)   gradientSize = [3,1]   数据 [198,238,255] 本身正确
```

## 修复

[Pet3D.ts](file:///d:/Downloads/Marguerite/webui/src/components/pet/Pet3D.ts#L109-L135) 改用 `RGBAFormat` + 12 字节 RGBA 布局（alpha=255），并把字节布局抽成 [petSpec.ts](file:///d:/Downloads/Marguerite/webui/src/components/pet/petSpec.ts) 的纯函数 `toonRampBytes()`，配 2 项新守卫测试（长度必须 12、alpha 必须 255、顺序 LOW→MID→HIGH 且单调递增）——防止再退回 RGB 布局。

## 验证（量化 + 视觉双确认）

| 指标 | 修复前 | 修复后 |
|---|---|---|
| 仅主光 | `#000000` | **`#d8d8d8`** |
| 全部灯光 | `#939495`（58%） | **`#ffffff`**（100%） |

截图：从**灰蓝发脏的一团**变为**亮白身躯 + 浅蓝花瓣裙**，肤色干净、腮红与花冠清晰——注释里「花嫁少女」的意图终于真正呈现。兽形（猫）同样受益（此前也一样平）。

**island 不受影响**：我用的是 `RGBAFormat`（已 grep 确认），所以岛屿一直是正确的——这也反向印证了诊断的针对性。

## 门禁
`typecheck` 零错误 · 桌宠单测 **79 项**（新增 2 项布局守卫）· 前端十项守卫全绿 + **3375 单测**通过。

## 附带说明
上一轮我作废的那次实验（画布中心采样）确实是无效的；这次补上了「有效性断言」这道校验，才让结论可信。这个教训我已经写进方法学：**读数与背景无法区分时，该次实验作废，不得当结论**。

目标仍在进行中。剩余：任务执行效率与质量、computer use、GitHub Harness 调研、自动化测试扩展，以及桌宠的泛光/昼夜灯光/粒子实例化/三档画质（子代理已给出带行

---

**User**

continue

**Assistant**

目标继续。上轮修复让主光恢复，但 `allLights = #ffffff` 意味着白色部件已**完全饱和**——可能从「灰」变成了「过曝白」，丢失明暗层次。这是紧接着必须验证的风险。

用投影采样测多个部件的亮度分布，判断是否过曝。

Overexposure confirmed: `torso`/`head` render at pure `#ffffff` — the toon three-band shading is entirely clipped away. Let me make lighting data-driven and calibrated.

Now add the import and the over-exposure guard tests.

Confirmed from three's shader source: `BRDF_Lambert = RECIPROCAL_PI * diffuseColor` — so the correct target total is ≈ π, not 1.0. Let me encode that and rebalance.

The point probes give inconsistent hues (green/cyan) — unreliable. Let me switch to a deterministic offscreen readback with aggregate statistics.

Multisampled default framebuffer makes `readPixels` undefined — that explains the garbage hues. Switching to `antialias:false` (quality low) with same-task readback plus validity assertions.

Valid samples now. Let me A/B the lighting numerically by patching the exported spec at runtime, then visually confirm with a PNG.

All k values identical — the measurement isn't responding to lighting. Decisive check: lights-off must go black, else the pipeline is broken.

Pipeline invalid — lights-off is still bright. Let me bypass module identity entirely and mutate the actual scene lights.

Pipeline validated (lights-off → 0.000, key×3 → 88.9% saturated). Now a real sweep on the actual scene lights.

Point-light math confirmed from source. Let me measure each light group's isolated contribution to derive a defensible margin.

Root cause isolated: **directional lights alone already clip** (blue dirOnly median 0.898 with 33% saturated). Rebalancing to a model peak of ~0.82 with point-light headroom.

Let me look at the actual rendered image — that's the decisive check.

Cat looks good. The humanoid's framing/head is the problem — let me get a full-body view to diagnose.

Now the real defect is visible: the humanoid's long hair engulfs the head and **hides the face/eyes entirely**. Let me read the humanoid builder.

Let me identify the occluder decisively — hide the bang and re-render.

Root cause confirmed: two giant eye-white spheres engulf the face, with iris/pupil buried inside. Let me check the beast's working pattern for reference.

Now I'll fix the root cause: eye geometry hardcoded as absolute constants while `headRadius` varies per skin. Let me add a data-driven eye layout.

Now update the beast builder to use the layout.

Now fix the beast to use the shared layout (its dark pupil plays the iris role) and drop the dead locals.

Now the humanoid eyes — the main fix.

Now fix the remaining `FACE_Z`/`pupilR` references by projecting facial features onto the head sphere.

Typecheck clean. Let me render and look at the result.

Face is now properly formed — irises, pupils, highlights, blush all visible. Let me check the full body.

Now the regression guards for the eye layout.

Cat unchanged (zero regression). Let me re-measure exposure with the new lighting.

Let me verify whether the fringe intrudes on the eyes — decisive A/B by hiding it.

Full frontend suite green: **326 files / 3413 passed** (baseline 3375). Now the fringe check.

Confirmed: the 7 fringe slices clip the eye tops. Let me make the fringe data-driven with a guard that its edge stays above the eyes.

Let me verify the fringe change actually took effect at runtime (not fooling myself).

Fringe verified at runtime. Let me run the gates.

While gates run, let me verify the island workspace items from the goal are actually present.

All gates green. Let me record the findings for continuity.

Now let me verify the island's visual state directly (goal item #2).

Found something important: the app shows **DISCONNECTED**. Let me check the gateway connection.

The dev server targets the dead default port while the live gateway is on 18801. Let me make the dev proxy self-healing instead of silently breaking.

Discovery worked. Let me verify the app is now connected and the island populated.

The island is connected and honest (no data → no buildings). Its visual style is the remaining explicit goal item — currently flat low-poly, not the 唯美 look. Let me examine its sky/water construction.

Let me verify a suspected sky-mapping defect empirically — first checking whether I can decode screenshots.

Let me settle this decisively by recoloring the palette at runtime to map which region is water vs sky.

The experiment disproves my hypothesis — the blue is **water** (~85% of frame), not sky. No defect to fix there. Let me verify the build still works with the config change.

本轮完成情况：

## 桌宠（three.js）— 修掉三处真实缺陷

**先立可信的测量管线**（这一步救了后面所有结论）：`gl.readPixels` 读默认帧缓冲在 `antialias:true`（多重采样）下结果未定义，实测读出绿/青色等与材质无关的值——据此得出的「过曝 33%」是假的。改用 `quality:'low'` + 同任务读回，并加**判决实验**（`lightsOff` 必须 median=0.000、`key×3` 必须更饱和）。正是它暴露出前两轮的「过曝测量」全部无效。

1. **平行光过曝把卡通三段裁平**：依 three 源码，`BRDF_Lambert = RECIPROCAL_PI × diffuseColor`，纯白表面亮度 = `(ambient + Σdirect×档位)/π` —— **总量目标是 π 而非 1**。分组实测确认是 `dirOnly` 自己就裁平（blue median 0.898/33% 饱和）。改为 [PET_LIGHTING](file:///d:/Downloads/Marguerite/webui/src/components/pet/petSpec.ts) 数据驱动 + `estimateExposure()` 守卫，blue 饱和 **41.6% → 13.8%**，直方图出现三段分界。
2. **人形「没有脸」**（本轮最大缺陷）：眼白半径写死绝对常量 `0.17×1.35=0.23`，而 `headRadius` 只有 0.48 → **两眼白球直径 0.46 > 眼心距 0.32，融成一坨白球盖住整张脸**；虹膜 Z 偏移仅 0.002 ≪ 0.23 → **虹膜/瞳孔/高光全被眼白吞没**。改为 [PET_EYE](file:///d:/Downloads/Marguerite/webui/src/components/pet/petSpec.ts#L435-L491) 比例表 + `eyeLayout()` 纯函数（比例取兽形现值 `14/52`、`8/14` → **猫零回归**，截图比对确认）。
3. **齐刘海把眼睛切成半圆**：切片底缘落到 `y=-0.025`，比眼白顶端 0.172 低 0.20。改为 `HUMANOID_FRINGE` + `fringeBottomY()`/`humanoidEyeTopY()` 守卫。顺带把面部部件从常数 `FACE_Z` 改为 [faceZ(x,y)](file:///d:/Downloads/Marguerite/webui/src/components/pet/Pet3D.ts#L749-L758) 球面投影。

截图复核：人形由「白球+下巴」变为完整少女脸（大眼/虹膜/瞳孔/双高光/眉/腮红）。

## 开发环境：修掉「假断连」

应用显示 **DISCONNECTED** —— Vite 代理指向默认 18790（无人监听），而活的网关在 **18801**。已在 [vite.config.ts](file:///d:/Downloads/Marguerite/webui/vite.config.ts#L35-L48) 做**回环网关自发现**（env 覆盖 → 常规端口 → 18790..18813 探测），启动日志确认 `proxying to 127.0.0.1:18801`，侧边栏随即出现真实会话数据。

## 岛屿：核查而非盲改

- 点击建筑 → 详情面板**确实工作**（`Main keep / session / Status Idle / Detail idle / Focus`）。
- 我怀疑天空渐变贴图 UV 写错（注释说「v=0 → 地平线」），做了**判决实验**：运行时把 `palette.water` 改红、`cloud` 改绿 —— 结果**画面 85% 是水面、天空只占顶部约 10%**，假设被推翻，因此**没有改**。这条实验也写进了记忆，避免下次再误判。

## 门禁
桌宠单测 **79 → 125**；前端全量 **326 文件 / 3421 passed**（基线 3375）；typecheck 十项守卫全绿；`npm run build` dist 285 文件校验通过。daemon(18801) 与 dev server(5173) 均在运行。

## 未完成（目标仍在推进）
岛屿视觉风格向《我们的岛》唯美画风靠拢仍**未动** —— 实测表明它是「水面为主 + 薄天空带」的低多边形立体模型，要提升需要一轮美术方向调整（水色分层、地平线雾带、地形边缘柔化、暖色调），属于主观且面较大的工作；目标里的缓存命中率、记忆、computer use、Harness 调研等条目也仍在队列中

---

**User**

continue

**Assistant**

Continuing with the island's visual style — the largest remaining named item. Let me read the water and terrain builders first.

Now let me implement the water depth gradient — the highest-impact element since water fills ~85% of the frame.

Now the pure color function and the spec invariant.

Now apply vertex colors in the water builder.

Now update `applySky` so the material color is a day/night tint rather than the base water color.

Now the spec invariant so a bad palette can't silently break the gradient.

The water washed out — vertex colors are written as raw sRGB bytes but three treats vertex colors as **linear**. Let me convert properly.

The lagoon gradient is now visible. Let me verify it numerically rather than by eye.

Radial gradient confirmed numerically (near-shore lum 169.8 → far 144.0). Let me also make the night tint a pure, testable function since I changed it.

Gates green (3428 tests, build verified). Now the other jarring element: the island's rim crushes to near-black. Let me add a soft fill light.

Now the pure fill-direction function and the light itself.

The fill light didn't visibly change the rim. Let me measure the rim colors to identify what the dark band actually is.

The rim isn't crushed after all (shadowed grass is #627468, lum 111 — normal shading). Let me A/B the fill light honestly rather than keep it on a misdiagnosis.

Zero effect — the fill light isn't reaching the scene. Let me find out why.

Let me check whether `DEFAULT_ISLAND_SPEC` is actually the same object the view uses.

Found the real cause: after HMR, my runtime import gets a **different module instance** than the app's — so those mutations never reached the render. My A/B was invalid. Let me redo it properly via source + reload.

Run-to-run variance (time-of-day drift) is the same magnitude as the effect. Let me pin the sky by disabling auto day/night.

A/B now clean with the sky pinned — the fill light lifts shaded regions by **+13.7%** (dark_mean 87.7 → 99.8), a real effect. Restoring it.

Now the final gates for this batch.

While gates run, let me record the methodology lesson from this turn.

All gates green (3432 tests). Final visual confirmation.

本轮继续推进目标中的**岛屿唯美画风**（此前唯一未动的点名项），全部改动都有实测证据。

## 先测清楚「画面里到底是什么」

把 `palette.water` 运行时改红 → 实测**水面占画面约 85%**，天空只占顶部约 10%。所以岛屿的唯美度几乎由**水的层次**决定，而此前水面是**单色 + 雾**，近岸与远海只有雾造成的亮度差。

## 改动一：水体径向色阶（核心）

新增 `palette.waterShallow` + [waterColorAt()](file:///d:/Downloads/Marguerite/webui/src/components/island/islandSim.ts#L237-L242)（浅滩 0~30% → 主体海色 → 远海靛蓝），在 [buildWater](file:///d:/Downloads/Marguerite/webui/src/components/island/islandBuilders.ts#L240-L280) 写入逐顶点色，`applySky` 只保留昼夜染色。

- 径向实测：**近岸 lum 169.8 → 远海 144.0**，层次成立
- 中途踩到并修掉一个真实缺陷：**顶点色必须写线性分量**（three 不对顶点色做 sRGB 解码），第一版直接写调色板 sRGB 字节 → 整片海发灰发白，截图立刻看出来

## 改动二：逆光补光

新增 `lighting.fillIntensity` + [fillDirection()](file:///d:/Downloads/Marguerite/webui/src/components/island/islandSim.ts#L260-L264)（太阳水平对侧、不投影）。固定日照后 A/B 实测：暗部均值 **87.7 → 99.8（+13.7%）**，受光面几乎不变（主光:补光 ≈ 3.7:1）。

## 两个必须记录的方法论教训

1. **HMR 之后，运行时改写动态 import 到的模块不再等于应用实例**（Vite 用 `...ts?t=` 重导入）。症状是画面**逐像素不变**。我据此做的前一轮 A/B 是无效的——判据是「连 `ambientDay=0` 都不改变画面就说明没传到」，改用**改源码 + 整页 reload** 重做才拿到可信数据。
2. **A/B 必须固定日照**：自动昼夜让跨次加载的中位亮度在 205.9↔221.8 之间漂，漂移量与待测效果同量级。脚本里点掉 Auto day/night 后才可信。

## 一个被推翻的自我误判

我曾判定岛缘有「近黑描边」并据此加补光。**实测否定**：背光草地 `#627468`（lum 111）vs 受光 `#c6e9b5`（lum 222）——对比正常，不是缺陷。补光保留的唯一理由是 A/B 证明它确实柔化阴影，注释里已写明。

## 契约守卫
- `islandSpec` 新增配色不变量 **`waterShallow > water > waterDeep`（亮度）**，热插拔皮肤（暮岛）同样受约束
- `islandSim` 新增纯函数 `luminance()`；岛屿单测 **95 → 106**

## 门禁
typecheck 十项守卫全绿；全量 **326 文件 / 3432 passed**；`npm run build` dist 285 文件校验通过。daemon(18801) 与 dev server(5173) 均在运行。

## 仍未完成（目标保持活跃）
- 岛屿：草地顶点色同样是「sRGB 字节当线性用」的偏亮问题（现状可接受，改动会显著改变地形观感，未动）；建筑造型/植被仍偏低多边形
- 目标其余条目：缓存命中率、记忆、智能体神经元、任务执行效率与质量、computer use、GitHub Harness 调研、自动化测试增强

---

**User**

continue

**Assistant**

Let me inspect the island's current interaction surface to find real gaps.

Now let me add keyboard navigation — a real interaction gap (no keyboard support at all). First the pure key→command mapping.

Now expose camera deltas from `Island3D`.

Now wire it into the view with a focusable stage and Esc handling.

Now the stage element needs to be focusable and bound to the handler.

Now tests for the key mapping.

Now end-to-end verification that keyboard navigation actually works in the browser.

Both new keyboard e2e tests pass. Final build gate.

One refinement: in 2D fallback there's no camera, so arrow keys shouldn't be swallowed.

本轮继续推进「为岛屿工作空间添加更多交互细节」，补上了一处真实硬缺口。

## 缺口：岛屿此前**只有指针交互**

拖拽/滚轮/右拖之外没有任何键盘路径——键盘用户与需要精细微调的用户完全无法操作。对「满足所有职业用户的需求」这是一处实打实的缺失。

## 实现：纯函数映射 + 单点转发

- [ISLAND_KEYBOARD + keyboardCameraCommand()](file:///d:/Downloads/Marguerite/webui/src/components/island/islandSim.ts#L426-L476)：方向键绕行（左右改 yaw、上下改 pitch）、`Shift+方向键`平移、`+`/`=` 拉近、`-`/`_` 拉远、`0` 复位；**其余键（含 Esc）返回 `null`**，不抢上层
- [Island3D.applyCameraCommand()](file:///d:/Downloads/Marguerite/webui/src/components/island/Island3D.ts#L446-L466)：与指针交互**共用同一套 `cameraGoal` + 阻尼收敛**，所以手感一致，且同样受 `islandCameraLimits` 约束（不会翻面/穿地/飞出岛域）
- [IslandView](file:///d:/Downloads/Marguerite/webui/src/views/IslandView.vue#L292-L300)：舞台加 `tabindex="0"` + `role="application"` + `@keydown`；**Esc 关闭详情面板**；焦点环用主题 `--focus-ring`；2D 降级时**不吞键**（让方向键回落到页面滚动，不制造「按了没反应」）
- 6 语言 `island.controls.hint` 同步补键盘说明（改既有键，键位对齐守卫仍绿）

顺带被守卫拦下一次真实错误：我最初写 `var(--color-accent)`——该 token **不存在**，颜色守卫直接报「undefined CSS token」。改用主题既有的 `--focus-ring`。

## 证据

**单测**（岛屿 106 → 112）：键位方向不串扰、Shift 平移、`=`/`_` 与 `+`/`-` 等价（否则主键盘按不出来）、其余键返回 null、**疯狂按键 200 轮后相机仍在限制内**、步长为正。

**真实浏览器端到端**（固定日照消除漂移）：

| 检查 | 结果 |
|---|---|
| 舞台可聚焦 / 获得焦点 | ✓ |
| 方向键后画面差 | 5.54 |
| 按 `0` 复位后与初始差 | 0.64（远小于绕行） |
| `-` 缩放后画面差 | 28.28 |
| 点建筑开面板 → Esc 关闭 | ✓ |

**仓库 e2e**：新增 [两条用例](file:///d:/Downloads/Marguerite/webui/e2e/island.spec.ts#L215-L259)（键盘可达 + 键盘导航）均通过。全量 e2e 12 条中 11 通过 / 1 跳过；其中「岛屿可嵌入工作台面板」在并行下 flaky，**单独复跑通过**（既有并行时序 flake，非本次引入，已核对）。

**门禁**：typecheck 十项守卫全绿；全量 **326 文件 / 3438 passed**；`npm run build` dist 285 文件校验通过。daemon(18801) 与 dev server(5173) 均在运行。

## 目标仍活跃
岛屿仍可继续：视觉上草地顶点色的线性化、建筑造型偏低多边形；以及目标里尚未开展的缓存命中率、记忆、智能体神经元、任务执行效率与质量、computer use、GitHub Harness 调研、自动化测试

---

**User**

continue

**Assistant**

Let me check the previously-identified cache gap: `observe_stable_prefix` having no production caller.

Found a concrete defect. Let me confirm how the prefix hash is consumed.

Confirmed a concrete defect: `stable_prefix_text` includes **all** System messages, but the volatile memory-recall segment is inserted mid-sequence — so the "stable prefix" hash changes every turn and `note_prefix` can never report reuse.

The fix works end-to-end. Let me run the full Rust gate.

Important consistency issue: `warmup` hashes *all* System messages while the real request now hashes only the leading run — the warmup credit would never match. Let me check its test.

Let me make the boundary a single source of truth so the three call sites can't drift apart.

Now a test locking the three-consumer consistency, plus the earlier full-suite result.

All 51 prefix tests pass. Now the full gate.

2624 tests pass, but clippy has 2 warnings — the gate requires zero. Let me fix them.

Clippy clean. Let me record the finding and confirm the environment.

本轮转向目标里的「**提高缓存命中率**」，找到并修掉一个真缺陷。

## 缺陷：缓存前缀复用指标**结构性失效**（`prefix_saved_tokens` 永远为 0）

`context::optimize::stable_prefix_text` 此前把**所有** System 消息拼在一起。但装配层是刻意把「记忆召回 / 经验提示 / 路由片段」作为 **mid-sequence System**（首个 User 之后）插进去的——它们**逐轮变化**。

而 [chat_complete_cached](file:///d:/Downloads/Marguerite/core/src/model/llm.rs#L939-L946) 拿这段文本的哈希喂 `PrefixCache::note_prefix`，后者以「该指纹是否出现过」判定复用：

```
指纹每轮都不同 → 永远判「新前缀」→ prefix_saved_tokens 恒为 0
```

连带污染两处：`prefix_cacheable_ratio`（CLI 诊断）把 volatile 段算成「可缓存的稳定前缀」而**虚高**；`stable_prefix_key`（团队共享缓存键）同理不稳定。

**佐证**：仓库里早有一条测试 `compacted_memory_lands_in_volatile_zone_not_prefix_head`——「记忆压缩必须落在 volatile 区、不进前缀头」的设计意图早就写死了，**只有度量口径没跟上**。

## 修复：把边界收敛成单一事实源

新增 [leading_stable_prefix()](file:///d:/Downloads/Marguerite/core/src/context/optimize.rs#L11-L24)（开头连续的 System 消息 = 稳定前缀的**唯一权威切分**），三处消费方全部改为调用它——`reorder_stable_prefix`（重排边界）、`stable_prefix_text`（指纹/token 口径）、`model::llm::warmup`（预热发送范围）。**谁都不许再自己数一遍**，否则三者会再次漂移。

顺带修掉一处我自己的改动引入的不一致：`warmup` 原本把**所有** System（含 volatile 召回）发去预热并按「全部 System」算指纹，与真实请求的新口径不同 → 预热登记的前缀永远匹配不上、收益计不上。改为只预热 leading run（也省掉白烧的 prefill）。

`Team::run` 走的是 `scope.observe(&[sys_msg])`（单条 System），本就不受影响——缺陷只在主 LLM 路径，修复范围精准。

## 证据

新增 6 项守卫，最关键的是**端到端复现生产判定链**：

```
stable_prefix_reuse_is_observable_through_note_prefix
  → volatile 召回换成完全不同的内容后，第二次 note_prefix 必须判「复用」
  → 且 prefix_saved_tokens > 0        （修复前此断言必失败）
```

其余：`stable_prefix_fingerprint_survives_volatile_recall_changes`、`stable_prefix_key_ignores_mid_sequence_volatile_system`、`leading_run_boundary_is_shared_by_all_consumers`（三消费方边界一致 + **预热指纹 == 真实请求指纹**）。

**门禁**：core 单测 **2618 → 2624 passed / 0 failed / 17 ignored**；`cargo clippy -p marguerite-core --all-targets` **0 警告**（首轮报 2 个 `useless_vec`，已修）。daemon(18801) 与 dev server(5173) 均在运行。

## 仍未做（已写进记忆）
`PrefixCacheTracker::observe_stable_prefix`（`cache.status.stable_prefix_drift` 的数据源）**仍无生产调用者**，该字段恒为 0。补它需要先定**作用域口径**：同一 agent 配置下不变前缀应恒等，但一个进程里跑多种 agent 配置时 leading System 合法地不同，全局计数器会误报——建议按 agent 配置指纹分桶后再接线。

目标其余条目（记忆、智能体神经元、任务执行效率与质量、computer use、自动化测试增强、岛屿视觉继续打磨）保持

---

**User**

continue

**Assistant**

Let me finish the island visual work — the grass is the only element using the wrong color space, which is why it renders pale mint instead of the palette green.

---

**User**

浪费了我很多Token，马上给我修复你通过图片能看出来的问题

**Assistant**

Error: Insufficient Balance (request_id: 1b41f8ce-07e7-46b4-8892-257753d4c2ff) (Model Provider Error Code: invalid_request_error, HTTP Status: 402)

---

**User**

继续

**Assistant**

从截图里能直接判定的缺陷都已修好，并拿到了可复现的根因证据。

## 改了什么

**1. 两个浮层同时打开、互相叠压（截图 7）** — [ChatComposer.vue](file:///d:/Downloads/Marguerite/webui/src/components/chat/ChatComposer.vue#L551-L582)
输入区 7 个浮层原本是 7 个独立 `ref`，「互斥」靠零散 watch 手工维护，只覆盖了 Add/More/RunMode。改成**单槽状态** `activePopover`，写入即抢占，互斥变成结构性的。回归测试复现你截图里的操作顺序（先开「执行模式与路由」再点「模式与能力」），断言前者必须被关掉。

**2. 页脚「省前缀 token 0（复用 8 次）」自相矛盾** — [cache/mod.rs](file:///d:/Downloads/Marguerite/core/src/cache/mod.rs#L315-L344)
根因：没有稳定前缀的请求，哈希都是同一个空串哈希，于是每次都被记成「复用一次」，省下的 token 永远是 0。现在 `prefix_tokens == 0` 直接不计复用——没有字节被复用，就没有节省可记。

**3. 搜索 0 结果、抓取永远空正文（截图里 4×19s 检索 + 6 次空转 fetch）** — 这是本轮挖到的最深的根因
用临时诊断测试直接量出：`Target.createTarget(url)` 在这台机器的 Chrome 上**根本不导航**，目标停在 `about:blank`（probe: `url=about:blank / nodes=3 / html=39`），整条内置浏览器通道静默失效。修了三层：
- [mod.rs](file:///d:/Downloads/Marguerite/core/src/browser/mod.rs#L386-L400)：`Page.enable` 后**显式 `Page.navigate`**
- [collect.rs](file:///d:/Downloads/Marguerite/core/src/browser/collect.rs#L51-L73)：`innerText` 再加 `textContent` 兜底（实测该环境 `innerText` 恒为 0，`textContent` 有 169 字符）
- 固定 sleep 换成有界就绪轮询；真没正文就明确报错触发回退，不再「成功但空内容」骗模型重试

修后实测：`url=https://threejs.org/` 标题正常、正文 255 字符（修前恒为 0）。

## 门禁实况（不粉饰）

- `cargo test -p marguerite-core --lib` → **3579 passed / 0 failed / 19 ignored**
- chat 目录单测 → **457 passed**
- `vue-tsc --noEmit` → 干净；架构/聊天安全/i18n/RPC 契约/主题/动效/注入等守卫全过
- **`npm run typecheck` 目前是红的，但不是我造成的**：`MargueriteSky.vue`、`marguerite-night/world.css` 是 23:48–23:56 由另一个会话新建的未跟踪文件，含裸色值，撞了颜色守卫。我没有动它们，避免写入冲突
- `cargo clippy` 剩 **3 条既有警告**（`tui/workbench/state.rs` 的 `large_enum_variant`×2、`usage/mod.rs` 的 `too_many_arguments`），都在我未触碰的模块，修它们要改枚举装箱/签名，超出本次范围

## 没解决的

- **前端工程师 120s timeout 零产出**：截图里它只发了 2 次工具调用就静默挂到超时，需要运行时日志才能定位（是模型侧挂起还是成员预算问题），我没有证据前不动它
- 截图里的 **19.167s** 是已发布 0.2.16 二进制里的表现；当前源码同路径实测 1.5s，且浏览器通道已修好——但要你重装新构建才会消失

---

**User**

continue

**Assistant**

I'll start by loading the browser automation skill, then inspect the page.

已按要求在浏览器中完成全部检查（仅访问了给定 URL，未修改任何文件）。以下为实测观察，包含截图、DOM 几何测量与控制台记录。

**页面与地址**
- 访问 `http://localhost:5199/island` 后地址被前端路由重定向为 `http://localhost:5199/control/island`。
- 页面标题精确为：`Island Workspace — Marguerite`。
- 视口 1272×868，页面无滚动（全页截图高 868），左侧为 Marguerite 导航栏，右侧为 Island 工作区。

**首屏渲染（等待 5 秒后）**
- 3D 场景正常渲染，画布非黑屏、非空白：canvas 尺寸 898×672，位于 x=317、y=142 至 x=1215、y=814。
- 可见内容：青绿海水与浅色沙滩环、绿色岛体、云层天空渐变；主建筑为蓝色穹顶+石墙（金色壁柱）的主堡，周围有木质塔吊/棚屋、小卖亭（红顶）、树木与礁石。
- 浮动的 HTML 标签按钮共 4 个，位于建筑上方：`session`、`construction:workshop-tower`、`construction:depot-annex`、`construction:finished-kiosk`。其中后两个在首屏中挨得很近（x 613–755 与 736–883，y 527 与 545，纵向仅差 18px、高度 21px），存在轻微重叠拥挤。
- 顶部栏可见（y 0–53）：折叠/禅模式按钮、"CONNECTING" 状态胶囊、音乐按钮、English、主题、聊天图标。
- Island 标题栏可见（y 53–142）：标题、说明文字、`Idle`/`Full 3D`/`Offline` 三个状态胶囊、"Open in workbench" 按钮；标题栏高度 89，文字无截断。
- 画布内还有：左上提示胶囊"Click a building to inspect its live data"、右上图例"On the island"（Main keep 1 / Construction site 3，x 1032–1200、y 156–248）、底部控制条（Reset view、Focus、Auto day/night 复选框、Build day 滑块=12、Skin=verdant(翠屿)、"No run data yet — start a task and the island will build itself." 及操作说明）。
- 没有任何 "fallback to 2D"、WebGL 警告胶囊或错误横幅；模式胶囊显示 `Full 3D`。页面上另有一个覆盖全屏的 `canvas.music-viz`（透明，用于音乐可视化），不属于渲染异常。
- 截图已保存为 `island-step2-fullpage.png`。

**点击核心标签后**
- 点击了第一个标签 `session`（位于主堡穹顶上方），等待 1 秒。截图保存为 `island-step3-after-click.png`，随后再次截图为 `island-step4-panel.png`。
- 相机自动聚焦并大幅拉近到主堡，视野由整岛全景变为穹顶特写；这是点击标签的预期聚焦行为。
- 期间场景由白天变为黑夜又回到白天：因为 `Auto day/night` 处于勾选状态（滑块仍为 12、皮肤仍为 verdant），属于昼夜自动循环，不是渲染失败。
- 左上角提示胶囊"Click a building to inspect its live data"在面板打开后从 DOM 中消失。

**详情面板**
- 面板为 `aside.island-detail`，位置 x=331–571、y=156–337（宽 240、高 180.5），绝对定位覆盖在 3D 画布左上角。
- 字段：小标题 `Main keep`（类型行）、大标题 `session`、键值行 `Status = Idle`、`Session = —`（破折号表示空）、`Detail = idle`，底部整宽 `Focus` 按钮，右上角 `×` 关闭按钮。
- 无文字裁剪/溢出：面板内所有元素的 scrollWidth 与 clientWidth 完全相等（标题 210/210，三行 210/210），面板 `overflow: visible`、无 max-height，内容底边 324 与面板底边 337 之间留有内边距。
- 与顶部栏（y 0–53）、Island 标题栏（y 53–142）、右上图例（y 156–248，x 1032–1200）、底部控制条（y 689–800）均无重叠；仅覆盖 3D 画布内容。
- 需要注意的相邻问题：聚焦后浮动标签未按画布区域裁剪。`session` 标签移到 x=739、y=65，已完全落在标题栏覆盖区内（`elementFromPoint(760,75)` 命中 `H1.island-bar__title`，即被标题栏遮挡不可见）；`construction:workshop-tower` 标签位于 y=129–150，其顶部约 13px 被标题栏底边（142）遮住，截图中只剩被切断的白色胶囊残影。

**控制台**
- 无 WebGL、着色器、three.js 报错；只有 2 条弃用警告：
  - `THREE.Clock: This module has been deprecated. Please use THREE.Timer instead.`（来自 [Island3D.ts](file:///d:/Downloads/Marguerite/src/components/island/Island3D.ts#L107)）
  - `THREE.WebGLShadowMap: PCFSoftShadowMap has been deprecated. Using PCFShadowMap instead.`（渲染循环 [Island3D.ts](file:///d:/Downloads/Marguerite/src/components/island/Island3D.ts#L589)）
- 另有后端连接类问题（约 10 秒后出现）：`[warn] [useAgentOptions] agents.list error: waitForConnection timed out after 10000ms` 与 `[error] [useSessions] sessions.list error: waitForConnection timed out after 10000ms`；后者导致左侧栏底部出现可见的 "Unable to load tasks / Reload tasks" 错误块，配合顶部 "CONNECTING" 胶囊，说明网关未连通。

**结论**
- 3D 岛屿（地形、海水、建筑）渲染正常，无黑屏、无 2D 回退、无 WebGL 错误；唯一实质性界面缺陷是聚焦缩放后建筑标签会溢出画布并被标题栏遮挡（`session` 完全不可见、`construction:workshop-tower` 被截去顶部），以及标签之间在首屏存在轻微重叠。

I'll start by reviewing the browser automation skill, then work through the verification steps.

已完成复检，未修改任何文件。说明：访问 `/island` 后被前端路由重定向到 `http://localhost:5199/control/island`（页面标题 Island Workspace — Marguerite），后续测量均在该页面进行；视口 1272×868。

**关键基准矩形**
- 画布 `.island-canvas`：left 317.2、top 142.4、right 1214.8、bottom 814.6，尺寸 897.5×672.2
- 顶部 header（`main header`）：top 53.4、bottom 142.4，底边与画布顶边完全重合
- 已点击 “Auto day/night” 复选框（原 checked=true）取消自动昼夜，等待 1s 后截图；截图显示处于未勾选状态

**取消昼夜后（缩放前）的标签测量**

| 标签文本 | 位置 (left, top) | 尺寸 | 底边/右边 | 是否溢出画布 | 是否被画布顶边裁切 |
|---|---|---|---|---|---|
| session | 738.6, 324.0 | 55.3×21.4 | 793.9 / 345.3 | 否 | 否 |
| construction:workshop-tower | 699.1, 307.9 | 158.0×21.4 | 857.1 / 329.3 | 否 | 否 |
| construction:depot-annex | 613.1, 527.0 | 141.5×21.4 | 754.6 / 548.3 | 否 | 否 |
| construction:finished-kiosk | 736.1, 545.1 | 147.0×21.4 | 883.1 / 566.5 | 否 | 否 |

- 4 个标签全部 `display:block`、`visibility:visible`、`opacity:1`，与画布交集面积等于自身面积（1183/3380/3027/3145 px²），即完全落在画布内。
- 被画布顶边裁切：否（0 个）。最靠上的标签顶部为 307.9，距画布顶边 165.5px；也均未触碰 header（header 底边 142.4）。
- 另一个可视问题：`session` 与 `construction:workshop-tower` 互相重叠，重叠区 x 738.6–793.9、y 324.0–329.3，约 5.3px 高、293 px²（约占 session 标签 25%），截图中 session 文字被上层标签遮住一部分。这是标签互压，不是画布裁切。

**点击主城标签后（缩放后）测量**
- 点击文本为 “session” 的主城标签成功，弹出 “Main keep / session / Status: Idle / Session: — / Detail: idle” 详情面板，相机拉近，等待 1.5s 后截图。
- 缩放后仅 2 个标签可见：
  - construction:depot-annex：(429.1, 691.5)，141.5×21.4，右 570.6、下 712.9
  - construction:finished-kiosk：(842.3, 770.2)，147.0×21.4，右 989.3、下 791.6
- 两个可见标签均完整位于画布内（最高 bottom 791.6 < 814.6，最右 989.3 < 1214.8），与画布交集面积 3027 / 3145 px²，等于自身面积。
- 是否有标签被部分裁切：否（0 个）。
- 是否有标签与顶部栏/header 重叠：否（最近标签 top=691.5，远低于 header 底边 142.4）。
- DOM 中存在但零面积的标签：有 2 个 —— session、construction:workshop-tower。它们的 `getBoundingClientRect()` 均为 0×0、`display:none`（computed `visibility` 仍为 visible），`areaInCanvas`=0；属于被彻底隐藏（display:none），不是“渲染出来但可视面积为 0”的残留标签。没有发现“可见却零面积”的标签。

**控制台信息**
- `THREE.Clock: This module has been deprecated`：未出现（否）。
- `THREE.WebGLShadowMap: PCFSoftShadowMap has been deprecated`：未出现（否）。
- 控制台共 9 条记录，除需忽略的连接类信息外：
  - 6 条 three.js 时钟相关 TypeError：3 条 `Cannot read properties of undefined (reading 'getDelta')`（tick 与 setPaused 调用栈）、2 条 `this.takeDelta is not a function`（tick）、1 条同源 setPaused 报错；来源均为 `Island3D.ts?t=1792771884446 / ...892864 / ...921182 / ...929854`。
  - 1 条 `net::ERR_ABORTED http://localhost:5199/api/system/update`（UpdateBanner.vue 轮询）。
  - 2 条 `waitForConnection timed out after 10000ms`（useAgentOptions `agents.list`、useSessions `sessions.list`），按要求忽略。
- 当前实际加载的模块版本是 `Island3D.ts?t=1792771943166`，比上述报错引用的版本都新；重新加载同一 URL 并等待 5s 后，控制台条数未增加（仍为 9 条），说明这些 getDelta/takeDelta 报错是修复过程中早期 HMR 版本遗留的历史记录，当前版本在 5s 内未再抛出新的同类错误。

**结论**
- 画布顶部裁切问题：已不存在（缩放前、缩放后均 0 个标签越界）。
- 缩放后与顶栏/header 重叠：无。
- 可见但画布内可视面积为 0 的标签：无（2 个是 display:none 的隐藏节点）。
- 两个目标 deprecation 警告：均未再出现。
- 仍需关注：`session` 与 `construction:workshop-tower` 标签在未缩放视角下互压约 293 px²；以及控制台里遗留的 three.js 时钟 API TypeError 历史记录（当前版本未复现）。

I'll start by loading the browser automation skill, then perform the verification steps.

**验证结论**
本轮为一次完整、独立的实测（浏览器自动化 + 页面内 getBoundingClientRect 采样 + 控制台抓取），未修改任何文件，只访问了 `http://localhost:5199/island`（实际落到 `/control/island`）。结论：标签无任何重叠，Island3D 相关错误为 0，两个 three.js 弃用警告均未出现。

**加载方式说明（需如实标注）**
- 通过自动化按键发送 `Control+Shift+R` 未真正触发重载（页面 `window` 状态仍存在、变量未被清空），故改用同 URL 的完整文档导航 `http://localhost:5199/island` 强制全新加载，并二次确认旧 `window.__probe` 已消失、复选框恢复默认勾选，等效于“干净冷加载”。
- 冷加载后等待 6 秒，控制台初次读取为 `(none)`，无任何残留 HMR 日志。
- 为确认控制台确实在采集（而非空挂），我注入了一条 `console.log('__capture_probe__')`，随后被正常捕获；该条为唯一非应用日志，统计时已排除。

**标签矩形（视口 1272×868，scroll=0，单位 px）**
- `construction:workshop-tower`：x 699.10，y 307.88，w 158.02，h 21.39（right 857.12 / bottom 329.27）
- `session`：x 738.59，y 331.88，w 55.30，h 21.39（bottom 353.27）
- `construction:depot-annex`：x 613.08，y 526.95，w 141.53，h 21.39（bottom 548.34）
- `construction:finished-kiosk`：x 736.09，y 550.95，w 147.02，h 21.39（bottom 572.34）
- 共同样式：`display:block`、`visibility:visible`、`opacity:1`、`font-size:11px`，4 个全部可见（`visibleCount=4`，无隐藏项）。

**画布矩形**
- `.island-canvas`：元素为 `DIV`，x 317.23，y 142.41，w 897.53，h 672.17，中心 (766.00, 478.49)。
- 全部 4 个标签均位于画布内部范围内，未超出画布边界。

**重叠计算（可见标签两两组合，共 6 对）**
- `workshop-tower × session`：X 交叠 55.29，Y 交叠 0，面积 0 px²，垂直间隙 2.61
- `workshop-tower × depot-annex`：X 55.51，Y 0，面积 0 px²，垂直间隙 197.68
- `workshop-tower × finished-kiosk`：X 121.03，Y 0，面积 0 px²，垂直间隙 221.68
- `session × depot-annex`：X 16.02，Y 0，面积 0 px²，垂直间隙 173.68
- `session × finished-kiosk`：X 55.29，Y 0，面积 0 px²，垂直间隙 197.68
- `depot-annex × finished-kiosk`：X 18.52，Y 0，面积 0 px²，垂直间隙 2.61
- 结果：6 对交叠面积全部为 0 px²，不存在任何大于 0 px² 的重叠；最紧的一对仍有 2.61 px 垂直间距。

**控制台（最终共 4 条，已排除我的探针后为 3 条）**
- (a) 栈中提到 Island3D（`takeDelta`、`getDelta` 等）的错误：0 条，完全没有出现。
- (b) `THREE.Clock` 或 `PCFSoftShadowMap` 弃用警告：均未出现，0 条相关 warn。
- (c) 排除网络/后端类后的控制台错误总数：0 条。被排除的 3 条为：`net::ERR_ABORTED http://localhost:5199/api/system/update`（UpdateBanner.vue:80）、`[useAgentOptions] agents.list error: waitForConnection timed out after 10000ms`（warning）、`[useSessions] sessions.list error: waitForConnection timed out after 10000ms`。
- 顶栏显示的 `CONNECTING` / `Offline` 与“Unable to load tasks”对应上述后端未连通问题，与本次标签/Island3D 改动无关。

**截图**
- 最终态截图已保存：`island-verify-final.png`（1440×981 视口截图），画面为白天场景、`Auto day/night` 复选框已取消勾选、4 个标签清晰可见且互不压盖；另有一张过程截图 `island-verify.png`。

---

**User**

继续

**User**

先设计好蜂群的输出与工具调用查看，每个蜂群都有自己的卡片点进去能看见代理的分工和动作、调用、输出，专家团和智能体的也要优化相关设计与排版，不管是调动什么工具、输出什么都要美化，进行单独的美化输出设计与格式、显示方式。

**Assistant**

蜂群和专家团的输出查看界面已经重做完成，工具调用与输出改为按内容类型分别美化显示。

## 设计：三层结构

**第一层 · 编排卡** — [OrchestrationRunCard.vue](file:///d:/Downloads/Marguerite/webui/src/components/chat/OrchestrationRunCard.vue)  
一次编排对应一张卡（蜂群、团队、专家团、子智能体共用），卡头是形态徽标、目标、整体状态、成员数、调用数和耗时；失败成员数会出现在标题行，不再出现「已完成 + 成员 timeout」的自相矛盾。

**第二层 · 分工网格** — 每个代理一张小卡：角色名、状态图标、耗时、任务摘要（两行截断）、调用数、状态。点任意一张进入详情。

**第三层 · 代理详情** — 返回分工按钮、完整任务、动作区（每次调用一张工具卡）、结果区（该代理的结论）。实测截图里那些 `web_search`、`shell_exec` 现在都能逐条展开查看。

## 工具调用与输出的美化（新增共享组件）

[ToolInvocationCard.vue](file:///d:/Downloads/Marguerite/webui/src/components/chat/ToolInvocationCard.vue) 和纯函数 [toolPayload.ts](file:///d:/Downloads/Marguerite/webui/src/utils/chat/toolPayload.ts) 共同实现：

| 内容类型 | 显示方式 |
|---|---|
| JSON | 两空格缩进格式化（原来是挤成一行的原始串） |
| diff | 逐行着色：新增绿、删除红、`@@` 信息蓝、文件头灰 |
| 链接 | 单个 http(s) URL 渲染成可点链接 |
| 代码 | 等宽字体代码块，保留换行与缩进 |
| 纯文本 | 自动换行，限高滚动 |
| 空/`{}`/`[]` | 「无输出」/「等待结果…」明确区分 |

每条工具卡：图标（按工具类型）、参数一行摘要、状态色、耗时、展开箭头；参数与输出分块，各带**复制**按钮；超过 4000 字符截断并标注总字符数；密钥/令牌经 `redactActivityDetail` 脱敏后才进 UI。

## 专家团 / 智能体面板

- 团队面板：分组带数量（自定义 N / 专家团 8），自定义团队同时显示描述与成员数
- 智能体面板：标题栏直接显示已选角色数，不必滚到底部看提示
- 顺手修掉团队面板里硬编码的中文「成员」（其他 5 种语言会显示中文的缺陷）

## 验证

- 单测：**414 文件 / 4194 项全绿**（新增 12 项：分工网格、点入详情、参数/输出渲染、diff 判型、脱敏、截断等）
- `npm run typecheck`：**exit 0**，十四项守卫全过（含 i18n 六语言 key 全对齐、颜色 token 守卫）
- 暗色主题实机截图验证：分工网格三列、详情页 JSON 展开、无 console 错误

需要说明的边界：卡片的交互与排版已按真实数据形态验证，但**实时数据流**（事件推进、成员状态变化）要接上网关才能看到，我没有在你的真实会话里跑一次完整蜂群。

---

**User**

接上网关验证

**Assistant**

网关已经接入，并且我用真实的 DeepSeek 后端运行了 3 轮真实蜂群，验收通过，同时在验收中又发现并修复了一处问题。

## 验证环境（没有动你的桌面端）

- 隔离网关：`target\debug\marguerite-core.exe gateway --port 18899`，`MARGUERITE_CONFIG_DIR=E:\temp\mgw-verify`（复制了一份 config/.env，会话与用量都落在隔离目录里）
- 网关托管的是**当前源码重新构建**的 `webui/dist`，所以你看到的每一处渲染都是新代码
- 你的 18790 桌面端全程未被修改

## 真实运行结果

**第 1 轮（无需工具）**：2 名成员并列 → 分工网格 2 张卡 → 点入详情显示任务/动作/结果 → 头部「已完成」。

**第 2 轮（强制工具）**：4 次 `web_search`，其中 1 次失败。卡片显示 `web_search {"q":"three.js 官网","max_results":5}` + `失败 8615ms`（红）+ 成功项，参数/输出均可展开、可复制。

**第 3 轮（长任务，12 次工具调用）**：`web_search` → `web_fetch` → `write_file` → `shell_exec` 全链路。浏览器内实测断言：

```
toolCards: 3   参数 JSON 已缩进: {"q":"three.js 官网地址","max_results":5}
markdown: { h2: 3, strong: 5, table: 1, rawHash: false }
htmlHead: <h2>结论</h2> … <strong><a href="https://threejs.org/">…</a></strong> … <table><thead>…
console errors: []
```

## 验收中发现并修掉的问题

**代理结论与最终答复此前按纯文本渲染** —— 真机上你能看到 `## 结论`、`**加粗**` 和整张表格的竖线原样吐出来。现在复用对话气泡同一套管线（marked + DOMPurify + 高亮 + KaTeX）渲染，重建 dist 后复验：`h2/strong/table` 全部正常，无原始标记残留。补了 2 项回归测试。

## 没解决的一处（如实报告）

第 3 轮长任务里，卡片停在「运行中 31s」、对话步骤停在「仍在等待模型 · 31s」，而我另一条独立 WS 连接在 41.3s 明确收到了 `run_completed ok=true`。两边时间线对不上，说明**页面侧的事件流在 31s 后断了**（整个 chat 状态一起冻结，不只是卡片），控制台无报错。这不是本次 UI 改动引入的，我没有继续深挖根因——需要单独一轮带运行时插桩的排查。

清理：测试产生的临时脚本、截图、以及被工具写进 `%LOCALAPPDATA%\Marguerite` 的 `_mkenv_check.py` / `_make_spreadsheet.py` / `_verify_spreadsheet.py` / `spreadsheet.xlsx` 和 3 个 `context\verify-*.json` 已全部删除；18899 网关已停止；`typecheck` 0 退出，chat 目录 466 项单测全绿。

---

**User**

先排查相关问题并举一反三深究，然后统一解决

**Assistant**

Error: Insufficient Balance (request_id: 692086c0-0cbc-44b2-8636-d6092d53078c) (Model Provider Error Code: invalid_request_error, HTTP Status: 402)

---

**User**

继续并启动多智能体并行加快进程

**Assistant**

我会先定位关键文件并并行读取。

已读 bus.rs 与 subagent.rs。现在分段读取 server.rs 并搜索关键路径。

`dropped_events` 无任何调用方。继续读取服务器事件循环与后台任务路径。

# 只读排查报告：Rust 网关服务端事件投递链路

结论先行：**服务端对每条 WS 连接都做了全量订阅（`**`），没有任何按会话过滤或"只发最后一个连接"的逻辑；`try_send` 满即丢、丢弃计数完全不可观测；单次写帧最多阻塞 10s，超时不是"跳过该帧"而是**拆掉整条连接**；断线重连后**没有任何事件补发**。** 因此"另一个 WS 客户端收到终态、浏览器没收到"只可能发生在发布扇出之后的下游：某条连接的 1024 缓冲、该连接的 socket 写路径，或该连接当时已不存在/已被替换。

以下所有结论均来自代码逐行阅读（未构建、未改动任何文件），覆盖 `bus.rs`、`server.rs`、`subagent.rs`、`team.rs`、`methods.rs`、`orchestrate.rs`、`orchestration/mod.rs`、`chat.rs`、`events.rs`、`protocol.rs`，以及为判定归因所需的 `webui/src/lib/rpc.ts`、`useOrchestrationRuns.ts`、`useChatStream.ts`。

---

## 一、事实清单（带 file:line）

### Q1 缓冲容量 / 丢弃语义 / 丢弃计数暴露

| 事实 | 位置 |
|---|---|
| 单订阅者缓冲上限 `SUBSCRIBER_BUFFER_CAPACITY = 1024` | `core/src/events/bus.rs:21` |
| 每个 `subscribe()` 建独立 `mpsc::channel(1024)`，按 topic 存进 `subs` | `core/src/events/bus.rs:55-64` |
| 发布 = 先写历史环形缓冲（容量 2000，LRU 裁最旧），再收集匹配订阅者 | `core/src/events/bus.rs:18`、`67-78`、`80-90` |
| 分发用 `try_send`（**非阻塞**），失败即丢弃并 `dropped += 1` | `core/src/events/bus.rs:92-98` |
| 丢弃日志只有 `debug!` 级，且文案固定为"缓冲已满" | `core/src/events/bus.rs:96` |
| 丢弃计数 getter `dropped_events()` **零调用方**（全仓 grep 仅命中定义本身） | `core/src/events/bus.rs:102-104`（grep 结果唯一行） |
| 无任何 RPC/health/metrics 暴露该计数 | 全仓无调用点；`GatewayState` 只暴露 `bus` 字段 `core/src/gateway/server.rs:108-114` |
| **重要**：`try_send` 的 `Err(Closed)` 也计入丢弃（连接已断的僵尸发送端持续污染计数） | `core/src/events/bus.rs:93-97` |
| **重要**：`subs` 里的发送端**永不清理**（全文无 `remove`），断连后残留 | `core/src/events/bus.rs:31`、`84-90` |
| 历史回放 `history(since)` 存在，但只被 CLI/harness/测试使用，**WS 路径从不调用** | `core/src/events/bus.rs:107-115`；调用点仅在 `cli/dslash.rs:821`、`harness/dsh_bridge.rs:647`、`agent/trellis.rs:114` 及测试 |

### Q2 WS 发送循环是否会被慢客户端阻塞

| 事实 | 位置 |
|---|---|
| 事件分支内联 `await send_text(...)`，失败即 `break` | `core/src/gateway/server.rs:590-601` |
| `send_text` 有 10s 写超时；超时返回 `Err("ws send timeout")` | `core/src/gateway/server.rs:719-731`（超时在 `727`） |
| **没有"跳过该帧/丢弃该帧继续跑"的策略**：超时的唯一后果是调用方 `break` → 整条连接被拆 | `core/src/gateway/server.rs:595-597`、`604-606`、`615-617` |
| 同一 socket 被所有分支串行写：ping 回 pong、RPC 响应、事件、tick 共享一条写路径 | `core/src/gateway/server.rs:517-531`、`564`、`604`、`615` |
| 单轮耗时 >5s 会打 warn（含 spin_ms），是这类事故唯一现场证据 | `core/src/gateway/server.rs:461`、`629-647` |
| `resp_rx` 是无界 channel（响应不会因满而丢，但慢客户端可致内存增长） | `core/src/gateway/server.rs:479` |
| tick 采用 `Burst` 补齐错拍，避免心跳真空 | `core/src/gateway/server.rs:470-475` |
| select 为 `biased`，入站帧优先（防长任务期间 ping 被稀释） | `core/src/gateway/server.rs:510-511` |
| 慢方法 dispatch 已被挪到独立 2-worker runtime，避免拖住 WS 循环 | `core/src/gateway/server.rs:658-717`（`673-682` 建 runtime，`716` 派发） |

### Q3 心跳与关闭感知

| 事实 | 位置 |
|---|---|
| WS 协议层 Ping → Pong | `core/src/gateway/server.rs:579-584` |
| 应用层 `{"type":"ping"}` → `{"type":"pong"}`（JSON 优先 + 字符串兜底） | `core/src/gateway/server.rs:517-531`；帧构造 `core/src/gateway/protocol.rs:737-739` |
| 服务端主动 tick 帧，间隔 **30s** | `core/src/gateway/protocol.rs:18`（`TICK_INTERVAL_MS = 30_000`）、`server.rs:471`、`608-618` |
| 首拍被跳过（连接后 ~30s 才有第一帧 tick） | `core/src/gateway/server.rs:609-612` |
| 回合级应用心跳 `run_heartbeat`，每 **20s** 一帧（仅在 chat 回合内） | `core/src/gateway/chat.rs:1480`、`1521-1543`；`server.rs:686-696` 挂守卫，回合结束即 abort |
| 服务端读空闲超时 **180s** 主动断开 | `core/src/gateway/server.rs:499-503`、`619-627` |
| **关闭时不发 WS Close 帧**：仅 `break` 出循环，socket 直接 drop（全仓无出站 `Message::Close`） | `core/src/gateway/server.rs:585`（只处理入站 Close）；grep `.max_message_size|Message::Close` 仅命中此行 |
| 前端 `onclose` → 仅置状态并静默重连，不向上抛可见错误（对应"控制台无报错"） | `webui/src/lib/rpc.ts:668-677`、`940-958`（退避 800ms 起，上限 15s：`rpc.ts:168`） |
| 前端看门狗：ping 周期 55s，ping 后 20s 无 pong 且无任何帧 → close 重连 | `webui/src/lib/rpc.ts:172-180`、`845-885` |
| 前端 tick 看门狗 = `max(10s, tick_ms × 2.5)` = 75s 无任何帧 → close 重连 | `webui/src/lib/rpc.ts:916-931` |
| 前端**序号断档即 close**：`seq !== lastSeq+1` 直接关连接（断档即丢帧证据） | `webui/src/lib/rpc.ts:894-914`；契约见 `core/src/gateway/events.rs:1-5` |
| 重连后 seq 从 1 重新计数，客户端 `_lastSeq` 归零（不会无限断档循环） | `core/src/gateway/server.rs:3257-3301`；`webui/src/lib/rpc.ts:528-534` |

### Q4 单帧大小 / 序列化失败 / 按会话过滤

| 事实 | 位置 |
|---|---|
| 只在 HelloOk 里**声明** `max_frame_bytes: 16MB`，服务端出站**没有**任何大小校验或截断 | `core/src/gateway/protocol.rs:691-693` |
| `WebSocketUpgrade` 未配置 `.max_message_size/.max_frame_size`（仅入站走库默认，与出站无关） | `core/src/gateway/server.rs:425-453`；grep 无相关调用 |
| 序列化不可能静默失败：先构造 `serde_json::Value` 再 `to_string()`（不可失败）；`Envelope::to_sse` 的 `Err→空串` 分支不在 WS 路径上 | `core/src/gateway/events.rs:16-41`；`core/src/events/envelope.rs:291-296` |
| 无任何按 session 过滤/裁剪：每条连接 `subscribe("**")`，`envelope_to_frame` 不做筛选，session 仅写进 `meta` | `core/src/gateway/server.rs:495`；`core/src/gateway/events.rs:29-40` |
| 唯一的"某类帧被抑制"：chat 私有总线桥**跳过 `Done`**（终态 Done 由调用方统一发布） | `core/src/gateway/chat.rs:1872-1874`；补发处 `chat.rs:725-729` |
| 编排进度帧的正文被有意裁剪（argsPreview 500 字符、reply 8000、summary 1200），不是丢弃 | `core/src/agent/subagent.rs:946-950`、`1012`、`490`；`orchestration/mod.rs:2404-2405` |

### Q5 多连接是否都收全量 / 有无去重

| 事实 | 位置 |
|---|---|
| 每条连接独立 `subscribe("**")` → 独立 1024 缓冲；`publish` 向**所有**匹配 sender 各发一份 | `core/src/gateway/server.rs:495`；`core/src/events/bus.rs:80-98` |
| 无"只发最后一个连接"、无按连接去重、无 ack/游标 | 全文无相关实现；多订阅者行为见测试 `core/src/events/bus.rs:257-265` |
| 但死连接的 sender 不摘除 → 订阅者表随重连次数单调增长，`publish` 成本与"丢弃计数"都被污染 | `core/src/events/bus.rs:31`、`84-98`（无 retain/remove） |
| 订阅时机在握手**之后**（握手最长 10s），握手窗口内发布的事件必然丢失（无补发） | `core/src/gateway/server.rs:492-495`、`884-939` |

### Q6 后台任务（team.run.background）的总线 / 发布者 / session / runId 同源性

| 事实 | 位置 |
|---|---|
| `team.run.background` 由 RPC dispatch 直接传 `ctx.bus` | `core/src/gateway/methods.rs:834-837` |
| `ctx.bus = Arc::new(state.bus.clone())`；`EventBus: Clone` 只克隆内部 `Arc`（history/subs/dropped 共用）→ **同一个总线实例** | `core/src/gateway/server.rs:486-491`；`core/src/gateway/server.rs:108-143`；`core/src/events/bus.rs:24-49` |
| 执行体：`tokio::spawn` 后台任务（RPC 路径下跑在 slow runtime 的 2 个 worker 上） | `core/src/gateway/team.rs:242-304`；`core/src/gateway/server.rs:688-717` |
| 台账心跳：另一个 `tokio::spawn`，每 15s 打点 | `core/src/gateway/team.rs:226-238` |
| 子代理：成员级 `tokio::spawn`（同一 runtime），进度经 `ProgressReporter` 回流 | `core/src/agent/subagent.rs:432-437`、`438-527` |
| `ProgressReporter::emit` 发 `EventType::Progress`，`session` = **调用方会话**（不是 agent_id），并强制写 `kind/phase/runId/memberId` | `core/src/agent/subagent.rs:102-152`（`135-152`） |
| `Orchestrator::set_event_bus` 同时给 lead、SubAgentManager、`self.session` 挂总线 | `core/src/orchestration/mod.rs:644-653` |
| `run_started` 由 `begin_orchestration` 生成 reporter 并立即发布；`ProgressReporter::for_run` 生成 `runId = orch-<ms>-<uuid8>` | `core/src/orchestration/mod.rs:2412-2439`（`2423-2429`、`2430-2437`） |
| `run_completed` 用**同一个 reporter** 发布（同 session、同 runId） | `core/src/orchestration/mod.rs:2399-2408` |
| 团队/蜂群入口把 reporter 注入子代理管理器 | `core/src/orchestration/mod.rs:2356-2363` |
| swarm 形态经 `orchestrate.run` 转 `team_run_background_with(..., Some(ctx.bus))` | `core/src/gateway/orchestrate.rs:340-355` |
| **不同源处**：外层超时/失败兜底发 `run_failed`，但 `runId` 用的是 long_running 的 `taskId`，不是 reporter 的 `orch-...` | `core/src/gateway/team.rs:274-287`（`281` 用 `tid2`） |
| **chat.send 路径额外多一层**：编排器挂在**私有总线**上，再由一个 `tokio::spawn` 桥逐帧转发到网关总线（桥自身也是 1024 有界、也会静默丢帧），桥只在 slow runtime 上跑且内部做同步落盘/记账 | `core/src/gateway/chat.rs:1861-1862`、`1869-1923`（`1889-1917` 同步 IO）、`2020`、`2117` |
| 前端按 `meta.session === sessionKey` 过滤，不匹配即静默 return | `webui/src/composables/chat/useOrchestrationRuns.ts:204-208` |
| 前端终态只认 `run_completed/run_failed` 且必须先 `findRun(runId)` 命中 | `webui/src/composables/chat/useOrchestrationRuns.ts:252-253`、`304-327` |

---

## 二、可能导致"浏览器连接收不到终态、而另一个 WS 客户端收到了"的路径（按可能性排序）

**前置推论（把范围压死）**：Python 客户端在 41.3s 收到了 `run_completed`。它和浏览器订阅的是同一个 `GatewayState.bus`（`server.rs:108-143`、`495`）。事件一旦 `publish` 成功，扇出是对每个订阅者独立 `try_send`（`bus.rs:92-98`）。所以：
- 在私有总线/桥（仅 chat.send 路径）里丢掉的帧，**两个客户端都会缺**；
- 只有"浏览器这条连接自身"的缓冲、写路径、或连接生命周期，才能造成差异。

### 路径 A（最可能）：终态发布时浏览器这条连接已不是活的订阅者（断连 + 无补发）
两条子路径都会导致"31s 之后一帧不收，41.3s 的终态被丢在地上"：
1. **服务端写超时拆连接**：`send_text` 慢写 10s 超时 → `break`（`server.rs:595-597` / `725-731`）。该帧从 `event_rx` 取出后直接丢弃，连接随之关闭；之后 `run_completed` 虽已 `publish`，但已无接收者。
2. **客户端自判死重连**：序号断档（`rpc.ts:903-910`）、pong 超时（`870-885`）、tick 超时（`916-931`）任一触发都会 `close()` → 静默重连；重连即新建一条 `subscribe("**")`（`server.rs:495`），**服务端不做任何历史补发**（`bus.rs:107` 的回放从未被 WS 调用），断线窗口内发布的事件不可恢复。

为什么"31s"与"41.3s"差约 10s 值得注意：10s 正是 `send_text` 的写超时上界（`server.rs:727`）。这既可能是"31s 是最后一帧成功写入、随后一次写卡满 10s 到 41s 超时拆链"的现场，也可能只是巧合（终态在 41.3s 才产生）。

**判别方法**
- 服务端日志：查 `ws: select 循环单轮耗时异常`（阈值 5s，`server.rs:641-647`，带 `spin_ms`）；查是否出现 `网关连接空闲超时`（`server.rs:622-625`，180s，正常不会命中，可排除"空闲超时"）。
- 服务端 debug 日志（`RUST_LOG=...=debug`）：`事件订阅者缓冲已满，丢弃事件（慢消费者）`（`bus.rs:96`）。**没有这条** → 更偏向"连接已死/写超时"，**有这条** → 偏向路径 B。
- 浏览器端：在 `rpc.on('_gap')`（`rpc.ts:877/905/925`）打点 `reason`（`pong_timeout` / `tick_timeout` / seq 断档）与时间戳，并记录 `onclose`；若在 ~31s 出现 `_gap`，基本坐实。
- 用 Python 客户端保持连接做对照：如果它同时段收到 tick（30s 一次，`protocol.rs:18`）而浏览器没有，说明浏览器连接已断，而不是总线丢帧。
- 抓包/中间代理：看 41.3s 前后该 TCP 连接是否还有帧、是否被 RST/FIN。

### 路径 B（可能）：目标连接的 1024 缓冲被写满，`try_send` 静默丢弃
`bus.rs:94` 满即丢。要命中需要"WS 循环被一次 ≤10s 的写卡住 + 生产端高速推送"（例如 `text_delta` / 工具事件密集）。丢中间帧还会让客户端因 seq 断档自行断开（`rpc.ts:903-910`），进一步扩大丢失窗口。

**判别方法**
- debug 日志里的 `route = <session>.progress` 丢帧记录（`bus.rs:96`）。
- 给 `dropped_events()`（`bus.rs:102`）临时接一个 `health`/`system.status` 输出或启动时打印；复现一次看是否增长。**注意**：已断连订阅者也计入（`bus.rs:93-98`），所以"增长"不必然等于"满"，需要结合日志文案与是否 `Closed` 判断（当前实现无法区分，这是待修点）。
- 观察是否出现"先丢帧、后客户端重连"的时间序列（seq 断档必然触发 close）。

### 路径 C（可被 Python 客户端反证）：chat.send 路径的私有总线 → 桥 丢帧/停滞
只有走 `chat.send`（Bloom / 自动拆解中的 team 形态）时存在：编排器挂私有总线（`chat.rs:2020`），桥以 `{session}.*` 订阅并转发（`chat.rs:1861-1862`、`1869-1923`）。桥自身也是 1024 有界、也静默丢帧；且它跑在 slow runtime 的 2 个 worker 上，逐帧做同步落盘（`chat.rs:1889-1917`），高峰期可能与编排争抢线程。桥还会**跳过 `Done`**（`chat.rs:1872-1874`）。

**判别方法**
- 关键反证：Python 客户端**也**没收到 → 就是这层；只有浏览器没收到 → 排除。
- 查桥的 debug 日志 `BRIDGE-PUBLISH`（`chat.rs:1920`）是否有 `Progress` 且 `route=<session>.progress`；若连这条都没有，说明桥没收到（私有总线丢了或桥被饿死）。
- 对照：走 `team.run.background`（`methods.rs:835-837` 直连 `ctx.bus`）时该层不存在——同场景若不再复现，即可定位到桥。

### 路径 D（较低）：前端归因过滤把终态丢在客户端（不是服务端问题，但会呈现相同表象）
`useOrchestrationRuns.ts:208` 在 `meta.session !== sessionKey` 时静默 return，且 `run_completed/run_failed` 必须先 `findRun(runId)` 命中（`252-253`）。`run_started` 与 `run_completed` 由同一 reporter 发出、session/runId 严格同源（`orchestration/mod.rs:2415-2439` 与 `2399-2408`），正常不会不一致；但两类真实不一致存在：
- 兜底 `run_failed` 的 `runId` 用的是 `taskId` 而非 `orch-...`（`team.rs:281`）→ 前端 `findRun` 永远不命中 → **失败时卡片必然永久停在"运行中"**。
- 若用户在运行中切换过会话（`sessionKey` 变化），后续帧会被当"别人的会话"丢弃（`useOrchestrationRuns.ts:136-143`、`208`）。

**判别方法**
- 在 `ChatView.vue:4191-4196` 的 `session.event.progress` 回调处打印 `payload.phase / payload.runId / meta.session` 与当前 `sessionKey`；若能看到 `run_completed` 被收到却未生效，即命中此路径。
- 直接查 `localStorage` 的 `marguerite.chat.orchRuns.v1:<session>`：只存已结束的编排（`useOrchestrationRuns.ts:145-152`），若该 run 从未落盘，说明前端一直认为它没结束。

### 路径 E（较低，用于解释"31s"这一数字）：前端秒表被节流，`31s` 不是服务端信号
两处指示（编排卡片 `now`、聊天步骤 `streamActivityTick`）都由 1s `setInterval` 驱动（`useOrchestrationRuns.ts:131-167`、`useChatStream.ts:130-194`）。页面隐藏/WebView 被节流时两个数字会**同时**冻结在同一秒——这与"两处都停在 31s"高度吻合。但这条只能解释"数字不动"，**不能**解释"状态仍是运行中"，所以它多半是叠加现象而非根因。

**判别方法**：记录 `visibilitychange` 时间线；页面重新聚焦后看秒数是否瞬间跳变；同时确认卡片状态是否在此之后才翻成"完成"。

---

## 三、最小修复建议（思路，不改代码）

1. **终态可恢复（治本，优先级最高）**
   - 连接建立后（`server.rs:492-495` 之后）主动补发一次"活跃编排快照"：从 `bus.history(now - N)`（`bus.rs:107`）里筛 `session.event.progress`，或维护 per-`(session, runId)` 的权威状态（`run_started` 建、`run_completed/run_failed` 覆盖），新连接/重连先下发快照。这样即使断线、丢帧，卡片也能收敛，`run_completed` 不再依赖"刚好在线"。
   - 前端侧配套：收到快照即覆盖本地 run 状态（现在 `upsertRun` 已具备覆盖能力）。

2. **不让一次慢写拆掉整条连接，并给关键帧豁免**
   - `send_text` 超时后不要 `break`（`server.rs:595/604/615`）：把 `event_rx` 消费与 socket 写解耦为一个有界写队列；`tick`/`thinking`/`text_delta` 等非关键帧可跳过并计数，`run_started`/`run_completed`/`run_failed`/`error`/`done` 进入小而独立的优先通道（或"关键帧保留到可写"）。这是把"静默丢终态"变成"最多丢过程帧"的最小改动。

3. **让丢弃可观测（当前完全盲区）**
   - 把 `dropped_events()`（`bus.rs:102`，现零调用）接到 `health`/`system.status`；`publish` 里区分 `Full` 与 `Closed` 分别计数；日志从 `debug!` 提升为限流 `warn!`。**同时**在 `publish` 分发后用 `retain` 摘除已关闭的 sender（`bus.rs:84-98`），否则计数会被僵尸连接污染、订阅者表也会随重连无限增长。

4. **统一 runId 语义**
   - `team.rs:274-287` 的兜底 `run_failed` 改用 reporter 的 `runId`（或同时带 `runId` 与 `taskId` 两个字段），否则前端 `findRun` 永不命中（`useOrchestrationRuns.ts:252-253`），失败场景会永久卡"运行中"。

5. **对齐心跳/重连契约，压缩误判窗口**
   - tick 30s（`protocol.rs:18`）在前端实际是 75s 判死（`rpc.ts:916-931`），目前不误杀；但 `server.rs:474` 与 `rpc.ts:867` 注释里的"20s 无帧判死"已过期。建议编排运行期间把进度/心跳节奏压到 ≤10s（或让 `run_heartbeat` 覆盖后台编排路径，目前只有 chat 回合发，`chat.rs:1521-1543`），减少进入"自判死重连窗口"的概率。

6. **别让桥抢占只有 2 个 worker 的 slow runtime，且桥内不做同步落盘**
   - `chat.rs:1869-1923` 的桥逐帧做 `record_behavior` / `record_tool_output`（同步 SQLite/磁盘），与编排共享 `slow_runtime`（`server.rs:673-682`）。把桥搬到独立 runtime，或把记账改成非阻塞投递，能显著降低私有总线 1024 缓冲溢满、以及"编排晚期进度帧延迟到终态之后"的概率。

---

### 附：一条可直接落地的判别脚本（只读，不修改代码）
复现时同时开三处观测即可在 1 次运行内区分 A/B/C：
1. 网关进程以 debug 级启动，grep `事件订阅者缓冲已满`（`bus.rs:96`）与 `BRIDGE-PUBLISH`（`chat.rs:1920`）；
2. 浏览器 DevTools 里 `rpc.on('_gap', d => console.warn('GAP', d, performance.now()))` 并记录 `onclose` 时间；
3. Python 客户端记录每帧 `event/payload.phase` 与到达时间。

判读：`_gap`/`onclose` ≈ 31s 且随后无帧 → 路径 A；有丢帧日志且 `_gap` 紧随其后 → 路径 B；日志里 `BRIDGE-PUBLISH` 缺 `run_completed` 且 Python 也缺 → 路径 C；Python 齐全但浏览器收到帧却不改变状态 → 路径 D。

已完成对 `webui/src/lib/rpc.ts` 及其调用方的完整只读排查（未修改任何文件、未执行构建）。下面每条结论都带 `绝对路径:行号` 证据。

---

# 1. WS 消息如何解析、如何分发

**解析**：`socket.onmessage` 只有一个入口。

- `d:\Downloads\Marguerite\webui\src\lib\rpc.ts:556-563`：`JSON.parse(ev.data)` 包在 `try/catch` 里，**解析失败直接 `return`，既不记日志也不改变任何状态**（这一帧被静默丢弃）。
- `rpc.ts:564`：随后调用 `_noteIncomingFrame(data)`，它同时承担「pong 刷新」和「seq 连续性校验」。
- `rpc.ts:567-612`：`connect.challenge` 握手分支。
- `rpc.ts:615-637`：HelloOk 分支（判据是 `data.protocol !== undefined && this._state === 'connecting'`）。
- `rpc.ts:639-658`：`type === 'res'` → `_resolvePending` / `_rejectPending`。
- `rpc.ts:659-665`：`type === 'event'` → `this._listeners.get(data.event)` 精确匹配并 `forEach(h => h(payload, meta))`；再取 `'*'` 通配监听器，以 `(event, payload, meta)` 调用。

**注册**：`rpc.ts:439-443` `on(event, handler)` 往 `_listeners: Map<string, Set<handler>>`（`rpc.ts:161`）里加；返回的函数从 Set 里删。监听器挂在 **client 实例**上，不挂在 socket 上，`_doConnect` 里没有任何 `_listeners.clear()`（`rpc.ts:528-691`）。

**解析失败的三种情形，行为不同**：

| 情形 | 行为 | 证据 |
|---|---|---|
| JSON 语法错误 | 静默跳过该帧，无日志 | `rpc.ts:559-563` |
| JSON 是合法但非对象（`null`） | `_noteIncomingFrame` 能容忍（`data?.type` + `!data`），但回到 `rpc.ts:567` 的 `data.type` 会抛 `TypeError`，抛出点在 `onmessage` 内 → 该帧剩余处理被跳过，浏览器打印未捕获异常；之后的消息仍会继续分发 | `rpc.ts:564`、`rpc.ts:567` |
| 字符串/数字/数组等其它非对象 | 所有 `data.type === ...` 判断为 false，走完 `if/else if` 后**什么都不做、无日志** | `rpc.ts:639-665`（没有 else 分支） |
| 超大消息 | 客户端**没有任何大小上限**。`policy.max_frame_bytes = 16MB` 由服务端下发（`d:\Downloads\Marguerite\core\src\gateway\protocol.rs:692`），但 `rpc.ts` 从不读取、不校验；`JSON.parse` 同步执行，大帧会直接阻塞主线程 | `rpc.ts:160-173` 无相关字段，`rpc.ts:556-563` |

**「一条消息异常导致后续全部不再分发」是否可能**：一般不会——单帧同步抛异常只会终止这一帧的分发，浏览器仍会继续调用 `onmessage`。**但存在一个例外，而且是本文件里唯一的「永久停摆」陷阱**：

- `rpc.ts:900-911`：`seq !== _lastSeq + 1` 时，先通知 `_gap`，再 `this._ws?.close()`，然后 `return false`（丢帧）。
- 该分支**不更新 `_lastSeq`**（只有 `rpc.ts:912` 正常路径才更新），而 `_lastSeq` 只在 `_doConnect` 里重置（`rpc.ts:531`）。
- 所以只要「关闭 socket」这一步没有真正走到 `onclose`（`rpc.ts:668-677` 才是唯一的恢复路径），之后**每一帧都会被判成新的 gap 而永久丢弃**，连接却仍是 OPEN、状态仍是 `connected`。若 `_gap` 监听器本身抛异常（`rpc.ts:877-880`、`906`、`926` 都在 `close()` 之前 `forEach`），就会直接跳出该帧、`close()` 根本不执行，等于把自己锁死在这个状态。当前 `_gap` 的实现只是 `console.warn`（`d:\Downloads\Marguerite\webui\src\stores\rpc.ts:173-175`），暂不会抛，但机制上是敞开的。

---

# 2. 单个监听器抛异常的影响

**没有任何 try/catch。** 所有分发点都是裸 `forEach`：

- 业务事件：`rpc.ts:662`、`rpc.ts:664`
- `_hello`：`rpc.ts:631`
- `_state`：`rpc.ts:964`
- `_gap`：`rpc.ts:879`、`rpc.ts:906`、`rpc.ts:926`

后果：

1. 同一帧内**后面的监听器不再被调用**（`Set.forEach` 是同步的，异常直接中断）。注意 `'*'` 通配是在精确事件之后才调用的（`rpc.ts:661-664`），所以一个精确监听器抛异常会连带让这一帧的 `'*'` 也收不到。
2. 这一帧对 `onAny` 的消费者等于丢失——而 `'*'` 上挂着看门狗喂食（`d:\Downloads\Marguerite\webui\src\views\ChatView.vue:3178-3184`）。
3. 但**不会影响后续帧**：异常从 `onmessage` 逃逸后，浏览器只是报一条未捕获错误，WebSocket 仍继续投递。
4. 异步监听器（`async`）的 rejection 会变成未处理的 Promise 拒绝，同样是控制台可见的错误，也不会停掉分发。

因此：**「监听器抛异常」能解释某类事件丢帧，但不能解释「此后所有事件都不再分发」，而且必然伴随控制台报错**——与「控制台无 error」不符。

---

# 3. 事件帧与响应帧的区分

- 唯一判据是 `data.type` 字符串：`'res'` vs `'event'`（`rpc.ts:639`、`rpc.ts:659`）。二者是 `if / else if`，不存在交叉。
- **事件帧完全不走 `_pending`**（`rpc.ts:659-665` 只查 `_listeners`），所以 `session.event.progress` 不会被「id 不匹配 / pending map 无条目」丢掉。这条担心可以排除。
- 服务端的进度事件确实以 `type:'event'` + `seq` 发出：`d:\Downloads\Marguerite\core\src\gateway\events.rs:16-41`（`"type": "event"`、`meta.session`、`seq`），`d:\Downloads\Marguerite\core\src\gateway\protocol.rs:716-724`。
- 真正会被静默丢掉的，是**响应帧**与**形态不符的事件帧**：
  - `rpc.ts:640-642` + `rpc.ts:714-719`：`res` 的 `id` 在 `_pending` 里找不到（或 generation 不符，`rpc.ts:697-701`）→ `_resolvePending` 返回 `false`，**无日志**，调用方的 Promise 只能等超时。
  - `rpc.ts:639-665`：`type` 缺失或不是 `'res'/'event'` 的帧 → 落空，无日志。
  - 握手帧若在非 `connecting` 状态到达，会掉到 `res` 分支并按 id 匹配失败（`rpc.ts:615`、`rpc.ts:639-642`）。
- 一旦某个 `res` 匹配不上且该调用带 `timeoutAction/abortAction: 'reconnect'`（`d:\Downloads\Marguerite\webui\src\composables\chat\sessionBootstrapContract.ts:90-104`），超时会把**整条 socket 回收**（`rpc.ts:323-331`、`833-836`），连带同连接上其它请求一起 reject。

---

# 4. 断线重连

**触发条件**（全部收敛到 `_scheduleReconnect`，`rpc.ts:940-958`）：

| 触发源 | 证据 |
|---|---|
| `socket.onclose` | `rpc.ts:668-677` |
| `socket.onerror` 且仍 OPEN → 主动 `close()` | `rpc.ts:681-690` |
| `send()` 抛错 | `rpc.ts:365-373` |
| 主动 recycle（超时/中止配 `reconnect`） | `rpc.ts:323-331`、`rpc.ts:808-836` |
| 心跳超时：发 ping 后 20s 无 pong 且无帧 | `rpc.ts:870-885`（ping 周期 55s，`rpc.ts:172`） |
| 空闲超时：`max(10s, tick_interval*2.5)`，默认 75s 无任何帧 | `rpc.ts:916-931`；tick 30s 见 `d:\Downloads\Marguerite\core\src\gateway\protocol.rs:18` |

退避：800ms 起 ×1.7，上限 15s（`rpc.ts:167-169`、`952-957`）；握手成功后在 `rpc.ts:552` 复位。

**重连后事件订阅是否恢复**：

- 传输层：客户端监听器不销毁（client 级 Map），服务端每条新连接都会重新 `bus.subscribe("**")`（`d:\Downloads\Marguerite\core\src\gateway\server.rs:495`），所以**理论上实时事件会自动恢复**。
- 应用层：`_state === 'connected'` 时会重新跑会话订阅/恢复（`d:\Downloads\Marguerite\webui\src\composables\chat\useChatRpcEventHandlers.ts:1595-1613`），失败**只 `console.warn`**；`d:\Downloads\Marguerite\webui\src\composables\chat\useChatSessionBootstrap.ts:588-659` 会重开一次 bootstrap（预算 15s，`sessionBootstrapContract.ts:9-11`）。
- 但断连期间的丢失窗口只在重连时由 `sessions.messages.subscribe`（带 `since_stream_seq`）补；若这次补拉失败或超时（只有 warn），**`run_completed` 这类终态帧不会补回来**。

**「连接已死但状态仍是 connected」的窗口确实存在**：

- `state` 只由 `onclose`（`rpc.ts:675`）或显式 recycle（`rpc.ts:826`）改写；**没有任何基于「多久没收到帧」的状态降级**。
- `_lastFrameAt` 由任何帧（含 pong）刷新（`rpc.ts:894-899`），tick 看门狗阈值 75s（`rpc.ts:918-919`），所以「socket 还开着但服务端不再推事件」最多可以**保持 `connected` 达 75 秒**（心跳判死还要 55s+20s）。
- 更极端：如果主线程被长任务卡住，`_tickWatch`/`_pongWatch` 这些 `setInterval` 本身也不会执行（`rpc.ts:870-885`、`916-931`），状态可以**无限期**停在 `connected`，UI 也就永远显示「就绪」。

---

# 5. 队列上限、节流、页面不可见、rAF 依赖

- **客户端入站没有任何队列**：每个 WS 消息在 `onmessage` 里同步分发（`rpc.ts:556-666`），没有缓冲、没有节流、没有 `MAX_*`。所以不存在「慢渲染导致客户端停止消费」的客户端队列；反过来说，**一个慢监听器会直接阻塞 WS 泵**（浏览器的事件队列会堆积）。
- 只有**出站**有上限：outbox 200 条（`rpc.ts:184`、`396-399`），满了 `reject('RPC outbox full')`。
- **服务端**才有真正的丢弃点：每连接 bus 订阅是有界 `mpsc(1024)`，`try_send` 失败即丢弃（`d:\Downloads\Marguerite\core\src\events\bus.rs:21`、`55-64`、`93-98`），**只写 debug 日志**，且发生在 seq 编号之前（`server.rs:590-601` 是发送时才 `seq += 1`），所以**丢事件不会造成 seq 断档、客户端完全感知不到**。配合 `send_text` 的 10s 写超时（`d:\Downloads\Marguerite\core\src\gateway\server.rs:725-727`），慢客户端期间可以连续丢事件。
- 渲染确实是 rAF 驱动的：`d:\Downloads\Marguerite\webui\src\composables\chat\useChatStream.ts:248-260`、`584-617`（有 `document.hidden` 时的 250ms 定时器兜底，`589-591`）。
- 页面不可见时的 throttling：`d:\Downloads\Marguerite\webui\src\composables\useRelativeNow.ts:18`、`32-63`；`ApprovalCard.vue:228`；`MargueriteSky.vue:96`。但 **`rpc.ts` 本身不看 `visibilityState`**，WS 收发不会因页面隐藏而暂停。
- 两个「秒数」都是 `setInterval` 驱动的：编排卡片 `now` 来自 `d:\Downloads\Marguerite\webui\src\composables\chat\useOrchestrationRuns.ts:154-167`，经 `ChatView.vue:228` 传入，`OrchestrationRunCard.vue:61-63` 用它算 `elapsedSeconds`；聊天等待指示 `streamTurnElapsedSeconds`/`streamPhaseElapsed` 依赖 `streamActivityTick` 的 1s 定时器（`useChatStream.ts:132`、`173-195`、`302-307`）。

这条事实很关键：**两个指示器同时停在 31s，说明「两个独立 setInterval 都不再推进」或「主线程被卡住」，而不是单纯「收不到事件」**——如果只是事件管道静默，秒数仍会继续涨（并且 20s 无内容后 `streamPhaseLabel` 会切到 `chat.activity.stale`，`useChatStream.ts:156-170`）。

---

# 6. 按 session 过滤事件的位置与错取后果

| 位置 | 取的字段 | 判据 | 取错的后果 | 证据 |
|---|---|---|---|---|
| 编排泳道 | **`frame.meta.session`** | 与 `sessionKey.value` 严格相等；任一侧为空则放行 | 全部 `session.event.progress` 被静默忽略，卡片不出现或中途不再更新 | `useOrchestrationRuns.ts:204-208` |
| 聊天流 | `payload.key / session_key / sessionKey` | 任一侧为空则放行（宽松） | 带 key 且不等于当前会话的事件全丢 | `d:\Downloads\Marguerite\webui\src\utils\chat\streamEvents.ts:18-25` |
| task 归属 | `payload.task_id / taskId`（含 `active_task` 等嵌套） | `activeTaskId` 为空则放行 | 任务号变更后，带旧/新 task_id 的帧全丢（**粘性**，直到 task 号再变） | `streamEvents.ts:27-54` |
| epoch | `payload.epoch` | 小于 `currentEpoch` 丢弃 | 会话重建后残留旧 epoch 帧被丢 | `streamEvents.ts:56-60` |
| stream_seq | `payload.stream_seq` | `<= lastStreamSeq` 丢弃 | **粘性丢帧**：seq 回退后本轮后续全丢 | `streamEvents.ts:62-78`、`useChatRpcEventHandlers.ts:754-755` |
| Meta 运行 | epoch + session + `stream_seq` | 同上 | 同上 | `d:\Downloads\Marguerite\webui\src\composables\chat\useMetaRuns.ts:137-150` |
| 看门狗喂食（`*`） | `payload` 的 session key | 不匹配则不喂 | 静默时钟不被重置（只影响提示，不丢渲染） | `ChatView.vue:3178-3184` |

补充两点：

- `stream_seq` 相关过滤**当前基本是空转**：网关的 `sessions.messages.subscribe/snapshot` 只回 `current_stream_seq: 0`（`d:\Downloads\Marguerite\core\src\gateway\methods.rs:1543`、`1550`），事件信封里也没有 `stream_seq`（`events.rs:29-41`），所以 `typeof seq !== 'number'` 一律放行（`streamEvents.ts:71-73`）。
- 编排事件的 session 来源是 `Envelope::new(..., self.session)`，即**调用方会话键**（`d:\Downloads\Marguerite\core\src\agent\subagent.rs:104-105`、`147-151`），与 UI 的 `sessionKey` 同源；一般是匹配的，但一旦 UI 侧 key 与后端 caller key 不同（草稿 key / 规范化 key 切换），`meta.session` 过滤会**静默丢掉整条泳道**。
- 反过来，`run_completed` 还有第二个静默丢弃点：`runId` 取不到时会生成 `run-local-N`，随后 `findRun` 找不到就直接 `return`（`useOrchestrationRuns.ts:211`、`252-253`）；`run_started` 丢失时同理，**终态帧会被无声吞掉，卡片永远停在「运行中」**。

---

# 事实清单（file:line）

1. 事件分发按事件名精确匹配 + `'*'` 通配：`webui/src/lib/rpc.ts:659-665`；注册：`rpc.ts:439-443`、`rpc.ts:161`。
2. `JSON.parse` 失败静默跳过、无日志：`rpc.ts:559-563`。
3. 非对象 `null` 会在 `rpc.ts:567` 抛 `TypeError`（该帧剩余处理被跳过）。
4. 无客户端消息大小上限；服务端下发 `max_frame_bytes: 16MB` 但客户端未使用：`core/src/gateway/protocol.rs:692`。
5. 所有 `forEach` 分发均无 try/catch：`rpc.ts:631`、`662`、`664`、`879`、`906`、`926`、`964`。
6. seq 断档 → 丢帧 + 关连接；`_lastSeq` 只在此后的 `_doConnect` 重置：`rpc.ts:900-911`、`rpc.ts:531`。
7. 恢复事件投递只依赖 `onclose`：`rpc.ts:668-677`。
8. 心跳/空闲判死：pong 55s+20s `rpc.ts:845-885`；tick 75s `rpc.ts:916-931`；期间状态保持 `connected`。
9. 无「无帧多久就降级状态」的逻辑：`rpc.ts:960-965`（仅 `onclose`/recycle 改写）。
10. 未匹配 id / generation 的 `res` 静默丢弃：`rpc.ts:697-701`、`714-719`。
11. 带 `reconnect` 语义的超时/中止会回收整条 socket：`rpc.ts:323-331`、`808-836`；调用点：`composables/chat/sessionBootstrapContract.ts:90-104`、`useChatSessionSubscription.ts:354-368`。
12. 服务端每连接订阅 `**`，事件以 `type:'event'`+递增 `seq` 发出：`core/src/gateway/server.rs:495`、`590-601`、`608-618`。
13. 服务端 bus 有界 1024、满即丢、只 debug 日志，且丢事件不消耗 seq：`core/src/events/bus.rs:21`、`93-98`；`server.rs:593`。
14. 服务端写帧 10s 超时，超时就断开整条连接：`core/src/gateway/server.rs:725-727`、`595-597`。
15. 编排卡片按 `meta.session` 过滤，未知 run 直接丢弃：`useOrchestrationRuns.ts:204-208`、`252-253`。
16. 卡片与等待指示的秒数都来自 1s `setInterval`：`useOrchestrationRuns.ts:154-160`、`OrchestrationRunCard.vue:61-63`、`useChatStream.ts:302-307`、`173-195`。
17. 流渲染走 rAF，隐藏页有 250ms 兜底：`useChatStream.ts:248-260`、`584-617`。
18. 重连后会话恢复失败只 `console.warn`：`useChatRpcEventHandlers.ts:1608-1613`；`_gap` 只 warn：`stores/rpc.ts:173-175`。
19. 断连时会在消息流插一条系统提示（可作为判别证据）：`useChatRpcEventHandlers.ts:1636-1649`。

---

# 「31 秒后页面整体不再响应事件、控制台无报错」的可能路径（按可能性排序）

### H1｜主线程被长任务卡死（最符合「两个秒数同时冻结」）
事件在 `onmessage` 里同步执行（`rpc.ts:556-666`），监听器里又是同步的深比较/JSON/Markdown 工作：`useChatStream.ts:619-634`（每次 flush 全文 Markdown 重解析）、`useOrchestrationRuns.ts:146-152`（`deep:true` watch 里 `JSON.stringify` + `localStorage.setItem`，每帧一次）。任一帧触发超长同步段，就会同时冻住：Vue 更新、两个 1s 定时器、以及 `rpc.ts` 自己的 pong/tick 看门狗 → 徽标永远「就绪」、无 close、无 console error。
**判别**：Performance 面板录一段，看 31s 附近是否有 >30s 的单个长任务；或看 Network → WS → Frames 是否**仍在持续收到帧**（帧在、UI 死 → 主线程问题，不是传输问题）；点击页面是否完全无响应。

### H2｜seq 断档后进入「永久丢帧但连接不关」的锁定态
`rpc.ts:900-911`：gap 分支不推进 `_lastSeq`，只靠 `close()`→`onclose` 复位；一旦 close 未被观察到或 `_gap` 监听器抛异常打断，之后**每帧都被判 gap 丢弃**，socket 仍 OPEN，状态仍 `connected`。
**判别**：控制台若持续刷 `[RPC] Sequence gap detected`（`stores/rpc.ts:173-175`）而同一条 WS 连接没有新建，即命中；若看到一条新的 WS 连接建立且事件恢复，则是「正常 gap→重连」，问题退化为 H4。

### H3｜重连后本轮终态帧未被补回（卡片永久「运行中」）
gap/recycle 会关闭 socket（`rpc.ts:668-677`、`808-836`）；`run_completed` 若落在断档窗口，只能靠 `sessions.messages.subscribe(since_stream_seq)` 补拉（`useChatSessionSubscription.ts:303-404`，预算 7s/15s，`sessionBootstrapContract.ts:9-11`），失败仅 warn（`useChatRpcEventHandlers.ts:1608-1613`）。而 `useOrchestrationRuns` 对未知/缺失 `runId` 的终态帧直接 `return`（`252-253`），不会自愈。
**判别**：消息流里是否出现「Connection lost — trying to reconnect…」（`useChatRpcEventHandlers.ts:1636-1649`）；Network 面板里 31s 后是否有一次 WS 重连、重连时 `sessions.messages.subscribe` 是否超时。此路径下**秒数仍会继续走**，与「停在 31s」矛盾，可用于排除。

### H4｜服务端按连接静默丢事件（无 gap、无重连）
慢客户端期间 bus 1024 缓冲溢出，`try_send` 丢弃（`events.rs` 的 `bus.rs:93-98`），且 seq 是在发送时分配（`server.rs:593`），**丢事件不产生断档**，客户端无从察觉；tick 若继续到达，看门狗也不会判死。
**判别**：抓 WS Frames，看是否 `tick` 帧持续到达而 `session.event.progress` 缺失；网关日志搜「事件订阅者缓冲已满，丢弃事件」或读取 `dropped_events()` 计数（`bus.rs:101-104`）。此路径下 75s 内也不会断线，与「徽标就绪」一致，但同样**秒数会继续走**。

### H5｜会话/任务/epoch 过滤粘性丢帧（完全静默）
`streamEvents.ts:46-54` 的 task 号守卫、`56-60` 的 epoch 守卫、`62-78` 的 stream_seq 守卫、`useOrchestrationRuns.ts:204-208` 的 `meta.session` 守卫，任一判据取错都会让此后的事件全部 `return`，没有日志、没有 error。
**判别**：临时挂一个 `rpc.on('*', (e,p,m)=>console.log(e, m))`（`rpc.ts:663-664`）看帧是否到达；若帧到达但 UI 不动、且**秒数仍在走**，即命中。再逐项对比 `payload.key`、`payload.task_id`、`payload.epoch`、`meta.session` 与当前 `sessionKey`/`activeStreamTaskId`。

### H6｜页面被浏览器节流/遮挡，渲染停更（非事件问题）
`document.hidden` 时 rAF 暂停（`useChatStream.ts:589-591` 有定时器兜底，但整体帧率仍被压），`useRelativeNow.ts:18`、`32-63` 等也会暂停计时。
**判别**：卡住时在控制台看 `document.visibilityState`；把窗口切回前台后秒数**一次性跳进**（而不是继续冻结）即可确认。此路径与「Python 客户端 41.3s 正常收到 run_completed」完全相容。

### 参考：可以排除的路径
- `session.event.progress` 被当作 `res` 丢掉：**不可能**，事件分支不查 `_pending`（`rpc.ts:659-665` vs `639-658`）。
- 监听器抛异常导致「此后全部不再分发」：**不成立**（浏览器仍继续投递），而且必然在控制台留下未捕获错误。
- 客户端入站队列满：**不存在**该队列（`rpc.ts` 无任何入站缓冲/上限）。

---

# 最小修复建议（只给思路，不改代码）

1. **拆掉 seq 的「一断就关 + 不推进水位」设计**：`_noteIncomingFrame` 里把 `_lastSeq` 更新为 `max(_lastSeq, seq)`，gap 只作为可观测信号（并带上 `expected/actual/event`），不要用「关闭整条连接」来兜底；至少保证 gap 分支不会因监听器异常而跳过 `close()`。
2. **每个监听器独立 try/catch**（`rpc.ts:631/662/664/879/906/926/964`），把异常汇聚到一个 `_error` 通道（`console.error` + 可选上报），保证同帧其它监听器与 `'*'` 不收影响，且 `_gap`/`_state` 回调永不影响连接状态机。
3. **让连接状态反映「心跳健康」而不只是 socket 状态**：把 `_lastFrameAt`/`_lastPongAt` 暴露出去，超过 2×tick 就降级为 `stalled`，别让徽标在「75 秒死寂」期间继续显示「就绪」。
4. **静默丢帧全部补日志与补偿**：`JSON.parse` 失败、`type` 未知、`res` id 未匹配、事件被 session/task/epoch 过滤，至少 `console.debug/warn` 带事件名与关键字段；`'*'` 上一个统一的「未处理事件」计数，便于下次现场取证。
5. **重连/断档后强制对账**：`_state === 'connected'` 或发生 `_gap` 时，对当前会话无条件拉一次 `sessions.messages.snapshot`（而不是仅依赖 7s 预算内的 subscribe），并用快照校正 `run`/流状态；`useOrchestrationRuns` 对未知 `runId` 的 `run_completed/run_failed` 不要 `return`，直接建一条已完成 run 或触发一次进度回查。
6. **把事件里的重活移出同步路径**：`session.event.progress` 只入队并做 rAF/微批合并更新；`useOrchestrationRuns` 的深 watch 持久化改为节流（例如结束态才写、或 idle 回调里写），避免每帧 `JSON.stringify`+`localStorage` 同步落盘。
7. **按服务端下发的 `max_frame_bytes` 做客户端上限**：超限帧记日志并丢弃，避免一个超大帧同步 `JSON.parse` 把主线程钉死。
8. **服务端丢弃要可观测**：`bus.rs:94-98` 从 `debug!` 提到 `warn!` 并把 `dropped_events()` 周期性放进 tick 帧或 `doctor.status`，否则「无 gap 的丢事件」永远查不到。

排查已完成，范围覆盖前端编排状态机、会话切换/水合、聊天步骤指示的来源与计时器，以及对应的 Rust 网关事件发布与传输路径。下面所有结论都给出 `文件:行号`，并且区分了「代码可证明的事实」与「现场判别方法」。

---

## 一、事实清单

### A. `handleFrame` 的分支与提前 return（`webui/src/composables/chat/useOrchestrationRuns.ts`）

- 非编排帧直接丢弃：`useOrchestrationRuns.ts:205-206`（`payload.kind !== 'orchestration'`）。
- 会话不匹配丢弃：`useOrchestrationRuns.ts:207-208`（`frame.meta.session !== sessionKey.value` 时 return）。
- runId 兜底：`useOrchestrationRuns.ts:210-211`，`str(payload.runId) || "run-local-${++seq}"`。非字符串/缺失的 runId 会被替换成**新的合成 id**。
- `run_started`：`useOrchestrationRuns.ts:213-222`，先 `ensureTicker()`，再 `upsertRun`（新 run 默认 `status:'running'`，见 `177-196`）。
- `member_started`：`useOrchestrationRuns.ts:227-249`；**找不到 run 直接 return**（`228-229`）；找到则 `ensureTicker()`（`230`）、补成员（`231-246`）、**把 `run.status` 强制改回 `running`**（`247`）。
- 其余 phase 的公共查找：`useOrchestrationRuns.ts:252-253`，**找不到 run 直接 return**；`memberId` 找不到成员时 `member=undefined`（`254`）。
- 各 phase 的 `member` 守卫：`tool_call` `256`、`tool_result` `272`、`member_completed` `286`；成员缺失时这些分支全部跳过。
- `lead_synthesizing`：`298-301`；`run_completed`：`304-318`；`run_failed`：`320-326`。

结论（回答 Q1）：
1. `206`、`208` 只影响单帧，不会单独把 run 卡在 running（若 `208` 生效，`run_started` 也会被丢，卡片根本不存在）。
2. `228-229`（member_started 找不到 run）会丢弃成员行；run 不会因此卡住。
3. **`252-253` 是唯一会把 run 永久钉在 running 的提前 return**：`run_completed` / `run_failed` 一旦在这里被丢（runId 不一致、run 被淘汰、run 已被会话切换替换、runId 缺失），卡片就再没有任何终态入口。
4. `254 + 256/272/286`：成员缺失时结果帧静默丢弃，成员行会永久 running（卡片整体仍可能正常完成）。
5. 未知 phase 无日志、无兜底（函数末尾自然返回，`320-327`）。

### B. ticker（`now`）的启停（回答 Q2）

- 启：只有三个 phase 会调用 `ensureTicker()` —— `run_started`（`useOrchestrationRuns.ts:214`）、`member_started`（`230`）、`tool_call`（`257`）。`tool_result` / `member_completed` / `lead_synthesizing` / `run_completed` / `run_failed` **都不会**启 ticker。
- `ensureTicker`：`useOrchestrationRuns.ts:154-160`，`if (ticker) return`；每 1s `now.value = Date.now()`，然后若不存在 running 就 `stopTicker()`（`158`）。
- 停：仅四处
  1. tick 回调自身判断无 running（`158`）；
  2. 会话切换 watcher（`139`）；
  3. `clear()`（`331-334`，当前全仓无调用点）；
  4. `onBeforeUnmount(stopTicker)`（`337`）。
- 卡片耗时：`OrchestrationRunCard.vue:61-64`，`endedAtMs ?? props.now`；运行中即 `now`（父级 `ChatView.vue:229` 传 `orchestrationNow`，`ChatView.vue:3301`）。

精确结论：
- **「status 仍 running 但 ticker 已停」在本文件内没有可达路径**：会停 ticker 的 `139`/`333`/`337` 之后，runs 分别被 `readRuns()` 替换（`isRunLike` 只接受 completed/failed，见 `84-90`）、清空、组件卸载——可见卡片都不存在了；`158` 的自停条件本身要求没有 running。
- **「ticker 停住但卡片仍显示运行中」只有一个代码自洽的成因**：`ticker` 变量非空，但宿主文档的定时器被整体挂起（标签页隐藏/最小化、WebView2 挂起、bfcache 冻结）。此时回调不再执行，`now` 停在最后一秒；而 `ensureTicker()` 的 `if (ticker) return`（`155`）会让后续 `run_started`/`member_started` **也无法修复**。这不是本 composable 的状态机造成的。
- 反向（更常见的现场）：终态帧丢失但 ticker 正常，卡片会**一直递增**（无上限、无静默超时），只是永远显示「运行中」。

### C. 会话切换 watcher 与 running 不落盘（回答 Q3）

- 切换 watcher：`useOrchestrationRuns.ts:136-143` —— `stopTicker()` → `runs.value = readRuns(newSession)` → `now = Date.now()`。
- 只落终态：`useOrchestrationRuns.ts:146-152`（`filter(run => run.status !== 'running')`）；`isRunLike` 只认 `completed|failed`（`84-90`）。所以切走再切回，running 的卡片**永久消失**，且无法恢复。
- 切走后迟到的帧会被 `208` 按 `meta.session` 丢弃，终端帧也救不回来。
- 会在编排进行中改变 `sessionKey` 的入口：
  - 路由 query 变化：`ChatView.vue:4353-4365` → `switchToSession`；
  - `persistSession` 的归一化与 `router.replace`：`useChatSessionRoute.ts:52-68`（`canonicalSessionKey`：`utils/chat/sessionKeys.ts:26-32`）；
  - 草稿被服务端接受后物化：`ChatView.vue:2589-2596`（`materializeDraftSession` → `persistSession`）；
  - 草稿重绑：`useChatSessionRuntime.ts:156-180`（`rebindDraftSession`，`sessionKey.value = key` 在 `173`），入口 `ChatView.vue:2773-2779`；但守卫 `isPristineDraftForRecovery`（`ChatView.vue:2757-2771`）要求 `!isStreaming`、无消息、`!provisionalDraftUsed`，而编排发送已 `markProvisionalDraftUsed()`（`ChatView.vue:3398`）且编排叙述会开流（见 E），所以**编排进行中基本被拦住**；
  - 显式新建任务：`ChatView.vue:4413-4429` → `startDraftSession`（`useChatSessionRuntime.ts:184-195`），无编排守卫，可切走；
  - bootstrap 完成本身**不写 sessionKey**（`useChatSessionBootstrap.ts:112-119` 只做 key 一致性判定；`handleAuthoritativeSessionSubscription` `ChatView.vue:2737-2755` 不改 key）。
- 触发后的表现：卡片**消失**（而不是卡住），聊天侧同时被 `resetSessionRuntimeState` 重置；若用户又切回，仍为空桶。属于「丢卡」类缺陷，不是「永久 running」。
- 附带风险：`writeRuns(sessionKey.value, …)`（`useOrchestrationRuns.ts:149`）用的是**回调执行时的全局 sessionKey**，而不是该 runs 数组所属会话，存在切换瞬间写错桶的理论风险。

### D. 终态与迟到帧 / 后端是否补发（回答 Q4）

- `run_completed` 只查找一次：`useOrchestrationRuns.ts:252` + `304-318`；无重试、无缓存、无幂等表。
- `member_started` 会把终态改回 running：`useOrchestrationRuns.ts:247`，并重启 ticker（`230`）。即**代码上「终态先到、迟到 member_started 把状态改回 running」是可能的**，而且此后再无终态就会永久 running。
- 后端是否补发：
  - `member_started` 只在子任务真正开始（拿到并发闸门后）发一次：`core/src/agent/subagent.rs:438-458`；`member_completed` 在同一任务结束发一次：`subagent.rs:484-494`。
  - `run_completed` 在 `team.run_p2p` 的所有成员 `wait_all()` 之后才发：`core/src/agent/team.rs:318-319`、`428`，发布点 `core/src/orchestration/mod.rs:2399-2408`。
  - 因此**同一进程内不会**在 `run_completed` 之后补发 `member_started`。
  - 网关也没有重放：`EventBus` 虽有 2000 条历史缓冲和 `history(since)`（`core/src/events/bus.rs:18,106-115`），但 WS 侧只 `subscribe("**")`（`core/src/gateway/server.rs:495`），全仓网关代码没有调用 `bus.history(...)`；断线重连**不补发** progress 事件。
- 结论：迟到 member_started 需要「重复帧/代理重放/重复 run_started」才会发生；当前后端路径不产生，但前端没有幂等/单调性保护，属于可被任何重复投递触发的隐患。
- **真正的后端 id 不一致缺陷**（不是乱序，但同样造成永久 running）：后台蜂群**失败/超时**路径补发的 `run_failed` 用的是 long_running 的 `taskId`（`core/src/gateway/team.rs:272-287`，`runId: tid2`），而 `run_started`/成员帧/成功的 `run_completed` 用的是 `orch-<ts>-<uuid>`（`orchestration/mod.rs:2422-2437`）。失败路径的终态永远匹配不上卡片。

### E. 「仍在等待模型 / 正在工作」的真正来源，以及和编排卡片的关系（回答 Q5）

来源（聊天侧，完全是另一套）：
- `streamPhaseLabel`：`useChatStream.ts:156-170`；`seconds>=10 && label==='Planning next step'` → `chat.stream.stillWaiting`（`168`，`locales/zh-Hans.json:5070` = 「仍在等待模型」）；超过 20s 无信号 → `chat.activity.stale`（`useChatStream.ts:159-163`，`zh-Hans.json:4633` = 「仍在工作 —— 暂无新信号」）。
- 秒数：`streamTurnElapsedSeconds`（`useChatStream.ts:190-195`）与 `streamPhaseElapsed`（`173-187`），由 `streamActivityTick` + `streamActivityTimer` 每秒自增（`131-132`、`303-307`）；`streamTurnStartedAt` 在 `startStreaming()` 设置一次（`387`）。
- 渲染点：`ChatView.vue:310`（`v-if="isStreaming && streamBubble"`）→ `ActivityDisclosure`（`312-320`）+ `HeartbeatWaitIndicator`（`321-327`）；`liveActivityPhaseLabel`（`ChatView.vue:3012-3029`）输出「正在工作」（`assistantActivity.ts:199-205`，`zh-Hans.json:4595`）。
- 驱动信号：`session.event.thinking`（`useChatRpcEventHandlers.ts:1444-1451` → `appendThinkingDelta` `622-653`，未在流中就 `startStreaming()` `624`）；`run_heartbeat`（`959-983`）；`state_change`（`938-956`）。
- 关键意外耦合：**蜂群编排自己会点亮这个聊天流**。`dispatch_team_sized` 在 `run_started` **之前**发了一条 `Thinking` 叙述（`orchestration/mod.rs:2349-2352`，事件发布 `2550-2557`），前端收到后 `startStreaming()` + `showThinkingIndicator()` 把活动标签设为 `Planning next step`（`useChatStream.ts:648-651`）。所以编排卡片和「正在工作/仍在等待模型」会同时出现，且两个起点几乎同一毫秒（`2349` 早于 `2356-2360`）。
- 领综合阶段的 `Thinking`：`synthesize` → `lead.process_input`（`orchestration/mod.rs:2470-2487`），`process_input` 在调用模型前发 `Thinking`（`core/src/agent/runtime.rs:583-587`），模型返回后再发 **`EventType::Done`**（`runtime.rs:621-625`）。因此聊天侧在 t≈18s（成员完成、开始综合）收到一次「思考」刷新 liveness，在 t≈41.3s 收到 `Done` 准备收尾。

判别结论：
- **不是同一个事件源，也不是同一个 ticker**：编排卡片用 `session.event.progress` + `useOrchestrationRuns.now`；聊天指示用 `session.event.thinking/run_heartbeat/state_change` + `streamActivityTick`。两个 `setInterval` 独立、只看 `Date.now()`。
- **两边秒数相同不代表共用时钟**：两个时钟都在发送瞬间起步（`orchestration/mod.rs:2349` 与 `2356`），所以任一时刻读数天然相同。
- **t=31s 出现「仍在等待模型 · 31s」在代码上完全自洽**：t≈18s 领综合发了 `Thinking` 刷新 `lastSignalAt`，到 t=31s 才 13s（<20s，未 stale），而 `Planning next step` 自 t≈0 起已 31s（>=10s）→ 正好命中 `stillWaiting`，秒数取回合时钟 31s。这也反证了：**观察时刻是 31s，而不是 UI 冻结在 31s**。
- 两端同时「不收尾」的真正共同点不在计时器，而在**终态帧**：`Done` 与 `run_completed` 在 41.3s 相邻发布，前端两者都没生效。若前端真的收到 `Done`，`handleRpcAny` 的 done 分支会 `endStreaming()`（`useChatRpcEventHandlers.ts:1473-1519`），聊天指示会消失；它没消失 → 这一对终态帧没到达或被丢弃。
- 另外注意会话过滤的不对称：编排帧用 `meta.session`（`ChatView.vue:4191-4196`），而聊天事件走 `payload.sessionKey`（`utils/chat/streamEvents.ts:22-25`），编排产生的 `Thinking/TextDelta/Done` 载荷**不带 sessionKey**（`orchestration/mod.rs:2550-2557`、`runtime.rs:583-587/621-625`），因此聊天侧对它们是「无 session 即放行」，存在跨会话串流/收尾的风险。

### F. 兜底对账（回答 Q6）

- `useOrchestrationRuns` 内部**没有任何**超时、静默检测、二次查询；`activeCount`（`329`）也没被任何看门狗消费。
- `ChatView` 从未调用 `long_running.list`（全仓仅 `ExpertCenterView.vue:534`、`EngineHealthView.vue:330`）。
- 会话历史/快照只能恢复聊天侧（`useChatRpcEventHandlers.ts:501-531`），且 Rust 回退实现是空快照（`core/src/gateway/methods.rs:1539-1555`），progress 事件不在快照/重放内。
- 现有最合适的对账入口：**`long_running.list`**（`core/src/gateway/protocol.rs:398`、`methods.rs:2153`、`core/src/gateway/long_running.rs:11-21`），返回 `taskId/status/lastHeartbeatMs/retryCount/checkpoints`（`core/src/automation/long_running.rs:545-562`），终态检查点里就有 `lead_reply/summaries`（`core/src/gateway/team.rs:288-295`）。
  - 障碍：编排卡片的 `runId`（`orch-*`）与台账 `taskId` 不同源，`run_started` 载荷不带 `taskId`，而前端拿到 `orchestrate.run` 的 `res.taskId` 后只用于 toast（`ChatView.vue:3404-3421`、`3436-3442`）就丢弃了。要能对账，必须先持久化这份 taskId，或让后端在 `run_started` 里带上台账 id 并统一三处 runId。
  - 次选：`sessions.messages.subscribe` 的权威 live 快照（`sessionKey`/`task_id`/`events`），但它不包含编排成员与工具过程，且侧车离线时为空。

---

## 二、「卡片永久 running」候选代码路径（按可能性排序 + 判别方法）

1. **终态帧在传输层丢失（最可能）**
   - 路径：`run_completed`（`orchestration/mod.rs:2399-2408`）与领综合的 `Done`（`runtime.rs:621-625`）在 41.3s 相邻发布，走同一连接的事件循环（`core/src/gateway/server.rs:590-600`）。任一环节失败即双双丢失：
     - 总线订阅者缓冲满 `try_send` 丢帧（`core/src/events/bus.rs:20-21,93-98`）；
     - 单帧写超时 10s 直接断开（`server.rs:719-731`）；
     - 客户端 `seq` 断档：**该帧不派发**并主动关连接（`webui/src/lib/rpc.ts:894-912`），重连后不补发（`core/src/gateway/server.rs:495` 无 `history` 调用）。
   - 支持证据：独立 Python 客户端在同一时刻收到了 `run_completed(ok=true)`；页面无报错；前端两套指示都没收尾。
   - 判别：看卡片秒数是否继续增长（是 → 帧丢失；否 → 见第 2 条）；查网关日志 `ws: select 循环单轮耗时异常`/`ws send timeout`/`事件订阅者缓冲已满`（`server.rs:641-647,725-731`、`bus.rs:94-96`）；查前端 `_state` 是否在 31–41s 间出现 `disconnected`/`connected`（`lib/rpc.ts:667-676`）；重连后 `localStorage` 里该会话桶是否仍无 completed 记录（`useOrchestrationRuns.ts:146-152`）。

2. **页面/WebView 计时器被整体挂起（若 31s 是真的冻结）**
   - 路径：两个独立 `setInterval`（`useOrchestrationRuns.ts:156`、`useChatStream.ts:303-307`）同时停摆只可能来自文档级挂起；`ticker` 非空还会让 `ensureTicker` 的 `155` 短路，无法自愈。终态帧可能已到但未渲染，也可能同时丢连接。
   - 判别：重新聚焦后秒数是否「跳变」；同一时刻其它时间显示（相对时间、日志时间戳）是否也停；网关是否有对应时间的写超时/断连日志。

3. **后端终态 runId 不一致（后台失败/超时路径）**
   - 路径：`core/src/gateway/team.rs:272-287` 补发 `run_failed` 用 `runId: tid2`（台账 taskId），而卡片 runId 是 `orch-...`；前端在 `useOrchestrationRuns.ts:252-253` 丢弃。
   - 判别：后端日志/台账显示 failed，但卡片仍 running；`run_failed` 载荷里的 runId 形如任务 id 而非 `orch-*`；复现条件为「1h 超时或 `dispatch_team_sized` 返回 Err」。

4. **run 被换掉/淘汰/卸载（表现是卡片消失，不是卡住）**
   - 路径：会话切换 `useOrchestrationRuns.ts:136-143` + 不落盘 `146-152`；`MAX_RUNS=6` 淘汰 `195`；ChatView 卸载时 progress 订阅在 `unsubs` 被退订（`ChatView.vue:4191`、`4317`）且 `cleanupStream()`（`4327`）。
   - 判别：卡片是否整个消失；`sessionNavigationDiag`（`useChatSessionRoute.ts:56-61`）是否有切会话记录；localStorage 桶是否为空。

5. **迟到/重复的非终态帧把终态改回 running**
   - 路径：`member_started` → `useOrchestrationRuns.ts:247`（以及重复 `run_started` 重置 `startedAtMs`，`213-221`）。后端不补发（`subagent.rs:452-458`、`team.rs:318-319/428`），只在重复投递/代理重放时出现。
   - 判别：卡片是否出现 completed → running 的回跳；抓包看是否存在两条相同 `runId+memberId` 的 `member_started`。

6. **`meta.session` 与当前 `sessionKey` 不一致**
   - 路径：`useOrchestrationRuns.ts:207-208`。注意这会把 `run_started` 一起丢掉，所以通常表现为「没有卡片」，除非中途切换会话（此时卡片消失）。
   - 判别：`run_started` 是否也曾缺失；前端 sessionKey 与后端 session 字符串是否在归一化上不同（`sessionKeys.ts:26-32`）。

---

## 三、最小修复建议（只描述思路）

1. **终态可靠化（首要）**
   - 后端：把 `team.run.background` 失败/超时路径的 `run_failed.runId` 改成编排 runId（`core/src/gateway/team.rs:272-287`），或在 `run_started` 载荷里带上 `taskId` 并让三处终态统一使用同一 id。
   - 传输：对 `progress` 终态帧加「至少一次」语义（重连后按 `runId` 补发/查询），或前端在 `_state === 'connected'` 与 `run_started` 后启动一次对账。
2. **前端对账看门狗（最小改动、收益最大）**
   - 在 `useOrchestrationRuns` 内：running 且超过阈值（如 2×心跳 15s，或进度静默 30s）无帧时，调用 `long_running.list`（按提交时保存的 taskId）把卡片收敛为 completed/failed；台账缺失/心跳过期则标记 interrupted。同时把 `orchestrate.run` 返回的 `taskId` 持久化（`ChatView.vue:3404-3442` 目前丢弃）。
   - 在 `session.event.progress` 的 phase `run_completed/run_failed` 到达时，顺带结束由编排叙述点亮的聊天流（若该流不是 chat.send 建立的），避免「卡片完成了、聊天指示还在等」。
3. **状态机单调性**
   - `run_completed/run_failed` 置终态后不再接受非终态帧（`member_started` 不要无条件 `run.status='running'`，`useOrchestrationRuns.ts:247`）；对 `(runId, phase, memberId)` 去重；`run_started` 重复到达不得重置 `startedAtMs`。
   - 把 `252-253` 的静默丢弃改成可观测（日志/计数），便于定位 id 不一致。
4. **会话切换与生命周期**
   - running run 在切走时不要直接丢：内存里按会话保留，并在回来时标记 stale/interrupted；或至少把运行时长与状态落盘并注明「上次未收尾」。
   - `writeRuns` 绑定 runs 所属会话而非当前 `sessionKey`（`useOrchestrationRuns.ts:149`）。
   - 把 `session.event.progress` 订阅移到路由存活的订阅集合（与 `globalRpcSubscriptions` 同级），避免离开对话页即永久丢失编排进度（`ChatView.vue:4191` vs `4317-4322`）。
5. **聊天侧解耦与过滤**
   - 编排叙述/领综合产生的 `Thinking/TextDelta/Done` 要么带 `sessionKey`（或统一让 `handleRpcAny` 使用 `meta.session`），要么改用独立事件命名空间，避免跨会话点亮/收尾聊天流。
   - 明确约定「orchestrate.run 不负责聊天流的开始与结束」：若保留叙述展示，用编排卡片自己的叙述区域，不要让 `startStreaming()`（`useChatRpcEventHandlers.ts:624`）承担。

---

### 一句话归因

这次现象最符合的解释是：编排叙述在 t≈0 同时点亮了编排卡片和聊天流（两者秒数因此始终相同），t≈18s 领综合的 `Thinking` 让聊天指示在 t=31s 仍处于「仍在等待模型」；t≈41.3s 的 `Done` 与 `run_completed` 这一对终态帧没有落到这个浏览器连接上（断流/断档/总线丢帧，且重连无补发），于是卡片永久 running、聊天指示永久等待。前端状态机本身没有能让「可见的 running 卡片」停表的路径，`handleFrame` 里只有 `useOrchestrationRuns.ts:252-253` 这一处提前 return 会把终态静默吞掉；而全仓没有任何编排对账机制，最合适的补位入口是已有的 `long_running.list`。

三个方向的排查结论一致，指向同一类问题：终态帧在网络传输或连接断开时丢失，而且没有任何补偿机制。按严重程度开始统一修复。

我先并行启动两条真实门禁（Rust / 前端），同时派两个只读核查代理交叉验证对账链路。

我会先检查是否有相关技能适用，然后并行探查代码。

我会先阅读目标文件，并检查是否有相关的项目记忆。

以下核查结论全部来自对 `d:\Downloads\Marguerite` 的静态逐行追踪（链路注册、发帧、总线缓冲、WS 响应、前端消费五段都读到了实现与调用点）。本次是只读核查，未编译、未运行测试，因此下面把「代码路径成立」与「运行时必然收敛」区分开来列出。

## 一、逐项核实（按你给的顺序）

### 1. `orchestration.status` 实现本体

**`pub async fn status` 全文**：`d:\Downloads\Marguerite\core\src\gateway\orchestrate.rs:165-203`
- 取参：`:166` `param_str(params, "sessionKey", "sessionKey", "")`
- 窗口：`:167-171` `windowSecs`（camel 专用）默认 900，clamp 30..3600
- 时间下界：`:172-174` `std::time::Instant::now().checked_sub(...)`，失败回退 `Instant::now()`
- 遍历：`:177` `ctx.bus.history(since)`
- 类型过滤：`:178` `env.r#type != EventType::Progress`
- 会话过滤：`:181` `!session.is_empty() && env.session != session`
- kind 过滤：`:184-189` `env.payload.as_object()` + `obj.get("kind") == Some("orchestration")`（顶层）
- 聚合：`:190-200` 按 `env.session` 覆盖写，输出 `sessionKey/phase/runId/at/payload`
- 返回：`:202` `json!({ "runs": ... })`

**bus 字段类型与 history 签名**：匹配。
- `d:\Downloads\Marguerite\core\src\gateway\methods.rs:223-229` → `pub bus: Arc<EventBus>`（`:228`）
- `d:\Downloads\Marguerite\core\src\events\bus.rs:128` → `pub fn history(&self, since: Instant) -> Vec<Envelope>`
- `Arc<EventBus>` 自动解引用可调用，无类型不匹配。

**过滤条件与真实发帧的 EventType 一致**：一致。
- 编排进度统一由 `ProgressReporter::emit` 发布：`d:\Downloads\Marguerite\core\src\agent\subagent.rs:134-152`，其中 `EventType::Progress` 在 `:147-151`。
- 网关兜底失败帧同样是 Progress：`d:\Downloads\Marguerite\core\src\gateway\team.rs:282-293`（`EventType::Progress` 在 `:283`）。
- 反例不会误命中：`d:\Downloads\Marguerite\core\src\orchestration\mod.rs:1336-1345` 的 `emit_step` 里 `"kind": spec.kind`（如 doc/code），但调用方传的是 `EventType::StepStart/StepFinish`（`:1243-1245`、`:1265-1266`、`:1275-1276`），会被 `:178` 的类型过滤挡掉。

**kind 确实在 payload 顶层**：是。
- `ProgressReporter::emit` 在 `:140` 执行 `obj.insert("kind", "orchestration")`，`:141` 插 `phase`，`:142` 插 `runId`，然后 `:147-151` 整体作为 payload 发布。
- 兜底帧也是顶层字面量：`team.rs:284-290`。
- 会话键一致：`orchestrate.rs:246-251` 由 `sessionKey` 得出 session；`:379-383`（team/expert）、`:392-396`（swarm）、`:428`（subagent）都把它交给 `set_event_bus`；`team.rs:130-144` 同样以 `sessionKey` 建立 reporter 会话。前端 `ChatView.vue:3414` 传的就是同一个 `sessionKey.value`。

### 2. 注册与分派

- 常量实际名叫 **`ASYNC_ONLY_METHODS`**（不是 `ASYNC_METHODS`）：`d:\Downloads\Marguerite\core\src\gateway\methods.rs:232-300`，`"orchestration.status"` 在 `:299`。
- dispatch 匹配臂存在且调用正确函数：`methods.rs:847-850` → `crate::gateway::orchestrate::status(ctx, &params).await`。
- 可达顺序没问题：异步 match 在 `:655-852`，位于 Python 代理解析 `:856` 之前；`ops_dispatch`（`d:\Downloads\Marguerite\core\src\gateway\ops_dispatch.rs:73-81`）只认 `ops.`；`PY_ENGINE_PREFIXES`（`methods.rs:87-116`）不含 `orchestration.`。
- `SUPPORTED_METHODS` 已声明：`d:\Downloads\Marguerite\core\src\gateway\protocol.rs:21`（数组起点）、`:449`。
- 握手会下发：`d:\Downloads\Marguerite\core\src\gateway\server.rs:931` `hello_frame(&id, SUPPORTED_METHODS, SUPPORTED_EVENTS)`。
- 反向守卫存在（臂必须在 SUPPORTED_METHODS 里）：`protocol.rs:892-906`；前端契约脚本把 `ASYNC_ONLY_METHODS` 也算作实现来源：`d:\Downloads\Marguerite\webui\scripts\check-rpc-contract.mjs:143-152`。
- 同步路径会明确拒绝（不影响 WS）：`methods.rs:2306-2311` 返回 `ASYNC_ONLY`。
- pyengine 侧无需同步声明：`pyengine\src\opensquilla\gateway\scopes.py` 中不存在任何 `orchestration.*`（全目录检索无命中），且 Rust 臂先于 Python 代理返回。

### 3. 参数名

- `param_str` 定义：`d:\Downloads\Marguerite\core\src\gateway\_helpers.rs:19-25`，语义是「先取 camel，再取 snake，都没有用 default」。
- 调用处两个参数都传了 `"sessionKey"`（`orchestrate.rs:166`），等价于**只认 camelCase**，`session_key` 会被忽略并落到空串。
- 网关不做大小写转换：`protocol.rs:650-663` `parse_inbound` 原样 `v.get("params").cloned()`；`server.rs:570-577` 把 `frame.params` 直接交给 `spawn_slow_dispatch` → `dispatch`。
- 前端传的正是 `{ sessionKey: sessionKey.value }`：`d:\Downloads\Marguerite\webui\src\views\ChatView.vue:4208-4211`。**本次调用方一致，通。**

### 4. `bus.history(since)`

- 容量：默认 2000，`d:\Downloads\Marguerite\core\src\events\bus.rs:18`、`:186-190`。
- 写入发生在 publish 里，且与 `pub_at` 同步入队后 LRU 裁剪：`bus.rs:67-78`（`:72-73` 入队，`:74-77` 超容出队）。
- `since` 用的是 `std::time::Instant`（`bus.rs:10`、`:128`），发布时刻也是 `Instant::now()`（`:73`），与 `orchestrate.rs:172-174` 的 `checked_sub` 同一时间基准，语义正确。
- 返回顺序按时间升序：`VecDeque` 恒 `push_back`（`:72-73`），`history` 用 `iter()` 从队首到队尾过滤（`:131-135`），因此 `latest` 的「后写覆盖」等价于「取最新」，逻辑成立。

### 5. WS 响应包裹

- 成功帧：`d:\Downloads\Marguerite\core\src\gateway\protocol.rs:719-721` → `{type:"res", id, ok:true, payload}`。
- 由慢方法 runtime 统一包：`d:\Downloads\Marguerite\core\src\gateway\server.rs:699-702`。
- 返回体本身是 `{runs:[...]}`（`orchestrate.rs:202`），所以线上形状是 `payload.runs`。
- 前端客户端解析时取 `data.payload`：`d:\Downloads\Marguerite\webui\src\lib\rpc.ts:638-641`，所以 `rpc.call(...)` 拿到的是 `{runs:[...]}`，`res.runs` 成立。
- 前端类型断言 `{ runs?: Array<{ phase?: string; payload?: unknown }> }`（`ChatView.vue:4208`）与实际行字段 `{sessionKey, phase, runId, at, payload}`（`orchestrate.rs:192-198`）兼容（多余字段被忽略）。
- 关键一致性：`row.payload` 是完整 `env.payload`，因此仍带 `kind:"orchestration"`，能通过前端 `handleFrame` 的守卫（`d:\Downloads\Marguerite\webui\src\composables\chat\useOrchestrationRuns.ts:206`），随后 `:210-211` 读 `phase`/`runId`，`:308-330` 落 `completed`/`failed`。
- 定时与清理齐备：`ChatView.vue:4224`（20s）、`:4232-4234`（重连即对一次）、`:4225-4230` 与 `:4355-4356`（卸载清理）。

## 二、结论清单

### 【确认可用】
1. RPC 三处声明齐全且互相一致：`core\src\gateway\methods.rs:232-300`（:299）、`methods.rs:848-850`、`core\src\gateway\protocol.rs:449`；握手下发见 `server.rs:931`。
2. `ctx.bus` 类型与 `history` 签名匹配：`methods.rs:228` vs `events\bus.rs:128`。
3. WS 上下文与编排发帧共享同一份总线缓冲：`server.rs:132-138`（GatewayState.bus）、`:490`（`Arc::new(state.bus.clone())`、EventBus 内部为 Arc 缓冲）、`:495` 订阅 `**`；发帧侧见 `orchestrate.rs:428`、`team.rs:144/248-250`。
4. `EventType::Progress` 过滤与发帧一致：`agent\subagent.rs:147-151`、`gateway\team.rs:283`。
5. `kind` 顶层判定成立：`agent\subagent.rs:140`、`gateway\team.rs:285`；`emit_step` 的 kind=spec.kind 不会误命中（`orchestration\mod.rs:1243-1276` 用的是 StepStart/StepFinish）。
6. 会话键对得上：`orchestrate.rs:246-251/379-396/428`、`team.rs:130-144`，与 `ChatView.vue:3414` 同一字符串。
7. 参数 `sessionKey` 真实可读：`_helpers.rs:19-25`、`protocol.rs:650-663`、`server.rs:570-577`，与 `ChatView.vue:4210` 匹配。
8. history 写入/升序/`Instant` 语义正确：`events\bus.rs:67-78/128-136`、`orchestrate.rs:172-174`。
9. 响应形状 `payload.runs` 与前端断言匹配：`protocol.rs:719-721`、`rpc.ts:638-641`、`ChatView.vue:4208-4219`、`useOrchestrationRuns.ts:206/308-330`。
10. pyengine 白名单无需改动：`methods.rs:87-116` 无 `orchestration.`，且 `:655-852` 早于 `:856` 的 Python 代理。

### 【可疑/不匹配】
1. **900s 窗口会直接架空「永久卡住」场景**：`orchestrate.rs:167-174`。卡片若已卡超过 15 分钟，最新终态帧落在 `since` 之外，`runs` 返回空数组，前端每 20s 拉一次也永远收敛不了。这与事故描述「永久停在运行中」正面冲突。
2. **每会话只回 1 条最新帧，与前端最多 6 条 run 不匹配**：`orchestrate.rs:176/190-200` vs `useOrchestrationRuns.ts:68`。同一会话里若先有一次卡住的 run，后来又跑过别的 run，`status` 只会回后者；旧 run 永远拿不到终态。
3. **subagent 形态没有终态帧**：`gateway\orchestrate.rs:359-366` → `orchestration\mod.rs:2469-2489`（只 `begin_orchestration` 发 `run_started`，成员帧由 `subagent.rs:454-457/485-492` 发 `member_*`）。全仓 `run_completed`/`run_failed` 的 emit 点只有 `orchestration\mod.rs:2395/2401/2418/2452` 与 `team.rs:280-293`。该形态 live 与对账都收敛不了。
4. **同步 team 成功门禁失败时没有失败帧**：`orchestration\mod.rs:2409-2416` 的 `finish_dispatch(...)?` 提前返回，未补 `run_failed`；兜底 `run_failed` 只在后台蜂群路径（`team.rs:280-293`）。此时对账看到的最新帧是 `lead_synthesizing`，不符合前端的终态白名单（`ChatView.vue:4214`）。
5. **空 sessionKey 退化为「全会话」**：`orchestrate.rs:181` 在 session 为空时不过滤；前端 `useOrchestrationRuns.ts:207-208` 在本地 sessionKey 为空时也不过滤。draft/空键场景下理论上会把别的会话终态帧喂进本地视图（runId 不同一般不会命中，风险低）。
6. **参数契约不对称**：`orchestrate.rs:166` 两槽都写 `sessionKey`，不接受 `session_key`；`windowSecs` 也只读 camel（`:167-170`，且前端根本没传，`ChatView.vue:4210`）。本次调用方不受影响，但与仓库其他 RPC 的「camel+snake 双兼容」惯例不一致。
7. **2000 条是全局共享、非按会话**：`events\bus.rs:18/74-77`。跨会话、跨事件类型共享同一队列，高频会话可能把编排帧挤掉；因终态帧通常最新，风险中低，但「保证不丢」并不成立。
8. **history 纯内存，进程重启即清空**：`events\bus.rs:27-29/43-47`（无持久化）。网关重启后 `status` 恒返回空；只有当卡片同时消失（`useOrchestrationRuns.ts:145-152` 只持久化已结束 run）时才不致暴露。
9. `status` 声明为 `async` 但函数体无 `await`（`orchestrate.rs:165`），会被 `spawn_slow_dispatch` 丢到慢方法 runtime（`server.rs:688-717`）；功能无误，只是多一次跨 runtime 调度。

### 【缺失】
1. **后端零测试覆盖**：`orchestrate.rs:462-554` 的 5 个用例只测 `form` 解析、`route_meta`、`gate_form`，没有 `status`；全仓 `orchestration.status` 只出现在 `methods.rs`、`protocol.rs`、`ChatView.vue`，没有任何单测/集成测试引用。
2. **前端对账零测试**：`ChatView.vue:4205-4234` 未被任何测试引用；`webui\src\composables\chat\useOrchestrationRuns.test.ts` 只测 `handleFrame` 的 phase 状态机，不覆盖「RPC 返回 → 筛选终态 → 收口卡片」这一段。
3. **契约守卫不覆盖此链路**：`ChatView.vue:4208` 用的是 `rpc.call` 而非 `supportsMethod` 门控，而 `webui\scripts\check-rpc-contract.mjs:11-13` 明确只校验门控点，所以「方法未实现/未声明」这类漂移不会在本链路上被任何守卫发现。
4. **前端无法调大窗口**：`ChatView.vue:4210` 只发 `sessionKey`，后端默认固定 900s（`orchestrate.rs:170`），长静默场景无法自愈。
5. **返回行字段未闭环**：`at`、`sessionKey`、顶层 `runId` 在前端对账里均未使用（只用 `phase` 与 `payload`），说明这条响应结构从未被真正消费验证过。

一句话总结：**代码连线是通的**（注册、参数、事件类型、kind、总线、响应包裹、前端断言逐项对得上），但**运行时只在「终态帧发生在最近 15 分钟内、且该会话最新一条编排帧就是它」时才真的能收敛**；超时窗口（`orchestrate.rs:167-174`）与「每会话仅 1 条最新帧」（`orchestrate.rs:176-200`）是两个会直接复现原故障的硬约束，subagent 形态（`orchestration\mod.rs:2469-2489`）则完全没有终态帧可对。

## 审计结论（先给结论）

我逐行读完了前端两个文件、后端所有发布点以及 RPC/WS 链路。先说结论：这次修复只覆盖了「终态帧被 WS 丢帧/断线吞掉，但后端确实写过终态帧」这一条路径；**至少还有 6 类路径会导致卡片永久显示「运行中」，其中「子智能体（subagent）形态」是 100% 必现且对账完全无法修复的**。

以下内容全部为只读静态审计，未修改任何文件。

---

## 一、`webui/src/composables/chat/useOrchestrationRuns.ts` 逐行清单

文件：`d:\Downloads\Marguerite\webui\src\composables\chat\useOrchestrationRuns.ts`

### 1.1 所有写入 `status = 'running'` 的位置

| 行号 | 位置 | 触发条件 |
|---|---|---|
| 184 | `upsertRun()` 的 `created` 默认字段 `status: 'running'` | 任何 phase 首次为某 runId 建卡（实际只有 `run_started` 能建卡，因为其它 phase 都要求 `findRun` 命中） |
| 222 | `run_started` 分支 `status: existing ? existing.status : 'running'` | 新 run 置 running；已存在则保留原状态（防重放复活） |
| 242 | `member_started` 里新建 member `status: 'running'` | 成员首次出现 |
| 251 | `member_started` 分支 `if (run.status !== 'completed' && run.status !== 'failed') run.status = 'running'` | 迟到/重放的成员帧把 run 拉回 running（有终态保护） |
| 267 | `tool_call` 里新建 tool row `status: 'running'` | 工具调用开始 |

### 1.2 所有写入终态的位置

| 行号 | 位置 | 动作 |
|---|---|---|
| 309–321 | `phase === 'run_completed'` | `status='completed'`、`synthesizing=false`、`endedAtMs`、`reply`、按序回填 `summaries` 到 `member.summary` |
| 325–330 | `phase === 'run_failed'` | `status='failed'`、`synthesizing=false`、`endedAtMs`、`error` |

**除这两处之外，文件内没有任何其它把 run 落为终态的代码**（`activeCount` 333 行只读；`clear()` 335 行只在外部调用，ChatView 并未调用）。

### 1.3 四个专项检查

**(a) run 创建后若某帧缺失，是否永远没有终态？**
- `run_started` 缺失 → 不会建卡（`member_started`/终态帧都要求 `findRun` 命中，230–232、256–257），所以**不会出现卡住，只会没有卡**。
- `run_started` 到达、终态帧缺失 → 卡永久 running。文件内**没有任何超时/停滞兜底**：`ensureTicker()`（154–160）只做 UI 计时，`ticker` 的退出条件是「没有 running」，而 running 恰恰不会自己消失。据此，收敛完全依赖 ChatView 的对账或后端补发终态帧。

**(b) `run_started` 重复投递 / `run_completed` 早于 `member_started`（乱序）**
- 重复 `run_started`：安全。222 行沿用 `existing.status`，223 行只在新建时写 `startedAtMs`，不会把完成为 running，也不会重置起点。唯一残留风险：若该 run 已被 `MAX_RUNS=6`（68 行）挤出列表，重复帧会**新建一张 running 卡**（当前无服务端进度重放，实际难触发）。
- `run_completed` 先到：run 已存在 → 正常置 completed（308）。随后迟到的 `member_started` 受 251 行保护，run 不会复活，但**会在 234–249 行新建一条 `status: 'running'` 的成员行**；迟到的 `tool_call`（260–274）还会追加 running 工具行。结果：卡片头「已完成」，展开后成员/工具仍转圈（详见缺口 G10/G11）。
- `run_completed` 早于 `run_started`：256–257 `if (!run) return` → 终态被**直接丢弃**。此后若再有 `run_started`（当前只有重放才可能，网关不重放进度帧），就会造出一张永远等不到终态的卡。

**(c) 会话切换（`sessionKey` ref 变化）**
- 136–143 的 `watch` 会 `stopTicker()` 并从 localStorage 读新会话的桶，`runs.value` 整表替换 → **不会把上一个会话的 running run 带过来**。
- 但代价是：上一个会话里正在跑的 run 直接**从内存消失**（running 从不落盘，149 行），且它之后的终态帧会被 207–208 的会话过滤丢弃 → 回到该会话也只剩历史里那条 assistant 回复，**没有卡片**（不是卡住，是永久看不到这次编排）。
- 帧侧还有一层会话过滤（207–208，用 `meta.session`，服务端在 `gateway/events.rs:33-37` 写入，可信）。

**(d) localStorage 持久化后再加载**
- 146–152 写入时 `items.filter(run => run.status !== 'running')`（149），读取时 `isRunLike` 要求 `completed|failed`（84–90，状态判断在 88）→ **running 的 run 不会被持久化，重载后不会无限转圈**。
- 存储桶按会话分离（80–82），每桶 `MAX_RUNS=6`（99、149），无 TTL 但被 6 条上限封顶。这一项是**已覆盖**的。

---

## 二、`webui/src/views/ChatView.vue` 编排段落核查

文件：`d:\Downloads\Marguerite\webui\src\views\ChatView.vue`

| 行号 | 内容 |
|---|---|
| 224–231 | 渲染 `OrchestrationRunCard`（`v-for orchestrationRuns`，无任何状态兜底） |
| 3299–3301 | `useOrchestrationRuns(computed(() => sessionKey.value))`、`orchestrationRuns`、`orchestrationNow` |
| 3303 | `let orchestrationReconcileTimer`（setup 级变量） |
| 4193–4198 | 订阅 `session.event.progress` → `handleFrame` |
| 4205–4223 | `reconcileOrchestration()`：有 running 才请求；**只接受 `run_completed`/`run_failed`**（4214）；`catch {}` 全静默（4220–4222） |
| 4224 | `setInterval(..., 20_000)` |
| 4225–4230 | 卸载清理：`clearInterval` 并置 null，压入 `unsubs` |
| 4232–4234 | `watch(() => rpc.isConnected)` 重连后立即对账一次（`rpc` 是 Pinia store，`isConnected` 为 computed，可响应） |
| 4355 | `onUnmounted` 里 `unsubs.forEach(fn => fn())` → 定时器**确实会被清理** |

三项核查结论：

1. **卸载清理**：已覆盖（4225–4230 + 4355）。`stopTicker` 也有 `onBeforeUnmount`（composable 341 行）。
2. **会话切换时定时器是否重置**：没有重置，但也不需要 —— 每次 tick 内部读的是实时的 `sessionKey.value`（4210）。真正的问题是 **切换会话时不会立即对账一次**，且切换后 running 卡已被清空（见上文 (c)），所以「重置」不是缺口。
3. **对账失败是否静默 / `isConnected=false` 是否无限静默**：是，且比预想更糟。
   - `catch {}` 既不打日志也无 UI 提示（4220–4222）。
   - `rpc.call` 未传 `timeoutMs`，而 `lib/rpc.ts:266-288` 在断线时会**默认把请求放进 outbox 排队**（`options.queue !== false`），且 outbox 条目在 `_enqueueOutbox`（396–411）里没有超时；于是断开期间每 20s 追加一条永不结束的 pending 请求，全部静默。用户侧表现为「卡片一直转、界面毫无异常提示」。
   - 恢复连接后会 flush 一批重复的 `orchestration.status`，但仍只处理终态。
4. **「后端从未写过终态帧」的缺口**：**存在且未被覆盖**。对账的数据源是 `EventBus` 内存环形缓冲（`core/src/gateway/orchestrate.rs:177` 的 `ctx.bus.history(since)`），后端没写过终态帧 = 缓冲里没有终态 = 对账永远拿不到可接受的行；4214 行又会跳过所有非终态行。因此「进程崩溃/kill/panic/卡死」这类根本没有终态帧的场景，对账 100% 无效。

---

## 三、后端所有编排帧发布点（`core/src`）

| phase | 文件:行 | 所在函数 / 触发条件 |
|---|---|---|
| `run_started` | `core/src/orchestration/mod.rs:2452-2459` | `begin_orchestration()`（2433–2461）；调用点：`dispatch_team_sized` 2374、`spawn_subagent` 2475；同时把 runId 记入 `last_run_id`（2449–2451） |
| `member_started` | `core/src/agent/subagent.rs:452-458` | `spawn_spec_with_timeout` 内 `tokio::spawn` 的成员任务，拿到并发许可后立即发 |
| `tool_call` | `core/src/agent/subagent.rs:944-951` | `execute_subagent_task_spec` 的工具循环，每轮把 `response.tool_calls` 全部播报 |
| `tool_result` | `core/src/agent/subagent.rs:966-975` | 工具批次整体执行异常分支（`ok:false`） |
| `tool_result` | `core/src/agent/subagent.rs:1004-1015` | 逐条回填工具结果（成功/错误/超时） |
| `member_completed` | `core/src/agent/subagent.rs:479-494` | 成员 `timeout(timeout, ...)`（460–477，默认 120s，见 34–42）结束后；`Err(_)` 分支也会发（`ok:false, timedOut:true`） |
| `lead_synthesizing` | `core/src/orchestration/mod.rs:2394-2396` | `dispatch_team_sized`，成员汇总后、`synthesize` 前 |
| `run_failed` | `core/src/orchestration/mod.rs:2400-2402` | `dispatch_team_sized` 里 **仅 `synthesize` 返回 Err** 时 |
| `run_completed` | `core/src/orchestration/mod.rs:2417-2426` | `dispatch_team_sized` 成功收尾（`finish_dispatch` 之后） |
| `run_failed`（兜底） | `core/src/gateway/team.rs:280-294` | `team_run_background_with` 的后台任务里，**仅** `!matches!(result, Ok(Ok(_)))`；runId 取 `orch.last_run_id()`（273），缺失时退回 taskId |
| （只读对账数据源） | `core/src/gateway/orchestrate.rs:165-203` | `orchestration.status`：遍历 `bus.history(since)`，**每个会话只保留最后一条**（176–200）；容量 2000（`core/src/events/bus.rs:18`），窗口默认 900s（167–174） |

补充事实：
- 注册点：`core/src/gateway/methods.rs:848-850`；协议白名单 `core/src/gateway/protocol.rs:449`。
- 分发在独立 runtime 且 `tokio::spawn` 脱离连接（`core/src/gateway/server.rs:688-717`），因此**前端断线/120s 超时不会取消后端编排**（这一点是好事）。

### 3.1 panic / 取消 / 超时时是否一定有 `run_failed`

| 场景 | 是否有终态 | 依据 |
|---|---|---|
| 后台蜂群超过 1h | 有（`run_failed`） | `core/src/gateway/team.rs:251-255` 超时后走 280–294 |
| 后台蜂群 `dispatch_team_sized` 返回 Err | 有 | 同上（且 `synthesize` 失败会在 2400 再发一次，重复但幂等） |
| **后台蜂群任务 panic** | **无** | `core/src/gateway/team.rs:242` 的 `tokio::spawn` 丢弃了 JoinHandle，无 `catch_unwind`，panic 后 259–310 的兜底帧/台账 fail 全部不执行；心跳循环（227–238）还会继续打点到超时 |
| **成员任务 panic** | **无（且会连带挂死整轮）** | `core/src/agent/subagent.rs:438-444`；panic 后既不写 `SubAgentStatus` 也不 `completion_tx.send`；`wait_all()`（547–572）以「所有 agent 是否终态」为唯一退出条件，`rx.recv()` 的错误被 `let _ =` 吞掉 → **无限循环** |
| **同步 team/expert 卡死** | **无** | `core/src/gateway/team.rs:125-156` 无任何超时；`Team::run_p2p` 428 行 `wait_all()` 无超时；`orchestrate.run` 在慢 runtime 上被 detach，客户端断开也不会取消 |
| 用户点「停止」 | **无** | `core/src/gateway/sessions.rs:484-496` 只发 `sessions.changed`，不取消编排，也不发 `run_failed` |
| 进程崩溃/被 kill | **无** | 无任何落库的终态帧，重启后 `bus.history` 为空，对账也查不到 |

### 3.2 早退分支（是否会「先发 run_started 再直接 return」）

| 分支 | 是否已发 `run_started` | 是否有终态帧 |
|---|---|---|
| `orchestration/mod.rs:2409-2416` `finish_dispatch(...)?` | 是 | 理论缺口（但 `finish_dispatch` 2538–2565 恒返回 `Ok`，当前不可达） |
| `orchestration/mod.rs:2469-2489` `spawn_subagent` | 是（2475） | **无论成功还是失败都没有任何终态帧**（成功也只在后台 spawn 成员，`map_err` 只回 RPC 错误） |
| `orchestration/mod.rs:2338-2341` 治理门 / `ensure_ready` | 否（在 2374 之前） | 不适用（不会出卡） |
| `gateway/orchestrate.rs:208-230` 参数校验、276 `gate_form` 拒绝 | 否 | 不适用 |
| `gateway/team.rs:189-192` goal 为空 | 否 | 不适用 |
| 并发上限（`max_concurrent=5`，subagent.rs:37）| 已在跑 | 只是排队，成员最终仍会 `member_completed`；但若把慢 runtime 的 2 个 worker 全占满，会连带阻塞对账请求 |
| 模型不可用 / 401 | 是 | 走 `synthesize` 失败 → 有 `run_failed`（覆盖）；成员级 401 走 `member_completed(ok:false)` → run 仍会 `run_completed`（语义上是「部分失败」，非卡住） |

---

## 四、汇总表

### 表 A：已被本次修复覆盖的路径

| # | 路径 | 关键位置 | 覆盖机制 |
|---|---|---|---|
| A1 | 终态帧被 WS 丢帧（seq 断档，`lib/rpc.ts:896-910` 会丢弃该帧并重连；网关不重放进度） | `ChatView.vue:4205-4224` + `gateway/orchestrate.rs:165-203` | 20s 对账 + 重连立即对账（4232） |
| A2 | 后台蜂群失败兜底用 taskId 当 runId，前端 `findRun` 认领不到 | `orchestration/mod.rs:2449-2451`、`gateway/team.rs:273` | `last_run_id` 复用 `orch-*` |
| A3 | 后台蜂群 1h 超时 / 返回 Err 无终态帧 | `gateway/team.rs:251-255`、`280-294` | 外层兜底 `run_failed` |
| A4 | `synthesize` 失败只有错误返回没有终态 | `orchestration/mod.rs:2397-2405` | 显式 `run_failed` |
| A5 | 重复 `run_started`（重连/重放）把已完成 run 改回 running 或清空起点 | `useOrchestrationRuns.ts:215-224` | 保留 `existing.status` / 不覆写 `startedAtMs` |
| A6 | 迟到的 `member_started` 复活已终态 run | `useOrchestrationRuns.ts:250-251` | 终态单向保护 |
| A7 | 刷新/重开后 running 卡永久转圈 | `useOrchestrationRuns.ts:88`、`149` | 只持久化终态；读取时二次校验 |
| A8 | 切会话把上一会话的卡片串过来 | `useOrchestrationRuns.ts:80-82`、`136-143`、`207-208` | 每会话独立桶 + 帧归属过滤 + 切会话重读 |
| A9 | 成员结束但工具行还残留 running | `useOrchestrationRuns.ts:294-297` | `member_completed` 时统一收口工具行 |
| A10 | 计时器/对账定时器泄漏 | `useOrchestrationRuns.ts:341`、`ChatView.vue:4225-4230`、`4355` | 卸载清理已到位 |

### 表 B：仍未覆盖的缺口

| # | 缺口 | 文件:行 | 触发条件 | 用户可见症状 | 对账能否收敛 |
|---|---|---|---|---|---|
| **G1** | **`subagent` 形态永远没有终态帧** | `core/src/orchestration/mod.rs:2469-2489`（先 2475 发 `run_started`，之后既不发 `run_completed` 也不发 `run_failed`；`gateway/orchestrate.rs:415-436` 只把错误转成 RPC Error） | 用户在编排面板选「子智能体」发送，**成功也一样** | 卡片从出现起永远「运行中 Ns」，成员行显示已完成/无成员，1 秒一跳永不结束；刷新前一直存在 | **不能**：该会话最后一条帧是 `member_completed`/`tool_result`，4214 行直接跳过 |
| **G2** | 同步 `team/expert` 无看门狗、无兜底 | `core/src/gateway/team.rs:125-156`（无 timeout）、`core/src/agent/team.rs:428` + `core/src/agent/subagent.rs:547-572` | 成员任务 panic（如 `subagent.rs:444` 的 `expect`）或某个工具同步阻塞占住 slow runtime 的 2 个 worker，导致 `wait_all` 永不返回 | 卡片停在「运行中」，成员行部分转圈；前端 120s 超时后还弹一次失败 toast（`ChatView.vue:3406-3423`、`3445-3457`），但卡片继续转 | **不能**：最后一条帧是非终态 |
| **G3** | 后台蜂群任务 panic 无兜底 | `core/src/gateway/team.rs:242`（JoinHandle 被丢弃）、`259-310`（兜底代码在 panic 后不会执行） | 后台任务内部 panic（如 `finish_dispatch`/SQLite/序列化的 unexpected panic） | 泳道永久运行中；long_running 台账也永远不 fail（心跳到超时才停） | **不能** |
| **G4** | 网关/侧车崩溃重启，页面不刷新 | 前端内存态 `useOrchestrationRuns.ts:130`；对账数据源 `gateway/orchestrate.rs:177` | 进程被 kill / 崩溃自动重启，浏览器页面保持连接并自动重连 | 卡片继续转，重连后仍转（新进程 bus 无该 run 的任何历史） | **不能**：返回空 `runs` |
| **G5** | 对账只认终态 + 只返回「每会话最后一条」 | `ChatView.vue:4214`；`gateway/orchestrate.rs:176-200`；窗口 900s（167–174） | (a) 卡在 `lead_synthesizing` 后再无帧；(b) 同会话先后两次编排，较早那次丢了终态（最后一条帧属于新 run）；(c) 终态帧早于 15 分钟窗口 | 旧卡片永久运行中，且越跑越多的新卡片也无法为它收口 | **不能** |
| **G6** | 事件环形缓冲 2000 条会挤掉终态帧 | `core/src/events/bus.rs:18`、`DEFAULT_HISTORY_CAPACITY` | 活跃会话工具帧密集（每次工具 2 帧），或 20s 间隔内事件风暴把该 run 的终态挤出缓冲 | 对账恒返回非终态/空 → 卡片永久转圈 | **不能** |
| **G7** | 前端无停滞超时兜底（无 reaper） | `useOrchestrationRuns.ts:154-160`（只有显示计时）、`308-330`（只认帧） | 任何「后端没写终态」的场景 | 卡片无限转圈，且 ticker 每秒唤醒一次（永不停止） | **不能**（前端自身无收敛手段） |
| **G8** | 对账失败全静默 + 断线时请求进 outbox 永久 pending | `ChatView.vue:4220-4222`；`webui/src/lib/rpc.ts:266-288`、`396-411` | 断线/网关旧版本不支持该方法/慢 runtime 阻塞 | 用户完全无感：既没有「正在核对」也没有「核对失败」，只有卡片一直转；断线期间每 20s 堆积一条请求 | **不能**，且无任何可观测性 |
| **G9** | 终态帧不统一收口成员/工具状态 | `useOrchestrationRuns.ts:316-319`（只补 `summary`，不改 `member.status`）、`324-330`（`run_failed` 什么都不收口） | 丢过 `member_completed`，或成员 panic，或因乱序终态先到 | 卡片头「已完成/失败」，展开后成员/工具仍显示「运行中」 | 属于「部分卡住」，对账也修不了成员行 |
| **G10** | 乱序时 `member_started`/`tool_call` 在终态后仍新增 running 行 | `useOrchestrationRuns.ts:234-249`、`260-274` | 终态先到、成员帧后到（seq 重排/重连重放） | 已完成卡片里冒出「运行中」的新成员/新工具行 | 不能 |
| **G11** | 用户「停止」不产生终态 | `core/src/gateway/sessions.rs:484-496` | 用户点停止/中止 | 后台实际仍在跑，卡片继续「运行中」，用户以为没停下 | 不能（后端没有该语义） |
| **G12** | 6 条上限会把正在跑的卡片挤掉 | `useOrchestrationRuns.ts:68`、`195` | 同会话短时间内连发 ≥7 次编排 | 正在跑的那张卡直接消失（比「永久转圈」更困惑）；其终态帧随后因 `findRun` 失败被丢弃（256–257） | 不能 |
| **G13** | 会话切走再切回，丢失进行中的卡片 | `useOrchestrationRuns.ts:136-143`、`149` | 蜂群运行中切到别的会话再切回 | 卡片消失；该 run 完成后的结果卡也不会出现（终态帧被 207–208 过滤，从未落盘） | 不适用（无卡片可收敛） |

---

## 五、关键代码事实（供修复时定位，本次未改动）

- 前端唯一的终态入口只有 `run_completed` / `run_failed` 两帧：`useOrchestrationRuns.ts:308`、`324`；前端**没有任何**基于时间/心跳的降级。
- 对账的硬约束：`ChatView.vue:4214`（只接受终态）与 `gateway/orchestrate.rs:190-199`（每会话只覆盖最后一条）叠加，决定了对账本质上只能修复「最新一次编排 + 后端确实写过终态」这一种情形。
- `subagent` 形态是最确定、最易复现的未覆盖缺口：`begin_orchestration` 只出现在两处（`orchestration/mod.rs:2374`、`2475`），而 `emit("run_completed")` 只出现在 2418（`dispatch_team_sized` 内）。因此 `form: 'subagent'` 的卡片在**任何**情况下都不会收到终态帧。
- 同步 team/expert 与后台蜂群的保护是不对称的：后台有 3600s 超时 + 兜底帧（`gateway/team.rs:251-295`），同步路径（`gateway/team.rs:146`）两者都没有。

核查结果：代码路径能通，但存在多处**必然卡死**的缺口，其中「子智能体形态完全没有终态帧」是 100% 必现。先读代码定位，再统一补。

Typecheck 暴露了一个**同类缺陷**：Harness 台账页的 4 个 RPC（`harness.ledger.status/query/replay`、`skills.coverage`）在 `SUPPORTED_METHODS` 里声明了，但全仓无实现——UI 入口可见、调用必失败。我并行派一个工程代理补齐，自己同时修编排终态。

我先查看仓库结构和相关文件，以了解现有实现模式。

现在我开始实现新模块。

现在注册模块和 dispatch：

另一个并行任务刚修改了 `sidecar.rs`，导致编译一度报错；我重新运行检查：

我发现并行任务同时新增了 `gateway/harness_rpc.rs` 和 `harness/ledger.rs`，它们也在实现同样的 4 个方法；我先确认当前仓库状态，避免产生两套互相冲突的实现。

并行主线刚重写了 `gateway/methods.rs`、`mod.rs`，并删除了我新建的文件。我先确认当前结构，再重新落地。

我重新落地被并行重写删除的实现，先写回新模块：

已完成实现并通过全部验证。以下是交付说明与实测输出。

## 交付内容

**新增文件** `d:\Downloads\Marguerite\core\src\gateway\harness_ledger.rs`
- `harness.ledger.status`：从 `ctx.bus.history(ctx.started_at)` 筛出 `type=progress && payload.kind=orchestration` 的帧，按 `(session, runId)` 聚合出 run；返回 `ok/enabled/path="memory://eventbus"/schemaVersion/runs/items/bytes/oldestTsMs/newestTsMs/successRate/avgElapsedMs/p95ElapsedMs/tokensIn/tokensOut/lastError`。空总线返回 0 计数、`lastError:null`，不 panic。
- `harness.ledger.query`：run 按 `startedAtMs` 倒序，`limit` 默认 25、clamp 1..=200，返回 `{ok,runs,truncated}`；每个 run 的 `items` 为成员/工具帧（`member_started`→type `member`，`tool_call`/`tool_result`→type `tool`），`seq` 从 1 递增；`elapsedMs` 用首帧与终态帧 `env.ts` 差值，缺失为 0；token 事件里没有就返回 0。
- `harness.ledger.replay`：SHA-256 摘要（run 头 + items），同一段帧两次回放 digest 相同；不存在 runId 返回 `ok:false` + `code:"NOT_FOUND"`；空 runId 返回 `INVALID_REQUEST`。
- `skills.coverage`：复用 `crate::tools::skill_tools::resolve_skills_dir`（与 `skills.list` 同源），递归扫描 `.yaml/.yml` 与目录型 `SKILL.md`（frontmatter 解析），返回 `root/directories/filesScanned/loaded/yaml/skillMd/skipped[]/skippedTotal`；根目录不存在返回 `ok:false + error + code:"SKILLS_DIR_NOT_FOUND"` 且计数全 0。磁盘遍历走 `spawn_blocking`，IO 失败只 `tracing::warn!` 并记入 skipped。
- 7 个单测覆盖：空总线、真实 `EventBus::publish` 构造两段 run（分组/items 数/elapsed/successRate/p95/lastError）、replay 确定性与不存在 runId、coverage 缺失根目录、YAML+SKILL.md 扫描、frontmatter 解析、终态早于开始的 elapsed 守卫。

**修改**
- `core/src/gateway/mod.rs`：注册 `pub mod harness_ledger;`
- `core/src/gateway/methods.rs`：async 分派新增 4 个臂（866–878 行）；`ASYNC_ONLY_METHODS` 增加 4 个名字。
- 未触碰 `orchestrate.rs` / `orchestration/mod.rs` / `team.rs` / 任何 `webui/src/**`。

## 验证输出（真实执行）

```
cargo check -p marguerite-core --all-targets
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1m 55s   (EXIT 0)

cargo test -p marguerite-core --lib -- gateway::harness_ledger
running 7 tests
... 7 passed; 0 failed; 3654 filtered out

cargo clippy -p marguerite-core --all-targets
    Finished `dev` profile ... in 35.23s   (EXIT 0)
warning: `marguerite-core` (lib test) generated 41 warnings (34 duplicates)
# 逐条检索 clippy 输出，harness_ledger 命中 0 条（无新增告警；既有 34 条均在其它文件）

cd webui && node scripts/check-rpc-contract.mjs
[check-rpc-contract] OK — 30 个 supportsMethod 门控方法全部已在 SUPPORTED_METHODS 声明
[check-rpc-contract] OK — SUPPORTED_METHODS 400 条声明全部有实现（幽灵声明 0 条）
[check-rpc-contract] OK — 双实现守卫：47 个在册（基线 48），其中 1 个已消除：artifacts.list
```

额外跑了并行工作流新增的守卫：`gateway::methods::r5_ledger_guard_tests` 2 passed。

## 必须报告的关键冲突（非我引入，但影响最终行为）

工作期间有并行任务同时实现了同一批 RPC：新增 `core/src/gateway/harness_rpc.rs` + `core/src/harness/ledger.rs`（SQLite），并把 4 个方法写进 `RUST_FIRST_METHODS` 与 `dispatch_rust`。该任务在 06:23:46 重写了 `gateway/methods.rs`、`mod.rs` 并删除了我刚建的 `harness_ledger.rs`；我随后重新落地了本实现，目前两套代码共存且可编译。

由此产生的运行时事实（需要主线二选一）：
- **异步 WS 路径**（HarnessView 实际使用）先命中 `methods.rs` 的 async match → 走我这套 **事件总线** 实现。
- **同步 `dispatch_sync` 路径**先命中 `RUST_FIRST_METHODS` → 走另一套 **SQLite** 实现；因此同一 RPC 在两条路径上数据源不同。
- 若主线决定保留 SQLite 版本：请删除我新增的 4 个 async 臂与 `ASYNC_ONLY_METHODS` 的 4 个条目（`harness_ledger.rs` 可一并删除）；若保留本实现：请移除 `RUST_FIRST_METHODS` 中这 4 个名字及 `dispatch_rust` 的对应臂，否则同步/异步会继续分叉。
- 另：`protocol.rs` 第 148 行注释写的是「SQLite 台账」，与本任务要求的「事件总线内存态」不一致，最终以主线决策为准。

两套实现并存必须收敛：SQLite 那套有真实写入方（`harness/mod.rs` 记录 run、`dsh_bridge` 记录 item），保留它，删掉我这次派生的总线版重复实现。

验证发现关键问题：`spawn_with_spec` 是**异步返回 agentId**，我先前加的终态帧会在子代理刚启动时就发出——必须改成等它真正结束。先补一个按 id 等待的能力。

找到真因了：Windows 上 `Instant` 的锚点是开机计时，`now - 24h` 在开机不足 24h 时会返回 `None`，我回退成 `now` → 历史被过滤成空。改为按墙钟时间过滤。

真机网关验证通过：`orchestration.status` 返回了 `run_completed`，`payload.reply = "收到"`，且 `coveredSince`/`historyOldest` 齐备。现在跑最终全量门禁。

本轮闭环完成，全部门禁与真机验证均通过。

## 修了什么（同一类「卡片永远运行中」的全部根因）

**后端**
- [orchestration/mod.rs](file:///d:/Downloads/Marguerite/core/src/orchestration/mod.rs#L2475-L2529)：`subagent` 形态此前**只发 run_started、从不发终态**——任何子智能体编排都 100% 永久转圈。现在等成员真正进入终态后补 `run_completed`/`run_failed`（`spawn_with_spec` 是异步返回 agentId 的，先前的写法会把 UUID 当答复）。
- [subagent.rs](file:///d:/Downloads/Marguerite/core/src/agent/subagent.rs#L574-L600)：新增 `wait_for(agent_id)`，只等自己 spawn 的那个 agent，不被同 manager 里其它任务拖住。
- [orchestrate.rs](file:///d:/Downloads/Marguerite/core/src/gateway/orchestrate.rs#L156-L230)：对账改为**按 runId** 各回最后一条（原先按会话只回一条，旧卡永远补不上），并返回 `coveredSince`/`historyOldest` 供前端判定「记录真的不存在」。
- [bus.rs](file:///d:/Downloads/Marguerite/core/src/events/bus.rs#L138-L148)：新增 `history_all()`。**真机抓到的硬伤**：Windows 上 `Instant` 锚点是开机计时，`now - 24h` 在开机不足 24h 时下溢 → 我原来回退成 `now`，对账恒返回空集。改为墙钟过滤。
- [team.rs](file:///d:/Downloads/Marguerite/core/src/gateway/team.rs#L312-L373)：后台蜂群任务 panic/被 abort 时，闭包里的兜底终态与台账 fail 都不会执行；新增监工盯 JoinHandle，补 `run_failed` 并从总线历史找回真实 runId。

**前端**
- [useOrchestrationRuns.ts](file:///d:/Downloads/Marguerite/webui/src/composables/chat/useOrchestrationRuns.ts#L312-L374)：终态帧收口仍在转圈的成员/工具行；终态后不再造假的 running 行；新增 `markRunLost`。
- [ChatView.vue](file:///d:/Downloads/Marguerite/webui/src/views/ChatView.vue#L4205-L4250)：对账加 `timeoutMs/queue:false`（断线时不再每 20s 堆一条永不结束的请求），并用 `coveredSince`+`historyOldest` 判定孤儿 run。
- 6 语言补 `runStateLost` 文案。

顺带清掉一处双实现：`harness.ledger.*` / `skills.coverage` 之前是「协议声明了、全仓零实现」（UI 入口可见、调用必失败），保留带真实写入方的 SQLite 版，删除重复的内存版。

## 验证证据

| 门禁 | 结果 |
|---|---|
| `cargo test -p marguerite-core --lib` | **3675 passed / 0 failed**（20 ignored） |
| `cargo clippy -p marguerite-core --lib` | **EXIT 0**，我改的文件零告警（仓库既有 42 条历史告警） |
| `npm run typecheck`（14 项守卫） | **EXIT 0** |
| `npx vitest run` | **418 文件 / 0 失败** |
| 真实网关 18899（隔离 config） | `orchestration.status` 返回 `run_completed`，`payload.reply="收到"`，`coveredSince`/`historyOldest` 齐备；`harness.ledger.*`、`skills.coverage` 返回真实数据 |

新增回归测试：`status_returns_latest_frame_per_run_with_covered_bounds`（含 Windows `Instant` 下溢回归）、前端 3 项（终态收口 / 失败收口 / markRunLost 幂等）。

## 仍未修（如实留档）

- 同步 `team/expert` 无看门狗：成员任务 panic 会让 `wait_all()` 永久挂住；只有后台蜂群有保护。
- 用户点「停止」不取消编排、也不发终态帧。
- 前端最多留 6 条编排；运行中切走会话，该卡片会消失（running 不落盘）。

---

**User**

解决运行中切换会话导致卡片消失的问题，修复同步 expert 无看门狗的问题，实现用户停止按钮的编排取消逻辑

**Assistant**

三项全部落地，并在真实网关上验证。

## 1. 运行中切换会话，卡片不再消失
[useOrchestrationRuns.ts](file:///d:/Downloads/Marguerite/webui/src/composables/chat/useOrchestrationRuns.ts#L129-L372)
- 新增**进程内按会话缓存**（含 `running`）：切会话只换视图，卡片留在缓存里；组件重挂载也能取回。
- 非当前会话的进度帧不再丢弃 —— 归约进该会话的缓存并落终态快照，切回去看到的是已收敛的完整卡片。
- 会话切换改 `flush: 'sync'`：切换后立刻到达的帧按新会话归约，不会串桶。
- 新增 2 项回归测试（共 14 项）：切走期间的 `member_completed`/`run_completed` 不丢；无新帧时卡片仍是运行中。

## 2. 同步 expert/team 有看门狗
[team.rs](file:///d:/Downloads/Marguerite/core/src/gateway/team.rs#L147-L179)
- 成员任务 panic 时 `Team::run_p2p → wait_all` 会永久等下去（完成信号发不出来），同步路径此前**没有任何超时**。
- 现在 `dispatch_team_sized` 包 1h 超时，超时补发 `run_failed`（复用 `last_run_id()`），卡片与 RPC 都不会挂死。
- 用户取消时不重复发「蜂群执行失败」，保留更准确的「已取消」。

## 3. 停止按钮真取消编排
新增 [cancel.rs](file:///d:/Downloads/Marguerite/core/src/orchestration/cancel.rs)：按会话登记 run，`AtomicBool + Notify` 协作式取消，`CancelGuard` drop 自动注销。
- [subagent.rs](file:///d:/Downloads/Marguerite/core/src/agent/subagent.rs#L478-L563)：成员执行与取消信号 `select!`，命中即丢弃模型/工具 future，标记 `[子专家已取消]` 并上报 `member_completed(ok:false)`。
- [orchestration/mod.rs](file:///d:/Downloads/Marguerite/core/src/orchestration/mod.rs#L2398-L2408)：`begin_orchestration` 登记信号；成员退出后短路，不再花一次模型调用做综合。
- [chat.rs](file:///d:/Downloads/Marguerite/core/src/gateway/chat.rs#L856-L877) / [sessions.rs](file:///d:/Downloads/Marguerite/core/src/gateway/sessions.rs#L494-L503)：`chat.abort`、`sessions.abort` 都按会话取消并返回 `orchestrationCancelled` 计数。
- [ChatView.vue](file:///d:/Downloads/Marguerite/webui/src/views/ChatView.vue#L2214-L2228)：编排在跑时也算「有活跃工作」，停止按钮此前在蜂群期间是**隐藏的**，现在可用。

## 验证证据

| 项 | 结果 |
|---|---|
| 真实网关 18899：编排中调 `chat.abort` | `orchestrationCancelled: 1`；`orchestrate.run` 停止后 **16ms** 返回「编排已被用户取消」；`orchestration.status` → `run_failed` / `error:"已取消"` ✅ |
| `cargo test -p marguerite-core --lib -- --test-threads=1` | **3678 passed / 0 failed**（22 ignored） |
| 针对性测试（cancel/orchestrate/team/subagent） | **33 passed** |
| `cargo clippy --all-targets` | 我改的文件**零告警** |
| `npx vitest run` | **418 文件全绿**（useOrchestrationRuns 14 项） |
| `npx vue-tsc --noEmit` | **EXIT 0** |

## 需要如实说明

- `npm run typecheck` 现在红，但**不是这三项改动**：`check-i18n` 报 `LocalModelsView.vue` 引用了 8 个未定义 key（`localModels.ollamaInstallHint` 等），是并行会话正在写的新功能，我没有去猜文案。
- 全套测试并行跑时有 9 项文件系统/全局状态相关的偶发失败（`intent::router`、`model::registry`、`usage::tests::*`）；同一批用例单线程与单独跑都是全绿，属既有的临时目录竞争，不是本轮引入。
- 取消是协作式的：正在飞的一次模型 HTTP 请求会被直接丢弃，但**不支持取消的阻塞型工具**（如长 shell 命令）会跑完当前这一步才退出。

---

**User**

请修复 LocalModelsView.vue 的 i18n 报错及其他问题

**Assistant**

修复完成，全量门禁已绿。

## 根因与修复

**1. i18n 报错（8 个 key 缺失）**
`LocalModelsView.vue` 引用了 `localModels.ollamaInstallHint`、`ollamaInstalledRunning`、`ollamaInstalledStopped`、`ollamaNotInstalled`、`ollamaRunningNoCli`、`ollamaStartHint`、`sysGpuNotFoundHint`、`tierUnknown`，但 6 个词典里都没有 → 现已在全部语言补齐，`check-i18n` 从「8 undefined」变为 **0 undefined**。

**2. 同一页面的 i18n 缺口：[GateReport.vue](file:///d:/Downloads/Marguerite/webui/src/components/model/GateReport.vue#L1-L33)**
它被 LocalModelsView 和 EngineHealthView 共用，但「✅ 通过 shipped gate / 阻断项 / 通过·提示·阻断 / 冒号」全是硬编码中文 —— 英文界面下必然中英混排。
- 新增 `gateReport.*` 8 个 key × 6 语言，改用 `useI18n`；列表分隔符与冒号也按语言取值。
- 新增回归测试：中文界面下点「校验 shipped gate」，断言报告出现「未通过 shipped gate」「阻断项：weights」「阻断」。

**3. 其他实际缺陷**
- [LocalModelsView.vue:187](file:///d:/Downloads/Marguerite/webui/src/views/LocalModelsView.vue#L185-L187)：`<GateReport :report="gateReports[e.id]">` 在未校验时传 `undefined`，而 prop 类型是 `GateReport | null` → 每次渲染都刷 Vue 告警。改为 `?? null`，测试输出里该告警已消失。
- [LocalModelsView.vue:396-400](file:///d:/Downloads/Marguerite/webui/src/views/LocalModelsView.vue#L396-L400)：`formatGb` 对缺失体积输出「0.00 GB」（误导），改为与内存同口径显示 `—`。
- [LocalModelsView.vue:624-632](file:///d:/Downloads/Marguerite/webui/src/views/LocalModelsView.vue#L624-L632)：切回前台时无条件探测 Ollama，断线时会把「在线」误刷成离线；补上与轮询一致的就绪判断。

## 验证

| 项 | 结果 |
|---|---|
| `npm run typecheck`（14 项守卫） | **EXIT 0**；`check-i18n` 0 undefined、6 语言全覆盖 |
| `npx vitest run` | **421 文件全绿** |
| `LocalModelsView.test.ts` | **16 passed**（含新增中文 gate 报告断言） |

说明：中途有一次 typecheck 变红是并行会话正在改 `App.vue` / `RightSidebar.test.ts`（mtime 相差数秒），等其落盘后复跑通过，与本轮改动无关。

---

**User**

继续优化蜂群卡片和专家团的排版设计

**Assistant**

**验收结论**
三张截图已生成，但本次不建议直接通过。页面视觉结构基本可用，阻断问题主要有两个：第一张卡的数据不符合验收描述；中文本地化大量缺失，关键按钮实际显示为英文。

**截图**
- [orch-card-1.png](file:///D:/Downloads/Marguerite/.tmp/orch-card-1.png)：1280×705，三张卡完整可见，骨架态未被截断。
- [orch-card-2.png](file:///D:/Downloads/Marguerite/.tmp/orch-card-2.png)：1280×990，点击「检索专家」进入代理详情。
- [orch-card-3.png](file:///D:/Downloads/Marguerite/.tmp/orch-card-3.png)：1280×812，返回分工后展开第二张卡。
- 全程只访问 `http://localhost:5199/orch-preview.html`，未改代码，截图无自动化操作浮层。

**阻断问题**
- 第一张卡实际是 `1/3`，不是验收描述的 `2/3`：检索专家 Done，前端工程师 Running，代码审查 Running。进度条填充 33%，与 `1/3` 一致，因此更像预览数据给错，而不是进度计算错误。
- 中文本地化缺失：实际显示 `Back to roster`、`Completed with 1 failed member(s)`、`TEAM ROSTER`、`Show final reply`、`Preparing members…`、`TASK / ACTIONS / OUTCOME`。要求中的「返回分工」和「已完成，但 1 名成员失败」均未出现。
- 第三张卡头部写 `3 members`、`0/3`，但骨架只有 2 个占位块，数量不一致。
- 深色主题次要文字对比度不足，axe 判定为 serious：前景 `#87878E`，背景 `#23252B` 至 `#26272B`，实测对比度约 `4.18–4.33:1`，低于小字号要求的 `4.5:1`。

**视觉检查**
- 卡头层级清楚：形态徽标、状态胶囊、加粗目标、4px 进度条、计数依次展开；三张卡之间间距 10px，无重叠。
- 第一张卡在 1280 宽下目标为单行，没有截断；代理任务使用 2 行 clamp，信息能读。轻微问题是「移动端降级」被拆成「移动 / 端降级」，属于断词不够理想。
- 进度条与比例文字对齐良好：轨道中心 `y=102`，`1/3` 中心也是 `y=102`；轨道右边缘 `1035`，比例文字右边缘也是 `1035`。`2/2`、`0/3` 同样对齐。
- `1/3` 同时出现在进度条右侧和 `TEAM ROSTER` 行右侧，信息略重复，但不会误读。
- 代理卡 258×93，角色、任务、调用数、状态齐全，不算拥挤；左侧 2px 状态条可见，Done 为绿色、Running 为半透明蓝色、Failed 为红色。
- 第二张卡展开后只有 2 人，网格仍按 3 列布局，右侧空出一整列，留白略显不平衡。
- 代理详情三段结构清楚：任务块、动作块、结论块之间固定 10px 间距，标签为独立小标题，层级明确。
- Markdown 渲染正常：`结论` 标题、两个列表项、三列表格都正确渲染；结论区域内容高度 155px，未触发内部滚动或裁切。
- 骨架态不会像报错：有蓝色脉冲点和虚线占位块，没有红色错误信息。但文案是英文，且占位块数量与 3 名成员不一致。
- 状态色本身对比度足够：绿色 Done、黄色 warn、红色 Failed、蓝色 Running 都清晰；问题集中在 10–11px 的次要信息。

**控制台**
- 应用 JS 运行时异常：0 条。
- 资源错误 1 条，原文：`Failed to load resource: the server responded with a status of 404 (Not Found)`，来源 `http://localhost:5199/favicon.ico`。
- i18n 警告 140 条，主要是缺 key 后回退英文，例如：
  - `[intlify] Not found 'chat.orchestration.runBackToRoster' key in 'zh' locale messages.`
  - `[intlify] Fall back to translate 'chat.orchestration.runCompletedPartial' key with 'en' locale.`
  - `[intlify] Not found 'chat.orchestration.runMemberTask' key in 'zh' locale messages.`
  - `[intlify] Not found 'chat.tool.running' key in 'zh' locale messages.`

我会依次进行浏览器操作和截图。先加载浏览器使用技能。

内置截图工具输出的只是视口裁切图：图片高度为 632，并不包含整页。为满足「整页」要求，我改用同一浏览器引擎以真实视口尺寸重拍整页。

**验收结论：上一轮提出的问题全部已修正，只剩 1 处小字对比度略低于 AA 标准，另有 1 处骨架数量缺少上限约束的健壮性风险**

四张整页图都已保存到 `d:\Downloads\Marguerite\.tmp\`：orch-card-4（1024×707）、orch-card-5（1024×995）、orch-card-6（1024×816）、orch-card-7（480×1214）。说明：内置截图工具在本机 WebView2 上忽略 fullPage，只输出视口裁切图（实际为 1280×632 的设备像素），所以我除了用内置工具完成点击操作，还在同一浏览器引擎上按 1024×680 和 480×900 两种视口重新截取了真正的整页图；布局结果在 WebView2 与截图环境中完全一致。

**逐条回答**
- 中文文案：全部中文化。卡片头部显示「蜂群」「专家团队」「智能体团队」，状态显示「运行中 / 已完成，但 1 名成员失败」，分工区显示「团队分工」，详情页显示「返回分工」「任务」「动作」「结果」「结论」，表格表头显示「方案/面数/备注」，状态词显示「完成 / 失败 / 运行中」。全页文本检索 `Team roster`、`Back to roster`、`Completed with` 均返回 -1（未命中）；仅保留 `three.js`、`web_search`、`read_file` 等工具名与专有名词。
- 第二张卡（2 名成员）：两张代理卡撑满整行，右侧没有空白列。网格宽度为 789px，两张卡各宽 391px，右边缘为 507/907，与卡片内容右边界对齐；网格使用 `repeat(auto-fit, minmax(220px,1fr))`，自动把空的第三道轨道收缩为 0px，因此计算值显示为 `390.5px 390.5px 0px`，属于正常表现，不是布局缺陷。
- 第三张卡骨架：DOM 中骨架元素有 3 个，头部显示「3 名成员」和「0/3」，两者数量一致，视觉上也是 3 个虚线占位符铺满一行。
- 比例重复：已消除。`1/3` 在第一张卡整卡文本中只出现 1 次，`0/3` 在第三张卡中只出现 1 次，只出现在进度条右侧；「团队分工」标题行只有标题，不再带比例。
- 小字对比度（按 WCAG 相对亮度实算，卡片底色 #23252B，代理卡合成底色 #26272B）：成员计数与耗时 `#B0B0B6` 为 7.09:1；代理卡内耗时为 6.94:1；「团队分工」为 7.09:1；`1/3` 与 `120s` 为 7.09:1；「完成」绿色 `#39D7A2` 为 8.14:1；目标正文 `#F5F5F7` 为 14.05:1。全部通过 AA（≥4.5），主标签达到 AAA（≥7）。唯一偏弱的两处：蓝色「运行中」徽标为 4.91:1（通过 AA，但已接近下限）；详情页工具耗时 `693ms`（`#87878E`、10.5px、工具行底色）为 4.20:1，低于 AA 的 4.5，这与组件里注释所说「dim 约 4.2:1 不达标」是同一个变量。
- 480px 窄屏：无横向溢出（`scrollWidth = innerWidth = 480`），越界元素为 0，文字裁切检测为 0；代理卡自动降为单列堆叠，标题自然换行，「查看最终答复」等按钮独占一行，不拥挤、不重叠。
- i18n 警告：刷新后为 0 条（连续 3 次带参强制刷新均为 0，控制台无任何消息）。但本轮首次读取该标签页的控制台时，缓冲区里仍有 34 条旧 intlify 警告（17 个 key × 2 行），刷新即消失，判断为修复前旧会话/HMR 残留，前 3 条原文如下：
```
[warn] [intlify] Not found 'chat.orchestration.runTitle' key in 'zh' locale messages.
[warn] [intlify] Fall back to translate 'chat.orchestration.runTitle' key with 'en' locale.
[warn] [intlify] Not found 'chat.orchestration.formSwarm' key in 'zh' locale messages.
```
其余 key：runRunning、runCollapse、runProgressLabel、runMemberCount、runToolCount、runRoster、chat.tool.done、chat.tool.running、formExpert、runCompletedPartial、runExpand、runFailedCount、runReply、formTeam、runNoMembers。

**两个可选关注点**
- 骨架数量来自 [OrchestrationRunCard.vue:L111-L113](file:///d:/Downloads/Marguerite/webui/src/components/chat/OrchestrationRunCard.vue#L111-L113) 的 `Math.min(3, Math.max(2, memberEstimate || members.length || 2))`，当前 3=3 一致；但成员数超过 3 时会被钳到 3，届时又会与头部计数不一致。
- 这些 key 仅存在于 `zh-Hans.json`，运行期若 locale 真是 `zh`（而非 `zh-Hans`）会再次回退到 en 并输出英文；当前 0 警告说明已正确映射，属于需要留意的回归点。

未修改任何代码；临时脚本已清理。

蜂群 / 专家团卡片的排版重构完成，并按两轮真机截图验收做了修正。

## 版式改动（[OrchestrationRunCard.vue](file:///d:/Downloads/Marguerite/webui/src/components/chat/OrchestrationRunCard.vue)）
- **卡头改成三行**：形态徽标 + 状态胶囊 → 目标（14px、最多两行，不再被状态挤成省略号）→ 进度条 + 比例 + 计数。终态额外显示总耗时。
- **新增成员进度条**（`role="progressbar"`，带 `aria-label`）：运行中一眼看出「3 个成员跑完几个」，不再只能盯着「运行中 42s」猜。
- **分工网格**：`auto-fit` 取代 `auto-fill`（2 名成员时卡片撑满整行，右侧不再空一整列）；每张代理卡加左侧 2px 状态条 + 状态圆点，角色 12.5px / 任务 11.5px，hover 有 1px 上浮与描边。
- **代理详情**：返回按钮做成胶囊，头部分隔线；任务块改成内嵌卡片、动作区加边框容器、结论块加左侧强调条；三段统一 10px 间距与独立小标题。
- **启动态**：成员未上报时不再是一句像报错的空文案，而是「正在组建」脉冲点 + 与预估人数一致的骨架卡（2–6 个）。
- **最终答复**：从裸链接改成胶囊按钮 + 独立内容块。
- **窄屏**：≤560px 自动单列，卡片内边距收窄；`prefers-reduced-motion` 下关闭所有脉冲/过渡/上浮。

## 截图验收暴露并修掉的问题
| 问题 | 处理 |
|---|---|
| 小字（成员计数、耗时、分工标题）深色下仅 **4.18–4.33:1**，低于 AA | 统一改用 `--text-muted`，实测 **7.09:1** |
| 详情里工具耗时 `693ms` 只有 **4.20:1** | [ToolInvocationCard.vue](file:///d:/Downloads/Marguerite/webui/src/components/chat/ToolInvocationCard.vue#L177-L196) 的参数/状态/耗时/区块标题/备注一并提亮 |
| 头部与分工标题重复显示 `1/3` | 删掉分工行重复比例，只保留进度条右侧 |
| 写着 `3 members` 却只画 2 个骨架 | 骨架数量跟随预估成员数（上限 6） |
| 2 名成员时右侧空一列 | 网格改 `auto-fit`，实测两张卡各 391px 撑满 |
| 480px 窄屏 | 无横向溢出（scrollWidth = innerWidth = 480）、无文字裁切，自动单列 |

第二轮验收：中文文案全部命中（`Team roster / Back to roster` 等英文 0 命中）、i18n 缺 key 警告 **0 条**、JS 异常 0 条。

## 门禁
- `OrchestrationRunCard.test.ts`：**10 passed**（新增进度条无障碍断言、骨架态断言）
- `npx vitest run`：**426 文件全绿**
- `npm run typecheck`（14 项守卫）：**EXIT 0**

另外为了让 typecheck 能收口，修了并行会话留下的 `sessionUsage.test.ts` 里 2 行过期的类型夹具（`content` → `text`/`ts`，无行为改动），其余未触碰他人文件。

截图证据：`.tmp/orch-card-4.png`（总览）、`orch-card-5.png`（代理详情）、`orch-card-6.png`（partial 展开）、`orch-card-7.png`（480px）。

---

