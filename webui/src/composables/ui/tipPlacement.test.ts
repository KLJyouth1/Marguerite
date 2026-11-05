import { describe, expect, it } from 'vitest'

import { placeTip } from './tipPlacement'

describe('tipPlacement — 首选方向优先', () => {
  it('顶部空间足够时按 gap 落在锚点上方，水平居中', () => {
    const result = placeTip({
      anchor: { x: 100, y: 100, width: 40, height: 20 },
      tip: { width: 60, height: 20 },
      viewport: { width: 400, height: 300 },
    })
    // x = 100 + 40/2 - 60/2 = 90；y = 100 - 8(gap) - 20 = 72
    expect(result).toEqual({ x: 90, y: 72, placement: 'top' })
  })

  it('preferred 生效：右侧放得下就绝不挪去顶部；gap/margin 逐像素准确', () => {
    const result = placeTip({
      anchor: { x: 100, y: 100, width: 40, height: 20 },
      tip: { width: 50, height: 30 },
      viewport: { width: 400, height: 300 },
      preferred: 'right',
      gap: 10,
      margin: 12,
    })
    // x = 100 + 40 + 10 = 150；y = 100 + 10 - 15 = 95
    expect(result).toEqual({ x: 150, y: 95, placement: 'right' })
  })
})

describe('tipPlacement — 空间不足时翻转', () => {
  it('顶部不够就翻到底部', () => {
    const result = placeTip({
      anchor: { x: 100, y: 6, width: 40, height: 20 },
      tip: { width: 60, height: 20 },
      viewport: { width: 400, height: 300 },
    })
    // 顶部 y = 6 - 8 - 20 = -22 越界；底部 y = 6 + 20 + 8 = 34
    expect(result).toEqual({ x: 90, y: 34, placement: 'bottom' })
  })

  it('右侧不够时按 top→bottom→right→left 一路翻到左侧', () => {
    const result = placeTip({
      anchor: { x: 250, y: 20, width: 10, height: 60 },
      tip: { width: 100, height: 60 },
      viewport: { width: 300, height: 100 },
      preferred: 'right',
    })
    // 右侧 x=268 > 192 越界；顶部 y=-48 越界；底部 y=88 > 32 越界；
    // 左侧 x = 250 - 8 - 100 = 142，y = 20 + 30 - 30 = 20。
    expect(result).toEqual({ x: 142, y: 20, placement: 'left' })
  })
})

describe('tipPlacement — 夹取兜底', () => {
  it('四边都紧时仍然被 clamp 在 viewport 的 margin 内', () => {
    const result = placeTip({
      anchor: { x: 0, y: 0, width: 200, height: 120 },
      tip: { width: 100, height: 50 },
      viewport: { width: 200, height: 120 },
      margin: 8,
    })
    expect(result.placement).toBe('top')
    expect(result.x).toBeGreaterThanOrEqual(8)
    expect(result.y).toBeGreaterThanOrEqual(8)
    expect(result.x + 100).toBeLessThanOrEqual(200 - 8)
    expect(result.y + 50).toBeLessThanOrEqual(120 - 8)
  })

  it('tip 比视口还大时退化为贴左上 margin，不返回负数坐标', () => {
    const result = placeTip({
      anchor: { x: 10, y: 10, width: 20, height: 20 },
      tip: { width: 300, height: 200 },
      viewport: { width: 200, height: 120 },
      gap: 8,
    })
    expect(result.x).toBe(8)
    expect(result.y).toBe(8)
  })
})
