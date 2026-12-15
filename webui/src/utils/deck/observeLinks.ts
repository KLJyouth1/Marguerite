/**
 * Observe 聚合（S3）：把导航注册表里 `Observe` 组的既有页面按用途聚成四簇，
 * 供指挥台（/deck）渲染成可直达的入口卡片。
 *
 * 单一真源纪律：入口清单不在这里另抄一份路由表 —— 调用方传入
 * `getGroupedNavigation()` 的结果，本函数只做「去掉指挥台自身 + 分簇」。
 * 新增的 Observe 路由即使没登记簇，也会落进默认簇（runtime），绝不静默丢弃。
 */
import type { NavGroup } from '@/router/nav'
import type { IconName } from '@/utils/icons'

export type ObserveClusterId = 'runtime' | 'collab' | 'growth' | 'record'

export interface ObserveLink {
  path: string
  title: string
  icon: IconName
  cluster: ObserveClusterId
}

export interface ObserveCluster {
  id: ObserveClusterId
  titleKey: string
  items: ObserveLink[]
}

/** 指挥台自身的路由：作为聚合宿主，不再把自己列为入口。 */
export const OBSERVE_HUB_PATH = '/deck'

/** 未登记簇的新 Observe 路由落进默认簇，保证「新增即出现」。 */
export const OBSERVE_DEFAULT_CLUSTER: ObserveClusterId = 'runtime'

const CLUSTER_OF_PATH: Record<string, ObserveClusterId> = {
  '/engine': 'runtime',
  '/logs': 'runtime',
  '/ops': 'runtime',
  '/mcp': 'runtime',
  '/harness': 'runtime',
  '/team-board': 'collab',
  '/tactics': 'collab',
  '/evolve': 'growth',
  '/brain': 'growth',
  '/changelog': 'record',
}

export const OBSERVE_CLUSTER_ORDER: readonly ObserveClusterId[] = [
  'runtime',
  'collab',
  'growth',
  'record',
]

export const OBSERVE_CLUSTER_TITLE_KEYS: Record<ObserveClusterId, string> = {
  runtime: 'deck.observe.clusters.runtime',
  collab: 'deck.observe.clusters.collab',
  growth: 'deck.observe.clusters.growth',
  record: 'deck.observe.clusters.record',
}

export function observeClusterOf(path: string): ObserveClusterId {
  return CLUSTER_OF_PATH[path] ?? OBSERVE_DEFAULT_CLUSTER
}

/**
 * 从导航分组结果构建 Observe 入口簇。
 * 返回只含非空簇的有序数组；没有 Observe 组时返回空数组（调用方据此决定是否渲染空态）。
 */
export function buildObserveLinks(groups: readonly NavGroup[]): ObserveCluster[] {
  const observe = groups.find(group => group.id === 'Observe')
  if (!observe) return []
  const buckets: Record<ObserveClusterId, ObserveLink[]> = {
    runtime: [],
    collab: [],
    growth: [],
    record: [],
  }
  const seen = new Set<string>()
  for (const item of observe.items) {
    if (item.path === OBSERVE_HUB_PATH) continue
    if (seen.has(item.path)) continue
    seen.add(item.path)
    const cluster = observeClusterOf(item.path)
    buckets[cluster].push({ path: item.path, title: item.title, icon: item.icon, cluster })
  }
  return OBSERVE_CLUSTER_ORDER
    .filter(id => buckets[id].length > 0)
    .map(id => ({ id, titleKey: OBSERVE_CLUSTER_TITLE_KEYS[id], items: buckets[id] }))
}
