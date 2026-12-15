import { describe, expect, it } from 'vitest'
import {
  TOPOLOGY_GAP_X,
  TOPOLOGY_GROUP_HEIGHT,
  TOPOLOGY_GROUP_WIDTH,
  TOPOLOGY_HUB_HEIGHT,
  TOPOLOGY_HUB_WIDTH,
  TOPOLOGY_PADDING,
  buildTopology,
} from './topology'
import type { TopologyGroup } from './topology'

const hub: TopologyGroup = { id: 'gateway', label: 'Gateway', detail: 'rust 0.2.25', status: 'ok' }

function group(id: string, status: TopologyGroup['status'] = 'ok'): TopologyGroup {
  return { id, label: id, detail: `${id} detail`, status }
}

describe('buildTopology', () => {
  it('places the hub on the left and stacks groups on the right', () => {
    const model = buildTopology(hub, [group('sidecar'), group('models'), group('mcp')])

    expect(model.nodes.map(node => node.id)).toEqual(['gateway', 'sidecar', 'models', 'mcp'])
    expect(model.nodes[0].kind).toBe('hub')
    expect(model.nodes[0].x).toBe(TOPOLOGY_PADDING)
    expect(model.nodes[1].x).toBe(TOPOLOGY_PADDING + TOPOLOGY_HUB_WIDTH + TOPOLOGY_GAP_X)
    expect(model.nodes[2].y).toBeGreaterThan(model.nodes[1].y)
    expect(model.nodes[1].width).toBe(TOPOLOGY_GROUP_WIDTH)
    expect(model.nodes[0].height).toBe(TOPOLOGY_HUB_HEIGHT)
  })

  it('centres the hub against the group block', () => {
    const model = buildTopology(hub, [group('a'), group('b'), group('c')])
    const hubNode = model.nodes[0]
    const first = model.nodes[1]
    const last = model.nodes[3]

    expect(hubNode.y).toBeGreaterThan(first.y)
    expect(hubNode.y + hubNode.height).toBeLessThan(last.y + TOPOLOGY_GROUP_HEIGHT)
  })

  it('draws exactly one edge per group, from the hub to that group', () => {
    const model = buildTopology(hub, [group('sidecar'), group('mcp')])

    expect(model.edges.map(edge => edge.id)).toEqual(['gateway->sidecar', 'gateway->mcp'])
    const hubNode = model.nodes[0]
    expect(model.edges[0].path.startsWith(`M ${hubNode.x + TOPOLOGY_HUB_WIDTH} `)).toBe(true)
  })

  it('keeps the hub alone when there are no groups', () => {
    const model = buildTopology(hub, [])

    expect(model.nodes).toHaveLength(1)
    expect(model.edges).toEqual([])
    expect(model.width).toBe(TOPOLOGY_PADDING * 2 + TOPOLOGY_HUB_WIDTH)
    expect(model.height).toBe(TOPOLOGY_PADDING * 2 + TOPOLOGY_HUB_HEIGHT)
  })

  it('carries each group status through to its node', () => {
    const model = buildTopology(hub, [group('a', 'danger'), group('b', 'unknown')])

    expect(model.nodes[1].status).toBe('danger')
    expect(model.nodes[2].status).toBe('unknown')
  })
})
