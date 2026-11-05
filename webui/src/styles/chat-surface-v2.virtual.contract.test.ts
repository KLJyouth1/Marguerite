import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'

describe('chat virtual scroll browser contract', () => {
  it('disables native scroll anchoring so Chrome cannot undo scrollToIndex', () => {
    const css = readFileSync(resolve(process.cwd(), 'src/styles/chat-surface-v2.css'), 'utf8')
    expect(css).toMatch(/\.chat\.chat-surface-v2 \.chat-thread\s*\{[^}]*overflow-anchor:\s*none/s)
  })

  it('keeps virtual spacers out of flex shrinking', () => {
    const sfc = readFileSync(resolve(process.cwd(), 'src/components/chat/ChatMessageList.vue'), 'utf8')
    expect(sfc).toMatch(/\.chat-virtual-pad\s*\{\s*flex:\s*0 0 auto;/)
  })
})
