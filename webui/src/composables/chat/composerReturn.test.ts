// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest'
import { consumeComposerReturn, rememberComposerReturn } from './composerReturn'

afterEach(() => sessionStorage.clear())

describe('composerReturn', () => {
  it('restores the source route and caret only when returning to that exact chat', () => {
    rememberComposerReturn({
      fullPath: '/chat?session=agent%3Amain%3Awebchat%3Aa',
      selectionStart: 17,
    })

    expect(consumeComposerReturn('/chat?session=other')).toBeNull()
    expect(consumeComposerReturn('/chat?session=agent%3Amain%3Awebchat%3Aa')).toEqual({
      fullPath: '/chat?session=agent%3Amain%3Awebchat%3Aa',
      selectionStart: 17,
    })
    expect(consumeComposerReturn('/chat?session=agent%3Amain%3Awebchat%3Aa')).toBeNull()
  })
})
