import { watch, type Ref } from 'vue'
import type { ContextRefItem } from './contextRefs'
import type { Attachment } from '@/types/chat'

const DRAFT_KEY_PREFIX = 'marguerite.chat.draft:'
const ENTITIES_KEY_PREFIX = 'marguerite.chat.draft-entities:'
const MAX_DRAFT_CHARS = 100_000
const MAX_INLINE_ATTACHMENT_CHARS = 750_000

export interface UseChatDraftPersistenceOptions {
  sessionKey: Ref<string>
  inputText: Ref<string>
  references?: Ref<ContextRefItem[]>
  attachments?: Ref<Attachment[]>
  selectionStart?: Ref<number>
  selectionEnd?: Ref<number>
  validateReferences?: (refs: ContextRefItem[]) => Promise<ContextRefItem[]>
}

interface StoredEntities {
  text?: string
  references: ContextRefItem[]
  attachments: Attachment[]
  selectionStart: number
  selectionEnd: number
}

function storageKey(prefix: string, key: string): string {
  return prefix + key
}

function clampSelectionOffset(value: unknown, textLength: number): number {
  return Math.min(textLength, Math.max(0, Math.floor(Number(value) || 0)))
}

function readJson(key: string): Partial<StoredEntities> | null {
  try {
    const raw = localStorage.getItem(key)
    return raw ? JSON.parse(raw) as Partial<StoredEntities> : null
  } catch (error) {
    console.warn('[chat-draft] 草稿 JSON 解析失败，按无草稿处理', key, error)
    return null
  }
}

export function serializableAttachment(attachment: Attachment): Attachment {
  const base = {
    local_id: attachment.local_id,
    name: attachment.name,
    mime: attachment.mime,
    size: attachment.size,
  }
  if (attachment.kind === 'staged' && attachment.file_uuid) {
    if (attachment.expires_at && attachment.expires_at * 1000 <= Date.now()) {
      return { ...base, kind: 'failed', error: 'Upload expired; select the file again' }
    }
    return {
      ...base,
      kind: 'staged',
      file_uuid: attachment.file_uuid,
      expires_at: attachment.expires_at,
      ttl_seconds: attachment.ttl_seconds,
    }
  }
  if (attachment.kind === 'inline' && attachment.data) {
    if (attachment.data.length <= MAX_INLINE_ATTACHMENT_CHARS) {
      return { ...base, kind: 'inline', data: attachment.data }
    }
    return { ...base, kind: 'failed', error: 'Local attachment is too large to restore; select it again' }
  }
  return { ...base, kind: 'failed', error: attachment.error || 'Select this local file again after refresh' }
}

/**
 * 按会话保存文本、引用实体、可恢复附件和光标。旧版纯文本键保持原格式，
 * 新增实体键承载结构化状态，因此旧草稿无需迁移也不会丢。
 */
export function useChatDraftPersistence(options: UseChatDraftPersistenceOptions) {
  let restoreRevision = 0

  function saveDraft(key: string, text: string): void {
    if (!key) return
    try {
      if (text) localStorage.setItem(storageKey(DRAFT_KEY_PREFIX, key), text.slice(0, MAX_DRAFT_CHARS))
      else localStorage.removeItem(storageKey(DRAFT_KEY_PREFIX, key))
    } catch {
      // Storage may be unavailable in private/restricted contexts.
    }
  }

  function loadDraft(key: string): string {
    if (!key) return ''
    try {
      return localStorage.getItem(storageKey(DRAFT_KEY_PREFIX, key)) || ''
    } catch {
      return ''
    }
  }

  function saveEntities(key: string): void {
    if (!key) return
    const references = (options.references?.value || []).filter(ref =>
      ref.kind !== 'session_ref' || ref.sessionRef?.sessionKey === key,
    )
    const attachments = options.attachments?.value || []
    const textLength = options.inputText.value.length
    const selectionStart = clampSelectionOffset(options.selectionStart?.value, textLength)
    const selectionEnd = clampSelectionOffset(
      options.selectionEnd?.value ?? selectionStart,
      textLength,
    )
    try {
      if (!references.length && !attachments.length && !options.inputText.value) {
        localStorage.removeItem(storageKey(ENTITIES_KEY_PREFIX, key))
        return
      }
      const stored: StoredEntities = {
        text: options.inputText.value.slice(0, MAX_DRAFT_CHARS),
        references: references.map(ref => ({ ...ref })),
        attachments: attachments.map(serializableAttachment),
        selectionStart,
        selectionEnd,
      }
      localStorage.setItem(storageKey(ENTITIES_KEY_PREFIX, key), JSON.stringify(stored))
    } catch {
      // Keep the in-memory draft usable when quota/storage policy rejects writes.
    }
  }

  function loadEntities(key: string): StoredEntities {
    const stored = key ? readJson(storageKey(ENTITIES_KEY_PREFIX, key)) : null
    return {
      ...(typeof stored?.text === 'string' ? { text: stored.text } : {}),
      references: Array.isArray(stored?.references)
        ? stored.references.filter(ref => ref && typeof ref.kind === 'string' && typeof ref.id === 'string')
        : [],
      attachments: Array.isArray(stored?.attachments)
        ? stored.attachments.map(serializableAttachment)
        : [],
      selectionStart: Math.max(0, Math.floor(Number(stored?.selectionStart) || 0)),
      selectionEnd: Math.max(0, Math.floor(Number(
        stored?.selectionEnd ?? stored?.selectionStart,
      ) || 0)),
    }
  }

  function clearDraft(key: string): void {
    if (!key) return
    try {
      localStorage.removeItem(storageKey(DRAFT_KEY_PREFIX, key))
      localStorage.removeItem(storageKey(ENTITIES_KEY_PREFIX, key))
    } catch (error) {
      console.warn('[chat-draft] 清理草稿失败（storage 不可用）', key, error)
    }
  }

  async function restoreEntities(key: string, replaceExisting: boolean): Promise<void> {
    const revision = ++restoreRevision
    const stored = loadEntities(key)
    if (
      typeof stored.text === 'string'
      && (replaceExisting || !options.inputText.value)
      && options.sessionKey.value === key
    ) {
      options.inputText.value = stored.text
    }
    if (options.references && (replaceExisting || options.references.value.length === 0)) {
      options.references.value = stored.references
    }
    if (options.attachments && (replaceExisting || options.attachments.value.length === 0)) {
      options.attachments.value = stored.attachments
    }
    const textLength = options.inputText.value.length
    const selectionStart = clampSelectionOffset(stored.selectionStart, textLength)
    const selectionEnd = Math.max(
      selectionStart,
      clampSelectionOffset(stored.selectionEnd, textLength),
    )
    if (options.selectionStart && (replaceExisting || selectionStart > 0)) {
      options.selectionStart.value = selectionStart
    }
    if (options.selectionEnd && (replaceExisting || selectionEnd > 0)) {
      options.selectionEnd.value = selectionEnd
    }
    if (!options.validateReferences || !options.references?.value.length) return
    const restored = options.references.value.map(ref => ({ ...ref }))
    const validated = await options.validateReferences(restored)
    if (revision === restoreRevision && options.sessionKey.value === key) {
      options.references.value = validated
    }
  }

  watch(
    options.sessionKey,
    (key, previousKey) => {
      if (previousKey && previousKey !== key) {
        saveDraft(previousKey, options.inputText.value)
        saveEntities(previousKey)
        options.inputText.value = loadDraft(key)
        void restoreEntities(key, true)
        return
      }
      if (!key) return
      if (!options.inputText.value) options.inputText.value = loadDraft(key)
      void restoreEntities(key, false)
    },
    { immediate: true },
  )

  watch(options.inputText, (text) => {
    saveDraft(options.sessionKey.value, text)
    saveEntities(options.sessionKey.value)
  })
  if (options.references) {
    watch(options.references, () => saveEntities(options.sessionKey.value), { deep: true })
  }
  if (options.attachments) {
    watch(options.attachments, () => saveEntities(options.sessionKey.value), { deep: true })
  }
  if (options.selectionStart) {
    watch(options.selectionStart, () => saveEntities(options.sessionKey.value))
  }
  if (options.selectionEnd) {
    watch(options.selectionEnd, () => saveEntities(options.sessionKey.value))
  }

  return { saveDraft, loadDraft, clearDraft, saveEntities, loadEntities }
}
