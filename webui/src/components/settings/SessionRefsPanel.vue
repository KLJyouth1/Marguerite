<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRpcStore } from '@/stores/rpc'
import {
  authorizeSessionRef,
  getSessionRef,
  importSessionRef,
  importSessionRefContent,
  listSessionRefs,
  materializeSessionRef,
  parseSessionRefContent,
  redactSessionRef,
  renderSessionRef,
  scanSessionRef,
  sessionRefFormats,
  updateSessionRefSelection,
  validateSessionRef,
  type SessionRefEnvelope,
  type SessionRefFinding,
  type SessionRefListItem,
  type SessionRefMaterializedArtifact,
  type SessionRefPackage,
  type SessionRefParseResult,
  type SessionRefRenderResult,
  type SessionRefVariant,
} from '@/api/sessionRefs'
import { useSessionSpaceKey } from './useSessionSpaceKey'

/**
 * 会话引用面板：`session_refs.*` 的完整操作面。
 *
 * 13 个方法全部有真实调用路径：formats / parse / importContent / import /
 * list / get / validate / scan / redact / update / authorize / render /
 * materialize。失败一律显示后端错误；缺参（workspaceId / grantId）在发请求
 * 之前就如实拒绝，不伪造成功。
 */

const rpc = useRpcStore()
const { t } = useI18n()
const { manualKey, sessionKey, derivedKey, hasSession, refreshStoredKey } = useSessionSpaceKey()

const formats = ref<string[]>([])
const encodings = ref<string[]>([])
const externalAccess = ref('')
const formatsError = ref('')
const formatsLoading = ref(false)

const pasteText = ref('')
const formatChoice = ref('')
const filename = ref('')
const reimport = ref(false)
const preview = ref<SessionRefParseResult | null>(null)

const variant = ref<SessionRefVariant>('raw')
const rows = ref<SessionRefListItem[]>([])
const selected = ref<SessionRefEnvelope | null>(null)

const selectionJson = ref('{}')
const permissionJson = ref('{}')
const workspaceId = ref('')
const grantId = ref('')
const artifactIds = ref('')
const workspaces = ref<Array<{ id: string; name?: string; path?: string }>>([])
const workspaceError = ref('')

const rendered = ref<SessionRefRenderResult | null>(null)
const materialized = ref<SessionRefMaterializedArtifact[]>([])
const scanned = ref<{ findings: SessionRefFinding[]; secretCount: number } | null>(null)

const busyId = ref('')
const error = ref('')
const notice = ref('')

const isBusy = computed(() => busyId.value !== '')
const activePackage = computed<SessionRefPackage | null>(
  () => selected.value?.package ?? preview.value?.package ?? null,
)
const activePackageLabel = computed(() =>
  selected.value
    ? t('settings.sessionSpace.refs.targetSelected')
    : preview.value
      ? t('settings.sessionSpace.refs.targetPreview')
      : '',
)
const pasteFormats = computed(() => formats.value.filter(value => value !== 'zip'))
const previewMessages = computed(() => (preview.value?.package.messages ?? []).slice(0, 5))
const previewArtifacts = computed(() => (preview.value?.package.artifacts ?? []).slice(0, 5))
const previewFindings = computed(() => (preview.value?.findings ?? []).slice(0, 8))

function rpcErrorMessage(cause: unknown): string {
  if (cause && typeof cause === 'object') {
    const shape = cause as { code?: unknown; message?: unknown }
    const message = typeof shape.message === 'string' ? shape.message : String(cause)
    const code = typeof shape.code === 'string' ? shape.code : ''
    return code && !message.includes(code) ? `${message} (${code})` : message
  }
  return String(cause)
}

async function runAction(
  id: string,
  actionLabel: string,
  action: () => Promise<void>,
): Promise<void> {
  if (isBusy.value) return
  busyId.value = id
  error.value = ''
  notice.value = ''
  try {
    await action()
  } catch (cause) {
    error.value = t('settings.sessionSpace.actionFailed', {
      action: actionLabel,
      error: rpcErrorMessage(cause),
    })
  } finally {
    busyId.value = ''
  }
}

function applyEnvelope(envelope: SessionRefEnvelope): void {
  selected.value = envelope
  // 写型调用会返回它实际产出的变体（redact 返回 redacted）。把变体选择器同步过去，
  // 否则后续 render/materialize 会拿 redacted 的 revision/hash 去请求 raw 变体，
  // 被后端以 SESSION_REF_REVISION_CONFLICT 拒绝——那是真正的参数错配，不是用户输入错。
  if (envelope.variant === 'raw' || envelope.variant === 'redacted') {
    variant.value = envelope.variant
  }
  selectionJson.value = JSON.stringify(envelope.package?.selection ?? {}, null, 2)
  permissionJson.value = JSON.stringify(envelope.package?.permission ?? {}, null, 2)
  grantId.value = envelope.grantId || envelope.package?.permission?.grantId || ''
  const boundWorkspace = envelope.package?.permission?.workspaceId
  if (!workspaceId.value && typeof boundWorkspace === 'string') workspaceId.value = boundWorkspace
  rendered.value = null
  materialized.value = []
  scanned.value = null
}

function parseJsonObject(text: string):
  | { ok: true; value: Record<string, unknown> }
  | { ok: false; detail: string } {
  let parsed: unknown
  try {
    parsed = JSON.parse(text)
  } catch (cause) {
    console.warn('[sessionRefs] JSON parse failed', cause)
    return { ok: false, detail: cause instanceof Error ? cause.message : String(cause) }
  }
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
    return { ok: false, detail: 'expected a JSON object' }
  }
  return { ok: true, value: parsed as Record<string, unknown> }
}

function messageSnippet(text: string): string {
  return text.length > 160 ? `${text.slice(0, 160)}…` : text
}

async function loadFormats(): Promise<void> {
  formatsError.value = ''
  formatsLoading.value = true
  try {
    const data = await sessionRefFormats()
    formats.value = Array.isArray(data.formats) ? data.formats : []
    encodings.value = Array.isArray(data.inputEncodings) ? data.inputEncodings : []
    externalAccess.value = typeof data.externalAccess === 'string' ? data.externalAccess : ''
  } catch (cause) {
    formatsError.value = rpcErrorMessage(cause)
  } finally {
    formatsLoading.value = false
  }
}

async function fetchList(): Promise<void> {
  const data = await listSessionRefs({ sessionKey: sessionKey.value, variant: variant.value })
  rows.value = Array.isArray(data.packages) ? data.packages : []
}

async function refreshListSilently(): Promise<void> {
  try {
    await fetchList()
  } catch (cause) {
    error.value = t('settings.sessionSpace.actionFailed', {
      action: t('settings.sessionSpace.refs.listAction'),
      error: rpcErrorMessage(cause),
    })
  }
}

function requireSession(): boolean {
  if (hasSession.value) return true
  error.value = t('settings.sessionSpace.sessionRequired')
  return false
}

async function parseNow(): Promise<void> {
  if (!pasteText.value.trim()) {
    error.value = t('settings.sessionSpace.refs.pasteRequired')
    return
  }
  await runAction('parse', t('settings.sessionSpace.refs.parseAction'), async () => {
    preview.value = await parseSessionRefContent({
      text: pasteText.value,
      format: formatChoice.value || undefined,
      filename: filename.value.trim() || undefined,
    })
    notice.value = t('settings.sessionSpace.refs.resultParsed', {
      format: preview.value.format,
    })
  })
}

async function importContentNow(): Promise<void> {
  if (!requireSession()) return
  if (!pasteText.value.trim()) {
    error.value = t('settings.sessionSpace.refs.pasteRequired')
    return
  }
  await runAction('importContent', t('settings.sessionSpace.refs.importContentAction'), async () => {
    const envelope = await importSessionRefContent({
      sessionKey: sessionKey.value,
      text: pasteText.value,
      format: formatChoice.value || undefined,
      filename: filename.value.trim() || undefined,
      reimport: reimport.value,
    })
    applyEnvelope(envelope)
    notice.value = t('settings.sessionSpace.refs.resultImported', {
      packageId: envelope.packageId,
      revision: envelope.revision,
    })
    await refreshListSilently()
  })
}

async function importPackageNow(): Promise<void> {
  if (!requireSession()) return
  const pkg = preview.value?.package
  if (!pkg) {
    error.value = t('settings.sessionSpace.noPackage')
    return
  }
  await runAction('importPackage', t('settings.sessionSpace.refs.importPackageAction'), async () => {
    const envelope = await importSessionRef({
      sessionKey: sessionKey.value,
      package: pkg,
    })
    applyEnvelope(envelope)
    notice.value = t('settings.sessionSpace.refs.resultImported', {
      packageId: envelope.packageId,
      revision: envelope.revision,
    })
    await refreshListSilently()
  })
}

async function refreshListNow(): Promise<void> {
  if (!requireSession()) return
  await runAction('list', t('settings.sessionSpace.refs.listAction'), async () => {
    await fetchList()
    notice.value = t('settings.sessionSpace.refs.resultListed', { count: rows.value.length })
  })
}

async function openRow(row: SessionRefListItem): Promise<void> {
  if (!requireSession()) return
  await runAction('get', t('settings.sessionSpace.refs.openAction'), async () => {
    const envelope = await getSessionRef({
      sessionKey: sessionKey.value,
      packageId: row.packageId,
      variant: variant.value,
    })
    applyEnvelope(envelope)
    notice.value = t('settings.sessionSpace.refs.resultSelected', {
      packageId: envelope.packageId,
    })
  })
}

async function validateNow(): Promise<void> {
  const pkg = activePackage.value
  if (!pkg) {
    error.value = t('settings.sessionSpace.noPackage')
    return
  }
  await runAction('validate', t('settings.sessionSpace.refs.validateAction'), async () => {
    const result = await validateSessionRef(pkg)
    notice.value = t('settings.sessionSpace.refs.resultValid', {
      hash: result.packageSha256,
      revision: result.revision,
    })
  })
}

async function scanNow(): Promise<void> {
  const pkg = activePackage.value
  if (!pkg) {
    error.value = t('settings.sessionSpace.noPackage')
    return
  }
  await runAction('scan', t('settings.sessionSpace.refs.scanAction'), async () => {
    const result = await scanSessionRef(pkg)
    scanned.value = {
      findings: Array.isArray(result.findings) ? result.findings : [],
      secretCount: result.secretCount,
    }
    notice.value = t('settings.sessionSpace.refs.resultScanned', {
      count: result.count,
      secrets: result.secretCount,
    })
  })
}

async function redactNow(): Promise<void> {
  const envelope = selected.value
  if (!envelope) {
    error.value = t('settings.sessionSpace.noPackage')
    return
  }
  await runAction('redact', t('settings.sessionSpace.refs.redactAction'), async () => {
    const result = await redactSessionRef({
      sessionKey: sessionKey.value,
      packageId: envelope.packageId,
      expectedRevision: envelope.revision,
      expectedPackageSha256: envelope.packageSha256,
    })
    applyEnvelope(result)
    scanned.value = {
      findings: result.package?.redaction?.findings ?? [],
      secretCount: result.secretFindingCount,
    }
    notice.value = t('settings.sessionSpace.refs.resultRedacted', {
      findings: result.findingCount,
      secrets: result.secretFindingCount,
    })
    await refreshListSilently()
  })
}

async function applySelectionNow(): Promise<void> {
  const envelope = selected.value
  if (!envelope) {
    error.value = t('settings.sessionSpace.noPackage')
    return
  }
  const parsed = parseJsonObject(selectionJson.value)
  if (!parsed.ok) {
    error.value = t('settings.sessionSpace.jsonInvalid', {
      field: t('settings.sessionSpace.refs.selectionLabel'),
      detail: parsed.detail,
    })
    return
  }
  await runAction('update', t('settings.sessionSpace.refs.applySelectionAction'), async () => {
    const result = await updateSessionRefSelection({
      sessionKey: sessionKey.value,
      packageId: envelope.packageId,
      expectedRevision: envelope.revision,
      expectedPackageSha256: envelope.packageSha256,
      selection: parsed.value,
    })
    applyEnvelope(result)
    notice.value = t('settings.sessionSpace.refs.resultUpdated', { revision: result.revision })
    await refreshListSilently()
  })
}

async function applyAuthorizeNow(): Promise<void> {
  const envelope = selected.value
  if (!envelope) {
    error.value = t('settings.sessionSpace.noPackage')
    return
  }
  const parsed = parseJsonObject(permissionJson.value)
  if (!parsed.ok) {
    error.value = t('settings.sessionSpace.jsonInvalid', {
      field: t('settings.sessionSpace.refs.permissionLabel'),
      detail: parsed.detail,
    })
    return
  }
  await runAction('authorize', t('settings.sessionSpace.refs.applyAuthorizeAction'), async () => {
    const result = await authorizeSessionRef({
      sessionKey: sessionKey.value,
      packageId: envelope.packageId,
      expectedRevision: envelope.revision,
      expectedPackageSha256: envelope.packageSha256,
      permission: parsed.value,
    })
    applyEnvelope(result)
    notice.value = t('settings.sessionSpace.refs.resultAuthorized', {
      revision: result.revision,
    })
    await refreshListSilently()
  })
}

function resetJsonEditors(): void {
  const envelope = selected.value
  if (!envelope) return
  selectionJson.value = JSON.stringify(envelope.package?.selection ?? {}, null, 2)
  permissionJson.value = JSON.stringify(envelope.package?.permission ?? {}, null, 2)
}

function collectMissingRenderParams(): string[] {
  const missing: string[] = []
  if (!selected.value) missing.push('packageId')
  if (!workspaceId.value.trim()) missing.push('workspaceId')
  if (!grantId.value.trim()) missing.push('grantId')
  return missing
}

async function renderNow(): Promise<void> {
  const envelope = selected.value
  const missing = collectMissingRenderParams()
  if (!envelope || missing.length > 0) {
    error.value = t('settings.sessionSpace.missingParams', { fields: missing.join(', ') })
    return
  }
  await runAction('render', t('settings.sessionSpace.refs.renderAction'), async () => {
    const result = await renderSessionRef({
      sessionKey: sessionKey.value,
      packageId: envelope.packageId,
      variant: variant.value,
      expectedRevision: envelope.revision,
      expectedPackageSha256: envelope.packageSha256,
      grantId: grantId.value.trim(),
      workspaceId: workspaceId.value.trim(),
    })
    rendered.value = result
    notice.value = t('settings.sessionSpace.refs.resultRendered', {
      chars: result.chars,
      messages: result.selectedMessageCount,
      truncated: result.truncated
        ? t('settings.sessionSpace.yes')
        : t('settings.sessionSpace.no'),
    })
  })
}

async function materializeNow(): Promise<void> {
  const envelope = selected.value
  const missing = collectMissingRenderParams()
  if (!envelope || missing.length > 0) {
    error.value = t('settings.sessionSpace.missingParams', { fields: missing.join(', ') })
    return
  }
  const ids = artifactIds.value
    .split(',')
    .map(value => value.trim())
    .filter(value => value.length > 0)
  await runAction('materialize', t('settings.sessionSpace.refs.materializeAction'), async () => {
    const result = await materializeSessionRef({
      sessionKey: sessionKey.value,
      packageId: envelope.packageId,
      variant: variant.value,
      expectedRevision: envelope.revision,
      expectedPackageSha256: envelope.packageSha256,
      grantId: grantId.value.trim(),
      workspaceId: workspaceId.value.trim(),
      artifactIds: ids.length > 0 ? ids : undefined,
    })
    materialized.value = Array.isArray(result.artifacts) ? result.artifacts : []
    notice.value = t('settings.sessionSpace.refs.resultMaterialized', {
      count: result.count,
      workspace: result.workspaceId,
    })
  })
}

async function loadWorkspaces(): Promise<void> {
  workspaceError.value = ''
  if (!rpc.supportsMethod('workspaces.list')) {
    workspaceError.value = t('settings.sessionSpace.unsupported', {
      method: 'workspaces.list',
    })
    return
  }
  await runAction('workspaces', t('settings.sessionSpace.refs.loadWorkspacesAction'), async () => {
    const data = await rpc.call<{ workspaces?: Array<{ id?: unknown; name?: unknown; path?: unknown }> }>(
      'workspaces.list',
    )
    workspaces.value = (data?.workspaces ?? [])
      .map(row => ({
        id: typeof row.id === 'string' ? row.id : '',
        name: typeof row.name === 'string' ? row.name : undefined,
        path: typeof row.path === 'string' ? row.path : undefined,
      }))
      .filter(row => row.id.length > 0)
  })
}

function onVariantChange(): void {
  selected.value = null
  rendered.value = null
  materialized.value = []
  scanned.value = null
  if (hasSession.value) void refreshListNow()
}

onMounted(() => {
  void loadFormats()
  if (hasSession.value) void refreshListNow()
})
</script>

<template>
  <section class="control-section session-space">
    <div class="control-section__head">
      <h3 class="control-section__title">{{ t('settings.sessionSpace.refs.title') }}</h3>
      <p class="control-section__desc">{{ t('settings.sessionSpace.refs.description') }}</p>
    </div>

    <div v-if="error" class="session-space__banner session-space__banner--error" role="alert">
      {{ error }}
    </div>
    <div v-else-if="notice" class="session-space__banner session-space__banner--ok" role="status">
      {{ notice }}
    </div>

    <div class="control-row control-row--stack">
      <div class="control-row__label-block">
        <span class="control-row__label">{{ t('settings.sessionSpace.sessionKeyLabel') }}</span>
        <span class="control-row__desc">{{ t('settings.sessionSpace.sessionKeyHint') }}</span>
      </div>
      <div class="session-space__inline">
        <input
          v-model="manualKey"
          class="control-input"
          type="text"
          :placeholder="derivedKey || t('settings.sessionSpace.sessionKeyPlaceholder')"
          :aria-label="t('settings.sessionSpace.sessionKeyLabel')"
        />
        <button type="button" class="btn btn--ghost" @click="refreshStoredKey">
          {{ t('settings.sessionSpace.refreshAction') }}
        </button>
      </div>
      <p v-if="hasSession" class="session-space__hint">
        {{ t('settings.sessionSpace.sessionUsing', { key: sessionKey }) }}
      </p>
      <div v-else class="session-space__empty" role="status">
        <strong>{{ t('settings.sessionSpace.unboundTitle') }}</strong>
        <span>{{ t('settings.sessionSpace.unboundHint') }}</span>
      </div>
    </div>

    <div class="session-space__block">
      <h4 class="session-space__subtitle">{{ t('settings.sessionSpace.refs.formatsTitle') }}</h4>
      <p v-if="formatsLoading" class="session-space__empty">
        {{ t('settings.sessionSpace.loading') }}
      </p>
      <div v-else-if="formats.length > 0" class="session-space__chips">
        <code v-for="fmt in formats" :key="fmt" class="session-space__chip">{{ fmt }}</code>
      </div>
      <p v-else class="session-space__empty">{{ t('settings.sessionSpace.refs.formatsEmpty') }}</p>
      <p v-if="encodings.length > 0" class="session-space__hint">
        {{ t('settings.sessionSpace.refs.encodingsLabel') }}: {{ encodings.join(' / ') }}
      </p>
      <p v-if="externalAccess" class="session-space__hint">
        {{ t('settings.sessionSpace.refs.externalAccessLabel') }}: {{ externalAccess }}
      </p>
      <p v-if="formatsError" class="session-space__banner session-space__banner--error" role="alert">
        {{ formatsError }}
      </p>
      <div class="session-space__actions">
        <button type="button" class="btn btn--ghost" :disabled="isBusy" @click="loadFormats">
          {{ t('settings.sessionSpace.refreshAction') }}
        </button>
      </div>
    </div>

    <div class="session-space__block">
      <h4 class="session-space__subtitle">{{ t('settings.sessionSpace.refs.importTitle') }}</h4>
      <label class="session-space__field">
        <span>{{ t('settings.sessionSpace.refs.pasteLabel') }}</span>
        <textarea
          v-model="pasteText"
          class="control-input session-space__textarea"
          rows="7"
          :placeholder="t('settings.sessionSpace.refs.pastePlaceholder')"
        ></textarea>
      </label>
      <div class="session-space__grid">
        <label class="session-space__field">
          <span>{{ t('settings.sessionSpace.refs.formatLabel') }}</span>
          <select v-model="formatChoice" class="control-input">
            <option value="">{{ t('settings.sessionSpace.refs.formatAuto') }}</option>
            <option v-for="fmt in pasteFormats" :key="fmt" :value="fmt">{{ fmt }}</option>
          </select>
        </label>
        <label class="session-space__field">
          <span>{{ t('settings.sessionSpace.refs.filenameLabel') }}</span>
          <input
            v-model="filename"
            class="control-input"
            type="text"
            :placeholder="t('settings.sessionSpace.refs.filenamePlaceholder')"
          />
        </label>
      </div>
      <label class="session-space__check">
        <input v-model="reimport" type="checkbox" />
        <span>{{ t('settings.sessionSpace.refs.reimportLabel') }}</span>
      </label>
      <div class="session-space__actions">
        <button
          type="button"
          class="btn"
          :disabled="isBusy || !pasteText.trim()"
          @click="parseNow"
        >
          {{ busyId === 'parse' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.refs.parseAction') }}
        </button>
        <button
          type="button"
          class="btn btn--primary"
          :disabled="isBusy || !hasSession || !pasteText.trim()"
          @click="importContentNow"
        >
          {{ busyId === 'importContent' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.refs.importContentAction') }}
        </button>
        <button
          type="button"
          class="btn"
          :disabled="isBusy || !hasSession || !preview?.package"
          @click="importPackageNow"
        >
          {{ busyId === 'importPackage' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.refs.importPackageAction') }}
        </button>
      </div>
    </div>

    <div v-if="preview" class="session-space__block">
      <h4 class="session-space__subtitle">{{ t('settings.sessionSpace.refs.previewTitle') }}</h4>
      <p class="session-space__hint">
        {{ t('settings.sessionSpace.refs.previewFormat', { format: preview.format }) }}
      </p>
      <p class="session-space__hint">
        {{ t('settings.sessionSpace.refs.previewMetrics', {
          messages: preview.preview.messageCount,
          artifacts: preview.preview.artifactCount,
          findings: preview.findingCount,
          secrets: preview.secretFindingCount,
          chars: preview.preview.characterCount,
        }) }}
      </p>
      <p v-if="preview.preview.warnings?.length" class="session-space__hint">
        {{ t('settings.sessionSpace.refs.warningsTitle') }}:
        {{ preview.preview.warnings.join(' · ') }}
      </p>
      <p v-else class="session-space__hint">{{ t('settings.sessionSpace.refs.noWarnings') }}</p>

      <h5 class="session-space__subtitle">{{ t('settings.sessionSpace.refs.messagesTitle') }}</h5>
      <ul v-if="previewMessages.length > 0" class="session-space__list">
        <li v-for="message in previewMessages" :key="message.id">
          <code>{{ message.role }}</code> · {{ messageSnippet(message.text) }}
        </li>
      </ul>
      <p v-else class="session-space__empty">{{ t('settings.sessionSpace.refs.empty') }}</p>
      <p v-if="(preview.package.messages ?? []).length > previewMessages.length" class="session-space__hint">
        {{ t('settings.sessionSpace.refs.moreItems', {
          count: (preview.package.messages ?? []).length - previewMessages.length,
        }) }}
      </p>

      <h5 class="session-space__subtitle">{{ t('settings.sessionSpace.refs.artifactsTitle') }}</h5>
      <ul v-if="previewArtifacts.length > 0" class="session-space__list">
        <li v-for="artifact in previewArtifacts" :key="artifact.id">
          {{ artifact.name || artifact.id }}
          <span v-if="artifact.mime" class="session-space__hint">({{ artifact.mime }})</span>
        </li>
      </ul>
      <p v-else class="session-space__empty">{{ t('settings.sessionSpace.refs.empty') }}</p>

      <h5 class="session-space__subtitle">{{ t('settings.sessionSpace.refs.findingsTitle') }}</h5>
      <ul v-if="previewFindings.length > 0" class="session-space__list">
        <li v-for="finding in previewFindings" :key="finding.id + finding.field">
          <code>{{ finding.category }}</code> · {{ finding.field }}
          <span v-if="finding.rule"> · {{ finding.rule }}</span>
        </li>
      </ul>
      <p v-else class="session-space__empty">{{ t('settings.sessionSpace.refs.noFindings') }}</p>
    </div>
    <p v-else class="session-space__empty">{{ t('settings.sessionSpace.refs.previewEmpty') }}</p>

    <div class="session-space__block">
      <h4 class="session-space__subtitle">{{ t('settings.sessionSpace.refs.packageActionsTitle') }}</h4>
      <p class="session-space__hint">
        {{ t('settings.sessionSpace.refs.packageTarget') }}: {{ activePackageLabel || t('settings.sessionSpace.none') }}
      </p>
      <div class="session-space__actions">
        <button
          type="button"
          class="btn"
          :disabled="isBusy || !activePackage"
          @click="validateNow"
        >
          {{ busyId === 'validate' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.refs.validateAction') }}
        </button>
        <button
          type="button"
          class="btn"
          :disabled="isBusy || !activePackage"
          @click="scanNow"
        >
          {{ busyId === 'scan' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.refs.scanAction') }}
        </button>
      </div>
      <ul v-if="scanned?.findings.length" class="session-space__list">
        <li v-for="finding in scanned.findings.slice(0, 8)" :key="finding.id + finding.field">
          <code>{{ finding.category }}</code> · {{ finding.field }}
          <span v-if="finding.rule"> · {{ finding.rule }}</span>
        </li>
      </ul>
    </div>

    <div class="session-space__block">
      <h4 class="session-space__subtitle">{{ t('settings.sessionSpace.refs.storedTitle') }}</h4>
      <p class="session-space__hint">{{ t('settings.sessionSpace.refs.storedDescription') }}</p>
      <div class="session-space__inline">
        <label class="session-space__inline">
          <span>{{ t('settings.sessionSpace.refs.variantLabel') }}</span>
          <select
            v-model="variant"
            class="control-input control-input--narrow"
            @change="onVariantChange"
          >
            <option value="raw">{{ t('settings.sessionSpace.refs.variantRaw') }}</option>
            <option value="redacted">{{ t('settings.sessionSpace.refs.variantRedacted') }}</option>
          </select>
        </label>
        <button
          type="button"
          class="btn btn--ghost"
          :disabled="isBusy || !hasSession"
          @click="refreshListNow"
        >
          {{ busyId === 'list' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.refs.listAction') }}
        </button>
      </div>
      <p v-if="!hasSession" class="session-space__empty">{{ t('settings.sessionSpace.unboundHint') }}</p>
      <p v-else-if="busyId === 'list'" class="session-space__empty">
        {{ t('settings.sessionSpace.loading') }}
      </p>
      <p v-else-if="rows.length === 0" class="session-space__empty">
        {{ t('settings.sessionSpace.refs.listEmpty') }}
      </p>
      <table v-else class="session-space__table">
        <thead>
          <tr>
            <th>{{ t('settings.sessionSpace.refs.colPackage') }}</th>
            <th>{{ t('settings.sessionSpace.refs.colRevision') }}</th>
            <th>{{ t('settings.sessionSpace.refs.colMessages') }}</th>
            <th>{{ t('settings.sessionSpace.refs.colArtifacts') }}</th>
            <th>{{ t('settings.sessionSpace.refs.colAvailable') }}</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="row in rows" :key="row.packageId + row.variant">
            <td><code>{{ row.packageId }}</code></td>
            <td>{{ row.revision }}</td>
            <td>{{ row.selectedMessageCount }} / {{ row.messageCount }}</td>
            <td>{{ row.selectedArtifactCount }} / {{ row.artifactCount }}</td>
            <td>{{ row.available ? t('settings.sessionSpace.yes') : t('settings.sessionSpace.no') }}</td>
            <td>
              <button
                type="button"
                class="btn btn--ghost btn--sm"
                :disabled="isBusy || !row.available || !hasSession"
                @click="openRow(row)"
              >
                {{ busyId === 'get' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.refs.openAction') }}
              </button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="session-space__block">
      <h4 class="session-space__subtitle">{{ t('settings.sessionSpace.refs.selectedTitle') }}</h4>
      <p v-if="!selected" class="session-space__empty">
        {{ t('settings.sessionSpace.refs.selectedEmpty') }}
      </p>
      <template v-else>
        <dl class="session-space__metrics">
          <div>
            <dt>{{ t('settings.sessionSpace.refs.packageLabel') }}</dt>
            <dd><code>{{ selected.packageId }}</code></dd>
          </div>
          <div>
            <dt>{{ t('settings.sessionSpace.refs.revisionLabel') }}</dt>
            <dd>{{ selected.revision }}</dd>
          </div>
          <div>
            <dt>{{ t('settings.sessionSpace.refs.hashLabel') }}</dt>
            <dd><code class="session-space__mono">{{ selected.packageSha256 }}</code></dd>
          </div>
          <div>
            <dt>{{ t('settings.sessionSpace.refs.grantLabel') }}</dt>
            <dd><code>{{ selected.grantId }}</code></dd>
          </div>
          <div>
            <dt>{{ t('settings.sessionSpace.refs.workspaceLabel') }}</dt>
            <dd>{{ selected.package.permission?.workspaceId || t('settings.sessionSpace.none') }}</dd>
          </div>
          <div>
            <dt>{{ t('settings.sessionSpace.refs.countsLabel') }}</dt>
            <dd>
              {{ t('settings.sessionSpace.refs.countsValue', {
                messages: selected.selectedMessageCount,
                artifacts: selected.selectedArtifactCount,
              }) }}
            </dd>
          </div>
        </dl>

        <div class="session-space__actions">
          <button
            type="button"
            class="btn"
            :disabled="isBusy"
            @click="redactNow"
          >
            {{ busyId === 'redact' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.refs.redactAction') }}
          </button>
        </div>
        <p class="session-space__hint">{{ t('settings.sessionSpace.refs.redactHint') }}</p>

        <h5 class="session-space__subtitle">{{ t('settings.sessionSpace.refs.updateTitle') }}</h5>
        <p class="session-space__hint">{{ t('settings.sessionSpace.refs.updateHint') }}</p>
        <textarea
          v-model="selectionJson"
          class="control-input session-space__json"
          rows="6"
          :aria-label="t('settings.sessionSpace.refs.selectionLabel')"
        ></textarea>
        <div class="session-space__actions">
          <button
            type="button"
            class="btn"
            :disabled="isBusy"
            @click="applySelectionNow"
          >
            {{ busyId === 'update' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.refs.applySelectionAction') }}
          </button>
          <button type="button" class="btn btn--ghost" :disabled="isBusy" @click="resetJsonEditors">
            {{ t('settings.sessionSpace.refs.resetJsonAction') }}
          </button>
        </div>

        <h5 class="session-space__subtitle">{{ t('settings.sessionSpace.refs.authorizeTitle') }}</h5>
        <p class="session-space__hint">{{ t('settings.sessionSpace.refs.authorizeHint') }}</p>
        <textarea
          v-model="permissionJson"
          class="control-input session-space__json"
          rows="6"
          :aria-label="t('settings.sessionSpace.refs.permissionLabel')"
        ></textarea>
        <div class="session-space__actions">
          <button
            type="button"
            class="btn"
            :disabled="isBusy"
            @click="applyAuthorizeNow"
          >
            {{ busyId === 'authorize' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.refs.applyAuthorizeAction') }}
          </button>
          <button type="button" class="btn btn--ghost" :disabled="isBusy" @click="resetJsonEditors">
            {{ t('settings.sessionSpace.refs.resetJsonAction') }}
          </button>
        </div>

        <h5 class="session-space__subtitle">{{ t('settings.sessionSpace.refs.renderTitle') }}</h5>
        <p class="session-space__hint">{{ t('settings.sessionSpace.refs.renderHint') }}</p>
        <div class="session-space__grid">
          <label class="session-space__field">
            <span>{{ t('settings.sessionSpace.refs.workspaceLabel') }}</span>
            <input
              v-model="workspaceId"
              class="control-input"
              type="text"
              list="session-space-workspaces"
              :placeholder="t('settings.sessionSpace.refs.workspacePlaceholder')"
            />
          </label>
          <label class="session-space__field">
            <span>{{ t('settings.sessionSpace.refs.grantLabel') }}</span>
            <input
              v-model="grantId"
              class="control-input"
              type="text"
              :placeholder="t('settings.sessionSpace.refs.grantPlaceholder')"
            />
          </label>
        </div>
        <datalist id="session-space-workspaces">
          <option v-for="workspace in workspaces" :key="workspace.id" :value="workspace.id">
            {{ workspace.name || workspace.id }}
          </option>
        </datalist>
        <p v-if="workspaceError" class="session-space__hint" role="alert">
          {{ t('settings.sessionSpace.refs.workspaceUnavailable', { error: workspaceError }) }}
        </p>
        <div class="session-space__actions">
          <button
            type="button"
            class="btn btn--ghost"
            :disabled="isBusy"
            @click="loadWorkspaces"
          >
            {{ busyId === 'workspaces' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.refs.loadWorkspacesAction') }}
          </button>
          <button
            type="button"
            class="btn"
            :disabled="isBusy"
            @click="renderNow"
          >
            {{ busyId === 'render' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.refs.renderAction') }}
          </button>
        </div>
        <details v-if="rendered" class="session-space__rendered">
          <summary>{{ t('settings.sessionSpace.refs.renderedTitle') }} ({{ rendered.chars }})</summary>
          <pre class="session-space__pre">{{ rendered.rendered }}</pre>
        </details>

        <h5 class="session-space__subtitle">{{ t('settings.sessionSpace.refs.materializeTitle') }}</h5>
        <p class="session-space__hint">{{ t('settings.sessionSpace.refs.materializeHint') }}</p>
        <label class="session-space__field">
          <span>{{ t('settings.sessionSpace.refs.artifactIdsLabel') }}</span>
          <input
            v-model="artifactIds"
            class="control-input"
            type="text"
            :placeholder="t('settings.sessionSpace.refs.artifactIdsPlaceholder')"
          />
        </label>
        <div class="session-space__actions">
          <button
            type="button"
            class="btn"
            :disabled="isBusy"
            @click="materializeNow"
          >
            {{ busyId === 'materialize' ? t('settings.sessionSpace.working') : t('settings.sessionSpace.refs.materializeAction') }}
          </button>
        </div>
        <ul v-if="materialized.length > 0" class="session-space__list">
          <li v-for="artifact in materialized" :key="artifact.artifactId">
            <code>{{ artifact.path }}</code>
            <span v-if="artifact.dedup"> · {{ t('settings.sessionSpace.refs.materializeDedup') }}</span>
          </li>
        </ul>
      </template>
    </div>
  </section>
</template>

<style scoped>
.session-space {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}
.session-space__block {
  border: 1px solid var(--border);
  border-radius: var(--radius-card);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-3);
}
.session-space__subtitle {
  font-size: var(--fs-md);
  margin: 0;
}
.session-space__field {
  display: flex;
  flex-direction: column;
  font-size: var(--fs-sm);
  gap: var(--sp-1);
}
.session-space__grid {
  display: grid;
  gap: var(--sp-2);
  grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
}
.session-space__inline {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.session-space__check {
  align-items: center;
  display: flex;
  font-size: var(--fs-sm);
  gap: var(--sp-2);
}
.session-space__textarea {
  min-height: 140px;
  resize: vertical;
}
.session-space__json {
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  min-height: 160px;
  resize: vertical;
}
.session-space__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.session-space__chips {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
}
.session-space__chip {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  padding: 1px var(--sp-1);
}
.session-space__hint {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  margin: 0;
  overflow-wrap: anywhere;
}
.session-space__empty {
  color: var(--text-muted);
  display: flex;
  flex-direction: column;
  font-size: var(--fs-sm);
  gap: var(--sp-1);
  padding: var(--sp-2) 0;
}
.session-space__banner {
  border-radius: var(--radius-sm);
  font-size: var(--fs-sm);
  padding: var(--sp-2) var(--sp-3);
}
.session-space__banner--error {
  background: color-mix(in srgb, var(--danger) 15%, var(--bg-surface));
  color: var(--danger);
}
.session-space__banner--ok {
  background: color-mix(in srgb, var(--ok) 15%, var(--bg-surface));
  color: var(--ok);
}
.session-space__metrics {
  display: grid;
  gap: var(--sp-2);
  grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
  margin: 0;
}
.session-space__metrics div {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.session-space__metrics dt {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  letter-spacing: 0.04em;
  text-transform: uppercase;
}
.session-space__metrics dd {
  font-size: var(--fs-sm);
  margin: 0;
  overflow-wrap: anywhere;
}
.session-space__mono {
  overflow-wrap: anywhere;
}
.session-space__list {
  font-size: var(--fs-xs);
  margin: 0;
  padding-left: var(--sp-4);
}
.session-space__table {
  border-collapse: collapse;
  font-size: var(--fs-xs);
  width: 100%;
}
.session-space__table th,
.session-space__table td {
  border-bottom: 1px solid var(--hairline, var(--border));
  padding: var(--sp-1) var(--sp-2);
  text-align: left;
  vertical-align: top;
}
.session-space__pre {
  background: var(--bg-elevated);
  border-radius: var(--radius-sm);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  max-height: 240px;
  overflow: auto;
  padding: var(--sp-2);
  white-space: pre-wrap;
}
</style>
