import { describe, expect, it } from 'vitest'
import { getGroupedNavigation, type NavGroup } from '@/router/nav'
import {
  buildObserveLinks,
  OBSERVE_CLUSTER_ORDER,
  OBSERVE_DEFAULT_CLUSTER,
  OBSERVE_HUB_PATH,
  observeClusterOf,
} from './observeLinks'

function group(id: NavGroup['id'], paths: string[]): NavGroup {
  return {
    id,
    category: 'governance',
    title: id,
    items: paths.map(path => ({ path, title: path, icon: 'logs' as const })),
  }
}

describe('observeLinks (S3 Observe aggregation)', () => {
  it('aggregates every Observe destination from the real nav registry except the hub', () => {
    const clusters = buildObserveLinks(getGroupedNavigation())
    const paths = clusters.flatMap(cluster => cluster.items.map(item => item.path))

    expect(paths).not.toContain(OBSERVE_HUB_PATH)
    expect(new Set(paths).size).toBe(paths.length)
    expect(paths).toEqual(expect.arrayContaining(['/engine', '/logs', '/team-board']))
    expect(clusters.map(cluster => cluster.id)).toEqual(
      OBSERVE_CLUSTER_ORDER.filter(id => clusters.some(cluster => cluster.id === id)),
    )
    for (const cluster of clusters) {
      expect(cluster.items.length).toBeGreaterThan(0)
      expect(cluster.titleKey).toBe(`deck.observe.clusters.${cluster.id}`)
    }
  })

  it('puts each known Observe path in its declared cluster', () => {
    expect(observeClusterOf('/engine')).toBe('runtime')
    expect(observeClusterOf('/team-board')).toBe('collab')
    expect(observeClusterOf('/evolve')).toBe('growth')
    expect(observeClusterOf('/changelog')).toBe('record')
  })

  it('keeps an unregistered Observe route visible in the default cluster', () => {
    const clusters = buildObserveLinks([group('Observe', ['/deck', '/brand-new-observe'])])
    expect(clusters).toHaveLength(1)
    expect(clusters[0].id).toBe(OBSERVE_DEFAULT_CLUSTER)
    expect(clusters[0].items.map(item => item.path)).toEqual(['/brand-new-observe'])
  })

  it('returns no cluster when the hub is the only Observe item or the group is absent', () => {
    expect(buildObserveLinks([group('Observe', [OBSERVE_HUB_PATH])])).toEqual([])
    expect(buildObserveLinks([group('Operate', ['/terminal'])])).toEqual([])
  })
})
