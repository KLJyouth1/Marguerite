// 长任务实时看板（W4）RPC 客户端：`usage.runLive` 快照 + `session.event.run_counters` 帧类型。
//
// 后端数据源：core/src/usage/live_counters.rs（run 级计数器与 usage 台账同源推进，
// finalize 时零尾差对账）。这里只定义线格式类型与取数函数；预算阈值事件
// （budget.warn / budget.exhausted）由 `session.event.*` 通配送达，帧类型见
// RunCountersEvent。

import { useRpcStore } from '@/stores/rpc'

export interface RunCounters {
  run_id: string
  session: string
  last_model: string
  llm_calls: number
  prompt_tokens: number
  completion_tokens: number
  total_tokens: number
  cache_read_tokens: number
  cache_creation_tokens: number
  started_at_ms: number
  updated_at_ms: number
  budget_tokens: number | null
  budget_fraction: number | null
  warned_80: boolean
  exhausted_100: boolean
  terminal: boolean
}

/** finalize 后附带的台账对账块；ledgerAvailable=false 时说明无账可对。 */
export interface RunReconciliation {
  ledgerAvailable: boolean
  ledgerCalls?: number
  ledgerPromptTokens?: number
  ledgerTotalTokens?: number
  tailDeltaCalls?: number
  tailDeltaPromptTokens?: number
  tailDeltaTotalTokens?: number
  /** 计数器与台账零尾差（只在有账可对且完全一致时为 true）。 */
  zeroTailDelta?: boolean
  reason?: string
}

export interface RunCountersSnapshot extends RunCounters {
  /** 仅 finalize 后的帧携带。 */
  reconciliation?: RunReconciliation
  kind?: string
  /** observe 时若跨过 80%/100% 阈值，随帧携带的一次性预算事件。 */
  budgetEvents?: Array<{ kind: string; runId: string; usedTokens: number; budgetTokens: number | null }>
}

export interface RunLiveResult {
  ok: boolean
  counters: RunCountersSnapshot | null
  /** counters 为 null 时的原因说明（未开始或已淘汰）。 */
  reason?: string
}

/** `usage.runLive`：按 runId（优先）或 session（最近更新的 run）取实时快照。 */
export function runLive(params: { runId?: string; session?: string }): Promise<RunLiveResult> {
  const rpc = useRpcStore()
  const payload: Record<string, unknown> = {}
  if (params.runId) payload.runId = params.runId
  if (params.session) payload.session = params.session
  return rpc.call<RunLiveResult>('usage.runLive', payload)
}

/**
 * 归一化预算使用比例：clamp 到 [0, 2] 并处理 null/非法值。
 * 超预算允许显示 >1（真实超支），但不让脏数据把进度条画爆。
 */
export function normalizeBudgetFraction(value: number | null | undefined): number {
  if (typeof value !== 'number' || Number.isNaN(value) || value < 0) return 0
  return Math.min(value, 2)
}

/** 对账结论：有账且零尾差才返回 true；无账可对返回 null（不是「已对平」）。 */
export function isReconciled(snapshot: RunCountersSnapshot | null): boolean | null {
  const r = snapshot?.reconciliation
  if (!r) return null
  if (!r.ledgerAvailable) return null
  return r.zeroTailDelta === true
}

/**
 * `session.event.run_counters` 帧归属判定：runId 优先，其次 session；
 * 两者都未指定时组件不认领任何帧（避免把别的 run 的帧画进自己的看板）。
 * 后端快照同时带 camelCase 与 snake_case 键，两种都认。
 */
export function frameMatchesRun(
  frame: Partial<RunCountersSnapshot> | null | undefined,
  target: { runId?: string; session?: string },
): boolean {
  if (!frame) return false
  // 后端快照同时带 camelCase 与 snake_case 键；TS 类型只声明 snake_case，
  // camelCase 侧经宽松 record 读取。
  const loose = frame as Record<string, unknown>
  if (target.runId) return loose.run_id === target.runId || loose.runId === target.runId
  if (target.session) return loose.session === target.session
  return false
}
