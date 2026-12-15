/**
 * 无限画布的命令引擎（纯函数，无 Vue / 无网络）。
 *
 * 设计目标对齐 Editroom 的「Agent 改时间线」：命令可逆、可审计、同一节点有写租约，
 * 多个 Agent 各自带 cursorId 并行，但冲突显式返回而不是静默覆盖。
 */
export type NodeKind =
  | 'source'
  | 'clip'
  | 'caption'
  | 'grade'
  | 'transition'
  | 'audio'
  | 'export'
  | 'group'

export type JsonValue = null | boolean | number | string | JsonValue[] | { [key: string]: JsonValue }

export interface CanvasNode {
  id: string
  kind: NodeKind
  x: number
  y: number
  params: Record<string, JsonValue>
  revision: number
  cursorId?: string
}

export interface CanvasEdge {
  id: string
  from: string
  to: string
  kind: 'flow' | 'reference'
}

export interface WorkflowState {
  nodes: Record<string, CanvasNode>
  edges: Record<string, CanvasEdge>
  revision: number
}

export type CanvasCommand =
  | { type: 'node.add'; node: CanvasNode; cursorId?: string }
  | { type: 'node.remove'; id: string; cursorId?: string }
  | { type: 'node.move'; id: string; x: number; y: number; cursorId?: string }
  | { type: 'node.setParam'; id: string; key: string; value: JsonValue; cursorId?: string }
  | { type: 'edge.connect'; edge: CanvasEdge; cursorId?: string }
  | { type: 'edge.disconnect'; id: string; cursorId?: string }

export type CommandResult =
  | { ok: true; state: WorkflowState; inverse: CanvasCommand }
  | { ok: false; code: string; message: string }

const FLOW = 'flow' as const

function clone(state: WorkflowState): WorkflowState {
  const nodes: Record<string, CanvasNode> = {}
  for (const [id, node] of Object.entries(state.nodes)) {
    nodes[id] = { ...node, params: { ...node.params } }
  }
  const edges: Record<string, CanvasEdge> = {}
  for (const [id, edge] of Object.entries(state.edges)) edges[id] = { ...edge }
  return { nodes, edges, revision: state.revision }
}

function fail(code: string, message: string): CommandResult {
  return { ok: false, code, message }
}

/** 只沿 flow 边判环；reference 边是审美引用，不参与执行拓扑。 */
export function flowOrder(state: WorkflowState): { ok: true; order: string[] } | { ok: false; code: string; message: string } {
  const indegree = new Map<string, number>()
  const adjacency = new Map<string, string[]>()
  for (const id of Object.keys(state.nodes)) {
    indegree.set(id, 0)
    adjacency.set(id, [])
  }
  for (const edge of Object.values(state.edges)) {
    if (edge.kind !== FLOW) continue
    if (!state.nodes[edge.from] || !state.nodes[edge.to]) {
      return { ok: false, code: 'EDGE_DANGLING', message: `边 ${edge.id} 指向不存在的节点` }
    }
    adjacency.get(edge.from)!.push(edge.to)
    indegree.set(edge.to, (indegree.get(edge.to) ?? 0) + 1)
  }
  const queue = [...indegree.entries()].filter(([, n]) => n === 0).map(([id]) => id).sort()
  const order: string[] = []
  while (queue.length > 0) {
    const id = queue.shift()!
    order.push(id)
    for (const next of adjacency.get(id) ?? []) {
      const n = (indegree.get(next) ?? 0) - 1
      indegree.set(next, n)
      if (n === 0) {
        queue.push(next)
        queue.sort()
      }
    }
  }
  if (order.length !== Object.keys(state.nodes).length) {
    return { ok: false, code: 'CYCLE', message: '画布存在环，无法生成执行顺序' }
  }
  return { ok: true, order }
}

function wouldCreateCycle(state: WorkflowState, from: string, to: string): boolean {
  // 加入 from→to 后是否已有 to→…→from 的通路
  const adjacency = new Map<string, string[]>()
  for (const edge of Object.values(state.edges)) {
    if (edge.kind !== FLOW) continue
    if (!adjacency.has(edge.from)) adjacency.set(edge.from, [])
    adjacency.get(edge.from)!.push(edge.to)
  }
  if (!adjacency.has(from)) adjacency.set(from, [])
  adjacency.get(from)!.push(to)
  const stack = [to]
  const seen = new Set<string>()
  while (stack.length > 0) {
    const current = stack.pop()!
    if (current === from) return true
    if (seen.has(current)) continue
    seen.add(current)
    stack.push(...(adjacency.get(current) ?? []))
  }
  return false
}

export function applyCommand(state: WorkflowState, command: CanvasCommand): CommandResult {
  const next = clone(state)
  switch (command.type) {
    case 'node.add': {
      if (next.nodes[command.node.id]) {
        return fail('NODE_EXISTS', `节点 ${command.node.id} 已存在`)
      }
      if (!command.node.id.trim()) return fail('INVALID_NODE', '节点 id 不能为空')
      next.nodes[command.node.id] = {
        ...command.node,
        params: { ...command.node.params },
        revision: 0,
        cursorId: command.cursorId ?? command.node.cursorId,
      }
      next.revision += 1
      return {
        ok: true,
        state: next,
        inverse: { type: 'node.remove', id: command.node.id, cursorId: command.cursorId },
      }
    }
    case 'node.remove': {
      const node = next.nodes[command.id]
      if (!node) return fail('NODE_NOT_FOUND', `节点 ${command.id} 不存在`)
      for (const edge of Object.values(next.edges)) {
        if (edge.from === command.id || edge.to === command.id) {
          return fail('NODE_IN_USE', `节点 ${command.id} 仍有边连接，先断开边`)
        }
      }
      delete next.nodes[command.id]
      next.revision += 1
      return {
        ok: true,
        state: next,
        inverse: { type: 'node.add', node: { ...node, params: { ...node.params } }, cursorId: command.cursorId },
      }
    }
    case 'node.move': {
      const node = next.nodes[command.id]
      if (!node) return fail('NODE_NOT_FOUND', `节点 ${command.id} 不存在`)
      const previous = { x: node.x, y: node.y }
      node.x = command.x
      node.y = command.y
      node.revision += 1
      node.cursorId = command.cursorId ?? node.cursorId
      next.revision += 1
      return {
        ok: true,
        state: next,
        inverse: { type: 'node.move', id: command.id, x: previous.x, y: previous.y, cursorId: command.cursorId },
      }
    }
    case 'node.setParam': {
      const node = next.nodes[command.id]
      if (!node) return fail('NODE_NOT_FOUND', `节点 ${command.id} 不存在`)
      const had = Object.prototype.hasOwnProperty.call(node.params, command.key)
      const previous = node.params[command.key]
      node.params[command.key] = command.value
      node.revision += 1
      node.cursorId = command.cursorId ?? node.cursorId
      next.revision += 1
      const inverse: CanvasCommand = had
        ? { type: 'node.setParam', id: command.id, key: command.key, value: previous, cursorId: command.cursorId }
        : { type: 'node.setParam', id: command.id, key: command.key, value: null, cursorId: command.cursorId }
      return { ok: true, state: next, inverse: had ? inverse : { ...inverse, value: null } }
    }
    case 'edge.connect': {
      const { edge } = command
      if (next.edges[edge.id]) return fail('EDGE_EXISTS', `边 ${edge.id} 已存在`)
      if (!next.nodes[edge.from] || !next.nodes[edge.to]) {
        return fail('EDGE_DANGLING', '边的端点必须已存在')
      }
      if (edge.from === edge.to) return fail('EDGE_SELF', '不允许自连边')
      for (const existing of Object.values(next.edges)) {
        if (existing.from === edge.from && existing.to === edge.to && existing.kind === edge.kind) {
          return fail('EDGE_DUPLICATE', '同方向同类型的边已存在')
        }
      }
      if (edge.kind === FLOW && wouldCreateCycle(next, edge.from, edge.to)) {
        return fail('CYCLE', '该 flow 边会形成环')
      }
      next.edges[edge.id] = { ...edge }
      next.revision += 1
      return {
        ok: true,
        state: next,
        inverse: { type: 'edge.disconnect', id: edge.id, cursorId: command.cursorId },
      }
    }
    case 'edge.disconnect': {
      const edge = next.edges[command.id]
      if (!edge) return fail('EDGE_NOT_FOUND', `边 ${command.id} 不存在`)
      delete next.edges[command.id]
      next.revision += 1
      return {
        ok: true,
        state: next,
        inverse: { type: 'edge.connect', edge: { ...edge }, cursorId: command.cursorId },
      }
    }
    default: {
      const exhaustive: never = command
      return fail('UNKNOWN_COMMAND', String(exhaustive))
    }
  }
}

export class WorkflowHistory {
  private readonly states: WorkflowState[] = []
  private readonly inverses: CanvasCommand[] = []
  private index = 0

  constructor(initial: WorkflowState) {
    this.states.push(clone(initial))
  }

  get state(): WorkflowState {
    return this.states[this.index]
  }

  get canUndo(): boolean {
    return this.index > 0
  }

  get canRedo(): boolean {
    return this.index < this.states.length - 1
  }

  apply(command: CanvasCommand): CommandResult {
    const result = applyCommand(this.state, command)
    if (!result.ok) return result
    this.states.splice(this.index + 1)
    this.inverses.splice(this.index)
    this.states.push(result.state)
    this.inverses.push(result.inverse)
    this.index += 1
    return result
  }

  undo(): WorkflowState | null {
    if (!this.canUndo) return null
    const inverse = this.inverses[this.index - 1]
    const previous = this.states[this.index - 1]
    // 反向命令只用于校验可逆性；状态直接回到快照，避免反向命令的 revision 细节。
    const check = applyCommand(previous, inverse)
    if (!check.ok) return null
    this.index -= 1
    return this.state
  }

  redo(): WorkflowState | null {
    if (!this.canRedo) return null
    this.index += 1
    return this.state
  }
}

export interface AgentCursor {
  id: string
  label: string
  color: string
  x: number
  y: number
  nodeId?: string
}

interface NodeLease {
  cursorId: string
  expiresAt: number
}

/** 节点写租约 + 逻辑光标；TTL 用注入的 now，测试可确定。 */
export class AgentCursorRegistry {
  private readonly cursors = new Map<string, AgentCursor>()
  private readonly leases = new Map<string, NodeLease>()

  attach(cursor: AgentCursor): void {
    if (this.cursors.has(cursor.id)) throw new Error(`cursor ${cursor.id} already attached`)
    this.cursors.set(cursor.id, { ...cursor })
  }

  detach(cursorId: string): boolean {
    const removed = this.cursors.delete(cursorId)
    for (const [nodeId, lease] of this.leases) {
      if (lease.cursorId === cursorId) this.leases.delete(nodeId)
    }
    return removed
  }

  move(cursorId: string, x: number, y: number, nodeId?: string): boolean {
    const cursor = this.cursors.get(cursorId)
    if (!cursor) return false
    cursor.x = x
    cursor.y = y
    cursor.nodeId = nodeId
    return true
  }

  list(): AgentCursor[] {
    return [...this.cursors.values()].map(cursor => ({ ...cursor }))
  }

  acquire(nodeId: string, cursorId: string, ttlMs: number, now: number): { ok: true } | { ok: false; code: string; owner?: string } {
    if (!this.cursors.has(cursorId)) return { ok: false, code: 'CURSOR_UNKNOWN' }
    const current = this.leases.get(nodeId)
    if (current && current.expiresAt > now && current.cursorId !== cursorId) {
      return { ok: false, code: 'NODE_LEASED', owner: current.cursorId }
    }
    this.leases.set(nodeId, { cursorId, expiresAt: now + Math.max(0, ttlMs) })
    return { ok: true }
  }

  release(nodeId: string, cursorId: string): boolean {
    const current = this.leases.get(nodeId)
    if (!current || current.cursorId !== cursorId) return false
    this.leases.delete(nodeId)
    return true
  }

  leaseOwner(nodeId: string, now: number): string | null {
    const lease = this.leases.get(nodeId)
    if (!lease || lease.expiresAt <= now) return null
    return lease.cursorId
  }
}
