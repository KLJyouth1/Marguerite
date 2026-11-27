import { describe, expect, it } from 'vitest'
import {
  extractStampPath,
  formatStampTime,
  isCompletionTier,
  parseVerifyStamp,
  stampCriteria,
  stampDegradations,
  stampSkipped,
  stampVerdict,
  stampWorkspacePath,
} from './verifyStamp'

function stampJson(overrides: Record<string, unknown> = {}): string {
  return JSON.stringify({
    schema: 'marguerite.verify.stamp/1',
    mode: 'all +clean',
    mode_class: 'full',
    clean: true,
    head: 'abc123',
    worktree_dirty: true,
    started: '2026-11-09T10:00:00+0800',
    finished: '2026-11-09T10:12:00+0800',
    summary: { pass: 49, failed: 0, unverified: 0, not_run: 0 },
    checks: [
      { id: 'core 单测', status: 'pass', rc: 0 },
      { id: 'webui 单测', status: 'pass', rc: 0 },
    ],
    ...overrides,
  })
}

describe('extractStampPath', () => {
  it('reads the STAMP= line out of a verify.sh tail', () => {
    const output = 'MODE= --fast\nSTARTED=2026-11-09T10:00:00+0800\n\nSTAMP=D:/repo/artifacts/verify-stamp.json\n'
    expect(extractStampPath(output)).toBe('D:/repo/artifacts/verify-stamp.json')
  })

  it('treats STAMP=unknown as absent (never fabricates a path)', () => {
    expect(extractStampPath('STAMP=unknown')).toBe('')
  })

  it('returns empty for non-string results', () => {
    expect(extractStampPath(null)).toBe('')
    expect(extractStampPath({ path: 'x' })).toBe('')
  })
})

describe('stampWorkspacePath', () => {
  it('normalises Windows and MSYS absolute paths to the workspace-relative file', () => {
    expect(stampWorkspacePath('D:\\Downloads\\Marguerite\\artifacts\\verify-stamp.json'))
      .toBe('artifacts/verify-stamp.json')
    expect(stampWorkspacePath('/d/Downloads/Marguerite/artifacts/verify-stamp.json'))
      .toBe('artifacts/verify-stamp.json')
  })

  it('refuses paths outside the expected artifact location', () => {
    expect(stampWorkspacePath('D:/tmp/other.json')).toBe('')
  })
})

describe('parseVerifyStamp', () => {
  it('parses the documented schema', () => {
    const stamp = parseVerifyStamp(stampJson())
    expect(stamp?.modeClass).toBe('full')
    expect(stamp?.clean).toBe(true)
    expect(stamp?.summary.pass).toBe(49)
    expect(stamp?.checks).toHaveLength(2)
    expect(stamp?.worktreeDirty).toBe(true)
  })

  it('returns null on a foreign schema instead of guessing', () => {
    expect(parseVerifyStamp(stampJson({ schema: 'other/1' }))).toBeNull()
    expect(parseVerifyStamp('not json')).toBeNull()
    expect(parseVerifyStamp(null)).toBeNull()
  })
})

describe('verdict', () => {
  it('passes only for a clean completion-tier run without skips', () => {
    const stamp = parseVerifyStamp(stampJson())
    expect(isCompletionTier(stamp)).toBe(true)
    expect(stampVerdict(stamp)).toBe('passed')
  })

  it('is partial for --fast even when every check passed', () => {
    const stamp = parseVerifyStamp(stampJson({ mode: 'fast', mode_class: 'fast' }))
    expect(stampVerdict(stamp)).toBe('partial')
  })

  it('is partial for a single-module run (--core) because it is not a completion tier', () => {
    const stamp = parseVerifyStamp(stampJson({ mode: 'core +clean' }))
    expect(stampVerdict(stamp)).toBe('partial')
  })

  it('is partial when any SKIP/not-run exists, even on --clean --all', () => {
    const stamp = parseVerifyStamp(stampJson({
      summary: { pass: 48, failed: 0, unverified: 1, not_run: 0 },
      checks: [
        { id: 'core 单测', status: 'pass', rc: 0 },
        { id: 'pyengine', status: 'skip', rc: null },
      ],
    }))
    expect(stampSkipped(stamp)).toBe(1)
    expect(stampVerdict(stamp)).toBe('partial')
  })

  it('is failed whenever a failure is recorded', () => {
    const stamp = parseVerifyStamp(stampJson({
      summary: { pass: 48, failed: 1, unverified: 0, not_run: 0 },
      checks: [
        { id: 'core 单测', status: 'pass', rc: 0 },
        { id: 'clippy', status: 'fail', rc: 101 },
      ],
    }))
    expect(stampVerdict(stamp)).toBe('failed')
  })

  it('is unverified without a stamp or receipt checks, partial with receipt checks only', () => {
    expect(stampVerdict(null, 0)).toBe('unverified')
    expect(stampVerdict(null, 3)).toBe('partial')
  })
})

describe('degradations and criteria', () => {
  it('lists every non-pass check as a degradation', () => {
    const stamp = parseVerifyStamp(stampJson({
      checks: [
        { id: 'core 单测', status: 'pass', rc: 0 },
        { id: 'pyengine', status: 'skip', rc: null },
        { id: 'workbench', status: 'not_run', rc: null },
      ],
    }))
    expect(stampDegradations(stamp).map(item => item.id)).toEqual(['pyengine', 'workbench'])
  })

  it('uses stamp checks as the criteria set and falls back to receipt commands', () => {
    const stamp = parseVerifyStamp(stampJson())
    expect(stampCriteria(stamp, 5)).toEqual({ count: 2, source: 'stamp' })
    expect(stampCriteria(null, 5)).toEqual({ count: 5, source: 'receipt' })
    expect(stampCriteria(null, 0)).toEqual({ count: 0, source: 'none' })
  })
})

describe('formatStampTime', () => {
  it('formats parseable timestamps and hides unparseable ones', () => {
    // 实现按**本地时区**渲染（见 formatStampTime 注释），所以这里不能钉死日期：
    // 同一个 +0800 时间在不同 TZ 下可能落在前一天（vitest 环境实测 TZ=UTC-8 时
    // 渲染成 11-08 18:12）。钉 shape + 「同一时刻两种写法结果一致」才是与机器无关的判据。
    const formatted = formatStampTime('2026-11-09T10:12:00+0800')
    expect(formatted).toMatch(/^\d{2}-\d{2} \d{2}:\d{2}$/)
    expect(formatted).toBe(formatStampTime('2026-11-09T02:12:00Z'))
    expect(formatStampTime('not-a-date')).toBe('')
    expect(formatStampTime(undefined)).toBe('')
  })
})
