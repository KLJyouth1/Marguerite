// @vitest-environment happy-dom

import { afterEach, describe, expect, it, vi } from 'vitest'
import { effectScope, nextTick, ref } from 'vue'

import { useChatPendingQueue } from './useChatPendingQueue'

function mountQueue(initialSession = 'agent:main:webchat:a') {
  const scope = effectScope()
  const sessionKey = ref(initialSession)
  const inputText = ref('')
  const pendingAttachments = ref<import('@/types/chat').Attachment[]>([])
  const pendingSessionIntent = ref<string | null>(null)
  const api = scope.run(() => useChatPendingQueue({
    sessionKey,
    inputText,
    pendingAttachments,
    pendingSessionIntent,
    isStreaming: ref(true),
    isBlocked: () => true,
    autoResizeTextarea: vi.fn(),
    sendCurrentInput: vi.fn(),
    resetInputHistory: vi.fn(),
    hasComposer: () => true,
  }))!
  return { api, scope, sessionKey, inputText }
}

async function switchSession(
  ctx: ReturnType<typeof mountQueue>,
  target: string,
) {
  ctx.api.switchPendingQueue(target)
  ctx.sessionKey.value = target
  await nextTick()
}

afterEach(() => {
  localStorage.clear()
  vi.restoreAllMocks()
})

describe('pending queue session continuity', () => {
  it('parks ordinary queued input per session across repeated A/B/A switches', async () => {
    const ctx = mountQueue()
    ctx.inputText.value = 'follow-up for A'
    expect(ctx.api.enqueuePendingInput(ctx.inputText.value)).toBe(true)

    await switchSession(ctx, 'agent:main:webchat:b')
    expect(ctx.api.pendingQueue.value).toEqual([])
    ctx.api.switchPendingQueue('agent:main:webchat:b')
    expect(ctx.api.pendingQueue.value).toEqual([])
    ctx.inputText.value = 'follow-up for B'
    expect(ctx.api.enqueuePendingInput(ctx.inputText.value)).toBe(true)

    await switchSession(ctx, 'agent:main:webchat:a')
    expect(ctx.api.pendingQueue.value.map(item => item.text)).toEqual(['follow-up for A'])

    await switchSession(ctx, 'agent:main:webchat:b')
    expect(ctx.api.pendingQueue.value.map(item => item.text)).toEqual(['follow-up for B'])

    await switchSession(ctx, 'agent:main:webchat:a')
    await switchSession(ctx, 'agent:main:webchat:b')
    await switchSession(ctx, 'agent:main:webchat:a')
    expect(ctx.api.pendingQueue.value.map(item => item.text)).toEqual(['follow-up for A'])
    expect(localStorage.getItem('marguerite.chat.pending-queue:agent:main:webchat:a'))
      .toContain('follow-up for A')

    ctx.api.cleanup()
    ctx.scope.stop()
  })

  it('keeps three sessions isolated through three complete switch cycles', async () => {
    const sessions = [
      'agent:main:webchat:a',
      'agent:main:webchat:b',
      'agent:main:webchat:c',
    ]
    const ctx = mountQueue(sessions[0])
    for (const [index, key] of sessions.entries()) {
      if (index > 0) await switchSession(ctx, key)
      ctx.inputText.value = `queued draft ${index + 1}`
      expect(ctx.api.enqueuePendingInput(ctx.inputText.value)).toBe(true)
    }

    for (let cycle = 0; cycle < 3; cycle += 1) {
      for (const [index, key] of sessions.entries()) {
        await switchSession(ctx, key)
        expect(ctx.api.pendingQueue.value.map(item => item.text)).toEqual([
          `queued draft ${index + 1}`,
        ])
      }
    }

    for (const [index, key] of sessions.entries()) {
      const remount = mountQueue(key)
      expect(remount.api.pendingQueue.value.map(item => item.text)).toEqual([
        `queued draft ${index + 1}`,
      ])
      remount.api.cleanup()
      remount.scope.stop()
    }

    ctx.api.cleanup()
    ctx.scope.stop()
  })

  it('restores unsent queued input after a fresh mount without dispatching it early', async () => {
    const first = mountQueue()
    first.inputText.value = 'queued before refresh'
    expect(first.api.enqueuePendingInput(first.inputText.value)).toBe(true)
    await nextTick()
    first.api.cleanup()
    first.scope.stop()

    const dispatch = vi.fn(async () => 'accepted' as const)
    const secondScope = effectScope()
    const sessionKey = ref('agent:main:webchat:a')
    const inputText = ref('unrelated newer draft')
    const second = secondScope.run(() => useChatPendingQueue({
      sessionKey,
      inputText,
      pendingAttachments: ref([]),
      pendingSessionIntent: ref<string | null>(null),
      isStreaming: ref(false),
      isBlocked: () => false,
      autoResizeTextarea: vi.fn(),
      sendCurrentInput: vi.fn(),
      resetInputHistory: vi.fn(),
      hasComposer: () => true,
      dispatchPendingItem: dispatch,
    }))!

    expect(second.pendingQueue.value.map(item => item.text)).toEqual([
      'queued before refresh',
    ])
    expect(inputText.value).toBe('unrelated newer draft')
    expect(dispatch).not.toHaveBeenCalled()

    second.cleanup()
    secondScope.stop()
  })

  it('does not restore an in-flight delivery lease as a fresh automatic send', async () => {
    const first = mountQueue()
    first.inputText.value = 'ambiguous in-flight item'
    first.api.enqueuePendingInput(first.inputText.value)
    first.api.pendingQueue.value[0]!.deliveryState = 'steering'
    await nextTick()
    first.api.cleanup()
    first.scope.stop()

    const remounted = mountQueue()
    expect(remounted.api.pendingQueue.value).toEqual([])

    remounted.api.cleanup()
    remounted.scope.stop()
  })
})
