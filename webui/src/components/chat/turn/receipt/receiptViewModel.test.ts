import { describe, it, expect } from 'vitest'
import {
  formatBytes,
  hasReceiptContent,
  missingArtifacts,
  receiptCounts,
  receiptTone,
  isAcceptedUnverified,
  sortGaps,
  verificationCounts,
  canClaimTaskComplete,
  externalEffectsState,
  receiptSummary,
  type TaskReceipt,
} from './receiptViewModel'

function receipt(overrides: Partial<TaskReceipt> = {}): TaskReceipt {
  return {
    ok: true,
    counts: {
      userTurns: 1,
      assistantTurns: 1,
      toolCalls: 3,
      toolFailures: 0,
      toolUnknown: 0,
      changes: 2,
      artifacts: 1,
      artifactsPresent: 1,
    },
    changes: [
      { path: 'src/a.ts', kind: 'modify', tool: 'edit_file', ts: 1 },
      { path: 'src/b.ts', kind: 'create', tool: 'write_file', ts: 2 },
    ],
    artifacts: [
      { id: 'a1', name: 'deck.pptx', path: 'D:/ws/deck.pptx', kind: 'generated', size: 2048, ts: 3, present: true, actualSize: 2048, validationError: null, registeredSha256: 'abc', actualSha256: 'abc', hashMatches: true },
    ],
    delivery: { status: 'delivered', reasons: [] },
    terminalStatus: 'verified',
    verification: { status: 'passed', passedChecks: 1, checks: [{ tool: 'shell_exec', command: 'cargo test', ok: true, exitCode: 0, elapsedMs: 900 }] },
    budget: { available: true, runs: 1, tokensIn: 10, tokensOut: 20, model: 'm', policy: 'standard', runsElapsedMs: 1000 },
    unattested: [],
    ...overrides,
  }
}

describe('receiptTone', () => {
  it('maps verification status to a visual tone without changing meaning', () => {
    expect(receiptTone('passed')).toBe('ok')
    expect(receiptTone('failed')).toBe('danger')
    expect(receiptTone('unknown')).toBe('warn')
    expect(receiptTone('unverified')).toBe('muted')
    expect(receiptTone('delivered')).toBe('ok')
    expect(receiptTone('not_delivered')).toBe('danger')
    // 缺失状态一律按「未验证」处理，绝不默认成通过
    expect(receiptTone(undefined)).toBe('muted')
  })

  it('never folds a human acceptance into the completion tone', () => {
    // Q2：人工接受是独立终态，视觉上必须与「通过/已交付」区分。
    expect(receiptTone('accepted_unverified')).toBe('accepted')
  })
})

describe('isAcceptedUnverified', () => {
  it('recognises the acceptance record and the terminal status', () => {
    expect(isAcceptedUnverified(receipt())).toBe(false)
    expect(isAcceptedUnverified(receipt({
      terminalStatus: 'accepted_unverified',
      acceptance: {
        status: 'accepted_unverified',
        acceptedBy: 'owner',
        acceptedAt: '2026-11-09T10:00:00Z',
        missing: ['no_verification'],
      },
    }))).toBe(true)
    // 字段缺席（旧会话）→ 不推断、不回填
    expect(isAcceptedUnverified(receipt({ terminalStatus: undefined, acceptance: undefined }))).toBe(false)
  })
})

describe('hasReceiptContent', () => {
  it('hides the card for pure conversation', () => {
    const quiet = receipt({
      counts: {
        userTurns: 1,
        assistantTurns: 1,
        toolCalls: 0,
        toolFailures: 0,
        toolUnknown: 0,
        changes: 0,
        artifacts: 0,
        artifactsPresent: 0,
      },
      changes: [],
      artifacts: [],
      // 纯聊天回合也没有验证记录；有 checks 的回合由下面那条用例覆盖。
      verification: { status: 'unverified', passedChecks: 0, checks: [] },
    })
    expect(hasReceiptContent(quiet)).toBe(false)
  })

  it('keeps a verification-only turn visible so the acceptance can be shown', () => {
    const verificationOnly = receipt({
      counts: {
        userTurns: 1,
        assistantTurns: 1,
        toolCalls: 0,
        toolFailures: 0,
        toolUnknown: 0,
        changes: 0,
        artifacts: 0,
        artifactsPresent: 0,
      },
      changes: [],
      artifacts: [],
      verification: {
        status: 'failed',
        passedChecks: 0,
        checks: [{ tool: 'shell_exec', command: 'bash scripts/verify.sh', ok: false, elapsedMs: 1200 }],
      },
    })
    expect(hasReceiptContent(verificationOnly)).toBe(true)
  })

  it('shows the card when anything was touched', () => {
    expect(hasReceiptContent(receipt())).toBe(true)
    expect(hasReceiptContent(null)).toBe(false)
    expect(hasReceiptContent({ ok: false })).toBe(false)
  })
})

describe('receiptCounts', () => {
  it('falls back to array length when the backend omits counts', () => {
    const out = receiptCounts({ ok: true, changes: [{ path: 'a', kind: 'create', tool: 'w', ts: 1 }] })
    expect(out.changes).toBe(1)
    expect(out.artifacts).toBe(0)
    expect(out.tools).toBe(0)
  })
})

describe('verificationCounts', () => {
  it('separates passed / failed / unknown checks', () => {
    const out = verificationCounts(receipt({
      verification: {
        status: 'failed',
        checks: [
          { tool: 'shell_exec', command: 'cargo test', ok: true, elapsedMs: 1 },
          { tool: 'shell_exec', command: 'npm run build', ok: false, elapsedMs: 2 },
          { tool: 'shell_exec', command: 'tsc', ok: null, elapsedMs: 3 },
        ],
      },
    }))
    expect(out).toEqual({ checks: 3, passed: 1, failed: 1, unknown: 1 })
  })
})

describe('sortGaps', () => {
  it('puts "no verification" first and unknown codes last', () => {
    const sorted = sortGaps([
      { code: 'usage_ledger_unavailable' },
      { code: 'no_verification' },
      { code: 'something_new' },
      { code: 'changes_without_verification', count: 3 },
    ])
    expect(sorted.map(g => g.code)).toEqual([
      'no_verification',
      'changes_without_verification',
      'usage_ledger_unavailable',
      'something_new',
    ])
  })

  it('tolerates a missing list', () => {
    expect(sortGaps(undefined)).toEqual([])
  })
})

describe('missingArtifacts', () => {
  it('only reports artifacts the backend says are gone', () => {
    const gone = missingArtifacts(receipt({
      artifacts: [
        { id: 'a', name: 'a.pdf', path: 'p', kind: 'generated', size: 1, ts: 1, present: true },
        { id: 'b', name: 'b.pdf', path: 'q', kind: 'generated', size: 1, ts: 2, present: false },
      ],
    }))
    expect(gone.map(a => a.name)).toEqual(['b.pdf'])
  })
})

describe('formatBytes', () => {
  it('formats sizes and never prints NaN', () => {
    expect(formatBytes(0)).toBe('0 B')
    expect(formatBytes(512)).toBe('512 B')
    expect(formatBytes(2048)).toBe('2 KB')
    expect(formatBytes(Number.NaN)).toBe('0 B')
  })
})

describe('canClaimTaskComplete · item evidence has veto power', () => {
  it('accepts only the fully attested delivered/verified shape with no unattested gaps', () => {
    const result = canClaimTaskComplete(receipt({ externalEffects: [] }))
    expect(result.allowed).toBe(true)
    expect(result.reasons).toEqual([])
  })

  it.each([
    ['null receipt', null],
    ['request failure', { ok: false, error: 'boom' } as TaskReceipt],
    ['missing receipt', { ok: true } as TaskReceipt],
    ['delivery not_delivered', receipt({ delivery: { status: 'not_delivered', reasons: [{ code: 'artifact_missing' }] } })],
    ['delivery missing', receipt({ delivery: undefined })],
    ['verification unverified', receipt({ verification: { status: 'unverified', checks: [] } })],
    ['verification unknown', receipt({ verification: { status: 'unknown', checks: [{ tool: 't', command: 'c', ok: null, exitCode: null, elapsedMs: 1 }] } })],
    ['terminal accepted_unverified', receipt({ terminalStatus: 'accepted_unverified', acceptance: { status: 'accepted_unverified' } })],
    ['terminal unverified', receipt({ terminalStatus: 'unverified' })],
    ['unattested gap', receipt({ unattested: [{ code: 'no_verification' }] })],
    ['acceptance record without terminal status', receipt({ acceptance: { status: 'accepted_unverified' } })],
  ])('rejects %s', (_name, value) => {
    expect(canClaimTaskComplete(value).allowed).toBe(false)
  })

  it('rejects delivered=true when any artifact is absent, mismatched, invalid, empty or unhashed', () => {
    const base = receipt()
    const artifacts = (patch: Record<string, unknown>) => [{ ...base.artifacts![0], ...patch }]
    for (const patch of [
      { present: false },
      { hashMatches: false },
      { validationError: 'invalid zip' },
      { actualSize: 0 },
      { actualSize: null },
      { actualSize: undefined },
      { registeredSha256: null },
      { actualSha256: null },
    ]) {
      const result = canClaimTaskComplete(receipt({
        delivery: { status: 'delivered', reasons: [] },
        artifacts: artifacts(patch) as TaskReceipt['artifacts'],
      }))
      expect(result.allowed).toBe(false)
      expect(result.reasons.some(reason => reason.startsWith('artifact_'))).toBe(true)
    }
  })

  it('rejects passed=true when a required check fails, has unknown result or lacks exitCode 0', () => {
    const baseCheck = receipt().verification!.checks![0]
    for (const check of [
      { ...baseCheck, ok: false, exitCode: 1 },
      { ...baseCheck, ok: null, exitCode: null },
      { ...baseCheck, ok: true, exitCode: null },
      { ...baseCheck, ok: true, exitCode: 1 },
    ]) {
      expect(canClaimTaskComplete(receipt({
        verification: { status: 'passed', checks: [check] },
      })).allowed).toBe(false)
    }
    expect(canClaimTaskComplete(receipt({
      verification: { status: 'passed', checks: [] },
    })).allowed).toBe(false)
  })

  it('rejects a failed terminalStatus even if top-level fields look optimistic', () => {
    expect(canClaimTaskComplete(receipt({ terminalStatus: 'failed' })).allowed).toBe(false)
  })

  it('does not treat missing/malformed gap or reason lists as empty evidence', () => {
    expect(canClaimTaskComplete(receipt({ unattested: undefined, externalEffects: [] })).allowed).toBe(false)
    expect(canClaimTaskComplete(receipt({ unattested: { code: 'x' } as never, externalEffects: [] })).allowed).toBe(false)
    expect(canClaimTaskComplete(receipt({
      delivery: { status: 'delivered' },
      externalEffects: [],
    })).allowed).toBe(false)
    expect(canClaimTaskComplete(receipt({
      delivery: { status: 'delivered', reasons: 'none' as never },
      externalEffects: [],
    })).allowed).toBe(false)
  })
})

describe('receiptSummary · one-screen derivation keeps absent and zero distinct', () => {
  it('counts only explicit ok=true plus exitCode=0 as passed and preserves missing lists as null', () => {
    const summary = receiptSummary(receipt({
      verification: {
        status: 'unknown',
        checks: [
          { tool: 't', command: 'pass', ok: true, exitCode: 0, elapsedMs: 1 },
          { tool: 't', command: 'skip', ok: null, exitCode: null, elapsedMs: 0 },
          { tool: 't', command: 'self-report', ok: true, elapsedMs: 1 },
          { tool: 't', command: 'fail', ok: false, exitCode: 1, elapsedMs: 1 },
        ],
      },
      unattested: undefined,
      budget: undefined,
    }))
    expect(summary.checks).toEqual({ total: 4, passed: 1, failed: 1, unknown: 2 })
    expect(summary.gaps).toBeNull()
    expect(summary.cost).toBeNull()
    expect(summary.result).toBe('partial')
    expect(summary.completion.allowed).toBe(false)

    const absent = receiptSummary({ ok: true })
    expect(absent.changes).toBeNull()
    expect(absent.artifacts).toBeNull()
    expect(absent.artifactsPresent).toBeNull()
    expect(absent.checks).toBeNull()
    expect(absent.gaps).toBeNull()
    expect(absent.result).toBe('unverified')
  })

  it('derives partial outputs and strict complete claim from the same evidence gate', () => {
    expect(receiptSummary(receipt({ externalEffects: [] })).result).toBe('complete')
    const missing = receiptSummary(receipt({
      externalEffects: [],
      artifacts: [{ ...receipt().artifacts![0], present: false }],
    }))
    expect(missing.result).toBe('partial')
    expect(missing.missingArtifacts).toBe(1)
    expect(missing.completion.allowed).toBe(false)

    const noReceipt = receiptSummary(null)
    expect(noReceipt.result).toBe('unavailable')
    expect(noReceipt.completion.allowed).toBe(false)
  })
})

describe('externalEffectsState · proposed optional contract, absent on task.receipt today', () => {
  it('is unreported when the field is absent and therefore blocks a whole-task completion claim', () => {
    const value = receipt()
    expect('externalEffects' in value).toBe(false)
    expect(externalEffectsState(value)).toBe('unreported')
    expect(canClaimTaskComplete(value).allowed).toBe(false)
    expect(canClaimTaskComplete(value).reasons).toContain('external_effects_unreported')
  })

  it('distinguishes explicit [] (reported none), any non-empty effect as unreceipted pending contract, and malformed payloads', () => {
    expect(externalEffectsState(receipt({ externalEffects: [] }))).toBe('reported')
    // Per-effect receipt schema is unverified, so even optimistic entries stay unreceipted.
    expect(externalEffectsState(receipt({
      externalEffects: [{ id: 'deploy-1', status: 'receipted', receipt: { id: 'r1' } }],
    }))).toBe('unreceipted')
    expect(externalEffectsState(receipt({
      externalEffects: [{ id: 'deploy-1', status: 'unknown' }],
    }))).toBe('unreceipted')
    expect(externalEffectsState(receipt({ externalEffects: null }))).toBe('unreported')
    expect(externalEffectsState(receipt({ externalEffects: 'bad' }))).toBe('unreceipted')
    expect(canClaimTaskComplete(receipt({ externalEffects: [] })).allowed).toBe(true)
    expect(canClaimTaskComplete(receipt({ externalEffects: [{ id: 'x', status: 'unknown' }] })).allowed).toBe(false)
  })
})
