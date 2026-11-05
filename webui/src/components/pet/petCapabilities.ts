/**
 * 桌宠能力卡的数据归一化（纯函数，可单测）。
 *
 * 五个指标全部来自既有 RPC，取不到就是 `null` → UI 显示「—」，绝不补 0 或猜值：
 *   · 模型     `config.get` → llm.provider / llm.model
 *   · 技能     `skills.coverage` → mergedTotal
 *   · 工具     `tools.catalog` → items[].enabled / total
 *   · 档位+预算 `model.tier.get` → effective_tier / budget.remaining_ratio
 *   · 缓存     `cache.status` → coverage 与 request hit rate（两种量纲分开）
 */

export interface PetCapabilitySnapshot {
  /** `provider/model`；两者都缺 → null。 */
  model: string | null
  /** 生效档位（balanced / deep / fast …），未知 → null。 */
  tier: string | null
  /** 技能合并后的可见总数。 */
  skills: number | null
  /** 当前工具面已启用的数量。 */
  toolsEnabled: number | null
  /** 已知工具总数（含被禁用的）。 */
  toolsTotal: number | null
  /** 预算余量（百分数 0..100）。 */
  budgetRemainingPct: number | null
  /** 前缀缓存覆盖率（百分数 0..100）。 */
  cacheCoveragePct: number | null
  /** 合格请求命中率（百分数 0..100；仅旧口径时保持 null）。 */
  cacheHitPct: number | null
}

export function emptyPetCapabilities(): PetCapabilitySnapshot {
  return {
    model: null,
    tier: null,
    skills: null,
    toolsEnabled: null,
    toolsTotal: null,
    budgetRemainingPct: null,
    cacheCoveragePct: null,
    cacheHitPct: null,
  }
}

function record(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' ? (value as Record<string, unknown>) : {}
}

function finitePct(value: unknown, factor = 1): number | null {
  if (typeof value !== 'number' || !Number.isFinite(value)) return null
  return Math.round(value * factor * 10) / 10
}

/** `config.get` → `llm.provider` / `llm.model`。 */
export function normalizeCapabilityModel(payload: unknown): string | null {
  const llm = record(record(payload).llm)
  const provider = typeof llm.provider === 'string' ? llm.provider.trim() : ''
  const model = typeof llm.model === 'string' ? llm.model.trim() : ''
  if (provider && model) return `${provider}/${model}`
  return model || null
}

/** `skills.coverage` → `mergedTotal`（目录 + 插件技能合并后的真实可见数）。 */
export function normalizeCapabilitySkills(payload: unknown): number | null {
  const value = record(payload).mergedTotal
  return typeof value === 'number' && Number.isFinite(value) && value >= 0
    ? Math.trunc(value)
    : null
}

/** `tools.catalog` → `{items, total}`：启用数按 `enabled === true` 计。 */
export function normalizeCapabilityTools(
  payload: unknown,
): { enabled: number; total: number } | null {
  const row = record(payload)
  const items = Array.isArray(row.items) ? row.items : null
  if (!items) return null
  const enabled = items.filter((item) => record(item).enabled === true).length
  const total =
    typeof row.total === 'number' && Number.isFinite(row.total) && row.total >= 0
      ? Math.trunc(row.total)
      : items.length
  return { enabled, total }
}

/** `model.tier.get` → 档位 + 预算余量（ratio 0..1 → 百分数）。 */
export function normalizeCapabilityTier(
  payload: unknown,
): { tier: string | null; budgetRemainingPct: number | null } {
  const row = record(payload)
  const tier = typeof row.effective_tier === 'string' ? row.effective_tier.trim() : ''
  const budget = record(row.budget)
  return {
    tier: tier || null,
    budgetRemainingPct: finitePct(budget.remaining_ratio, 100),
  }
}

/**
 * `cache.status` 的两种口径分开取：
 * - coverage = `cache_coverage_pct` / `server_cache_coverage_pct` / 旧别名
 * - hit = `request_hit_rate_pct` / `server_cache_request_hit_rate_pct`
 * 旧网关只有 `server_cache_hit_rate`（= coverage 别名）时，hit 必须保持 null，
 * 否则会把覆盖率谎报成请求命中率。
 */
export function normalizeCapabilityCache(
  payload: unknown,
): { coveragePct: number | null; hitPct: number | null } {
  const row = record(payload)
  const coverage =
    finitePct(row.cache_coverage_pct)
    ?? finitePct(row.server_cache_coverage_pct)
    ?? finitePct(row.server_cache_hit_rate)
  const hit =
    finitePct(row.request_hit_rate_pct)
    ?? finitePct(row.server_cache_request_hit_rate_pct)
  return { coveragePct: coverage, hitPct: hit }
}

/** 百分数展示：null → 「—」，其余四舍五入到整数百分比。 */
export function formatPct(value: number | null): string {
  return value === null ? '—' : `${Math.round(value)}%`
}

/** 计数展示：null → 「—」。 */
export function formatCount(value: number | null): string {
  return value === null ? '—' : String(value)
}

/** 工具计数展示：`enabled / total`，任一缺失就整体「—」。 */
export function formatTools(
  enabled: number | null,
  total: number | null,
): string {
  if (enabled === null || total === null) return '—'
  return `${enabled}/${total}`
}
