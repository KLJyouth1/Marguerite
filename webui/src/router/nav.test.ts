import { describe, expect, it } from 'vitest'
import {
  getNavigationItems,
  getWorkNavigationSection,
  getGroupedNavigation,
  getPrimaryNavigationGroups,
  getPaletteNavigation,
  PRIMARY_NAV_LIMIT,
} from './nav'
import { sharedRoutes } from './sharedRoutes'

// Guards the flat route taxonomy shared by the sidebar rail, mobile drawer,
// and command palette. Long-lived Agent administration remains a direct route,
// but is intentionally outside this primary navigation source.

describe('getWorkNavigationSection', () => {
  it('returns the flat Work-group order after the dedicated chat action', () => {
    // 2026-12-16 IA 收口：Sidebar 只保留四组 ≤12 项主导航。Work 组固定为
    // 任务工作区 → 我的文件 → 技能与渠道 → 定时任务；/island 等改为命令面板可达。
    expect(getWorkNavigationSection().map((item) => item.path)).toEqual([
      '/task',
      '/artifacts',
      '/skills',
      '/cron',
    ])
  })

  it('excludes Chat, the task ledger, and advanced Agent administration', () => {
    const paths = getWorkNavigationSection().map((item) => item.path)
    expect(paths).not.toContain('/chat')
    // Sessions stays routed for deep links and the Not Found fallback, but
    // "New task" leads the sidebar and the recents list covers session access.
    expect(paths).not.toContain('/sessions')
    expect(paths).not.toContain('/agents')
  })

  it('uses the compound label while keeping /skills as the destination', () => {
    const item = getWorkNavigationSection().find(candidate => candidate.path === '/skills')

    expect(item).toMatchObject({
      path: '/skills',
      title: 'Skills & Channels',
      icon: 'skills',
    })
  })

  it('uses Usage as the rail entry while preserving the Status deep link', () => {
    const item = getPrimaryNavigationGroups()
      .flatMap((group) => group.items)
      .find((candidate) => candidate.path === '/usage')
    const route = sharedRoutes.find(candidate => candidate.path === '/overview')

    expect(item?.title).toBe('View usage')
    expect(route?.meta?.titleKey).toBe('nav.status')
  })
})

describe('navigation taxonomy invariants', () => {
  it('keeps Agents out of every primary navigation consumer', () => {
    // v10 导航精简：电脑操控/舰队是 agent 能力与模式执行逻辑、关系图谱与宠物
    // 移入设置，均不再出现在主导航。Agents 保留深链但不带 nav:'primary' 元数据。
    const primaryPaths = getNavigationItems('primary').map((item) => item.path)
    expect(primaryPaths).not.toContain('/agents')
    // The dedicated Settings footer owns /settings; it must not surface as a
    // primary rail row.
    expect(primaryPaths).not.toContain('/settings')
  })

  it('keeps the /agents deep link while omitting primary-nav metadata', () => {
    const agentsRoute = sharedRoutes.find((route) => route.path === '/agents')
    expect(agentsRoute).toBeDefined()
    expect(agentsRoute?.name).toBe('agents')
    expect(agentsRoute?.component).toBeDefined()
    expect(agentsRoute?.meta?.nav).toBeUndefined()
  })

  it('keeps primary destinations out of the collapsed groups', () => {
    // 2026-12-16：主位（nav:'primary'）由四组主导航拥有；折叠组只承载被收起的
    // 深链，二者不重叠。命令面板用 getPaletteNavigation() 补齐无分组深链。
    const primaryPaths = getNavigationItems('primary').map((i) => i.path)
    const groupedPaths = new Set(
      getGroupedNavigation().flatMap((g) => g.items.map((i) => i.path)),
    )
    for (const p of ['/engine', '/editor', '/terminal', '/plugins']) {
      expect(primaryPaths).toContain(p)
      expect(groupedPaths.has(p)).toBe(false)
    }
    // Demoted deep links remain grouped and deep-linkable.
    for (const p of ['/browser-cockpit', '/team-board', '/island']) {
      expect(groupedPaths.has(p)).toBe(true)
      expect(primaryPaths).not.toContain(p)
    }
    expect(primaryPaths).not.toContain('/chat')
  })

  it('keeps retired and hub-hosted routes out of the flat navigation', () => {
    const paths = getWorkNavigationSection().map((item) => item.path)
    for (const path of ['/approvals', '/agents', '/channels', '/overview', '/logs']) {
      expect(paths).not.toContain(path)
    }
  })
})

describe('getGroupedNavigation (Task #6 collapsible groups)', () => {
  it('buckets deep-link capabilities into the four semantic groups', () => {
    const groups = getGroupedNavigation()
    const byId = Object.fromEntries(groups.map((g) => [g.id, g.items.map((i) => i.path)]))
    // Observe must surface runtime diagnostics that are not in the rail.
    expect(byId.Observe).toEqual(expect.arrayContaining(['/logs', '/team-board', '/mcp']))
    // Operate surfaces execution tools that were demoted from the rail.
    expect(byId.Operate).toEqual(expect.arrayContaining(['/browser-cockpit', '/computer-use', '/tools']))
    // Settings surfaces system/agent subsystems; /plugins now owns a rail row.
    // 2026-10-26：插件改为独立管理页；2026-12-16 起为 12 个主位之一。
    expect(byId.Settings).toEqual(expect.arrayContaining(['/expert-center', '/capabilities-hub']))
    for (const settingsHosted of ['/agents', '/graph']) {
      expect(byId.Settings).not.toContain(settingsHosted)
      expect(groups.flatMap((g) => g.items.map((i) => i.path))).not.toContain(settingsHosted)
    }
    // Operate also surfaces the standalone tools manager.
    expect(byId.Operate).toContain('/tools')
    // Extras isolates entertainment features away from the working rail.
    expect(byId.Extras).toEqual(expect.arrayContaining(['/poker', '/games', '/pet', '/wallpaper']))
    // No duplicate paths across groups (dedup by canonical route).
    const all = groups.flatMap((g) => g.items.map((i) => i.path))
    expect(new Set(all).size).toBe(all.length)
    // Primary rail items stay out of the groups.
    for (const primary of ['/skills', '/cron', '/usage']) {
      for (const paths of Object.values(byId)) {
        expect(paths).not.toContain(primary)
      }
    }
  })

  it('registers the team board as an Observe diagnostic destination', () => {
    const route = sharedRoutes.find((candidate) => candidate.path === '/team-board')
    expect(route?.name).toBe('team-board')
    expect(route?.meta?.group).toBe('Observe')
    // 2026-12-16 IA 收口：team board 被收起（深链 + 命令面板可达），不再占主位。
    expect(route?.meta?.nav).toBeUndefined()
    expect(route?.meta?.navLabelKey).toBe('team.board.title')
    // 轮询视图不缓存：离开路由必须卸载以清理 5s 定时器与事件订阅。
    expect(route?.meta?.keepAlive).toBeUndefined()
    const observe = getGroupedNavigation().find((group) => group.id === 'Observe')
    expect(observe?.items.map((item) => item.path)).toContain('/team-board')
  })

  it('orders items inside a group by navOrder', () => {
    const operate = getGroupedNavigation().find((g) => g.id === 'Operate')
    expect(operate).toBeDefined()
    const idx = (p: string) => operate!.items.findIndex((i) => i.path === p)
    // /browser-cockpit (88) precedes /ssh-collab (90) precedes /app-control (91)
    // precedes /local-models (94).
    expect(idx('/browser-cockpit')).toBeLessThan(idx('/ssh-collab'))
    expect(idx('/ssh-collab')).toBeLessThan(idx('/app-control'))
    expect(idx('/app-control')).toBeLessThan(idx('/local-models'))
  })

  it('never emits an empty group', () => {
    for (const g of getGroupedNavigation()) {
      expect(g.items.length).toBeGreaterThan(0)
    }
  })
})

describe('primary navigation (IA 收口)', () => {
  it('caps the primary rail at 12 destinations across four groups', () => {
    const groups = getPrimaryNavigationGroups()
    expect(groups.map((g) => g.id)).toEqual(['Work', 'Observe', 'Operate', 'Settings'])
    const paths = groups.flatMap((g) => g.items.map((i) => i.path))
    expect(paths.length).toBeLessThanOrEqual(PRIMARY_NAV_LIMIT)
    expect(new Set(paths).size).toBe(paths.length)
    // Every visible destination still carries nav:'primary' metadata.
    const declared = getNavigationItems('primary').map((i) => i.path)
    expect(new Set(declared)).toEqual(new Set(paths))
  })

  it('keeps every task-flow group non-empty', () => {
    for (const group of getPrimaryNavigationGroups()) {
      expect(group.items.length).toBeGreaterThan(0)
    }
  })

  it('keeps every collapsed deep link reachable from the command palette', () => {
    const palette = new Set(getPaletteNavigation().map((item) => item.path))
    for (const path of [
      '/sessions',
      '/overview',
      '/agents',
      '/graph',
      '/channels',
      '/logs',
      '/island',
      '/team-board',
      '/mcp',
      '/rules',
      '/knowledge',
      '/local-models',
      '/control-center',
      '/capabilities-hub',
    ]) {
      expect(palette.has(path)).toBe(true)
    }
    // Routes that must never become palette destinations.
    for (const excluded of ['/splash', '/settings', '/pet-overlay', '/task-overlay']) {
      expect(palette.has(excluded)).toBe(false)
    }
  })
})
