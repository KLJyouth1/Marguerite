import { describe, expect, it } from 'vitest'
import chatViewSource from './ChatView.vue?raw'
// 自动重试的状态与调度已随状态层抽出到 views/chat/useChatHistoryRecovery.ts；
// 断言目标跟着实现走，判据不变。
import historyRecoverySource from './chat/useChatHistoryRecovery.ts?raw'
import { isTransientHistoryFailure } from '@/composables/chat/sessionBootstrapContract'
import { HISTORY_AUTO_RETRY_DELAYS_MS } from '@/utils/chat/historyAutoRetry'

// A failed first history read must not pin the user to the "暂时无法恢复会话历史"
// banner plus a manual button. The reconnect path is covered by
// `handleConnectionState`; these guards lock the remaining window — the socket
// stays connected while the read itself fails — so the wiring cannot be
// silently dropped. Behavioural coverage of the same backoff style lives in
// `useSessions.retry.test.ts`.
describe('ChatView — history recovery self-heal wiring', () => {
  it('uses a five-step exponential backoff from the pure helper', () => {
    expect([...HISTORY_AUTO_RETRY_DELAYS_MS]).toEqual([1_000, 3_000, 8_000, 20_000, 45_000])
    expect(historyRecoverySource).toContain("from '@/utils/chat/historyAutoRetry'")
  })

  it('schedules a bounded retry while the failure banner is showing', () => {
    expect(historyRecoverySource).toContain('decideHistoryAutoRetry(')
    expect(historyRecoverySource).toContain('cancelHistoryAutoRetry')
    expect(historyRecoverySource).toMatch(
      /state === 'history-error'[\s\S]{0,2600}retryHistoryRequest\(\)/,
    )
  })

  it('consumes the auto-retry budget only for transient failures', () => {
    expect(historyRecoverySource).toContain('isTransientHistoryFailure(')
    expect(historyRecoverySource).toMatch(
      /!transient[\s\S]{0,200}historyAutoRetryAttempt = HISTORY_AUTO_RETRY_DELAYS_MS\.length/,
    )
  })

  it('does not restart the budget when the same failure re-enters from a retry', () => {
    // 1Hz 根因：旧实现按 `historyFailureSeq` 在每次 error 时复位 attempt，
    // 而重试会把状态切到 history-retrying，于是每轮都回到第一档 1s。
    expect(historyRecoverySource).not.toContain('historyFailureSeq')
    expect(chatViewSource).not.toContain('historyFailureSeq')
    expect(historyRecoverySource).toMatch(/decideHistoryAutoRetry\(\{[\s\S]{0,80}state,/)
  })

  it('shows a terminal copy and keeps the manual button after the budget is exhausted', () => {
    expect(chatViewSource).toContain(':retry-exhausted="historyAutoRetryExhausted"')
    // 手动重试入口回到视图层，但仍必须复位一整轮预算（实现细节落在 composable）。
    expect(chatViewSource).toMatch(
      /function retryHistory\(\)[\s\S]{0,260}resetHistoryAutoRetryBudget\(\)/,
    )
    expect(historyRecoverySource).toMatch(
      /function resetHistoryAutoRetryBudget\(\)[\s\S]{0,200}historyAutoRetryAttempt = 0/,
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
