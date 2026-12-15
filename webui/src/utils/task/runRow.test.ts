import { describe, expect, it } from 'vitest'
import {
  RUN_NOW_MS,
  RUN_STARTED_AT_MS,
  runningCard,
  missingFieldsCard,
  terminalUnverifiedCard,
  unknownWireCard,
  livenessEventPatch,
} from '@/fixtures/taskRunLiveness'
import {
  applyLivenessEvent,
  currentStep,
  elapsedMsAt,
  heartbeatAgeMs,
  normalizeRunCard,
} from './runRow'

describe('normalizeRunCard · real liveness wire shape', () => {
  it.each(['queued', 'running', 'stalled', 'blocked', 'failed', 'succeeded'] as const)(
    'accepts the backend state %s',
    (state) => {
      const row = normalizeRunCard({ ...runningCard, state })
      expect(row.state).toBe(state)
      expect(row.rawState).toBe(state)
    },
  )

  it.each([
    ['mystery', 'mystery'],
    ['', ''],
    [null, null],
  ])('maps invalid/empty state %j to unknown and retains rawState', (rawState, expected) => {
    const row = normalizeRunCard({ runId: 'r', state: rawState })
    expect(row.state).toBe('unknown')
    expect(row.rawState).toBe(expected)
    expect(row.runId).toBe('r')
  })

  it.each([null, undefined, 'running', 42, []])('degrades non-object input %j to unknown', (raw) => {
    const row = normalizeRunCard(raw)
    expect(row.state).toBe('unknown')
    expect(row.rawState).toBe(raw)
    expect(row.runId).toBeNull()
  })

  it('keeps missing numeric/evidence fields null instead of fabricating zero or 100%', () => {
    const row = normalizeRunCard(missingFieldsCard)
    expect(row.startedAtMs).toBeNull()
    expect(row.endedAtMs).toBeNull()
    expect(row.elapsedMs).toBeNull()
    expect(row.lastHeartbeatAtMs).toBeNull()
    expect(row.step).toBeNull()
    expect(row.stepsTotal).toBeNull()
    expect(row.stallCode).toBeNull()
    expect(row.noEvidence).toBeNull()
    expect(row.evidence).toBeNull()
    expect(currentStep(row)).toBeNull()
  })

  it('preserves evidence and the backend verdict/stall/noEvidence values', () => {
    const row = normalizeRunCard(runningCard)
    expect(row.verdict).toBe('unverified')
    expect(row.noEvidence).toBe(false)
    expect(row.stallCode).toBeNull()
    expect(row.evidence).toEqual(runningCard.evidence)
  })
})

describe('run row clocks and steps · injected fixed epoch only', () => {
  it('computes heartbeat age and live elapsed from injected nowMs', () => {
    const row = normalizeRunCard(runningCard)
    const at = RUN_STARTED_AT_MS + 65_000
    expect(heartbeatAgeMs(row, at)).toBe(5_000)
    expect(elapsedMsAt(row, at)).toBe(65_000)
  })

  it('uses the ended timestamp for terminal elapsed and never negative clamp drift', () => {
    const row = normalizeRunCard(terminalUnverifiedCard)
    expect(elapsedMsAt(row, RUN_NOW_MS)).toBe(120_000)
    expect(heartbeatAgeMs(row, RUN_NOW_MS)).toBe(5_000)
  })

  it('returns null for missing clocks rather than zero', () => {
    const row = normalizeRunCard(missingFieldsCard)
    expect(heartbeatAgeMs(row, RUN_NOW_MS)).toBeNull()
    expect(elapsedMsAt(row, RUN_NOW_MS)).toBeNull()
  })

  it('formats step/total only from real numeric step fields and never invents a title', () => {
    expect(currentStep(normalizeRunCard(runningCard))).toMatchObject({
      step: 2,
      stepsTotal: 5,
      label: '2/5',
    })
    expect(currentStep(normalizeRunCard({ runId: 'r', state: 'running', step: 3 }))?.label).toBe('3')
    expect(currentStep(normalizeRunCard({ runId: 'r', state: 'running', stepsTotal: 5 }))).toBeNull()
    const { step: _step, ...withoutStep } = runningCard
    expect(currentStep(normalizeRunCard({ ...withoutStep, currentStepTitle: 'invented' }))).toBeNull()
  })

  it('does not turn a stale heartbeat into failed; only the backend state/code is shown', () => {
    const row = normalizeRunCard({
      ...runningCard,
      state: 'running',
      stallCode: null,
      lastHeartbeatAtMs: RUN_STARTED_AT_MS,
    })
    expect(heartbeatAgeMs(row, RUN_STARTED_AT_MS + 3_600_000)).toBe(3_600_000)
    expect(row.state).toBe('running')
    expect(row.stallCode).toBeNull()
  })

  it('never derives a completion claim from succeeded alone', () => {
    const row = normalizeRunCard(terminalUnverifiedCard)
    expect(row.state).toBe('succeeded')
    expect(row.verdict).toBe('unverified')
    expect(row.canClaimComplete).toBe(false)
    expect(normalizeRunCard({ ...terminalUnverifiedCard, verdict: 'unknown' }).canClaimComplete).toBe(false)
    expect(normalizeRunCard({ ...terminalUnverifiedCard, verdict: 'passed' }).canClaimComplete).toBe(true)
  })

  it('keeps an unknown raw state visible without adopting the inferred badge', () => {
    const row = normalizeRunCard(unknownWireCard)
    expect(row.state).toBe('unknown')
    expect(row.rawState).toBe('mystery')
    expect(row.badge).toBeNull()
  })
})

describe('run_liveness event patches', () => {
  it('patches only an existing row and preserves timing/step fields absent from the event', () => {
    const before = normalizeRunCard(runningCard)
    const after = applyLivenessEvent(before, livenessEventPatch)
    expect(after).not.toBeNull()
    expect(after?.state).toBe('stalled')
    expect(after?.stallCode).toBe('RUN_STALL_SUSPECTED')
    expect(after?.startedAtMs).toBe(before.startedAtMs)
    expect(after?.lastHeartbeatAtMs).toBe(before.lastHeartbeatAtMs)
    expect(after?.step).toBe(before.step)
    expect(after?.stepsTotal).toBe(before.stepsTotal)
  })

  it('refuses to create a complete row from an event alone', () => {
    expect(applyLivenessEvent(null, livenessEventPatch)).toBeNull()
  })

  it('does not let an older/out-of-order at_ms patch a newer row', () => {
    const before = applyLivenessEvent(normalizeRunCard(runningCard), {
      ...livenessEventPatch,
      at_ms: RUN_NOW_MS,
      state: 'blocked',
      code: 'RUN_WAITING_ON_USER',
    })!
    const older = applyLivenessEvent(before, {
      ...livenessEventPatch,
      at_ms: RUN_NOW_MS - 1_000,
      state: 'failed',
      code: 'RUN_STALLED',
    })
    expect(older).toBe(before)
    expect(older?.state).toBe('blocked')
  })
})
