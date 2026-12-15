import { describe, expect, it } from 'vitest'
import {
  AgentCursorRegistry,
  WorkflowHistory,
  applyCommand,
  flowOrder,
  type CanvasNode,
  type WorkflowState,
} from './canvasWorkflow'

function node(id: string, kind: CanvasNode['kind'] = 'clip'): CanvasNode {
  return { id, kind, x: 0, y: 0, params: {}, revision: 0 }
}

function empty(): WorkflowState {
  return { nodes: {}, edges: {}, revision: 0 }
}

function add(state: WorkflowState, id: string, kind: CanvasNode['kind'] = 'clip'): WorkflowState {
  const result = applyCommand(state, { type: 'node.add', node: node(id, kind) })
  if (!result.ok) throw new Error(result.code)
  return result.state
}

describe('canvasWorkflow commands', () => {
  it('adds nodes and connects a DAG in deterministic topological order', () => {
    let state = empty()
    state = add(state, 'source', 'source')
    state = add(state, 'clip')
    state = add(state, 'caption')
    const connect = (from: string, to: string, id: string) =>
      applyCommand(state, { type: 'edge.connect', edge: { id, from, to, kind: 'flow' } })
    let r = connect('source', 'clip', 'e1')
    expect(r.ok).toBe(true)
    if (!r.ok) return
    state = r.state
    r = connect('clip', 'caption', 'e2')
    expect(r.ok).toBe(true)
    if (!r.ok) return
    state = r.state
    const order = flowOrder(state)
    expect(order.ok).toBe(true)
    if (order.ok) expect(order.order).toEqual(['source', 'clip', 'caption'])
  })

  it('rejects cycles, self edges and duplicate edges', () => {
    let state = empty()
    state = add(state, 'a')
    state = add(state, 'b')
    let r = applyCommand(state, { type: 'edge.connect', edge: { id: 'e1', from: 'a', to: 'b', kind: 'flow' } })
    expect(r.ok).toBe(true)
    if (!r.ok) return
    state = r.state
    const cycle = applyCommand(state, { type: 'edge.connect', edge: { id: 'e2', from: 'b', to: 'a', kind: 'flow' } })
    expect(cycle.ok ? '' : cycle.code).toBe('CYCLE')
    const self = applyCommand(state, { type: 'edge.connect', edge: { id: 'e3', from: 'a', to: 'a', kind: 'flow' } })
    expect(self.ok ? '' : self.code).toBe('EDGE_SELF')
    const dup = applyCommand(state, { type: 'edge.connect', edge: { id: 'e4', from: 'a', to: 'b', kind: 'flow' } })
    expect(dup.ok ? '' : dup.code).toBe('EDGE_DUPLICATE')
  })

  it('refuses to remove a node that still has edges', () => {
    let state = empty()
    state = add(state, 'a')
    state = add(state, 'b')
    const r = applyCommand(state, { type: 'edge.connect', edge: { id: 'e1', from: 'a', to: 'b', kind: 'flow' } })
    expect(r.ok).toBe(true)
    if (!r.ok) return
    state = r.state
    const removed = applyCommand(state, { type: 'node.remove', id: 'a' })
    expect(removed.ok ? '' : removed.code).toBe('NODE_IN_USE')
  })

  it('undo/redo restores snapshots and redo is cleared by a new command', () => {
    const history = new WorkflowHistory(empty())
    expect(history.apply({ type: 'node.add', node: node('a') }).ok).toBe(true)
    expect(history.apply({ type: 'node.move', id: 'a', x: 10, y: 20 }).ok).toBe(true)
    expect(history.state.nodes.a.x).toBe(10)
    expect(history.undo()?.nodes.a.x).toBe(0)
    expect(history.canRedo).toBe(true)
    expect(history.redo()?.nodes.a.x).toBe(10)
    expect(history.undo()?.nodes.a.x).toBe(0)
    expect(history.apply({ type: 'node.setParam', id: 'a', key: 'k', value: 1 }).ok).toBe(true)
    expect(history.canRedo).toBe(false)
  })
})

describe('AgentCursorRegistry', () => {
  it('leases a node to one cursor until TTL expires', () => {
    const registry = new AgentCursorRegistry()
    registry.attach({ id: 'c1', label: 'coder-a', color: '#4C8DFF', x: 0, y: 0 })
    registry.attach({ id: 'c2', label: 'coder-b', color: '#F56600', x: 0, y: 0 })
    expect(registry.acquire('n1', 'c1', 1000, 0).ok).toBe(true)
    const blocked = registry.acquire('n1', 'c2', 1000, 100)
    expect(blocked.ok ? '' : blocked.code).toBe('NODE_LEASED')
    expect(registry.acquire('n1', 'c2', 1000, 1001).ok).toBe(true)
    expect(registry.leaseOwner('n1', 1200)).toBe('c2')
    expect(registry.release('n1', 'c1')).toBe(false)
    expect(registry.release('n1', 'c2')).toBe(true)
  })

  it('detach clears that cursor leases and unknown cursors cannot lease', () => {
    const registry = new AgentCursorRegistry()
    registry.attach({ id: 'c1', label: 'a', color: '#000', x: 0, y: 0 })
    expect(registry.acquire('n1', 'missing', 1000, 0).ok).toBe(false)
    expect(registry.acquire('n1', 'c1', 1000, 0).ok).toBe(true)
    expect(registry.detach('c1')).toBe(true)
    expect(registry.leaseOwner('n1', 1)).toBeNull()
  })
})
