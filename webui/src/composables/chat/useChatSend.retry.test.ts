import { describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'

import { useChatSend, type UseChatSendOptions } from './useChatSend'
import type { Attachment, ChatMessage } from '@/types/chat'
import type { CollaborationMode } from '@/types/plans'
import type { BusySendMode } from '@/composables/chat/useChatPendingQueue'
import type { FoldLiveTurnMode } from './useChatTurnLog'

const pushToast = vi.hoisted(() => vi.fn())
vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast }),
}))

function makeOptions(overrides: Partial<UseChatSendOptions> = {}) {
  const rpc = {
    call: vi.fn().mockResolvedValue({ sessionKey: 'agent:main:webchat:test' }),
  }
  const stream: UseChatSendOptions['stream'] = {
    isStreaming: ref(false),
    streamBubble: ref(false),
    streamHasVisibleOutput: ref(false),
    startStreaming: vi.fn(),
    endStreaming: vi.fn(),
    checkpointForUserMessage: vi.fn(),
    appendDelta: vi.fn(),
    scheduleRender: vi.fn(),
    appendToolCall: vi.fn(),
    appendToolDelta: vi.fn(),
    appendToolResult: vi.fn(),
    appendArtifact: vi.fn(),
    reconcileFinalText: vi.fn(),
    resetStreamIdleTimer: vi.fn(),
    clearStreamIdleTimer: vi.fn(),
    setStreamActivity: vi.fn(),
    showThinkingIndicator: vi.fn(),
    hideThinkingIndicator: vi.fn(),
    appendFrame: vi.fn(),
    setThinkingContent: vi.fn(),
    useReducer: ref<FoldLiveTurnMode>(false),
  }
  const options: UseChatSendOptions = {
    rpc,
    inputText: ref('你好'),
    messages: ref<ChatMessage[]>([]),
    sessionKey: ref('agent:main:webchat:test'),
    pendingQueueOwnerContext: ref(null),
    busySendMode: ref<BusySendMode>('queue'),
    modelRoutingMode: ref<'off'>('off'),
    modelRoutingSettingsBusy: ref(false),
    elevatedMode: ref(''),
    runMode: ref('safe'),
    pendingAttachments: ref<Attachment[]>([]),
    pendingSessionIntent: ref(null),
    initialCollaborationMode: ref<CollaborationMode>('default'),
    pendingForkBeforeMessageId: ref(null),
    aborted: ref(false),
    activeStreamTaskId: ref(''),
    activeStreamSessionKey: ref(''),
    autoScroll: ref(false),
    stream,
    normalizeElevatedMode: mode => mode,
    adoptResponseSession: vi.fn(),
    scheduleHistorySync: vi.fn(),
    schedulePendingDrainAfterTerminal: vi.fn(),
    flushDeferredPendingDrain: vi.fn(),
    isCompactInFlightForCurrentSession: () => false,
    hasPendingAttachmentWork: () => false,
    enqueuePendingInput: vi.fn(() => true),
    popAllPendingIntoComposer: vi.fn(() => false),
    executeSlashCommand: vi.fn(async () => false),
    closeSlashMenu: vi.fn(),
    autoResizeTextarea: vi.fn(),
    scrollToBottom: vi.fn(),
    ...overrides,
  }
  return { api: useChatSend(options), options, rpc }
}

describe('useChatSend retry idempotency', () => {
  it('replays the failed turn with the same client ids and does not add a second user row', async () => {
    const { api, options, rpc } = makeOptions()
    await api.onSend()
    expect(rpc.call).toHaveBeenCalledTimes(1)
    const firstParams = rpc.call.mock.calls[0][1] as Record<string, string>
    expect(firstParams.clientRequestId).toBeTruthy()
    expect(firstParams.clientMessageId).toBeTruthy()
    expect(options.messages.value.filter(m => m.role === 'user')).toHaveLength(1)

    const outcome = await api.retryLastSend()
    expect(outcome).not.toBe('not_sent')
    expect(rpc.call).toHaveBeenCalledTimes(2)
    const retryParams = rpc.call.mock.calls[1][1] as Record<string, string>
    // 发送侧幂等：重试必须复用同一对请求/消息标识，网关据此拒绝第二次落库。
    expect(retryParams.clientRequestId).toBe(firstParams.clientRequestId)
    expect(retryParams.clientMessageId).toBe(firstParams.clientMessageId)
    expect(options.messages.value.filter(m => m.role === 'user')).toHaveLength(1)
  })

  it('coalesces repeated new composer submissions while async send preparation is in flight', async () => {
    let finishPreparation: ((ready: boolean) => void) | undefined
    const preparation = new Promise<boolean>(resolve => { finishPreparation = resolve })
    const { api, rpc, options } = makeOptions({
      prepareAttachmentsForSend: vi.fn(() => preparation),
    })

    const first = api.onSend()
    const second = api.onSend()
    finishPreparation?.(true)
    await Promise.all([first, second])

    expect(rpc.call).toHaveBeenCalledOnce()
    expect(rpc.call.mock.calls[0]?.[1]).toEqual(expect.objectContaining({
      message: '你好',
      clientRequestId: expect.any(String),
    }))
    expect(options.messages.value.filter(message => message.role === 'user')).toHaveLength(1)
  })

  it('returns not_sent instead of silently creating a duplicate when no live attempt exists', async () => {
    const { api } = makeOptions({ inputText: ref('') })
    expect(await api.retryLastSend()).toBe('not_sent')
  })
})
