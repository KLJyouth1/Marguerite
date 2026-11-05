import { describe, expect, it } from 'vitest'

import { rectIntersects } from './petOcclusion'
import source from './petOcclusion.ts?raw'

// DOM 探测（hasBlockingOverlay / petOverlapsContent）不在 node 环境里伪造：
// 它们依赖真实布局与 getComputedStyle，由浏览器验收覆盖。这里只守纯几何判定。
describe('petOcclusion geometry', () => {
  it('detects rectangle intersections', () => {
    const pet = { left: 100, top: 100, right: 268, bottom: 286 }
    expect(rectIntersects(pet, { left: 260, top: 120, right: 400, bottom: 240 })).toBe(true)
    expect(rectIntersects(pet, { left: 300, top: 120, right: 400, bottom: 240 })).toBe(false)
  })

  it('honours the safety padding', () => {
    const pet = { left: 100, top: 100, right: 268, bottom: 286 }
    expect(rectIntersects(pet, { left: 270, top: 120, right: 400, bottom: 240 })).toBe(false)
    expect(rectIntersects(pet, { left: 270, top: 120, right: 400, bottom: 240 }, 8)).toBe(true)
  })

  it('treats edge-touching rectangles as non-overlapping', () => {
    const pet = { left: 100, top: 100, right: 268, bottom: 286 }
    expect(rectIntersects(pet, { left: 268, top: 100, right: 400, bottom: 286 })).toBe(false)
    expect(rectIntersects(pet, { left: 100, top: 286, right: 268, bottom: 400 })).toBe(false)
  })
})

// 产品决策锚点：列表/KPI 页选择「隐藏」而不是「自动挪位」。
// 这条测试同时锁住理由注释与关键保护区，防止后人把隐藏当 bug 改回去。
describe('dense-page pet policy', () => {
  it('documents why dense pages hide the pet instead of relocating it', () => {
    expect(source).toMatch(/列表 \/ KPI 页的策略是\*\*隐藏，不是挪位\*\*/)
    expect(source).toMatch(/不要把这里的隐藏当成 bug 改成「自动挪位」/)
  })

  it('keeps the list and usage stages in the keep-out set', () => {
    expect(source).toContain("'.hub-list'")
    expect(source).toContain("'.usage-stage'")
    expect(source).toContain("'.stat-row'")
    expect(source).toContain("'.usage-table-wrap'")
  })
})
