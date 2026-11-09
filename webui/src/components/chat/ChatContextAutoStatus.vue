<template>
  <div
    class="context-auto-status"
    :data-active="status?.activated ? 'true' : 'false'"
    :title="explanation"
    role="status"
    aria-live="polite"
  >
    <span>{{ text }}</span>
    <span v-if="ledgerText" class="context-auto-status__ledger">{{ ledgerText }}</span>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { AutoContextStatus, LedgerRecord } from '@/types/modelCapability'

const props = defineProps<{
  status: AutoContextStatus | null
  ledger?: LedgerRecord | null
}>()

const { t } = useI18n()

function compactTokens(value: number): string {
  if (value >= 1_000_000 && value % 1_000_000 === 0) return `${value / 1_000_000}M`
  if (value >= 1_000) return `${Math.round(value / 1_000)}K`
  return String(value)
}

const text = computed(() => {
  const status = props.status
  if (!status) return t('chat.contextAuto.waiting')
  if (status.max_window <= status.default_window) return t('chat.contextAuto.unsupported')
  const conservative = status.token_basis !== 'provider_usage' && status.conservative_estimate === true
  const basis = conservative
    ? t('chat.contextAuto.local_estimate_conservative', {
      factor: Number(status.estimate_multiplier ?? 1),
      raw: compactTokens(status.estimated_tokens),
    })
    : t(`chat.contextAuto.${status.token_basis}`)
  // 判断阈值用 `judged_tokens`（保守系数已乘入）；旧网关没有该字段时退回原始估算。
  const judged = status.judged_tokens ?? status.estimated_tokens
  const formula = `${basis} ${compactTokens(judged)} ${status.activated ? '≥' : '<'} ${status.threshold_ratio}×${t('chat.contextAuto.window')}（${compactTokens(status.threshold_tokens)}）`
  if (status.activated) {
    return `${t('chat.contextAuto.active')} · ${formula} · ${t('chat.contextAuto.thresholdTrigger')}`
  }
  return `${t('chat.contextAuto.inactive')} · ${formula}`
})

/** 悬停说明「这次判断用的是保守估算还是原始估算」，以及保守系数的证据来源。 */
const explanation = computed(() => {
  const status = props.status
  if (!status) return ''
  if (status.token_basis === 'provider_usage') {
    return t('chat.contextAuto.providerUsageTitle')
  }
  if (status.conservative_estimate === true) {
    const evidence = status.estimate_multiplier_evidence
    if (typeof evidence === 'string' && evidence.trim()) return evidence
    return t('chat.contextAuto.conservativeTitle', {
      factor: Number(status.estimate_multiplier ?? 1),
    })
  }
  return t('chat.contextAuto.estimateMethod')
})

const ledgerText = computed(() => {
  const ledger = props.ledger?.ledger
  if (!ledger) return ''
  const segments = `S${ledger.system_tokens} · T${ledger.tools_tokens} · H${ledger.history_tokens} · R${ledger.retrieval_tokens} · O${ledger.output_reserve_tokens}`
  const report = props.ledger?.reconciliation
  if (!report) return segments
  const error = `${(report.relative_error * 100).toFixed(1)}%`
  return `${segments} · Δ${report.delta_tokens} (${error}) · C${report.cache_read_tokens}/${report.cache_creation_tokens} · ${t('chat.contextAuto.reasoning')}${report.reasoning_tokens}`
})
</script>

<style scoped>
.context-auto-status {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  row-gap: 0.125rem;
  min-width: 0;
  color: var(--text-dim);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
}

.context-auto-status__ledger {
  flex-basis: 100%;
  color: var(--text-dim);
}

.context-auto-status[data-active='true'] {
  color: var(--accent);
}
</style>
