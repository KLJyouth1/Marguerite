// @vitest-environment happy-dom
//
// 成员活性卡片的取数纪律（REQ-RUN-03）。
//
// 锁的是四件事：
//   1. 没有编排在跑 → 不打任何 RPC（不产生后台空转）；
//   2. 只收本会话编排成员自己的卡（主回合 / 别的后台任务不进这张表）；
//   3. 读失败保留上一份真实快照并留错误，不把「读不到」画成「没有卡」；
//   4. 切会话后的过期响应必须丢弃。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'

const h = vi.hoisted(() => ({
  call: null as unknown as ReturnType<typeof vi.fn>,
  supports: null as unknown as ReturnType<typeof vi.fn>,
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({ call: h.call, supportsMethod: h.supports }),
}))

import { useOrchestrationLiveness } from './useOrchestrationLiveness'
import type { OrchestrationRun } from './useOrchestrationRuns'

function memberRun(id: string, status: OrchestrationRun['status'] = 'running'): OrchestrationRun {
  return {
    runId: 'orch-1',
    form: 'expert',
    goal: 'g',
    status,
    startedAtMs: 0,
    endedAtMs: null,
    memberEstimate: 1,
    members: [{
      id,
      role: id,
      roleLabel: id,
      task: 't',
      status: 'running',
      startedAtMs: 0,
      elapsedMs: null,
      summary: '',
      tools: [],
    }],
    synthesizing: false,
    reply: '',
    error: '',
  }
}

const flush = () => new Promise(resolve => setTimeout(resolve, 0))

beforeEach(() => {
  h.call = vi.fn()
  h.supports = vi.fn(() => true)
})

afterEach(() => {
  vi.clearAllMocks()
  vi.useRealTimers()
})

describe('useOrchestrationLiveness', () => {
  it('没有编排在跑：不打任何 RPC', async () => {
    const session = ref('s1')
    const runs = ref<OrchestrationRun[]>([memberRun('m1', 'completed')])
    const live = useOrchestrationLiveness(session, runs)
    await flush()
    expect(h.call).not.toHaveBeenCalled()
    expect(live.cards.value).toEqual({})
  })

  it('有编排在跑：按会话拉一次，只收成员自己的卡', async () => {
    h.call.mockResolvedValue({
      ok: true,
      cards: [
        { runId: 'm1', heartbeatAgeSeconds: 12 },
        { runId: 'main-turn', heartbeatAgeSeconds: 3 },
      ],
    })
    const session = ref('s1')
    const runs = ref<OrchestrationRun[]>([memberRun('m1')])
    const live = useOrchestrationLiveness(session, runs)
    await flush()

    expect(h.call).toHaveBeenCalledTimes(1)
    expect(h.call.mock.calls[0][0]).toBe('run.liveness.list')
    expect(h.call.mock.calls[0][1]).toEqual({ session: 's1', limit: 50 })
    expect(Object.keys(live.cards.value)).toEqual(['m1'])
    expect(live.cards.value.m1?.heartbeatAgeSeconds).toBe(12)
    expect(live.error.value).toBe('')
  })

  it('读失败：保留上一份真实快照并留错误，不清空成「没有卡」', async () => {
    h.call.mockResolvedValueOnce({ ok: true, cards: [{ runId: 'm1', heartbeatAgeSeconds: 12 }] })
    const session = ref('s1')
    const runs = ref<OrchestrationRun[]>([memberRun('m1')])
    const live = useOrchestrationLiveness(session, runs)
    await flush()
    expect(live.cards.value.m1).toBeTruthy()

    h.call.mockResolvedValueOnce({ ok: false, code: 'LEDGER_READ_FAILED', message: 'boom' })
    await live.refresh()
    expect(live.error.value).toBe('boom')
    expect(live.cards.value.m1?.heartbeatAgeSeconds).toBe(12)
  })

  it('切会话后的过期响应被丢弃', async () => {
    let resolveFirst: (value: unknown) => void = () => {}
    h.call.mockImplementationOnce(() => new Promise(resolve => { resolveFirst = resolve }))
    const session = ref('s1')
    const runs = ref<OrchestrationRun[]>([memberRun('m1')])
    const live = useOrchestrationLiveness(session, runs)
    await flush()

    session.value = 's2'
    resolveFirst({ ok: true, cards: [{ runId: 'm1', heartbeatAgeSeconds: 99 }] })
    await flush()

    expect(live.cards.value).toEqual({})
  })

  it('网关不支持该方法：不打 RPC，也不留假卡', async () => {
    h.supports = vi.fn(() => false)
    const session = ref('s1')
    const runs = ref<OrchestrationRun[]>([memberRun('m1')])
    const live = useOrchestrationLiveness(session, runs)
    await flush()
    expect(h.call).not.toHaveBeenCalled()
    expect(live.cards.value).toEqual({})
  })

  it('运行中按固定间隔续拉；全部收口后停表', async () => {
    vi.useFakeTimers()
    h.call.mockResolvedValue({ ok: true, cards: [] })
    const session = ref('s1')
    const runs = ref<OrchestrationRun[]>([memberRun('m1')])
    useOrchestrationLiveness(session, runs)
    await vi.advanceTimersByTimeAsync(0)
    expect(h.call).toHaveBeenCalledTimes(1)

    await vi.advanceTimersByTimeAsync(5000)
    expect(h.call).toHaveBeenCalledTimes(2)

    runs.value = [memberRun('m1', 'completed')]
    await nextTick()
    await vi.advanceTimersByTimeAsync(15_000)
    expect(h.call).toHaveBeenCalledTimes(2)
  })
})
