/**
 * 会话脉络图数据模型（PRD §3.2，P2）：把会话行按 fork 血缘组织成 DAG。
 *
 * 三域归属：本模块是**纯函数**，不持有任何状态；输入是工作区共享的会话
 * 列表（`SessionItem[]` 的投影），输出是一次性的视图模型。绝不把脉络
 * 写进全局 store —— 它只是列表的衍生视图，随列表刷新整体重建。
 *
 * 诚实边界（PRD §7 P0 实测）：`parentSessionKey` 只有 pyengine 网关下发，
 * Rust 托管的会话没有该字段。字段缺失的会话**不参与**脉络图 —— 绝不
 * 凭空画边。没有任何真实血缘时 `edges` 为空，上层据此整体隐藏图。
 */

/** 会话行的最小投影：`SessionItem` 与测试夹具都满足这个形状。 */
export interface SessionLineageInput {
  key: string
  title: string
  updatedAt?: number | null
  /** 分叉来源会话键；空串/缺省 = 非分叉，或该引擎不下发。 */
  parentSessionKey?: string | null
}

/** 一条 fork 边：from = 来源（父），to = 分叉出的子会话。 */
export interface SessionLineageEdge {
  from: string
  to: string
}

/** 脉络图节点：depth 是到根的边数（根为 0），用于渲染缩进。 */
export interface SessionLineageNode {
  key: string
  title: string
  updatedAt: number
  depth: number
  /** 有效父节点键（在图内）；null = 根。 */
  parentKey: string | null
}

export interface SessionLineageModel {
  nodes: SessionLineageNode[]
  edges: SessionLineageEdge[]
  /** 渲染序（先根后子、同级按 updatedAt 倒序）的展平行，供缩进列表 v-for。 */
  rows: SessionLineageNode[]
}

/** 防御上限：血缘链再深也按 32 截断，坏数据不能把渲染拖死。 */
const MAX_LINEAGE_DEPTH = 32

function normalizedKey(value: unknown): string {
  return typeof value === 'string' ? value.trim() : ''
}

function normalizedTitle(value: unknown, fallback: string): string {
  return typeof value === 'string' && value.trim() ? value.trim() : fallback
}

/**
 * 构建会话脉络 DAG。只有「父行真实存在」的 fork 才成边；自引用与
 * 成环的血缘会被在环上最早更新的节点处断开（该节点按根渲染），
 * 保证输出永远是可渲染的森林。
 */
export function buildSessionLineage(items: readonly SessionLineageInput[]): SessionLineageModel {
  const byKey = new Map<string, SessionLineageInput>()
  for (const item of items) {
    const key = normalizedKey(item?.key)
    if (key) byKey.set(key, item)
  }

  // 候选父边：父行必须真实存在，自引用不算。
  const parentOf = new Map<string, string>()
  for (const [key, item] of byKey) {
    const parent = normalizedKey(item.parentSessionKey)
    if (parent && parent !== key && byKey.has(parent)) parentOf.set(key, parent)
  }

  // 只有真实参与血缘的会话才进图：有自己的父，或是别人的父。
  const participating = new Set<string>()
  for (const [child, parent] of parentOf) {
    participating.add(child)
    participating.add(parent)
  }

  // 成环的血缘在环上 updatedAt 最早（最老）的节点处断开：该节点按根
  // 渲染。环上其余节点保持原有父边，图退化为森林但信息不丢。
  for (const start of participating) {
    const seen = new Set<string>([start])
    let current = parentOf.get(start)
    while (current && !seen.has(current)) {
      seen.add(current)
      current = parentOf.get(current)
    }
    if (current === start) {
      let cycleBreak = start
      let cycleTime = byKey.get(start)?.updatedAt ?? 0
      for (const key of seen) {
        if (!parentOf.has(key)) continue
        const time = byKey.get(key)?.updatedAt ?? 0
        if (time < cycleTime) {
          cycleTime = time
          cycleBreak = key
        }
      }
      parentOf.delete(cycleBreak)
    }
  }

  const childrenOf = new Map<string, string[]>()
  const roots: string[] = []
  for (const key of participating) {
    const parent = parentOf.get(key)
    if (!parent) {
      roots.push(key)
      continue
    }
    const bucket = childrenOf.get(parent)
    if (bucket) bucket.push(key)
    else childrenOf.set(parent, [key])
  }

  const byUpdatedDesc = (a: string, b: string): number =>
    (byKey.get(b)?.updatedAt ?? 0) - (byKey.get(a)?.updatedAt ?? 0)
  roots.sort(byUpdatedDesc)
  for (const bucket of childrenOf.values()) bucket.sort(byUpdatedDesc)

  const nodes = new Map<string, SessionLineageNode>()
  const edges: SessionLineageEdge[] = []
  const rows: SessionLineageNode[] = []

  // 迭代 DFS（显式栈），深度超上限的分支按叶截断 —— 坏数据止步于此。
  const stack: Array<{ key: string; depth: number; parentKey: string | null }> = roots
    .reverse()
    .map(key => ({ key, depth: 0, parentKey: null }))
  while (stack.length > 0) {
    const frame = stack.pop()
    if (!frame) break
    const item = byKey.get(frame.key)
    if (!item || nodes.has(frame.key)) continue
    const node: SessionLineageNode = {
      key: frame.key,
      title: normalizedTitle(item.title, frame.key),
      updatedAt: item.updatedAt ?? 0,
      depth: Math.min(frame.depth, MAX_LINEAGE_DEPTH),
      parentKey: frame.parentKey,
    }
    nodes.set(node.key, node)
    rows.push(node)
    if (frame.parentKey) edges.push({ from: frame.parentKey, to: node.key })
    const children = childrenOf.get(node.key) ?? []
    for (let i = children.length - 1; i >= 0; i -= 1) {
      const child = children[i]
      if (child === undefined) continue
      stack.push({ key: child, depth: node.depth + 1, parentKey: node.key })
    }
  }

  return { nodes: [...nodes.values()], edges, rows }
}
