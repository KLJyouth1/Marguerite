import { computed, onScopeDispose, ref, watch, type Ref } from 'vue'
import i18n from '@/i18n'
import { useToasts } from '@/composables/useToasts'
import type { Attachment } from '@/types/chat'

const INLINE_THRESHOLD_BYTES = 2_000_000
const ATTACHMENT_TEXT_HARD_CAP_BYTES = INLINE_THRESHOLD_BYTES
const ATTACHMENT_IMAGE_HARD_CAP_BYTES = 5 * 1024 * 1024
const ATTACHMENT_PDF_HARD_CAP_BYTES = 30 * 1024 * 1024
const ATTACHMENT_OFFICE_HARD_CAP_BYTES = 30 * 1024 * 1024
// Text above the inline threshold routes through the staged upload path (the
// gateway proves the whole payload is UTF-8 before honoring this ceiling).
const ATTACHMENT_STAGED_TEXT_HARD_CAP_BYTES = 30 * 1024 * 1024
// Opaque types (archives, binaries, audio/video, unknown formats) stage up to
// this ceiling; their bytes land in the agent workspace, never in the prompt.
const ATTACHMENT_OPAQUE_HARD_CAP_BYTES = 30 * 1024 * 1024
const MAX_ATTACHMENTS = 10
const MAX_TOTAL_ATTACHMENT_BYTES = 60 * 1024 * 1024
const STAGED_UPLOAD_REFRESH_GRACE_MS = 30_000
// Email is held to the text cap (bounded text is extracted; large emails are
// large only due to attachments we never read), so it inlines and never stages.
const ATTACHMENT_EMAIL_HARD_CAP_BYTES = ATTACHMENT_TEXT_HARD_CAP_BYTES

type UploadResponseMeta = {
  fileUuid: string
  expiresAt?: number
  ttlSeconds?: number
}

type AttachmentPreparationOptions = {
  isCurrent?: () => boolean
  /**
   * Refresh this attachment collection instead of the visible composer.
   * Queued sends use their own snapshot and must never borrow or mutate a
   * draft that the operator is still editing.
   */
  attachments?: Attachment[]
}

// Per-addAttachments-call state so batch-wide rejections (the aggregate size
// cap) toast once instead of once per rejected file.
type AttachmentBatch = {
  totalSizeToastShown: boolean
}

const DOCX_MIME = 'application/vnd.openxmlformats-officedocument.wordprocessingml.document'
const XLSX_MIME = 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet'
const PPTX_MIME = 'application/vnd.openxmlformats-officedocument.presentationml.presentation'
const EML_MIME = 'message/rfc822'
const MBOX_MIME = 'application/mbox'
const MSG_MIME = 'application/vnd.ms-outlook'

const ATTACHMENT_IMAGE_MIMES = ['image/png', 'image/jpeg', 'image/gif', 'image/webp']
const ATTACHMENT_TEXT_MIMES = ['text/plain', 'text/markdown', 'text/html', 'text/csv', 'application/json']
const ATTACHMENT_OFFICE_MIMES = [DOCX_MIME, XLSX_MIME, PPTX_MIME]
const ATTACHMENT_EMAIL_MIMES = [EML_MIME, MBOX_MIME, MSG_MIME]
const ATTACHMENT_ALLOWED_MIMES = [...ATTACHMENT_IMAGE_MIMES, 'application/pdf', ...ATTACHMENT_TEXT_MIMES, ...ATTACHMENT_OFFICE_MIMES, ...ATTACHMENT_EMAIL_MIMES]
const ATTACHMENT_EXTENSION_MIMES: Record<string, string> = {
  png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif',
  webp: 'image/webp', pdf: 'application/pdf', txt: 'text/plain', md: 'text/markdown',
  markdown: 'text/markdown', html: 'text/html', htm: 'text/html', csv: 'text/csv', json: 'application/json',
  docx: DOCX_MIME, xlsx: XLSX_MIME, pptx: PPTX_MIME,
  eml: EML_MIME, mbox: MBOX_MIME, msg: MSG_MIME,
}

function isAllowedAttachmentMime(mime: string): boolean {
  return typeof mime === 'string' && ATTACHMENT_ALLOWED_MIMES.includes(mime)
}

function isImageAttachmentMime(mime: string): boolean {
  return typeof mime === 'string' && ATTACHMENT_IMAGE_MIMES.includes(mime)
}

function canStageAttachmentMime(mime: string): boolean {
  // Email is capped at the text limit, so it inlines and is never staged.
  // Everything else — rendered or opaque — has a staged path.
  return !ATTACHMENT_EMAIL_MIMES.includes(mime)
}

function attachmentHardCapBytes(mime: string): number {
  if (mime === 'application/pdf') return ATTACHMENT_PDF_HARD_CAP_BYTES
  if (isImageAttachmentMime(mime)) return ATTACHMENT_IMAGE_HARD_CAP_BYTES
  if (ATTACHMENT_OFFICE_MIMES.includes(mime)) return ATTACHMENT_OFFICE_HARD_CAP_BYTES
  if (ATTACHMENT_EMAIL_MIMES.includes(mime)) return ATTACHMENT_EMAIL_HARD_CAP_BYTES
  if (ATTACHMENT_TEXT_MIMES.includes(mime)) return ATTACHMENT_STAGED_TEXT_HARD_CAP_BYTES
  return ATTACHMENT_OPAQUE_HARD_CAP_BYTES
}

function resolveAttachmentMime(file: File): string {
  const name = file.name || ''
  const ext = name.includes('.') ? name.split('.').pop()?.toLowerCase() || '' : ''
  const extensionMime = ATTACHMENT_EXTENSION_MIMES[ext]
  if (file.type && isAllowedAttachmentMime(file.type)) return file.type
  return extensionMime || file.type || 'application/octet-stream'
}

// Unknown-but-textual uploads degrade to text/plain so the gateway's UTF-8
// fallback is reachable from the WebUI (the gateway re-validates). Bounded to
// the text cap range; binary (NUL byte / invalid UTF-8) stays rejected.
const TEXT_FALLBACK_MAX_SNIFF_BYTES = 4_000_000
async function fileLooksLikeUtf8Text(file: File): Promise<boolean> {
  if (file.size === 0 || file.size > TEXT_FALLBACK_MAX_SNIFF_BYTES) return false
  try {
    const bytes = new Uint8Array(await file.arrayBuffer())
    if (bytes.includes(0)) return false
    new TextDecoder('utf-8', { fatal: true }).decode(bytes)
    return true
  } catch {
    return false
  }
}

/**
 * 待发附件的跨路由草稿缓存。
 *
 * 为什么需要它：附件（含 File 句柄、已上传的 file_uuid、内联 base64）挂在
 * `ChatView` 的组件作用域里，去设置页再返回会整块卸载重建 —— 文字草稿能从
 * localStorage 回来，附件却因为没有「能重新读到的字节」被静默丢掉。
 *
 * 设计边界：
 *   · 只在调用方显式传入 `sessionKey` 时启用（测试与其它复用点保持独立实例）；
 *   · 按会话键隔离，切会话不会把 A 的附件带到 B；
 *   · 内存缓存保留 File 句柄，返回后重试/重传仍然可用；数量有上限，避免泄漏。
 */
const sessionAttachmentDrafts = new Map<string, Attachment[]>()
const MAX_SESSION_DRAFTS = 6

let attachmentLocalIdSeq = 1
function nextAttachmentLocalId(): number {
  return attachmentLocalIdSeq++
}

function rememberSessionDraft(key: string, attachments: Attachment[]): void {
  if (!key) return
  // 先删后插：让最近使用的会话排到 Map 末尾，超限时淘汰最久未用的。
  sessionAttachmentDrafts.delete(key)
  sessionAttachmentDrafts.set(key, attachments)
  while (sessionAttachmentDrafts.size > MAX_SESSION_DRAFTS) {
    const oldest = sessionAttachmentDrafts.keys().next().value
    if (oldest === undefined) break
    sessionAttachmentDrafts.delete(oldest)
  }
}

type UseChatAttachmentsOptions = {
  /** 会话键：传入时，附件草稿随会话跨路由保留（ChatView 使用）。 */
  sessionKey?: Ref<string>
}

export function useChatAttachments(options: UseChatAttachmentsOptions = {}) {
  const { pushToast } = useToasts()
  const initialSessionKey = options.sessionKey?.value || ''
  const pendingAttachments = ref<Attachment[]>(
    initialSessionKey ? (sessionAttachmentDrafts.get(initialSessionKey) ?? []) : [],
  )
  // local_id 必须跨实例唯一：恢复的附件保留了旧 id，新加的若从 1 重新计数
  // 会与恢复项撞号，导致上传/删除命中错误条目。
  const nextAttachmentId = ref(nextAttachmentLocalId())

  // 会话键存在时启用草稿缓存：卸载（去设置页）保存，重新挂载/切回该会话时恢复。
  // 若挂载时会话键尚未解析出来（''），等它落定后由 watch 恢复，不丢草稿。
  if (options.sessionKey) {
    const sessionKey = options.sessionKey
    watch(sessionKey, (key, previousKey) => {
      if (previousKey) rememberSessionDraft(previousKey, pendingAttachments.value)
      pendingAttachments.value = key ? (sessionAttachmentDrafts.get(key) ?? []) : []
    })
    onScopeDispose(() => {
      const key = sessionKey.value || ''
      if (key) rememberSessionDraft(key, pendingAttachments.value)
    })
  }
  const refreshInFlightAttachmentIds = new Set<number>()
  const refreshInFlightAttachmentCount = ref(0)
  const attachmentWorkBusy = computed(() =>
    refreshInFlightAttachmentCount.value > 0
    || pendingAttachments.value.some(
      attachment => attachment.kind === 'inline_pending' || attachment.kind === 'uploading',
    ),
  )

  function onFileInputChange(e: Event) {
    const target = e.target as HTMLInputElement
    if (target.files) {
      void addAttachments(Array.from(target.files))
      target.value = ''
    }
  }

  async function addAttachments(files: File[]) {
    const batch: AttachmentBatch = { totalSizeToastShown: false }
    for (const file of files) {
      // One toast for the whole batch when the count cap is hit — a per-file
      // repeat would only evict more useful toasts.
      if (activeAttachmentCount() >= MAX_ATTACHMENTS) {
        pushToast(i18n.global.t('chat.toast.tooManyAttachments', { max: MAX_ATTACHMENTS }), { tone: 'danger' })
        return
      }
      await addAttachmentFile(file, batch)
    }
  }

  async function addAttachment(file: File) {
    await addAttachments([file])
  }

  async function addAttachmentFile(file: File, batch: AttachmentBatch) {
    const fileName = file.name || 'Untitled file'
    if (file.size === 0) {
      pushToast(i18n.global.t('chat.toast.emptyFile', { name: fileName }), { tone: 'danger' })
      return
    }

    let mime = resolveAttachmentMime(file)
    if (!isAllowedAttachmentMime(mime)) {
      if (await fileLooksLikeUtf8Text(file)) {
        // Unknown-but-textual uploads degrade to text/plain so the gateway's
        // UTF-8 fallback is reachable from the WebUI (the gateway re-validates).
        mime = 'text/plain'
      }
      // Anything else is an opaque attachment: it uploads under its resolved
      // label and the gateway stages the bytes for the agent workspace.
    }
    const hardCap = attachmentHardCapBytes(mime)
    if (file.size > hardCap) {
      pushToast(i18n.global.t('chat.toast.fileTooLarge', { name: fileName, cap: formatMiB(hardCap) }), { tone: 'danger' })
      return
    }
    if (!canAcceptAttachment(fileName, file.size, batch)) return

    const localId = nextAttachmentId.value++

    if (file.size <= INLINE_THRESHOLD_BYTES) {
      pendingAttachments.value.push({ kind: 'inline_pending', local_id: localId, name: fileName, mime, size: file.size, file })
      const reader = new FileReader()
      reader.onload = (e) => {
        const dataUrl = e.target?.result as string
        const b64 = dataUrl?.split(',')[1] || ''
        const idx = pendingAttachments.value.findIndex(a => a.local_id === localId)
        if (idx >= 0) {
          pendingAttachments.value[idx] = { kind: 'inline', local_id: localId, name: fileName, mime, size: file.size, data: b64, dataUrl, file }
        }
      }
      reader.onerror = () => {
        const message = i18n.global.t('chat.toast.couldNotReadFile', { name: fileName })
        markAttachmentFailed(localId, file, mime, message)
        pushToast(message, { tone: 'danger' })
      }
      reader.readAsDataURL(file)
      return
    }

    if (!canStageAttachmentMime(mime)) {
      pushToast(i18n.global.t('chat.toast.fileTooLarge', { name: fileName, cap: formatMiB(hardCap) }), { tone: 'danger' })
      return
    }

    pendingAttachments.value.push({ kind: 'uploading', local_id: localId, name: fileName, mime, size: file.size, file })
    uploadAttachmentStaged(file, mime, localId).catch((err) => {
      const message = uploadFailureMessage(err)
      markAttachmentFailed(localId, file, mime, message)
      pushToast(`${i18n.global.t('chat.toast.uploadFailed', { name: fileName })}: ${message}`, { tone: 'danger' })
    })
  }

  async function uploadAttachmentStaged(file: File, mime: string, localId: number) {
    const meta = await uploadAttachmentFile(file, mime)
    const idx = pendingAttachments.value.findIndex(a => a.local_id === localId)
    if (idx >= 0) {
      pendingAttachments.value[idx] = {
        kind: 'staged',
        local_id: localId,
        name: file.name || 'Untitled file',
        mime,
        size: file.size,
        file_uuid: meta.fileUuid,
        expires_at: meta.expiresAt,
        ttl_seconds: meta.ttlSeconds,
        file,
      }
    }
  }

  async function uploadAttachmentFile(file: File, mime: string): Promise<UploadResponseMeta> {
    const form = new FormData()
    form.append('file', file, file.name)
    form.append('mime', mime)
    const response = await fetch('/api/v1/files/upload', {
      method: 'POST',
      body: form,
      credentials: 'same-origin',
      headers: uploadAuthHeaders(),
    })
    if (!response.ok) {
      const detail = await response.text().catch(() => '')
      throw new Error(`HTTP ${response.status} ${detail}`)
    }
    const result = await response.json()
    return uploadResponseMeta(result)
  }

  function removeAttachment(index: number) {
    pendingAttachments.value.splice(index, 1)
  }

  async function retryAttachment(index: number) {
    const attachment = pendingAttachments.value[index]
    if (!attachment || attachment.kind !== 'failed') return
    if (!attachment.file) {
      pushToast(`Cannot retry ${attachment.name}: select the file again`, { tone: 'danger' })
      return
    }
    pendingAttachments.value.splice(index, 1)
    await addAttachment(attachment.file)
  }

  function markAttachmentFailed(
    localId: number,
    file: File,
    mime: string,
    error: string,
    attachments: Attachment[] = pendingAttachments.value,
  ) {
    const idx = attachments.findIndex(a => a.local_id === localId)
    if (idx >= 0) {
      attachments[idx] = {
        kind: 'failed',
        local_id: localId,
        name: file.name || 'Untitled file',
        mime,
        size: file.size,
        error,
        file,
      }
    }
  }

  function hasPendingAttachmentWork(): boolean {
    return attachmentWorkBusy.value
  }

  async function prepareAttachmentsForSend(options: AttachmentPreparationOptions = {}): Promise<boolean> {
    const isCurrent = options.isCurrent ?? (() => true)
    const attachments = options.attachments ?? pendingAttachments.value
    const staged = [...attachments].filter(stagedUploadNeedsRefresh)
    for (const attachment of staged) {
      if (!isCurrent()) return false
      if (refreshInFlightAttachmentIds.has(attachment.local_id)) return false
      const idx = attachments.findIndex(a => a.local_id === attachment.local_id)
      if (idx < 0 || attachments[idx].kind !== 'staged') continue
      if (!attachment.file) {
        attachments[idx] = {
          kind: 'failed',
          local_id: attachment.local_id,
          name: attachment.name,
          mime: attachment.mime,
          size: attachment.size,
          error: 'Upload expired; select the file again',
        }
        pushToast(`Upload expired for ${attachment.name}: select the file again`, { tone: 'danger' })
        return false
      }
      refreshInFlightAttachmentIds.add(attachment.local_id)
      refreshInFlightAttachmentCount.value = refreshInFlightAttachmentIds.size
      try {
        const meta = await uploadAttachmentFile(attachment.file, attachment.mime)
        if (!isCurrent()) return false
        const currentIdx = attachments.findIndex(a => a.local_id === attachment.local_id)
        if (currentIdx < 0 || attachments[currentIdx].kind !== 'staged') continue
        attachments[currentIdx] = {
          kind: 'staged',
          local_id: attachment.local_id,
          name: attachment.name,
          mime: attachment.mime,
          size: attachment.size,
          file_uuid: meta.fileUuid,
          expires_at: meta.expiresAt,
          ttl_seconds: meta.ttlSeconds,
          file: attachment.file,
        }
      } catch (err: unknown) {
        if (!isCurrent()) return false
        const message = uploadFailureMessage(err)
        markAttachmentFailed(
          attachment.local_id,
          attachment.file,
          attachment.mime,
          message,
          attachments,
        )
        pushToast(`${i18n.global.t('chat.toast.uploadFailed', { name: attachment.name })}: ${message}`, { tone: 'danger' })
        return false
      } finally {
        refreshInFlightAttachmentIds.delete(attachment.local_id)
        refreshInFlightAttachmentCount.value = refreshInFlightAttachmentIds.size
      }
    }
    return true
  }

  function activeAttachmentCount(): number {
    return pendingAttachments.value.filter(attachmentCountsTowardLimits).length
  }

  function canAcceptAttachment(fileName: string, size: number, batch: AttachmentBatch): boolean {
    const activeAttachments = pendingAttachments.value.filter(attachmentCountsTowardLimits)
    if (activeAttachments.length >= MAX_ATTACHMENTS) {
      pushToast(i18n.global.t('chat.toast.tooManyAttachments', { max: MAX_ATTACHMENTS }), { tone: 'danger' })
      return false
    }
    const totalBytes = activeAttachments.reduce((sum, attachment) => sum + (attachment.size || 0), 0) + size
    if (totalBytes > MAX_TOTAL_ATTACHMENT_BYTES) {
      // Every file is still evaluated (a smaller later file may fit under the
      // total), but the rejection toasts once per batch.
      if (!batch.totalSizeToastShown) {
        batch.totalSizeToastShown = true
        pushToast(
          i18n.global.t('chat.toast.attachmentsTotalTooLarge', { name: fileName, max: formatMiB(MAX_TOTAL_ATTACHMENT_BYTES) }),
          { tone: 'danger' },
        )
      }
      return false
    }
    return true
  }

  return {
    pendingAttachments,
    attachmentWorkBusy,
    onFileInputChange,
    addAttachments,
    addAttachment,
    removeAttachment,
    retryAttachment,
    hasPendingAttachmentWork,
    prepareAttachmentsForSend,
  }
}

function uploadAuthHeaders(): HeadersInit | undefined {
  try {
    const token = globalThis.sessionStorage?.getItem('marguerite.wsToken')?.trim()
    return token ? { Authorization: `Bearer ${token}` } : undefined
  } catch {
    return undefined
  }
}

function uploadFailureMessage(err: unknown): string {
  if (err instanceof Error) return err.message
  return String(err)
}

function uploadResponseMeta(result: unknown): UploadResponseMeta {
  const record = (result && typeof result === 'object' ? result : {}) as {
    file_uuid?: unknown
    expires_at?: unknown
    ttl_seconds?: unknown
  }
  const fileUuid = typeof record.file_uuid === 'string' ? record.file_uuid.trim() : ''
  if (!fileUuid) throw new Error('Upload response missing file_uuid')
  const expiresAt = typeof record.expires_at === 'number' && Number.isFinite(record.expires_at)
    ? record.expires_at
    : undefined
  const ttlSeconds = typeof record.ttl_seconds === 'number' && Number.isFinite(record.ttl_seconds)
    ? record.ttl_seconds
    : undefined
  return { fileUuid, expiresAt, ttlSeconds }
}

function stagedUploadNeedsRefresh(attachment: Attachment): boolean {
  if (attachment.kind !== 'staged') return false
  // 服务端没给 expires_at（旧侧车 / 字段漂移）时**按需要刷新处理**：
  // 旧实现直接 return false，过期后仍把旧 uuid 发上去，网关 404 →
  // 用户看到的是「附件在输入框里，模型却说没有文件」。多发一次上传，
  // 换来「发送前字节一定还在」。
  if (typeof attachment.expires_at !== 'number' || !Number.isFinite(attachment.expires_at)) return true
  return attachment.expires_at * 1000 <= Date.now() + STAGED_UPLOAD_REFRESH_GRACE_MS
}

function attachmentCountsTowardLimits(attachment: Attachment): boolean {
  return attachment.kind !== 'failed'
}

function formatMiB(bytes: number): string {
  // Floor to one decimal for caps that are not whole MiB (the 2,000,000-byte
  // email cap) so the stated limit never exceeds the enforced one.
  const mib = bytes / 1024 / 1024
  return `${Number.isInteger(mib) ? mib : Math.floor(mib * 10) / 10} MiB`
}
