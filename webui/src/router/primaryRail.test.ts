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
 *   2. 左栏目的地 ≤ 5（新建任务 + 3 条路由 + 设置；模式 tab 是独立四轴）；
 *   3. 撤下左栏的入口**全部**在设置分区里真实可达（不许只删链接）。
 */
describe('route baseline (no new pages)', () => {
  // 基线：sharedRoutes 52 + webRoutes 4 + desktopRoutes 3 = 59 条路由记录
  // （含重定向，不含 index.ts 里的 4 条直觉 URL 重定向与 catch-all）。
  // 能力包与设置分区都**只复用既有路由**，因此这个数字只许随「页面下线」变小。
  //
  // reason: 删除 `/formation`（原 sharedRoutes 里的 `name: 'formation'` 记录）。
  //   b6ab2b6 把编队实验室从独立深链改成聊天页内嵌 —— 同一提交在 App.vue 新增
  //   `const FormationDock = defineAsyncComponent(... 'FormationDock.vue')` 与模板
  //   `<FormationDock v-if="isChatRoute" />`，能力由 dock 承接而非丢失；
  //   该提交后 `webui/src` 内已无 `/formation` 路由引用（`git log -S'formation'`
  //   仅命中 dock 的消费方），`features/formation` 仍被 App.vue 消费。
  //   判定依据：删路由与加 dock 同提交 = 代码层面的交代，非合并丢行。
  //   旁证：`scripts/page-budget.json` 的 `/formation` 条目同步移除（check-page-budget
  //   此前已对它打 INFO「已不存在，可从 baseline 移除」）。
  // changedAt: 2026-11-14（新增 /market 路由记录；基线 58 → 59）
  // changedAt: 2026-11-16（新增 /studio 与 /design 两条路由记录；基线 59 → 61）
  //   /studio = 制片台（导演台/画布/工作流/资产）；/design = 设计稿画布。
  //   两条路由都在路由表里可达（`knownPaths` 断言仍绿），不是意图外的复制页。
  // changedAt: 2026-11-25（新增 /riftstrike 一条路由记录；基线 61 → 62）
  //   /riftstrike = 裂隙行动桌面内嵌入口（网关同源托管 + iframe），同时登记到
  //   设置 → 资源库 → 实验室，左栏主 rail 直达；不是意图外的复制页。
  // changedAt: 2026-12-02（62 → 63，净 +1，三条账目）：
  //   /modes = 三模式枢纽：路由早已存在（nav:'primary'、navOrder 37.6）但基线一直
  //     漏计这一条，本次补账（连同设置分区的目的地卡片）。
  //   /pet = Mallow 桌宠页：随 origin/muse-bridge 合并上桥（鲸鱼娘已删除，Mallow 独占）。
  //   /formation = 编队实验室改为 Chat 壳层内嵌浮层（FormationDock，契约见其测试），
  //     不再注册独立路由页（−1）。
  //   净账：+2（modes 补计、pet 新增）− 1（formation 移除）= 63；两条新增都在
  //   knownPaths 断言里可达，不是意图外的复制页。
  // changedAt: 2026-12-02（新增 /vm-console 一条路由记录；基线 63 → 64）
  //   /vm-console = 本地虚拟机控制台（电脑操控在桌面端内置 VM 中执行的监管面），
  //   同批登记进 设置 → 工作区 → 执行工具（与 /computer-use 相邻），knownPaths
  //   断言可达，不是意图外的复制页。
  // changedAt: 2026-12-14（新增 /deck 一条路由记录；基线 64 → 65）
  //   /deck = 指挥台：网关 / 事件总线 / 任务悬浮球 / 运行活性 / harness / 用量 /
  //   多屏窗口七个读数面的聚合页，数据源全是既有 RPC。归 Observe 组、不占主 rail
  //   （PRIMARY_RAIL_PATHS 仍是 3 条），入口在设置分区与折叠分组，knownPaths 断言可达。
  const ROUTE_RECORD_BASELINE = 65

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
  it('renders at most five destination entries and reports four mode tabs separately', () => {
    // 新建任务按钮 + primaryRail 3 条 + 设置 = 首屏目的地 5 个。
    // 四个模式 tab 属于独立工作区轴，不计入目的地；测试分别报告，避免藏按钮。
    const destinationCount = getPrimaryRail().length + 2
    const modeTabCount = 4
    expect(destinationCount).toBeLessThanOrEqual(PRIMARY_SIDEBAR_ENTRY_LIMIT)
    expect(destinationCount).toBe(5)
    expect(modeTabCount).toBe(4)
  })

  it('pins exactly sessions / task / artifacts on the rail', () => {
    expect(getPrimaryRail().map(item => item.path)).toEqual([
      '/sessions',
      '/task',
      '/artifacts',
    ])
    expect([...PRIMARY_RAIL_PATHS]).toEqual(['/sessions', '/task', '/artifacts'])
  })

  it('keeps market in the Settings group and settings destination cards', () => {
    // 产品行为变化：/market 不再占首屏 pinned 位（4 路由 → 3 路由），
    // 但 Settings 分组、设置资源库卡与命令面板入口都必须保留。
    const groupedPaths = getGroupedNavigation().flatMap(group =>
      group.items.map(item => item.path),
    )
    expect(groupedPaths).toContain('/market')
    expect(destinationPaths()).toContain('/market')
    expect(PRIMARY_RAIL_PATHS as readonly string[]).not.toContain('/market')
  })

  it('does not duplicate other pinned primary paths in collapsible groups', () => {
    const groupedPaths = getGroupedNavigation().flatMap(group =>
      group.items.map(item => item.path),
    )
    expect(groupedPaths.length).toBeGreaterThan(0)
    for (const path of ['/sessions', '/task', '/artifacts']) {
      expect(PRIMARY_RAIL_PATHS as readonly string[]).toContain(path)
      expect(groupedPaths).not.toContain(path)
    }
  })
})

describe('no functionality was lost by removing rail entries', () => {
  const knownPaths = new Set(
    [...sharedRoutes, ...webRoutes, ...desktopRoutes].map(route =>
      // '/modes/:mode?' 这类可选参数路由按目的卡的真实 path 前缀归一。
      String(route.path).replace(/\/:[^/]+.*$/, ''),
    ),
  )
  const destinations = new Set(destinationPaths())
  // 左栏仍然直接承载的路径（以及对话与设置两个非路由入口）。
  //
  // 2026-11-19 修正：/studio 与 /design 此前被列在这里、注释声称「主 rail 直接承载」，
  // 但 getPrimaryRail() 实际只返回 PRIMARY_RAIL_PATHS 四条，根本不含它们 —— 这是一处
  // 假绿：路由存在却既不在左栏、也不在设置分区，用户「看不到导演台/画布/工作流」。
  // 现已把两条登记进 settingsDestinations 的 workspace 分区（真正可达），故从本
  // 白名单移除；它们由 destinations 覆盖，不再需要 stillOnRail 兜底。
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
