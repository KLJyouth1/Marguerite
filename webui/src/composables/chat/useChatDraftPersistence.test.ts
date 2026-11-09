// @vitest-environment happy-dom

import { afterEach, describe, expect, it } from 'vitest'
import { effectScope, nextTick, ref, type Ref } from 'vue'

import { useChatDraftPersistence, type UseChatDraftPersistenceOptions } from './useChatDraftPersistence'
import type { ContextRefItem } from './contextRefs'
import type { Attachment } from '@/types/chat'

function mount(
  sessionKey: Ref<string>,
  inputText: Ref<string>,
  extras: Partial<Omit<UseChatDraftPersistenceOptions, 'sessionKey' | 'inputText'>> = {},
) {
  const scope = effectScope()
  const api = scope.run(() =>
    useChatDraftPersistence({
      sessionKey,
      inputText,
      ...extras,
    }),
  )!
  return { api, scope }
}

afterEach(() => {
  localStorage.clear()
})

describe('useChatDraftPersistence', () => {
  it('persists composer text per session and restores it on return', async () => {
    const sessionKey = ref('agent:main:webchat:a')
    const inputText = ref('')
    const { scope } = mount(sessionKey, inputText)

    inputText.value = 'half-written instruction'
    await nextTick()

    // Simulate a fresh mount (refresh) for the same session.
    scope.stop()
    const sessionKey2 = ref('agent:main:webchat:a')
    const inputText2 = ref('')
    mount(sessionKey2, inputText2)
    await nextTick()

    expect(inputText2.value).toBe('half-written instruction')
  })

  it('keeps drafts isolated per session and does not clobber typed text', async () => {
    const sessionKey = ref('agent:main:webchat:a')
    const inputText = ref('')
    mount(sessionKey, inputText)

    inputText.value = 'draft for A'
    await nextTick()

    // Switch to session B: A's draft must not leak in.
    sessionKey.value = 'agent:main:webchat:b'
    await nextTick()
    expect(inputText.value).toBe('') // B has no draft

    // Type in B, then switch back to A: A's draft is restored.
    inputText.value = 'draft for B'
    await nextTick()
    sessionKey.value = 'agent:main:webchat:a'
    await nextTick()
    expect(inputText.value).toBe('draft for A')
  })

  it('clears the persisted draft once the composer is emptied (after send)', async () => {
    const sessionKey = ref('agent:main:webchat:a')
    const inputText = ref('')
    mount(sessionKey, inputText)

    inputText.value = 'about to send'
    await nextTick()
    expect(localStorage.getItem('marguerite.chat.draft:agent:main:webchat:a')).toBe('about to send')

    inputText.value = '' // send path empties the composer
    await nextTick()
    expect(localStorage.getItem('marguerite.chat.draft:agent:main:webchat:a')).toBeNull()
  })

  it('does not overwrite text already typed in the newly-active session', async () => {
    const sessionKey = ref('agent:main:webchat:a')
    const inputText = ref('')
    mount(sessionKey, inputText)
    inputText.value = 'saved draft'
    await nextTick()

    // New view already has unsent text when the session resolves — keep it.
    const sessionKey2 = ref('agent:main:webchat:a')
    const inputText2 = ref('user is already typing')
    mount(sessionKey2, inputText2)
    await nextTick()
    expect(inputText2.value).toBe('user is already typing')
  })

  it('restores text, reference entities, uploaded attachments and caret per session', async () => {
    const sessionKey = ref('agent:main:webchat:a')
    const inputText = ref('')
    const references = ref<ContextRefItem[]>([])
    const attachments = ref<Attachment[]>([])
    const selectionStart = ref(0)
    const first = mount(sessionKey, inputText, { references, attachments, selectionStart })

    inputText.value = 'inspect @pdf-processing'
    references.value = [{ kind: 'skill', id: 'pdf-processing', label: 'pdf-processing', description: 'PDF tools' }]
    attachments.value = [{
      kind: 'staged',
      local_id: 7,
      name: 'input.pdf',
      mime: 'application/pdf',
      file_uuid: 'file-7',
      expires_at: 4_000_000_000,
    }]
    selectionStart.value = 9
    await nextTick()
    first.scope.stop()

    const restoredRefs = ref<ContextRefItem[]>([])
    const restoredAttachments = ref<Attachment[]>([])
    const restoredCaret = ref(0)
    mount(ref<string>('agent:main:webchat:a'), ref<string>(''), {
      references: restoredRefs,
      attachments: restoredAttachments,
      selectionStart: restoredCaret,
    })
    await nextTick()

    expect(restoredRefs.value).toEqual([
      expect.objectContaining({ kind: 'skill', id: 'pdf-processing' }),
    ])
    expect(restoredAttachments.value).toEqual([
      expect.objectContaining({ kind: 'staged', local_id: 7, file_uuid: 'file-7' }),
    ])
    expect(restoredAttachments.value[0]?.file).toBeUndefined()
    expect(restoredCaret.value).toBe(9)
  })

  it('keeps reference drafts isolated when switching sessions', async () => {
    const sessionKey = ref('agent:main:webchat:a')
    const inputText = ref('')
    const references = ref<ContextRefItem[]>([])
    mount(sessionKey, inputText, { references })
    references.value = [{ kind: 'mcp', id: 'filesystem', label: 'filesystem' }]
    await nextTick()

    sessionKey.value = 'agent:main:webchat:b'
    await nextTick()
    expect(references.value).toEqual([])

    references.value = [{ kind: 'plugin', id: 'office', label: 'office' }]
    await nextTick()
    sessionKey.value = 'agent:main:webchat:a'
    await nextTick()
    expect(references.value).toEqual([
      expect.objectContaining({ kind: 'mcp', id: 'filesystem' }),
    ])
  })

  it('marks deleted reference targets explicitly after restoration instead of dropping them', async () => {
    const sessionKey = ref('agent:main:webchat:a')
    const inputText = ref('')
    const references = ref<ContextRefItem[]>([])
    const first = mount(sessionKey, inputText, { references })
    references.value = [{ kind: 'skill', id: 'deleted-skill', label: 'deleted-skill' }]
    await nextTick()
    first.scope.stop()

    const restored = ref<ContextRefItem[]>([])
    mount(ref<string>('agent:main:webchat:a'), ref<string>(''), {
      references: restored,
      validateReferences: async refs => refs.map(ref => ({
        ...ref,
        unavailable: ref.id === 'deleted-skill',
        unavailableReason: ref.id === 'deleted-skill' ? 'Skill no longer exists' : undefined,
      })),
    })
    await nextTick()
    await Promise.resolve()
    await nextTick()

    expect(restored.value).toEqual([
      expect.objectContaining({
        kind: 'skill',
        id: 'deleted-skill',
        unavailable: true,
        unavailableReason: 'Skill no longer exists',
      }),
    ])
  })
})
