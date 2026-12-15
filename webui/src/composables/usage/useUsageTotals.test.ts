import { computed, ref } from 'vue'
import { describe, expect, it } from 'vitest'

import { formatUsageCost } from './nativeBilling'
import { useUsageTotals } from './useUsageTotals'
import type { UsageTotals } from '@/types/usage'

function totals(overrides: Partial<UsageTotals> = {}): UsageTotals {
  return {
    input: 1,
    output: 1,
    cost: 1,
    cacheRead: 0,
    cacheWrite: 0,
    sessions: 1,
    totalTokens: 2,
    billedCost: 1,
    estimatedCost: 0,
    estimatedEventCount: 0,
    missingCostEntries: 0,
    eventCount: 1,
    costSource: 'provider_billed',
    costSourceCounts: { provider_billed: 1 },
    ...overrides,
  }
}

function cnyReceipt() {
  return {
    CNY: {
      amountNanos: '6975000000',
      amount: '6.975',
      usdEquivalentNanos: '1000000000',
      receiptCount: 1,
      normalizationRatesNativePerUsd: ['6.975'],
    },
  }
}

function summary(source: UsageTotals, selectedCurrency: 'USD' | 'CNY') {
  const currency = ref(selectedCurrency)
  return useUsageTotals({
    visibleSessions: computed(() => []),
    serverTotals: computed(() => source),
    currency,
    cnyRate: 7.25,
    rowVal: (row, ...keys) => keys.map(key => row[key]).find(item => item != null),
    fmtCost: (usd, options) => formatUsageCost(
      usd,
      currency.value,
      7.25,
      options?.decimals,
      options?.source as Record<string, unknown> | undefined,
    ),
    sourceCompositionHint: () => '',
  })
}

describe('usage total native billing presentation', () => {
  it('reactively converts mixed billing totals when the display currency changes', () => {
    const source = totals({
      cost: 3,
      billedCost: 2,
      estimatedCost: 1,
      costSource: 'mixed',
      costSourceCounts: { provider_billed: 2, Marguerite_estimate: 1 },
      nativeBilledByCurrency: {
        ...cnyReceipt(),
        USD: {
          amountNanos: '1000000000',
          amount: '1',
          usdEquivalentNanos: '1000000000',
          receiptCount: 1,
          normalizationRatesNativePerUsd: ['1'],
        },
      },
    })
    const currency = ref('USD')
    const result = useUsageTotals({
      visibleSessions: computed(() => []),
      serverTotals: computed(() => source),
      currency,
      cnyRate: 7.25,
      rowVal: (row, ...keys) => keys.map(key => row[key]).find(item => item != null),
      fmtCost: (usd, options) => formatUsageCost(
        usd,
        currency.value,
        7.25,
        options?.decimals,
        options?.source as Record<string, unknown> | undefined,
      ),
      sourceCompositionHint: () => '',
    })

    expect(result.totalCostDisplay.value).toBe('$3.0000')
    expect(result.avgCostDisplay.value).toBe('$3.0000')

    currency.value = 'CNY'

    expect(result.totalCostDisplay.value).toBe('¥21.7500')
    expect(result.avgCostDisplay.value).toBe('¥21.7500')
  })

  it('uses exact CNY and the receipt conversion hint for a pure confirmed row', () => {
    const source = totals({
      nativeBilledByCurrency: cnyReceipt(),
      nativeBillingExpectedReceiptCount: 1,
      nativeBillingMissingConfirmedReceiptCount: 0,
    })
    const cny = summary(source, 'CNY')
    const usd = summary(source, 'USD')

    expect(cny.totalCostDisplay.value).toBe('¥6.9750')
    expect(cny.avgCostDisplay.value).toBe('¥6.9750')
    expect(cny.costHintText.value).toBe('= $1.0000 USD')
    expect(usd.totalCostDisplay.value).toBe('$1.0000')
    expect(usd.avgCostDisplay.value).toBe('$1.0000')
    expect(usd.costHintText.value).toBe('= ¥6.9750 CNY')
    expect(usd.costHintTitle.value).toContain('fixed normalization rate')
  })

  it('converts mixed native currency and lists native subtotals', () => {
    const source = totals({
      cost: 3,
      billedCost: 2,
      estimatedCost: 1,
      costSource: 'mixed',
      costSourceCounts: { provider_billed: 2, Marguerite_estimate: 1 },
      nativeBilledByCurrency: {
        ...cnyReceipt(),
        USD: {
          amountNanos: '1000000000',
          amount: '1',
          usdEquivalentNanos: '1000000000',
          receiptCount: 1,
          normalizationRatesNativePerUsd: ['1'],
        },
      },
    })
    const result = summary(source, 'CNY')

    expect(result.totalCostDisplay.value).toBe('¥21.7500')
    expect(result.avgCostDisplay.value).toBe('¥21.7500')
    expect(result.costHintText.value).toContain('≈ $3.0000 USD')
    expect(result.costHintText.value).toContain('Original receipts: ¥6.975 · $1')
    expect(result.costHintTitle.value).toContain('7.25')
  })

  it('converts pending billing and surfaces the pending count', () => {
    const source = totals({
      cost: 0.5,
      billedCost: 0,
      estimatedCost: 0.5,
      estimatedEventCount: 1,
      costSource: 'Marguerite_estimate',
      costSourceCounts: { Marguerite_estimate: 1 },
      pendingBillingReceiptCount: 1,
    })
    const result = summary(source, 'CNY')

    expect(result.totalCostDisplay.value).toBe('¥3.6250')
    expect(result.avgCostDisplay.value).toBe('¥3.6250')
    expect(result.costHintText.value).toContain('≈ $0.5000 USD')
    expect(result.costHintText.value).toContain('1 provider billing receipts are pending')
  })

  it('keeps legacy no-receipt estimates on the generic display rate', () => {
    const source = totals({
      costSource: 'Marguerite_estimate',
      costSourceCounts: { Marguerite_estimate: 1 },
      billedCost: 0,
      estimatedCost: 1,
    })
    const result = summary(source, 'CNY')

    expect(result.totalCostDisplay.value).toBe('¥7.2500')
    expect(result.avgCostDisplay.value).toBe('¥7.2500')
    expect(result.costHintText.value).toBe('≈ $1.0000 USD')
  })

  it('derives the cache hit rate from prompt_tokens, which already contains cache_read', () => {
    // 现代台账：prompt_tokens 是总量、cache_read 是它的子集。
    // 750 prompt 里 250 命中 → 33%，不是 250/(750+250)=25%。
    const result = summary(totals({ input: 750, cacheRead: 250 }), 'USD')
    expect(result.cacheHitRatePct.value).toBe(33)
    expect(result.cacheHitRateDisplay.value).toBe('33%')
    expect(result.cacheHitRateHint.value).toContain('cache_read 250')
    expect(result.cacheHitRateHint.value).toContain('prompt 750')
  })

  it('recognises the legacy ledger where prompt_tokens only counted misses', () => {
    // 2026-10-27 及更早的真实台账：cache_read 会超过 prompt_tokens（实测 1.99×），
    // 说明当时 prompt 只记 miss。此时分母必须补上命中部分，否则会算出 300%。
    const result = summary(totals({ input: 250, cacheRead: 750 }), 'USD')
    expect(result.cacheHitRatePct.value).toBe(75)
  })

  it('labels an aggregate legacy ratio as an estimate and names the denominator', () => {
    // 汇总层只有两个总量，无法按行分辨台账代次；cached > prompt 时整体走旧口径
    // 分支，必须如实说「估算」并写出实际分母（prompt + cache_read）。
    const result = summary(totals({ input: 250, cacheRead: 750 }), 'USD')
    expect(result.cacheHitRateHint.value).toContain('Estimate')
    expect(result.cacheHitRateHint.value).toContain('prompt 250 + cache_read 750')
  })

  it('reports 100% when every prompt token was a cache read', () => {
    const result = summary(totals({ input: 500, cacheRead: 500 }), 'USD')
    expect(result.cacheHitRatePct.value).toBe(100)
  })

  it('reproduces the real 2026-11-08 session instead of halving it', () => {
    // 真机台账原值：prompt 59908 / cache_read 58240。旧公式会显示 49%，
    // 真实命中率是 97%——这正是用户报告的「命中率低得吓人」。
    const result = summary(totals({ input: 59908, cacheRead: 58240 }), 'USD')
    expect(result.cacheHitRatePct.value).toBe(97)
  })

  it('does not fake a 0% cache hit rate when no cache reads exist', () => {
    const result = summary(totals({ input: 900, cacheRead: 0 }), 'USD')
    expect(result.cacheHitRatePct.value).toBeNull()
    expect(result.cacheHitRateDisplay.value).toBe('—')
  })

  it('does not compute a zero average when every call is unpriced', () => {
    const result = summary(totals({
      cost: 0,
      billedCost: 0,
      estimatedCost: 0,
      costSource: 'unavailable',
      costSourceCounts: { unavailable: 2 },
      missingCostEntries: 2,
      sessions: 2,
    }), 'USD')

    expect(result.totalCostDisplay.value).toBe('—')
    expect(result.avgCostDisplay.value).toBe('—')
  })

  it('divides exact native CNY rather than reapplying the generic UI rate', () => {
    const source = totals({
      cost: 2,
      billedCost: 2,
      sessions: 2,
      eventCount: 2,
      costSourceCounts: { provider_billed: 2 },
      nativeBilledByCurrency: {
        CNY: {
          amountNanos: '13950000000',
          amount: '13.95',
          usdEquivalentNanos: '2000000000',
          receiptCount: 2,
          normalizationRatesNativePerUsd: ['6.975'],
        },
      },
      nativeBillingExpectedReceiptCount: 2,
      nativeBillingMissingConfirmedReceiptCount: 0,
    })
    const result = summary(source, 'CNY')

    expect(result.totalCostDisplay.value).toBe('¥13.9500')
    expect(result.avgCostDisplay.value).toBe('¥6.9750')
  })
})
