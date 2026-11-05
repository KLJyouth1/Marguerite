import { describe, expect, it } from 'vitest'
import {
  getGroupedNavigation,
  getPrimaryRail,
  getWorkNavigationSection,
  PRIMARY_RAIL_PATHS,
  PRIMARY_SIDEBAR_ENTRY_LIMIT,
} from './nav'
import { sharedRoutes } from './sharedRoutes'
import { webRoutes } from './webRoutes'
import { desktopRoutes } from './desktopRoutes'
import {
  DESTINATION_SECTIONS,
  destinationPaths,
} from '@/components/settings/settingsDestinations'

/**
 * 信息架构守卫（2026-11-03 左栏收敛）。
 *
 * 三条硬约束：
 *   1. 路由/页面数量**不增加** —— 计数锁成基线，新增即红；
 *   2. 左栏常驻入口 ≤ 5（新建任务 + 3 条路由 + 设置）；
 *   3. 撤下左栏的入口**全部**在设置分区里真实可达（不许只删链接）。
 */
describe('route baseline (no new pages)', () => {
  // 基线（2026-11-03 实测）：sharedRoutes 54 + webRoutes 2 + desktopRoutes 3 = 59
  // 条路由记录（含重定向，不含 index.ts 里的 4 条直觉 URL 重定向与 catch-all）。
  // 能力包与设置分区都**只复用既有路由**，因此这个数字必须原地不动。
  const ROUTE_RECORD_BASELINE = 59

  it('keeps the route-record count at the frozen baseline', () => {
    const total = sharedRoutes.length + webRoutes.length + desktopRoutes.length
    expect(total).toBe(ROUTE_RECORD_BASELINE)
  })

  it('keeps route names unique (no shadowing page)', () => {
    const names = [...sharedRoutes, ...webRoutes, ...desktopRoutes]
      .map(route => route.name)
      .filter((name): name is string => typeof name === 'string')
    expect(new Set(names).size).toBe(names.length)
  })

  it('never adds a route for capability packs or settings hubs', () => {
    const all = [...sharedRoutes, ...webRoutes, ...desktopRoutes]
    for (const route of all) {
      expect(String(route.path)).not.toMatch(/\/packs|\/hub|\/capability-packs/)
    }
  })
})

describe('sidebar permanent entries', () => {
  it('renders at most five permanent entries', () => {
    // 新建任务按钮 + primaryRail 3 条 + 设置 = 常驻入口总数。
    expect(getPrimaryRail().length + 2).toBeLessThanOrEqual(PRIMARY_SIDEBAR_ENTRY_LIMIT)
  })

  it('pins exactly sessions / task / artifacts on the rail', () => {
    expect(getPrimaryRail().map(item => item.path)).toEqual([...PRIMARY_RAIL_PATHS])
  })

  it('no longer renders collapsible capability groups in the rail', () => {
    // 分组仍供命令面板检索，但左栏不再渲染它们 —— 收敛的是常驻入口。
    const groupedPaths = getGroupedNavigation().flatMap(group =>
      group.items.map(item => item.path),
    )
    expect(groupedPaths.length).toBeGreaterThan(0)
    for (const path of groupedPaths) {
      expect(PRIMARY_RAIL_PATHS as readonly string[]).not.toContain(path)
    }
  })
})

describe('no functionality was lost by removing rail entries', () => {
  const knownPaths = new Set(
    [...sharedRoutes, ...webRoutes, ...desktopRoutes].map(route => String(route.path)),
  )
  const destinations = new Set(destinationPaths())
  // 左栏仍然直接承载的路径（以及对话与设置两个非路由入口）。
  const stillOnRail = new Set<string>([
    ...PRIMARY_RAIL_PATHS,
    '/chat',
    '/settings',
  ])

  it('every destination card points at a real existing route', () => {
    const missing = destinationPaths().filter(path => !knownPaths.has(path))
    expect(missing).toEqual([])
  })

  it('registers each destination exactly once', () => {
    const paths = destinationPaths()
    expect(new Set(paths).size).toBe(paths.length)
  })

  it('covers every path that used to be rendered in the sidebar', () => {
    const previousRail = [
      ...getWorkNavigationSection().map(item => item.path),
      ...getGroupedNavigation().flatMap(group => group.items.map(item => item.path)),
    ]
    const lost = previousRail.filter(path => !destinations.has(path) && !stillOnRail.has(path))
    expect(lost).toEqual([])
  })

  it('splits destinations into three settings partitions', () => {
    expect(DESTINATION_SECTIONS.map(section => section.id)).toEqual([
      'workspace',
      'insights',
      'library',
    ])
    for (const section of DESTINATION_SECTIONS) {
      expect(section.groups.length).toBeGreaterThan(0)
    }
  })
})
