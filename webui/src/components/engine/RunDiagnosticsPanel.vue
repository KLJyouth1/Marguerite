<template>
  <section class="run-diag" data-testid="run-diag-panel">
    <div class="run-diag__title">{{ t('engineHealth.runDiag.title') }}</div>

    <!-- 运行状态卡：run.liveness.list（列表）+ run.liveness.get（单卡详情） -->
    <div class="run-diag__block" data-testid="run-diag-cards">
      <div class="run-diag__head">
        <span class="run-diag__label">{{ t('engineHealth.runDiag.runs.title') }}</span>
        <code class="run-diag__code">run.liveness.list</code>
        <button class="btn btn--sm btn--ghost" :disabled="cardsBusy" data-testid="run-diag-cards-load" @click="loadCards">
          {{ t('engineHealth.runDiag.refresh') }}
        </button>
      </div>
      <div v-if="cardsError" class="run-diag__error" data-testid="run-diag-cards-error">{{ cardsError }}</div>
      <div v-else-if="cardsLoaded && !cards.length" class="run-diag__note" data-testid="run-diag-cards-empty">
        {{ t('engineHealth.runDiag.runs.empty') }}
      </div>
      <table v-else-if="cards.length" class="run-diag__table">
        <tbody>
          <TaskRunRow
            v-for="card in cards"
            :key="card.runId"
            :card="card"
            :now-ms="diagnosticNowMs"
            :row-test-id="`run-diag-card-${card.runId}`"
            :data-run-id="card.runId"
          >
            <template #actions>
              <button class="btn btn--sm btn--ghost" :data-testid="`run-diag-select-${card.runId}`" @click="loadCard(card.runId)">
                {{ t('engineHealth.runDiag.runs.select') }}
              </button>
            </template>
          </TaskRunRow>
        </tbody>
      </table>
    </div>

    <!-- 单卡详情 + 恢复动作 -->
    <div class="run-diag__block" data-testid="run-diag-detail">
      <div class="run-diag__head">
        <span class="run-diag__label">{{ t('engineHealth.runDiag.detail.title') }}</span>
        <code class="run-diag__code">run.liveness.get</code>
      </div>
      <div v-if="detailError" class="run-diag__error" data-testid="run-diag-detail-error">{{ detailError }}</div>
      <div v-else-if="!detail" class="run-diag__note">{{ t('engineHealth.runDiag.detail.empty') }}</div>
      <template v-else>
        <dl class="run-diag__rows">
          <div v-for="row in detailRows" :key="row.key" class="run-diag__row">
            <dt><code class="run-diag__code">{{ row.key }}</code></dt>
            <dd :class="row.warn ? 'run-diag__warn' : ''">{{ row.value }}</dd>
          </div>
        </dl>
        <pre class="run-diag__pre" data-testid="run-diag-detail-evidence">{{ JSON.stringify(detail.evidence ?? null) }}</pre>

        <div class="run-diag__head">
          <span class="run-diag__label">{{ t('engineHealth.runDiag.control.title') }}</span>
          <code class="run-diag__code">run.control</code>
        </div>
        <div class="run-diag__note">{{ t('engineHealth.runDiag.control.note') }}</div>
        <div class="run-diag__actions">
          <input
            v-model="newRunId"
            class="run-diag__input"
            type="text"
            :placeholder="t('engineHealth.runDiag.control.newRunId')"
            :aria-label="t('engineHealth.runDiag.control.newRunId')"
            data-testid="run-diag-new-run-id"
          />
          <button
            v-for="action in controlActions"
            :key="action"
            class="btn btn--sm btn--ghost"
            :disabled="controlBusy"
            :data-testid="`run-diag-control-${action}`"
            @click="runControl(action)"
          >{{ action }}</button>
        </div>
        <div v-if="controlError" class="run-diag__error" data-testid="run-diag-control-error">{{ controlError }}</div>
        <pre v-if="controlResult" class="run-diag__pre" data-testid="run-diag-control-result">{{ controlResult }}</pre>
      </template>
    </div>

    <!-- 监管器自检 -->
    <div class="run-diag__block" data-testid="run-diag-selfcheck">
      <div class="run-diag__head">
        <span class="run-diag__label">{{ t('engineHealth.runDiag.selfcheck.title') }}</span>
        <code class="run-diag__code">run.selfcheck</code>
        <button class="btn btn--sm btn--ghost" :disabled="selfcheckBusy" data-testid="run-diag-selfcheck-load" @click="loadSelfcheck">
          {{ t('engineHealth.runDiag.refresh') }}
        </button>
      </div>
      <div v-if="selfcheckError" class="run-diag__error" data-testid="run-diag-selfcheck-error">{{ selfcheckError }}</div>
      <dl v-else-if="selfcheckRows.length" class="run-diag__rows">
        <div v-for="row in selfcheckRows" :key="row.key" class="run-diag__row">
          <dt><code class="run-diag__code">{{ row.key }}</code></dt>
          <dd :class="row.warn ? 'run-diag__warn' : ''">{{ row.value }}</dd>
        </div>
      </dl>
    </div>

    <!-- 缓存对账 -->
    <div class="run-diag__block" data-testid="run-diag-cache">
      <div class="run-diag__head">
        <span class="run-diag__label">{{ t('engineHealth.runDiag.cache.title') }}</span>
        <code class="run-diag__code">cache.stats</code>
        <button class="btn btn--sm btn--ghost" :disabled="cacheBusy" data-testid="run-diag-cache-load" @click="loadCacheStats">
          {{ t('engineHealth.runDiag.refresh') }}
        </button>
      </div>
      <div v-if="cacheError" class="run-diag__error" data-testid="run-diag-cache-error">{{ cacheError }}</div>
      <template v-else-if="cacheRows.length">
        <dl class="run-diag__rows">
          <div v-for="row in cacheRows" :key="row.key" class="run-diag__row">
            <dt><code class="run-diag__code">{{ row.key }}</code></dt>
            <dd :class="row.warn ? 'run-diag__warn' : ''">{{ row.value }}</dd>
          </div>
        </dl>
        <div class="run-diag__note">{{ t('engineHealth.runDiag.cache.note') }}</div>
      </template>
    </div>

    <!-- 冻结前缀检查器 -->
    <div class="run-diag__block" data-testid="run-diag-context">
      <div class="run-diag__head">
        <span class="run-diag__label">{{ t('engineHealth.runDiag.context.title') }}</span>
        <code class="run-diag__code">context.inspect</code>
        <button class="btn btn--sm btn--ghost" :disabled="contextBusy" data-testid="run-diag-context-load" @click="loadContextInspect">
          {{ t('engineHealth.runDiag.refresh') }}
        </button>
      </div>
      <div v-if="contextError" class="run-diag__error" data-testid="run-diag-context-error">{{ contextError }}</div>
      <template v-else-if="contextRows.length">
        <dl class="run-diag__rows">
          <div v-for="row in contextRows" :key="row.key" class="run-diag__row">
            <dt><code class="run-diag__code">{{ row.key }}</code></dt>
            <dd>{{ row.value }}</dd>
          </div>
        </dl>
        <div v-if="contextNote" class="run-diag__note">{{ contextNote }}</div>
      </template>
    </div>

    <!-- 知识库重建 -->
    <div class="run-diag__block" data-testid="run-diag-kb">
      <div class="run-diag__head">
        <span class="run-diag__label">{{ t('engineHealth.runDiag.kb.title') }}</span>
        <code class="run-diag__code">kb.rebuild / kb.rebuild.status</code>
      </div>
      <div class="run-diag__actions">
        <select v-model="kbScope" class="run-diag__input" :aria-label="t('engineHealth.runDiag.kb.scope')" data-testid="run-diag-kb-scope">
          <option value="stale_only">stale_only</option>
          <option value="all">all</option>
        </select>
        <label class="run-diag__check">
          <input v-model="kbDryRun" type="checkbox" data-testid="run-diag-kb-dryrun" />
          <span>{{ t('engineHealth.runDiag.kb.dryRun') }}</span>
        </label>
        <input
          v-model="kbBudget"
          class="run-diag__input run-diag__input--narrow"
          type="number"
          :placeholder="t('engineHealth.runDiag.kb.budget')"
          :aria-label="t('engineHealth.runDiag.kb.budget')"
          data-testid="run-diag-kb-budget"
        />
        <button class="btn btn--sm btn--ghost" :disabled="kbBusy" data-testid="run-diag-kb-start" @click="startKbRebuild">
          {{ t('engineHealth.runDiag.kb.start') }}
        </button>
        <button class="btn btn--sm btn--ghost" :disabled="kbStatusBusy" data-testid="run-diag-kb-status" @click="loadKbStatus">
          {{ t('engineHealth.runDiag.kb.status') }}
        </button>
      </div>
      <div v-if="kbError" class="run-diag__error" data-testid="run-diag-kb-error">{{ kbError }}</div>
      <div v-if="kbStatusError" class="run-diag__error" data-testid="run-diag-kb-status-error">{{ kbStatusError }}</div>
      <dl v-if="kbRows.length" class="run-diag__rows">
        <div v-for="row in kbRows" :key="row.key" class="run-diag__row">
          <dt><code class="run-diag__code">{{ row.key }}</code></dt>
          <dd :class="row.warn ? 'run-diag__warn' : ''">{{ row.value }}</dd>
        </div>
      </dl>
      <pre v-if="kbStatus" class="run-diag__pre" data-testid="run-diag-kb-status-result">{{ JSON.stringify(kbStatus, null, 2) }}</pre>
      <pre v-if="kbResultText" class="run-diag__pre" data-testid="run-diag-kb-result">{{ kbResultText }}</pre>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRpcStore } from '@/stores/rpc'
import TaskRunRow from '@/components/task/TaskRunRow.vue'

const rpc = useRpcStore()
const { t } = useI18n()

interface RunCard {
  runId: string
  kind?: string | null
  state?: string | null
  badge?: string | null
  stallCode?: string | null
  stallReason?: string | null
  silenceSeconds?: number | null
  thresholdMs?: number | null
  noEvidence?: boolean
  isTerminal?: boolean
  actions?: string[]
  evidence?: unknown
  retryGate?: { allowed?: boolean; code?: string; reason?: string; resumeOnly?: boolean } | null
  [key: string]: unknown
}

interface ReadingRow { key: string; value: string; warn?: boolean }

/** `run.control` 只接受这三个动作；卡片上的 resume/detach/viewTranscript 不在本 RPC 面。 */
const CONTROL_ACTIONS = ['terminate', 'retry', 'reassign'] as const

const cards = ref<RunCard[]>([])
/** Display-only clock; liveness/failure is never derived from this value. */
const diagnosticNowMs = ref(Date.now())
const cardsLoaded = ref(false)
const cardsBusy = ref(false)
const cardsError = ref('')
const detail = ref<RunCard | null>(null)
const detailBusy = ref(false)
const detailError = ref('')
const newRunId = ref('')
const controlBusy = ref(false)
const controlError = ref('')
const controlResult = ref('')
const selfcheck = ref<Record<string, unknown> | null>(null)
const selfcheckBusy = ref(false)
const selfcheckError = ref('')
const cacheStats = ref<Record<string, unknown> | null>(null)
const cacheBusy = ref(false)
const cacheError = ref('')
const contextReport = ref<Record<string, unknown> | null>(null)
const contextBusy = ref(false)
const contextError = ref('')
const kbScope = ref<'stale_only' | 'all'>('stale_only')
const kbDryRun = ref(true)
const kbBudget = ref<number | ''>('')
const kbBusy = ref(false)
const kbError = ref('')
const kbResult = ref<Record<string, unknown> | null>(null)
const kbStatus = ref<Record<string, unknown> | null>(null)
const kbStatusBusy = ref(false)
const kbStatusError = ref('')

function describeError(e: unknown): string {
  const err = e as { code?: unknown; message?: unknown } | null
  const message = typeof err?.message === 'string' ? err.message : String(e)
  const code = typeof err?.code === 'string' || typeof err?.code === 'number' ? String(err.code) : ''
  return code ? `${code}: ${message}` : message
}

function failure(method: string, e: unknown): string {
  return t('engineHealth.runDiag.failed', { method, reason: describeError(e) })
}

/**
 * 这些 core RPC 的业务拒绝经常放在正常 response payload 的 `ok:false` 里，
 * 而不是协议层 error。只 catch reject 会把拒绝误画成空列表或成功回执。
 * KB 完整报告没有 `ok` 字段，因此这里只拒绝显式 `false`，不要求 `ok === true`。
 */
function ensureRpcOk<T>(method: string, data: T): T {
  if (!data || typeof data !== 'object' || (data as { ok?: unknown }).ok !== false) return data
  const payload = data as { code?: unknown; message?: unknown; error?: unknown }
  const nestedError = payload.error && typeof payload.error === 'object'
    ? payload.error as { code?: unknown; message?: unknown }
    : null
  const rawMessage = payload.message
    ?? (typeof payload.error === 'string' ? payload.error : nestedError?.message)
  const rawCode = payload.code ?? nestedError?.code
  const error = new Error(
    typeof rawMessage === 'string' && rawMessage ? rawMessage : `${method} returned ok:false`,
  ) as Error & { code?: string | number }
  if (typeof rawCode === 'string' || typeof rawCode === 'number') error.code = rawCode
  throw error
}

function text(value: unknown): string {
  if (value === null || value === undefined || value === '') return '—'
  if (typeof value === 'object') return JSON.stringify(value)
  return String(value)
}

function pick(source: unknown, path: string): unknown {
  return path.split('.').reduce<unknown>((acc, key) => {
    if (acc && typeof acc === 'object') return (acc as Record<string, unknown>)[key]
    return undefined
  }, source)
}

function rowsFrom(source: unknown, paths: string[]): ReadingRow[] {
  return paths.map((path) => ({ key: path, value: text(pick(source, path)) }))
}

async function loadCards() {
  if (cardsBusy.value) return
  cardsBusy.value = true
  cardsError.value = ''
  try {
    const data = ensureRpcOk('run.liveness.list', await rpc.call<{ cards?: RunCard[] }>('run.liveness.list', { limit: 50 }))
    cards.value = Array.isArray(data?.cards) ? data.cards : []
    diagnosticNowMs.value = Date.now()
    cardsLoaded.value = true
  } catch (e) {
    cardsError.value = failure('run.liveness.list', e)
  } finally {
    cardsBusy.value = false
  }
}

async function loadCard(runId: string) {
  if (detailBusy.value) return
  detailBusy.value = true
  detailError.value = ''
  controlError.value = ''
  controlResult.value = ''
  try {
    const data = ensureRpcOk('run.liveness.get', await rpc.call<{ card?: RunCard }>('run.liveness.get', { runId }))
    detail.value = data?.card ?? null
  } catch (e) {
    detail.value = null
    detailError.value = failure('run.liveness.get', e)
  } finally {
    detailBusy.value = false
  }
}

const controlActions = computed(() => {
  const offered = detail.value?.actions ?? []
  return CONTROL_ACTIONS.filter(action => offered.includes(action))
})

const detailRows = computed<ReadingRow[]>(() => {
  const card = detail.value
  if (!card) return []
  const rows = rowsFrom(card, [
    'runId', 'kind', 'state', 'badge', 'stallCode', 'stallReason',
    'silenceSeconds', 'thresholdMs', 'isTerminal', 'noEvidence',
    'retryGate.allowed', 'retryGate.code', 'retryGate.reason',
  ])
  return rows.map(row => ({ ...row, warn: row.key === 'noEvidence' && row.value === 'true' }))
})

async function runControl(action: string) {
  const runId = detail.value?.runId
  if (!runId || controlBusy.value) return
  controlBusy.value = true
  controlError.value = ''
  controlResult.value = ''
  try {
    const params: Record<string, unknown> = { runId, action, actor: 'webui' }
    if (action === 'retry' || action === 'reassign') params.newRunId = newRunId.value.trim()
    // 写操作不得进入断线 outbox：自动重放可能对同一 run 重复执行控制动作。
    const data = ensureRpcOk('run.control', await rpc.call<Record<string, unknown>>(
      'run.control', params, { queue: false },
    ))
    controlResult.value = JSON.stringify(data)
    await loadCards()
  } catch (e) {
    controlError.value = failure('run.control', e)
  } finally {
    controlBusy.value = false
  }
}

async function loadSelfcheck() {
  if (selfcheckBusy.value) return
  selfcheckBusy.value = true
  selfcheckError.value = ''
  try {
    selfcheck.value = ensureRpcOk('run.selfcheck', await rpc.call<Record<string, unknown>>('run.selfcheck', {}))
  } catch (e) {
    selfcheck.value = null
    selfcheckError.value = failure('run.selfcheck', e)
  } finally {
    selfcheckBusy.value = false
  }
}

const selfcheckRows = computed<ReadingRow[]>(() => {
  if (!selfcheck.value) return []
  const rows = rowsFrom(selfcheck.value, [
    'liveness.available', 'liveness.error', 'liveness.unfinished', 'liveness.running', 'liveness.queued',
    'liveness.stalled', 'liveness.blocked',
    'liveness.thresholdsMs.modelStream', 'liveness.thresholdsMs.tool',
    'liveness.thresholdsMs.subagent', 'liveness.thresholdsMs.shell', 'supervisor.intervalSecs',
    'toolLedger.harnessItemRowsTotal', 'toolLedger.e4Available', 'toolLedger.note',
  ])
  return rows.map(row => ({
    ...row,
    warn: (row.key === 'toolLedger.e4Available' && row.value === 'false')
      || (row.key === 'liveness.available' && row.value === 'false')
      || (row.key === 'liveness.error' && row.value !== '—'),
  }))
})

async function loadCacheStats() {
  if (cacheBusy.value) return
  cacheBusy.value = true
  cacheError.value = ''
  try {
    cacheStats.value = ensureRpcOk('cache.stats', await rpc.call<Record<string, unknown>>('cache.stats', {}))
  } catch (e) {
    cacheStats.value = null
    cacheError.value = failure('cache.stats', e)
  } finally {
    cacheBusy.value = false
  }
}

const cacheRows = computed<ReadingRow[]>(() => {
  if (!cacheStats.value) return []
  const rows = rowsFrom(cacheStats.value, [
    'reconcile.identity', 'reconcile.calls', 'reconcile.total_input_tokens',
    'reconcile.cached_tokens', 'reconcile.creation_tokens', 'reconcile.miss_tokens',
    'reconcile.new_content_tokens', 'reconcile.compaction_repay_tokens',
    'reconcile.ttl_repay_tokens', 'reconcile.residual', 'reconcile.residual_ok',
    'reconcile.nosample', 'reconcile.health.band', 'reconcile.health.coverage_pct',
    'frozen_prefix_tokens', 'pending_repay_tokens',
  ])
  return rows.map(row => ({
    ...row,
    warn: (row.key === 'reconcile.nosample' && row.value === 'true')
      || (row.key === 'reconcile.residual_ok' && row.value === 'false'),
  }))
})

async function loadContextInspect() {
  if (contextBusy.value) return
  contextBusy.value = true
  contextError.value = ''
  try {
    contextReport.value = ensureRpcOk('context.inspect', await rpc.call<Record<string, unknown>>('context.inspect', {}))
  } catch (e) {
    contextReport.value = null
    contextError.value = failure('context.inspect', e)
  } finally {
    contextBusy.value = false
  }
}

const contextRows = computed<ReadingRow[]>(() => {
  if (!contextReport.value) return []
  return rowsFrom(contextReport.value, ['mode', 'frozenPrefixTokens', 'capability'])
})

const contextNote = computed(() => text(pick(contextReport.value, 'note')))

async function startKbRebuild() {
  if (kbBusy.value) return
  kbBusy.value = true
  kbError.value = ''
  kbResult.value = null
  try {
    const params: Record<string, unknown> = { scope: kbScope.value, dryRun: kbDryRun.value }
    if (kbBudget.value !== '' && Number.isFinite(Number(kbBudget.value))) {
      params.budget = Number(kbBudget.value)
    }
    // 与 run.control 同理：重建是写操作，断线后绝不自动重放。
    kbResult.value = ensureRpcOk('kb.rebuild', await rpc.call<Record<string, unknown>>(
      'kb.rebuild', params, { queue: false },
    ))
  } catch (e) {
    kbError.value = failure('kb.rebuild', e)
  } finally {
    kbBusy.value = false
  }
}

async function loadKbStatus() {
  if (kbStatusBusy.value) return
  kbStatusBusy.value = true
  kbStatusError.value = ''
  try {
    kbStatus.value = ensureRpcOk('kb.rebuild.status', await rpc.call<Record<string, unknown>>('kb.rebuild.status', {}))
  } catch (e) {
    kbStatus.value = null
    kbStatusError.value = failure('kb.rebuild.status', e)
  } finally {
    kbStatusBusy.value = false
  }
}

const kbRows = computed<ReadingRow[]>(() => {
  const rows: ReadingRow[] = []
  if (kbStatus.value) {
    rows.push(...rowsFrom(kbStatus.value, [
      'pendingDrift', 'markerPath', 'autoRebuildEnabled', 'indexPath',
      'checkpoint.scope', 'checkpoint.processed',
    ]))
  }
  if (kbResult.value) {
    rows.push(...rowsFrom(kbResult.value, [
      'scope', 'dry_run', 'dryRun', 'planned', 'attempted', 'deferred', 'resumedSkipped',
      'drifts_after', 'needs_rebuild_after', 'missing_after', 'marker_cleared',
      'checkpoint_cleared', 'truncated', 'elapsed_ms', 'elapsedMs', 'elapsedMsTotal',
      'persisted', 'failed', 'error', 'message',
    ]))
  }
  const result = kbResult.value
  const dryRun = result?.dry_run === true || result?.dryRun === true
  const failedPaths = result?.failed
  return rows.map(row => ({
    ...row,
    // dry-run 报告里的 error 是“只列计划、未改索引”的说明，不是执行失败。
    warn: (row.key === 'error' && row.value !== '—' && !dryRun)
      || (row.key === 'persisted' && row.value === 'false')
      || (row.key === 'failed' && Array.isArray(failedPaths) && failedPaths.length > 0),
  }))
})

const kbResultText = computed(() => {
  if (!kbResult.value) return ''
  // 完整返回（含 message / paths / persisted 等分支差异）都展示，不裁剪成三个可能不存在的数组。
  return JSON.stringify(kbResult.value, null, 2)
})
</script>

<style scoped>
.run-diag {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}

.run-diag__title {
  font-size: var(--fs-sm);
  font-weight: 600;
}

.run-diag__block {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-surface);
}

.run-diag__head {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.run-diag__label {
  font-size: var(--fs-sm);
  font-weight: 600;
}

.run-diag__code {
  font-size: var(--fs-xs);
  color: var(--text-muted);
}

.run-diag__note {
  font-size: var(--fs-xs);
  color: var(--text-muted);
}

.run-diag__error {
  font-size: var(--fs-xs);
  color: var(--danger);
}

.run-diag__warn {
  color: var(--warn);
}

.run-diag__pill {
  margin-inline-start: var(--sp-2);
  font-size: var(--fs-xs);
  color: var(--warn);
}

.run-diag__table {
  width: 100%;
  border-collapse: collapse;
  font-size: var(--fs-xs);
}

.run-diag__table td {
  padding: var(--sp-2);
  border-top: 1px solid var(--border);
  vertical-align: top;
}

.run-diag__rows {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  margin: 0;
}

.run-diag__row {
  display: flex;
  gap: var(--sp-2);
  font-size: var(--fs-xs);
}

.run-diag__row dt {
  min-width: 180px;
}

.run-diag__row dd {
  margin: 0;
  overflow-wrap: anywhere;
}

.run-diag__actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.run-diag__check {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  font-size: var(--fs-xs);
}

.run-diag__input {
  font-size: var(--fs-xs);
  padding: var(--sp-2);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-lg);
  background: var(--bg-surface);
  color: var(--text);
}

.run-diag__input--narrow {
  max-width: 120px;
}

.run-diag__pre {
  margin: 0;
  font-size: var(--fs-xs);
  color: var(--text-muted);
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}
</style>
