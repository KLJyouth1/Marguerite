// @vitest-environment happy-dom
//
// 成员产物验收账本（后端 `member_completed.productDigest` / `productChanged`）。
//
// 锁的是「缺省 ≠ 未验收」：后端没带字段时前端必须留 undefined，
// 既不能补成空账本（那会被渲染成「什么都没验收」），也不能补成「已验收」。
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { __resetOrchestrationRunsCache, useOrchestrationRuns } from './useOrchestrationRuns'

vi.mock('@/utils/readFailureNotice', () => ({ notifyReadFailure: vi.fn() }))

const SESSION = 'agent:main:webchat:acceptance'

beforeEach(() => {
  try { localStorage.clear() } catch { /* node 环境无 localStorage */ }
  __resetOrchestrationRunsCache()
})

function frame(phase: string, extra: Record<string, unknown> = {}) {
  return {
    payload: { kind: 'orchestration', phase, runId: 'orch-1', ...extra },
    meta: { session: SESSION },
  }
}

function complete(extra: Record<string, unknown>) {
  const model = useOrchestrationRuns(ref(SESSION))
  model.handleFrame(frame('run_started', {}))
  model.handleFrame(frame('member_started', { memberId: 'm1', roleLabel: '工程师' }))
  model.handleFrame(frame('member_completed', { memberId: 'm1', ok: true, summary: '改完', ...extra }))
  return model.runs.value[0].members[0]
}

describe('useOrchestrationRuns —— 产物验收账本', () => {
  it('productDigest 原样接住：验收时刻 + 逐文件指纹', () => {
    const m = complete({
      productDigest: {
        acceptedAtMs: 1_700_000_000_000,
        files: [
          { path: 'src/a.ts', sha256: 'abc123' },
          { path: 'src/b.ts', sha256: '<absent>' },
        ],
      },
    })
    expect(m.productDigest).toEqual({
      acceptedAtMs: 1_700_000_000_000,
      files: [
        { path: 'src/a.ts', sha256: 'abc123' },
        { path: 'src/b.ts', sha256: '<absent>' },
      ],
    })
  })

  it('productChanged 原样接住，只留字符串路径', () => {
    const m = complete({ productChanged: ['src/a.ts', 42, 'src/b.ts'] })
    expect(m.productChanged).toEqual(['src/a.ts', 'src/b.ts'])
  })

  it('后端没带字段 → 保持 undefined（不补空账本）', () => {
    const m = complete({})
    expect(m.productDigest).toBeUndefined()
    expect(m.productChanged).toBeUndefined()
  })

  it('显式 null / 非数组 → 不编造账本', () => {
    expect(complete({ productDigest: null }).productDigest).toBeNull()
    expect(complete({ productDigest: 'nope' }).productDigest).toBeNull()
    expect(complete({ productChanged: 'nope' }).productChanged).toEqual([])
  })

  it('账本里的脏条目被丢弃，不渲染成 [object Object]', () => {
    const m = complete({
      productDigest: {
        acceptedAtMs: 'not-a-number',
        files: [{ path: 'src/a.ts', sha256: 'abc' }, 42, { sha256: 'orphan' }, null],
      },
    })
    expect(m.productDigest?.acceptedAtMs).toBeUndefined()
    expect(m.productDigest?.files).toEqual([
      { path: 'src/a.ts', sha256: 'abc' },
      { path: undefined, sha256: 'orphan' },
    ])
  })

  it('重放的 member_completed 不带账本时保留已有值', () => {
    const model = useOrchestrationRuns(ref(SESSION))
    model.handleFrame(frame('run_started', {}))
    model.handleFrame(frame('member_started', { memberId: 'm1', roleLabel: '工程师' }))
    model.handleFrame(frame('member_completed', {
      memberId: 'm1',
      ok: true,
      productDigest: { acceptedAtMs: 1, files: [{ path: 'src/a.ts', sha256: 'abc' }] },
      productChanged: ['src/a.ts'],
    }))
    // 重放帧（没有账本字段）不得把已登记的验收抹掉
    model.handleFrame(frame('member_completed', { memberId: 'm1', ok: true, summary: '重放' }))
    const m = model.runs.value[0].members[0]
    expect(m.productDigest?.files?.[0]?.sha256).toBe('abc')
    expect(m.productChanged).toEqual(['src/a.ts'])
  })
})
