// @vitest-environment happy-dom

import { afterEach, describe, expect, it } from 'vitest'
import { effectScope, nextTick, ref, type Ref } from 'vue'

import { useChatDraftPersistence } from './useChatDraftPersistence'

function mountSelection(
  sessionKey: Ref<string>,
  inputText: Ref<string>,
  selectionStart: Ref<number>,
  selectionEnd: Ref<number>,
) {
  const scope = effectScope()
  scope.run(() => useChatDraftPersistence({
    sessionKey,
    inputText,
    selectionStart,
    selectionEnd,
  }))
  return scope
}

afterEach(() => {
  localStorage.clear()
})

describe('draft selection range continuity', () => {
  it('restores both ends of a selected range after remount', async () => {
    const firstKey = ref('agent:main:webchat:a')
    const firstText = ref('explain this exact passage please')
    const firstStart = ref(0)
    const firstEnd = ref(0)
    const first = mountSelection(firstKey, firstText, firstStart, firstEnd)
    firstStart.value = 8
    firstEnd.value = 20
    await nextTick()
    first.stop()

    const restoredStart = ref(0)
    const restoredEnd = ref(0)
    const second = mountSelection(
      ref('agent:main:webchat:a'),
      ref(''),
      restoredStart,
      restoredEnd,
    )
    await nextTick()

    expect(restoredStart.value).toBe(8)
    expect(restoredEnd.value).toBe(20)
    second.stop()
  })

  it('clears a stale selection when switching to a session without a draft', async () => {
    const sessionKey = ref('agent:main:webchat:a')
    const inputText = ref('session A text')
    const selectionStart = ref(2)
    const selectionEnd = ref(9)
    const scope = mountSelection(sessionKey, inputText, selectionStart, selectionEnd)
    await nextTick()

    sessionKey.value = 'agent:main:webchat:b'
    await nextTick()

    expect(inputText.value).toBe('')
    expect(selectionStart.value).toBe(0)
    expect(selectionEnd.value).toBe(0)
    scope.stop()
  })
})
