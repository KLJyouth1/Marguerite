import type { ChatHistoryRecoveryState } from './sessionLoadState'

/**
 * 历史读取失败后的自动重试预算（5 档，指数退避）。
 *
 * 预算必须跨「失败 → 重试中 → 再失败」这一整轮保持：旧实现把状态切到
 * `history-retrying` 也算「新一轮失败」，每次都把 attempt 复位成 0，
 * 于是永远取第一档 1s —— 实测 64s 内发了 64 次 `chat.history`（约 1Hz），
 * 既刷屏又持续占用网关在途名额（上限 64）。
 */
export const HISTORY_AUTO_RETRY_DELAYS_MS = [1_000, 3_000, 8_000, 20_000, 45_000] as const

/** 预算档数是「已消耗几档」的计数：未重试过即 0 档，每排一次 +1 档。 */
const ATTEMPT_NONE = 0
const ATTEMPT_STEP = 1

export interface HistoryAutoRetryInput {
  state: ChatHistoryRecoveryState
  /** 已消耗的预算档数（0 = 还没自动重试过）。 */
  attempt: number
  /** 是否已有排队中的定时器。 */
  scheduled: boolean
}

export type HistoryAutoRetryDecision =
  /** 重试进行中 / 首次加载中：什么都不做，且**不复位预算**。 */
  | { kind: 'keep'; attempt: number }
  /** 已恢复：预算归零，等待下一次全新故障。 */
  | { kind: 'idle'; attempt: number }
  /** 排下一次重试。 */
  | { kind: 'schedule'; attempt: number; delayMs: number }
  /** 预算用尽：保留失败态（含手动重试按钮），不再自动重发。 */
  | { kind: 'exhausted'; attempt: number }

export function decideHistoryAutoRetry(input: HistoryAutoRetryInput): HistoryAutoRetryDecision {
  const { state, attempt, scheduled } = input
  if (state === 'history-retrying' || state === 'history-loading') {
    return { kind: 'keep', attempt }
  }
  if (state === null) {
    return { kind: 'idle', attempt: ATTEMPT_NONE }
  }
  if (scheduled) {
    return { kind: 'keep', attempt }
  }
  if (attempt >= HISTORY_AUTO_RETRY_DELAYS_MS.length) {
    return { kind: 'exhausted', attempt }
  }
  return {
    kind: 'schedule',
    attempt: attempt + ATTEMPT_STEP,
    delayMs: HISTORY_AUTO_RETRY_DELAYS_MS[attempt],
  }
}
