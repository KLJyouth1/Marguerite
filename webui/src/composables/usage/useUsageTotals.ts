import { computed, toValue, type ComputedRef, type MaybeRefOrGetter, type Ref } from 'vue'
import i18n from '@/i18n'
import { hasUnknownUsageCost, nativeBillingDisplay } from '@/composables/usage/nativeBilling'
import type { SessionRow, UsageTotals } from '@/types/usage'

const t = i18n.global.t

/**
 * 会话/汇总级缓存命中率。**分母必须按台账两代口径自适应**，不能写死。
 *
 * # 两代口径（用真实台账分辨，不是猜）
 *
 * DeepSeek/OpenAI 的 `prompt_tokens` **已包含**缓存命中（cache_read 是它的子集），
 * 所以正确公式是 `cache_read / prompt_tokens`。但 2026-10-27 及更早的台账不是这个
 * 语义：那批行的 `cache_read` 会**超过** `prompt_tokens`（实测同一库里
 * 1784 行 cache>prompt，比值稳定在 1.99×），说明当时 `prompt_tokens` 只记 miss。
 *
 * 把两代混在一个公式里，任何一边都会错一半：
 * - 按 `cached/(prompt+cached)`（旧公式）读新台账 → 97% 被显示成 49%（真机数据
 *   `prompt=59908 / cache=58240`）。
 * - 按 `cached/prompt` 读旧台账 → 得 199%，被 clamp 成假 100%。
 *
 * 判据取「cached 是否超过 input」：只有旧口径才可能超（cached 是 input 的子集时
 * 数学上不可能超）。这样两代行各自算对，汇总也不会被单一代的公式带偏。
 *
 * # 汇总层的精度边界（诚实标注）
 *
 * 本函数接收的是**聚合后的两个总量**，不是逐行数据。若一个汇总里同时混有两代
 * 台账（本机实测：`cached=108.8M > input=76.6M`，明显是旧行占多数），判据只能
 * 整体走「旧口径」分支，得到的是混合近似值（约 58.7%），而不是逐行分流后相加的
 * 精确值。单会话/单日视图（口径一致）不受此限，误差只出现在跨 2026-10-27 的
 * 全期汇总上。要精确必须由后端按行分流——那需要改动 usage 台账的返回结构。
 *
 * 口径刻意只取台账里的 prompt 与 cache_read 两列，**不**读
 * `cache.status.client_hit_rate`（那是进程级语义缓存采样，混算会得到假的
 * 会话命中率）。分母为 0 或从未观测到 cache_read 时返回 null（显示「—」），
 * 不拿 0% 冒充「真实命中 0」。
 */
export function cacheHitRate(inputTokens: number, cacheReadTokens: number): number | null {
  const input = Number(inputTokens) || 0
  const cached = Number(cacheReadTokens) || 0
  if (!(cached > 0)) return null
  // cached > input ⇒ 旧台账语义（input 只含 miss），分母要补上命中部分。
  const denominator = cached > input ? input + cached : input
  if (!(denominator > 0)) return null
  return Math.round(Math.min(1, cached / denominator) * 100)
}

export function cacheHitRateDisplay(pct: number | null): string {
  return pct == null ? '—' : `${pct}%`
}

export function useUsageTotals(options: {
  visibleSessions: ComputedRef<SessionRow[]>
  serverTotals?: ComputedRef<UsageTotals | null>
  currency: Ref<string>
  cnyRate: MaybeRefOrGetter<number>
  rowVal: (row: Record<string, unknown>, ...keys: string[]) => unknown
  fmtCost: (
    usd: number | null | undefined,
    opts?: { decimals?: number; source?: object },
  ) => string
  sourceCompositionHint: (rows: SessionRow[]) => string
}) {
  const usageTotals = computed((): UsageTotals => {
    if (options.serverTotals?.value) return options.serverTotals.value
    const totals = options.visibleSessions.value.reduce((acc: UsageTotals, row) => {
      acc.input += Number(options.rowVal(row, 'input_tokens', 'inputTokens') || 0)
      acc.output += Number(options.rowVal(row, 'output_tokens', 'outputTokens') || 0)
      acc.cost += Number(options.rowVal(row, 'cost_usd', 'costUsd') || 0)
      acc.cacheRead += Number(options.rowVal(row, 'cache_read_tokens', 'cacheReadTokens') || 0)
      acc.cacheWrite += Number(options.rowVal(row, 'cache_write_tokens', 'cacheWriteTokens') || 0)
      acc.billedCost += Number(options.rowVal(row, 'billed_cost_usd', 'billedCostUsd') || 0)
      acc.estimatedCost += Number(options.rowVal(row, 'estimated_cost_usd', 'estimatedCostUsd') || 0)
      acc.estimatedEventCount += Number(
        options.rowVal(row, 'estimated_event_count', 'estimatedEventCount') || 0,
      )
      acc.missingCostEntries += Number(options.rowVal(row, 'missing_cost_entries', 'missingCostEntries') || 0)
      return acc
    }, {
      input: 0,
      output: 0,
      cost: 0,
      cacheRead: 0,
      cacheWrite: 0,
      sessions: options.visibleSessions.value.length,
      totalTokens: 0,
      billedCost: 0,
      estimatedCost: 0,
      estimatedEventCount: 0,
      missingCostEntries: 0,
      eventCount: 0,
      costSource: 'none',
      costSourceCounts: {},
    })
    totals.totalTokens = totals.input + totals.output
    return totals
  })

  const totalTokensDisplay = computed(() => {
    const t = usageTotals.value
    const total = t.input + t.output
    return total != null ? total.toLocaleString() : '-'
  })

  const tokensBreakdownParts = computed(() => {
    const t = usageTotals.value
    const parts: Array<{ label: string; value: string }> = []
    if (t.input != null) parts.push({ label: i18n.global.t('usageLogs.tokenParts.in'), value: t.input.toLocaleString() })
    if (t.output != null) parts.push({ label: i18n.global.t('usageLogs.tokenParts.out'), value: t.output.toLocaleString() })
    if (t.cacheRead) parts.push({ label: i18n.global.t('usageLogs.tokenParts.cacheRead'), value: t.cacheRead.toLocaleString() })
    if (t.cacheWrite) parts.push({ label: i18n.global.t('usageLogs.tokenParts.cacheWrite'), value: t.cacheWrite.toLocaleString() })
    return parts
  })

  const cacheHitRatePct = computed(() => cacheHitRate(
    usageTotals.value.input,
    usageTotals.value.cacheRead,
  ))

  const cacheHitRateDisplayValue = computed(() => cacheHitRateDisplay(cacheHitRatePct.value))

  const cacheHitRateHint = computed(() => {
    if (cacheHitRatePct.value == null) return t('usageLogs.cache.hitRateUnavailable')
    const cached = Number(usageTotals.value.cacheRead) || 0
    const prompt = Number(usageTotals.value.input) || 0
    // 汇总层只有两个总量，无法按行分辨台账代次：cached > prompt 时只能整体走
    // 旧口径分支（分母补上命中部分），这在混合两代台账时是近似值。
    const denominator = cached > prompt
      ? t('usageLogs.cache.denominatorPromptPlusCached', {
          prompt: prompt.toLocaleString(),
          cached: cached.toLocaleString(),
        })
      : t('usageLogs.cache.denominatorPrompt', { prompt: prompt.toLocaleString() })
    if (options.serverTotals?.value) {
      return t('usageLogs.cache.hitRateEstimatedHint', {
        cached: cached.toLocaleString(),
        denominator,
      })
    }
    return t('usageLogs.cache.hitRateHint', {
      cached: cached.toLocaleString(),
      prompt: prompt.toLocaleString(),
    })
  })

  const nativeDisplay = computed(() => nativeBillingDisplay(
    usageTotals.value as unknown as Record<string, unknown>,
    usageTotals.value.cost,
  ))

  const totalCostDisplay = computed(() => options.fmtCost(
    usageTotals.value.cost,
    {
      decimals: 4,
      source: usageTotals.value as unknown as Record<string, unknown>,
    },
  ))

  const costHintText = computed(() => {
    const visibleRows = options.visibleSessions.value
    const sourceHint = options.sourceCompositionHint(visibleRows)
    const hints: string[] = []
    const totals = usageTotals.value as unknown as Record<string, unknown>
    if (hasUnknownUsageCost(totals, usageTotals.value.cost)) {
      return [t('usageLogs.coverage.unpriced', {
        count: usageTotals.value.missingCostEntries,
      }), sourceHint].filter(Boolean).join(' · ')
    }
    const totalCostUsd = usageTotals.value.cost
    const native = nativeDisplay.value
    if (native.useCanonicalUsd) {
      if (options.currency.value === 'CNY') {
        hints.push(`≈ $${Number(totalCostUsd).toFixed(4)} USD`)
      } else {
        hints.push(`≈ ¥${(Number(totalCostUsd) * toValue(options.cnyRate)).toFixed(4)} CNY`)
      }
      if (native.subtotalText) {
        hints.push(t('usageLogs.nativeBillingSubtotals', { amounts: native.subtotalText }))
      }
      if (native.pendingReceiptCount > 0) {
        hints.push(t('usageLogs.coverage.pendingBilling', {
          count: native.pendingReceiptCount,
        }))
      }
    } else if (options.currency.value === 'CNY') {
      hints.push(`${native.exactCny == null ? '≈' : '='} ${('$' + Number(totalCostUsd).toFixed(4))} USD`)
    } else if (options.currency.value === 'USD') {
      hints.push(native.exactCny == null
        ? `≈ ¥${(Number(totalCostUsd) * toValue(options.cnyRate)).toFixed(4)} CNY`
        : `= ¥${native.exactCny.toFixed(4)} CNY`)
    }
    return [...hints, sourceHint].filter(Boolean).join(' · ')
  })

  const costHintTitle = computed(() => {
    if (nativeDisplay.value.exactCny != null) return t('usageLogs.nativeCostHintTitle')
    if (nativeDisplay.value.useCanonicalUsd && options.currency.value === 'USD') {
      return t('usageLogs.nativeMixedCostHintTitle')
    }
    return t('usageLogs.costHintTitle', { rate: toValue(options.cnyRate) })
  })

  const sessionCountDisplay = computed(() => {
    const n = usageTotals.value.sessions
    return n != null ? String(n) : '-'
  })

  const avgCostDisplay = computed(() => {
    const t = usageTotals.value
    const avg = t.sessions > 0 ? t.cost / t.sessions : null
    if (avg == null) return '-'
    if (hasUnknownUsageCost(
      t as unknown as Record<string, unknown>,
      t.cost,
    )) return '—'
    const native = nativeDisplay.value
    if (options.currency.value === 'CNY' && native.exactCny != null) {
      return `¥${(native.exactCny / t.sessions).toFixed(4)}`
    }
    return options.fmtCost(avg, {
      decimals: 4,
      source: t as unknown as Record<string, unknown>,
    })
  })

  return {
    usageTotals,
    totalTokensDisplay,
    tokensBreakdownParts,
    cacheHitRatePct,
    cacheHitRateDisplay: cacheHitRateDisplayValue,
    cacheHitRateHint,
    totalCostDisplay,
    costHintText,
    costHintTitle,
    sessionCountDisplay,
    avgCostDisplay,
  }
}
