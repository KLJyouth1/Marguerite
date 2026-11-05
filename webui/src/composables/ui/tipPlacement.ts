/**
 * Tip placement math — pure and DOM-free, so the geometry can be asserted
 * without a browser.
 *
 * `directives/tip.ts` owns the behaviour (delay, listeners, singleton node); this
 * module only answers "given an anchor, a tip and the viewport, where does the
 * pill go?" Keeping it a pure function is the whole point: the fallback/clamp
 * rules are the part that silently breaks (a tip half off-screen at 1280×720 but
 * fine on the author's 4K monitor), and they are cheap to test as plain math.
 *
 * Contract:
 *   - try `preferred` first (default `top`),
 *   - if it does not fit, try top → bottom → right → left in that order,
 *   - the returned coordinates are always clamped inside the viewport `margin`,
 *   - the returned `placement` is the one actually used (not the one asked for).
 */

export type TipPlacementSide = 'top' | 'right' | 'bottom' | 'left'

/** Rect in viewport coordinates (the shape of `getBoundingClientRect()`). */
export interface TipBox {
  x: number
  y: number
  width: number
  height: number
}

export interface TipSize {
  width: number
  height: number
}

export interface TipPlacementInput {
  anchor: TipBox
  tip: TipSize
  viewport: TipSize
  preferred?: TipPlacementSide
  /** Space between the anchor edge and the tip. */
  gap?: number
  /** Minimum distance the tip keeps from every viewport edge. */
  margin?: number
}

export interface TipPlacementResult {
  x: number
  y: number
  placement: TipPlacementSide
}

const FALLBACK_ORDER: readonly TipPlacementSide[] = ['top', 'bottom', 'right', 'left']

function coordinatesFor(
  placement: TipPlacementSide,
  anchor: TipBox,
  tip: TipSize,
  gap: number,
): { x: number; y: number } {
  const centerX = anchor.x + anchor.width / 2
  const centerY = anchor.y + anchor.height / 2
  switch (placement) {
    case 'bottom':
      return { x: centerX - tip.width / 2, y: anchor.y + anchor.height + gap }
    case 'right':
      return { x: anchor.x + anchor.width + gap, y: centerY - tip.height / 2 }
    case 'left':
      return { x: anchor.x - gap - tip.width, y: centerY - tip.height / 2 }
    case 'top':
    default:
      return { x: centerX - tip.width / 2, y: anchor.y - gap - tip.height }
  }
}

/** Clamps to the allowed band; when the tip is larger than the band it pins to the low edge. */
function clamp(value: number, min: number, max: number): number {
  if (max < min) return min
  return Math.min(Math.max(value, min), max)
}

export function placeTip(input: TipPlacementInput): TipPlacementResult {
  const preferred = input.preferred ?? 'top'
  const gap = input.gap ?? 8
  const margin = input.margin ?? 8

  const minX = margin
  const minY = margin
  const maxX = input.viewport.width - margin - input.tip.width
  const maxY = input.viewport.height - margin - input.tip.height

  const candidates: TipPlacementSide[] = [
    preferred,
    ...FALLBACK_ORDER.filter((side) => side !== preferred),
  ]

  let fallback: TipPlacementResult | null = null
  for (const placement of candidates) {
    const raw = coordinatesFor(placement, input.anchor, input.tip, gap)
    const result: TipPlacementResult = {
      x: clamp(Math.round(raw.x), minX, maxX),
      y: clamp(Math.round(raw.y), minY, maxY),
      placement,
    }
    // `fallback` keeps the first candidate so an impossible viewport (tip bigger
    // than the screen) still returns a deterministic, clamped answer.
    fallback ??= result
    const fitsX = raw.x >= minX && raw.x <= maxX
    const fitsY = raw.y >= minY && raw.y <= maxY
    if (fitsX && fitsY) return result
  }

  return fallback as TipPlacementResult
}
