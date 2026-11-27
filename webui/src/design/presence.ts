/**
 * 光标锚定：presence 上报的不是"世界坐标"，而是「相对某个图层左上角的偏移」。
 *
 * 原因：协作时别人随时可能拖动/缩放图层。只存世界坐标的话，图层被移动后远端光标
 * 会停在旧位置，看起来像在指着别的东西；存锚则渲染时按图层当前位置反解，光标跟着走。
 * 图层被删除或客户端没带锚（旧版本）时退回世界坐标，保证兼容且不会丢光标。
 *
 * 纯函数，测试在 `presence.spec.ts`。
 */
import type { CursorAnchor, MaterializedLayer } from './types'

export type { CursorAnchor } from './types'

export interface CursorPoint {
  x: number
  y: number
}

const ROUND = 100 // 锚偏移保留 0.01 文档单位，够用且 JSON 不膨胀

function round(value: number): number {
  return Math.round(value * ROUND) / ROUND
}

/** 图层在画板坐标里的绝对原点（累加父级偏移；不展开旋转，与画布 `absoluteOf` 同口径）。 */
export function layerOrigin(
  layer: MaterializedLayer,
  layers: Map<string, MaterializedLayer>,
): CursorPoint {
  let x = layer.x
  let y = layer.y
  let current = layer
  let guard = 0
  while (guard < 32) {
    const parent = layers.get(current.parent)
    if (!parent) break
    x += parent.x
    y += parent.y
    current = parent
    guard += 1
  }
  return { x, y }
}

/** 世界坐标 → 锚（落在哪个图层上由调用方的命中测试决定）。 */
export function anchorOf(
  point: CursorPoint,
  layer: MaterializedLayer,
  layers: Map<string, MaterializedLayer>,
): CursorAnchor {
  const origin = layerOrigin(layer, layers)
  return { lid: layer.id, dx: round(point.x - origin.x), dy: round(point.y - origin.y) }
}

/**
 * 锚 → 世界坐标。
 *
 * - 图层还在：原点 + 偏移（图层被移动、换父级都跟随）；
 * - 图层被删 / 没有锚：退回上报时的世界坐标。
 */
export function resolveCursor(
  cursor: CursorPoint | null | undefined,
  anchor: CursorAnchor | null | undefined,
  layers: Map<string, MaterializedLayer>,
): CursorPoint | null {
  if (anchor) {
    const layer = layers.get(anchor.lid)
    if (layer) {
      const origin = layerOrigin(layer, layers)
      return { x: origin.x + anchor.dx, y: origin.y + anchor.dy }
    }
  }
  return cursor ?? null
}
