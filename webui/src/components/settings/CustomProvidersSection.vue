<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import ControlSwitch from '@/components/ControlSwitch.vue'
import { useRpcStore } from '@/stores/rpc'
import { useToasts } from '@/composables/useToasts'

interface CustomProviderRow {
  id: string
  label: string
  protocol: string
  providerId: string
  baseUrl: string
  models: string[]
  headers: Record<string, string>
  proxy: string
  timeoutSecs: number
  enabled: boolean
  apiKeyEnv: string
  apiKeyConfigured: boolean
  profileIds: string[]
  active: boolean
  activeProfileId: string
}

interface ValidateAttempt {
  step?: string
  url?: string
  status?: number | null
  durationMs?: number
  error?: string | null
  detail?: string
}

interface ValidateResponse {
  ok?: boolean
  valid?: boolean
  via?: string
  category?: string
  advice?: string
  httpStatus?: number | null
  latencyMs?: number
  modelsCount?: number
  hitModel?: string
  modelListed?: boolean
  detail?: string
  attempts?: ValidateAttempt[]
}

type ValidationStatus = 'idle' | 'validating' | 'valid' | 'failed' | 'cancelled'

interface ValidationState {
  status: ValidationStatus
  result: ValidateResponse | null
  fingerprint: string
}

interface ConfirmState {
  kind: 'save' | 'delete' | 'disable'
  row?: CustomProviderRow
  affected?: {
    active?: boolean
    profileIds?: string[]
    routingCandidates?: string[]
    sessionImpact?: string
  }
}

const props = withDefaults(defineProps<{
  /** Provider panel is busy (activation/removal elsewhere) — keep custom actions read-only. */
  disabled?: boolean
}>(), { disabled: false })

const { t } = useI18n()
const rpc = useRpcStore()
const { pushToast } = useToasts()

const rows = ref<CustomProviderRow[]>([])
const loading = ref(false)
const loadError = ref('')
const highlightId = ref('')
const editorOpen = ref(false)
const saving = ref(false)
const editorRef = ref<HTMLElement | null>(null)
const invoker = ref<HTMLElement | null>(null)
const firstFieldRef = ref<HTMLElement | null>(null)
let highlightTimer: ReturnType<typeof setTimeout> | null = null
let loadTimer: ReturnType<typeof setTimeout> | null = null
let unsubscribeModels: (() => void) | null = null

const supported = computed(() => rpc.supportsMethod('providers.custom.list'))

const form = reactive({
  id: '',
  label: '',
  protocol: 'openai',
  baseUrl: '',
  modelsText: '',
  apiKey: '',
  headersText: '',
  proxy: '',
  timeoutSecs: '15',
  activate: true,
})
const errors = reactive<Record<string, string>>({})
const validation = ref<ValidationState>({ status: 'idle', result: null, fingerprint: '' })
let validationController: AbortController | null = null
let validationRequestId = ''
const confirmState = ref<ConfirmState | null>(null)
const confirmRef = ref<HTMLElement | null>(null)

const isEditing = computed(() => Boolean(form.id))
const editorTitle = computed(() => (
  isEditing.value ? t('settings.customProviders.editTitle') : t('settings.customProviders.addTitle')
))

const fingerprint = computed(() => JSON.stringify([
  form.protocol,
  form.baseUrl.trim(),
  normalizeModels(form.modelsText),
  form.apiKey.trim(),
  normalizeHeaderText(form.headersText),
  form.proxy.trim(),
  // 表单控件在不同浏览器/输入类型下可能回传 number，统一按字符串比较。
  String(form.timeoutSecs ?? '').trim(),
]))

const fieldError = (name: string) => errors[name] || ''

function normalizeModels(text: string): string[] {
  const seen = new Set<string>()
  return text
    .split(/[,\n\r;]/)
    .map(item => item.trim())
    .filter(item => item.length > 0 && !seen.has(item) && Boolean(seen.add(item)))
}

function normalizeHeaderText(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map(line => line.trim())
    .filter(line => line.length > 0 && !line.startsWith('#'))
}

function headerLines(headers: Record<string, string>): string {
  return Object.entries(headers || {}).map(([name, value]) => `${name}: ${value}`).join('\n')
}

function parseHeaders(text: string): { headers: Record<string, string>; error: string } {
  const headers: Record<string, string> = {}
  for (const line of normalizeHeaderText(text)) {
    const index = line.indexOf(':')
    if (index <= 0) {
      return { headers, error: t('settings.customProviders.errors.headerFormat', { line }) }
    }
    const name = line.slice(0, index).trim()
    const value = line.slice(index + 1).trim()
    if (!/^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/.test(name)) {
      return { headers, error: t('settings.customProviders.errors.headerName', { name }) }
    }
    if (/[\r\n]/.test(value)) {
      return { headers, error: t('settings.customProviders.errors.headerValue', { name }) }
    }
    if (value) headers[name] = value
  }
  return { headers, error: '' }
}

function protocolLabel(protocol: string): string {
  const key = `settings.customProviders.protocol.${protocol}`
  const label = t(key)
  return label === key ? protocol : label
}

function resetErrors() {
  for (const key of Object.keys(errors)) delete errors[key]
}

function newValidationRequestId(): string {
  if (typeof globalThis.crypto?.randomUUID === 'function') {
    return globalThis.crypto.randomUUID()
  }
  return `validate-${Date.now()}-${Math.random().toString(36).slice(2)}`
}

/**
 * 前端 abort 只丢弃本端 pending；必须再通知后端按 requestId 取消，
 * 否则 HTTP 请求会在后台跑到超时（真机用 30s 慢端点验证过）。
 */
function stopValidationRequest() {
  const requestId = validationRequestId
  validationRequestId = ''
  validationController?.abort()
  validationController = null
  if (!requestId || !rpc.supportsMethod('providers.validate.cancel')) return
  void rpc.call('providers.validate.cancel', { requestId }, {
    queue: false,
    timeoutMs: 5000,
  }).catch((error) => {
    // 取消是尽力而为：后端任务本身也有超时兜底；不能让取消失败反过来卡住 UI。
    // 但取消请求失败必须留痕，否则无法区分「已取消」与「仍在后台占用额度」。
    console.warn('CustomProvidersSection: providers.validate.cancel failed', error)
  })
}

function clearValidation() {
  stopValidationRequest()
  validation.value = { status: 'idle', result: null, fingerprint: '' }
}

function setHighlight(id: string) {
  highlightId.value = id
  if (highlightTimer) clearTimeout(highlightTimer)
  highlightTimer = setTimeout(() => { highlightId.value = '' }, 3500)
  void nextTick(() => {
    const target = Array.from(
      document.querySelectorAll<HTMLElement>('[data-custom-provider-id]'),
    ).find(element => element.dataset.customProviderId === id)
    target?.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
  })
}

async function load() {
  if (!supported.value) return
  if (rpc.state !== 'connected') return
  loading.value = true
  loadError.value = ''
  try {
    const response = await rpc.call<{ ok?: boolean; providers?: CustomProviderRow[]; error?: string }>(
      'providers.custom.list',
    )
    if (response?.ok === false) throw new Error(response.error || 'providers.custom.list failed')
    rows.value = Array.isArray(response?.providers) ? response.providers : []
  } catch (err) {
    loadError.value = err instanceof Error ? err.message : String(err)
    rows.value = []
  } finally {
    loading.value = false
  }
}

function scheduleReload() {
  if (loadTimer) clearTimeout(loadTimer)
  loadTimer = setTimeout(() => { loadTimer = null; void load() }, 150)
}

function openCreate(target?: HTMLElement | null) {
  invoker.value = target ?? (document.activeElement instanceof HTMLElement ? document.activeElement : null)
  form.id = ''
  form.label = ''
  form.protocol = 'openai'
  form.baseUrl = ''
  form.modelsText = ''
  form.apiKey = ''
  form.headersText = ''
  form.proxy = ''
  form.timeoutSecs = '15'
  form.activate = true
  resetErrors()
  clearValidation()
  editorOpen.value = true
  void nextTick(() => firstFieldRef.value?.focus())
}

function openEdit(row: CustomProviderRow, target?: HTMLElement | null) {
  invoker.value = target ?? (document.activeElement instanceof HTMLElement ? document.activeElement : null)
  form.id = row.id
  form.label = row.label
  form.protocol = row.protocol
  form.baseUrl = row.baseUrl
  form.modelsText = row.models.join('\n')
  form.apiKey = ''
  form.headersText = headerLines(row.headers)
  form.proxy = row.proxy
  form.timeoutSecs = String(row.timeoutSecs || 15)
  form.activate = row.active
  resetErrors()
  clearValidation()
  editorOpen.value = true
  void nextTick(() => firstFieldRef.value?.focus())
}

function closeEditor(restoreFocus = true) {
  clearValidation()
  editorOpen.value = false
  saving.value = false
  if (restoreFocus) void nextTick(() => invoker.value?.focus())
}

function validateForm(): boolean {
  resetErrors()
  if (!form.baseUrl.trim()) {
    errors.baseUrl = t('settings.customProviders.errors.baseUrlRequired')
  } else {
    try {
      const parsed = new URL(form.baseUrl.trim())
      if (!['http:', 'https:'].includes(parsed.protocol)) {
        errors.baseUrl = t('settings.customProviders.errors.baseUrlScheme')
      }
    } catch (error) {
      // 内联错误已通过 errors.baseUrl 展示；同时留痕便于定位非法 URL 来源。
      console.warn('CustomProvidersSection: invalid baseUrl', error)
      errors.baseUrl = t('settings.customProviders.errors.baseUrlInvalid')
    }
  }
  if (normalizeModels(form.modelsText).length === 0) {
    errors.models = t('settings.customProviders.errors.modelsRequired')
  }
  const timeout = Number.parseInt(String(form.timeoutSecs ?? ''), 10)
  if (!Number.isFinite(timeout) || timeout < 5 || timeout > 600) {
    errors.timeoutSecs = t('settings.customProviders.errors.timeoutRange')
  }
  const parsedHeaders = parseHeaders(form.headersText)
  if (parsedHeaders.error) errors.headers = parsedHeaders.error
  const firstError = ['baseUrl', 'models', 'timeoutSecs', 'headers'].find(name => errors[name])
  if (firstError) {
    void nextTick(() => {
      editorRef.value?.querySelector<HTMLElement>(`[data-custom-field="${firstError}"]`)
        ?.focus()
    })
    return false
  }
  return true
}

function validateParams(): Record<string, unknown> {
  return {
    protocol: form.protocol,
    baseUrl: form.baseUrl.trim(),
    model: normalizeModels(form.modelsText)[0],
    apiKey: form.apiKey.trim() || undefined,
    headers: parseHeaders(form.headersText).headers,
    proxy: form.proxy.trim(),
    timeoutSecs: Number.parseInt(String(form.timeoutSecs ?? ''), 10) || 15,
    providerId: isEditing.value ? (rows.value.find(row => row.id === form.id)?.providerId || '') : '',
  }
}

async function startValidation() {
  if (validation.value.status === 'validating') return
  if (!validateForm()) return
  const snapshot = fingerprint.value
  stopValidationRequest()
  const controller = new AbortController()
  validationController = controller
  const requestId = newValidationRequestId()
  validationRequestId = requestId
  validation.value = { status: 'validating', result: null, fingerprint: snapshot }
  const timeout = Number.parseInt(String(form.timeoutSecs ?? ''), 10) || 15
  try {
    const response = await rpc.call<ValidateResponse>('providers.validate', {
      ...validateParams(),
      requestId,
    }, {
      signal: controller.signal,
      queue: false,
      timeoutMs: (timeout + 5) * 1000,
    })
    if (controller.signal.aborted || snapshot !== fingerprint.value) return
    validation.value = {
      status: response?.valid === true ? 'valid' : 'failed',
      result: response || null,
      fingerprint: snapshot,
    }
  } catch (err) {
    if (controller.signal.aborted) return
    if (snapshot !== fingerprint.value) return
    const message = err instanceof Error ? err.message : String(err)
    validation.value = {
      status: 'failed',
      result: { ok: false, valid: false, category: 'unknown', advice: 'check_fields', detail: message },
      fingerprint: snapshot,
    }
  } finally {
    if (validationController === controller) {
      validationController = null
      validationRequestId = ''
    }
  }
}

function cancelValidation() {
  stopValidationRequest()
  validation.value = { status: 'cancelled', result: null, fingerprint: '' }
}

function requestSave() {
  if (saving.value) return
  // 保存动作独立于验证：验证在途时直接取消它，避免「旧配置的结论」覆盖新保存。
  if (validation.value.status === 'validating') cancelValidation()
  if (!validateForm()) return
  if (validation.value.status === 'valid') {
    void save()
    return
  }
  if (validation.value.status === 'failed' || validation.value.status === 'cancelled') {
    confirmState.value = { kind: 'save' }
    void nextTick(() => confirmRef.value?.querySelector<HTMLElement>('button.btn--primary')?.focus())
    return
  }
  // 从未验证：按需求允许直接保存，不弹确认。
  void save()
}

function saveErrorMessage(err: unknown): string {
  const error = err as { code?: string; details?: { layer?: string }; message?: string }
  const layer = error?.details?.layer
    || (String(error?.code || '').includes('STORE') ? 'store'
      : String(error?.code || '').includes('PROFILES') ? 'profiles'
        : String(error?.code || '').includes('ACTIVATION') || String(error?.code || '').includes('FALLBACK') ? 'activation'
          : 'validation')
  const layerLabel = t(`settings.customProviders.layer.${layer}`)
  return `${layerLabel}: ${error?.message || String(err)}`
}

async function save() {
  if (saving.value) return
  confirmState.value = null
  saving.value = true
  try {
    const response = await rpc.call<{
      ok?: boolean
      saved?: boolean
      activated?: boolean
      activationError?: string
      provider?: CustomProviderRow
      error?: string
    }>('providers.custom.upsert', {
      id: form.id || undefined,
      label: form.label.trim(),
      protocol: form.protocol,
      baseUrl: form.baseUrl.trim(),
      models: normalizeModels(form.modelsText),
      apiKey: form.apiKey.trim() || undefined,
      headers: parseHeaders(form.headersText).headers,
      proxy: form.proxy.trim(),
      timeoutSecs: Number.parseInt(form.timeoutSecs, 10) || 15,
      enabled: true,
      activate: form.activate,
    })
    if (response?.ok === false) throw new Error(response.error || 'save failed')
    const providerId = response?.provider?.id || form.id
    const verified = validation.value.status === 'valid'
    closeEditor(false)
    await load()
    if (providerId) setHighlight(providerId)
    if (response?.activated === false && response?.activationError) {
      pushToast(
        t('settings.customProviders.toast.savedNotActivated', { error: response.activationError }),
        { tone: 'warn' },
      )
    } else if (verified) {
      pushToast(t('settings.customProviders.toast.savedVerified'), { tone: 'ok' })
    } else {
      pushToast(t('settings.customProviders.toast.saved'), { tone: 'ok' })
    }
  } catch (err) {
    pushToast(saveErrorMessage(err), { tone: 'danger' })
  } finally {
    saving.value = false
  }
}

async function activate(row: CustomProviderRow) {
  if (!row.profileIds.length) return
  try {
    const result = await rpc.call<{ ok?: boolean; error?: string }>(
      'onboarding.llmProfile.activate',
      { profileId: row.profileIds[0] },
    )
    // RPC 以 resolve 回 ok:false 仍是失败：不得弹「已设为当前模型」。
    if (result && result.ok === false) throw new Error(result.error || row.label)
    await load()
    pushToast(t('settings.customProviders.toast.activated', { label: row.label }), { tone: 'ok' })
  } catch (err) {
    pushToast(
      t('settings.customProviders.toast.activateFailed', {
        error: err instanceof Error ? err.message : String(err),
      }),
      { tone: 'danger' },
    )
  }
}

async function beginDelete(row: CustomProviderRow) {
  try {
    const response = await rpc.call<{ ok?: boolean; affected?: ConfirmState['affected'] }>(
      'providers.custom.remove',
      { id: row.id, dryRun: true },
    )
    if (response?.ok === false) throw new Error('dryRun failed')
    confirmState.value = { kind: 'delete', row, affected: response?.affected || {} }
    void nextTick(() => confirmRef.value?.querySelector<HTMLElement>('button.btn--primary')?.focus())
  } catch (err) {
    pushToast(
      t('settings.customProviders.toast.deletePreviewFailed', {
        error: err instanceof Error ? err.message : String(err),
      }),
      { tone: 'danger' },
    )
  }
}

async function confirmDelete() {
  const row = confirmState.value?.row
  if (!row) return
  try {
    await rpc.call('providers.custom.remove', { id: row.id, force: true })
    confirmState.value = null
    await load()
    pushToast(t('settings.customProviders.toast.deleted', { label: row.label }), { tone: 'ok' })
  } catch (err) {
    pushToast(
      t('settings.customProviders.toast.deleteFailed', {
        error: err instanceof Error ? err.message : String(err),
      }),
      { tone: 'danger' },
    )
  }
}

async function toggleEnabled(row: CustomProviderRow) {
  if (row.enabled && row.active) {
    confirmState.value = { kind: 'disable', row }
    void nextTick(() => confirmRef.value?.querySelector<HTMLElement>('button.btn--primary')?.focus())
    return
  }
  await setEnabled(row, false)
}

async function setEnabled(row: CustomProviderRow, forced: boolean) {
  try {
    const response = await rpc.call<{ ok?: boolean; error?: string }>('providers.custom.setEnabled', {
      id: row.id,
      enabled: !row.enabled,
      force: forced,
    })
    if (response?.ok === false) throw new Error(response.error || 'setEnabled failed')
    confirmState.value = null
    await load()
    pushToast(
      row.enabled
        ? t('settings.customProviders.toast.disabled', { label: row.label })
        : t('settings.customProviders.toast.enabled', { label: row.label }),
      { tone: 'ok' },
    )
  } catch (err) {
    pushToast(
      t('settings.customProviders.toast.toggleFailed', {
        error: err instanceof Error ? err.message : String(err),
      }),
      { tone: 'danger' },
    )
  }
}

function onConfirmPrimary() {
  const state = confirmState.value
  if (!state) return
  if (state.kind === 'save') { void save(); return }
  if (state.kind === 'delete') { void confirmDelete(); return }
  if (state.kind === 'disable' && state.row) { void setEnabled(state.row, true) }
}

function trapFocus(event: KeyboardEvent, container: HTMLElement | null) {
  if (event.key !== 'Tab') return
  const focusable = Array.from(container?.querySelectorAll<HTMLElement>(
    'button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [href], [tabindex]:not([tabindex="-1"])',
  ) || []).filter(element => !element.hasAttribute('hidden'))
  if (focusable.length === 0) return
  const first = focusable[0]!
  const last = focusable[focusable.length - 1]!
  if (event.shiftKey && document.activeElement === first) {
    event.preventDefault()
    last.focus()
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault()
    first.focus()
  }
}

function onEditorKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    event.preventDefault()
    event.stopPropagation()
    closeEditor()
    return
  }
  trapFocus(event, editorRef.value)
}

function onConfirmKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    event.preventDefault()
    event.stopPropagation()
    confirmState.value = null
    return
  }
  trapFocus(event, confirmRef.value)
}

watch(fingerprint, next => {
  const current = validation.value
  if (current.status === 'idle') return
  // 验证开始前已排队、验证开始后才 flush 的字段变更不得取消本次验证：
  // 那批变更正是本次快照的内容（fingerprint 相同）。
  if (current.fingerprint && next === current.fingerprint) return
  // 任何影响连接结果的字段变化都必须让旧结论失效，避免「验证旧配置、保存新配置」。
  clearValidation()
})

watch(
  () => rpc.state,
  (state, previous) => {
    if (state === 'connected' && previous !== 'connected') void load()
  },
)

onMounted(() => {
  if (supported.value) void load()
  unsubscribeModels = rpc.on('models.changed', scheduleReload)
})

onBeforeUnmount(() => {
  if (highlightTimer) clearTimeout(highlightTimer)
  if (loadTimer) clearTimeout(loadTimer)
  validationController?.abort()
  unsubscribeModels?.()
})

defineExpose({ openCreate })
</script>

<template>
  <section class="custom-providers" data-testid="custom-providers-section">
    <div class="custom-providers__head">
      <div class="custom-providers__title-row">
        <span class="custom-providers__mark" aria-hidden="true">
          <Icon name="model" :size="16" />
        </span>
        <div>
          <h4 class="custom-providers__title">
            {{ t('settings.customProviders.title') }}
            <span class="control-pill custom-providers__badge">{{ t('settings.customProviders.badge') }}</span>
          </h4>
          <p class="custom-providers__desc">{{ t('settings.customProviders.description') }}</p>
        </div>
      </div>
      <button
        type="button"
        class="btn btn--primary"
        data-testid="custom-provider-add"
        :disabled="disabled || !supported"
        :title="supported ? undefined : t('settings.customProviders.unsupported')"
        @click="openCreate()"
      >
        <Icon name="plus" :size="15" aria-hidden="true" />
        {{ t('settings.customProviders.add') }}
      </button>
    </div>

    <p v-if="!supported" class="custom-providers__hint" role="status">
      {{ t('settings.customProviders.unsupported') }}
    </p>
    <p v-else-if="loadError" class="custom-providers__error" role="alert">
      {{ t('settings.customProviders.loadFailed', { error: loadError }) }}
      <button type="button" class="btn btn--ghost" @click="load">
        {{ t('settings.customProviders.retry') }}
      </button>
    </p>
    <p v-else-if="loading && rows.length === 0" class="custom-providers__hint" role="status">
      {{ t('settings.customProviders.loading') }}
    </p>

    <ul v-if="rows.length" class="custom-providers__list" data-testid="custom-provider-list">
      <li
        v-for="row in rows"
        :key="row.id"
        class="custom-providers__card"
        :class="{
          'is-active': row.active,
          'is-disabled': !row.enabled,
          'is-highlighted': highlightId === row.id,
        }"
        :data-custom-provider-id="row.id"
      >
        <div class="custom-providers__card-main">
          <div class="custom-providers__name-row">
            <strong class="custom-providers__name">{{ row.label }}</strong>
            <span class="control-pill control-pill--accent">{{ protocolLabel(row.protocol) }}</span>
            <span class="control-pill custom-providers__type">{{ t('settings.customProviders.badge') }}</span>
            <span v-if="row.active" class="control-pill custom-providers__active">
              {{ t('settings.customProviders.active') }}
            </span>
            <span v-if="!row.enabled" class="control-pill">
              {{ t('settings.customProviders.disabled') }}
            </span>
          </div>
          <p class="custom-providers__meta">
            <code>{{ row.baseUrl }}</code>
            <span>· {{ t('settings.customProviders.modelCount', { count: row.models.length }) }}</span>
            <span v-if="row.apiKeyConfigured">· {{ t('settings.customProviders.keyConfigured') }}</span>
            <span v-else>· {{ t('settings.customProviders.keyMissing') }}</span>
          </p>
          <p class="custom-providers__models">
            <code v-for="model in row.models.slice(0, 3)" :key="model">{{ model }}</code>
            <span v-if="row.models.length > 3">+{{ row.models.length - 3 }}</span>
          </p>
        </div>
        <div class="custom-providers__actions">
          <button
            type="button"
            class="btn btn--ghost"
            :disabled="disabled || !row.enabled || row.active || row.profileIds.length === 0"
            :aria-label="t('settings.customProviders.useAsCurrentWithName', { label: row.label })"
            @click="activate(row)"
          >{{ t('settings.customProviders.useAsCurrent') }}</button>
          <button
            type="button"
            class="btn btn--ghost"
            :disabled="disabled"
            :aria-label="t('settings.customProviders.editWithName', { label: row.label })"
            @click="openEdit(row, $event.currentTarget as HTMLElement)"
          >
            <Icon name="edit" :size="14" aria-hidden="true" />
            {{ t('common.edit') }}
          </button>
          <button
            type="button"
            class="btn btn--ghost"
            :disabled="disabled"
            :aria-label="t('settings.customProviders.toggleWithName', { label: row.label })"
            @click="toggleEnabled(row)"
          >{{ row.enabled ? t('settings.customProviders.disable') : t('settings.customProviders.enable') }}</button>
          <button
            type="button"
            class="btn btn--ghost custom-providers__delete"
            :disabled="disabled"
            :aria-label="t('settings.customProviders.deleteWithName', { label: row.label })"
            @click="beginDelete(row)"
          >
            <Icon name="trash" :size="14" aria-hidden="true" />
            {{ t('common.delete') }}
          </button>
        </div>
      </li>
    </ul>
    <p v-else-if="!loading && !loadError && supported" class="custom-providers__empty" data-testid="custom-provider-empty">
      {{ t('settings.customProviders.empty') }}
    </p>

    <Teleport to="body">
      <Transition name="custom-provider-dialog">
        <div v-if="editorOpen" class="custom-provider-overlay" @mousedown.self="closeEditor()">
          <section
            ref="editorRef"
            class="custom-provider-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="custom-provider-dialog-title"
            data-testid="custom-provider-editor"
            @keydown="onEditorKeydown"
          >
            <header class="custom-provider-modal__head">
              <div>
                <h4 id="custom-provider-dialog-title">
                  {{ editorTitle }}
                  <span class="control-pill custom-providers__badge">{{ t('settings.customProviders.badge') }}</span>
                </h4>
                <p>{{ t('settings.customProviders.dialogDesc') }}</p>
              </div>
              <button
                type="button"
                class="btn btn--icon btn--ghost"
                :aria-label="t('common.close')"
                @click="closeEditor()"
              >
                <Icon name="x" :size="16" />
              </button>
            </header>

            <div class="custom-provider-modal__body">
              <div class="custom-provider-field">
                <label for="custom-provider-label">{{ t('settings.customProviders.fields.label') }}</label>
                <input
                  id="custom-provider-label"
                  ref="firstFieldRef"
                  v-model="form.label"
                  class="control-input"
                  name="custom_provider_label"
                  type="text"
                  autocomplete="off"
                  :placeholder="t('settings.customProviders.placeholders.label')"
                >
              </div>

              <div class="custom-provider-field">
                <label for="custom-provider-protocol">{{ t('settings.customProviders.fields.protocol') }}</label>
                <select
                  id="custom-provider-protocol"
                  v-model="form.protocol"
                  class="control-input"
                  name="custom_provider_protocol"
                >
                  <option value="openai">{{ t('settings.customProviders.protocol.openai') }}</option>
                  <option value="anthropic">{{ t('settings.customProviders.protocol.anthropic') }}</option>
                  <option value="custom">{{ t('settings.customProviders.protocol.custom') }}</option>
                </select>
                <p class="custom-provider-field__hint">{{ t('settings.customProviders.protocolHint') }}</p>
              </div>

              <div class="custom-provider-field">
                <label for="custom-provider-base-url">{{ t('settings.customProviders.fields.baseUrl') }} *</label>
                <input
                  id="custom-provider-base-url"
                  v-model="form.baseUrl"
                  class="control-input"
                  :class="{ 'is-invalid': fieldError('baseUrl') }"
                  data-custom-field="baseUrl"
                  name="custom_provider_base_url"
                  type="url"
                  inputmode="url"
                  autocomplete="off"
                  spellcheck="false"
                  :placeholder="t('settings.customProviders.placeholders.baseUrl')"
                  :aria-invalid="fieldError('baseUrl') ? 'true' : 'false'"
                  :aria-describedby="fieldError('baseUrl') ? 'custom-provider-base-url-error' : undefined"
                >
                <p
                  v-if="fieldError('baseUrl')"
                  id="custom-provider-base-url-error"
                  class="custom-provider-field__error"
                  role="alert"
                >{{ fieldError('baseUrl') }}</p>
              </div>

              <div class="custom-provider-field">
                <label for="custom-provider-models">{{ t('settings.customProviders.fields.models') }} *</label>
                <textarea
                  id="custom-provider-models"
                  v-model="form.modelsText"
                  class="control-input custom-provider-field__textarea"
                  :class="{ 'is-invalid': fieldError('models') }"
                  data-custom-field="models"
                  name="custom_provider_models"
                  rows="3"
                  :placeholder="t('settings.customProviders.placeholders.models')"
                  :aria-invalid="fieldError('models') ? 'true' : 'false'"
                  :aria-describedby="fieldError('models') ? 'custom-provider-models-error' : 'custom-provider-models-hint'"
                ></textarea>
                <p id="custom-provider-models-hint" class="custom-provider-field__hint">
                  {{ t('settings.customProviders.modelsHint') }}
                </p>
                <p
                  v-if="fieldError('models')"
                  id="custom-provider-models-error"
                  class="custom-provider-field__error"
                  role="alert"
                >{{ fieldError('models') }}</p>
              </div>

              <div class="custom-provider-field">
                <label for="custom-provider-api-key">{{ t('settings.customProviders.fields.apiKey') }}</label>
                <input
                  id="custom-provider-api-key"
                  v-model="form.apiKey"
                  class="control-input"
                  name="custom_provider_api_key"
                  type="password"
                  autocomplete="new-password"
                  :placeholder="isEditing ? t('settings.customProviders.placeholders.keepKey') : t('settings.customProviders.placeholders.apiKey')"
                >
                <p class="custom-provider-field__hint">{{ t('settings.customProviders.keyHint') }}</p>
              </div>

              <div class="custom-provider-field">
                <label for="custom-provider-headers">{{ t('settings.customProviders.fields.headers') }}</label>
                <textarea
                  id="custom-provider-headers"
                  v-model="form.headersText"
                  class="control-input custom-provider-field__textarea"
                  :class="{ 'is-invalid': fieldError('headers') }"
                  data-custom-field="headers"
                  name="custom_provider_headers"
                  rows="2"
                  :placeholder="t('settings.customProviders.placeholders.headers')"
                  :aria-invalid="fieldError('headers') ? 'true' : 'false'"
                  :aria-describedby="fieldError('headers') ? 'custom-provider-headers-error' : undefined"
                ></textarea>
                <p class="custom-provider-field__hint">{{ t('settings.customProviders.headersHint') }}</p>
                <p
                  v-if="fieldError('headers')"
                  id="custom-provider-headers-error"
                  class="custom-provider-field__error"
                  role="alert"
                >{{ fieldError('headers') }}</p>
              </div>

              <div class="custom-provider-field-row">
                <div class="custom-provider-field">
                  <label for="custom-provider-proxy">{{ t('settings.customProviders.fields.proxy') }}</label>
                  <input
                    id="custom-provider-proxy"
                    v-model="form.proxy"
                    class="control-input"
                    name="custom_provider_proxy"
                    type="text"
                    autocomplete="off"
                    spellcheck="false"
                    :placeholder="t('settings.customProviders.placeholders.proxy')"
                  >
                </div>
                <div class="custom-provider-field custom-provider-field--timeout">
                  <label for="custom-provider-timeout">{{ t('settings.customProviders.fields.timeout') }}</label>
                  <input
                    id="custom-provider-timeout"
                    v-model="form.timeoutSecs"
                    class="control-input"
                    :class="{ 'is-invalid': fieldError('timeoutSecs') }"
                    data-custom-field="timeoutSecs"
                    name="custom_provider_timeout"
                    type="text"
                    inputmode="numeric"
                    pattern="[0-9]*"
                    :aria-invalid="fieldError('timeoutSecs') ? 'true' : 'false'"
                    :aria-describedby="fieldError('timeoutSecs') ? 'custom-provider-timeout-error' : undefined"
                  >
                  <p
                    v-if="fieldError('timeoutSecs')"
                    id="custom-provider-timeout-error"
                    class="custom-provider-field__error"
                    role="alert"
                  >{{ fieldError('timeoutSecs') }}</p>
                </div>
              </div>

              <label class="custom-provider-checkbox">
                <ControlSwitch
                  :checked="form.activate"
                  name="custom_provider_activate"
                  :aria-label="t('settings.customProviders.fields.activate')"
                  @change="form.activate = $event"
                />
                <span>{{ t('settings.customProviders.fields.activate') }}</span>
              </label>

              <div
                class="custom-provider-validation"
                aria-live="polite"
                data-testid="custom-provider-validation"
                :data-status="validation.status"
              >
                <p v-if="validation.status === 'validating'" class="custom-provider-validation__line">
                  <span class="setup-connection__spinner" aria-hidden="true"></span>
                  {{ t('settings.customProviders.validation.running') }}
                </p>
                <template v-else-if="validation.status === 'valid'">
                  <p class="custom-provider-validation__line is-ok">
                    <Icon name="check" :size="15" aria-hidden="true" />
                    {{ t(validation.result?.via === 'models'
                      ? 'settings.customProviders.validation.validModels'
                      : 'settings.customProviders.validation.validChat', {
                        latency: validation.result?.latencyMs ?? 0,
                        count: validation.result?.modelsCount ?? 0,
                        model: validation.result?.hitModel || '',
                      }) }}
                  </p>
                </template>
                <template v-else-if="validation.status === 'failed'">
                  <p class="custom-provider-validation__line is-error">
                    <Icon name="alertTriangle" :size="15" aria-hidden="true" />
                    {{ t('settings.customProviders.validation.failed', {
                      category: t(`settings.customProviders.category.${validation.result?.category || 'unknown'}`),
                    }) }}
                  </p>
                  <p class="custom-provider-validation__detail">
                    {{ t(`settings.customProviders.advice.${validation.result?.advice || 'check_fields'}`) }}
                    <span v-if="validation.result?.httpStatus">
                      · {{ t('settings.customProviders.validation.httpStatus', { status: validation.result.httpStatus }) }}
                    </span>
                    <span v-if="validation.result?.latencyMs != null">
                      · {{ t('settings.customProviders.validation.elapsed', { latency: validation.result.latencyMs }) }}
                    </span>
                  </p>
                  <p v-if="validation.result?.detail" class="custom-provider-validation__raw">
                    {{ validation.result.detail }}
                  </p>
                </template>
                <p v-else-if="validation.status === 'cancelled'" class="custom-provider-validation__line">
                  {{ t('settings.customProviders.validation.cancelled') }}
                </p>
              </div>
            </div>

            <footer class="custom-provider-modal__footer">
              <button
                type="button"
                class="btn custom-provider-modal__validate"
                data-testid="custom-provider-validate"
                :disabled="saving"
                :aria-busy="validation.status === 'validating' ? 'true' : undefined"
                @click="validation.status === 'validating' ? cancelValidation() : startValidation()"
              >
                <span v-if="validation.status === 'validating'" class="setup-connection__spinner" aria-hidden="true"></span>
                <Icon v-else name="gauge" :size="15" aria-hidden="true" />
                {{ validation.status === 'validating'
                  ? t('settings.customProviders.validation.cancel')
                  : t('settings.customProviders.validation.action') }}
              </button>
              <span class="custom-provider-modal__spacer"></span>
              <button type="button" class="btn btn--ghost" :disabled="saving" @click="closeEditor()">
                {{ t('common.cancel') }}
              </button>
              <button
                type="button"
                class="btn btn--primary"
                data-testid="custom-provider-save"
                :disabled="saving"
                :aria-busy="saving ? 'true' : undefined"
                @click="requestSave"
              >
                <span v-if="saving" class="setup-connection__spinner" aria-hidden="true"></span>
                {{ validation.status === 'valid'
                  ? t('settings.customProviders.saveVerified')
                  : t('settings.customProviders.save') }}
              </button>
            </footer>
          </section>
        </div>
      </Transition>
    </Teleport>

    <Teleport to="body">
      <Transition name="custom-provider-dialog">
        <div v-if="confirmState" class="custom-provider-overlay custom-provider-overlay--confirm" @mousedown.self="confirmState = null">
          <section
            ref="confirmRef"
            class="custom-provider-modal custom-provider-modal--confirm"
            role="dialog"
            aria-modal="true"
            aria-labelledby="custom-provider-confirm-title"
            data-testid="custom-provider-confirm"
            @keydown="onConfirmKeydown"
          >
            <header class="custom-provider-modal__head">
              <h4 id="custom-provider-confirm-title">
                {{ confirmState.kind === 'save'
                  ? t('settings.customProviders.confirm.saveTitle')
                  : (confirmState.kind === 'delete'
                    ? t('settings.customProviders.confirm.deleteTitle', { label: confirmState.row?.label || '' })
                    : t('settings.customProviders.confirm.disableTitle', { label: confirmState.row?.label || '' })) }}
              </h4>
            </header>
            <div class="custom-provider-modal__body">
              <p v-if="confirmState.kind === 'save'" class="custom-provider-confirm__text">
                {{ t('settings.customProviders.confirm.saveBody', {
                  category: t(`settings.customProviders.category.${validation.result?.category || 'unknown'}`),
                }) }}
              </p>
              <template v-else-if="confirmState.kind === 'delete'">
                <p class="custom-provider-confirm__text">{{ t('settings.customProviders.confirm.deleteBody') }}</p>
                <ul v-if="confirmState.affected?.profileIds?.length" class="custom-provider-confirm__list">
                  <li v-for="profile in confirmState.affected.profileIds" :key="profile"><code>{{ profile }}</code></li>
                </ul>
                <p v-if="confirmState.affected?.active" class="custom-provider-confirm__warn">
                  {{ t('settings.customProviders.confirm.deleteActiveWarn') }}
                </p>
                <p v-if="confirmState.affected?.routingCandidates?.length" class="custom-provider-confirm__text">
                  {{ t('settings.customProviders.confirm.routingWarn', {
                    routes: confirmState.affected.routingCandidates.join(', '),
                  }) }}
                </p>
              </template>
              <p v-else class="custom-provider-confirm__text">
                {{ t('settings.customProviders.confirm.disableBody') }}
              </p>
            </div>
            <footer class="custom-provider-modal__footer">
              <span class="custom-provider-modal__spacer"></span>
              <button type="button" class="btn btn--ghost" @click="confirmState = null">
                {{ t('common.cancel') }}
              </button>
              <button type="button" class="btn btn--primary" @click="onConfirmPrimary">
                {{ confirmState.kind === 'save'
                  ? t('settings.customProviders.confirm.saveAnyway')
                  : (confirmState.kind === 'delete'
                    ? t('settings.customProviders.confirm.deleteAnyway')
                    : t('settings.customProviders.confirm.disableAnyway')) }}
              </button>
            </footer>
          </section>
        </div>
      </Transition>
    </Teleport>
  </section>
</template>

<style scoped>
.custom-providers {
  background: color-mix(in srgb, var(--accent) 5%, var(--bg-surface));
  border: 1px solid color-mix(in srgb, var(--accent) 22%, var(--border));
  border-radius: var(--radius-lg);
  display: grid;
  gap: var(--sp-3);
  margin-bottom: var(--sp-4);
  padding: var(--sp-4);
}
.custom-providers__head {
  align-items: flex-start;
  display: flex;
  gap: var(--sp-3);
  justify-content: space-between;
}
.custom-providers__title-row {
  align-items: flex-start;
  display: flex;
  gap: var(--sp-3);
}
.custom-providers__mark {
  align-items: center;
  background: color-mix(in srgb, var(--accent) 14%, transparent);
  border-radius: var(--radius-sm);
  color: var(--accent-deep);
  display: inline-flex;
  height: 32px;
  justify-content: center;
  width: 32px;
}
.custom-providers__title {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  margin: 0;
}
.custom-providers__badge {
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  border-color: color-mix(in srgb, var(--accent) 34%, transparent);
  color: var(--accent-deep);
}
.custom-providers__desc {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  margin: var(--sp-1) 0 0;
}
.custom-providers__hint,
.custom-providers__empty {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  margin: 0;
}
.custom-providers__error {
  align-items: center;
  color: var(--danger, var(--text));
  display: flex;
  flex-wrap: wrap;
  font-size: var(--fs-sm);
  gap: var(--sp-2);
  margin: 0;
}
.custom-providers__list {
  display: grid;
  gap: var(--sp-2);
  list-style: none;
  margin: 0;
  padding: 0;
}
.custom-providers__card {
  align-items: center;
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-left: 3px solid color-mix(in srgb, var(--accent) 55%, var(--border));
  border-radius: var(--radius-md);
  display: flex;
  gap: var(--sp-3);
  justify-content: space-between;
  padding: var(--sp-3);
  transition: border-color var(--dur-fast) var(--ease-out),
              box-shadow var(--dur-fast) var(--ease-out);
}
.custom-providers__card.is-active {
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
}
.custom-providers__card.is-disabled {
  opacity: 0.72;
}
.custom-providers__card.is-highlighted {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 18%, transparent);
}
.custom-providers__card-main {
  display: grid;
  gap: 3px;
  min-width: 0;
}
.custom-providers__name-row {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.custom-providers__name {
  font-size: var(--fs-md);
}
.custom-providers__type {
  border-style: dashed;
}
.custom-providers__active {
  background: color-mix(in srgb, var(--ok, var(--accent)) 14%, transparent);
  border-color: color-mix(in srgb, var(--ok, var(--accent)) 34%, transparent);
}
.custom-providers__meta {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: 0;
  overflow-wrap: anywhere;
}
.custom-providers__meta code,
.custom-providers__models code {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  overflow-wrap: anywhere;
}
.custom-providers__models {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  margin: 0;
}
.custom-providers__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
  justify-content: flex-end;
}
.custom-providers__delete {
  color: var(--danger, var(--text));
}
.custom-provider-overlay {
  align-items: center;
  background: color-mix(in srgb, var(--bg) 62%, transparent);
  display: flex;
  inset: 0;
  justify-content: center;
  padding: var(--sp-4);
  position: fixed;
  /* 设置页本身是 --layer-modal（810）；自定义弹窗必须高于它，否则底部
     配置路径栏会拦截点击（真机 Playwright 实测）。 */
  z-index: var(--layer-modal-top);
}
.custom-provider-overlay--confirm {
  /* 二次确认必须压过编辑弹窗本身（两者同源，不能靠 DOM 顺序赌）。 */
  z-index: var(--layer-context-menu);
}
.custom-provider-modal {
  background: var(--bg-surface);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-xl);
  display: grid;
  gap: var(--sp-3);
  max-height: min(88dvh, 1100px);
  overflow: auto;
  padding: var(--sp-4);
  position: relative;
  width: min(620px, 100%);
  z-index: var(--layer-modal-top);
}
.custom-provider-modal--confirm {
  width: min(480px, 100%);
}
.custom-provider-modal__head {
  align-items: flex-start;
  display: flex;
  gap: var(--sp-3);
  justify-content: space-between;
}
.custom-provider-modal__head h4 {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  margin: 0;
}
.custom-provider-modal__head p {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  margin: 4px 0 0;
}
.custom-provider-modal__body {
  display: grid;
  gap: var(--sp-3);
}
.custom-provider-modal__footer {
  align-items: center;
  border-top: 1px solid var(--border);
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding-top: var(--sp-3);
}
.custom-provider-modal__spacer {
  flex: 1 1 auto;
}
.setup-connection__spinner {
  animation: custom-provider-spin var(--dur-ambient-900) linear infinite;
  border: 2px solid color-mix(in srgb, var(--accent) 30%, transparent);
  border-radius: 50%;
  border-top-color: var(--accent);
  display: inline-block;
  height: 14px;
  width: 14px;
}
@keyframes custom-provider-spin {
  to { transform: rotate(360deg); }
}
.custom-provider-modal__validate {
  border: 1px solid color-mix(in srgb, var(--accent) 30%, var(--border));
}
.custom-provider-field {
  display: grid;
  font-size: var(--fs-sm);
  gap: 6px;
}
.custom-provider-field label {
  font-weight: 600;
}
.custom-provider-field__textarea {
  font-family: var(--font-mono, monospace);
  min-height: 72px;
  resize: vertical;
}
.custom-provider-field__hint {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: 0;
}
.custom-provider-field__error {
  color: var(--danger, var(--text));
  font-size: var(--fs-xs);
  margin: 0;
}
.custom-provider-field .is-invalid {
  border-color: var(--danger, var(--border-strong));
}
.custom-provider-field-row {
  display: grid;
  gap: var(--sp-3);
  grid-template-columns: minmax(0, 1fr) 140px;
}
.custom-provider-checkbox {
  align-items: center;
  display: flex;
  font-size: var(--fs-sm);
  gap: var(--sp-2);
}
.custom-provider-validation {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  display: grid;
  gap: 4px;
  padding: var(--sp-3);
}
.custom-provider-validation__line {
  align-items: center;
  display: flex;
  font-size: var(--fs-sm);
  gap: var(--sp-2);
  margin: 0;
}
.custom-provider-validation__line.is-ok {
  color: var(--ok, var(--accent-deep));
}
.custom-provider-validation__line.is-error {
  color: var(--danger, var(--text));
}
.custom-provider-validation__detail,
.custom-provider-validation__raw {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: 0;
  overflow-wrap: anywhere;
}
.custom-provider-confirm__text {
  font-size: var(--fs-sm);
  margin: 0;
}
.custom-provider-confirm__warn {
  background: color-mix(in srgb, var(--warn, var(--accent)) 12%, transparent);
  border: 1px solid color-mix(in srgb, var(--warn, var(--accent)) 30%, transparent);
  border-radius: var(--radius-sm);
  font-size: var(--fs-sm);
  margin: 0;
  padding: var(--sp-2);
}
.custom-provider-confirm__list {
  display: grid;
  font-size: var(--fs-xs);
  gap: 2px;
  margin: 0;
  padding-left: var(--sp-4);
}
.custom-provider-dialog-enter-active,
.custom-provider-dialog-leave-active {
  transition: opacity var(--dur-fast) var(--ease-out);
}
.custom-provider-dialog-enter-from,
.custom-provider-dialog-leave-to {
  opacity: 0;
}
@container provider-panel (max-width: 640px) {
  .custom-providers__head,
  .custom-providers__card {
    align-items: stretch;
    flex-direction: column;
  }
  .custom-provider-field-row {
    grid-template-columns: minmax(0, 1fr);
  }
  .custom-providers__actions {
    justify-content: flex-start;
  }
}
</style>
