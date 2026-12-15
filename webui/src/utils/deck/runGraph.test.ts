import { describe, expect, it } from 'vitest'
import { RUN_NODE_HEIGHT, RUN_NODE_WIDTH, RUN_PADDING, buildRunGraph } from './runGraph'
import type { RunGraphCard } from './runGraph'

function card(runId: string, parentRunId: string | null = null, badge = 'green'): RunGraphCard {
  return {
    runId,
    parentRunId,
    state: 'running',
    badge,
    kind: 'subagent',
    percent: null,
    step: null,
    stepsTotal: null,
  }
}

describe('buildRunGraph', () => {
  it('lays a parent-child chain out in columns and connects it', () => {
    const model = buildRunGraph([card('root'), card('child', 'root'), card('grandchild', 'child')])

    expect(model.nodes.map(node => [node.id, node.depth, node.row])).toEqual([
      ['root', 0, 0],
      ['child', 1, 0],
      ['grandchild', 2, 0],
    ])
    expect(model.edges.map(edge => edge.id)).toEqual(['root->child', 'child->grandchild'])
    expect(model.orphans).toEqual([])
    expect(model.nodes[0].x).toBe(RUN_PADDING)
    expect(model.nodes[1].x).toBeGreaterThan(model.nodes[0].x + RUN_NODE_WIDTH)
    expect(model.width).toBeGreaterThan(RUN_NODE_WIDTH * 3)
    expect(model.height).toBe(RUN_PADDING * 2 + RUN_NODE_HEIGHT)
  })

  it('stacks siblings in the same column on separate rows', () => {
    const model = buildRunGraph([card('root'), card('a', 'root'), card('b', 'root')])

    expect(model.nodes.map(node => [node.id, node.depth, node.row])).toEqual([
      ['root', 0, 0],
      ['a', 1, 0],
      ['b', 1, 1],
    ])
    expect(model.nodes[2].y).toBeGreaterThan(model.nodes[1].y)
    expect(model.edges).toHaveLength(2)
  })

  it('treats a card whose parent is absent as a root and names it as an orphan', () => {
    const model = buildRunGraph([card('lonely', 'gone-parent')])

    expect(model.nodes).toHaveLength(1)
    expect(model.nodes[0].depth).toBe(0)
    expect(model.edges).toEqual([])
    expect(model.orphans).toEqual(['lonely'])
  })

  it('keeps every card when the parent links form a cycle', () => {
    const model = buildRunGraph([card('a', 'b'), card('b', 'a')])

    expect(model.nodes.map(node => node.id).sort()).toEqual(['a', 'b'])
    // 环被拆成「一条树边 + 一条回边」：两条父子链接都画出来，回边用虚线区分。
    expect(model.edges).toHaveLength(2)
    expect(model.edges.filter(edge => edge.back)).toHaveLength(1)
    expect(model.width).toBeGreaterThan(0)
  })

  it('keeps the first card when the same run id appears twice', () => {
    const model = buildRunGraph([card('dup', null, 'green'), card('dup', null, 'red')])

    expect(model.nodes).toHaveLength(1)
    expect(model.nodes[0].card.badge).toBe('green')
  })

  it('returns an empty model with zero size for no cards', () => {
    const model = buildRunGraph([])

    expect(model.nodes).toEqual([])
    expect(model.edges).toEqual([])
    expect(model.width).toBe(0)
    expect(model.height).toBe(0)
  })

  it('draws each edge from the parent right edge to the child left edge', () => {
    const model = buildRunGraph([card('root'), card('child', 'root')])
    const [edge] = model.edges
    const from = model.nodes[0]
    const to = model.nodes[1]

    expect(edge.path.startsWith(`M ${from.x + from.width} ${from.y + from.height / 2} C `)).toBe(true)
    expect(edge.path.endsWith(`${to.x} ${to.y + to.height / 2}`)).toBe(true)
  })
})
