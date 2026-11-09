import { describe, expect, it } from 'vitest'
import chatViewSource from './ChatView.vue?raw'
import { isTransientHistoryFailure } from '@/composables/chat/sessionBootstrapContract'

// A failed first history read must not pin the user to the "暂时无法恢复会话历史"
// banner plus a manual button. The reconnect path is covered by
// `handleConnectionState`; these guards lock the remaining window — the socket
// stays connected while the read itself fails — so the wiring cannot be
// silently dropped. Behavioural coverage of the same backoff style lives in
// `useSessions.retry.test.ts`.
describe('ChatView — history recovery self-heal wiring', () => {
  it('uses a five-step exponential backoff', () => {
    expect(chatViewSource).toContain(
      'HISTORY_AUTO_RETRY_DELAYS_MS = [1_000, 3_000, 8_000, 20_000, 45_000]',
    )
  })

  it('schedules a bounded retry while the failure banner is showing', () => {
    expect(chatViewSource).toContain('HISTORY_AUTO_RETRY_DELAYS_MS')
    expect(chatViewSource).toContain('cancelHistoryAutoRetry')
    expect(chatViewSource).toMatch(
      /state === 'history-error'[\s\S]{0,2200}retryHistory\(\)/,
    )
  })

  it('consumes the auto-retry budget only for transient failures', () => {
    expect(chatViewSource).toContain('isTransientHistoryFailure(')
    expect(chatViewSource).toMatch(
      /!transient[\s\S]{0,200}historyAutoRetryAttempt = HISTORY_AUTO_RETRY_DELAYS_MS\.length/,
    )
  })

  it('resets the budget when a new failure session starts', () => {
    expect(chatViewSource).toContain('historyFailureSeq')
    expect(chatViewSource).toMatch(
      /historyFailureSeq !== appliedHistoryFailureSeq[\s\S]{0,120}historyAutoRetryAttempt = 0/,
    )
  })

  it('cancels the pending retry when the view unmounts', () => {
    expect(chatViewSource).toMatch(
      /onUnmounted\(\(\) => \{[\s\S]*cancelHistoryAutoRetry\(\)/,
    )
  })
})

describe('isTransientHistoryFailure', () => {
  it('treats a degraded canonical store as transient', () => {
    expect(isTransientHistoryFailure({ canonicalAvailable: false })).toBe(true)
  })

  it('defers to the shared phase-retry policy for concrete errors', () => {
    expect(isTransientHistoryFailure({ error: new Error('socket not connected') })).toBe(true)
    expect(isTransientHistoryFailure({ error: new Error('INVALID_REQUEST: bad') })).toBe(false)
  })

  it('defaults to transient when there is no signal (cold start)', () => {
    expect(isTransientHistoryFailure({})).toBe(true)
    expect(isTransientHistoryFailure({ canonicalAvailable: undefined })).toBe(true)
  })
})
