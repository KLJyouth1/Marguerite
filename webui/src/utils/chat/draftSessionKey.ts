import {
  agentIdFromSessionKey,
  canonicalSessionKey,
  normalizeAgentId,
} from './sessionKeys'

/**
 * The provisional (never-sent) draft key per Agent. It stays out of the URL and
 * is not a real session, but it must survive a chat view remount so the composer
 * draft saved under that key can be restored instead of orphaned.
 */
export const DRAFT_SESSION_STORAGE_PREFIX = 'marguerite.chat.draftSession:'

function draftSessionStorageKey(agentId: string): string {
  return DRAFT_SESSION_STORAGE_PREFIX + normalizeAgentId(agentId)
}

export function readDraftSessionKey(agentId: string): string {
  try {
    const stored = globalThis.localStorage?.getItem(draftSessionStorageKey(agentId))
    return stored ? canonicalSessionKey(stored) : ''
  } catch (err) {
    // 存储不可用：草稿仍在内存可用；留痕避免「草稿凭空消失」无从排查。
    console.warn('[draftSessionKey] 读取草稿键失败，退化为无草稿', err)
    return ''
  }
}

export function writeDraftSessionKey(agentId: string, key: string): void {
  const canonical = canonicalSessionKey(key)
  if (!canonical) return
  const storageKey = draftSessionStorageKey(agentId)
  try {
    if (globalThis.localStorage?.getItem(storageKey) === canonical) return
    globalThis.localStorage?.setItem(storageKey, canonical)
  } catch (err) {
    // A draft still works in memory when storage is unavailable; log it.
    console.warn('[draftSessionKey] 写入草稿键失败，本会话仅内存生效', err)
  }
}

/** Drop the pointer only when it still names this exact key. */
export function forgetDraftSessionKey(key: string): void {
  const canonical = canonicalSessionKey(key)
  if (!canonical) return
  const storageKey = draftSessionStorageKey(agentIdFromSessionKey(canonical))
  try {
    if (globalThis.localStorage?.getItem(storageKey) === canonical) {
      globalThis.localStorage?.removeItem(storageKey)
    }
  } catch (err) {
    // Storage can be unavailable in restricted browser contexts; log it.
    console.warn('[draftSessionKey] 清除草稿键失败', err)
  }
}

/** An explicit "new task" for this Agent must not resurrect the previous draft. */
export function forgetDraftSessionKeyForAgent(agentId: string): void {
  try {
    globalThis.localStorage?.removeItem(draftSessionStorageKey(agentId))
  } catch (err) {
    // Storage can be unavailable in restricted browser contexts; log it.
    console.warn('[draftSessionKey] 按 Agent 清除草稿键失败', err)
  }
}
