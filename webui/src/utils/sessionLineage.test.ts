import { describe, it, expect } from 'vitest'

import { buildSessionLineage } from './sessionLineage'

/**
 * 契约测试（PRD §3.2，P2）：脉络图只承认**真实存在**的 fork 血缘。
 * `parentSessionKey` 只有 pyengine 网关下发；字段缺失的会话绝不参与，
 * 没有任何血缘时 edges 为空、上层整体隐藏图（字段缺失即不显示）。
 */

interface Row {
  key: string
  title: string
  updatedAt?: number
  parentSessionKey?: string
}

function row(key: string, overrides: Partial<Row> = {}): Row {
  return { key, title: `会话 ${key}`, updatedAt: 100, ...overrides }
}

describe('buildSessionLineage — 会话脉络 DAG 契约', () => {
  it('omits sessions without lineage fields entirely (honest degradation)', () => {
    const model = buildSessionLineage([
      row('a', { updatedAt: 3 }),
      row('b', { updatedAt: 2 }),
    ])
    expect(model.nodes).toHaveLength(0)
    expect(model.edges).toHaveLength(0)
    expect(model.rows).toHaveLength(0)
  })

  it('builds a fork edge only when the parent row really exists', () => {
    const model = buildSessionLineage([
      row('parent', { updatedAt: 10 }),
      row('child', { parentSessionKey: 'parent', updatedAt: 20 }),
      row('orphan', { parentSessionKey: 'ghost-parent', updatedAt: 30 }),
    ])
    expect(model.edges).toEqual([{ from: 'parent', to: 'child' }])
    expect(model.nodes.map(node => node.key).sort()).toEqual(['child', 'parent'])
    expect(model.nodes.find(node => node.key === 'child')?.depth).toBe(1)
    expect(model.nodes.find(node => node.key === 'parent')?.depth).toBe(0)
  })

  it('ignores self-references and blank keys', () => {
    const model = buildSessionLineage([
      row('self', { parentSessionKey: 'self' }),
      row('  ', { parentSessionKey: 'self' }),
    ])
    expect(model.edges).toHaveLength(0)
    expect(model.nodes).toHaveLength(0)
  })

  it('renders parent before children, siblings newest-first', () => {
    const model = buildSessionLineage([
      row('root', { updatedAt: 1 }),
      row('old-kid', { parentSessionKey: 'root', updatedAt: 5 }),
      row('new-kid', { parentSessionKey: 'root', updatedAt: 9 }),
    ])
    expect(model.rows.map(node => node.key)).toEqual(['root', 'new-kid', 'old-kid'])
  })

  it('breaks a lineage cycle at its oldest member instead of hanging', () => {
    const model = buildSessionLineage([
      row('a', { parentSessionKey: 'b', updatedAt: 10 }),
      row('b', { parentSessionKey: 'a', updatedAt: 5 }),
    ])
    // 环在最早更新的 b 处断开：b 成根，a 仍通过有效边挂在 b 下。
    expect(model.edges).toEqual([{ from: 'b', to: 'a' }])
    expect(model.rows.map(node => node.key)).toEqual(['b', 'a'])
    expect(model.nodes.find(node => node.key === 'a')?.depth).toBe(1)
  })

  it('keeps a deep chain well-ordered and depth-accurate', () => {
    const model = buildSessionLineage([
      row('l0'),
      row('l1', { parentSessionKey: 'l0' }),
      row('l2', { parentSessionKey: 'l1' }),
      row('l3', { parentSessionKey: 'l2' }),
    ])
    expect(model.rows.map(node => node.key)).toEqual(['l0', 'l1', 'l2', 'l3'])
    expect(model.rows.map(node => node.depth)).toEqual([0, 1, 2, 3])
    expect(model.edges).toHaveLength(3)
  })
})
