// @vitest-environment node
import { describe, expect, it } from 'vitest'
import {
  emptyOperations,
  normalizeBudgetResponse,
  normalizeMetricsResponse,
  budgetResponseStatus,
  type BudgetResponse,
  type MetricsResponse,
} from './operations'

const fixedCost = {
  budget: {
    shotMaxAttempts: 3,
    shotMaxCandidates: 0,
    shotMaxUsd: 6,
    episodeMaxUsd: 60,
    projectMaxUsd: 300,
    stopAfterSameFailures: 2,
    circuitFailureThreshold: 3,
    circuitCooldownSec: 300,
    source: 'default',
    unknownKeys: [],
    ignoredKeys: [],
  },
  spentUsd: 1.25,
  remainingUsd: 298.75,
  capPct: 0.4,
  generatedSeconds: 12,
  keptSeconds: 5,
  usableCostUsdPerSecond: 0.25,
  jobsWithoutCostRecord: 1,
  costBasis: 'provider-quote / catalog / unknown',
  byEpisode: { sc_1: { usd: 1.25, shots: 1 } },
  byProvider: {
    'p-1': {
      usd: 1.25,
      jobs: 2,
      models: { 'kling-v2': 1.25 },
      basis: ['provider-quote', 'unknown'],
    },
  },
}

const fixedMetrics = {
  schemaVersion: 1,
  shots: { total: 2, withGeneration: 1, withoutGeneration: 1 },
  jobs: { total: 3, terminal: 2, succeeded: 1, chains: 2 },
  firstPassRate: { value: 0.5, numerator: 1, denominator: 2, n: 2, basis: 'chains' },
  avgRetriesPerShot: { value: 0.5, total: 1, n: 1, basis: 'shots' },
  wasteRate: { value: null, rejected: 0, n: 0, basis: 'judged only' },
  generationCost: {
    value: 1.25,
    currency: 'USD',
    n: 2,
    jobsWithoutCostRecord: 1,
    basis: ['provider-quote', 'unknown'],
    note: 'backend ledger',
  },
  seconds: { generated: 12, kept: 5, usableCostUsdPerSecond: 0.25 },
  notInstrumented: {
    scriptScore: { status: 'no-source', value: null, reason: 'no scorer' },
    assetReuseRate: { status: 'no-source', value: null, reason: 'no cross-project refs' },
  },
  perShot: [
    {
      shotId: 'sh_1', attempted: 2, chains: 1, maxAttempts: 2, firstPass: false,
      retries: 1, finalStatus: 'failed', costUsd: 1.25, assets: 1,
    },
  ],
}

describe('studio operations fixed response mapping', () => {
  it('preserves known metrics, cost, token absence and review/candidate counts', () => {
    const response = normalizeMetricsResponse({
      ok: true,
      projectId: 'st_1',
      metrics: fixedMetrics,
      notes: ['one missing cost'],
      cost: fixedCost,
    })
    expect(response.metrics!.jobs).toEqual({ total: 3, terminal: 2, succeeded: 1, chains: 2 })
    expect(response.metrics!.firstPassRate.value).toBe(0.5)
    expect(response.metrics!.avgRetriesPerShot.value).toBe(0.5)
    expect(response.metrics!.wasteRate.value).toBeNull()
    expect(response.cost?.spentUsd).toBe(1.25)
    expect(response.cost?.capPct).toBe(0.4)
    expect(response.cost?.generatedSeconds).toBe(12)
    expect(response.cost?.jobsWithoutCostRecord).toBe(1)
    expect(response.metrics!.generationCost.basis).toEqual(['provider-quote', 'unknown'])
    // 后端没有 token 字段：不能把“未报告”映射为 0。
    expect(response.tokenUsage).toEqual({ status: 'unreported', input: null, output: null, total: null })
    expect(response.metrics!.perShot[0].costUsd).toBe(1.25)
  })

  it('keeps unknown cost and unpriced basis distinct from a known zero', () => {
    const response = normalizeMetricsResponse({
      metrics: {
        generationCost: { value: 0, n: 1, jobsWithoutCostRecord: 0, basis: ['unknown'] },
      },
      cost: { ...fixedCost, spentUsd: 0, jobsWithoutCostRecord: 2 },
    })
    expect(response.costDisplay).toMatchObject({
      kind: 'unknown',
      amountUsd: null,
      reason: 'unpriced',
      recordedUsd: 0,
      jobsWithoutCostRecord: 2,
    })

    const engineZero = normalizeMetricsResponse({
      metrics: { generationCost: { value: 0, n: 1, jobsWithoutCostRecord: 0, basis: ['engine'] } },
      cost: { ...fixedCost, spentUsd: 0, jobsWithoutCostRecord: 0 },
    })
    // 汇总没有 priceSource，无法区分真实 engine 定价 0 与 local_free，必须保守标 unknown。
    expect(engineZero.costDisplay).toMatchObject({
      kind: 'unknown', amountUsd: null, reason: 'engine_zero_ambiguous',
    })

    const known = normalizeMetricsResponse({
      metrics: {
        ...fixedMetrics,
        generationCost: { ...fixedMetrics.generationCost, basis: ['provider-quote'], jobsWithoutCostRecord: 0 },
      },
      cost: { ...fixedCost, jobsWithoutCostRecord: 0 },
    })
    expect(known.costDisplay).toMatchObject({ kind: 'known', amountUsd: 1.25, incomplete: false })
  })

  it('does not invent missing metrics for old projects', () => {
    const response = normalizeMetricsResponse({ ok: true, metrics: {} })
    expect(response.metrics!.jobs.total).toBeNull()
    expect(response.metrics!.shots.total).toBeNull()
    expect(response.metrics!.firstPassRate.value).toBeNull()
    expect(response.metrics!.firstPassRate.n).toBe(0)
    expect(response.notes).toEqual([])
    expect(response.cost).toBeNull()
    expect(response.costDisplay.kind).toBe('unknown')
    expect(response.costDisplay.reason).toBe('report_missing')
  })

  it('maps warn/exceeded/circuit-open gate and effective shot/project caps verbatim', () => {
    const warn = normalizeBudgetResponse({
      budget: {
        ...fixedCost.budget,
        shotMaxAttempts: 3,
        shotMaxUsd: 6,
        projectMaxUsd: 300,
        source: 'shot+project+default',
        shotKeys: ['maxAttempts'],
      },
      shotId: 'sh_1',
      gate: {
        allowed: true, level: 'none', reason: '预算与停止条件均通过', used: 2, limit: 3,
        checks: [{ level: 'shot', used: 2, limit: 3, ok: true }], suggestions: [],
      },
      ledger: { totalUsd: 1.25, jobsWithoutCostRecord: 1 },
      cost: fixedCost,
      circuit: { state: 'closed', consecutiveFailures: 0, threshold: 3, reason: '正常放行' },
    })
    expect(warn.budget!.shotMaxAttempts).toBe(3)
    expect(warn.gate).toMatchObject({ allowed: true, used: 2, limit: 3 })
    expect(budgetResponseStatus(warn.gate, warn.circuit)).toBe('warn')

    const exceeded = normalizeBudgetResponse({
      budget: fixedCost.budget,
      gate: {
        allowed: false,
        level: 'shot',
        reason: '镜头尝试次数已达上限（第 3 次）',
        used: 3,
        limit: 3,
        suggestions: ['改提示词'],
      },
      cost: fixedCost,
      circuit: { state: 'open', consecutiveFailures: 3, threshold: 3, retryAfterSec: 241.2, reason: '连续失败 3 次（阈值 3），熔断中' },
    })
    expect(budgetResponseStatus(exceeded.gate, exceeded.circuit)).toBe('exceeded')
    expect(exceeded.gate?.reason).toBe('镜头尝试次数已达上限（第 3 次）')
    expect(exceeded.circuit?.state).toBe('open')
    expect(exceeded.circuit?.retryAfterSec).toBe(241.2)
  })

  it('treats missing gate as unavailable, never as allowed', () => {
    const response = normalizeBudgetResponse({ budget: fixedCost.budget })
    expect(response.gate).toBeNull()
    expect(budgetResponseStatus(response.gate, response.circuit)).toBe('unavailable')
    expect(response.circuit).toBeNull()
  })

  it('has a neutral empty state before the first response', () => {
    const empty = emptyOperations()
    expect(empty.metrics).toBeNull()
    expect(empty.budget).toBeNull()
    expect(empty.cost).toBeNull()
    expect(empty.costDisplay.kind).toBe('unknown')
    expect(empty.costDisplay.reason).toBe('not_loaded')
  })
})

// Compile-time contract guards: these types describe the actual snake/camel mixed payload.
const metricsFixture: MetricsResponse = { ok: true, metrics: fixedMetrics, cost: fixedCost }
const budgetFixture: BudgetResponse = { ok: true, budget: fixedCost.budget, gate: null }
void metricsFixture
void budgetFixture
