// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, nextTick, ref } from 'vue'

import { useChatDraftPersistence } from './useChatDraftPersistence'
import { useChatSessionRoute } from './useChatSessionRoute'
import { useFreshTaskDraft } from '@/composables/useFreshTaskDraft'
import { DRAFT_SESSION_STORAGE_PREFIX } from '@/utils/chat/draftSessionKey'

const DRAFT_POINTER_KEY = `${DRAFT_SESSION_STORAGE_PREFIX}main`

const { routeMock, routerMock } = vi.hoisted(() => ({
  routeMock: {
    path: '/chat/new',
    query: {} as Record<string, string>,
  },
  routerMock: {
    push: vi.fn(() => Promise.resolve()),
    replace: vi.fn(() => Promise.resolve()),
  },
}))

vi.mock('vue-router', () => ({
  useRoute: () => routeMock,
  useRouter: () => routerMock,
}))

/**
 * Mounts the chat view's session resolution + composer draft persistence for the
 * current mocked route. `scope.stop()` models the view being unmounted when the
 * user leaves for a route that is not kept alive (e.g. /settings).
 */
function mountChatComposer() {
  const sessionKey = ref('')
  const inputText = ref('')
  const scope = effectScope()
  const route = scope.run(() => useChatSessionRoute(sessionKey))!
  sessionKey.value = route.resolveInitialSession().sessionKey
  scope.run(() => useChatDraftPersistence({ sessionKey, inputText }))
  return { route, sessionKey, inputText, scope }
}

describe('chat composer draft across route round-trips', () => {
  beforeEach(() => {
    routeMock.path = '/chat/new'
    routeMock.query = {}
    routerMock.push.mockClear()
    routerMock.replace.mockClear()
    localStorage.clear()
  })

  it('keeps the session key and typed text after leaving and coming back to /chat', async () => {
    const first = mountChatComposer()
    const draftSessionKey = first.sessionKey.value
    first.inputText.value = 'half-written instruction'
    await nextTick()
    expect(localStorage.getItem(`marguerite.chat.draft:${draftSessionKey}`))
      .toBe('half-written instruction')
    expect(localStorage.getItem(DRAFT_POINTER_KEY)).toBe(draftSessionKey)
    first.scope.stop()

    // Leave the draft for a non-kept-alive route: the chat view unmounts.
    routeMock.path = '/settings'
    await nextTick()

    // Browser back / sidebar return lands on the bare chat route (no ?session=).
    routeMock.path = '/chat'
    const second = mountChatComposer()

    expect(second.sessionKey.value).toBe(draftSessionKey)
    expect(second.inputText.value).toBe('half-written instruction')
  })

  it('starts a clean draft after the previous one was materialized by a send', async () => {
    const first = mountChatComposer()
    const materializedKey = first.sessionKey.value
    first.inputText.value = 'sent instruction'
    await nextTick()
    first.route.persistSession(materializedKey)
    expect(localStorage.getItem(DRAFT_POINTER_KEY)).toBeNull()
    first.scope.stop()

    routeMock.path = '/chat'
    const second = mountChatComposer()

    expect(second.sessionKey.value).not.toBe(materializedKey)
    expect(second.inputText.value).toBe('')
  })

  it('starts a clean draft when an explicit new task is requested while chat is unmounted', async () => {
    const first = mountChatComposer()
    const previousKey = first.sessionKey.value
    first.inputText.value = 'abandoned draft'
    await nextTick()
    first.scope.stop()

    // Clicking New chat from another route raises the request before ChatView
    // mounts; the signal is not replayed, so the request must reset the pointer.
    routeMock.path = '/settings'
    useFreshTaskDraft().requestFreshTask('main')
    routeMock.path = '/chat/new'
    const second = mountChatComposer()

    expect(second.sessionKey.value).not.toBe(previousKey)
    expect(second.inputText.value).toBe('')
  })
})
