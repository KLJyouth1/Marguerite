/**
 * 工作证据条：只把真实信号翻译成事实行。
 * 这里钉住四条纪律：零不显示、失败才是 danger、上下文告警才是 warn、
 * 压缩本身是一条事实（即使所有计数为 0）。
 */
import { describe, expect, it } from 'vitest'
import { deriveWorkEvidence, type WorkEvidenceInput } from './useWorkEvidence'

function input(overrides: Partial<WorkEvidenceInput> = {}): WorkEvidenceInput {
  return {
    stepCount: 0,
    failureCount: 0,
    activeToolCount: 0,
    phase: 'idle',
    contextAlert: '',
    compacting: false,
    ...overrides,
  }
}

describe('deriveWorkEvidence', () => {
  it('hides the strip when every count is zero, the phase is idle and nothing is compacting', () => {
    const evidence = deriveWorkEvidence(input())
    expect(evidence.visible).toBe(false)
    expect(evidence.items).toEqual([])
    expect(evidence.compacting).toBe(false)
  })

  it('shows only the steps item when steps were taken and nothing else fired', () => {
    const evidence = deriveWorkEvidence(input({ stepCount: 3, phase: 'explore' }))
    expect(evidence.visible).toBe(true)
    expect(evidence.items).toHaveLength(1)
    expect(evidence.items[0]).toEqual({ id: 'steps', count: 3, tone: 'normal' })
  })

  it('marks failures as danger and keeps them after the steps item', () => {
    const evidence = deriveWorkEvidence(input({ stepCount: 5, failureCount: 2, phase: 'execute' }))
    expect(evidence.items.map(item => item.id)).toEqual(['steps', 'failures'])
    expect(evidence.items[1]).toEqual({ id: 'failures', count: 2, tone: 'danger' })
  })

  it('turns a non-empty context alert into a warn item carrying the real percentage', () => {
    const evidence = deriveWorkEvidence(input({ contextAlert: '78' }))
    expect(evidence.visible).toBe(true)
    expect(evidence.items).toEqual([{ id: 'context', count: 78, tone: 'warn' }])
  })

  it('shows the strip for an in-flight compaction even when every count is zero', () => {
    const evidence = deriveWorkEvidence(input({ compacting: true }))
    expect(evidence.visible).toBe(true)
    expect(evidence.items).toEqual([])
    expect(evidence.compacting).toBe(true)
  })

  it('drops invalid counts instead of printing a fabricated number', () => {
    const evidence = deriveWorkEvidence(
      input({ stepCount: -3, failureCount: Number.NaN, activeToolCount: Number.POSITIVE_INFINITY }),
    )
    expect(evidence.visible).toBe(false)
    expect(evidence.items).toEqual([])
  })
})
