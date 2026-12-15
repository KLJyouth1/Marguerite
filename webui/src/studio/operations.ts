/**
 * Task13：Studio `/metrics`、`/budget` 与 workflow run 的固定响应归一化。
 *
 * 后端没有独立 `/cost_report` 路由：成本报告位于 metrics.cost / budget.cost。
 * 这里只做类型守卫与字段投影，不根据本地价目表补算美元、token 或成功率。
 * 缺失值一律保留 null，并附带可展示原因；null 不等于 0。
 */

export type StudioNullableNumber = number | null

export interface StudioRateMetric {
  value: StudioNullableNumber
  numerator: number | null
  denominator: number | null
  total: number | null
  rejected: number | null
  n: number
  basis: string
}

export interface StudioShotMetric {
  shotId: string
  attempted: number | null
  chains: number | null
  maxAttempts: number | null
  firstPass: boolean | null
  retries: number | null
  finalStatus: string
  costUsd: StudioNullableNumber
  assets: number | null
}

export interface StudioCostReport {
  budget: Record<string, unknown> | null
  spentUsd: StudioNullableNumber
  remainingUsd: StudioNullableNumber
  capPct: StudioNullableNumber
  generatedSeconds: StudioNullableNumber
  keptSeconds: StudioNullableNumber
  usableCostUsdPerSecond: StudioNullableNumber
  jobsWithoutCostRecord: number | null
  costBasis: string
  byEpisode: Record<string, { usd: number; shots: number }>
  byProvider: Record<string, unknown>
}

export interface StudioTokenUsage {
  status: 'unreported' | 'reported'
  input: StudioNullableNumber
  output: StudioNullableNumber
  total: StudioNullableNumber
}

export type StudioCostDisplayKind = 'known' | 'partial' | 'unknown' | 'local_bridge'

export interface StudioCostDisplay {
  kind: StudioCostDisplayKind
  /** 后端台账金额；unknown 时为 null，不能把未知价目记录里的 0 当成本。 */
  amountUsd: StudioNullableNumber
  /** 已存在成本记录的台账合计（含 unknown 记录的 0），仅用于解释口径。 */
  recordedUsd: StudioNullableNumber
  incomplete: boolean
  reason: string
  basis: string[]
  jobsWithoutCostRecord: number | null
}

export interface StudioMetrics {
  schemaVersion: number | null
  shots: { total: number | null; withGeneration: number | null; withoutGeneration: number | null }
  jobs: { total: number | null; terminal: number | null; succeeded: number | null; chains: number | null }
  firstPassRate: StudioRateMetric
  avgRetriesPerShot: StudioRateMetric
  wasteRate: StudioRateMetric
  generationCost: {
    value: StudioNullableNumber
    currency: string
    n: number | null
    jobsWithoutCostRecord: number | null
    basis: string[]
    note: string
  }
  seconds: {
    generated: StudioNullableNumber
    kept: StudioNullableNumber
    usableCostUsdPerSecond: StudioNullableNumber
  }
  notInstrumented: Record<string, { status: string; value: null; reason: string }>
  perShot: StudioShotMetric[]
}

export interface StudioBudgetSettings {
  shotMaxAttempts: number | null
  shotMaxCandidates: number | null
  shotMaxUsd: number | null
  episodeMaxUsd: number | null
  projectMaxUsd: number | null
  stopAfterSameFailures: number | null
  circuitFailureThreshold: number | null
  circuitCooldownSec: number | null
  source: string
  shotKeys: string[]
  unknownKeys: string[]
  ignoredKeys: string[]
  raw: Record<string, unknown>
}

export interface StudioBudgetCheck {
  level: string
  used: number | string | null
  limit: number | string | null
  ok: boolean | null
}

export interface StudioBudgetGate {
  allowed: boolean | null
  level: string
  reason: string
  used: number | string | null
  limit: number | string | null
  checks: StudioBudgetCheck[]
  suggestions: string[]
  nextAttempt: number | null
  retryAfterSec: number | null
  budget: StudioBudgetSettings | null
  raw: Record<string, unknown>
}

export interface StudioCircuitState {
  state: 'open' | 'closed' | 'half-open' | 'unknown'
  consecutiveFailures: number | null
  threshold: number | null
  retryAfterSec: number | null
  reason: string
}

export interface MetricsResponse {
  ok?: boolean
  projectId?: string
  metrics?: Record<string, unknown> | null
  notes?: unknown
  cost?: Record<string, unknown> | null
}

export interface BudgetResponse {
  ok?: boolean
  budget?: Record<string, unknown> | null
  shotId?: string | null
  gate?: Record<string, unknown> | null
  ledger?: Record<string, unknown> | null
  cost?: Record<string, unknown> | null
  circuit?: Record<string, unknown> | null
  providerError?: string
}

export interface WorkflowRunRequest {
  shots?: string[]
  resumeRunId?: string
  maxRequeues?: number
}

export interface WorkflowRunResponse {
  ok: boolean
  runId: string
  resumed: boolean
  status: string
  note: string
}

export interface OperationsState {
  metrics: StudioMetrics | null
  /** /budget 请求对应的镜头；null 表示项目级或旧响应未给 shotId。 */
  shotId: string | null
  budget: StudioBudgetSettings | null
  gate: StudioBudgetGate | null
  circuit: StudioCircuitState | null
  cost: StudioCostReport | null
  costDisplay: StudioCostDisplay
  tokenUsage: StudioTokenUsage
  notes: string[]
  providerError: string
  ledger: Record<string, unknown> | null
}

function record(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
    ? value as Record<string, unknown>
    : {}
}

function optionalNumber(value: unknown): number | null {
  if (typeof value === 'number' && Number.isFinite(value)) return value
  return null
}

function count(value: unknown, fallback = 0): number {
  return optionalNumber(value) ?? fallback
}

function stringList(value: unknown): string[] {
  return Array.isArray(value)
    ? value.filter((item): item is string => typeof item === 'string')
    : []
}

function numberOrString(value: unknown): number | string | null {
  if (typeof value === 'number' && Number.isFinite(value)) return value
  if (typeof value === 'string' && value.trim()) return value
  return null
}

function rateMetric(value: unknown): StudioRateMetric {
  const row = record(value)
  return {
    value: optionalNumber(row.value),
    numerator: optionalNumber(row.numerator),
    denominator: optionalNumber(row.denominator),
    total: optionalNumber(row.total),
    rejected: optionalNumber(row.rejected),
    n: count(row.n),
    basis: typeof row.basis === 'string' ? row.basis : '',
  }
}

export function normalizeCostReport(value: unknown): StudioCostReport | null {
  if (value === null || value === undefined || typeof value !== 'object') return null
  const row = record(value)
  const byEpisode: StudioCostReport['byEpisode'] = {}
  for (const [key, raw] of Object.entries(record(row.byEpisode))) {
    const episode = record(raw)
    byEpisode[key] = {
      usd: count(episode.usd),
      shots: count(episode.shots),
    }
  }
  return {
    budget: row.budget && typeof row.budget === 'object' ? record(row.budget) : null,
    spentUsd: optionalNumber(row.spentUsd),
    remainingUsd: optionalNumber(row.remainingUsd),
    capPct: optionalNumber(row.capPct),
    generatedSeconds: optionalNumber(row.generatedSeconds),
    keptSeconds: optionalNumber(row.keptSeconds),
    usableCostUsdPerSecond: optionalNumber(row.usableCostUsdPerSecond),
    jobsWithoutCostRecord: optionalNumber(row.jobsWithoutCostRecord),
    costBasis: typeof row.costBasis === 'string' ? row.costBasis : '',
    byEpisode,
    byProvider: record(row.byProvider),
  }
}

export function normalizeBudgetSettings(value: unknown): StudioBudgetSettings | null {
  if (value === null || value === undefined || typeof value !== 'object') return null
  const row = record(value)
  return {
    shotMaxAttempts: optionalNumber(row.shotMaxAttempts),
    shotMaxCandidates: optionalNumber(row.shotMaxCandidates),
    shotMaxUsd: optionalNumber(row.shotMaxUsd),
    episodeMaxUsd: optionalNumber(row.episodeMaxUsd),
    projectMaxUsd: optionalNumber(row.projectMaxUsd),
    stopAfterSameFailures: optionalNumber(row.stopAfterSameFailures),
    circuitFailureThreshold: optionalNumber(row.circuitFailureThreshold),
    circuitCooldownSec: optionalNumber(row.circuitCooldownSec),
    source: typeof row.source === 'string' ? row.source : '',
    shotKeys: stringList(row.shotKeys),
    unknownKeys: stringList(row.unknownKeys),
    ignoredKeys: stringList(row.ignoredKeys),
    raw: row,
  }
}

export function normalizeBudgetGate(value: unknown): StudioBudgetGate | null {
  if (value === null || value === undefined || typeof value !== 'object') return null
  const row = record(value)
  const allowed = typeof row.allowed === 'boolean' ? row.allowed : null
  return {
    allowed,
    level: typeof row.level === 'string' ? row.level : 'unknown',
    reason: typeof row.reason === 'string' ? row.reason : '',
    used: numberOrString(row.used),
    limit: numberOrString(row.limit),
    checks: Array.isArray(row.checks)
      ? row.checks.map((item) => {
          const check = record(item)
          return {
            level: typeof check.level === 'string' ? check.level : 'unknown',
            used: numberOrString(check.used),
            limit: numberOrString(check.limit),
            ok: typeof check.ok === 'boolean' ? check.ok : null,
          }
        })
      : [],
    suggestions: stringList(row.suggestions),
    nextAttempt: optionalNumber(row.nextAttempt),
    retryAfterSec: optionalNumber(row.retryAfterSec),
    budget: normalizeBudgetSettings(row.budget),
    raw: row,
  }
}

export function normalizeCircuitState(value: unknown): StudioCircuitState | null {
  if (value === null || value === undefined || typeof value !== 'object') return null
  const row = record(value)
  const state = row.state === 'open' || row.state === 'closed' || row.state === 'half-open'
    ? row.state
    : 'unknown'
  return {
    state,
    consecutiveFailures: optionalNumber(row.consecutiveFailures),
    threshold: optionalNumber(row.threshold),
    retryAfterSec: optionalNumber(row.retryAfterSec),
    reason: typeof row.reason === 'string' ? row.reason : '',
  }
}

export function normalizeTokenUsage(metricsRaw: Record<string, unknown>): StudioTokenUsage {
  const raw = metricsRaw.tokenUsage ?? metricsRaw.tokens
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) {
    return { status: 'unreported', input: null, output: null, total: null }
  }
  const row = record(raw)
  const input = optionalNumber(row.inputTokens ?? row.input_tokens ?? row.input)
  const output = optionalNumber(row.outputTokens ?? row.output_tokens ?? row.output)
  const total = optionalNumber(row.totalTokens ?? row.total_tokens ?? row.total)
  return {
    status: input === null && output === null && total === null ? 'unreported' : 'reported',
    input,
    output,
    total,
  }
}

export function normalizeMetricsResponse(response: MetricsResponse): OperationsState {
  const raw = record(response.metrics)
  const shots = record(raw.shots)
  const jobs = record(raw.jobs)
  const generationCost = record(raw.generationCost)
  const seconds = record(raw.seconds)
  const notInstrumented: StudioMetrics['notInstrumented'] = {}
  for (const [key, value] of Object.entries(record(raw.notInstrumented))) {
    const item = record(value)
    notInstrumented[key] = {
      status: typeof item.status === 'string' ? item.status : 'unknown',
      value: null,
      reason: typeof item.reason === 'string' ? item.reason : '',
    }
  }
  const perShot = Array.isArray(raw.perShot)
    ? raw.perShot.map((item) => {
        const row = record(item)
        return {
          shotId: typeof row.shotId === 'string' ? row.shotId : '',
          attempted: optionalNumber(row.attempted),
          chains: optionalNumber(row.chains),
          maxAttempts: optionalNumber(row.maxAttempts),
          firstPass: typeof row.firstPass === 'boolean' ? row.firstPass : null,
          retries: optionalNumber(row.retries),
          finalStatus: typeof row.finalStatus === 'string' ? row.finalStatus : 'unknown',
          costUsd: optionalNumber(row.costUsd),
          assets: optionalNumber(row.assets),
        }
      })
    : []
  const metrics: StudioMetrics = {
    schemaVersion: optionalNumber(raw.schemaVersion),
    shots: {
      total: optionalNumber(shots.total),
      withGeneration: optionalNumber(shots.withGeneration),
      withoutGeneration: optionalNumber(shots.withoutGeneration),
    },
    jobs: {
      total: optionalNumber(jobs.total),
      terminal: optionalNumber(jobs.terminal),
      succeeded: optionalNumber(jobs.succeeded),
      chains: optionalNumber(jobs.chains),
    },
    firstPassRate: rateMetric(raw.firstPassRate),
    avgRetriesPerShot: rateMetric(raw.avgRetriesPerShot),
    wasteRate: rateMetric(raw.wasteRate),
    generationCost: {
      value: optionalNumber(generationCost.value),
      currency: typeof generationCost.currency === 'string' ? generationCost.currency : 'USD',
      n: optionalNumber(generationCost.n),
      jobsWithoutCostRecord: optionalNumber(generationCost.jobsWithoutCostRecord),
      basis: stringList(generationCost.basis),
      note: typeof generationCost.note === 'string' ? generationCost.note : '',
    },
    seconds: {
      generated: optionalNumber(seconds.generated),
      kept: optionalNumber(seconds.kept),
      usableCostUsdPerSecond: optionalNumber(seconds.usableCostUsdPerSecond),
    },
    notInstrumented,
    perShot,
  }
  const cost = normalizeCostReport(response.cost)
  const basis = metrics.generationCost.basis
  const missing = cost?.jobsWithoutCostRecord
    ?? metrics.generationCost.jobsWithoutCostRecord
  const totalJobs = metrics.jobs.total
  const localFreeJobs = Array.isArray(raw.jobs)
    ? raw.jobs.filter((item) => {
        const job = record(item)
        const jobCost = record(job.cost)
        return jobCost.priceSource === 'local_free'
      }).length
    : 0
  return {
    metrics,
    shotId: null,
    budget: cost?.budget ? normalizeBudgetSettings(cost.budget) : null,
    gate: null,
    circuit: null,
    cost,
    costDisplay: deriveCostDisplay({
      spentUsd: cost?.spentUsd ?? metrics.generationCost.value,
      jobsWithoutCostRecord: missing,
      basis,
      totalJobs,
      hasReport: response.cost !== undefined && response.cost !== null
        ? true
        : raw.generationCost !== undefined && metrics.generationCost.value !== null,
      localFreeJobs,
    }),
    tokenUsage: normalizeTokenUsage(raw),
    notes: stringList(response.notes),
    providerError: '',
    ledger: null,
  }
}

export interface CostCoverageInput {
  spentUsd: number | null
  jobsWithoutCostRecord?: number | null
  basis?: string[]
  totalJobs?: number | null
  hasReport?: boolean | 'not_loaded'
  localFreeJobs?: number
  unknownBasisJobs?: number
}

/** 未知价目、缺 cost 记录、本机桥不可见上游结算都不能显示成“已知 $0”。 */
export function deriveCostDisplay(input: CostCoverageInput): StudioCostDisplay {
  const basis = input.basis || []
  const missing = input.jobsWithoutCostRecord ?? null
  const unknownBasis = basis.includes('unknown') || (input.unknownBasisJobs ?? 0) > 0
  const localFree = (input.localFreeJobs ?? 0) > 0
  const recorded = input.spentUsd
  const base = {
    recordedUsd: recorded,
    basis,
    jobsWithoutCostRecord: missing,
  }
  if (recorded === null) {
    const reason = input.hasReport === 'not_loaded'
      ? 'not_loaded'
      : (missing ?? 0) > 0
        ? 'usage_unreported'
        : input.hasReport === false ? 'report_missing' : 'cost_value_missing'
    return {
      ...base,
      kind: 'unknown', amountUsd: null, incomplete: true,
      reason,
    }
  }
  if (localFree && recorded === 0) {
    return {
      ...base,
      kind: 'local_bridge', amountUsd: 0, incomplete: true,
      reason: 'local_free_unsettled',
    }
  }
  if (unknownBasis && recorded === 0) {
    return {
      ...base,
      kind: 'unknown', amountUsd: null, incomplete: true,
      reason: 'unpriced',
    }
  }
  if ((missing ?? 0) > 0 && recorded === 0 && (input.totalJobs ?? null) !== 0) {
    return {
      ...base,
      kind: 'unknown', amountUsd: null, incomplete: true,
      reason: 'usage_unreported',
    }
  }
  const incomplete = (missing ?? 0) > 0 || unknownBasis || localFree
  if (incomplete) {
    return {
      ...base,
      kind: recorded > 0 ? 'partial' : 'unknown',
      amountUsd: recorded > 0 ? recorded : null,
      incomplete: true,
      reason: unknownBasis ? 'unpriced_records' : localFree ? 'local_free_unsettled' : 'missing_cost_records',
    }
  }
  if (basis.includes('engine') && recorded === 0 && (input.totalJobs ?? null) !== 0) {
    // cost_report 只汇总 basis，不带 priceSource；engine 可能是真实引擎价，也可能是 local_free。
    return {
      ...base,
      kind: 'unknown', amountUsd: null, incomplete: true,
      reason: 'engine_zero_ambiguous',
    }
  }
  return {
    ...base,
    kind: 'known', amountUsd: recorded, incomplete: false,
    reason: basis.length ? basis.join(',') : 'reported',
  }
}

export function normalizeBudgetResponse(response: BudgetResponse): OperationsState {
  const budget = normalizeBudgetSettings(response.budget)
  const gate = normalizeBudgetGate(response.gate)
  const circuit = normalizeCircuitState(response.circuit)
  const cost = normalizeCostReport(response.cost)
  return {
    metrics: null,
    shotId: typeof response.shotId === 'string' ? response.shotId : null,
    budget,
    gate,
    circuit,
    cost,
    costDisplay: deriveCostDisplay({
      spentUsd: cost?.spentUsd ?? null,
      jobsWithoutCostRecord: cost?.jobsWithoutCostRecord,
      basis: [],
      hasReport: cost !== null,
    }),
    tokenUsage: { status: 'unreported', input: null, output: null, total: null },
    notes: [],
    providerError: typeof response.providerError === 'string' ? response.providerError : '',
    ledger: response.ledger && typeof response.ledger === 'object'
      ? record(response.ledger)
      : null,
  }
}

export function emptyOperations(): OperationsState {
  return {
    metrics: null,
    shotId: null,
    budget: null,
    gate: null,
    circuit: null,
    cost: null,
    costDisplay: deriveCostDisplay({ spentUsd: null, hasReport: 'not_loaded' }),
    tokenUsage: { status: 'unreported', input: null, output: null, total: null },
    notes: [],
    providerError: '',
    ledger: null,
  }
}

/** 预算状态只用于提示；是否允许重试以后端 gate.allowed 为准。 */
export function budgetResponseStatus(
  gate: StudioBudgetGate | null,
  circuit: StudioCircuitState | null,
): 'unavailable' | 'ok' | 'warn' | 'exceeded' {
  if (circuit?.state === 'open' || gate?.allowed === false) return 'exceeded'
  if (!gate || gate.allowed !== true) return 'unavailable'
  const warn = gate.checks.some((check) => {
    if (check.ok === false) return true
    const used = optionalNumber(check.used)
    const limit = optionalNumber(check.limit)
    if (used === null || limit === null || limit <= 0) return false
    return used >= limit - 1 && used < limit
  })
  return warn ? 'warn' : 'ok'
}
