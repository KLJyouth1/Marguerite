// 五模式签名：kind → 瓣数/通道色，以及 SVG 多边形几何（纯函数，node 环境）。
import { describe, expect, it } from 'vitest'

import {
  MODE_SIGIL_KEYS,
  MODE_SIGIL_META,
  modeSigilKeyFor,
  modeSigilMeta,
  modeSigilPolygon,
} from './modeSigil'

describe('mode sigil mapping', () => {
  it('keeps one signature per runtime mode and never invents a colour', () => {
    expect(MODE_SIGIL_KEYS).toEqual(['plan', 'agent', 'ensemble', 'bloom', 'omni'])
    const petals = MODE_SIGIL_KEYS.map((key) => MODE_SIGIL_META[key].petals)
    // 瓣数：plan 1 / agent 2 / ensemble 3 / bloom 5 / omni 8。
    expect(petals).toEqual([1, 2, 3, 5, 8])
    for (const key of MODE_SIGIL_KEYS) {
      expect(MODE_SIGIL_META[key].tone).toMatch(/^var\(--mv-chan-[a-z]+\)$/)
    }
  })

  it('collapses the hyphenated omni-transcend runtime kind onto omni', () => {
    expect(modeSigilKeyFor('omni-transcend')).toBe('omni')
    expect(modeSigilKeyFor('omni_transcend')).toBe('omni')
    expect(modeSigilKeyFor('bloom')).toBe('bloom')
  })

  it('falls back to agent for unknown or not-yet-hydrated kinds', () => {
    expect(modeSigilKeyFor('')).toBe('agent')
    expect(modeSigilKeyFor(undefined)).toBe('agent')
    expect(modeSigilKeyFor('nonsense')).toBe('agent')
    expect(modeSigilMeta(null).key).toBe('agent')
  })

  it('draws a 2n-point star so petal count is visually legible', () => {
    for (const petals of [1, 2, 3, 5, 8]) {
      expect(modeSigilPolygon(petals).split(' ')).toHaveLength(petals * 2)
    }
    // 一点退化也要能画（不产生 NaN）。
    expect(modeSigilPolygon(0)).not.toContain('NaN')
  })
})
