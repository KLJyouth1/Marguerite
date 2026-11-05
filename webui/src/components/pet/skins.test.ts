import { describe, expect, it } from 'vitest'

import { PET_SKINS, offlineSkinAccent } from './skins'

describe('offline skin accents', () => {
  it('maps princess by id and never falls back to green', () => {
    const princess = PET_SKINS.find((s) => s.id === 'princess')
    const green = PET_SKINS.find((s) => s.id === 'green')

    // 皮肤目录里的公主主题色是海蓝宝石 #7fe3d4（不是四叶草精灵的绿）。
    expect(princess?.accent).toBe('#7fe3d4')
    expect(green?.accent).toBe('#8ec9a0')

    // 离线兜底必须按 id 查表：princess ≠ green，且未知 id 才回退。
    expect(offlineSkinAccent('princess')).toBe('#7fe3d4')
    expect(offlineSkinAccent('green')).toBe('#34D399')
    expect(offlineSkinAccent('princess')).not.toBe(offlineSkinAccent('green'))
    expect(offlineSkinAccent('ghost')).toBe('#34D399')
  })
})
