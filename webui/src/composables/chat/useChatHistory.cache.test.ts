import { beforeEach, afterEach, describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'

import { useChatHistory } from './useChatHistory'
import { clearChatHistoryCache, invalidateChatHistoryCache } from './chatHistoryCache'
import type { ChatMessage } from '@/types/chat'
import type { ChatHistoryResponse } from '@/types/rpc'

function responseFor(key: string, version = 0): ChatHistoryResponse {
  const count = 500 + version
  return {
    messages: Array.from({ length: count }, (_, index) => ({
      id: `hist-${index}`,
      message_id: `hist-${index}`,
      role: index % 2 === 0 ? 'user' : 'assistant',
      text: `${key} message ${index}`,
      timestamp: 1_760_000_000_000 + index,
    })),
    has_more: false,
    oldest_cursor: 'idx:0',
    newest_cursor: `idx:${count - 1}`,
    canonical_available: true,
    canonical_complete: true,
  }
}

function makeCacheHistory() {
  const sessionKey = ref('agent:main:webchat:cache-target')
  const messages = ref<ChatMessage[]>([])
  let version = 0
  const rpc = {
    policy: { concurrent_history_reads: true },
    waitForConnection: vi.fn().mockResolvedValue(undefined),
    call: vi.fn(async (method: string, params?: { sessionKey: string } & Record<string, unknown>) => {
      if (method !== 'chat.history') throw new Error(`unexpected ${method}`)
      if (!params) throw new Error('missing sessionKey')
      return responseFor(params.sessionKey, params.sessionKey === sessionKey.value ? version : 0)
    }),
  }
  const api = useChatHistory({
    rpc: rpc as never,
    sessionKey,
    messages,
    lastHeaderRole: ref(''),
    lastHeaderDay: ref(''),
    autoScroll: ref(false),
    stripTimePrefix: text => text,
    scrollToBottom: () => {},
  })
  return { api, rpc, sessionKey, messages, bumpVersion: () => { version += 1 } }
}

beforeEach(() => {
  clearChatHistoryCache()
})

afterEach(() => {
  clearChatHistoryCache()
  vi.useRealTimers()
})

describe('chat history same-page session-switch cache', () => {
  it('returns to a session from cache without another chat.history request within the same owner', async () => {
    const { api, rpc, sessionKey } = makeCacheHistory()
    await api.loadHistory()
    expect(rpc.call).toHaveBeenCalledTimes(1)

    sessionKey.value = 'agent:main:webchat:other'
    await api.loadHistory()
    sessionKey.value = 'agent:main:webchat:cache-target'
    await api.loadHistory()

    expect(rpc.call).toHaveBeenCalledTimes(2)
    expect(api.historyState.value.lastLoadSource).toBe('cache')
    api.cleanup()
  })

  it('scope: a new owner equivalent to a new page document must fetch network instead of reusing the old owner cache', async () => {
    const oldOwner = makeCacheHistory()
    const newOwner = makeCacheHistory()
    newOwner.bumpVersion()
    await oldOwner.api.loadHistory()
    expect(oldOwner.messages.value).toHaveLength(500)

    // 旧 owner 及其缓存保持存活；新 owner 仍必须通过公开 loadHistory 路径重新请求。
    await newOwner.api.loadHistory()

    expect(newOwner.rpc.call).toHaveBeenCalledTimes(1)
    expect(newOwner.api.historyState.value.lastLoadSource).toBe('network')
    expect(newOwner.messages.value).toHaveLength(501)
    expect(newOwner.messages.value).not.toEqual(oldOwner.messages.value)
    oldOwner.api.cleanup()
    newOwner.api.cleanup()
  })

  it('does not let a stale cache impersonate a newer server version', async () => {
    vi.useFakeTimers()
    const { api, rpc, sessionKey, messages, bumpVersion } = makeCacheHistory()
    await api.loadHistory()
    await nextTick()
    sessionKey.value = 'agent:main:webchat:other'
    await api.loadHistory()
    await nextTick()
    sessionKey.value = 'agent:main:webchat:cache-target'
    await api.loadHistory()
    await nextTick()
    expect(api.historyState.value.lastLoadSource).toBe('cache')
    expect(messages.value).toHaveLength(500)

    // 新消息到达触发真实同步入口；此后旧快照必须失效。
    bumpVersion()
    api.scheduleHistorySync()
    sessionKey.value = 'agent:main:webchat:other'
    await api.loadHistory()
    await nextTick()
    sessionKey.value = 'agent:main:webchat:cache-target'
    await api.loadHistory()
    await nextTick()

    expect(api.historyState.value.lastLoadSource).toBe('network')
    expect(messages.value).toHaveLength(501)
    expect(messages.value[messages.value.length - 1]?.messageId).toBe('hist-500')
    expect(rpc.call).toHaveBeenCalledTimes(3)
    expect(rpc.call.mock.calls.map(call => call[1]!.sessionKey)).toEqual([
      'agent:main:webchat:cache-target',
      'agent:main:webchat:other',
      'agent:main:webchat:cache-target',
    ])
    api.cleanup()
  })

  it('does not share a same-key snapshot between independent history owners', async () => {
    const first = makeCacheHistory()
    const second = makeCacheHistory()
    second.bumpVersion()
    await first.api.loadHistory()
    await second.api.loadHistory()
    expect(first.messages.value).toHaveLength(500)
    expect(second.messages.value).toHaveLength(501)

    first.sessionKey.value = 'agent:main:webchat:other'
    second.sessionKey.value = 'agent:main:webchat:other'
    await first.api.loadHistory()
    await second.api.loadHistory()
    first.sessionKey.value = 'agent:main:webchat:cache-target'
    second.sessionKey.value = 'agent:main:webchat:cache-target'
    await first.api.loadHistory()
    await second.api.loadHistory()

    expect(first.messages.value).toHaveLength(500)
    expect(second.messages.value).toHaveLength(501)
    expect(first.api.historyState.value.lastLoadSource).toBe('cache')
    expect(second.api.historyState.value.lastLoadSource).toBe('cache')
    expect(first.rpc.call).toHaveBeenCalledTimes(2)
    expect(second.rpc.call).toHaveBeenCalledTimes(2)
    first.api.cleanup()
    second.api.cleanup()
  })

  it('invalidates a deleted or forked key across every active history owner', async () => {
    const first = makeCacheHistory()
    const second = makeCacheHistory()
    await first.api.loadHistory()
    await second.api.loadHistory()

    // forgetSessions 和 forkConversation 都走这个跨 owner 失效入口。
    invalidateChatHistoryCache('agent:main:webchat:cache-target')
    first.sessionKey.value = 'agent:main:webchat:other'
    second.sessionKey.value = 'agent:main:webchat:other'
    await first.api.loadHistory()
    await second.api.loadHistory()
    first.sessionKey.value = 'agent:main:webchat:cache-target'
    second.sessionKey.value = 'agent:main:webchat:cache-target'
    await first.api.loadHistory()
    await second.api.loadHistory()

    expect(first.api.historyState.value.lastLoadSource).toBe('network')
    expect(second.api.historyState.value.lastLoadSource).toBe('network')
    expect(first.rpc.call).toHaveBeenCalledTimes(3)
    expect(second.rpc.call).toHaveBeenCalledTimes(3)
    first.api.cleanup()
    second.api.cleanup()
  })
})
