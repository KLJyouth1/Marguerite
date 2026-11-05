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

function makeOptions() {
  const sessionKey = 'agent:main:webchat:restart-resume'
  const rpc = {
    call: vi.fn().mockResolvedValue({
      accepted: true,
      sessionKey,
      task_id: 'turn-restarted-7',
      taskId: 'turn-restarted-7',
    }),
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
    inputText: ref(''),
    messages: ref<ChatMessage[]>([]),
    sessionKey: ref(sessionKey),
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
  }
  return { api: useChatSend(options), options, rpc, stream, sessionKey }
}

describe('useChatSend interrupted turn resume', () => {
  it('uses the real chat.retry path after reload without adding a user message', async () => {
    const { api, options, rpc, stream, sessionKey } = makeOptions()

    const outcome = await api.resumeInterruptedTurn()

    expect(outcome).toBe('accepted')
    expect(rpc.call).toHaveBeenCalledWith('chat.retry', { sessionKey })
    expect(options.activeStreamTaskId.value).toBe('turn-restarted-7')
    expect(options.activeStreamSessionKey.value).toBe(sessionKey)
    expect(stream.startStreaming).toHaveBeenCalledTimes(1)
    expect(stream.showThinkingIndicator).toHaveBeenCalledTimes(1)
    expect(options.messages.value.filter(message => message.role === 'user')).toHaveLength(0)
  })

  it('keeps durable context and does not start a stream when resume fails', async () => {
    const { api, options, rpc, stream } = makeOptions()
    rpc.call.mockRejectedValueOnce(new Error('provider still offline'))

    const outcome = await api.resumeInterruptedTurn()

    expect(outcome).toBe('retryable_failure')
    expect(options.messages.value).toHaveLength(0)
    expect(options.activeStreamTaskId.value).toBe('')
    expect(stream.startStreaming).not.toHaveBeenCalled()
  })
})
