// Canonical list of Settings rail sections, kept in a standalone module so both
// the catalog composable and the route↔section mapping helpers can import it
// without forming an import cycle.

// `group` bins the flat rail into labelled sections in the dialog. It is purely
// presentational: section ids, routes, panels, readiness, and save behaviour are
// unchanged — the rail is only reordered and captioned. Order matters because the
// rail (and the dirty-bar summary) reads top-to-bottom; it now mirrors the setup
// dependency order (Model Service → Model Routing → Capabilities) so the coupled
// panels sit adjacent instead of being split by Behavior/Privacy.
export const SETTINGS_SECTIONS = [
  // --- Gateway: host/connection state, renders before config loads ---
  // Connection carries a live status dot (driven by the gateway socket state,
  // not readiness RPC) so it works before any config loads. It applies on
  // Connect and never enters the dirty bar, so it is excluded from save/discard.
  { id: 'connection', label: 'Connection', icon: 'home', client: false, desktopOnly: false, group: 'gateway' },
  // Runtime is desktop-only: the owned local gateway's status, log, restart, and
  // update controls. It is client-like (no readiness/RPC state, never dirty) and hidden on
  // web, where the host does not own a gateway process.
  { id: 'runtime', label: 'Runtime', icon: 'monitor', client: true, desktopOnly: true, group: 'gateway' },
  // 多屏布局（window.* RPC）：把控制台视图开成独立窗口、挪到指定屏幕、关闭。
  // 桌面专属：宿主是桌面壳，web 上没有任何窗口可编排（面板在 web 上也不出现）。
  // client 型：RPC 动作面，不入 readiness / dirty 栏。
  { id: 'windows', label: 'Windows', icon: 'monitor', client: true, desktopOnly: true, group: 'gateway' },
  // Doctor is a read-only health surface backed by doctor.status. It renders
  // before config loads (client-like, no readiness/dirty bar, no save) and is
  // available on web and desktop, where a matching deep link resolves.
  { id: 'doctor', label: 'Doctor', icon: 'gauge', client: true, desktopOnly: false, group: 'gateway' },
  // 手机配对（node.* RPC）：出码 / 设备台账 / 撤销。是 RPC 动作面而非 config 表单：
  // client 型，不入 readiness/dirty 栏；旧网关缺这三个方法时面板自显诚实降级态。
  { id: 'devices', label: 'Devices', icon: 'key', client: true, desktopOnly: false, group: 'gateway' },
  // --- AI configuration: Model Service -> Model Routing ---
  { id: 'provider', label: 'Model Service', icon: 'model', client: false, desktopOnly: false, group: 'ai' },
  { id: 'modelStrategy', label: 'Model Routing', icon: 'router', client: false, desktopOnly: false, group: 'ai' },
  { id: 'capabilities', label: 'Capabilities', icon: 'capabilities', client: false, desktopOnly: false, group: 'capabilities' },
  // --- Preferences: assistant behaviour + local app settings ---
  { id: 'behavior', label: 'Behavior', icon: 'sparkles', client: false, desktopOnly: false, group: 'preferences' },
  // Assistant memory scope, pinned items, and the preferences it learned on its
  // own. Client-like: it is an RPC action surface (no readiness form, never
  // dirty), and every action in it is reversible.
  { id: 'assistant', label: 'Assistant', icon: 'agents', client: true, desktopOnly: false, group: 'preferences' },
  // 会话空间：会话引用（session_refs.*）与会话人格（session.persona.*）。
  // 纯 RPC 动作面（非 config 表单）：client 型，不入 readiness / dirty 栏；
  // 13 个 session_refs 方法 + 3 个 persona 方法在这里才有真实入口。
  { id: 'sessionSpace', label: 'Session Space', icon: 'agents', client: true, desktopOnly: false, group: 'preferences' },
  { id: 'privacy', label: 'Privacy', icon: 'shield', client: false, desktopOnly: false, group: 'preferences' },
  // Sandbox policy is versioned independently from the main config form and
  // owns its own conflict-aware save controls.
  { id: 'sandbox', label: 'Sandbox', icon: 'shield', client: true, desktopOnly: false, group: 'preferences' },
  // Profile import is a gateway action surface, not a config form. Marking it
  // client-like keeps it out of readiness and the global dirty/save bar; the
  // panel owns its RPC feature gate, progress, confirmation, and recovery.
  { id: 'memory', label: 'Memory & Profile', icon: 'user', client: true, desktopOnly: false, group: 'preferences' },
  // Client-only sections carry no readiness/RPC state: they edit local browser
  // preferences that apply instantly and never enter the dirty bar. The status
  // dot is suppressed for them in the rail.
  { id: 'appearance', label: 'Appearance', icon: 'monitor', client: true, desktopOnly: false, group: 'preferences' },
  { id: 'keyboard', label: 'Keyboard', icon: 'keyboard', client: true, desktopOnly: false, group: 'preferences' },
  { id: 'advanced', label: 'Advanced', icon: 'gauge', client: true, desktopOnly: false, group: 'preferences' },
  // P0-4 本地用量统计：只读本机 usage 台账（usage.query）的三视图 + 导出。
  // 纯 RPC 只读面（非 config 表单）：client 型，不入 readiness / dirty 栏；
  // 数据全程本机，无上传通路，面板内显式声明口径。
  { id: 'localUsage', label: 'Local Usage', icon: 'gauge', client: true, desktopOnly: false, group: 'preferences' },
  // --- 扩展与能力中心：插件/预设/市场/皮肤/宠物/图谱/协同/SSH 统一收纳 ---
  // 全部 client 型：本地浏览偏好，不入 readiness/dirty 栏。
  { id: 'plugins', label: 'Plugins', icon: 'plugin', client: true, desktopOnly: false, group: 'extensions' },
  { id: 'agentPresets', label: 'Agent Presets', icon: 'agents', client: true, desktopOnly: false, group: 'extensions' },
  { id: 'pluginMarket', label: 'Plugin Market', icon: 'plugin', client: true, desktopOnly: false, group: 'extensions' },
  { id: 'webUiPlugins', label: 'Web UI Plugins', icon: 'appWindow', client: true, desktopOnly: false, group: 'extensions' },
  { id: 'skinCenter', label: 'Skin Center', icon: 'sun', client: true, desktopOnly: false, group: 'extensions' },
  { id: 'pet', label: 'Pet', icon: 'pet', client: true, desktopOnly: false, group: 'extensions' },
  { id: 'communityPlugins', label: 'Community Plugins', icon: 'boxes', client: true, desktopOnly: false, group: 'extensions' },
  { id: 'graph', label: 'Graph', icon: 'gitBranch', client: true, desktopOnly: false, group: 'extensions' },
  { id: 'collabSsh', label: 'Collab & SSH', icon: 'collab', client: true, desktopOnly: false, group: 'extensions' },
  // --- 目的地分区（2026-11-03 信息架构收敛）---
  // 左栏只保留 5 个常驻入口；从侧栏撤下的全部目的地按用途收进这三个设置分区。
  // 全部 client 型：它们是既有路由的入口卡片，不参与 readiness / dirty 栏。
  { id: 'workspace', label: 'Workspace & Tools', icon: 'boxes', client: true, desktopOnly: false, group: 'destinations' },
  { id: 'insights', label: 'Runtime Insights', icon: 'gauge', client: true, desktopOnly: false, group: 'destinations' },
  { id: 'library', label: 'Skills & Assets', icon: 'folder', client: true, desktopOnly: false, group: 'destinations' },
] as const

// Data maintenance is a nested Advanced destination rather than a first-level
// rail tab. Keep its stable route id here so existing deep links continue to
// resolve without making the destination prominent in Settings navigation.
export const NESTED_SETTINGS_SECTION_IDS = ['dataMigration'] as const

export type SettingsRailSectionId = (typeof SETTINGS_SECTIONS)[number]['id']
export type NestedSettingsSectionId = (typeof NESTED_SETTINGS_SECTION_IDS)[number]
export type SettingsSectionId = SettingsRailSectionId | NestedSettingsSectionId
export type SettingsSectionGroup = (typeof SETTINGS_SECTIONS)[number]['group']
