import type { RouteRecordRaw } from 'vue-router'
import { detectPlatformId } from '@/platform/capabilities'
import { resolveBootGate } from '@/components/boot/bootSequence'
import { readLastRoute } from './lastRoute'

const ChatView = () => import('@/views/ChatView.vue')
const SplashView = () => import('@/views/SplashView.vue')
const TaskWorkspaceView = () => import('@/views/TaskWorkspaceView.vue')
const CronView = () => import('@/views/CronView.vue')
const AgentsView = () => import('@/views/AgentsView.vue')
const SessionsView = () => import('@/views/SessionsView.vue')
const ChangelogView = () => import('@/views/ChangelogView.vue')
const OverviewHubView = () => import('@/views/OverviewHubView.vue')
const LogsView = () => import('@/views/LogsView.vue')
const SkillsChannelsHubView = () => import('@/views/SkillsChannelsHubView.vue')
const ComputerUseView = () => import('@/views/ComputerUseView.vue')
const VmConsoleView = () => import('@/views/VmConsoleView.vue')
const FleetView = () => import('@/views/FleetView.vue')
const EvolveView = () => import('@/views/EvolveView.vue')
const PluginsView = () => import('@/views/PluginsView.vue')
const MarketShell = () => import('@/views/market/MarketShell.vue')
const ToolsView = () => import('@/views/ToolsView.vue')
const GraphView = () => import('@/views/GraphView.vue')
const StudioView = () => import('@/views/StudioView.vue')
const DesignView = () => import('@/views/DesignView.vue')
const ModesView = () => import('@/components/marguerite/ModesView.vue')
const IslandView = () => import('@/views/IslandView.vue')
const IslandGameView = () => import('@/views/IslandGameView.vue')
const PokerView = () => import('@/views/PokerView.vue')
const GamesView = () => import('@/views/GamesView.vue')
const RiftStrikeView = () => import('@/views/RiftStrikeView.vue')
const EngineHealthView = () => import('@/views/EngineHealthView.vue')
const McpView = () => import('@/views/McpView.vue')
const BrainView = () => import('@/views/BrainView.vue')
const WorkspaceEditorView = () => import('@/views/WorkspaceEditorView.vue')
const BrowserCockpitView = () => import('@/views/BrowserCockpitView.vue')
const AppControlView = () => import('@/views/AppControlView.vue')
const SshCollabView = () => import('@/views/SshCollabView.vue')
const CapabilitiesHubView = () => import('@/views/CapabilitiesHubView.vue')
const ControlCenterView = () => import('@/views/ControlCenterView.vue')
const KnowledgePagesView = () => import('@/views/KnowledgePagesView.vue')
const TerminalView = () => import('@/views/TerminalView.vue')
const WallpaperView = () => import('@/views/WallpaperView.vue')
const ExpertCenterView = () => import('@/views/ExpertCenterView.vue')
const LocalModelsView = () => import('@/views/LocalModelsView.vue')
const OpsView = () => import('@/views/OpsView.vue')
const HarnessView = () => import('@/views/HarnessView.vue')
const TacticsView = () => import('@/views/TacticsView.vue')
const RulesView = () => import('@/views/RulesView.vue')
const MemoryView = () => import('@/views/MemoryView.vue')
const ArtifactsView = () => import('@/views/ArtifactsView.vue')
const ReviewReportView = () => import('@/views/ReviewReportView.vue')
const MiniappView = () => import('@/views/MiniappView.vue')
const TeamBoardView = () => import('@/views/TeamBoardView.vue')
const PetView = () => import('@/views/MallowPetView.vue')
const DeviceTwinStage = () => import('@/components/device-twin/DeviceTwinStage.vue')
const DeckView = () => import('@/views/DeckView.vue')

export function defaultRootRedirect(): string {
  if (detectPlatformId() === 'desktop') return '/chat'
  const saved = readLastRoute()
  if (saved) return saved
  // Chat on every form factor: Sessions is no longer a navigation destination,
  // so landing there would open on a page the sidebar cannot get back to.
  return '/chat'
}

export const sharedRoutes: RouteRecordRaw[] = [
  {
    path: '/splash',
    name: 'splash',
    component: SplashView,
    meta: { title: 'Splash', platforms: ['web', 'desktop'] },
  },
  {
    path: '/',
    redirect: () => {
      // 唯一首启门控（2026-11-02 收口）：`/splash` 与 BootOrchestra 合并成一条。
      //
      // 旧行为有两条互相独立的线：桌面端每次冷启动回 `/splash`（10s 自动进入），
      // web 端每会话一次；BootOrchestra 又按 profile 播一次。首启会先播 10s
      // splash 再播 2.5s orchestra，总时长远超 3s，老用户升级后还会被再拦一次。
      //
      // 现在只有 `resolveBootGate` 一个判据：
      //   · 首启一次（localStorage 持久标记，web/桌面同一条线）；
      //   · 已有 last-route 的老用户直接进入（不额外播放）；
      //   · 同一 boot 内 splash 已播则 BootOrchestra 不再叠加（见 SplashView /
      //     BootOrchestra 各自调用 bootSequence 的 per-boot 标记）。
      if (resolveBootGate(!!readLastRoute()) === 'splash') return '/splash'
      return defaultRootRedirect()
    },
  },
  { path: '/chat',      name: 'chat',      component: ChatView,      meta: { title: 'Chat', group: 'Work', icon: 'chat', nav: 'primary', navOrder: 10, platforms: ['web', 'desktop'], keepAlive: true, viewKey: 'chat' } },
  // Draft state: a clean composer with no session key until the first send.
  // 不声明 `meta.group`：草稿路由不是一个「目的地」。此前它带着 group:'Work'
  // 却没有 nav:'primary'，于是被折叠分组渲染成第二行「新建任务」，与侧栏顶部
  // 同名同位的 CTA 重复（2026-11-02 A6 信息架构收口）。
  { path: '/chat/new',  name: 'chat-new',  component: ChatView,      meta: { title: 'Chat', icon: 'chat', platforms: ['web', 'desktop'], keepAlive: true, viewKey: 'chat' } },
  // Task workspace: the delivery-pipeline surface (steps + deliverables +
  // quality gate). It is a first-class Work destination (primary rail) so it is
  // discoverable exactly like /skills, /cron and /usage. It is reachable via
  // mode switch: Work 模式的 defaultRoute 就是 '/task'（workspaceMode.ts），
  // WorkspaceModeSwitcher 会 router.push 到它。（2026-11-30 闭环审计 B-03：
  // 旧注释“a URL-only route was effectively unreachable (no rail row, no
  // push('/task') anywhere)”已过时。）It never becomes the landing page:
  // defaultRootRedirect() still returns /chat.
  // A-09（2026-11-30）：壳层皮肤。/task 挂 expressive skin 'task-ink'
  //（webui/src/themes/task-ink/）：路由一切换，App.vue 的 useSurfaceSkin
  // 就把 content 区换成纸面墨蓝壳（data-skin + 懒加载 skin.css）。
  { path: '/task',      name: 'task',      component: TaskWorkspaceView, meta: { title: 'Task', titleKey: 'task.title', group: 'Work', icon: 'listChecks', nav: 'primary', navOrder: 35, navLabelKey: 'task.title', platforms: ['web', 'desktop'], skin: 'task-ink' } },
  // Task ledger: 一等 Work 目的地（navOrder 12，紧跟在顶部「新建任务」之后）。
  // 2026-11-02 A6：此前它只挂在折叠「工作」组里且标签叫「会话」，页面 H1 却是
  // 「任务」，点进去像换了一个概念。现在它以「任务记录」进入主 rail —— 同一个
  // 名词贯穿入口、页面标题与空态；同时 Work 组不再产生第二个「新建任务」。
  { path: '/sessions',  name: 'sessions',  component: SessionsView,  meta: { title: 'Sessions', titleKey: 'sessions.title', group: 'Work', icon: 'sessions', nav: 'primary', navOrder: 12, navLabelKey: 'sessions.title', platforms: ['web', 'desktop'], keepAlive: true } },
  // Status and Usage share the Overview destination. Runtime logs remain a
  // kept-alive diagnostic deep link rather than a peer navigation tab.
  { path: '/overview',  name: 'overview',  component: OverviewHubView, meta: { title: 'Status', titleKey: 'nav.status', icon: 'home', platforms: ['web', 'desktop'], keepAlive: true, viewKey: 'overview-hub' } },
  { path: '/usage',     name: 'usage',     component: OverviewHubView, meta: { title: 'Usage', group: 'Work', icon: 'usage', nav: 'primary', navOrder: 60, navLabelKey: 'nav.viewUsage', platforms: ['web', 'desktop'], keepAlive: true, viewKey: 'overview-hub' } },
  { path: '/logs',      name: 'logs',      component: LogsView, meta: { title: 'Logs', group: 'Observe', icon: 'logs', platforms: ['web', 'desktop'], keepAlive: true } },
  // ── 指挥台（聚合读数面 + 窗口编排）──
  // 一屏回答「这套系统现在怎么样」：网关 / 事件总线 / 任务悬浮球 / 运行活性 /
  // harness / 用量 / 多屏窗口。数据源全是既有 RPC，本路由不新增契约。
  // 归 Observe 组但不占主 rail（primaryRail 守卫钉死 3 条）；入口在设置分区与
  // 折叠分组，并可经 window.open 单独开成一块屏。
  { path: '/deck',      name: 'deck',      component: DeckView, meta: { title: 'Deck', titleKey: 'deck.title', group: 'Observe', icon: 'window', navOrder: 81, navLabelKey: 'deck.navLabel', platforms: ['web', 'desktop'] } },
  // Approvals retired as a front-end destination: the pending queue resolves
  // inline in the chat transcript (ApprovalCard) and via the topbar interrupt
  // pill. The old deep link redirects to Sessions so bookmarks and the pill
  // degrade gracefully
  // (openBlockedApprovalSession() routes straight to the blocked chat first).
  { path: '/approvals', redirect: '/sessions' },
  // Agent administration remains available as an advanced deep link, but is
  // intentionally absent from primary navigation and cold-start restoration.
  // 设置 → 扩展 → Agent 预设 提供 CTA 直达本页，侧栏不再重复列出。
  { path: '/agents',    name: 'agents',    component: AgentsView,    meta: { title: 'Agents', icon: 'agents', platforms: ['web', 'desktop'], keepAlive: true } },
  // Skills and Channels form one primary destination. /skills remains the
  // rail target while both canonical routes share the same kept-alive hub.
  { path: '/skills',    name: 'skills',    component: SkillsChannelsHubView, meta: { title: 'Skills', group: 'Work', icon: 'skills', nav: 'primary', navOrder: 41, navLabelKey: 'nav.skillsChannels', platforms: ['web', 'desktop'], keepAlive: true, viewKey: 'skills-channels-hub' } },
  { path: '/channels',  name: 'channels',  component: SkillsChannelsHubView, meta: { title: 'Channels', icon: 'channels', platforms: ['web', 'desktop'], keepAlive: true, viewKey: 'skills-channels-hub' } },
  { path: '/cron',      name: 'cron',      component: CronView,      meta: { title: 'Cron', group: 'Work', icon: 'cron', nav: 'primary', navOrder: 50, platforms: ['web', 'desktop'], keepAlive: true } },
  // Editorial surface (read, not operated): the first route to opt into an
  // Axis-B expressive skin. Not in the primary nav — reached by URL / links.
  // 2026-11-02 A6：Extras 组改名为「实验」后只放娱乐/实验功能，更新日志是只读
  // 编辑面，移到「观测」（与日志/引擎健康同组）。
  { path: '/changelog', name: 'changelog', component: ChangelogView, meta: { title: 'Changelog', group: 'Observe', icon: 'logs', navOrder: 98, platforms: ['web', 'desktop'], skin: 'out-of-register' } },
  // Readiness/doctor moved inline into Overview; the old deep link stays valid.
  { path: '/health',    redirect: '/overview' },
  // ── 电脑操控（三层架构：屏幕感知/键鼠控制/GUI定位）──
  // 这是 agent 的能力与模式执行逻辑（computer_use 工具链），归入 Operate 执行工具分组。
  { path: '/computer-use', name: 'computer-use', component: ComputerUseView, meta: { title: 'Computer Use', group: 'Operate', icon: 'cursor', platforms: ['web', 'desktop'] } },
  // ── 本地虚拟机控制台（电脑操控的执行环境，与用户系统隔离）──
  // 2026-12-02 叙事收口：电脑操控从「7×24 云电脑」改为「桌面端自带本地 VM」。
  // 网关当前未提供 vm.* RPC，页面如实显示「等待网关」并禁用操作（见 stores/vm.ts
  // 与 src/types/rpc.ts 的 vm.* 契约草案）；同组落在 /computer-use 之后、
  // /browser-cockpit（88）之前。与 /computer-use 一样不占主 rail：它是执行工具
  // 深链，由「设置 → 工作区 → 执行工具」目的地卡承载入口（primaryRail 守卫）。
  { path: '/vm-console', name: 'vm-console', component: VmConsoleView, meta: { title: 'VM Console', titleKey: 'vm.view.title', group: 'Operate', icon: 'monitor', navOrder: 87.5, navLabelKey: 'vm.view.title', platforms: ['web', 'desktop'] } },
  // ── 模型舰队（多角色路由）──
  // 舰队是 agent 的编排/模型路由执行形态（multi_strategy），归入 Operate 执行工具分组。
  { path: '/fleet', name: 'fleet', component: FleetView, meta: { title: 'Fleet', group: 'Operate', icon: 'agents', platforms: ['web', 'desktop'] } },
  // ── 自进化 ──
  // 两级闭环：元智能体（监控→诊断→规划→沙箱裁决→版本，提案须人工批准）+ prompt 自进化历史。
  // 归入 Observe 观测诊断分组（与引擎健康/共享大脑同组：都在回答「这套系统现在怎么样」）。
  { path: '/evolve', name: 'evolve', component: EvolveView, meta: { title: 'Evolve', group: 'Observe', icon: 'sparkles', nav: 'primary', navOrder: 82, platforms: ['web', 'desktop'], keepAlive: true } },
  // ── 插件市场 ──
  // 插件现在是独立的管理页（列表/详情/新增/编辑/删除/启停/适配），
  // 因此进入 Settings 折叠组，作为与 MCP / 工具 / 技能并列的一站式扩展入口。
  { path: '/plugins', name: 'plugins', component: PluginsView, meta: { title: 'Plugins', titleKey: 'plugins.page.title', group: 'Settings', icon: 'plugin', nav: 'primary', navOrder: 80, navLabelKey: 'nav.plugins', platforms: ['web', 'desktop'], keepAlive: true } },
  // ── 市场（技能 / 工具 / MCP / 智能体 / 主题 / 桌面构建的统一商店）──
  // 供给侧入口：与 /plugins（管理已装插件）互补，回答「去哪找新的能力」。
  // 与 /plugins 同为 Settings 组 primary 条目：桌面 rail 直接常驻（见 nav.ts 的
  // PRIMARY_RAIL_PATHS），命令面板 / 移动端抽屉按 Settings 分组检索。
  { path: '/market', name: 'market', component: MarketShell, meta: { title: 'Market', titleKey: 'market.title', group: 'Settings', icon: 'store', nav: 'primary', navOrder: 81, navLabelKey: 'nav.market', platforms: ['web', 'desktop'], keepAlive: true } },
  // ── 关系图谱（KB 2.0 知识图谱可视化）──
  // 同样收进 设置 → 扩展 → Graph（CTA 直达本页），侧栏不再重复。
  { path: '/graph', name: 'graph', component: GraphView, meta: { title: 'Graph', icon: 'gitBranch', platforms: ['web', 'desktop'] } },
  // 制片台：剧本 → 分镜 → 场务 → 提示词 → 生成 → 资产 → 画布（一体）。
  // A-09：壳层皮肤 'studio-amber'（webui/src/themes/studio-amber/），与
  // 视频模式同一套琥珀暗室色板；路由切换即换壳（见 /task 注释）。
  { path: '/studio', name: 'studio', component: StudioView, meta: { title: 'Studio', titleKey: 'studio.view.title', group: 'Work', icon: 'play', nav: 'primary', navOrder: 37, navLabelKey: 'studio.view.title', platforms: ['web', 'desktop'], keepAlive: true, skin: 'studio-amber' } },
  // ── 设计稿画布（人机同屏 / 多智能体协作，CRDT 并发）──
  // 与 /studio 同为「画面」类 Work 目的地，navOrder 37.5 紧贴 37。
  // keepAlive：画布持有视口（pan/zoom）、选区与本地 op 队列，离开重进不该重置。
  { path: '/design', name: 'design', component: DesignView, meta: { title: 'Design', titleKey: 'design.title', group: 'Work', icon: 'image', nav: 'primary', navOrder: 37.5, navLabelKey: 'design.title', platforms: ['web', 'desktop'], keepAlive: true } },
  // ── Marguerite 模式（视频 / 编程 / 办公，三种布局与视觉语言）──
  // 与 /studio、/design 同为「画面/工作」类 Work 目的地，navOrder 37.6 紧贴 37.5。
  // keepAlive：模式内各工作区持有自身状态，离开重进不该重置。
  // :mode 可选参数直达某一模式（/modes/coding），非法值由 ModesView 回落到视频。
  { path: '/modes/:mode?', name: 'modes', component: ModesView, props: (route) => ({ initialMode: route.params.mode }), meta: { title: 'Modes', group: 'Work', icon: 'mode', nav: 'primary', navOrder: 37.6, platforms: ['web', 'desktop'], keepAlive: true } },
  // ── 德州扑克（游戏大厅 · 赌 Token）── 娱乐功能，归 Extras 扩展组。
  { path: '/poker', name: 'poker', component: PokerView, meta: { title: 'Poker', group: 'Extras', icon: 'coins', platforms: ['web', 'desktop'] } },
  // ── 内置小游戏（games.list / games.play RPC；能力健康度横幅同源）── 归 Extras。
  { path: '/games', name: 'games', component: GamesView, meta: { title: 'Games', group: 'Extras', icon: 'play', platforms: ['web', 'desktop'] } },
  // ── 裂隙行动（内置完整 3D 搜打撤游戏，网关同源托管 /control/play/riftstrike/）──
  // 独立构建 + iframe 内嵌，保留指针锁定/全屏/localStorage；不重造窗口系统。
  // 娱乐目的地统一归 Extras（侧栏「全部工具 → 实验室」），并在 /games 与设置分区
  // 各留一个直达卡片；主 rail 只保留固定 4 条工作入口，不因内置游戏而膨胀。
  { path: '/riftstrike', name: 'riftstrike', component: RiftStrikeView, meta: { title: 'Rift Strike', titleKey: 'riftstrike.navLabel', group: 'Extras', icon: 'crosshair', navOrder: 25, navLabelKey: 'riftstrike.navLabel', platforms: ['web', 'desktop'], keepAlive: true } },
  // ── 桌宠（MallowPetView：Mallow 娃娃，纯 SVG/CSS）── 归 Extras 实验组。鲸鱼娘及其
  // 3D/粒子栈已整体移除，路由保留是为了让 /pet 的既有入口不断链。
  { path: '/pet', name: 'pet', component: PetView, meta: { title: 'Pet', titleKey: 'petView.title', group: 'Extras', icon: 'sparkles', platforms: ['web', 'desktop'], keepAlive: true } },
  // ── 共享大脑 / Viky 数字生命体（PSI 意识引擎：八维情感 + Φ 存在感 + 相位节律 + 因果推理 + 知识资产）──
  // 归入 Observe 观测诊断分组——只读呈现真实引擎状态（brain.status）。
  { path: '/brain', name: 'brain', component: BrainView, meta: { title: 'Brain', group: 'Observe', icon: 'sparkles', nav: 'primary', navOrder: 83, platforms: ['web', 'desktop'] } },
  // ── 引擎健康 / 模型档案 / 运行时模式（runtime.status + models.profiles.* + mode.get/switch）── 归入 Observe 观测诊断分组。
  { path: '/engine', name: 'engine', component: EngineHealthView, meta: { title: 'Engine Health', group: 'Observe', icon: 'gauge', nav: 'primary', navOrder: 84, platforms: ['web', 'desktop'] } },
  // ── MCP 服务器 / 工具 / 插件进程独立管理页（mcp.servers.* + mcp.tools.list + plugins.mcp.*）──
  // 与 /engine 同组，navOrder 紧随其后（84.5），避免重排既有条目。
  { path: '/mcp', name: 'mcp', component: McpView, meta: { title: 'MCP', titleKey: 'mcp.page.title', group: 'Observe', icon: 'plugin', nav: 'primary', navOrder: 84.5, navLabelKey: 'nav.mcp', platforms: ['web', 'desktop'], keepAlive: true } },
  // ── 工具管理（tools.catalog + tools.patch.get/set）──
  // 内置工具与 MCP 工具的统一清单：搜索、来源筛选、逐项启停（下一轮生效）。
  { path: '/tools', name: 'tools', component: ToolsView, meta: { title: 'Tools', titleKey: 'tools.page.title', group: 'Operate', icon: 'boxes', nav: 'primary', navOrder: 86.5, navLabelKey: 'nav.tools', platforms: ['web', 'desktop'], keepAlive: true } },
  // ── Ops 运维面板（ops.* 只读 RPC：主机/状态/文件/日志/进程）── 归入 Observe 观测诊断分组。
  { path: '/ops', name: 'ops', component: OpsView, meta: { title: 'Ops', group: 'Observe', icon: 'terminal', nav: 'primary', navOrder: 87, platforms: ['web', 'desktop'] } },
  // ── Harness 运行台账（harness.ledger.status/query/replay + skills.coverage）──
  // 只读呈现真实运行证据：KPI / 条目时间线 / replay 摘要 / 技能覆盖。
  // 归入 Observe 观测诊断分组（回答「这些运行为什么这么慢、成功率如何」）。
  { path: '/harness', name: 'harness', component: HarnessView, meta: { title: 'Harness', titleKey: 'harness.title', group: 'Observe', icon: 'logs', nav: 'primary', navOrder: 95, navLabelKey: 'harness.title', platforms: ['web', 'desktop'], keepAlive: true } },
  // ── 战术推演（tactics.catalog / simulate / replay）──
  // 回答「蜂群 / 专家团 / 子智能体 / 主智能体该怎么组合」：DAG + 有限资源 + 验证闸门
  // 三条物理规则下的确定性蒙特卡洛，用显式判据裁决，并把台账里的真实运行做反事实回放。
  // 与 /harness（运行证据）、/team-board（谁在做什么）同组互补，排在两者之间。
  { path: '/tactics', name: 'tactics', component: TacticsView, meta: { title: 'Tactical rehearsal', titleKey: 'tactics.title', group: 'Observe', icon: 'swarm', nav: 'primary', navOrder: 96, navLabelKey: 'tactics.title', platforms: ['web', 'desktop'], keepAlive: true } },
  // ── 团队看板（team.members：成员状态 / 当前步骤 / 工具调用 / token 消耗）──
  // 只读呈现当前会话里每个团队成员的动向（回答「谁在做什么」），
  // 归入 Observe 观测诊断分组，与 /harness（运行台账）同组互补。
  // 不设 keepAlive：轮询只在视图挂载期间运行，离开路由即卸载并清理定时器。
  { path: '/team-board', name: 'team-board', component: TeamBoardView, meta: { title: 'Team board', titleKey: 'team.board.title', group: 'Observe', icon: 'agents', nav: 'primary', navOrder: 97, navLabelKey: 'team.board.title', platforms: ['web', 'desktop'] } },
  // ── 编队实验室（FormationDock）── 契约见 FormationDock.test.ts：编队只嵌入
  // Chat 壳层（App.vue 顶栏入口 + 浮层承载 FormationView），不注册独立路由页。
  // ── 我的文件（产物中心）── 跨会话聚合 artifacts.list { allSessions: true }。
  // 归入 Work 分组：与任务工作区同为「交付物在哪」的视图。
  { path: '/artifacts', name: 'artifacts', component: ArtifactsView, meta: { title: 'My files', titleKey: 'artifacts.title', group: 'Work', icon: 'folder', nav: 'primary', navOrder: 38, navLabelKey: 'artifacts.navLabel', platforms: ['web', 'desktop'], keepAlive: true } },
  // ── 代码审查报告（线 A 的前端入口）── review.diff / review.applyFix 的唯一消费方。
  // 归入 Work 分组：与「我的文件」同为「改完之后用」的视图；navOrder 39 紧贴 38。
  // 不设 keepAlive：报告是按需生成的瞬时结果，离开路由即丢，重进重跑。
  { path: '/review', name: 'review', component: ReviewReportView, meta: { title: 'Code review', titleKey: 'review.title', group: 'Work', icon: 'listChecks', nav: 'primary', navOrder: 39, navLabelKey: 'review.navLabel', platforms: ['web', 'desktop'] } },
  // ── 小程序开发（线 B 的前端入口）── miniapp.scaffold / diagnose / fix 的唯一消费方。
  // 归入 Work 分组：与 /review（改完之后审）同为「一句话 → 交付物」的视图；navOrder 40
  // 由契约钉版 v2 §2 指定。不设 keepAlive：生成结果是按需产出的瞬时结果，离开路由即丢。
  { path: '/miniapp', name: 'miniapp', component: MiniappView, meta: { title: 'Mini apps', titleKey: 'miniapp.title', group: 'Work', icon: 'blocks', nav: 'primary', navOrder: 40, navLabelKey: 'miniapp.navLabel', platforms: ['web', 'desktop'] } },
  // ── 用户规则编辑器（rules.list/get/save/delete，Rust-first）──
  // 规则是「每轮都注入的硬约束」，与技能（按需加载的流程）不同。
  // 归入 Settings 系统/能力分组。
  { path: '/rules', name: 'rules', component: RulesView, meta: { title: 'Rules', titleKey: 'rules.title', group: 'Settings', icon: 'listChecks', nav: 'primary', navOrder: 96, navLabelKey: 'rules.navLabel', platforms: ['web', 'desktop'] } },
  // ── 记忆一等页（设置 → 记忆 的六块面板提升为独立目的地，与 /rules 并列）──
  // 与规则的分工：规则是「每轮注入的硬约束」，记忆是跨项目知识 / 分层记忆 /
  // 画像 / 专家 / 导入流水线。navOrder 95 在 Settings 组内唯一（harness 的 95
  // 属于 Observe 组，组内排序互不影响），排在 control-center(93) 与 rules(96) 之间。
  { path: '/memory', name: 'memory', component: MemoryView, meta: { title: 'Memory', titleKey: 'memoryPage.title', group: 'Settings', icon: 'user', nav: 'primary', navOrder: 95, navLabelKey: 'memoryPage.navLabel', platforms: ['web', 'desktop'], keepAlive: true } },
  // ── 智能体与专家中心（预设智能体/专家库/蜂群规格）── 归入 Settings 系统/能力分组。
  { path: '/expert-center', name: 'expert-center', component: ExpertCenterView, meta: { title: 'Expert Center', group: 'Settings', icon: 'listChecks', nav: 'primary', navOrder: 85, platforms: ['web', 'desktop'] } },
  // ── 内置工作区编辑器（文件树 + 多标签文本编辑）── 归入 Operate 执行工具分组。
  // A-09：壳层皮肤 'editor-mint'（webui/src/themes/editor-mint/），与
  // 编程模式同一套深青薄荷色板；路由切换即换壳（见 /task 注释）。
  { path: '/editor', name: 'editor', component: WorkspaceEditorView, meta: { title: 'Editor', group: 'Operate', icon: 'fileCode', nav: 'primary', navOrder: 86, platforms: ['web', 'desktop'], skin: 'editor-mint' } },
  // ── 浏览器驾驶舱（CDP 操控 / JS 控制台 / 截图点击 / 无障碍树）── 归入 Operate 执行工具分组。
  { path: '/browser-cockpit', name: 'browser-cockpit', component: BrowserCockpitView, meta: { title: 'Browser Cockpit', group: 'Operate', icon: 'appWindow', nav: 'primary', navOrder: 88, platforms: ['web', 'desktop'] } },
  // ── 应用自控（本应用 DOM 的语义化操控 + 全路由巡检）── 归入 Operate 执行工具分组。
  // 与 /computer-use（像素级键鼠）、/browser-cockpit（外部 CDP）互补：
  // 这一层直接寻址 data-testid / 无障碍名，稳定、可断言、可批量巡检。
  { path: '/app-control', name: 'app-control', component: AppControlView, meta: { title: 'App Control', group: 'Operate', icon: 'cursor', nav: 'primary', navOrder: 91, platforms: ['web', 'desktop'] } },
  // ── 企业协同 / SSH + 能力中心 / 设置总览 ──
  { path: '/terminal', name: 'terminal', component: TerminalView, meta: { title: 'Terminal', group: 'Operate', icon: 'command', nav: 'primary', navOrder: 89, platforms: ['web', 'desktop'] } },
  { path: '/ssh-collab', name: 'ssh-collab', component: SshCollabView, meta: { title: 'SSH Collab', group: 'Operate', icon: 'collab', nav: 'primary', navOrder: 90, platforms: ['web', 'desktop'] } },
  { path: '/capabilities-hub', name: 'capabilities-hub', component: CapabilitiesHubView, meta: { title: 'Capabilities Hub', group: 'Settings', icon: 'capabilities', nav: 'primary', navOrder: 92, platforms: ['web', 'desktop'] } },
  // ── 智能中枢（模式切换 / BloomSpec / 三层缓存 / 能力矩阵 统一仪表）──
  { path: '/control-center', name: 'control-center', component: ControlCenterView, meta: { title: 'Control Center', group: 'Settings', icon: 'mode', nav: 'primary', navOrder: 93, platforms: ['web', 'desktop'], keepAlive: true } },
  // ── 本地模型中心（聚合下载源 + 系统推荐 + 一键部署/启停 + 本地/云路由标记）──
  { path: '/local-models', name: 'local-models', component: LocalModelsView, meta: { title: 'Local Models', group: 'Operate', icon: 'mode', nav: 'primary', navOrder: 94, platforms: ['web', 'desktop'], keepAlive: true } },
  { path: '/knowledge', name: 'knowledge', component: KnowledgePagesView, meta: { title: 'Knowledge', group: 'Settings', icon: 'knowledge', nav: 'primary', navOrder: 88, platforms: ['web', 'desktop'] } },
  // ── 岛屿工作空间（智能体运行的 3D 可视化）──
  // 建筑语义：主堡=会话运行态、工坊=工具调用、哨所=子代理、仓库=产物、灯塔=路由策略、栈桥=计划进度。
  // 2026-11-02 A6：从主 rail 移入「实验」折叠组 —— 它是可选的观察视角，不是
  // 完成任务必经的一步；核心工作流（任务记录 / 任务工作区 / 我的文件）保持一级可见。
  { path: '/island', name: 'island', component: IslandView, meta: { title: 'Island', titleKey: 'island.title', group: 'Extras', icon: 'blocks', navOrder: 37, navLabelKey: 'island.title', platforms: ['web', 'desktop'], keepAlive: true } },
  // ── 岛屿开放世界 MVP（空间兼游戏：WASD 漫游 3D 岛 + 真实引擎 RPC 绑定 + 委托/编队/称号/天气）──
  // 娱乐/实验性质，归 Extras 扩展组；与既有 /island（运行事件→建筑可视化）互不干扰。
  { path: '/island-game', name: 'island-game', component: IslandGameView, meta: { title: 'Island Game', titleKey: 'islandGame.title', group: 'Extras', icon: 'play', navLabelKey: 'islandGame.navLabel', platforms: ['web', 'desktop'] } },
  // ── 皮肤中心 · 壁纸（Web UI 插件：本地壁纸库 + 动态/静态壁纸 + 沉浸式主题）── 归 Extras。
  { path: '/wallpaper', name: 'wallpaper', component: WallpaperView, meta: { title: 'Wallpaper', group: 'Extras', icon: 'image', platforms: ['web', 'desktop'] } },
  // ── 设备 3D 数字孪生（冰箱参考实现；教学模拟，未连真实设备）──
  { path: '/device-twin', name: 'device-twin', component: DeviceTwinStage, meta: { title: 'Device Twin', titleKey: 'deviceTwin.title', group: 'Extras', icon: 'blocks', platforms: ['web', 'desktop'] } },
]
