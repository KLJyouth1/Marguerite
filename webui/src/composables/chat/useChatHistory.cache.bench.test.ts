import { describe, expect, it } from 'vitest'
import { ref } from 'vue'

import { useChatHistory } from './useChatHistory'
import type { ChatMessage } from '@/types/chat'
import type { ChatHistoryResponse } from '@/types/rpc'

function responseFor(key: string, count = 500): ChatHistoryResponse {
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

describe('chat history same-page session-switch benchmark', () => {
  // 仅测量同页、同 owner 的合成会话切换；不是 page.close() → new_page() 证据。
  it.runIf(process.env.CHAT_SESSION_SWITCH_BENCH === '1')('measures first entry and same-page return with RPC evidence', async () => {
    const sessionKey = ref('agent:main:webchat:cache-target')
    const messages = ref<ChatMessage[]>([])
    const rpc = {
      policy: { concurrent_history_reads: true },
      waitForConnection: async () => {},
      call: async (method: string, params?: { sessionKey: string } & Record<string, unknown>) => {
        if (method !== 'chat.history') throw new Error(`unexpected ${method}`)
        if (!params) throw new Error('missing sessionKey')
        return responseFor(params.sessionKey)
      },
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

    let calls = 0
    const originalCall = rpc.call
    rpc.call = async (method: string, params?: { sessionKey: string } & Record<string, unknown>) => {
      calls += 1
      return originalCall(method, params)
    }

    const firstEntryStarted = performance.now()
    await api.loadHistory()
    const firstEntryMs = performance.now() - firstEntryStarted
    const firstEntryCalls = calls

    sessionKey.value = 'agent:main:webchat:other'
    await api.loadHistory()
    sessionKey.value = 'agent:main:webchat:cache-target'
    const samePageReturnStarted = performance.now()
    await api.loadHistory()
    const samePageReturnMs = performance.now() - samePageReturnStarted
    const samePageReturnCalls = calls

    console.log(`CHAT_SESSION_SWITCH_BENCH ${JSON.stringify({
      synthetic: true,
      scope: 'same-page-document-same-history-owner',
      pageCloseReopenEvidence: false,
      label: process.env.CHAT_SESSION_SWITCH_BENCH_LABEL || 'unlabeled',
      messagesPerSession: 500,
      firstEntryMs,
      samePageReturnMs,
      firstEntryCalls,
      samePageReturnCalls,
      lastLoadSource: api.historyState.value.lastLoadSource || null,
    })}`)
    expect(messages.value.length).toBeGreaterThan(0)
  })
})
