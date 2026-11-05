/**
 * 错误卡在浮动 composer 之上的可读性预算。
 *
 * 背景（2026-11-03 实测，1024×550）：thread 可视高度 385px，展开态
 * composer dock 356px，只剩 29px 阅读区；展开技术细节的错误卡高 314px。
 * 只靠 thread 的 padding-bottom 只能保证「卡片底边可达」，不能保证
 * 「卡片自身高度可达」——19px 的卡片也放不进 29px，314px 更不可能。
 * 所以这里给出一个纯策略：当展开态 dock 高度已经容不下卡片时，进入
 * 「阅读态」（composer 收起为单行输入条，必要时再隐藏非必要状态条）。
 */

/** 卡片底边与 composer 顶边之间至少留出的呼吸间距。 */
export const ERROR_CARD_READING_GAP_PX = 8

export interface ErrorCardClearanceInput {
  /** `.chat-thread` 的 clientHeight（可视高度，不含滚动内容）。 */
  threadViewportHeight: number
  /** `.chat-composer-dock` 在对应状态下的实际高度。 */
  dockHeight: number
  /** `.msg-error-card` 的 getBoundingClientRect().height。 */
  cardHeight: number
  gap?: number
}

/** composer 顶边到 thread 顶边的可用阅读高度（永不为负）。 */
export function errorCardReadingArea(
  threadViewportHeight: number,
  dockHeight: number,
): number {
  return Math.max(0, threadViewportHeight - dockHeight)
}

/**
 * true = 当前 dock 高度下，错误卡无法完整落在 composer 上方。
 * 调用方据此把浮动 composer 收敛到阅读态；收起后再用同一函数判断是否
 * 还需要隐藏 LineDock / 用量条等非必要状态条。
 */
export function errorCardNeedsReadingDock(input: ErrorCardClearanceInput): boolean {
  const gap = input.gap ?? ERROR_CARD_READING_GAP_PX
  return input.cardHeight + gap > errorCardReadingArea(
    input.threadViewportHeight,
    input.dockHeight,
  )
}
