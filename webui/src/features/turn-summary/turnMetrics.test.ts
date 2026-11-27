import { describe, expect, it } from 'vitest'
import {
  buildTurnSummary,
  createTurnMetricsRecorder,
  formatCostUsd,
  formatDurationMs,
} from './turnMetrics'
import type { ChatMessage } from '@/types/chat'

describe('turnMetrics recorder', () => {
  it('measures first output, first tool and total from real event timestamps', () => {
    let clock = 1000
    const recorder = createTurnMetricsRecorder(() => clock)
    recorder.begin()
    clock = 1420
    recorder.noteFirstOutput()
    clock = 2600
    recorder.noteToolUse('tool-1')
    clock = 5200
    recorder.noteUsage({ inputTokens: 1200, outputTokens: 300, costUsd: 0.0021, model: 'deepseek-chat' })
    clock = 6100
    const snapshot = recorder.snapshot()

    expect(snapshot).toMatchObject({
      ttftMs: 420,
      firstToolMs: 1600,
      totalMs: 5100,
      toolCalls: 1,
      inputTokens: 1200,
      outputTokens: 300,
      costUsd: 0.0021,
      directAnswer: false,
      model: 'deepseek-chat',
    })
  })

  it('keeps unavailable values null instead of inventing them', () => {
    const recorder = createTurnMetricsRecorder(() => 0)
    recorder.begin()
    const snapshot = recorder.snapshot()
    expect(snapshot).not.toBeNull()
    expect(snapshot?.ttftMs).toBeNull()
    expect(snapshot?.firstToolMs).toBeNull()
    expect(snapshot?.inputTokens).toBeNull()
    expect(snapshot?.outputTokens).toBeNull()
    expect(snapshot?.costUsd).toBeNull()
    // 没有工具调用本身是可确证的事实，因此直答为 true。
    expect(snapshot?.directAnswer).toBe(true)
  })

  it('deduplicates replayed tool starts by tool id', () => {
    const recorder = createTurnMetricsRecorder(() => 0)
    recorder.begin()
    recorder.noteToolUse('tool-1')
    recorder.noteToolUse('tool-1')
    recorder.noteToolUse('tool-2')
    expect(recorder.snapshot()?.toolCalls).toBe(2)
  })

  // 回归（父会话台账空 + 断线重连）：父轮聚合子执行会话工具后，重连重放同一批
  // 子工具帧不得重复计数（seenToolIds 去重对子帧同样生效），真正的新子工具仍计入。
  it('does not double-count child tool frames replayed after reconnect', () => {
    const recorder = createTurnMetricsRecorder(() => 0)
    recorder.begin()
    recorder.noteToolUse('child-node-1-edit')
    recorder.noteToolUse('child-node-2-write')
    expect(recorder.snapshot()?.toolCalls).toBe(2)
    // 断线重连重放本轮活事件（同一批子工具 id）。
    recorder.noteToolUse('child-node-1-edit')
    recorder.noteToolUse('child-node-2-write')
    expect(recorder.snapshot()?.toolCalls).toBe(2)
    // 重放之后真正的新子工具仍计入。
    recorder.noteToolUse('child-node-3-run')
    expect(recorder.snapshot()?.toolCalls).toBe(3)
  })

  it('finishes onto the assistant message and then resets the next turn', () => {
    const recorder = createTurnMetricsRecorder(() => 0)
    recorder.begin()
    recorder.noteFirstOutput()
    const message: ChatMessage = { role: 'assistant', text: 'ok', ts: null }
    const snapshot = recorder.finish(message)
    expect(message.turnMetrics).toEqual(snapshot)
    expect(recorder.snapshot()).toBeNull()
  })
})

describe('turn summary view', () => {
  it('prefers live metrics and falls back only to provable history facts', () => {
    const view = buildTurnSummary(null, {
      toolCalls: 0,
      inputTokens: 40,
      outputTokens: 12,
      costUsd: null,
      model: 'gpt-test',
    })
    expect(view).toMatchObject({
      ttftMs: null,
      firstToolMs: null,
      totalMs: null,
      toolCalls: 0,
      inputTokens: 40,
      outputTokens: 12,
      costUsd: null,
      directAnswer: true,
      model: 'gpt-test',
    })
  })

  it('does not derive a direct answer when tool count is unknown', () => {
    const view = buildTurnSummary(null, { inputTokens: 3 })
    expect(view.directAnswer).toBeNull()
    expect(view.toolCalls).toBeNull()
  })
})

describe('turn summary formatting', () => {
  it('renders — for missing timings and costs', () => {
    expect(formatDurationMs(null)).toBe('—')
    expect(formatCostUsd(null)).toBe('—')
  })

  it('renders measured timings and reported costs', () => {
    expect(formatDurationMs(420)).toBe('420ms')
    expect(formatDurationMs(1600)).toBe('1.6s')
    expect(formatDurationMs(12300)).toBe('12s')
    expect(formatCostUsd(0)).toBe('$0')
    expect(formatCostUsd(0.0021)).toBe('$0.0021')
  })
})
