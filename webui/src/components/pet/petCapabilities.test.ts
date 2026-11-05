import { describe, expect, it } from 'vitest'

import {
  emptyPetCapabilities,
  formatCount,
  formatPct,
  formatTools,
  normalizeCapabilityCache,
  normalizeCapabilityModel,
  normalizeCapabilitySkills,
  normalizeCapabilityTier,
  normalizeCapabilityTools,
} from './petCapabilities'

describe('pet capability normalizers', () => {
  it('starts every metric as unknown, never as a fake zero', () => {
    expect(emptyPetCapabilities()).toEqual({
      model: null,
      tier: null,
      skills: null,
      toolsEnabled: null,
      toolsTotal: null,
      budgetRemainingPct: null,
      cacheCoveragePct: null,
      cacheHitPct: null,
    })
  })

  it('reads the effective model from config.get', () => {
    expect(normalizeCapabilityModel({ llm: { provider: 'deepseek', model: 'deepseek-chat' } }))
      .toBe('deepseek/deepseek-chat')
    expect(normalizeCapabilityModel({ llm: { model: 'ollama-qwen' } })).toBe('ollama-qwen')
    expect(normalizeCapabilityModel({})).toBeNull()
    expect(normalizeCapabilityModel(null)).toBeNull()
  })

  it('counts merged skills and enabled/total tools', () => {
    expect(normalizeCapabilitySkills({ mergedTotal: 359 })).toBe(359)
    expect(normalizeCapabilitySkills({ mergedTotal: -1 })).toBeNull()
    expect(normalizeCapabilityTools({
      items: [{ name: 'a', enabled: true }, { name: 'b', enabled: false }],
      total: 2,
    })).toEqual({ enabled: 1, total: 2 })
    expect(normalizeCapabilityTools({ items: [] })).toEqual({ enabled: 0, total: 0 })
    expect(normalizeCapabilityTools({})).toBeNull()
  })

  it('converts budget remaining ratio to a percentage', () => {
    expect(normalizeCapabilityTier({
      effective_tier: 'balanced',
      budget: { remaining_ratio: 0.42 },
    })).toEqual({ tier: 'balanced', budgetRemainingPct: 42 })
    expect(normalizeCapabilityTier({})).toEqual({ tier: null, budgetRemainingPct: null })
  })

  it('keeps cache coverage and request hit rate as separate quantities', () => {
    expect(normalizeCapabilityCache({
      cache_coverage_pct: 31.5,
      request_hit_rate_pct: 12,
    })).toEqual({ coveragePct: 31.5, hitPct: 12 })
    // 旧网关只有 server_cache_hit_rate（coverage 别名）：命中率必须仍是未知。
    expect(normalizeCapabilityCache({ server_cache_hit_rate: 44 }))
      .toEqual({ coveragePct: 44, hitPct: null })
    expect(normalizeCapabilityCache({})).toEqual({ coveragePct: null, hitPct: null })
  })

  it('formats unknown values as an em dash', () => {
    expect(formatPct(null)).toBe('—')
    expect(formatPct(42.4)).toBe('42%')
    expect(formatCount(null)).toBe('—')
    expect(formatCount(359)).toBe('359')
    expect(formatTools(null, 23)).toBe('—')
    expect(formatTools(12, 23)).toBe('12/23')
  })
})
