import { describe, expect, it } from 'vitest'
import {
  HISTORY_AUTO_RETRY_DELAYS_MS,
  decideHistoryAutoRetry,
} from './historyAutoRetry'

describe('decideHistoryAutoRetry', () => {
  it('schedules the first retry one second after the first failure', () => {
    expect(decideHistoryAutoRetry({ state: 'history-error', attempt: 0, scheduled: false }))
      .toEqual({ kind: 'schedule', attempt: 1, delayMs: 1_000 })
  })

  it('does not reset the budget while a retry is in flight', () => {
    // 1Hz 回归用例：旧实现把 `history-retrying` 也当成「新一轮故障」，
    // 每轮都把 attempt 复位为 0，于是永远取第一档 1s。
    expect(decideHistoryAutoRetry({ state: 'history-retrying', attempt: 1, scheduled: false }))
      .toEqual({ kind: 'keep', attempt: 1 })
  })

  it('advances to the next backoff step when the retry fails again', () => {
    expect(decideHistoryAutoRetry({ state: 'history-error', attempt: 1, scheduled: false }))
      .toEqual({ kind: 'schedule', attempt: 2, delayMs: 3_000 })
  })

  it('stops after the budget is exhausted instead of retrying forever', () => {
    expect(decideHistoryAutoRetry({
      state: 'history-error',
      attempt: HISTORY_AUTO_RETRY_DELAYS_MS.length,
      scheduled: false,
    })).toEqual({ kind: 'exhausted', attempt: HISTORY_AUTO_RETRY_DELAYS_MS.length })
  })

  it('starts a fresh budget only after the history actually recovers', () => {
    expect(decideHistoryAutoRetry({ state: null, attempt: 3, scheduled: false }))
      .toEqual({ kind: 'idle', attempt: 0 })
  })

  it('keeps waiting while a timer is already queued', () => {
    expect(decideHistoryAutoRetry({ state: 'history-error', attempt: 2, scheduled: true }))
      .toEqual({ kind: 'keep', attempt: 2 })
  })
})
