import { describe, expect, it } from 'vitest'

import {
  ERROR_CARD_READING_GAP_PX,
  errorCardNeedsReadingDock,
  errorCardReadingArea,
} from './errorCardClearance'

/**
 * 数值来自 2026-11-03 的真实 1024×550 / 390×844 DOM 几何测量
 * （与 e2e/floating-composer.spec.ts 的契约断言同源）：
 * - 1024×550：thread 385px，展开态 dock 356px，长卡 314px，最小阅读 dock 58px。
 * - 390×844：thread 637px，展开态 dock 290px，长卡 371px，收起态 dock 131px。
 * 这里锁住“阅读区 ≥ 卡片自身高度”的判定，防止以后 composer 变高又遮住卡片。
 */
describe('error card clearance above the floating composer', () => {
  it('locks 1024×550: 356px expanded dock leaves 29px, so a 314px card must enter the reading dock', () => {
    expect(errorCardReadingArea(385, 356)).toBe(29)
    expect(errorCardNeedsReadingDock({
      threadViewportHeight: 385,
      dockHeight: 356,
      cardHeight: 314,
    })).toBe(true)
  })

  it('locks 1024×550 contract: the 58px minimal dock leaves 327px, at or above the 314px card', () => {
    expect(errorCardReadingArea(385, 58)).toBe(327)
    expect(errorCardReadingArea(385, 58)).toBeGreaterThanOrEqual(314)
  })

  it('locks 390×844: 290px expanded dock leaves 347px, so a 371px card must enter the reading dock', () => {
    expect(errorCardReadingArea(637, 290)).toBe(347)
    expect(errorCardNeedsReadingDock({
      threadViewportHeight: 637,
      dockHeight: 290,
      cardHeight: 371,
    })).toBe(true)
  })

  it('locks 390×844 contract: the 131px collapsed dock leaves 506px, at or above the 371px card', () => {
    expect(errorCardReadingArea(637, 131)).toBe(506)
    expect(errorCardReadingArea(637, 131)).toBeGreaterThanOrEqual(371)
  })

  it('does not take over the composer when the expanded dock already fits card + gap', () => {
    expect(errorCardNeedsReadingDock({
      threadViewportHeight: 700,
      dockHeight: 200,
      cardHeight: 120,
    })).toBe(false)
    expect(errorCardReadingArea(700, 200)).toBeGreaterThanOrEqual(120 + ERROR_CARD_READING_GAP_PX)
  })

  it('clamps the reading area at zero when the dock is taller than the viewport', () => {
    expect(errorCardReadingArea(200, 300)).toBe(0)
    expect(errorCardNeedsReadingDock({
      threadViewportHeight: 200,
      dockHeight: 300,
      cardHeight: 1,
    })).toBe(true)
  })
})
