import { describe, expect, it } from 'vitest'

import {
  emptyPetPulse,
  memberStatusToFormation,
  prunePetPulse,
  pulseChipText,
  reducePetPulse,
  summarizePetPulse,
} from './petPulse'

function frame(phase: string, extra: Record<string, unknown> = {}): Record<string, unknown> {
  return { kind: 'orchestration', phase, runId: 'run-1', ...extra }
}

describe('petPulse reducer', () => {
  it('counts running members and keeps terminal members after completion', () => {
    const t0 = 1_000
    let state = reducePetPulse(emptyPetPulse(), frame('run_started', { form: 'swarm' }), t0)
    state = reducePetPulse(state, frame('member_started', { memberId: 'm1', roleLabel: '调研' }), t0 + 10)
    state = reducePetPulse(state, frame('member_started', { memberId: 'm2', roleLabel: '写码' }), t0 + 20)
    expect(state.runs).toHaveLength(1)
    expect(state.runs[0].members.map((m) => m.status)).toEqual(['running', 'running'])
    expect(summarizePetPulse(state).runningMembers).toBe(2)

    state = reducePetPulse(state, frame('member_completed', { memberId: 'm1', ok: true }), t0 + 30)
    expect(state.runs[0].members[0].status).toBe('ok')
    expect(summarizePetPulse(state).runningMembers).toBe(1)
    expect(summarizePetPulse(state).doneMembers).toBe(1)
  })

  it('closes running members when a run fails', () => {
    let state = reducePetPulse(emptyPetPulse(), frame('run_started'), 1)
    state = reducePetPulse(state, frame('member_started', { memberId: 'm1' }), 2)
    state = reducePetPulse(state, frame('run_failed', { error: 'boom' }), 3)
    expect(state.runs[0].status).toBe('failed')
    expect(state.runs[0].members[0].status).toBe('error')
    const summary = summarizePetPulse(state)
    expect(summary.failedRuns).toBe(1)
    expect(summary.failedMembers).toBe(1)
    expect(summary.runningMembers).toBe(0)
  })

  it('ignores line-engine frames and late frames after a terminal state', () => {
    const base = reducePetPulse(emptyPetPulse(), frame('run_started'), 1)
    expect(reducePetPulse(base, frame('run_started', { engine: 'line' }), 2)).toBe(base)
    const done = reducePetPulse(base, frame('run_completed', { ok: true }), 3)
    expect(reducePetPulse(done, frame('member_started', { memberId: 'late' }), 4)).toBe(done)
    expect(done.runs[0].status).toBe('completed')
  })

  it('prunes ended runs by TTL but keeps running runs', () => {
    let state = reducePetPulse(emptyPetPulse(), frame('run_started', { runId: 'r-old' }), 1)
    state = reducePetPulse(state, frame('run_completed', { runId: 'r-old', ok: true }), 2)
    state = reducePetPulse(state, frame('run_started', { runId: 'r-live' }), 3)
    const pruned = prunePetPulse(state, 60_000, 10_000)
    expect(pruned.runs.map((run) => run.runId)).toContain('r-live')
    expect(pruned.runs.map((run) => run.runId)).not.toContain('r-old')
  })

  it('maps pet statuses to the shared formation vocabulary', () => {
    expect(memberStatusToFormation('running')).toBe('running')
    expect(memberStatusToFormation('ok')).toBe('done')
    expect(memberStatusToFormation('error')).toBe('failed')
  })

  it('renders only non-zero pulse chip segments', () => {
    const empty = summarizePetPulse(emptyPetPulse(), 0)
    expect(pulseChipText(empty)).toBe('')
    const busy = summarizePetPulse(
      reducePetPulse(
        reducePetPulse(emptyPetPulse(), frame('run_started'), 1),
        frame('member_started', { memberId: 'm1' }),
        2,
      ),
      2,
    )
    expect(pulseChipText(busy)).toBe('⚡ 1 跑 · ⏳ 2 待批')
  })
})
