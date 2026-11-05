import { describe, expect, it } from 'vitest'

import { choosePetCardLayout, PET_CARD_GAP, PET_CARD_MARGIN } from './petCardPlacement'
import source from './petCardPlacement.ts?raw'

const PET_W = 168
const PET_H = 186
const CARD_W = 248
const CARD_H = 320

function layout(
  viewW: number,
  viewH: number,
  petX: number,
  petY: number,
  safe: { safeTop?: number; safeLeft?: number } = {},
) {
  return choosePetCardLayout({
    petX, petY, petW: PET_W, petH: PET_H, viewW, viewH,
    cardW: CARD_W, cardH: CARD_H,
    ...safe,
  })
}

describe('pet capability card placement', () => {
  it('prefers above the pet, aligning to the edge when the card would overflow', () => {
    // 右下角：上方空间充足；卡片中心会越过右边界 → 右对齐。
    expect(layout(1440, 900, 1240, 700)).toEqual({ placement: 'top', align: 'end' })
    // 左下角：卡片中心会越过左边界 → 左对齐。
    expect(layout(1440, 900, 20, 700)).toEqual({ placement: 'top', align: 'start' })
    // 中间：水平居中。
    expect(layout(1440, 900, 600, 700)).toEqual({ placement: 'top', align: 'center' })
  })

  it('falls back to the side when there is no room above', () => {
    expect(layout(1440, 900, 600, 60)).toEqual({ placement: 'left', align: 'start' })
    expect(layout(1440, 900, 20, 60)).toEqual({ placement: 'right', align: 'start' })
  })

  it('never covers the topbar or sidebar safety bounds', () => {
    // 上方空间够，但卡片顶会压到顶栏（safeTop=64）→ 改走左侧。
    expect(layout(1440, 900, 600, 300, { safeTop: 64 })).toEqual({ placement: 'left', align: 'start' })
    // 左侧空间够，但会压到侧栏（safeLeft=288）→ 改走右侧。
    expect(layout(1440, 900, 300, 60, { safeTop: 64, safeLeft: 288 }))
      .toEqual({ placement: 'right', align: 'start' })
  })

  it('returns none on a narrow viewport instead of forcing an off-screen panel', () => {
    // 390×600、桌宠贴近顶部：上方 / 左侧 / 右侧都放不下 248×320 的卡片。
    expect(layout(390, 600, 210, 60)).toEqual({ placement: 'none', align: 'start' })
  })

  it('uses token-friendly defaults for gap and margin', () => {
    expect(PET_CARD_GAP).toBe(8)
    expect(PET_CARD_MARGIN).toBe(8)
  })

  it('never emits a raw z-index in the placement module', () => {
    expect(source).not.toMatch(/z-index/i)
    expect(source).not.toMatch(/zIndex/)
  })
})
