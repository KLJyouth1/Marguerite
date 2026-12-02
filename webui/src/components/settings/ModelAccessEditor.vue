<template>
  <section class="access-editor" aria-labelledby="access-editor-title">
    <header class="access-editor__header">
      <div>
        <h3 id="access-editor-title">{{ t('settings.modelAccess.title') }}</h3>
        <p>{{ t('settings.modelAccess.subtitle') }}</p>
      </div>
      <span class="access-editor__state" data-testid="access-status">{{ statusText }}</span>
    </header>

    <div v-if="issues.length" class="access-editor__issues" role="alert">
      <p v-for="issue in issues" :key="`${issue.field}-${issue.message}`">
        <strong>{{ issue.field }}</strong> · {{ issue.message }}
      </p>
    </div>

    <details open class="access-editor__section">
      <summary>{{ t('settings.modelAccess.section.required') }}</summary>
      <div class="access-editor__grid">
        <label>Provider<input v-model.trim="draft.profile.provider" class="control-input" data-testid="access-provider"></label>
        <label>{{ t('settings.modelAccess.field.wireApi') }}
          <select v-model="draft.profile.wire_api" class="control-input" data-testid="access-wire-api">
            <option value="chat">Chat Completions</option>
            <option value="responses">Responses</option>
          </select>
        </label>
        <label class="access-editor__wide">Base URL<input v-model.trim="draft.profile.base_url" class="control-input" data-testid="access-base-url"></label>
        <label>{{ t('settings.modelAccess.field.model') }}<input v-model.trim="draft.profile.model" class="control-input" data-testid="access-model"></label>
        <label>{{ t('settings.modelAccess.field.schemaVersion') }}<input v-model.number="draft.access.schema_version" class="control-input" type="number" min="1" data-testid="access-schema-version"></label>
        <label>Revision<input v-model.trim="draft.access.revision" class="control-input" placeholder="provider:… / weights-sha256:… / surrogate:…" data-testid="access-revision"></label>
        <label>{{ t('settings.modelAccess.field.quantization') }}<input v-model.trim="draft.access.quantization" class="control-input" placeholder="provider-managed / Q4_K_M / none" data-testid="access-quantization"></label>
        <label>{{ t('settings.modelAccess.field.contextDefault') }}<input v-model.number="draft.profile.capability.context.default_tokens" class="control-input" type="number" min="1" data-testid="access-context-default"></label>
        <label>{{ t('settings.modelAccess.field.contextMax') }}<input v-model.number="draft.profile.capability.context.max_tokens" class="control-input" type="number" min="1" data-testid="access-context-max"></label>
        <label>{{ t('settings.modelAccess.field.outputMax') }}<input v-model.number="draft.profile.capability.context.max_output_tokens" class="control-input" type="number" min="1" data-testid="access-output-max"></label>
        <label>{{ t('settings.modelAccess.field.ttl') }}<input v-model.number="draft.access.probe_ttl_secs" class="control-input" type="number" :min="TTL_MIN_SECS" :max="TTL_MAX_SECS" data-testid="access-ttl"></label>
        <label>{{ t('settings.modelAccess.field.apiKey') }}<input v-model="apiKey" class="control-input" type="password" autocomplete="off" data-testid="access-api-key"></label>
      </div>
    </details>

    <details class="access-editor__section">
      <summary>{{ t('settings.modelAccess.section.optional') }}</summary>
      <div class="access-editor__grid">
        <label>{{ t('settings.modelAccess.field.thinkingProtocol') }}
          <select v-model="draft.profile.capability.thinking.protocol" class="control-input" data-testid="access-thinking-protocol">
            <option value="disabled">{{ t('settings.modelAccess.option.thinkingDisabled') }}</option>
            <option value="reasoning_effort">reasoning_effort</option>
            <option value="responses_reasoning">Responses reasoning</option>
            <option value="anthropic_thinking">Anthropic thinking</option>
            <option value="qwen_thinking">Qwen thinking</option>
            <option value="glm_thinking">GLM thinking</option>
          </select>
        </label>
        <label>{{ t('settings.modelAccess.field.thinkingBilling') }}
          <select v-model="draft.profile.capability.thinking.reasoning_billing" class="control-input">
            <option value="unknown">{{ t('settings.modelAccess.option.unknown') }}</option>
            <option value="included_in_output">{{ t('settings.modelAccess.option.billingIncluded') }}</option>
            <option value="separate">{{ t('settings.modelAccess.option.billingSeparate') }}</option>
          </select>
        </label>
        <label>{{ t('settings.modelAccess.field.cacheSemantics') }}
          <select v-model="draft.profile.capability.cache.semantics" class="control-input" data-testid="access-cache-semantics">
            <option value="unknown">{{ t('settings.modelAccess.option.unknown') }}</option>
            <option value="automatic">{{ t('settings.modelAccess.option.cacheAutomatic') }}</option>
            <option value="explicit_breakpoints">{{ t('settings.modelAccess.option.cacheExplicit') }}</option>
            <option value="disabled">{{ t('settings.modelAccess.option.disabled') }}</option>
          </select>
        </label>
        <label>{{ t('settings.modelAccess.field.currency') }}<input v-model.trim="draft.access.pricing.currency" class="control-input" data-testid="access-currency"></label>
        <label>{{ t('settings.modelAccess.field.priceInput') }}<input v-model.number="draft.access.pricing.input_per_million" class="control-input" type="number" min="0" step="any"></label>
        <label>{{ t('settings.modelAccess.field.priceOutput') }}<input v-model.number="draft.access.pricing.output_per_million" class="control-input" type="number" min="0" step="any"></label>
        <label>{{ t('settings.modelAccess.field.priceCacheRead') }}<input v-model.number="draft.access.pricing.cache_read_per_million" class="control-input" type="number" min="0" step="any"></label>
        <label>{{ t('settings.modelAccess.field.priceCacheWrite') }}<input v-model.number="draft.access.pricing.cache_write_per_million" class="control-input" type="number" min="0" step="any"></label>
      </div>

      <div class="access-editor__efforts">
        <div v-for="effort in EFFORTS" :key="effort" class="access-editor__effort">
          <label>
            <input type="checkbox" :checked="effortIncluded(effort)" @change="toggleEffort(effort)">
            {{ effort }}
          </label>
          <input v-if="effortIncluded(effort)" v-model.trim="mappingFor(effort).effort" class="control-input" :placeholder="t('settings.modelAccess.placeholder.wireEffort')" :aria-label="`${effort} wire effort`">
          <input v-if="effortIncluded(effort)" v-model.number="mappingFor(effort).budget_tokens" class="control-input" type="number" min="1" :placeholder="t('settings.modelAccess.placeholder.budgetTokens')" :aria-label="`${effort} budget tokens`">
        </div>
      </div>
      <label class="access-editor__json">{{ t('settings.modelAccess.field.priceWindows') }}
        <textarea v-model="priceWindowsText" class="control-input" rows="3" spellcheck="false" data-testid="access-price-windows"></textarea>
      </label>
    </details>

    <details open class="access-editor__section">
      <summary>{{ t('settings.modelAccess.section.candidates') }}</summary>
      <p class="access-editor__hint">{{ t('settings.modelAccess.hint.candidates') }}</p>
      <div class="access-editor__candidates">
        <label v-for="candidate in EXTRA_CANDIDATES" :key="candidate.key">
          <input type="checkbox" :checked="candidateIncluded(candidate.key)" :data-testid="`access-candidate-${candidate.key}`" @change="toggleCandidate(candidate.key)">
          <span>{{ t(`settings.modelAccess.candidate.${candidate.key}.label`) }}</span>
          <small>{{ t(`settings.modelAccess.candidate.${candidate.key}.impact`) }}</small>
        </label>
      </div>
    </details>

    <div class="access-editor__actions">
      <button type="button" class="btn" :disabled="busy !== ''" data-testid="access-probe" @click="void runProbe()">
        {{ busy === 'probe' ? t('settings.modelAccess.action.probing') : t('settings.modelAccess.action.probe') }}
      </button>
      <button type="button" class="btn btn--primary" :disabled="busy !== ''" data-testid="access-save" @click="void save()">
        {{ busy === 'save' ? t('settings.modelAccess.action.saving') : t('settings.modelAccess.action.save') }}
      </button>
      <span v-if="busy === 'probe'" class="access-editor__hint">{{ t('settings.modelAccess.hint.probeRunning') }}</span>
    </div>

    <section v-if="draft.access.probe" class="access-editor__report" :aria-label="t('settings.modelAccess.aria.textProbe')">
      <header>
        <h4>{{ t('settings.modelAccess.textPrereq') }}</h4>
        <span>{{ stateLabel(draft.access.probe.text.state) }}<template v-if="evidenceExpired"> · {{ t('settings.modelAccess.evidenceExpiredTag') }}</template></span>
      </header>
      <dl class="access-editor__usage" data-testid="access-usage">
        <div><dt>{{ t('settings.modelAccess.row.requestedModel') }}</dt><dd>{{ draft.access.probe.requested_model }}</dd></div>
        <div><dt>{{ t('settings.modelAccess.row.actualModel') }}</dt><dd>{{ draft.access.probe.actual_model || t('settings.modelAccess.option.unknown') }}</dd></div>
        <div><dt>{{ t('settings.modelAccess.row.routed') }}</dt><dd>{{ routedLabel }}</dd></div>
        <div><dt>{{ t('settings.modelAccess.row.firstToken') }}</dt><dd>{{ durationLabel(draft.access.probe.text.first_token_ms) }}</dd></div>
        <div><dt>{{ t('settings.modelAccess.row.totalDuration') }}</dt><dd>{{ durationLabel(draft.access.probe.text.evidence.duration_ms) }}</dd></div>
        <div><dt>finish_reason</dt><dd>{{ draft.access.probe.text.finish_reason || t('settings.modelAccess.common.notReturned') }}</dd></div>
        <div><dt>usage</dt><dd>{{ usageLabel }}</dd></div>
      </dl>
      <p class="access-editor__evidence">
        {{ draft.access.probe.text.evidence.request_summary }} · HTTP {{ draft.access.probe.text.evidence.http_status ?? '—' }}
        <template v-if="draft.access.probe.text.evidence.provider_code"> · {{ draft.access.probe.text.evidence.provider_code }}</template>
      </p>
    </section>

    <section class="access-editor__matrix" :aria-label="t('settings.modelAccess.aria.matrix')">
      <div class="access-editor__matrix-head">
        <h4>{{ t('settings.modelAccess.matrix.title') }}</h4>
        <span>{{ t('settings.modelAccess.matrix.hint') }}</span>
      </div>
      <div v-for="row in evidenceRows" :key="row.key" class="access-editor__evidence-row" :data-testid="`access-evidence-${row.key}`">
        <div>
          <strong>{{ row.label }}</strong>
          <small>{{ row.key }}</small>
        </div>
        <span>{{ stateLabel(row.observation?.state) }}</span>
        <span>{{ failureLabel(row.observation?.failure) }}</span>
        <details>
          <summary>{{ t('settings.modelAccess.section.evidence') }}</summary>
          <template v-if="row.observation">
            <p>{{ row.observation.evidence.request_summary }}</p>
            <p>
              {{ formatTime(row.observation.evidence.probed_at_ms) }} · HTTP {{ row.observation.evidence.http_status ?? '—' }}
              · {{ row.observation.evidence.provider_code || t('settings.modelAccess.evidence.noCode') }} · {{ row.observation.evidence.sample || t('settings.modelAccess.evidence.notSampled') }}
            </p>
            <p v-if="row.observation.accepted_value">{{ t('settings.modelAccess.evidence.accepted') }} {{ row.observation.accepted_value }}</p>
            <p v-if="row.observation.detail">{{ row.observation.detail }}</p>
          </template>
          <p v-else>{{ t('settings.modelAccess.evidence.none') }}</p>
        </details>
      </div>
    </section>
  </section>
</template>

<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRpcStore } from '@/stores/rpc'
import {
  emptyAccess,
  type AccessModelProfile,
  type ModelAccessRecord,
  type ModelProbeReport,
  type PriceWindow,
  type ProbeObservation,
  type ValidationIssue,
} from '@/types/modelAccess'

const props = defineProps<{
  profile: AccessModelProfile
  access?: ModelAccessRecord | null
  apiKey?: string
}>()
const emit = defineEmits<{ saved: [payload: unknown] }>()

const { t, te } = useI18n()

// 证据 TTL 的合法区间：60 秒（低于它就是即时过期，等于没测）到 7 天
// （超过 7 天，实测结论已经不能代表当前模型行为了）。校验与输入框共用同一对常量。
const TTL_MIN_SECS = 60
const TTL_MAX_SECS = 7 * 24 * 60 * 60

const EFFORTS = ['off', 'normal', 'deep', 'xhigh', 'max'] as const
// 只留 key：文案走 `settings.modelAccess.candidate.<key>.label|impact`，
// 六语言齐平由 check-i18n 守住。
const EXTRA_CANDIDATES = [
  { key: 'tool_calls' },
  { key: 'parallel_tool_calls' },
  { key: 'strict_schema' },
  { key: 'cache_breakpoints' },
  { key: 'thinking' },
] as const
const MODALITIES = [
  'image_input',
  'image_output',
  'audio_input',
  'audio_output',
  'video_input',
  'video_output',
] as const
function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T
}

function normalizeProfile(profile: AccessModelProfile): AccessModelProfile {
  const result = clone(profile)
  result.kind = String(result.kind || 'custom').toLowerCase()
  result.wire_api = result.wire_api || 'chat'
  result.capabilities = {
    ...(result.capabilities || {}),
    declared: result.capabilities?.declared ?? false,
    text: result.capabilities?.text ?? true,
  }
  result.capability = result.capability || {} as AccessModelProfile['capability']
  result.capability.context = {
    ...(result.capability.context || {}),
    default_tokens: result.capability.context?.default_tokens ?? 0,
    max_tokens: result.capability.context?.max_tokens ?? 0,
    max_output_tokens: result.capability.context?.max_output_tokens ?? 0,
    activation: result.capability.context?.activation || { kind: 'automatic' },
    expanded: result.capability.context?.expanded ?? false,
  }
  result.capability.thinking = {
    ...(result.capability.thinking || {}),
    protocol: result.capability.thinking?.protocol || 'disabled',
    efforts: result.capability.thinking?.efforts || {},
    reasoning_billing: result.capability.thinking?.reasoning_billing || 'unknown',
  }
  result.capability.cache = {
    ...(result.capability.cache || {}),
    semantics: result.capability.cache?.semantics || 'unknown',
  }
  return result
}

function normalizeAccess(access?: ModelAccessRecord | null): ModelAccessRecord {
  const fallback = emptyAccess()
  if (!access) return fallback
  return {
    ...fallback,
    ...clone(access),
    pricing: { ...fallback.pricing, ...(clone(access).pricing || {}), windows: clone(access).pricing?.windows || [] },
    probe_candidates: [...(access.probe_candidates || [])],
    probe: access.probe || null,
  }
}

const draft = reactive({
  profile: normalizeProfile(props.profile),
  access: normalizeAccess(props.access),
})
const priceWindowsText = ref(JSON.stringify(draft.access.pricing.windows, null, 2))
const apiKey = ref(props.apiKey || '')
const busy = ref<'' | 'probe' | 'save'>('')
const connected = ref(false)
// 存 key 而不是成品文案：语言切换时随 t() 重算，不会留下旧语言的残影。
const savedState = ref<{ key: string, params?: Record<string, unknown> }>({ key: 'status.unverified' })
const issues = ref<ValidationIssue[]>([])
const rpc = useRpcStore()

const statusText = computed(() => (connected.value
  ? t('settings.modelAccess.status.connected')
  : t(`settings.modelAccess.${savedState.value.key}`, savedState.value.params || {})))
const evidenceExpired = computed(() => {
  const report = draft.access.probe
  if (!report) return false
  const at = report.text.evidence.probed_at_ms
  return !at || Date.now() - at > draft.access.probe_ttl_secs * 1000
})
const routedLabel = computed(() => {
  const routed = draft.access.probe?.routed_to_other_model
  return routed == null
    ? t('settings.modelAccess.option.unknown')
    : routed ? t('settings.modelAccess.status.routedYes') : t('settings.modelAccess.status.routedNo')
})
const usageLabel = computed(() => {
  const usage = draft.access.probe?.text.usage
  if (!usage) return t('settings.modelAccess.common.notReturned')
  return t('settings.modelAccess.usage', {
    input: usage.input_tokens ?? '—',
    output: usage.output_tokens ?? '—',
    cached: usage.cached_input_tokens ?? '—',
    reasoning: usage.reasoning_tokens ?? '—',
  })
})

function localValidation(): boolean {
  const next: ValidationIssue[] = []
  const require = (field: string, message: string, invalid: boolean) => {
    if (invalid) next.push({ field, code: 'required', message })
  }
  require('model', t('settings.modelAccess.validation.modelRequired'), !draft.profile.model.trim())
  require('provider', t('settings.modelAccess.validation.providerRequired'), !draft.profile.provider.trim())
  require('base_url', t('settings.modelAccess.validation.baseUrlRequired'), !draft.profile.base_url.trim())
  try {
    const url = new URL(draft.profile.base_url)
    require('base_url', t('settings.modelAccess.validation.scheme'), !['http:', 'https:'].includes(url.protocol))
  } catch (error) {
    console.warn('[model-access] base_url 不是合法 URL，按必填错误上报', draft.profile.base_url, error)
    require('base_url', t('settings.modelAccess.validation.invalidUrl'), true)
  }
  require('revision', t('settings.modelAccess.validation.revisionRequired'), !draft.access.revision.trim())
  require('quantization', t('settings.modelAccess.validation.quantizationRequired'), !draft.access.quantization.trim() || draft.access.quantization === 'unknown')
  require('context.default_tokens', t('settings.modelAccess.validation.defaultTokens'), draft.profile.capability.context.default_tokens <= 0)
  require('context.max_tokens', t('settings.modelAccess.validation.maxTokens'), draft.profile.capability.context.max_tokens < draft.profile.capability.context.default_tokens)
  require('context.max_output_tokens', t('settings.modelAccess.validation.maxOutput'), draft.profile.capability.context.max_output_tokens <= 0)
  require('probe_ttl_secs', t('settings.modelAccess.validation.ttl'), draft.access.probe_ttl_secs < TTL_MIN_SECS || draft.access.probe_ttl_secs > TTL_MAX_SECS)
  try {
    const windows = JSON.parse(priceWindowsText.value || '[]') as unknown
    if (!Array.isArray(windows)) throw new Error('not array')
    if (JSON.stringify(windows) !== JSON.stringify(draft.access.pricing.windows)) {
      draft.access.pricing.windows = windows as PriceWindow[]
    }
  } catch (error) {
    console.warn('[model-access] pricing.windows 不是合法 JSON，按字段错误上报', priceWindowsText.value, error)
    next.push({ field: 'pricing.windows', code: 'invalid_json', message: t('settings.modelAccess.validation.pricingJson') })
  }
  issues.value = next
  if (next.length) {
    connected.value = false
    savedState.value = { key: 'status.fixRequired' }
  }
  return next.length === 0
}

function payload() {
  return {
    profile: clone(draft.profile),
    access: clone(draft.access),
    apiKey: apiKey.value || undefined,
    keepCurrentSecret: true,
  }
}

async function runProbe() {
  if (busy.value || !localValidation()) return
  busy.value = 'probe'
  connected.value = false
  savedState.value = { key: 'status.validating' }
  try {
    const validation = await rpc.call<{ ok?: boolean, valid?: boolean, issues?: ValidationIssue[], error?: string }>('models.access.validate', payload())
    if (validation?.ok === false) throw new Error(validation.error || t('settings.modelAccess.validation.localFailed'))
    if (!validation?.valid) {
      issues.value = validation?.issues || []
      savedState.value = { key: 'status.invalid' }
      return
    }
    savedState.value = { key: 'status.probing' }
    const response = await rpc.call<{ ok?: boolean, connected?: boolean, report?: ModelProbeReport, error?: string }>('models.access.probe', payload())
    if (response?.ok === false) throw new Error(response.error || t('settings.modelAccess.validation.probeFailed'))
    if (response?.report) draft.access.probe = response.report
    connected.value = response?.connected === true && !evidenceExpired.value
    savedState.value = connected.value ? { key: 'status.connected' } : { key: 'status.probeUnsuccessful' }
  } catch (error) {
    connected.value = false
    savedState.value = { key: 'status.unverifiedError', params: { message: error instanceof Error ? error.message : String(error) } }
  } finally {
    busy.value = ''
  }
}

async function save() {
  if (busy.value || !localValidation()) return
  busy.value = 'save'
  try {
    const response = await rpc.call<{ ok?: boolean, connected?: boolean, status?: string, error?: string }>('models.access.save', payload())
    if (response?.ok === false) throw new Error(response.error || t('settings.modelAccess.status.saveFailed'))
    connected.value = response?.connected === true
    savedState.value = connected.value ? { key: 'status.connected' } : { key: 'status.saved' }
    emit('saved', response)
  } catch (error) {
    connected.value = false
    savedState.value = { key: 'status.saveFailedError', params: { message: error instanceof Error ? error.message : String(error) } }
  } finally {
    busy.value = ''
  }
}

function effortIncluded(effort: string): boolean {
  return Boolean(draft.profile.capability.thinking.efforts[effort as keyof typeof draft.profile.capability.thinking.efforts])
}

function mappingFor(effort: string) {
  const key = effort as 'off' | 'normal' | 'deep' | 'xhigh' | 'max'
  if (!draft.profile.capability.thinking.efforts[key]) {
    draft.profile.capability.thinking.efforts[key] = { effort: '', budget_tokens: undefined }
  }
  return draft.profile.capability.thinking.efforts[key]!
}

function toggleEffort(effort: string) {
  const key = effort as 'off' | 'normal' | 'deep' | 'xhigh' | 'max'
  if (effortIncluded(key)) delete draft.profile.capability.thinking.efforts[key]
  else mappingFor(key)
}

function candidateIncluded(key: string): boolean {
  return draft.access.probe_candidates.includes(key)
}

function toggleCandidate(key: string) {
  draft.access.probe_candidates = candidateIncluded(key)
    ? draft.access.probe_candidates.filter(candidate => candidate !== key)
    : [...draft.access.probe_candidates, key]
}

const evidenceRows = computed(() => {
  const keys = new Set<string>(Object.keys(draft.access.probe?.capabilities || {}))
  for (const key of MODALITIES) {
    if ((draft.profile.capabilities as Record<string, unknown>)[key] === true) keys.add(key)
  }
  if (candidateIncluded('thinking')) {
    for (const effort of Object.keys(draft.profile.capability.thinking.efforts)) keys.add(`thinking.${effort}`)
  }
  for (const candidate of EXTRA_CANDIDATES) {
    if (candidate.key !== 'thinking' && candidateIncluded(candidate.key)) keys.add(candidate.key)
  }
  return [...keys].sort().map(key => ({
    key,
    label: key.startsWith('thinking.')
      ? t('settings.modelAccess.capability.thinkingEffort', { effort: key.slice(9) })
      : (te(`settings.modelAccess.capability.${key}`) ? t(`settings.modelAccess.capability.${key}`) : key),
    observation: draft.access.probe?.capabilities[key] || null,
  }))
})

function stateLabel(state?: ProbeObservation['state']): string {
  if (state === 'supported') return t('settings.modelAccess.state.supported')
  if (state === 'unsupported') return t('settings.modelAccess.state.unsupported')
  return t('settings.modelAccess.state.untested')
}
function failureLabel(failure?: ProbeObservation['failure']): string {
  if (failure === 'explicit_unsupported') return t('settings.modelAccess.failure.explicit')
  if (failure === 'auth_or_quota') return t('settings.modelAccess.failure.auth')
  if (failure === 'network_or_gateway') return t('settings.modelAccess.failure.network')
  if (failure === 'invalid_response') return t('settings.modelAccess.failure.invalid')
  if (failure === 'skipped') return t('settings.modelAccess.failure.skipped')
  return '—'
}
function durationLabel(value?: number | null): string {
  return value == null
    ? t('settings.modelAccess.duration.none')
    : t('settings.modelAccess.duration.value', { value })
}
function formatTime(value: number): string {
  return value ? new Date(value).toLocaleString() : t('settings.modelAccess.time.none')
}

watch(() => [props.profile, props.access] as const, ([profile, access]) => {
  draft.profile = normalizeProfile(profile)
  draft.access = normalizeAccess(access)
  priceWindowsText.value = JSON.stringify(draft.access.pricing.windows, null, 2)
  connected.value = false
  savedState.value = { key: 'status.unverified' }
  issues.value = []
}, { deep: true })
watch(() => props.apiKey, value => { apiKey.value = value || '' })
watch(() => JSON.stringify([draft.profile, { ...draft.access, probe: null }, priceWindowsText.value]), () => {
  connected.value = false
  savedState.value = { key: 'status.unverified' }
})
</script>

<style scoped>
.access-editor { display: flex; flex-direction: column; gap: var(--sp-4); padding: var(--sp-4); border: 1px solid var(--border); border-radius: var(--radius-card); background: var(--bg-surface); }
.access-editor__header, .access-editor__actions, .access-editor__matrix-head, .access-editor__report header { display: flex; align-items: flex-start; justify-content: space-between; gap: var(--sp-3); }
.access-editor__header h3, .access-editor__report h4, .access-editor__matrix h4 { margin: 0 0 var(--sp-1); font-size: var(--fs-md); }
.access-editor__header p, .access-editor__hint { margin: 0; color: var(--text-muted); font-size: var(--fs-sm); line-height: 1.55; }
.access-editor__state { flex: 0 0 auto; max-width: 46%; font-size: var(--fs-sm); text-align: right; }
.access-editor__issues { padding: var(--sp-3); border: 1px solid var(--border); border-radius: var(--radius-sm); }
.access-editor__issues p { margin: 0; font-size: var(--fs-sm); }
.access-editor__section { border-top: 1px solid var(--border); padding-top: var(--sp-3); }
.access-editor__section > summary { cursor: pointer; font-size: var(--fs-sm); font-weight: 600; }
.access-editor__grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--sp-3); margin-top: var(--sp-3); }
.access-editor__grid label, .access-editor__json { display: flex; flex-direction: column; gap: var(--sp-1); color: var(--text-muted); font-size: var(--fs-sm); }
.access-editor__wide { grid-column: 1 / -1; }
.access-editor__efforts { display: grid; gap: var(--sp-2); margin-top: var(--sp-3); }
.access-editor__effort { display: grid; grid-template-columns: minmax(90px, .6fr) 1fr 1fr; gap: var(--sp-2); align-items: center; }
.access-editor__effort > label { font-size: var(--fs-sm); }
.access-editor__json { margin-top: var(--sp-3); }
.access-editor__candidates { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--sp-2); margin-top: var(--sp-3); }
.access-editor__candidates label { display: grid; grid-template-columns: auto 1fr; gap: 0 var(--sp-2); align-items: start; font-size: var(--fs-sm); }
.access-editor__candidates small { grid-column: 2; color: var(--text-muted); }
.access-editor__actions { align-items: center; justify-content: flex-start; flex-wrap: wrap; }
.access-editor__report, .access-editor__matrix { border-top: 1px solid var(--border); padding-top: var(--sp-3); }
.access-editor__usage { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: var(--sp-2); margin: var(--sp-3) 0; }
.access-editor__usage div { min-width: 0; }
.access-editor__usage dt { color: var(--text-muted); font-size: var(--fs-xs); }
.access-editor__usage dd { margin: 0; overflow-wrap: anywhere; font-size: var(--fs-sm); }
.access-editor__evidence { color: var(--text-muted); font-size: var(--fs-xs); overflow-wrap: anywhere; }
.access-editor__matrix-head { align-items: center; margin-bottom: var(--sp-2); }
.access-editor__matrix-head > span { color: var(--text-muted); font-size: var(--fs-xs); }
.access-editor__evidence-row { display: grid; grid-template-columns: minmax(140px, 1.2fr) .5fr .8fr 1fr; gap: var(--sp-2); align-items: center; padding: var(--sp-2) 0; border-top: 1px solid var(--border); font-size: var(--fs-sm); }
.access-editor__evidence-row > div { display: flex; flex-direction: column; }
.access-editor__evidence-row small { color: var(--text-muted); }
.access-editor__evidence-row details p { margin: var(--sp-1) 0; color: var(--text-muted); font-size: var(--fs-xs); overflow-wrap: anywhere; }
@media (max-width: 768px) {
  .access-editor__grid, .access-editor__candidates, .access-editor__usage { grid-template-columns: 1fr; }
  .access-editor__effort { grid-template-columns: 1fr; }
  .access-editor__evidence-row { grid-template-columns: 1fr 1fr; }
}
</style>
