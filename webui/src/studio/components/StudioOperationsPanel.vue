<script setup lang="ts">
/**
 * Task13 可停靠任务/成本抽屉。项目总量逐项来自 /metrics，镜头有效预算与
 * evaluate_retry 来自 /budget；本组件不拿本地估算冒充后端闸门。
 */
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useStudioStore } from '../store'
import { shotCandidates } from '../model'
import { translateOperations } from '../operationsI18n'
import type { StudioBudgetGate } from '../operations'

const emit = defineEmits<{ close: [] }>()
const { locale } = useI18n()
const store = useStudioStore()
const operator = ref('')
const confirmOverride = ref(false)
const showJobs = ref(true)

const opsT = (key: string, params: Record<string, unknown> = {}) =>
  translateOperations(locale.value, key, params)

const project = computed(() => store.project)
const shot = computed(() => store.selectedShot)
const metrics = computed(() => store.operations.metrics)
const gate = computed(() => store.retryRejection?.gate ?? store.operations.gate)
const circuit = computed(() => store.operations.circuit)
const cost = computed(() => store.operations.cost)
const costDisplay = computed(() => store.operations.costDisplay)
const tokenUsage = computed(() => store.operations.tokenUsage)
const status = computed(() => store.operationsStatus)
const rejection = computed(() => store.retryRejection)
const jobs = computed(() => [...(project.value?.jobs || [])]
  .sort((a, b) => String(b.createdAt || '').localeCompare(String(a.createdAt || '')))
  .slice(0, 12))
const candidates = computed(() =>
  project.value && shot.value ? shotCandidates(project.value, shot.value.id).length : null,
)
const reviewCounts = computed(() => {
  const assets = project.value?.assets || []
  return {
    reviewed: assets.filter(asset => asset.review?.status === 'succeeded').length,
    running: assets.filter(asset => asset.review?.status === 'running').length,
  }
})
const failed = computed(() => (project.value?.jobs || [])
  .filter(job => job.status === 'failed' || job.status === 'interrupted').length)
const active = computed(() => store.activeJobs.length)
const retries = computed(() => Math.max(0, (project.value?.jobs || []).length - (metrics.value?.jobs.chains ?? 0)))
const overrideReady = computed(() =>
  Boolean(rejection.value && operator.value.trim() && confirmOverride.value),
)
const auditCount = computed(() => Array.isArray(project.value?.budgetOverrides)
  ? project.value!.budgetOverrides!.length
  : 0)

function rate(value: number | null, n: number, percent = false): string {
  if (value === null) return opsT('rateNull', { n })
  return percent ? `${(value * 100).toFixed(1)}%` : value.toFixed(2)
}

function money(value: number | null): string {
  return value === null ? opsT('costUnknown') : `$${value.toFixed(4)}`
}

function costReason(): string {
  const display = costDisplay.value
  if (display.reason === 'unpriced' || display.reason === 'unpriced_records') return opsT('costReasonUnpriced')
  if (display.reason === 'usage_unreported') return opsT('costReasonUsage')
  if (display.reason === 'not_loaded') return opsT('costReasonNotLoaded')
  if (display.reason === 'report_missing' || display.reason === 'cost_value_missing') return opsT('costReasonReport')
  if (display.reason === 'local_free_unsettled') return opsT('costReasonLocal')
  if (display.reason === 'engine_zero_ambiguous') return opsT('costReasonEngineZero')
  if (display.jobsWithoutCostRecord) {
    return opsT('costReasonMissingRecords', { count: display.jobsWithoutCostRecord })
  }
  return display.reason
}

function gateText(item: StudioBudgetGate | null): string {
  if (!item) return opsT('gateUnknown')
  if (item.allowed === false) {
    return opsT('gateDenied', { level: item.level, reason: item.reason })
  }
  if (item.allowed === true) return opsT('gateAllowed', { reason: item.reason })
  return item.reason || opsT('gateUnknown')
}

function jobCost(jobId: string): string {
  const job = project.value?.jobs.find(item => item.id === jobId)
  const row = job?.cost
  if (!row) return opsT('jobCostUnknown', { reason: opsT('costReasonUsage') })
  if (row.basis === 'unknown' || row.priceSource === 'unknown') {
    return opsT('jobCostUnknown', { reason: row.note || 'unknown' })
  }
  if (row.priceSource === 'local_free') {
    return opsT('jobCostUnknown', { reason: opsT('costReasonLocal') })
  }
  return opsT('jobCost', {
    usd: typeof row.usd === 'number' ? row.usd.toFixed(4) : '?',
    basis: row.basis || 'unknown',
    seconds: typeof row.seconds === 'number' ? row.seconds : '?',
  })
}

async function submitOverride() {
  if (!rejection.value || !overrideReady.value) return
  await store.retry(rejection.value.jobId, { force: true, operator: operator.value })
  confirmOverride.value = false
}
</script>

<template>
  <section class="ops" data-testid="studio-operations-panel" :data-status="status">
    <header class="ops__head">
      <div>
        <h2 class="ops__title">{{ opsT('title') }}</h2>
        <p class="ops__sub">{{ opsT('allProject') }}</p>
      </div>
      <button
        class="studio-icon-btn"
        type="button"
        data-testid="studio-operations-close"
        :aria-label="opsT('close')"
        :title="opsT('close')"
        @click="emit('close')"
      >×</button>
    </header>

    <div class="ops__body">
      <p v-if="store.operationsLoading && !metrics" class="ops__hint">{{ opsT('loading') }}</p>
      <p v-if="store.operationsError" class="ops__error" role="alert" data-testid="studio-operations-error">
        {{ store.operationsError }}
      </p>
      <p v-if="store.retryAuditError" class="ops__error" role="alert" data-testid="studio-override-audit-error">
        {{ store.retryAuditError }}
      </p>

      <section class="ops__grid" :aria-label="opsT('tasks')">
        <div class="stat"><b>{{ metrics?.jobs.total ?? '—' }}</b><span>{{ opsT('tasks') }}</span></div>
        <div class="stat"><b>{{ metrics?.jobs.succeeded ?? '—' }}</b><span>{{ opsT('succeeded') }}</span></div>
        <div class="stat"><b>{{ failed }}</b><span>{{ opsT('failed') }}</span></div>
        <div class="stat"><b>{{ active }}</b><span>{{ opsT('active') }}</span></div>
        <div class="stat"><b>{{ metrics?.avgRetriesPerShot.total ?? retries }}</b><span>{{ opsT('retries') }}</span></div>
        <div class="stat"><b>{{ candidates ?? '—' }}</b><span>{{ opsT('candidates') }}</span></div>
      </section>
      <p class="ops__line" data-testid="studio-review-counts">
        {{ opsT('reviewStatus', reviewCounts) }} · {{ opsT('candidatesCount', { count: candidates ?? 0 }) }}
      </p>

      <section class="ops__metrics">
        <div class="row">
          <span>{{ opsT('firstPass') }}</span>
          <b>{{ rate(metrics?.firstPassRate.value ?? null, metrics?.firstPassRate.n ?? 0, true) }}</b>
        </div>
        <div class="row">
          <span>{{ opsT('avgRetries') }}</span>
          <b>{{ rate(metrics?.avgRetriesPerShot.value ?? null, metrics?.avgRetriesPerShot.n ?? 0) }}</b>
        </div>
        <div class="row">
          <span>{{ opsT('waste') }}</span>
          <b>{{ rate(metrics?.wasteRate.value ?? null, metrics?.wasteRate.n ?? 0, true) }}</b>
        </div>
        <div class="row">
          <span>{{ opsT('shots') }}</span>
          <b>{{ metrics?.shots.withGeneration ?? '—' }} / {{ metrics?.shots.total ?? '—' }}</b>
        </div>
      </section>
      <p v-if="!metrics" class="ops__hint">{{ opsT('metricsMissing') }}</p>

      <section class="ops__cost" data-testid="studio-cost-report" :data-cost-kind="costDisplay.kind">
        <div class="row row--cost">
          <span>{{ opsT('cost') }}</span>
          <b data-testid="studio-cost-value">
            <template v-if="costDisplay.kind === 'known'">{{ money(costDisplay.amountUsd) }}</template>
            <template v-else-if="costDisplay.kind === 'partial'">
              {{ opsT('costPartial', { value: (costDisplay.recordedUsd ?? 0).toFixed(4) }) }}
            </template>
            <template v-else>{{ opsT('costUnknown') }}</template>
          </b>
        </div>
        <p class="ops__reason" data-testid="studio-cost-reason">{{ costReason() }}</p>
        <p v-if="costDisplay.basis.length" class="ops__hint">
          {{ opsT('costBasis', { basis: costDisplay.basis.join(', ') }) }}
        </p>
        <div class="row">
          <span>{{ opsT('generationUsage') }}</span>
          <b>{{ cost?.generatedSeconds === null || cost?.generatedSeconds === undefined ? opsT('secondsUnknown') : `${cost.generatedSeconds} s` }}</b>
        </div>
        <div class="row">
          <span>{{ opsT('keptSeconds') }}</span>
          <b>{{ cost?.keptSeconds === null || cost?.keptSeconds === undefined ? opsT('secondsUnknown') : `${cost.keptSeconds} s` }}</b>
        </div>
        <div class="row">
          <span>{{ opsT('costPerKeptSecond') }}</span>
          <b>{{ money(cost?.usableCostUsdPerSecond ?? null) }}</b>
        </div>
        <div class="row">
          <span>{{ opsT('tokenUsage') }}</span>
          <b v-if="tokenUsage.status === 'reported'">
            {{ tokenUsage.input ?? '?' }} / {{ tokenUsage.output ?? '?' }} / {{ tokenUsage.total ?? '?' }}
          </b>
          <b v-else>{{ opsT('tokenUnreported') }}</b>
        </div>
      </section>

      <section class="ops__budget" data-testid="studio-budget-effective" :data-status="status">
        <div class="row">
          <span>{{ opsT('projectCap') }}</span>
          <b>{{ cost?.budget?.projectMaxUsd ?? 'unknown' }} USD</b>
        </div>
        <div class="row">
          <span>{{ opsT('shotCap') }}</span>
          <b>{{ store.operations.budget?.source || 'unknown' }}</b>
        </div>
        <p class="ops__hint" data-testid="studio-shot-limits">
          {{ opsT('shotLimits', {
            attempts: store.operations.budget?.shotMaxAttempts ?? 'unknown',
            candidates: store.operations.budget?.shotMaxCandidates ?? 'unknown',
            cost: store.operations.budget?.shotMaxUsd ?? 'unknown',
          }) }}
        </p>
        <div class="row">
          <span>{{ opsT('episodeCap', { usd: store.operations.budget?.episodeMaxUsd ?? 'unknown' }) }}</span>
          <b>{{ opsT('projectCost', {
            used: cost?.spentUsd ?? 'unknown',
            limit: store.operations.budget?.projectMaxUsd ?? 'unknown',
          }) }}</b>
        </div>
        <p v-if="gate" class="ops__gate" :class="gate.allowed === false ? 'is-denied' : 'is-allowed'" data-testid="studio-budget-gate">
          {{ gateText(gate) }}
        </p>
        <p v-else class="ops__hint" data-testid="studio-budget-gate">{{ gateText(null) }}</p>
        <ul v-if="gate?.suggestions.length" class="ops__suggestions">
          <li v-for="suggestion in gate.suggestions" :key="suggestion">{{ suggestion }}</li>
        </ul>
        <p v-if="circuit" class="ops__circuit" :data-state="circuit.state" data-testid="studio-circuit-state">
          <template v-if="circuit.state === 'open'">
            {{ opsT('circuitOpen', {
              used: circuit.consecutiveFailures ?? '?',
              limit: circuit.threshold ?? '?',
              seconds: circuit.retryAfterSec ?? '?',
            }) }}
          </template>
          <template v-else-if="circuit.state === 'half-open'">{{ opsT('circuitHalfOpen') }}</template>
          <template v-else>
            {{ opsT('circuitClosed', { used: circuit.consecutiveFailures ?? 0, limit: circuit.threshold ?? '?' }) }}
          </template>
          <span v-if="circuit.reason"> · {{ circuit.reason }}</span>
        </p>
        <p v-if="store.operations.providerError" class="ops__hint">
          {{ opsT('providerError', { reason: store.operations.providerError }) }}
        </p>
      </section>

      <section v-if="rejection" class="ops__override" role="alert" data-testid="studio-retry-rejection">
        <h3>{{ opsT('rejectionTitle') }}</h3>
        <p>{{ opsT('rejectionSameReason') }}</p>
        <pre data-testid="studio-retry-reason">{{ rejection.message }}</pre>
        <p v-if="rejection.gate"><b>{{ gateText(rejection.gate) }}</b></p>
        <template v-if="!confirmOverride">
          <button class="btn btn--ghost btn--sm" type="button" data-testid="studio-override-start" @click="confirmOverride = true">
            {{ opsT('overrideAction') }}
          </button>
          <span class="ops__hint">{{ opsT('overrideOnlyAfter') }}</span>
        </template>
        <div v-else class="ops__confirm">
          <label>
            <span>{{ opsT('operator') }}</span>
            <input v-model="operator" data-testid="studio-override-operator" :placeholder="opsT('operatorPlaceholder')" />
          </label>
          <label class="ops__check">
            <input v-model="confirmOverride" type="checkbox" data-testid="studio-override-confirm" />
            <span>{{ opsT('overrideConfirm') }}</span>
          </label>
          <button
            class="btn btn--sm ops__danger"
            type="button"
            data-testid="studio-override-submit"
            :disabled="!overrideReady"
            @click="submitOverride"
          >{{ opsT('overrideAction') }}</button>
        </div>
      </section>

      <section class="ops__workflow">
        <button class="btn btn--ghost btn--sm" type="button" data-testid="studio-workflow-run" @click="store.startWorkflowRun()">
          {{ opsT('workflowRun') }}
        </button>
        <p v-if="store.workflowRun" class="ops__hint" data-testid="studio-workflow-run-result">
          {{ opsT('workflowAccepted', { id: store.workflowRun.runId, status: store.workflowRun.status }) }}
        </p>
        <p v-if="store.workflowRunError" class="ops__error">{{ store.workflowRunError }}</p>
      </section>

      <section class="ops__jobs">
        <button class="ops__section-btn" type="button" @click="showJobs = !showJobs">
          {{ opsT('jobHistory') }} ({{ jobs.length }})
        </button>
        <div v-if="showJobs">
          <p v-if="!jobs.length" class="ops__hint">{{ opsT('noJobs') }}</p>
          <article v-for="job in jobs" :key="job.id" class="job-row" :data-job-id="job.id">
            <div>
              <b>{{ job.id }}</b>
              <span>{{ opsT('jobStatus', { status: job.status, attempts: job.attempts }) }}</span>
            </div>
            <p>{{ jobCost(job.id) }}</p>
            <p v-if="job.errorMessage" class="job-row__error">{{ job.errorCode }} · {{ job.errorMessage }}</p>
            <p v-if="job.budgetOverride" class="job-row__override">override · {{ job.budgetGate?.level || 'gate' }}</p>
          </article>
        </div>
      </section>

      <p v-if="auditCount" class="ops__hint" data-testid="studio-override-audit-count">
        {{ opsT('auditCount', { count: auditCount }) }}
      </p>
      <ul v-if="store.operations.notes.length" class="ops__notes">
        <li v-for="note in store.operations.notes" :key="note">{{ note }}</li>
      </ul>
      <button class="btn btn--ghost btn--sm" type="button" data-testid="studio-operations-refresh" @click="store.refreshOperations()">
        {{ opsT('refresh') }}
      </button>
    </div>
  </section>
</template>

<style scoped>
.ops { display: flex; flex-direction: column; min-height: 0; height: 100%; color: var(--text); }
.ops__head { display: flex; align-items: flex-start; gap: var(--sp-2); padding: var(--sp-3); border-bottom: 1px solid var(--hairline); }
.ops__title { margin: 0; font-size: 13px; }
.ops__sub { margin: 3px 0 0; color: var(--text-dim); font-size: 11px; line-height: 1.5; }
.ops__head .studio-icon-btn { margin-left: auto; }
.ops__body { display: flex; flex-direction: column; gap: var(--sp-3); padding: var(--sp-3); overflow: auto; }
.ops__grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: var(--sp-2); }
.stat { display: flex; flex-direction: column; gap: 2px; padding: var(--sp-2); border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--bg-elevated); }
.stat b { font-size: var(--fs-lg); font-variant-numeric: tabular-nums; }
.stat span { color: var(--text-dim); font-size: var(--fs-2xs); }
.ops__line, .ops__hint, .ops__reason { margin: 0; color: var(--text-muted); font-size: 11px; line-height: 1.55; }
.ops__error { margin: 0; color: var(--danger); font-size: 11px; line-height: 1.55; white-space: pre-wrap; }
.ops__metrics, .ops__cost, .ops__budget, .ops__jobs { display: flex; flex-direction: column; gap: var(--sp-2); }
.row { display: flex; align-items: baseline; justify-content: space-between; gap: var(--sp-3); font-size: 11px; }
.row span { color: var(--text-muted); }
.row b { text-align: right; font-variant-numeric: tabular-nums; }
.row--cost b { font-size: var(--fs-lg); }
.ops__reason { color: var(--warn); }
.ops__gate, .ops__circuit { margin: 0; padding: var(--sp-2); border-radius: var(--radius-md); font-size: 11px; line-height: 1.55; }
.ops__gate.is-denied, .ops__circuit[data-state='open'] { color: var(--danger); border: 1px solid color-mix(in srgb, var(--danger) 40%, var(--border)); background: color-mix(in srgb, var(--danger) 10%, transparent); }
.ops__gate.is-allowed { color: var(--ok); border: 1px solid color-mix(in srgb, var(--ok) 35%, var(--border)); }
.ops__circuit { color: var(--text-muted); border: 1px solid var(--border); }
.ops__suggestions { margin: 0; padding-left: 18px; color: var(--text-muted); font-size: 11px; line-height: 1.55; }
.ops__override { display: flex; flex-direction: column; gap: var(--sp-2); padding: var(--sp-3); border: 1px solid color-mix(in srgb, var(--danger) 45%, var(--border)); border-radius: var(--radius-md); }
.ops__override h3 { margin: 0; color: var(--danger); font-size: 12px; }
.ops__override p { margin: 0; font-size: 11px; line-height: 1.55; }
.ops__override pre { margin: 0; padding: var(--sp-2); max-height: 140px; overflow: auto; white-space: pre-wrap; word-break: break-word; font: inherit; color: var(--text); background: var(--bg); border-radius: var(--radius-sm); }
.ops__confirm { display: flex; flex-direction: column; gap: var(--sp-2); }
.ops__confirm label { display: flex; flex-direction: column; gap: 4px; color: var(--text-muted); font-size: 11px; }
.ops__confirm input[type='text'], .ops__confirm input:not([type]) { min-height: 30px; padding: var(--sp-1) var(--sp-2); color: var(--text); background: var(--bg-elevated); border: 1px solid var(--border-strong); border-radius: var(--radius-sm); }
.ops__confirm label.ops__check { flex-direction: row; align-items: flex-start; }
.ops__danger { color: var(--danger); border-color: color-mix(in srgb, var(--danger) 50%, var(--border)); }
.ops__workflow { display: flex; flex-direction: column; gap: var(--sp-2); }
.ops__section-btn { padding: 0; border: 0; background: none; color: var(--text); text-align: left; font-size: 12px; font-weight: 700; cursor: pointer; }
.job-row { display: flex; flex-direction: column; gap: 3px; padding: var(--sp-2) 0; border-bottom: 1px solid var(--hairline); font-size: 11px; }
.job-row > div { display: flex; justify-content: space-between; gap: var(--sp-2); }
.job-row b { overflow: hidden; text-overflow: ellipsis; font-weight: 600; }
.job-row span, .job-row p { color: var(--text-muted); }
.job-row p { margin: 0; line-height: 1.5; word-break: break-word; }
.job-row__error { color: var(--danger); }
.job-row__override { color: var(--warn); }
.ops__notes { margin: 0; padding-left: 18px; color: var(--text-dim); font-size: 11px; line-height: 1.5; }
</style>
