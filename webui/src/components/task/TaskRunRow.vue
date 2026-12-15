<template>
  <tr
    class="task-run-row"
    :data-testid="rowTestId || 'task-run-row'"
    :data-state="row.state"
    :data-raw-state="rawStateText"
  >
    <td>
      <code data-testid="run-row-id" :title="row.runId || undefined">{{ row.runId || '—' }}</code>
      <code v-if="row.kind" class="task-run-row__kind">{{ row.kind }}</code>
    </td>
    <td data-testid="run-row-state">
      {{ row.state }}<span v-if="row.state === 'unknown' && rawStateText"> ({{ rawStateText }})</span>
    </td>
    <td data-testid="run-row-step">{{ stepLabel }}</td>
    <td data-testid="run-row-heartbeat">{{ heartbeatLabel }}</td>
    <td data-testid="run-row-elapsed">{{ elapsedLabel }}</td>
    <td data-testid="run-row-stall">{{ row.stallCode || '—' }}</td>
    <td data-testid="run-row-evidence">{{ evidenceLabel }}</td>
    <td data-testid="run-row-verdict">{{ row.verdict || '—' }}</td>
    <td
      data-testid="run-row-completion"
      :data-can-claim-complete="row.canClaimComplete ? 'true' : 'false'"
    >{{ completionLabel }}</td>
    <td><slot name="actions" /></td>
  </tr>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  currentStep,
  elapsedMsAt,
  heartbeatAgeMs,
  normalizeRunCard,
  type RunRow,
} from '@/utils/task/runRow'

const props = withDefaults(defineProps<{
  card: unknown
  /** Injected by the parent clock/tests; never used to infer liveness/failure. */
  nowMs?: number
  rowTestId?: string
}>(), { nowMs: () => Date.now(), rowTestId: '' })

const { t } = useI18n()
const row = computed<RunRow>(() => normalizeRunCard(props.card))
const rawStateText = computed(() => {
  const raw = row.value.rawState
  return typeof raw === 'string' ? raw : raw == null ? '' : String(raw)
})
const stepLabel = computed(() => currentStep(row.value)?.label ?? '—')
const heartbeatLabel = computed(() => {
  const age = heartbeatAgeMs(row.value, props.nowMs)
  return age === null ? '—' : `${Math.floor(age / 1000)}s`
})
const elapsedLabel = computed(() => {
  const elapsed = elapsedMsAt(row.value, props.nowMs)
  if (elapsed === null) return '—'
  const totalSeconds = Math.floor(elapsed / 1000)
  const minutes = Math.floor(totalSeconds / 60)
  const seconds = totalSeconds % 60
  return minutes > 0 ? `${minutes}m ${seconds}s` : `${seconds}s`
})
const evidenceLabel = computed(() => {
  if (row.value.noEvidence === true) return t('engineHealth.runDiag.runs.noEvidence')
  const proc = row.value.evidence?.proc
  return typeof proc === 'string' ? proc : '—'
})
const completionLabel = computed(() => {
  if (row.value.canClaimComplete) return t('workbench.runtime.quality.verdictValue.passed')
  if (row.value.verdict === 'accepted_unverified') return t('workbench.runtime.quality.verdictValue.unverified')
  if (row.value.verdict === 'failed') return t('workbench.runtime.quality.verdictValue.failed')
  if (row.value.verdict === 'unknown') return t('workbench.runtime.quality.verdictValue.unknown')
  return t('workbench.runtime.quality.verdictValue.unverified')
})
</script>

<style scoped>
.task-run-row__kind {
  display: block;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}
</style>
