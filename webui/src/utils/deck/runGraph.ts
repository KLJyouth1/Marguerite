/**
 * 运行状态卡的 DAG 布局（纯函数、零依赖、不读任何外部状态）。
 *
 * 数据源是 `run.liveness.list` 的卡片：`parentRunId` 给出父子关系，一张卡就是图上一个节点。
 *
 * 诚实纪律：
 *   · 父卡不在本批卡片里（台账已裁掉 / 跨会话）时，该卡按根处理并记入 `orphans`，
 *     不凭空补一个父节点；
 *   · 出现环时把环上第一个未访问的卡提升为根，保证每张卡都画得出来；
 *   · 空输入回 `width/height = 0`，由调用方决定是否渲染空态（不画空壳图）。
 */

export interface RunGraphCard {
  runId: string
  parentRunId: string | null
  state: string
  badge: string
  kind: string
  percent: number | null
  step: number | null
  stepsTotal: number | null
}

export interface RunGraphNode {
  id: string
  depth: number
  row: number
  x: number
  y: number
  width: number
  height: number
  card: RunGraphCard
}

export interface RunGraphEdge {
  id: string
  from: string
  to: string
  path: string
  /** 回边：父节点不在更浅的一层（多见于环）。如实画出，但用虚线与树边区分。 */
  back: boolean
}

export interface RunGraphModel {
  nodes: RunGraphNode[]
  edges: RunGraphEdge[]
  width: number
  height: number
  /** 父卡不在本批里的卡（按根处理，如实列出，不补节点）。 */
  orphans: string[]
}

export const RUN_NODE_WIDTH = 188
export const RUN_NODE_HEIGHT = 52
export const RUN_COLUMN_GAP = 48
export const RUN_ROW_GAP = 16
export const RUN_PADDING = 12

/** 把卡片排成 DAG：按父子深度分列、同列按发现顺序排行，父子之间画三次贝塞尔连线。 */
export function buildRunGraph(cards: RunGraphCard[]): RunGraphModel {
  const byId = new Map<string, RunGraphCard>()
  for (const card of cards) {
    if (!card.runId) continue
    if (!byId.has(card.runId)) byId.set(card.runId, card)
  }

  const orphans: string[] = []
  const children = new Map<string, string[]>()
  const roots: string[] = []
  for (const card of byId.values()) {
    const parent = (card.parentRunId ?? '').trim()
    if (!parent) {
      roots.push(card.runId)
      continue
    }
    if (!byId.has(parent)) {
      orphans.push(card.runId)
      roots.push(card.runId)
      continue
    }
    const list = children.get(parent) ?? []
    list.push(card.runId)
    children.set(parent, list)
  }

  const depthOf = new Map<string, number>()
  const order: string[] = []
  const queue: string[] = []

  const visit = (id: string, depth: number): void => {
    if (depthOf.has(id)) return
    depthOf.set(id, depth)
    order.push(id)
    queue.push(id)
  }

  const drain = (): void => {
    while (queue.length > 0) {
      const id = queue.shift() as string
      const depth = depthOf.get(id) ?? 0
      for (const child of children.get(id) ?? []) visit(child, depth + 1)
    }
  }

  for (const id of roots) visit(id, 0)
  drain()
  // 环上的卡永远不会被上面的 BFS 触达：逐个提升为根再排一轮，保证一张不丢。
  for (const card of byId.values()) {
    if (depthOf.has(card.runId)) continue
    visit(card.runId, 0)
    drain()
  }

  const rowCounters = new Map<number, number>()
  const nodes: RunGraphNode[] = []
  for (const id of order) {
    const card = byId.get(id) as RunGraphCard
    const depth = depthOf.get(id) ?? 0
    const row = rowCounters.get(depth) ?? 0
    rowCounters.set(depth, row + 1)
    nodes.push({
      id,
      depth,
      row,
      x: RUN_PADDING + depth * (RUN_NODE_WIDTH + RUN_COLUMN_GAP),
      y: RUN_PADDING + row * (RUN_NODE_HEIGHT + RUN_ROW_GAP),
      width: RUN_NODE_WIDTH,
      height: RUN_NODE_HEIGHT,
      card,
    })
  }

  const nodeById = new Map(nodes.map(node => [node.id, node]))
  const edges: RunGraphEdge[] = []
  for (const node of nodes) {
    const parent = (node.card.parentRunId ?? '').trim()
    const from = parent ? nodeById.get(parent) : undefined
    if (!from) continue
    const back = from.depth >= node.depth
    if (back) {
      // 回边走两个节点相对的上下缘，避免横穿节点内部。
      const parentAbove = from.y <= node.y
      const x1 = from.x + from.width / 2
      const y1 = parentAbove ? from.y + from.height : from.y
      const x2 = node.x + node.width / 2
      const y2 = parentAbove ? node.y : node.y + node.height
      edges.push({
        id: `${from.id}->${node.id}`,
        from: from.id,
        to: node.id,
        path: `M ${x1} ${y1} L ${x2} ${y2}`,
        back: true,
      })
      continue
    }
    const x1 = from.x + from.width
    const y1 = from.y + from.height / 2
    const x2 = node.x
    const y2 = node.y + node.height / 2
    const cx = (x1 + x2) / 2
    edges.push({
      id: `${from.id}->${node.id}`,
      from: from.id,
      to: node.id,
      path: `M ${x1} ${y1} C ${cx} ${y1}, ${cx} ${y2}, ${x2} ${y2}`,
      back: false,
    })
  }

  const maxDepth = nodes.reduce((max, node) => Math.max(max, node.depth), 0)
  const maxRows = nodes.reduce((max, node) => Math.max(max, node.row + 1), 0)
  const width = nodes.length > 0
    ? RUN_PADDING * 2 + (maxDepth + 1) * RUN_NODE_WIDTH + maxDepth * RUN_COLUMN_GAP
    : 0
  const height = nodes.length > 0
    ? RUN_PADDING * 2 + maxRows * RUN_NODE_HEIGHT + Math.max(0, maxRows - 1) * RUN_ROW_GAP
    : 0

  return { nodes, edges, width, height, orphans }
}
