import { describe, it, expect } from 'vitest'

import {
  captureSessionViewMemory,
  clearSessionViewMemory,
  peekSessionViewMemory,
  SESSION_LIST_MISSING_TOLERANCE,
  SESSION_VIEW_MEMORY_MAX_ENTRIES,
} from './useSessions'

/**
 * 契约测试（PRD §2.2，P1）：滚动位置 + 未发送草稿是**会话私有**状态
 * （useSessions.ts 里的三域归属注释即契约正文）。缓存键就是会话键，
 * 切走捕获、切回恢复、互不泄漏；会话删除/清空后旧草稿必须显式清除，
 * 绝不允许跨会话复活。
 */

describe('useSessions view memory — 会话私有域缓存契约', () => {
  it('captures and restores one session’s scroll position and draft', () => {
    captureSessionViewMemory('agent:main:webchat:alpha', { scrollTop: 480, draft: '未发送草稿' })

    const memory = peekSessionViewMemory('agent:main:webchat:alpha')
    expect(memory).not.toBeNull()
    expect(memory?.scrollTop).toBe(480)
    expect(memory?.draft).toBe('未发送草稿')
    expect(typeof memory?.savedAtMs).toBe('number')
  })

  it('keeps two sessions isolated — switching keys never leaks state', () => {
    captureSessionViewMemory('agent:main:webchat:one', { scrollTop: 100, draft: 'draft-one' })
    captureSessionViewMemory('agent:main:webchat:two', { scrollTop: 900, draft: 'draft-two' })

    const one = peekSessionViewMemory('agent:main:webchat:one')
    const two = peekSessionViewMemory('agent:main:webchat:two')
    expect(one?.scrollTop).toBe(100)
    expect(one?.draft).toBe('draft-one')
    expect(two?.scrollTop).toBe(900)
    expect(two?.draft).toBe('draft-two')
    // 键隔离即域隔离：任一会话都读不到另一会话的草稿。
    expect(one?.draft).not.toBe(two?.draft)
  })

  it('overwrites on recapture — the latest view memory wins', () => {
    captureSessionViewMemory('agent:main:webchat:overwrite', { scrollTop: 10, draft: 'old' })
    captureSessionViewMemory('agent:main:webchat:overwrite', { scrollTop: 250, draft: 'new' })

    const memory = peekSessionViewMemory('agent:main:webchat:overwrite')
    expect(memory?.scrollTop).toBe(250)
    expect(memory?.draft).toBe('new')
  })

  it('capture(null) clears the entry so a sent draft cannot resurrect', () => {
    captureSessionViewMemory('agent:main:webchat:sent', { scrollTop: 42, draft: 'about to send' })
    expect(peekSessionViewMemory('agent:main:webchat:sent')).not.toBeNull()

    captureSessionViewMemory('agent:main:webchat:sent', null)
    expect(peekSessionViewMemory('agent:main:webchat:sent')).toBeNull()
  })

  it('clearSessionViewMemory deletes exactly one key', () => {
    captureSessionViewMemory('agent:main:webchat:keep', { scrollTop: 1, draft: 'keep' })
    captureSessionViewMemory('agent:main:webchat:drop', { scrollTop: 2, draft: 'drop' })

    clearSessionViewMemory('agent:main:webchat:drop')
    expect(peekSessionViewMemory('agent:main:webchat:drop')).toBeNull()
    expect(peekSessionViewMemory('agent:main:webchat:keep')?.draft).toBe('keep')
  })

  it('ignores blank keys and clamps non-finite scroll positions', () => {
    captureSessionViewMemory('   ', { scrollTop: 5, draft: 'x' })
    expect(peekSessionViewMemory('')).toBeNull()
    expect(peekSessionViewMemory('   ')).toBeNull()

    captureSessionViewMemory('agent:main:webchat:nan', { scrollTop: Number.NaN, draft: 'd' })
    expect(peekSessionViewMemory('agent:main:webchat:nan')?.scrollTop).toBe(0)

    captureSessionViewMemory('agent:main:webchat:inf', { scrollTop: Number.POSITIVE_INFINITY, draft: 'd' })
    expect(peekSessionViewMemory('agent:main:webchat:inf')?.scrollTop).toBe(0)
  })

  it('evicts the oldest entry once the cache exceeds its capacity bound', () => {
    const prefix = 'agent:main:webchat:evict:'
    for (let i = 0; i <= SESSION_VIEW_MEMORY_MAX_ENTRIES; i += 1) {
      captureSessionViewMemory(`${prefix}${i}`, { scrollTop: i, draft: `d${i}` })
    }

    // 容量有界：最早的会话记忆被淘汰，最近写入的仍然完整。
    expect(peekSessionViewMemory(`${prefix}0`)).toBeNull()
    expect(
      peekSessionViewMemory(`${prefix}${SESSION_VIEW_MEMORY_MAX_ENTRIES}`)?.scrollTop,
    ).toBe(SESSION_VIEW_MEMORY_MAX_ENTRIES)
  })

  it('keeps the missing-tolerance semantics untouched (contract guard)', () => {
    // 视图记忆缓存不得吞掉列表容差语义：一行只有连续缺失达到
    // SESSION_LIST_MISSING_TOLERANCE 次才会被移出侧栏。
    expect(SESSION_LIST_MISSING_TOLERANCE).toBe(2)
  })
})
