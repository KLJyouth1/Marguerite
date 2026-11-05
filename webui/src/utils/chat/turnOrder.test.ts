import { describe, expect, it } from 'vitest'

import type { ChatMessage } from '@/types/chat'

import { normalizeTurnOrder } from './turnOrder'

function message(overrides: Partial<ChatMessage>): ChatMessage {
  return {
    role: 'assistant',
    text: '',
    ts: 0,
    ...overrides,
  }
}

function roles(messages: ChatMessage[]): string[] {
  return messages.map(item => item.role)
}

function assertUserFirst(messages: ChatMessage[], replyRole: 'error' | 'assistant') {
  const userIndex = messages.findIndex(item => item.role === 'user')
  const replyIndex = messages.findIndex(item => item.role === replyRole)
  expect(userIndex).toBeGreaterThanOrEqual(0)
  expect(replyIndex).toBeGreaterThan(userIndex)
}

describe('normalizeTurnOrder — 同一回合恒定「用户 → 错误/助手」', () => {
  it('normal send: error timestamp earlier than the user message still renders user first', () => {
    const messages = [
      message({ role: 'error', turnId: 'turn-1', ts: 1, text: 'provider failed' }),
      message({ role: 'user', turnId: 'turn-1', ts: 10, text: 'hello' }),
    ]
    const ordered = normalizeTurnOrder(messages)
    expect(roles(ordered)).toEqual(['user', 'error'])
    assertUserFirst(ordered, 'error')
  })

  it('retry / idempotent replay: reused turn id keeps the retried user before the replayed error', () => {
    const messages = [
      message({
        role: 'error',
        turnId: 'turn-replay',
        ts: 2,
        errorCode: 'SERVER',
        terminalNotice: true,
      }),
      message({
        role: 'user',
        turnId: 'turn-replay',
        clientId: 'client-replay',
        ts: 20,
        text: 'retry me',
      }),
    ]
    const ordered = normalizeTurnOrder(messages)
    expect(roles(ordered)).toEqual(['user', 'error'])
    expect(ordered[0]?.clientId).toBe('client-replay')
  })

  it('offline resend: clientMessageId correlates a send-failure error with its user row', () => {
    const messages = [
      message({
        role: 'error',
        turnClientId: 'client-offline',
        ts: 1,
        text: 'send failed',
      }),
      message({
        role: 'user',
        clientId: 'client-offline',
        ts: 30,
        text: 'queued while offline',
      }),
    ]
    const ordered = normalizeTurnOrder(messages)
    expect(roles(ordered)).toEqual(['user', 'error'])
  })

  it('history merge: an earlier server error/assistant timestamp cannot overtake its user row', () => {
    const messages = [
      message({ role: 'assistant', turnId: 'turn-history', ts: 1, text: 'partial' }),
      message({ role: 'error', turnId: 'turn-history', ts: 2, text: 'failed' }),
      message({ role: 'user', turnId: 'turn-history', ts: 100, text: 'ask' }),
    ]
    const ordered = normalizeTurnOrder(messages)
    expect(roles(ordered)).toEqual(['user', 'assistant', 'error'])
    assertUserFirst(ordered, 'assistant')
    assertUserFirst(ordered, 'error')
  })

  it('keeps turns grouped: a later turn starts after the previous turn, even if its error came first', () => {
    const messages = [
      message({ role: 'user', turnId: 'turn-1', ts: 10, text: 'first' }),
      message({ role: 'assistant', turnId: 'turn-1', ts: 11, text: 'answer' }),
      message({ role: 'error', turnId: 'turn-2', ts: 1, text: 'failed' }),
      message({ role: 'user', turnId: 'turn-2', ts: 20, text: 'second' }),
    ]
    const ordered = normalizeTurnOrder(messages)
    expect(roles(ordered)).toEqual(['user', 'assistant', 'user', 'error'])
  })

  it('does not hoist a same-turn steer user row above earlier assistant output', () => {
    const messages = [
      message({ role: 'user', turnId: 'turn-steer', ts: 1, text: 'start' }),
      message({ role: 'assistant', turnId: 'turn-steer', ts: 2, text: 'partial' }),
      message({ role: 'user', turnId: 'turn-steer', ts: 3, text: 'steer' }),
      message({ role: 'assistant', turnId: 'turn-steer', ts: 4, text: 'continued' }),
    ]
    expect(normalizeTurnOrder(messages)).toBe(messages)
    expect(roles(normalizeTurnOrder(messages))).toEqual(['user', 'assistant', 'user', 'assistant'])
  })

  it('returns the original array when the transcript is already ordered', () => {
    const messages = [
      message({ role: 'user', turnId: 'turn-ok', ts: 1, text: 'ask' }),
      message({ role: 'assistant', turnId: 'turn-ok', ts: 2, text: 'answer' }),
    ]
    expect(normalizeTurnOrder(messages)).toBe(messages)
  })
})
