import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  authorizeSessionRef,
  getSessionRef,
  importSessionRefContent,
  redactSessionRef,
  renderSessionRef,
  sessionRefFormats,
  updateSessionRefSelection,
  type SessionRefCapabilityRegistry,
  type SessionRefFinding,
  type SessionRefMessage,
  type SessionRefParseResult,
  type SessionRefProduct,
  type SessionRefRenderResult,
  type SessionRefSelection,
} from '@/api/sessionRefs'
import {
  firstSessionRefBlock,
  patchSessionRefCard,
  removeSessionRefCard,
  sessionRefCardsForSession,
  sessionRefBlockReason,
  upsertSessionRefCard,
  validateSessionRefsForSend,
  type SessionRefBlockCode,
  type SessionRefCardState,
} from './contextRefs'

/** core model.rs 的 REDACTION_RULES；formats 不可用时仍可展示真实支持的三项。 */
const FALLBACK_REDACTION_RULES = ['secrets-v1', 'local-paths-v1', 'pii-v1']
const DEFAULT_GRANT_TTL_MS = 6 * 60 * 60 * 1000
const MAX_CARDS = 8

function rpcErrorMessage(error: unknown): string {
  if (error && typeof error === 'object') {
    const shape = error as { code?: unknown; message?: unknown }
    const message = typeof shape.message === 'string' ? shape.message : String(error)
    const code = typeof shape.code === 'string' ? shape.code : ''
    return code && !message.includes(code) ? `${message} (${code})` : message
  }
  return String(error)
}

function errorCode(error: unknown): string {
  if (error && typeof error === 'object') {
    const code = (error as { code?: unknown }).code
    if (typeof code === 'string' && code) return code
  }
  return 'SESSION_REF_RPC_FAILED'
}

function expiryIso(nowMs = Date.now()): string {
  return new Date(nowMs + DEFAULT_GRANT_TTL_MS).toISOString()
}

function selectionFrom(ref: SessionRefCardState): SessionRefSelection {
  return {
    selectedMessageIds: ref.selection.selectedMessageIds ?? null,
    excludedMessageIds: [...(ref.selection.excludedMessageIds || [])],
    selectedArtifactIds: ref.selection.selectedArtifactIds ?? null,
    excludedArtifactIds: [...(ref.selection.excludedArtifactIds || [])],
    includeToolEvents: ref.selection.includeToolEvents === true,
    truncated: ref.selection.truncated === true,
    omittedRanges: [...(ref.selection.omittedRanges || [])],
  }
}

export function formatSessionRefTimeRange(
  ref: Pick<SessionRefCardState, 'startedAt' | 'endedAt'>,
  locale = 'zh-Hans',
): string {
  const format = (value?: string | null): string => {
    if (!value) return ''
    const date = new Date(value)
    if (!Number.isFinite(date.getTime())) return ''
    return new Intl.DateTimeFormat(locale, {
      month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit',
    }).format(date)
  }
  const started = format(ref.startedAt)
  const ended = format(ref.endedAt)
  if (started && ended && started !== ended) return `${started} – ${ended}`
  return started || ended || ''
}

export function sessionRefStatusTone(ref: SessionRefCardState): 'danger' | 'warn' | 'ok' | 'muted' {
  if (ref.errorCode || ref.secretFindingCount > 0 && ref.variant === 'raw') return 'danger'
  if (!ref.contextScopes.includes('context:use') || !ref.grantId) return 'warn'
  const expiry = Date.parse(ref.contextExpiresAt || '')
  if (!Number.isFinite(expiry) || expiry <= Date.now()) return 'warn'
  if (ref.selection.truncated) return 'warn'
  if (ref.redactionStatus !== 'applied') return 'muted'
  return 'ok'
}

export function useSessionRefComposer(context: {
  sessionKey: () => string
  workspaceId: () => string | null | undefined
  onNotice?: (message: string, tone: 'info' | 'danger') => void
}) {
  const { t, locale } = useI18n()
  const busy = ref(false)
  const busyPackageId = ref('')
  const error = ref('')
  const formatsError = ref('')
  const products = ref<SessionRefProduct[]>([])
  const redactionRules = ref<string[]>([...FALLBACK_REDACTION_RULES])
  const pickerOpen = ref(false)
  const previewPackageId = ref('')
  const pasteOpen = ref(false)
  const pasteText = ref('')
  const pasteFilename = ref('')
  const sourceProduct = ref('')
  const parsePreview = ref<SessionRefParseResult | null>(null)
  const search = ref('')
  const activeRules = ref<string[]>([...FALLBACK_REDACTION_RULES])

  const cards = computed(() => sessionRefCardsForSession(context.sessionKey()))
  const activeItem = computed(() => cards.value.find(item => item.id === previewPackageId.value) || null)
  const activeRef = computed(() => activeItem.value?.sessionRef || null)
  const activeMessages = ref<SessionRefMessage[]>([])
  const activeFindings = ref<SessionRefFinding[]>([])
  const messageSearch = ref('')

  const visibleMessages = computed(() => {
    const query = messageSearch.value.trim().toLocaleLowerCase()
    if (!query) return activeMessages.value
    return activeMessages.value.filter(message =>
      message.text.toLocaleLowerCase().includes(query) || message.role.includes(query),
    )
  })

  function notify(message: string, tone: 'info' | 'danger' = 'info') {
    context.onNotice?.(message, tone)
  }

  function reportError(action: string, cause: unknown) {
    const detail = rpcErrorMessage(cause)
    error.value = t('chat.sessionRefs.actionFailed', { action, error: detail })
    notify(error.value, 'danger')
  }

  async function loadFormats(): Promise<void> {
    formatsError.value = ''
    try {
      const result = await sessionRefFormats()
      const registry = result.capabilityRegistry as SessionRefCapabilityRegistry | undefined
      products.value = Array.isArray(registry?.products) ? registry.products : []
      if (products.value.length === 0 && Array.isArray(result.sourceProducts)) {
        products.value = result.sourceProducts as SessionRefProduct[]
      }
      const rules = (result as unknown as { redactionRules?: unknown }).redactionRules
      if (Array.isArray(rules) && rules.every(rule => typeof rule === 'string') && rules.length) {
        redactionRules.value = rules as string[]
      }
    } catch (cause) {
      formatsError.value = rpcErrorMessage(cause)
    }
  }

  function productFor(ref: SessionRefCardState): SessionRefProduct | undefined {
    return products.value.find(product => product.id === ref.product)
  }

  function productCapability(product: SessionRefProduct | undefined, key: string) {
    return product?.capabilities?.[key]
  }

  function canImport(product: SessionRefProduct | undefined, mode: 'importFile' | 'importPaste'): boolean {
    const capability = productCapability(product, mode)
    return capability?.margueriteEnabled === true
  }

  function capabilityLabel(product: SessionRefProduct | undefined, key: string): string {
    const capability = productCapability(product, key)
    if (capability?.margueriteEnabled === true) {
      return t('chat.sessionRefs.capabilityConnected')
    }
    if (key === 'delegate') return t('chat.sessionRefs.delegateUnavailable')
    return t('chat.sessionRefs.capabilityImportOnly')
  }

  async function importText(text: string, filename = '', product = ''): Promise<boolean> {
    const sessionKey = context.sessionKey()
    if (!sessionKey) {
      error.value = t('chat.sessionRefs.sessionRequired')
      return false
    }
    if (!text.trim()) return false
    if (cards.value.length >= MAX_CARDS) {
      error.value = t('chat.sessionRefs.tooManyCards', { max: MAX_CARDS })
      return false
    }
    busy.value = true
    error.value = ''
    try {
      const envelope = await importSessionRefContent({
        sessionKey,
        workspaceId: context.workspaceId() || undefined,
        text,
        filename: filename || undefined,
        sourceProduct: product || undefined,
        reimport: false,
      })
      upsertSessionRefCard(envelope, { sessionKey, workspaceId: context.workspaceId() || undefined })
      await openPreview(envelope.packageId)
      pasteText.value = ''
      pasteFilename.value = ''
      parsePreview.value = null
      pickerOpen.value = false
      notify(t('chat.sessionRefs.imported', { title: envelope.package.session?.title || envelope.packageId }))
      return true
    } catch (cause) {
      console.error('[sessionRefs] paste import failed', cause)
      reportError(t('chat.sessionRefs.importAction'), cause)
      return false
    } finally {
      busy.value = false
    }
  }

  async function importFiles(files: File[]): Promise<number> {
    let imported = 0
    for (const file of files) {
      if (cards.value.length >= MAX_CARDS) {
        error.value = t('chat.sessionRefs.tooManyCards', { max: MAX_CARDS })
        break
      }
      busy.value = true
      try {
        const bytes = new Uint8Array(await file.arrayBuffer())
        let binary = ''
        const chunk = 0x8000
        for (let i = 0; i < bytes.length; i += chunk) {
          binary += String.fromCharCode(...bytes.subarray(i, i + chunk))
        }
        const dataBase64 = btoa(binary)
        const sessionKey = context.sessionKey()
        if (!sessionKey) throw new Error(t('chat.sessionRefs.sessionRequired'))
        const envelope = await importSessionRefContent({
          sessionKey,
          workspaceId: context.workspaceId() || undefined,
          dataBase64,
          filename: file.name,
          sourceProduct: sourceProduct.value || undefined,
          reimport: false,
        })
        upsertSessionRefCard(envelope, { sessionKey, workspaceId: context.workspaceId() || undefined })
        imported += 1
      } catch (cause) {
        console.error('[sessionRefs] file import failed', cause)
        reportError(t('chat.sessionRefs.importFileAction', { name: file.name }), cause)
      } finally {
        busy.value = false
      }
    }
    if (imported > 0) {
      pickerOpen.value = false
      notify(t('chat.sessionRefs.filesImported', { count: imported }))
    }
    return imported
  }

  async function openPreview(packageId: string, preferredVariant?: 'raw' | 'redacted'): Promise<void> {
    const item = cards.value.find(card => card.id === packageId)
    const ref = item?.sessionRef
    if (!ref) return
    const variant = preferredVariant || ref.variant
    previewPackageId.value = packageId
    messageSearch.value = ''
    error.value = ''
    busyPackageId.value = packageId
    try {
      const envelope = await getSessionRef({
        sessionKey: ref.sessionKey,
        packageId,
        variant,
      })
      upsertSessionRefCard(envelope, {
        sessionKey: ref.sessionKey,
        workspaceId: context.workspaceId() || ref.workspaceId,
      }, ref)
      activeMessages.value = envelope.package.messages || []
      activeArtifacts.value = (envelope.package.artifacts || []).map(artifact => ({
        id: artifact.id,
        name: artifact.name,
        sizeBytes: artifact.sizeBytes,
      }))
      activeFindings.value = envelope.package.redaction?.findings || []
      activeRules.value = [...(envelope.package.redaction?.rules?.length
        ? envelope.package.redaction.rules
        : redactionRules.value)]
    } catch (cause) {
      console.error('[sessionRefs] preview load failed', cause)
      // 保留卡片，但明确标记读取失败；发送前 render 仍会向服务端核验。
      patchSessionRefCard(packageId, {
        packageId,
        errorCode: errorCode(cause),
        errorMessage: rpcErrorMessage(cause),
      })
      reportError(t('chat.sessionRefs.loadAction'), cause)
    } finally {
      busyPackageId.value = ''
    }
  }

  function closePreview(): void {
    previewPackageId.value = ''
    activeMessages.value = []
    activeFindings.value = []
  }

  function isMessageSelected(message: SessionRefMessage): boolean {
    const ref = activeRef.value
    if (!ref) return false
    if (ref.selection.excludedMessageIds?.includes(message.id)) return false
    if (ref.selection.selectedMessageIds) return ref.selection.selectedMessageIds.includes(message.id)
    return true
  }

  function isArtifactSelected(artifactId: string): boolean {
    const ref = activeRef.value
    if (!ref) return false
    if (ref.selection.excludedArtifactIds?.includes(artifactId)) return false
    if (ref.selection.selectedArtifactIds) return ref.selection.selectedArtifactIds.includes(artifactId)
    return true
  }

  async function mutateSelection(next: SessionRefSelection): Promise<boolean> {
    const ref = activeRef.value
    if (!ref) return false
    busyPackageId.value = ref.packageId
    error.value = ''
    try {
      const envelope = await updateSessionRefSelection({
        sessionKey: ref.sessionKey,
        packageId: ref.packageId,
        expectedRevision: ref.rawRevision,
        expectedPackageSha256: ref.rawPackageSha256,
        selection: next as unknown as Record<string, unknown>,
      })
      const previous = { ...ref }
      upsertSessionRefCard(envelope, {
        sessionKey: ref.sessionKey,
        workspaceId: context.workspaceId() || undefined,
        preferredVariant: previous.variant,
      }, previous)
      await openPreview(ref.packageId, previous.variant)
      return true
    } catch (cause) {
      console.error('[sessionRefs] selection update failed', cause)
      if (errorCode(cause) === 'SESSION_REF_REVISION_CONFLICT') {
        patchSessionRefCard(ref.packageId, {
          packageId: ref.packageId,
          errorCode: errorCode(cause),
          errorMessage: rpcErrorMessage(cause),
        })
      }
      reportError(t('chat.sessionRefs.selectionAction'), cause)
      return false
    } finally {
      busyPackageId.value = ''
    }
  }

  async function toggleMessage(message: SessionRefMessage): Promise<void> {
    const ref = activeRef.value
    if (!ref) return
    const all = activeMessages.value
    const selected = new Set(all.filter(isMessageSelected).map(item => item.id))
    if (selected.has(message.id)) selected.delete(message.id)
    else selected.add(message.id)
    const next = selectionFrom(ref)
    // 保留完整全集的显式选择，避免搜索过滤把未显示消息意外排除。
    next.selectedMessageIds = all.filter(item => selected.has(item.id)).map(item => item.id)
    next.excludedMessageIds = []
    await mutateSelection(next)
  }

  async function setAllMessages(selected: boolean): Promise<void> {
    const ref = activeRef.value
    if (!ref) return
    const next = selectionFrom(ref)
    next.selectedMessageIds = selected ? activeMessages.value.map(message => message.id) : []
    next.excludedMessageIds = []
    await mutateSelection(next)
  }

  async function toggleToolEvents(include: boolean): Promise<void> {
    const ref = activeRef.value
    if (!ref) return
    const next = selectionFrom(ref)
    next.includeToolEvents = include
    await mutateSelection(next)
  }

  async function toggleArtifact(artifactId: string): Promise<void> {
    const ref = activeRef.value
    if (!ref) return
    const artifacts = activeItemArtifactIds()
    const selected = new Set(artifacts.filter(isArtifactSelected))
    if (selected.has(artifactId)) selected.delete(artifactId)
    else selected.add(artifactId)
    const next = selectionFrom(ref)
    next.selectedArtifactIds = artifacts.filter(id => selected.has(id))
    next.excludedArtifactIds = []
    await mutateSelection(next)
  }

  function activeItemArtifactIds(): string[] {
    // get 回读的完整包没有单独存入 state；从 activeFindings 无法得到产物，故打开时缓存。
    return activeArtifacts.value.map(artifact => artifact.id)
  }
  const activeArtifacts = ref<Array<{ id: string; name: string; sizeBytes?: number }>>([])

  async function redactActive(): Promise<boolean> {
    const ref = activeRef.value
    if (!ref || activeRules.value.length === 0) {
      error.value = t('chat.sessionRefs.redactionRulesRequired')
      return false
    }
    busyPackageId.value = ref.packageId
    error.value = ''
    try {
      const envelope = await redactSessionRef({
        sessionKey: ref.sessionKey,
        packageId: ref.packageId,
        expectedRevision: ref.rawRevision,
        expectedPackageSha256: ref.rawPackageSha256,
        rules: [...activeRules.value],
      })
      const previous = { ...ref }
      upsertSessionRefCard(envelope, { sessionKey: ref.sessionKey, workspaceId: context.workspaceId() || undefined }, previous)
      activeFindings.value = envelope.package.redaction?.findings || []
      notify(t('chat.sessionRefs.redacted', { count: envelope.secretFindingCount }))
      // redact 返回 raw 摘要；随后显式读取新生成的 redacted 变体并切换卡片锚点。
      await openPreview(ref.packageId, 'redacted')
      return true
    } catch (cause) {
      console.error('[sessionRefs] redact failed', cause)
      reportError(t('chat.sessionRefs.redactAction'), cause)
      return false
    } finally {
      busyPackageId.value = ''
    }
  }

  async function authorizeActive(): Promise<boolean> {
    const ref = activeRef.value
    if (!ref) return false
    const workspaceId = context.workspaceId()
    if (!workspaceId) {
      error.value = t('chat.sessionRefs.workspaceRequired')
      return false
    }
    busyPackageId.value = ref.packageId
    error.value = ''
    try {
      const expiresAt = expiryIso()
      const envelope = await authorizeSessionRef({
        sessionKey: ref.sessionKey,
        packageId: ref.packageId,
        expectedRevision: ref.rawRevision,
        expectedPackageSha256: ref.rawPackageSha256,
        permission: {
          owner: 'local-owner',
          subjects: [],
          scopes: ['context:use'],
          readOnly: true,
          sessionKey: ref.sessionKey,
          workspaceId,
          notBefore: null,
          expiresAt,
          authorizedAt: new Date().toISOString(),
          // Store 会重签 grantId，但不会延长既有 raw/redacted 的 expiresAt；
          // 续期时必须保留各自 subjects/scopes 并显式给新有效期，否则 UI 显示已授权仍会被读取裁决拒绝。
          raw: ref.rawGrant ? { ...ref.rawGrant, expiresAt, notBefore: null } : undefined,
          redacted: ref.redactedGrant
            ? { ...ref.redactedGrant, expiresAt, notBefore: null }
            : undefined,
        },
      })
      const previous = { ...ref }
      upsertSessionRefCard(envelope, { sessionKey: ref.sessionKey, workspaceId }, previous)
      notify(t('chat.sessionRefs.authorized'))
      await openPreview(ref.packageId, previous.variant)
      return true
    } catch (cause) {
      console.error('[sessionRefs] authorize failed', cause)
      reportError(t('chat.sessionRefs.authorizeAction'), cause)
      return false
    } finally {
      busyPackageId.value = ''
    }
  }

  function remove(packageId: string): void {
    removeSessionRefCard(packageId)
    if (previewPackageId.value === packageId) closePreview()
  }

  async function renderCard(packageId: string): Promise<SessionRefRenderResult | null> {
    const item = cards.value.find(card => card.id === packageId)
    const ref = item?.sessionRef
    const workspaceId = context.workspaceId()
    if (!ref || !workspaceId) return null
    const block = sessionRefBlockReason(item!, { sessionKey: context.sessionKey(), workspaceId })
    if (block) return null
    try {
      const result = await renderSessionRef({
        sessionKey: ref.sessionKey,
        packageId,
        variant: ref.variant,
        expectedRevision: ref.revision,
        expectedPackageSha256: ref.packageSha256,
        grantId: ref.grantId,
        workspaceId,
      })
      patchSessionRefCard(packageId, {
        packageId,
        lastRender: {
          packageId: result.packageId,
          chars: result.chars,
          selectedMessageCount: result.selectedMessageCount,
          truncated: result.truncated,
          omittedRanges: result.omittedRanges || [],
        },
        errorCode: undefined,
        errorMessage: undefined,
      })
      return result
    } catch (cause) {
      patchSessionRefCard(packageId, {
        packageId,
        errorCode: errorCode(cause),
        errorMessage: rpcErrorMessage(cause),
      })
      throw cause
    }
  }

  /** 组件按钮的完整预检；与 useChatSend 共用同一组本地安全判据和真实 render。 */
  async function validateForSend(): Promise<SessionRefRenderResult[]> {
    try {
      return await validateSessionRefsForSend({
        sessionKey: context.sessionKey(),
        workspaceId: context.workspaceId(),
        t: (key, params) => t(key, params || {}),
      })
    } catch (cause) {
      error.value = cause instanceof Error ? cause.message : String(cause)
      throw cause
    }
  }

  function blockMessage(code: SessionRefBlockCode, label = ''): string {
    const keyByCode: Record<SessionRefBlockCode, string> = {
      'invalid-state': 'blockInvalid',
      'session-mismatch': 'blockSession',
      'workspace-required': 'blockWorkspace',
      'workspace-mismatch': 'blockWorkspaceMismatch',
      'missing-grant': 'blockAuthorization',
      'missing-context-scope': 'blockAuthorization',
      'grant-not-yet-valid': 'blockAuthorization',
      'grant-expired': 'blockExpired',
      'variant-grant-invalid': 'blockVariant',
      'unresolved-secret': 'blockSecret',
      'reference-unavailable': 'blockUnavailable',
      'too-many-cards': 'tooManyCards',
    }
    return t(`chat.sessionRefs.${keyByCode[code]}`, { label, max: MAX_CARDS })
  }

  function blockedSendMessage(sessionKey: string, workspaceId?: string | null): string {
    const block = firstSessionRefBlock(sessionKey, workspaceId)
    return block ? blockMessage(block.code, block.label) : ''
  }

  return {
    t,
    locale,
    busy,
    busyPackageId,
    error,
    formatsError,
    products,
    redactionRules,
    pickerOpen,
    pasteOpen,
    pasteText,
    pasteFilename,
    sourceProduct,
    parsePreview,
    search,
    previewPackageId,
    activeItem,
    activeRef,
    activeMessages,
    activeArtifacts,
    activeFindings,
    activeRules,
    messageSearch,
    visibleMessages,
    cards,
    loadFormats,
    productFor,
    productCapability,
    canImport,
    capabilityLabel,
    importText,
    importFiles,
    openPreview,
    closePreview,
    isMessageSelected,
    isArtifactSelected,
    toggleMessage,
    setAllMessages,
    toggleToolEvents,
    toggleArtifact,
    redactActive,
    authorizeActive,
    remove,
    renderCard,
    validateForSend,
    blockedSendMessage,
    blockMessage,
    reportError,
  }
}

export type SessionRefComposer = ReturnType<typeof useSessionRefComposer>
