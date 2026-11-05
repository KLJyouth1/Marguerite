import { describe, expect, it, vi } from 'vitest'

import { ensureMessageTargetLoaded, findMessageTargetIndex } from './messageTarget'
import type { ChatRenderedMessage } from '@/types/chat'

function message(id: string): ChatRenderedMessage {
  return { id, messageId: id, displayRole: 'assistant', parts: [] } as unknown as ChatRenderedMessage
}

describe('message target recovery', () => {
  it('loads earlier cursor pages until an unloaded target becomes available', async () => {
    const loaded = [message('hist-49')]
    let remaining = 3
    const loadEarlier = vi.fn(async () => {
      remaining -= 1
      const oldest = Number(loaded[0].messageId!.slice(5))
      loaded.unshift(message(`hist-${oldest - 1}`))
    })

    const index = await ensureMessageTargetLoaded({
      target: 'hist-46',
      messages: () => loaded,
      hasMore: () => remaining > 0,
      loadEarlier,
    })

    expect(index).toBe(0)
    expect(loadEarlier).toHaveBeenCalledTimes(3)
    expect(loaded.map(row => row.messageId)).toEqual(['hist-46', 'hist-47', 'hist-48', 'hist-49'])
  })

  it('finds a tool call target on its owning assistant row', () => {
    const rows = [message('hist-2')]
    rows[0].toolCalls = [{ toolId: 'hist-tool-1', name: 'shell_exec' } as never]

    expect(findMessageTargetIndex(rows, 'hist-tool-1')).toBe(0)
    expect(findMessageTargetIndex(rows, 'hist-tool-99')).toBe(-1)
  })
})
