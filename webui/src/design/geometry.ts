/**
 * 画布几何：视口变换、吸附（边/中心/等距）、网格、缩放锚点、resize 解算、框选。
 *
 * 全部是纯函数，测试在 `geometry.spec.ts`。阈值一律用**屏幕像素**传入，
 * 内部按 `1/scale` 换算成文档单位 —— 这样缩放到 25% 时吸附手感不会变松。
 */

export interface Rect {
  x: number
  y: number
  width: number
  height: number
}

export interface Point {
  x: number
  y: number
}

export interface Viewport {
  /** 文档坐标原点在屏幕上的位置（px）。 */
  x: number
  y: number
  scale: number
}

export const ZOOM_STEPS = [0.05, 0.1, 0.25, 0.5, 0.75, 1, 1.5, 2, 4] as const
export const MIN_ZOOM = ZOOM_STEPS[0]
export const MAX_ZOOM = ZOOM_STEPS[ZOOM_STEPS.length - 1]

/** fitViewport 四周默认留白（屏幕像素）。 */
const FIT_PADDING_PX = 56
/** 居中换算的除数（视口/矩形取一半）。 */
const CENTER_DIVISOR = 2
/** 旋转柄到选中框顶边的距离（屏幕像素）。 */
const ROTATE_HANDLE_OFFSET_PX = 22
/** 标尺刻度的目标间距（屏幕像素）。 */
const RULER_TICK_TARGET_PX = 72

export function worldToScreen(vp: Viewport, p: Point): Point {
  return { x: p.x * vp.scale + vp.x, y: p.y * vp.scale + vp.y }
}

export function screenToWorld(vp: Viewport, p: Point): Point {
  return { x: (p.x - vp.x) / vp.scale, y: (p.y - vp.y) / vp.scale }
}

export function rectToScreen(vp: Viewport, rect: Rect): Rect {
  const topLeft = worldToScreen(vp, { x: rect.x, y: rect.y })
  return {
    x: topLeft.x,
    y: topLeft.y,
    width: rect.width * vp.scale,
    height: rect.height * vp.scale,
  }
}

/** 以指针为锚点缩放：缩放前后指针下方的文档点保持不动。 */
export function zoomAt(vp: Viewport, screenPoint: Point, nextScale: number): Viewport {
  const scale = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, nextScale))
  const world = screenToWorld(vp, screenPoint)
  return {
    scale,
    x: screenPoint.x - world.x * scale,
    y: screenPoint.y - world.y * scale,
  }
}

/** 档位缩放：`dir=1` 放大一档，`-1` 缩小一档。 */
export function stepZoom(current: number, dir: 1 | -1): number {
  if (dir > 0) {
    const next = ZOOM_STEPS.find((step) => step > current + 1e-6)
    return next ?? MAX_ZOOM
  }
  const below = [...ZOOM_STEPS].reverse().find((step) => step < current - 1e-6)
  return below ?? MIN_ZOOM
}

/** 让 rect 适配到视口内，四周留 padding（屏幕像素）。 */
export function fitViewport(
  rect: Rect,
  viewportSize: { width: number; height: number },
  padding = FIT_PADDING_PX,
): Viewport {
  const availableW = Math.max(1, viewportSize.width - padding * 2)
  const availableH = Math.max(1, viewportSize.height - padding * 2)
  const scale = Math.min(
    MAX_ZOOM,
    Math.max(MIN_ZOOM, Math.min(availableW / Math.max(1, rect.width), availableH / Math.max(1, rect.height))),
  )
  return {
    scale,
    x: (viewportSize.width - rect.width * scale) / CENTER_DIVISOR - rect.x * scale,
    y: (viewportSize.height - rect.height * scale) / CENTER_DIVISOR - rect.y * scale,
  }
}

export function rectUnion(rects: readonly Rect[]): Rect {
  if (rects.length === 0) return { x: 0, y: 0, width: 0, height: 0 }
  let minX = Infinity
  let minY = Infinity
  let maxX = -Infinity
  let maxY = -Infinity
  for (const rect of rects) {
    minX = Math.min(minX, rect.x)
    minY = Math.min(minY, rect.y)
    maxX = Math.max(maxX, rect.x + rect.width)
    maxY = Math.max(maxY, rect.y + rect.height)
  }
  return { x: minX, y: minY, width: maxX - minX, height: maxY - minY }
}

export function rectsIntersect(a: Rect, b: Rect): boolean {
  return a.x < b.x + b.width && a.x + a.width > b.x && a.y < b.y + b.height && a.y + a.height > b.y
}

export function rectContainsPoint(rect: Rect, p: Point): boolean {
  return p.x >= rect.x && p.x <= rect.x + rect.width && p.y >= rect.y && p.y <= rect.y + rect.height
}

export interface SnapLine {
  axis: 'x' | 'y'
  /** 文档坐标：竖直线的 x，或水平线的 y。 */
  at: number
  /** 画线的范围（文档坐标，沿另一轴）。 */
  from: number
  to: number
  kind: 'edge' | 'center' | 'spacing'
}

export interface SpacingHint {
  axis: 'x' | 'y'
  gap: number
  /** 间隙矩形（文档坐标），用来在中间画 `⇔ 16` 标签。 */
  between: Rect
}

export interface SnapOptions {
  /** 吸附阈值（屏幕像素）。 */
  thresholdPx: number
  scale: number
  /** 打开时把 x/y/宽高取整到 1 文档单位。 */
  snapToPixel?: boolean
  /** 网格步长（文档单位）；打开时优先吸附网格。 */
  grid?: number | null
}

export interface SnapResult {
  x: number
  y: number
  lines: SnapLine[]
  spacings: SpacingHint[]
}

interface Candidate {
  at: number
  from: number
  to: number
  kind: 'edge' | 'center'
}

function collect(rects: readonly Rect[]): { xs: Candidate[]; ys: Candidate[] } {
  const xs: Candidate[] = []
  const ys: Candidate[] = []
  for (const rect of rects) {
    xs.push({ at: rect.x, from: rect.y, to: rect.y + rect.height, kind: 'edge' })
    xs.push({ at: rect.x + rect.width, from: rect.y, to: rect.y + rect.height, kind: 'edge' })
    xs.push({ at: rect.x + rect.width / 2, from: rect.y, to: rect.y + rect.height, kind: 'center' })
    ys.push({ at: rect.y, from: rect.x, to: rect.x + rect.width, kind: 'edge' })
    ys.push({ at: rect.y + rect.height, from: rect.x, to: rect.x + rect.width, kind: 'edge' })
    ys.push({ at: rect.y + rect.height / 2, from: rect.x, to: rect.x + rect.width, kind: 'center' })
  }
  return { xs, ys }
}

/**
 * 拖动吸附。`moving` 是提案位置，返回吸完的 x/y 与要画的辅助线。
 *
 * 优先级：网格（若开启）> 边缘/中心吸附 > 等距吸附。三者都命中时以边缘为准，
 * 因为设计工具里"对齐到另一个图层的边"是最高频意图。
 */
export function snapRect(moving: Rect, targets: readonly Rect[], options: SnapOptions): SnapResult {
  const threshold = options.thresholdPx / Math.max(options.scale, 0.0001)
  const lines: SnapLine[] = []
  const spacings: SpacingHint[] = []
  let x = moving.x
  let y = moving.y

  if (options.snapToPixel) {
    x = Math.round(x)
    y = Math.round(y)
  }

  const { xs, ys } = collect(targets)
  const edgesX = [0, moving.width / 2, moving.width]
  const edgesY = [0, moving.height / 2, moving.height]

  let bestX: { delta: number; line: SnapLine } | null = null
  for (const candidate of xs) {
    for (const edge of edgesX) {
      const delta = candidate.at - (moving.x + edge)
      if (Math.abs(delta) > threshold) continue
      if (!bestX || Math.abs(delta) < Math.abs(bestX.delta)) {
        bestX = {
          delta,
          line: {
            axis: 'x',
            at: candidate.at,
            from: Math.min(candidate.from, moving.y),
            to: Math.max(candidate.to, moving.y + moving.height),
            kind: candidate.kind,
          },
        }
      }
    }
  }
  if (bestX) {
    x = moving.x + bestX.delta
    lines.push(bestX.line)
  }

  let bestY: { delta: number; line: SnapLine } | null = null
  for (const candidate of ys) {
    for (const edge of edgesY) {
      const delta = candidate.at - (moving.y + edge)
      if (Math.abs(delta) > threshold) continue
      if (!bestY || Math.abs(delta) < Math.abs(bestY.delta)) {
        bestY = {
          delta,
          line: {
            axis: 'y',
            at: candidate.at,
            from: Math.min(candidate.from, moving.x),
            to: Math.max(candidate.to, moving.x + moving.width),
            kind: candidate.kind,
          },
        }
      }
    }
  }
  if (bestY) {
    y = moving.y + bestY.delta
    lines.push(bestY.line)
  }

  if (!bestX && options.grid) {
    const snapped = Math.round(moving.x / options.grid) * options.grid
    if (Math.abs(snapped - moving.x) <= threshold) x = snapped
  }
  if (!bestY && options.grid) {
    const snapped = Math.round(moving.y / options.grid) * options.grid
    if (Math.abs(snapped - moving.y) <= threshold) y = snapped
  }

  if (!bestX && !bestY) {
    const spacing = findEqualSpacing({ ...moving, x, y }, targets, threshold)
    if (spacing) {
      x += spacing.dx
      y += spacing.dy
      spacings.push(...spacing.hints)
      for (const hint of spacing.hints) {
        lines.push({
          axis: hint.axis,
          at: hint.axis === 'x' ? hint.between.y : hint.between.x,
          from: hint.axis === 'x' ? hint.between.x : hint.between.y,
          to: hint.axis === 'x' ? hint.between.x + hint.between.width : hint.between.y + hint.between.height,
          kind: 'spacing',
        })
      }
    }
  }

  return { x, y, lines, spacings }
}

/**
 * 等距提示：把 moving 夹在同轴两个邻居之间，或与已有一对邻居的间隙等宽。
 * 命中时给出需要施加的位移与要展示的间隙矩形。
 */
export function findEqualSpacing(
  moving: Rect,
  targets: readonly Rect[],
  threshold: number,
): { dx: number; dy: number; hints: SpacingHint[] } | null {
  const overlapping = (a: Rect, b: Rect, axis: 'x' | 'y'): boolean => {
    if (axis === 'x') return a.y < b.y + b.height && a.y + a.height > b.y
    return a.x < b.x + b.width && a.x + a.width > b.x
  }

  // 横向：找到 moving 左右最近的邻居，二者间隙一致时居中。
  const row = targets.filter((item) => overlapping(item, moving, 'x')).sort((a, b) => a.x - b.x)
  const left = [...row].reverse().find((item) => item.x + item.width <= moving.x + threshold)
  const right = row.find((item) => item.x >= moving.x + moving.width - threshold)
  if (left && right) {
    const gapLeft = moving.x - (left.x + left.width)
    const gapRight = right.x - (moving.x + moving.width)
    if (Math.abs(gapLeft - gapRight) <= threshold && gapLeft >= 0 && gapRight >= 0) {
      const targetGap = (gapRight + gapLeft) / 2
      const targetX = left.x + left.width + targetGap
      return {
        dx: targetX - moving.x,
        dy: 0,
        hints: [
          {
            axis: 'x',
            gap: Math.round(targetGap * 10) / 10,
            between: {
              x: left.x + left.width,
              y: Math.min(left.y, right.y),
              width: Math.max(1, targetGap),
              height: Math.max(left.height, right.height),
            },
          },
          {
            axis: 'x',
            gap: Math.round(targetGap * 10) / 10,
            between: {
              x: targetX + moving.width,
              y: Math.min(left.y, right.y),
              width: Math.max(1, targetGap),
              height: Math.max(left.height, right.height),
            },
          },
        ],
      }
    }
  }

  // 纵向同理。
  const column = targets.filter((item) => overlapping(item, moving, 'y')).sort((a, b) => a.y - b.y)
  const top = [...column].reverse().find((item) => item.y + item.height <= moving.y + threshold)
  const bottom = column.find((item) => item.y >= moving.y + moving.height - threshold)
  if (top && bottom) {
    const gapTop = moving.y - (top.y + top.height)
    const gapBottom = bottom.y - (moving.y + moving.height)
    if (Math.abs(gapTop - gapBottom) <= threshold && gapTop >= 0 && gapBottom >= 0) {
      const targetGap = (gapTop + gapBottom) / 2
      const targetY = top.y + top.height + targetGap
      return {
        dx: 0,
        dy: targetY - moving.y,
        hints: [
          {
            axis: 'y',
            gap: Math.round(targetGap * 10) / 10,
            between: {
              x: Math.min(top.x, bottom.x),
              y: top.y + top.height,
              width: Math.max(top.width, bottom.width),
              height: Math.max(1, targetGap),
            },
          },
          {
            axis: 'y',
            gap: Math.round(targetGap * 10) / 10,
            between: {
              x: Math.min(top.x, bottom.x),
              y: targetY + moving.height,
              width: Math.max(top.width, bottom.width),
              height: Math.max(1, targetGap),
            },
          },
        ],
      }
    }
  }
  return null
}

export type ResizeHandle = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w'

/** 按控制点解算新矩形；`fromCenter`（Alt）时以中心为锚。 */
export function resizeRect(
  start: Rect,
  handle: ResizeHandle,
  pointer: Point,
  options: { fromCenter?: boolean; keepRatio?: boolean } = {},
): Rect {
  const left = start.x
  const top = start.y
  const right = start.x + start.width
  const bottom = start.y + start.height
  let nextLeft = left
  let nextTop = top
  let nextRight = right
  let nextBottom = bottom

  if (handle.includes('w')) nextLeft = pointer.x
  if (handle.includes('e')) nextRight = pointer.x
  if (handle.includes('n')) nextTop = pointer.y
  if (handle.includes('s')) nextBottom = pointer.y

  if (options.fromCenter) {
    const centerX = (left + right) / 2
    const centerY = (top + bottom) / 2
    if (handle.includes('w')) nextRight = centerX * 2 - nextLeft
    if (handle.includes('e')) nextLeft = centerX * 2 - nextRight
    if (handle.includes('n')) nextBottom = centerY * 2 - nextTop
    if (handle.includes('s')) nextTop = centerY * 2 - nextBottom
  }

  if (options.keepRatio && start.width > 0 && start.height > 0) {
    const ratio = start.width / start.height
    const width = nextRight - nextLeft
    const height = nextBottom - nextTop
    if (Math.abs(width) > Math.abs(height) * ratio) {
      const targetHeight = width / ratio
      if (handle.includes('n')) nextTop = nextBottom - targetHeight
      else nextBottom = nextTop + targetHeight
    } else {
      const targetWidth = height * ratio
      if (handle.includes('w')) nextLeft = nextRight - targetWidth
      else nextRight = nextLeft + targetWidth
    }
  }

  const x = Math.min(nextLeft, nextRight)
  const y = Math.min(nextTop, nextBottom)
  return {
    x,
    y,
    width: Math.max(1, Math.abs(nextRight - nextLeft)),
    height: Math.max(1, Math.abs(nextBottom - nextTop)),
  }
}

/** 把图层按约束重算（画板尺寸变化时调用）。 */
export function applyConstraints(
  child: Rect,
  previous: { width: number; height: number },
  next: { width: number; height: number },
  constraints: { horizontal: string; vertical: string } | undefined,
): Rect {
  if (!constraints) return child
  const dx = next.width - previous.width
  const dy = next.height - previous.height
  let { x, y, width, height } = child
  switch (constraints.horizontal) {
    case 'right':
      x += dx
      break
    case 'center':
      x += dx / 2
      break
    case 'stretch':
      width = Math.max(1, width + dx)
      break
    case 'scale':
      x = previous.width ? (x / previous.width) * next.width : x
      width = previous.width ? (width / previous.width) * next.width : width
      break
    default:
      break
  }
  switch (constraints.vertical) {
    case 'bottom':
      y += dy
      break
    case 'center':
      y += dy / 2
      break
    case 'stretch':
      height = Math.max(1, height + dy)
      break
    case 'scale':
      y = previous.height ? (y / previous.height) * next.height : y
      height = previous.height ? (height / previous.height) * next.height : height
      break
    default:
      break
  }
  return { x, y, width, height }
}

/** 选中框的 8 个控制点（屏幕坐标）+ 旋转柄位置。 */
export function selectionHandles(rect: Rect, rotateOffset = ROTATE_HANDLE_OFFSET_PX): {
  handle: ResizeHandle
  point: Point
}[] & { rotate: Point } {
  const cx = rect.x + rect.width / CENTER_DIVISOR
  const cy = rect.y + rect.height / CENTER_DIVISOR
  const list = [
    { handle: 'nw' as const, point: { x: rect.x, y: rect.y } },
    { handle: 'n' as const, point: { x: cx, y: rect.y } },
    { handle: 'ne' as const, point: { x: rect.x + rect.width, y: rect.y } },
    { handle: 'e' as const, point: { x: rect.x + rect.width, y: cy } },
    { handle: 'se' as const, point: { x: rect.x + rect.width, y: rect.y + rect.height } },
    { handle: 's' as const, point: { x: cx, y: rect.y + rect.height } },
    { handle: 'sw' as const, point: { x: rect.x, y: rect.y + rect.height } },
    { handle: 'w' as const, point: { x: rect.x, y: cy } },
  ]
  return Object.assign(list, { rotate: { x: cx, y: rect.y - rotateOffset } })
}

/** 框选：返回与 marquee 相交的 id。 */
export function marqueeSelect<T extends { id: string; rect: Rect }>(
  marquee: Rect,
  items: readonly T[],
): string[] {
  return items.filter((item) => rectsIntersect(marquee, item.rect)).map((item) => item.id)
}

/** 标尺刻度：按缩放选 1/2/5×10^n 的步长，返回绘制用的刻度值（文档单位）。 */
export function rulerTicks(viewLength: number, scale: number, offset: number, targetPx = RULER_TICK_TARGET_PX): {
  step: number
  ticks: { value: number; major: boolean }[]
} {
  const rawStep = targetPx / scale
  const magnitude = Math.pow(10, Math.floor(Math.log10(rawStep)))
  const normalized = rawStep / magnitude
  const step = (normalized <= 1 ? 1 : normalized <= 2 ? 2 : normalized <= 5 ? 5 : 10) * magnitude
  const start = Math.floor(-offset / scale / step) * step
  const end = start + (viewLength / scale) + step
  const ticks: { value: number; major: boolean }[] = []
  for (let value = start; value <= end; value += step) {
    const rounded = Math.round(value / step) * step
    ticks.push({ value: rounded, major: Math.round(rounded / step) % 5 === 0 })
  }
  return { step, ticks }
}
