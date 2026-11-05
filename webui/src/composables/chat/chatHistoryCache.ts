/**
 * 同页会话切换缓存：只在同一页面文档、同一 history owner 存活期间复用。
 * 新 owner（新页面文档的等价物）必须走 network；关页/重启不保留快照。
 * 不写入 sessionStorage / IndexedDB / 磁盘，避免陈旧历史成为默认展示内容。
 */
import type { ChatMessage } from '@/types/chat'
import type { ChatHistoryState } from './useChatHistory'

interface ChatHistoryCacheEntry {
  messages: ChatMessage[]
  historyState: ChatHistoryState
  loadedEarlierCursors: string[]
}

const MAX_SESSIONS = 8
const MAX_MESSAGES_PER_SESSION = 3_000
let entries = new WeakMap<object, Map<string, ChatHistoryCacheEntry>>()

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T
}

function ownerEntries(owner: object): Map<string, ChatHistoryCacheEntry> {
  let owned = entries.get(owner)
  if (!owned) {
    owned = new Map()
    entries.set(owner, owned)
  }
  return owned
}

export function readChatHistoryCache(owner: object, key: string): ChatHistoryCacheEntry | null {
  const owned = entries.get(owner)
  const entry = owned?.get(key)
  if (!owned || !entry) return null
  owned.delete(key)
  owned.set(key, entry)
  return clone(entry)
}

export function writeChatHistoryCache(
  owner: object,
  key: string,
  messages: ChatMessage[],
  historyState: ChatHistoryState,
  loadedEarlierCursors: ReadonlySet<string>,
): void {
  if (!key || messages.length > MAX_MESSAGES_PER_SESSION) return
  const entry = clone({
    messages,
    historyState,
    loadedEarlierCursors: [...loadedEarlierCursors],
  })
  const owned = ownerEntries(owner)
  owned.delete(key)
  owned.set(key, entry)
  while (owned.size > MAX_SESSIONS) {
    const oldest = owned.keys().next().value
    if (oldest === undefined) break
    owned.delete(oldest)
  }
}

export function invalidateChatHistoryCache(key: string): void
export function invalidateChatHistoryCache(owner: object, key: string): void
export function invalidateChatHistoryCache(ownerOrKey: object | string, maybeKey?: string): void {
  if (typeof ownerOrKey === 'string') {
    // WeakMap 不可枚举；删除/分叉走各活跃 history 实例注册的 owner 清单。
    for (const owner of activeOwners) entries.get(owner)?.delete(ownerOrKey)
    return
  }
  if (maybeKey) entries.get(ownerOrKey)?.delete(maybeKey)
}

const activeOwners = new Set<object>()

export function registerChatHistoryCacheOwner(owner: object): void {
  activeOwners.add(owner)
}

export function unregisterChatHistoryCacheOwner(owner: object): void {
  activeOwners.delete(owner)
  entries.delete(owner)
}

export function clearChatHistoryCache(): void {
  entries = new WeakMap()
  activeOwners.clear()
}
