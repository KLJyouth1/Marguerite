import { describe, expect, it } from 'vitest'
import { readinessIsGreen, readinessOf } from './readiness'

describe('readinessOf', () => {
  it('never upgrades a started process without evidence', () => {
    // M7：started ≠ 可用。只有「起来了」这一条证据时必须停在 started_unverified。
    expect(readinessOf({ started: true })).toBe('started_unverified')
    expect(readinessOf({ started: true, firstFrame: true })).toBe('started_unverified')
    expect(readinessOf({ started: true, interactionOk: true })).toBe('started_unverified')
  })

  it('accepts explicit backend ready or full evidence', () => {
    expect(readinessOf({ started: true, ready: true })).toBe('ready')
    expect(readinessOf({ started: true, verified: true })).toBe('ready')
    expect(readinessOf({ started: true, firstFrame: true, interactionOk: true })).toBe('ready')
    expect(readinessOf({ started: true, first_frame: true, interaction_ok: true })).toBe('ready')
  })

  it('degrades to unknown when nothing is declared', () => {
    expect(readinessOf(null)).toBe('unknown')
    expect(readinessOf(undefined)).toBe('unknown')
    expect(readinessOf({})).toBe('unknown')
    expect(readinessOf({ started: false, ready: true })).toBe('unknown')
    // 只有 ready 而没有 started：不推断成已启动
    expect(readinessOf({ ready: true })).toBe('unknown')
  })

  it('only paints green for ready', () => {
    expect(readinessIsGreen('ready')).toBe(true)
    expect(readinessIsGreen('started_unverified')).toBe(false)
    expect(readinessIsGreen('unknown')).toBe(false)
  })
})
