import { ref } from 'vue'
import { renderSessionRef } from '@/api/sessionRefs'
import type {
  SessionRefAccessGrant,
  SessionRefEnvelope,
  SessionRefFinding,
  SessionRefOmittedRange,
  SessionRefRenderResult,
  SessionRefSelection,
  SessionRefVariant,
} from '@/api/sessionRefs'

/** 输入框里的结构化引用实体；kind + id 是稳定身份，label 只用于展示。 */
export interface ContextRefItem {
  /** file/folder/rule/session/artifact 为材料；skill/mcp/plugin 为本轮能力；session_ref 为外部会话包。 */
  kind: string
  id: string
  label: string
  description?: string
  path?: string
  /** 恢复草稿后目录核验失败：保留 chip 并明示，不静默丢弃。 */
  unavailable?: boolean
  /** 原始失效原因（后端错误串或本地判定说明）：只用于 title/诊断，不拼进正文。 */
  unavailableReason?: string
  /** 稳定原因码：界面据此映射成人话；后端只回 reason 时为空，落到通用文案。 */
  unavailableCode?: string
  /** 仅 kind=session_ref 使用；普通 @ 引用没有这份授权/修订状态。 */
  sessionRef?: SessionRefCardState
}

export interface SessionRefCardState {
  sessionKey: string
  /** 最近一次成功授权/发送所用的工作区；与当前发送工作区不一致时必须重新授权。 */
  workspaceId?: string
  packageId: string
  variant: SessionRefVariant
  revision: number
  packageSha256: string
  grantId: string
  /** update/redact/authorize 的写接口始终以 raw 修订为 expected*，故单独保存 raw 锚点。 */
  rawRevision: number
  rawPackageSha256: string
  title: string
  product: string
  startedAt?: string | null
  endedAt?: string | null
  messageCount: number
  selectedMessageCount: number
  artifactCount: number
  selectedArtifactCount: number
  findingCount: number
  secretFindingCount: number
  /** 服务端扫描明细只含类别/消息/字段，不含命中正文；用于判断当前选择是否仍暴露秘密。 */
  findings: SessionRefFinding[]
  redactionStatus: string
  redactionRules: string[]
  selection: SessionRefSelection
  contextScopes: string[]
  contextExpiresAt?: string | null
  contextNotBefore?: string | null
  contextWorkspaceId?: string | null
  variantExpiresAt?: string | null
  variantHasReadScope: boolean
  rawGrant?: SessionRefAccessGrant | null
  redactedGrant?: SessionRefAccessGrant | null
  lastRender?: SessionRefRenderSummary | null
  errorCode?: string
  errorMessage?: string
}

export interface SessionRefRenderSummary {
  packageId: string
  chars: number
  selectedMessageCount: number
  truncated: boolean
  omittedRanges: SessionRefOmittedRange[]
}

export interface SessionRefSendRef {
  packageId: string
  variant: SessionRefVariant
  revision: number
  packageSha256: string
  grantId: string
}

export type SessionRefBlockCode =
  | 'invalid-state'
  | 'session-mismatch'
  | 'workspace-required'
  | 'workspace-mismatch'
  | 'missing-grant'
  | 'missing-context-scope'
  | 'grant-not-yet-valid'
  | 'grant-expired'
  | 'variant-grant-invalid'
  | 'unresolved-secret'
  | 'reference-unavailable'
  | 'too-many-cards'

const items = ref<ContextRefItem[]>([])
const budgetReceipts = ref<Record<string, SessionRefRenderSummary[]>>({})
const sessionRefSendError = ref<{ sessionKey: string; code: string; message: string } | null>(null)
const CAPABILITY_KINDS = new Set(['skill', 'mcp', 'plugin'])
export type CapabilityRefItem = ContextRefItem & { kind: 'skill' | 'mcp' | 'plugin' }

export function useContextRefs() {
  return items
}

export function isCapabilityRef(item: ContextRefItem): item is CapabilityRefItem {
  return CAPABILITY_KINDS.has(item.kind)
}

export function isSessionRef(item: ContextRefItem): boolean {
  return item.kind === 'session_ref'
}

export function addContextRef(item: ContextRefItem) {
  const dup = items.value.some((x) => x.kind === item.kind && x.id === item.id)
  if (!dup) items.value = [...items.value, { ...item, unavailable: false, unavailableReason: undefined, unavailableCode: undefined }]
}

export function upsertSessionRefCard(
  envelope: SessionRefEnvelope,
  context: { sessionKey: string; workspaceId?: string; preferredVariant?: SessionRefVariant },
  previous?: SessionRefCardState | null,
): ContextRefItem {
  const pkg = envelope.package
  const permission = envelope.permission || pkg.permission
  const envelopeVariant = envelope.variant || pkg.variant || 'raw'
  const variant = context.preferredVariant || envelopeVariant
  const selection = pkg.selection || {}
  const variantGrant = permission?.[variant]
  // 写接口返回 raw 信封时，raw 锚点必须取该信封的修订，即使 UI 仍显示 redacted。
  const isRaw = envelopeVariant === 'raw'
  const rawRevision = isRaw ? envelope.revision : (previous?.rawRevision ?? envelope.revision)
  const rawPackageSha256 = isRaw
    ? envelope.packageSha256
    : (previous?.rawPackageSha256 ?? envelope.packageSha256)
  const state: SessionRefCardState = {
    sessionKey: context.sessionKey,
    workspaceId: permission?.workspaceId || context.workspaceId || previous?.workspaceId,
    packageId: envelope.packageId,
    variant,
    // raw 写响应不能覆盖当前 redacted 的发送摘要；随后 get(redacted) 会填入真实值。
    revision: variant === envelopeVariant ? envelope.revision : (previous?.revision ?? envelope.revision),
    packageSha256: variant === envelopeVariant
      ? envelope.packageSha256
      : (previous?.packageSha256 ?? envelope.packageSha256),
    grantId: envelope.grantId || permission?.grantId || '',
    rawRevision,
    rawPackageSha256,
    title: pkg.session?.title?.trim() || pkg.session?.externalId || envelope.packageId,
    product: pkg.source?.product || 'generic',
    startedAt: pkg.session?.startedAt,
    endedAt: pkg.session?.endedAt,
    messageCount: pkg.messages?.length ?? envelope.selectedMessageCount,
    selectedMessageCount: envelope.selectedMessageCount,
    artifactCount: pkg.artifacts?.length ?? envelope.selectedArtifactCount,
    selectedArtifactCount: envelope.selectedArtifactCount,
    findingCount: envelope.findingCount,
    secretFindingCount: envelope.secretFindingCount,
    findings: [...(pkg.redaction?.findings || [])],
    redactionStatus: pkg.redaction?.status || 'none',
    redactionRules: [...(pkg.redaction?.rules || [])],
    selection: {
      ...selection,
      omittedRanges: [...(selection.omittedRanges || [])],
    },
    contextScopes: [...(permission?.scopes || [])],
    contextExpiresAt: permission?.expiresAt,
    contextNotBefore: permission?.notBefore,
    contextWorkspaceId: permission?.workspaceId,
    variantExpiresAt: variantGrant?.expiresAt,
    variantHasReadScope: Boolean(variantGrant?.scopes?.includes(`${variant}:read`)),
    rawGrant: permission?.raw ? { ...permission.raw } : previous?.rawGrant,
    redactedGrant: permission?.redacted ? { ...permission.redacted } : previous?.redactedGrant,
    lastRender: previous?.lastRender ?? null,
    errorCode: undefined,
    errorMessage: undefined,
  }
  const item: ContextRefItem = {
    kind: 'session_ref',
    id: envelope.packageId,
    label: state.title,
    description: state.product,
    // 成功 get/写响应证明包可读，清除草稿恢复时的 unavailable；render 错误走 sessionRef.errorCode。
    unavailable: false,
    unavailableReason: undefined,
    unavailableCode: undefined,
    sessionRef: state,
  }
  const index = items.value.findIndex(x => x.kind === 'session_ref' && x.id === envelope.packageId)
  if (index < 0) items.value = [...items.value, item]
  else items.value = items.value.map((x, i) => i === index ? item : x)
  return item
}

export function patchSessionRefCard(
  packageId: string,
  patch: Partial<SessionRefCardState> & Pick<SessionRefCardState, 'packageId'>,
): void {
  items.value = items.value.map((item) => {
    if (item.kind !== 'session_ref' || item.id !== packageId || !item.sessionRef) return item
    const sessionRef = { ...item.sessionRef, ...patch }
    return {
      ...item,
      sessionRef,
      unavailableCode: patch.errorCode,
      unavailableReason: patch.errorMessage,
      ...(patch.errorCode === undefined ? { unavailable: false } : {}),
    }
  })
}

export function removeContextRef(kind: string, id: string) {
  items.value = items.value.filter((x) => !(x.kind === kind && x.id === id))
}

export function removeSessionRefCard(packageId: string) {
  removeContextRef('session_ref', packageId)
}

export function consumeSessionRefs(
  sessionKey: string,
  sentSessionRefs: readonly SessionRefSendRef[],
): void {
  const sentById = new Map(sentSessionRefs.map(ref => [ref.packageId, ref]))
  items.value = items.value.filter((item) => {
    if (item.kind !== 'session_ref' || item.sessionRef?.sessionKey !== sessionKey) return true
    const sent = sentById.get(item.id)
    if (!sent) return true
    const current = item.sessionRef
    const unchanged = current.variant === sent.variant
      && current.revision === sent.revision
      && current.packageSha256 === sent.packageSha256
      && current.grantId === sent.grantId
    // 等待发送期间用户更新/重新授权过同一包：保留新状态供下一稿确认。
    return !unchanged
  })
}

export function clearOrdinaryContextRefs(): void {
  items.value = items.value.filter(item => item.kind === 'session_ref')
}

export function clearContextRefs() {
  items.value = []
}

/** 发送时快照，避免异步过程中用户继续增删导致负载与 UI 不一致。 */
export function snapshotContextRefs(): ContextRefItem[] {
  return items.value.filter(item => !item.unavailable).map((x) => ({
    ...x,
    ...(x.sessionRef ? { sessionRef: { ...x.sessionRef } } : {}),
  }))
}

export function snapshotCapabilityRefs(): CapabilityRefItem[] {
  return snapshotContextRefs().filter(isCapabilityRef)
}

export function snapshotMaterialRefs(): ContextRefItem[] {
  // session_ref 走 chat.send.sessionRefs，绝不能降格成普通 contextRefs。
  return snapshotContextRefs().filter(item => !isCapabilityRef(item) && !isSessionRef(item))
}

export function sessionRefCards(): ContextRefItem[] {
  return items.value.filter(isSessionRef)
}

export function snapshotSessionRefs(sessionKey: string): SessionRefSendRef[] {
  return sessionRefCards()
    .filter(item => item.sessionRef?.sessionKey === sessionKey && !item.unavailable)
    .map(item => {
      const ref = item.sessionRef!
      return {
        packageId: ref.packageId,
        variant: ref.variant,
        revision: ref.revision,
        packageSha256: ref.packageSha256,
        grantId: ref.grantId,
      }
    })
}

export function sameSessionRefs(a: readonly SessionRefSendRef[], b: readonly SessionRefSendRef[]): boolean {
  return JSON.stringify(a) === JSON.stringify(b)
}

function timestampMs(value?: string | null): number | null {
  if (!value) return null
  const parsed = Date.parse(value)
  return Number.isFinite(parsed) ? parsed : Number.NaN
}

function selectedForFinding(ref: SessionRefCardState, messageId: string): boolean {
  if (!messageId) return true
  if (ref.selection.excludedMessageIds?.includes(messageId)) return false
  if (ref.selection.selectedMessageIds && !ref.selection.selectedMessageIds.includes(messageId)) return false
  return true
}

/**
 * 只阻断本轮实际会暴露的 secret：已排除消息、未选消息和未包含的工具事件不参与。
 * 这与 core render_untrusted_context 的扫描范围保持一致；其他敏感类别仅提示，不自动视为秘密。
 */
export function exposedUnresolvedSecretCount(ref: SessionRefCardState): number {
  return ref.findings.filter((finding) => {
    if (finding.category !== 'secret') return false
    if (!selectedForFinding(ref, finding.messageId)) return false
    if (finding.field === 'toolEvents' && !ref.selection.includeToolEvents) return false
    return true
  }).length
}

export function sessionRefBlockReason(
  item: ContextRefItem,
  context: { sessionKey: string; workspaceId?: string | null; nowMs?: number },
): SessionRefBlockCode | null {
  if (item.unavailable) return 'reference-unavailable'
  const ref = item.sessionRef
  if (!ref || !ref.packageId || !ref.packageSha256 || !ref.revision) return 'invalid-state'
  // 最近一次服务端 render 失败保留为可见错误，但不在本地永久禁用重试；
  // 下一次发送仍会真实调用 render，篡改/过期由服务端再次裁决。
  if (ref.sessionKey !== context.sessionKey) return 'session-mismatch'
  if (!context.workspaceId) return 'workspace-required'
  if (ref.contextWorkspaceId && ref.contextWorkspaceId !== context.workspaceId) return 'workspace-mismatch'
  if (!ref.grantId) return 'missing-grant'
  if (!ref.contextScopes.includes('context:use')) return 'missing-context-scope'
  const now = context.nowMs ?? Date.now()
  const notBefore = timestampMs(ref.contextNotBefore)
  const expiresAt = timestampMs(ref.contextExpiresAt)
  if (notBefore !== null && Number.isNaN(notBefore)) return 'invalid-state'
  if (notBefore !== null && notBefore > now) return 'grant-not-yet-valid'
  if (expiresAt === null || Number.isNaN(expiresAt) || expiresAt <= now) return 'grant-expired'
  const variantExpiry = timestampMs(ref.variantExpiresAt)
  if (!ref.variantHasReadScope || variantExpiry === null || Number.isNaN(variantExpiry) || variantExpiry <= now) {
    return 'variant-grant-invalid'
  }
  if (exposedUnresolvedSecretCount(ref) > 0) return 'unresolved-secret'
  return null
}

export function sessionRefCardsForSession(sessionKey: string): ContextRefItem[] {
  return sessionRefCards().filter(item => item.sessionRef?.sessionKey === sessionKey)
}

export function firstSessionRefBlock(
  sessionKey: string,
  workspaceId?: string | null,
): { code: SessionRefBlockCode; label: string } | null {
  const cards = sessionRefCardsForSession(sessionKey)
  if (cards.length > 8) return { code: 'too-many-cards', label: '' }
  for (const item of cards) {
    const code = sessionRefBlockReason(item, { sessionKey, workspaceId })
    if (code) return { code, label: item.label }
  }
  return null
}

export function rememberSessionRefRenderReceipts(
  sessionKey: string,
  results: SessionRefRenderResult[],
): void {
  budgetReceipts.value = {
    ...budgetReceipts.value,
    [sessionKey]: results.map(result => ({
      packageId: result.packageId,
      chars: result.chars,
      selectedMessageCount: result.selectedMessageCount,
      truncated: result.truncated,
      omittedRanges: [...(result.omittedRanges as SessionRefOmittedRange[])],
    })),
  }
}

export function sessionRefBudgetReceipts(sessionKey: string): SessionRefRenderSummary[] {
  return budgetReceipts.value[sessionKey] || []
}

export function dismissSessionRefBudgetReceipts(sessionKey: string): void {
  const next = { ...budgetReceipts.value }
  delete next[sessionKey]
  budgetReceipts.value = next
}

export function sessionRefSendBlockedReason(sessionKey: string): string {
  return sessionRefSendError.value?.sessionKey === sessionKey
    ? sessionRefSendError.value.message
    : ''
}

export function clearSessionRefSendError(sessionKey?: string): void {
  if (!sessionKey || sessionRefSendError.value?.sessionKey === sessionKey) {
    sessionRefSendError.value = null
  }
}

/**
 * 所有发送入口共用的服务端预检：逐包 render，而不是只信浏览器里的过期状态。
 * 成功后才允许构造 chat.send；任一失败保留卡片与草稿并抛出结构化原因。
 */
export async function validateSessionRefsForSend(input: {
  sessionKey: string
  workspaceId?: string | null
  /** 队列/重试使用冻结摘要；普通发送缺省读取当前卡片。 */
  refs?: SessionRefSendRef[]
  /** 普通发送先检查当前卡片的本地状态；队列冻结快照无法重建选择/明细时只做服务端裁决。 */
  checkLocal?: boolean
  t: (key: string, params?: Record<string, unknown>) => string
  /** 发送组合式复用同一个 RPC client；默认走 Pinia RPC store。 */
  render?: (params: {
    sessionKey: string
    packageId: string
    variant: SessionRefVariant
    expectedRevision: number
    expectedPackageSha256: string
    grantId: string
    workspaceId: string
  }) => Promise<SessionRefRenderResult>
}): Promise<SessionRefRenderResult[]> {
  const { sessionKey, workspaceId, t } = input
  const render = input.render || renderSessionRef
  clearSessionRefSendError(sessionKey)
  const refs = input.refs || snapshotSessionRefs(sessionKey)
  const block = input.checkLocal === false
    ? null
    : firstSessionRefBlock(sessionKey, workspaceId)
  if (block) {
    const blockKey: Record<SessionRefBlockCode, string> = {
      'invalid-state': 'blockInvalid',
      'session-mismatch': 'blockSession',
      'workspace-required': 'blockWorkspace',
      'workspace-mismatch': 'blockWorkspaceMismatch',
      'missing-grant': 'blockAuthorization',
      'missing-context-scope': 'blockAuthorization',
      'grant-not-yet-valid': 'blockExpired',
      'grant-expired': 'blockExpired',
      'variant-grant-invalid': 'blockVariant',
      'unresolved-secret': 'blockSecret',
      'reference-unavailable': 'blockUnavailable',
      'too-many-cards': 'tooManyCards',
    }
    const message = t(`chat.sessionRefs.${blockKey[block.code]}`, { label: block.label, max: 8 })
    sessionRefSendError.value = { sessionKey, code: block.code, message }
    throw new Error(message)
  }
  if (refs.length > 8) {
    const message = t('chat.sessionRefs.tooManyCards', { max: 8 })
    sessionRefSendError.value = { sessionKey, code: 'too-many-cards', message }
    throw new Error(message)
  }
  if (!workspaceId) {
    const message = t('chat.sessionRefs.blockWorkspace', { label: '', max: 8 })
    sessionRefSendError.value = { sessionKey, code: 'workspace-required', message }
    throw new Error(message)
  }
  const results: SessionRefRenderResult[] = []
  for (const ref of refs) {
    try {
      const result = await render({
        sessionKey,
        packageId: ref.packageId,
        variant: ref.variant,
        expectedRevision: ref.revision,
        expectedPackageSha256: ref.packageSha256,
        grantId: ref.grantId,
        workspaceId,
      })
      patchSessionRefCard(ref.packageId, {
        packageId: ref.packageId,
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
      results.push(result)
    } catch (error) {
      const code = (error as { code?: string })?.code || 'SESSION_REF_RENDER_FAILED'
      const detail = (error as { message?: string })?.message || String(error)
      patchSessionRefCard(ref.packageId, {
        packageId: ref.packageId,
        errorCode: code,
        errorMessage: detail,
      })
      const message = t('chat.sessionRefs.blockRender', { label: ref.packageId })
      sessionRefSendError.value = { sessionKey, code, message: `${message} (${code})` }
      const wrapped = new Error(message) as Error & { code?: string }
      wrapped.code = code
      throw wrapped
    }
  }
  rememberSessionRefRenderReceipts(sessionKey, results)
  return results
}
