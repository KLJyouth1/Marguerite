/**
 * 「本轮小结」指标采集：只读现有事件流，不估、不补。
 *
 * 口径（与用户口碑问题对齐）：
 *   · 首字时间（TTFT）＝ 发送 → 本轮第一个 thinking / text_delta 帧；
 *   · 首个工具调用时间＝ 发送 → 第一个 tool_use_start 帧；
 *   · 整轮完成时间＝ 发送 → done 帧；
 *   · token / 费用只累计 `session.event.usage` 与 done 回传的真实字段；
 *     没有回传就是 null，界面显示 `—`，绝不按价目表反推金额。
 */
import type { ChatMessage, ChatTurnMetrics } from '@/types/chat'

export interface TurnUsageSample {
  inputTokens?: number
  outputTokens?: number
  costUsd?: number | null
  model?: string
}

export interface TurnMetricsRecorder {
  begin: (at?: number) => void
  noteFirstOutput: (at?: number) => void
  noteToolUse: (toolId?: string, at?: number) => void
  noteUsage: (sample: TurnUsageSample) => void
  finish: (message?: ChatMessage | null, at?: number) => ChatTurnMetrics | null
  snapshot: (at?: number) => ChatTurnMetrics | null
  isRunning: () => boolean
}

function finiteNonNegative(value: unknown): number | null {
  const n = Number(value)
  return Number.isFinite(n) && n >= 0 ? n : null
}

export function createTurnMetricsRecorder(
  now: () => number = () => Date.now(),
): TurnMetricsRecorder {
  let startedAt: number | null = null
  let firstOutputAt: number | null = null
  let firstToolAt: number | null = null
  let toolCalls = 0
  let inputTokens: number | null = null
  let outputTokens: number | null = null
  let costUsd: number | null = null
  let model = ''
  const seenToolIds = new Set<string>()

  function reset() {
    startedAt = null
    firstOutputAt = null
    firstToolAt = null
    toolCalls = 0
    inputTokens = null
    outputTokens = null
    costUsd = null
    model = ''
    seenToolIds.clear()
  }

  function elapsedSinceStart(at: number): number | null {
    if (startedAt === null) return null
    return Math.max(0, Math.round(at - startedAt))
  }

  function begin(at: number = now()) {
    reset()
    startedAt = at
  }

  function noteFirstOutput(at: number = now()) {
    if (startedAt === null || firstOutputAt !== null) return
    firstOutputAt = at
  }

  function noteToolUse(toolId: string = '', at: number = now()) {
    if (startedAt === null) return
    const id = String(toolId || '').trim()
    // 断线重连会重放本轮的活事件；按 tool id 去重，避免同一调用被计两次。
    if (id) {
      if (seenToolIds.has(id)) return
      seenToolIds.add(id)
    }
    toolCalls += 1
    if (firstToolAt === null) firstToolAt = at
  }

  function noteUsage(sample: TurnUsageSample) {
    if (startedAt === null) return
    const input = finiteNonNegative(sample.inputTokens)
    const output = finiteNonNegative(sample.outputTokens)
    const cost = sample.costUsd === null || sample.costUsd === undefined
      ? null
      : finiteNonNegative(sample.costUsd)
    if (input !== null) inputTokens = (inputTokens ?? 0) + input
    if (output !== null) outputTokens = (outputTokens ?? 0) + output
    if (cost !== null) costUsd = (costUsd ?? 0) + cost
    if (typeof sample.model === 'string' && sample.model.trim()) model = sample.model.trim()
  }

  function snapshot(at: number = now()): ChatTurnMetrics | null {
    if (startedAt === null) return null
    const directAnswer = toolCalls === 0 ? true : false
    return {
      startedAt,
      ttftMs: firstOutputAt === null ? null : Math.max(0, Math.round(firstOutputAt - startedAt)),
      firstToolMs: firstToolAt === null ? null : Math.max(0, Math.round(firstToolAt - startedAt)),
      totalMs: elapsedSinceStart(at),
      toolCalls,
      inputTokens,
      outputTokens,
      costUsd,
      directAnswer,
      model,
    }
  }

  function finish(message?: ChatMessage | null, at: number = now()): ChatTurnMetrics | null {
    const result = snapshot(at)
    if (result && message) message.turnMetrics = result
    reset()
    return result
  }

  return {
    begin,
    noteFirstOutput,
    noteToolUse,
    noteUsage,
    finish,
    snapshot,
    isRunning: () => startedAt !== null,
  }
}

export interface TurnSummaryFallback {
  toolCalls?: number | null
  inputTokens?: number | null
  outputTokens?: number | null
  costUsd?: number | null
  model?: string
}

export interface TurnSummaryView {
  ttftMs: number | null
  firstToolMs: number | null
  totalMs: number | null
  toolCalls: number | null
  inputTokens: number | null
  outputTokens: number | null
  costUsd: number | null
  directAnswer: boolean | null
  model: string
}

/**
 * 合并实时指标与历史行里能确证的事实：
 * 实时指标优先；指标缺失时，历史 `usage` / 工具列表里的确定值可以补位，
 * 但**无法从历史还原的计时永远保持 null**（界面显示 `—`）。
 */
export function buildTurnSummary(
  metrics: ChatTurnMetrics | null | undefined,
  fallback: TurnSummaryFallback = {},
): TurnSummaryView {
  const fallbackTools = fallback.toolCalls === undefined || fallback.toolCalls === null
    ? null
    : Math.max(0, Math.round(fallback.toolCalls))
  const toolCalls = metrics ? metrics.toolCalls : fallbackTools
  const directAnswer = metrics
    ? metrics.directAnswer
    : fallbackTools === null
      ? null
      : fallbackTools === 0
  return {
    ttftMs: metrics?.ttftMs ?? null,
    firstToolMs: metrics?.firstToolMs ?? null,
    totalMs: metrics?.totalMs ?? null,
    toolCalls,
    inputTokens: metrics?.inputTokens ?? fallback.inputTokens ?? null,
    outputTokens: metrics?.outputTokens ?? fallback.outputTokens ?? null,
    costUsd: metrics?.costUsd ?? fallback.costUsd ?? null,
    directAnswer,
    model: metrics?.model || fallback.model || '',
  }
}

/** 毫秒 → 人读时长；取不到时返回 `—`。 */
export function formatDurationMs(ms: number | null | undefined): string {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms < 0) return '—'
  if (ms < 1000) return `${Math.round(ms)}ms`
  const seconds = ms / 1000
  return `${seconds < 10 ? seconds.toFixed(1) : Math.round(seconds)}s`
}

/** 金额 → 4 位小数；`null` 表示服务商未回传计价，必须显示 `—`。 */
export function formatCostUsd(cost: number | null | undefined): string {
  if (cost === null || cost === undefined || !Number.isFinite(cost) || cost < 0) return '—'
  if (cost === 0) return '$0'
  return `$${cost.toFixed(cost < 0.01 ? 4 : 2)}`
}
