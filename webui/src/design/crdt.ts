/**
 * 设计稿的 CRDT 副本。
 *
 * # 为什么是「op 集合 + 确定性物化」而不是「CRDT 对象逐条 apply」
 *
 * 服务端只追加 op（`ops.jsonl`）。客户端把收到的 op 放进一个**按 op id 去重**的集合，
 * 然后每次变化都重新物化：先按 `(clock, actor, id)` 全序排序，再线性回放。
 *
 * 这样做的好处是收敛性可以一句话证明：**物化结果只取决于 op 集合，与到达顺序无关**
 * （排序是集合上的纯函数）。坏处是每次变化 O(n log n) —— 设计稿级别的 op 量
 * （几千条）实测在 1ms 量级，换来的是"不需要为每种 op 写一遍逆操作合并"的正确性。
 *
 * 字段级 LWW：每个 `(图层, 字段)` 一个 `(clock, actor)` 时间戳，并发改同一字段时
 * 大者赢、平局按 actor 字典序 —— 所有副本一致。
 *
 * 文本内容**不走 LWW**：见 `textCrdt` 段落（字符级 RGA），否则两人同时输入会静默丢字。
 */

import {
  DEFAULT_TOKENS,
  emptyLayer,
  type ArtboardRecord,
  type DesignOp,
  type DesignTokens,
  type LayerRecord,
  type MaterializedDoc,
  type MaterializedLayer,
} from './types'

export interface Stamp {
  clock: number
  actor: string
}

function stampOf(op: DesignOp): Stamp {
  return { clock: op.clock, actor: op.actor }
}

/** `(clock, actor)` 全序：clock 大者赢，平局 actor 字典序大者赢。 */
export function compareStamp(a: Stamp, b: Stamp): number {
  if (a.clock !== b.clock) return a.clock - b.clock
  return a.actor < b.actor ? -1 : a.actor > b.actor ? 1 : 0
}

/** op 的规范顺序：先 clock，再 actor，最后 id（保证全序唯一）。 */
export function compareOps(a: DesignOp, b: DesignOp): number {
  const byStamp = compareStamp(stampOf(a), stampOf(b))
  if (byStamp !== 0) return byStamp
  return a.id < b.id ? -1 : a.id > b.id ? 1 : 0
}

interface FieldEntry {
  value: unknown
  stamp: Stamp
}

interface CharEntry {
  ch: string
  after: string | null
  seq: number
  actor: string
  deleted: boolean
  delStamp: Stamp
}

const NO_STAMP: Stamp = { clock: -1, actor: '' }

export type TextState = Map<string, CharEntry>

/** 字符级 RGA 物化：返回正文与「和正文一一对应的字符 id」。 */
export function materializeText(chars: TextState | undefined): { text: string; ids: string[] } {
  if (!chars || chars.size === 0) return { text: '', ids: [] }
  const children = new Map<string | null, string[]>()
  for (const [id, entry] of chars) {
    const bucket = children.get(entry.after)
    if (bucket) bucket.push(id)
    else children.set(entry.after, [id])
  }
  // 同一前驱下的并发插入按 (clock, actor) 降序 —— 与 Python 侧逐字一致。
  for (const bucket of children.values()) {
    bucket.sort((left, right) => {
      const a = chars.get(left)!
      const b = chars.get(right)!
      if (a.seq !== b.seq) return b.seq - a.seq
      if (a.actor !== b.actor) return a.actor < b.actor ? 1 : -1
      return right < left ? 1 : right > left ? -1 : 0
    })
  }
  const outText: string[] = []
  const outIds: string[] = []
  const walk = (parent: string | null): void => {
    for (const id of children.get(parent) ?? []) {
      const entry = chars.get(id)!
      if (!entry.deleted) {
        outText.push(entry.ch)
        outIds.push(id)
      }
      walk(id)
    }
  }
  walk(null)
  return { text: outText.join(''), ids: outIds }
}

export class CrdtDoc {
  private readonly ops = new Map<string, DesignOp>()
  private cache: MaterializedDoc | null = null
  /** 本次副本见过的最小 actor 时钟推进；本地写用它算乐观 clock。 */
  private lamport = 0

  get size(): number {
    return this.ops.size
  }

  getLamport(): number {
    return this.lamport
  }

  /** 应用一批 op。返回是否真的有新增（用来决定是否重绘）。 */
  applyBatch(incoming: readonly DesignOp[]): boolean {
    let changed = false
    for (const op of incoming) {
      if (!op || typeof op.id !== 'string') continue
      const existing = this.ops.get(op.id)
      // 幂等：同 id 同 clock 直接跳过；同 id 但服务端给了更高的 clock（本地乐观 op 的回执）
      // 就替换成权威版本 —— 物化是纯函数，替换后自动收敛。
      if (existing && existing.clock === op.clock) continue
      this.ops.set(op.id, op)
      if (op.clock > this.lamport) this.lamport = op.clock
      changed = true
    }
    if (changed) this.cache = null
    return changed
  }

  has(id: string): boolean {
    return this.ops.has(id)
  }

  /**
   * 撤回本地乐观 op（服务端明确拒绝时用）。
   *
   * 只删本地副本里的 op 集合并让物化缓存失效 —— 物化是纯函数，删完重算就等于
   * "这条 op 从没发生过"。已确认的 op 不能被删：调用方只传未确认/被拒批次。
   */
  removeBatch(ids: readonly string[]): boolean {
    let changed = false
    for (const id of ids) {
      if (this.ops.delete(id)) changed = true
    }
    if (changed) this.cache = null
    return changed
  }

  allOps(): DesignOp[] {
    return [...this.ops.values()].sort(compareOps)
  }

  /** 本地下一个乐观 clock（服务端会重新分配，这里只影响本地即时观感）。 */
  nextClock(): number {
    this.lamport += 1
    return this.lamport
  }

  materialize(): MaterializedDoc {
    if (this.cache) return this.cache
    const sorted = this.allOps()

    const fields = new Map<string, Map<string, FieldEntry>>()
    const present = new Map<string, { value: boolean; stamp: Stamp }>()
    const artboardFields = new Map<string, Map<string, FieldEntry>>()
    const tokenFields = new Map<string, FieldEntry>()
    const charSets = new Map<string, TextState>()

    const writeField = (target: Map<string, FieldEntry>, path: string, value: unknown, stamp: Stamp) => {
      const current = target.get(path)
      if (!current || compareStamp(stamp, current.stamp) > 0) target.set(path, { value, stamp })
    }

    for (const op of sorted) {
      switch (op.k) {
        case 'ins': {
          const layer = op.layer
          const target = new Map<string, FieldEntry>()
          for (const [key, value] of Object.entries(layer)) {
            target.set(key, { value, stamp: stampOf(op) })
          }
          fields.set(layer.id, target)
          const current = present.get(layer.id)
          if (!current || compareStamp(stampOf(op), current.stamp) > 0) {
            present.set(layer.id, { value: true, stamp: stampOf(op) })
          }
          break
        }
        case 'del': {
          const current = present.get(op.lid)
          if (!current || compareStamp(stampOf(op), current.stamp) > 0) {
            present.set(op.lid, { value: false, stamp: stampOf(op) })
          }
          break
        }
        case 'set': {
          const target = fields.get(op.lid)
          if (target) writeField(target, op.path, op.value, stampOf(op))
          break
        }
        case 'mv': {
          const target = fields.get(op.lid)
          if (target) {
            writeField(target, 'parent', op.parent, stampOf(op))
            writeField(target, 'order', op.order, stampOf(op))
          }
          break
        }
        case 'ab': {
          const target = artboardFields.get(op.aid) ?? new Map<string, FieldEntry>()
          writeField(target, op.path, op.value, stampOf(op))
          artboardFields.set(op.aid, target)
          break
        }
        case 'tok': {
          writeField(tokenFields, op.path, op.value, stampOf(op))
          break
        }
        case 'tins': {
          const state = charSets.get(op.lid) ?? new Map<string, CharEntry>()
          for (let index = 0; index < op.ids.length; index += 1) {
            const id = op.ids[index]
            const ch = op.chars[index] ?? ''
            const after = index === 0 ? op.after : op.ids[index - 1]
            const existing = state.get(id)
            if (existing) {
              // 同 id 重放（乐观 op 的权威回执）：只把排序用的 seq 提升，不重复插入。
              if (op.clock > existing.seq) {
                existing.seq = op.clock
                existing.actor = op.actor
              }
              continue
            }
            state.set(id, {
              ch,
              after,
              seq: op.clock,
              actor: op.actor,
              deleted: false,
              delStamp: NO_STAMP,
            })
          }
          charSets.set(op.lid, state)
          break
        }
        case 'tdel': {
          const state = charSets.get(op.lid)
          if (!state) break
          const deleted = op.deleted !== false
          for (const id of op.ids) {
            const entry = state.get(id)
            if (!entry) continue
            if (compareStamp(stampOf(op), entry.delStamp) > 0) {
              entry.delStamp = stampOf(op)
              entry.deleted = deleted
            }
          }
          break
        }
        default:
          break
      }
    }

    const artboards: ArtboardRecord[] = []
    for (const [aid, target] of artboardFields) {
      const read = (path: string, fallback: unknown) => (target.get(path)?.value ?? fallback)
      artboards.push({
        id: aid,
        name: String(read('name', aid)),
        x: Number(read('x', 0)),
        y: Number(read('y', 0)),
        width: Number(read('width', 1440)),
        height: Number(read('height', 900)),
        background: String(read('background', 'bg')),
        order: String(read('order', aid)),
      })
    }
    artboards.sort((a, b) => (a.order < b.order ? -1 : a.order > b.order ? 1 : a.id < b.id ? -1 : 1))

    const layerMap = new Map<string, MaterializedLayer>()
    for (const [lid, target] of fields) {
      if (present.get(lid)?.value === false) continue
      const read = <T>(path: string, fallback: T): T => (target.get(path)?.value as T) ?? fallback
      const base = emptyLayer({
        id: lid,
        parent: String(read('parent', artboards[0]?.id ?? 'artboard:main')),
        order: String(read('order', 'i')),
        kind: read('kind', 'rect' as const),
        name: String(read('name', '图层')),
      })
      const record: LayerRecord = {
        ...base,
        x: Number(read('x', 0)),
        y: Number(read('y', 0)),
        width: Number(read('width', 100)),
        height: Number(read('height', 100)),
        visible: read<boolean>('visible', true) !== false,
        locked: read<boolean>('locked', false) === true,
        opacity: Number(read('opacity', 1)),
        rotation: Number(read('rotation', 0)),
        radius: Number(read('radius', 0)),
        fill: String(read('fill', 'transparent')),
        stroke: String(read('stroke', '')),
        strokeWidth: Number(read('strokeWidth', 0)),
      }
      const font = target.has('font.size') || target.has('font.weight')
        ? {
            size: Number(read('font.size', 16)),
            weight: Number(read('font.weight', 400)),
            lineHeight: Number(read('font.lineHeight', 1.4)),
            letterSpacing: Number(read('font.letterSpacing', 0)),
            align: read<'left' | 'center' | 'right'>('font.align', 'left'),
            family: read<string | undefined>('font.family', undefined),
            color: read<string | undefined>('font.color', undefined),
          }
        : undefined
      if (font) record.font = font
      const constraints = target.get('constraints')?.value as LayerRecord['constraints']
      if (constraints) record.constraints = constraints
      const imageUrl = target.get('imageUrl')?.value as string | undefined
      if (imageUrl) record.imageUrl = imageUrl
      const componentId = target.get('componentId')?.value as string | undefined
      if (componentId) record.componentId = componentId
      const shadow = target.get('shadow')?.value as string | undefined
      if (shadow) record.shadow = shadow
      const { text, ids } = materializeText(charSets.get(lid))
      layerMap.set(lid, { ...record, text, textIds: ids, depth: 0, childIds: [] })
    }

    // 父子挂接 + 排序：未知 parent 的图层挂到第一块画板（不让它消失在画布外）。
    const artboardIds = new Set(artboards.map((item) => item.id))
    const children = new Map<string, string[]>()
    for (const layer of layerMap.values()) {
      const parent = artboardIds.has(layer.parent) || layerMap.has(layer.parent)
        ? layer.parent
        : (artboards[0]?.id ?? layer.parent)
      layer.parent = parent
      const bucket = children.get(parent) ?? []
      bucket.push(layer.id)
      children.set(parent, bucket)
    }
    const orderOf = (id: string) => layerMap.get(id)?.order ?? ''
    for (const bucket of children.values()) {
      bucket.sort((a, b) => {
        const oa = orderOf(a)
        const ob = orderOf(b)
        if (oa !== ob) return oa < ob ? -1 : 1
        return a < b ? -1 : 1
      })
    }
    for (const layer of layerMap.values()) {
      layer.childIds = children.get(layer.id) ?? []
    }
    const depthOf = (id: string, guard = 0): number => {
      if (guard > 32) return 0
      const layer = layerMap.get(id)
      if (!layer) return 0
      return artboardIds.has(layer.parent) ? 0 : 1 + depthOf(layer.parent, guard + 1)
    }
    for (const layer of layerMap.values()) layer.depth = depthOf(layer.id)

    const tokens: DesignTokens = {
      color: { ...DEFAULT_TOKENS.color },
      fontSize: { ...DEFAULT_TOKENS.fontSize },
      space: { ...DEFAULT_TOKENS.space },
      radius: { ...DEFAULT_TOKENS.radius },
      shadow: { ...DEFAULT_TOKENS.shadow },
    }
    for (const [path, entry] of tokenFields) {
      const [group, name] = path.split('.')
      if (!name) continue
      const bucket = (tokens as unknown as Record<string, Record<string, unknown>>)[group]
      if (!bucket) continue
      bucket[name] = entry.value
    }

    this.cache = { artboards, layers: layerMap, children, tokens }
    return this.cache
  }

  /** 某个图层的字段值（用于算撤销逆 op 的旧值）。 */
  fieldOf(lid: string, path: string): unknown {
    const doc = this.materialize()
    const layer = doc.layers.get(lid)
    if (!layer) return undefined
    if (path.startsWith('font.')) {
      const key = path.slice(5) as keyof NonNullable<MaterializedLayer['font']>
      return layer.font?.[key]
    }
    return (layer as unknown as Record<string, unknown>)[path]
  }
}
