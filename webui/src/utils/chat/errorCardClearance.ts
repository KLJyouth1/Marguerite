/**
 * 错误卡在文档流布局下的阅读态预算。
 *
 * 输入区（`.chat-composer-dock`）现在位于 `.chat-thread` 之后、同一文档流内，
 * 不再覆盖对话区：可视阅读区就是 thread 自身高度，**不能再扣 dock 高度**。
 * 判定分两步：
 *   1) 卡片在 thread 视口内完整可见 → 不需要收起；
 *   2) 否则，若整张卡放进「展开态 composer」下的 thread 视口仍放不下，
 *      才把 composer 收起为单行，给卡片腾出高度。
 *
 * 收起后 thread 会变高；这里用 dock 的展开/当前高度差把读数换算回展开态，
 * 保证同一份几何只对应一个结论（避免「收起→容得下→展开→又容不下」的振荡）。
 */

/** 卡片底边与视口边界之间至少留出的呼吸间距。 */
export const ERROR_CARD_READING_GAP_PX = 8

export interface RectEdges {
  top: number
  bottom: number
}

export interface ErrorCardClearanceInput {
  /** `.msg-error-card` 的视口矩形。 */
  card: RectEdges
  /** `.chat-thread` 的视口矩形。 */
  thread: RectEdges
  /** `.chat-thread` 的 clientHeight（可视高度，不含滚动内容）。 */
  threadViewportHeight: number
  /** dock 在展开态下的高度（ResizeObserver 缓存的自然高度）。 */
  expandedDockHeight: number
  /** dock 当前实际高度（阅读态收起后会更矮）。 */
  currentDockHeight: number
  /** `.msg-error-card` 的 getBoundingClientRect().height。 */
  cardHeight: number
  gap?: number
}

/** 收起 composer 后 thread 能回收的高度（永不为负）。 */
export function composerReclaimableHeight(
  expandedDockHeight: number,
  currentDockHeight: number,
): number {
  return Math.max(0, expandedDockHeight - currentDockHeight)
}

/** 展开态 composer 下的 thread 可视高度（dock 与 thread 不重叠，只按文档流换算）。 */
export function expandedThreadViewportHeight(input: {
  threadViewportHeight: number
  expandedDockHeight: number
  currentDockHeight: number
}): number {
  return Math.max(
    0,
    input.threadViewportHeight
      - composerReclaimableHeight(input.expandedDockHeight, input.currentDockHeight),
  )
}

/**
 * true = 当前几何下错误卡无法在「展开态 composer」的对话区里完整呈现，
 * 调用方据此把 composer 收起为单行；收起后再用同一函数判断是否保持阅读态。
 */
export function errorCardNeedsReadingDock(input: ErrorCardClearanceInput): boolean {
  const gap = input.gap ?? ERROR_CARD_READING_GAP_PX
  const reclaimed = composerReclaimableHeight(input.expandedDockHeight, input.currentDockHeight)
  // 收起态下 thread 底边更靠下、内容相对更靠上：换算回展开态再判可见性。
  const cardTop = input.card.top + reclaimed
  const cardBottom = input.card.bottom + reclaimed
  const threadBottom = input.thread.bottom - reclaimed
  const fullyVisible = cardTop >= input.thread.top - 1 && cardBottom <= threadBottom + 1
  if (fullyVisible) return false
  return input.cardHeight + gap > expandedThreadViewportHeight(input)
}
