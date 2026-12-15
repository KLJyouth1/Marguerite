import { getPlatform } from '@/platform'
import type { PlatformId } from '@/platform'
import type { RouteRecordRaw } from 'vue-router'
import type { IconName } from '@/utils/icons'
import i18n from '@/i18n'
import { desktopRoutes } from './desktopRoutes'
import { sharedRoutes } from './sharedRoutes'
import { webRoutes } from './webRoutes'

type NavigationSlot = 'primary' | 'bottom'

export interface NavigationItem {
  path: string
  title: string
  icon: IconName
}

// Semantic navigation groups (Task #6). Core task-flow destinations stay in the
// flat primary rail; everything else is bucketed into one of these collapsible
// sections so deep-link capabilities (engine health, editor, terminal, settings
// subsystems…) become discoverable without bloating the rail.
export type NavGroupId = 'Work' | 'Operate' | 'Observe' | 'Settings' | 'Extras'

// Unified three-tier grouping, shared with the GUI sidebar (核心 / 治理 / 实验室):
// - core      : Work + Operate   → 核心（对话/会话/沙箱/文件/自动化/操作类执行）
// - governance: Observe + Settings → 治理（诊断/能力/路由/统计/设置）
// - lab       : Extras           → 实验室（德州扑克/Mallow 桌宠/视觉取证等玩具，默认折叠）
export type NavCategory = 'core' | 'governance' | 'lab'

export const NAV_CATEGORY: Record<NavGroupId, NavCategory> = {
  Work: 'core',
  Operate: 'core',
  Observe: 'governance',
  Settings: 'governance',
  Extras: 'lab',
}

export const CATEGORY_ORDER: NavCategory[] = ['core', 'governance', 'lab']

// i18n keys for the three-tier category names; navCategoryTitle() falls back to
// the flat id when a locale key is missing.
export const CATEGORY_TITLES: Record<NavCategory, string> = {
  core: 'nav.categoryCore',
  governance: 'nav.categoryGovernance',
  lab: 'nav.categoryLab',
}

export interface NavGroup {
  id: NavGroupId
  category: NavCategory
  title: string
  items: NavigationItem[]
}

/** Explicit advanced/hub destinations that deliberately have no meta.group. */
export interface RegisteredDeepLink {
  path: '/overview' | '/agents' | '/graph'
  titleKey: string
  icon: IconName
  group: Extract<NavGroupId, 'Observe' | 'Settings'>
  keywords: string
  entry: string
  returnPath: string
}

// These routes intentionally stay out of getGroupedNavigation(): adding a
// group would duplicate Overview's hub semantics or revive the rejected
// Agents/Graph sidebar rows. The palette and reachability contract use this
// explicit registry instead; no route metadata is changed.
export const REGISTERED_DEEP_LINKS: readonly RegisteredDeepLink[] = [
  {
    path: '/overview',
    titleKey: 'nav.overview',
    icon: 'home',
    group: 'Observe',
    keywords: 'status health overview 状态 健康 概览',
    entry: 'hub:/usage + settings:/settings/insights + mobile-tab',
    returnPath: '/usage',
  },
  {
    path: '/agents',
    titleKey: 'nav.agents',
    icon: 'agents',
    group: 'Settings',
    keywords: 'agent persona 智能体 代理 角色',
    entry: 'settings:/settings/agentPresets + settings-library-card',
    returnPath: '/settings/agentPresets',
  },
  {
    path: '/graph',
    titleKey: 'nav.graph',
    icon: 'gitBranch',
    group: 'Settings',
    keywords: 'graph knowledge 图谱 知识',
    entry: 'settings:/settings/graph + settings-library-card',
    returnPath: '/settings/graph',
  },
]

export function getRegisteredDeepLinks(): RegisteredDeepLink[] {
  return REGISTERED_DEEP_LINKS.map(item => ({ ...item }))
}

// Stable display order of the collapsible groups.
const GROUP_ORDER: NavGroupId[] = ['Work', 'Operate', 'Observe', 'Settings', 'Extras']

// Groups whose members are reachable as primary nav items get surfaced as a
// dedicated section even when empty of secondary links (Work always shows the
// primary rail items; the rest only render when they contain deep links).
const GROUP_TITLES: Record<NavGroupId, string> = {
  Work: 'nav.groupWork',
  Operate: 'nav.groupOperate',
  Observe: 'nav.groupObserve',
  Settings: 'nav.groupSettings',
  Extras: 'nav.groupExtras',
}

function navGroupTitle(id: NavGroupId): string {
  const key = GROUP_TITLES[id]
  const translated = i18n.global.t(key)
  return translated !== key ? translated : id
}

const navRoutes = [
  ...sharedRoutes,
  ...webRoutes,
  ...desktopRoutes,
]

function routePlatforms(platforms: unknown): PlatformId[] {
  if (!Array.isArray(platforms)) return ['web', 'desktop']
  return platforms.filter((item): item is PlatformId => item === 'web' || item === 'desktop')
}

// Localize a nav row title from its route name token (e.g. `nav.sessions`),
// falling back to the English meta.title literal when no key exists. Called
// inside the useNavigation() computeds, so reading the reactive i18n locale here
// makes the rail/drawer/palette re-render on a language switch.
function navTitle(route: RouteRecordRaw): string {
  const explicitKey = route.meta?.navLabelKey
  if (explicitKey) {
    const translated = i18n.global.t(explicitKey)
    if (translated !== explicitKey) return translated
  }
  const name = typeof route.name === 'string' ? route.name : ''
  if (name) {
    const key = `nav.${name}`
    const translated = i18n.global.t(key)
    if (translated !== key) return translated
  }
  return String(route.meta?.title || route.name || route.path)
}

// 导航链接必须是「可直接 push 的路径」。路由记录里的可选参数路径
// （'/modes/:mode?'）作为链接点击时会把字面量 ':mode?' 当成参数值塞进页面，
// 所以对外统一收敛成静态前缀 '/modes'，进页面后由 ModesView 自己选默认模式。
export function navPathOf(routePath: string): string {
  return routePath.replace(/\/:[A-Za-z0-9_]+\?$/, '') || routePath
}

export function getNavigationItems(slot: NavigationSlot): NavigationItem[] {
  const platform = getPlatform()
  return navRoutes
    .filter((route) => route.meta?.nav === slot)
    .filter((route) => routePlatforms(route.meta?.platforms).includes(platform.id))
    .sort((a, b) => Number(a.meta?.navOrder || 0) - Number(b.meta?.navOrder || 0))
    .map((route) => ({
      path: navPathOf(route.path),
      title: navTitle(route),
      icon: (route.meta?.icon || 'home') as IconName,
    }))
}

/**
 * 左栏首屏主路由（2026-12-12 Task 1.4：4 → 3）。
 *
 * 首屏目的地采用可审计口径：3 条主路由 + 新建 + 设置 = 5。
 * 四个模式 tab 是独立工作区轴，不计入目的地，但组件测试单独报告其数量。
 * /market 让出 pinned 位，仍保留在 Settings 分组、设置资源库卡和命令面板；
 * 其余目的地由「全部工具」五分组、设置分区与命令面板承载，路由一个不删。
 *
 * 计数守卫见 `webui/src/router/primaryRail.test.ts`（超过 5 即红）。
 */
export const PRIMARY_RAIL_PATHS = ['/sessions', '/task', '/artifacts'] as const

/** 左栏首屏目的地上限（含「新建任务」与「设置」两个非路由入口）。 */
export const PRIMARY_SIDEBAR_ENTRY_LIMIT = 5

export function getPrimaryRail(): NavigationItem[] {
  const byPath = new Map(
    getNavigationItems('primary').map(item => [item.path, item]),
  )
  return PRIMARY_RAIL_PATHS
    .map(path => byPath.get(path))
    .filter((item): item is NavigationItem => Boolean(item))
}

/**
 * 按路径取「导航标签」（与左栏/命令面板同一个解析器）。
 *
 * 设置分区里的目的地卡片用它取名字，避免再抄一份英文标题、也避免新加几十个
 * 只被一处引用的 i18n key。找不到路由时回退到路径本身（不会渲染空白行）。
 */
export function getNavLabelForPath(path: string): string {
  // 目的地卡片登记的是可导航路径（'/modes'），路由记录可能带可选参数
  // （'/modes/:mode?'），两边都按 navPathOf 归一化后再比。
  const route = navRoutes.find(item => navPathOf(item.path) === navPathOf(path))
  return route ? navTitle(route) : path
}

// The flat, always-visible destinations shared by the desktop rail, mobile
// drawer, and command palette. Chat is excluded because the dedicated New-chat
// action owns that destination.
export function getWorkNavigationSection(): NavigationItem[] {
  const groupOf = new Map(
    navRoutes
      .filter((route) => route.meta?.nav === 'primary')
      .map((route) => [navPathOf(route.path), route.meta?.group ?? 'Operate']),
  )
  return getNavigationItems('primary').filter(
    (item) => groupOf.get(item.path) === 'Work' && item.path !== '/chat',
  )
}

// Collapsible secondary navigation (Task #6). Buckets every route that declares
// a `group` into Work / Operate / Observe / Settings sections, ordered by
// `navOrder` inside each group. The flat primary rail (getWorkNavigationSection)
// owns the Work-group primary items; this function surfaces the *remaining*
// grouped destinations — deep-link capabilities (engine health, editor,
// terminal, settings subsystems…) that were previously unreachable from the
// sidebar. The dedicated Settings footer entry and Chat are excluded.
export function getGroupedNavigation(): NavGroup[] {
  const platform = getPlatform()
  const buckets: Record<NavGroupId, NavigationItem[]> = {
    Work: [],
    Operate: [],
    Observe: [],
    Settings: [],
    Extras: [],
  }
  const skip = new Set(['/chat', '/settings', '/settings/:section'])
  // navRoutes merges sharedRoutes + webRoutes + desktopRoutes, so a path may
  // appear more than once (e.g. /logs in both). Prefer the occurrence that
  // carries an explicit `group` so the canonical grouping wins over a bare
  // duplicate (which would otherwise default to Operate).
  const canonical = new Map<string, (typeof navRoutes)[number]>()
  for (const route of navRoutes) {
    const meta = route.meta
    if (!meta) continue
    const path = route.path
    if (skip.has(path)) continue
    const existing = canonical.get(path)
    const hasGroup = meta.group !== undefined
    if (!existing || (hasGroup && existing.meta?.group === undefined)) {
      canonical.set(path, route)
    }
  }
  for (const route of canonical.values()) {
    const meta = route.meta!
    const path = route.path
    // A4 修正：**未声明 `meta.group` 的路由不进任何分组**，而不是默默落进
    // Operate。旧实现 `meta.group ?? 'Operate'` 把两类路由塞进了「运营」：
    //   ① 契约上不该出现在侧栏的（/pet-overlay —— 桌面悬浮窗，注释明确写明
    //      「不设置 meta.group：R5 契约保证不出现于侧栏」）；真机实测它却以
    //      「Marguerite Pet」出现在运营组里，违背契约；
    //   ② 该由别处承载的 hub 路由（/overview、/channels —— 分别由 /usage、
    //      /skills 的 hub 页承载）。
    // 现在只有显式分组的路由才可见，语义分组因此可被逐条审计。
    if (meta.group === undefined) continue
    const group = meta.group as NavGroupId
    if (!(group in buckets)) continue
    // Work-group primary items are owned by the flat rail; everything else
    // (including non-Work primary items such as /engine, /editor, /terminal)
    // lands in its group section.
    if (group === 'Work' && meta.nav === 'primary') continue
    if (!routePlatforms(meta.platforms).includes(platform.id)) continue
    buckets[group].push({
      path,
      title: navTitle(route),
      icon: (meta.icon || 'home') as IconName,
    })
  }
  // Sort each bucket by the route's navOrder so its display matches the rail.
  const orderOf = new Map(
    navRoutes.map((route) => [route.path, Number(route.meta?.navOrder || 0)]),
  )
  for (const id of GROUP_ORDER) {
    buckets[id].sort((a, b) => (orderOf.get(a.path) ?? 0) - (orderOf.get(b.path) ?? 0))
  }
  return GROUP_ORDER.filter((id) => buckets[id].length > 0).map((id) => ({
    id,
    category: NAV_CATEGORY[id],
    title: navGroupTitle(id),
    items: buckets[id],
  }))
}
