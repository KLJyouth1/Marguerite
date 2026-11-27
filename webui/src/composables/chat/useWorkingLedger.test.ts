// 回合账本的取数契约：只在会话切换 / 回合收口 / 方法清单就绪三个时刻拉取，
// 过期响应与读取失败都不得污染当前快照。
// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, nextTick, ref, type EffectScope } from 'vue'

const rpcCall = vi.hoisted(() => vi.fn())
/**
 * 网关声明的方法表。真实 rpc store 的 `supportsMethod` 读的是 `methods` 这个 **ref**，
 * 所以可用性是响应式的；mock 必须同形状 —— 用普通函数会让 computed 永久缓存第一次
 * 结果，「hello 帧晚到」这类冷启动竞态就根本测不到。
 */
const declared = vi.hoisted(() => ({ ref: null as null | { value: string[] } }))

vi.mock('@/stores/rpc', async () => {
  const { ref } = await import('vue')
  declared.ref = ref(['harness.working_ledger'])
  return {
    useRpcStore: () => ({
      isConnected: true,
      supportsMethod: (method: string) => (declared.ref?.value ?? []).includes(method),
      call: rpcCall,
    }),
  }
})

import type { WorkingLedgerData, WorkingLedgerSnapshot } from './useWorkingLedger'
import { useWorkingLedger } from './useWorkingLedger'

/** 让一次 mockResolvedValue 的 await 链走完所需的微任务轮数。 */
const MICROTASK_ROUNDS = 6

const LEDGER: WorkingLedgerData = {
  passTier: 'loop',
  status: 'gate_passed',
  goal: '修复 src/lib.rs 的空指针',
  core: ['完成声明须有可核验证据'],
  verified: [],
  open: [],
  next: null,
  coverage: null,
}

/** 网关 `harness.working_ledger` 的「有账本」响应：`available` 是契约的一部分，不能省。 */
type LedgerResponse = WorkingLedgerSnapshot & { ok: boolean; available: boolean }

function available(session: string): LedgerResponse {
  return {
    ok: true,
    available: true,
    session,
    turnSeq: 7,
    atMs: 1,
    ledger: LEDGER,
    rendered: '工作账本',
  }
}

function missing(session: string): Record<string, unknown> {
  return { ok: true, available: false, session, reason: 'no_snapshot' }
}

async function flush(): Promise<void> {
  for (let round = 0; round < MICROTASK_ROUNDS; round += 1) await Promise.resolve()
  await nextTick()
}

let scope: EffectScope | null = null

async function setup(initialSession = 's1') {
  scope = effectScope()
  const sessionKey = ref(initialSession)
  const isStreaming = ref(false)
  const state = scope.run(() => useWorkingLedger(sessionKey, isStreaming))
  if (!state) throw new Error('effectScope 未运行')
  await flush()
  return { sessionKey, isStreaming, ledger: state.ledger }
}

beforeEach(() => {
  rpcCall.mockReset()
  declared.ref!.value = ['harness.working_ledger']
})

afterEach(() => {
  scope?.stop()
  scope = null
})

describe('useWorkingLedger', () => {
  it('loads once per session with the session key as the parameter', async () => {
    rpcCall.mockResolvedValue(available('s1'))
    const { ledger } = await setup('s1')

    expect(rpcCall).toHaveBeenCalledTimes(1)
    expect(rpcCall).toHaveBeenCalledWith('harness.working_ledger', { session: 's1' })
    expect(ledger.value?.session).toBe('s1')
    expect(ledger.value?.ledger.status).toBe('gate_passed')
  })

  it('clears the previous snapshot on session switch and loads the new one', async () => {
    let releaseSecond: (value: LedgerResponse) => void = () => {}
    const second = new Promise<LedgerResponse>(resolve => {
      releaseSecond = resolve
    })
    rpcCall.mockImplementation((_method: string, params: { session: string }) =>
      params.session === 's1' ? Promise.resolve(available('s1')) : second,
    )
    const { sessionKey, ledger } = await setup('s1')
    expect(ledger.value?.session).toBe('s1')

    sessionKey.value = 's2'
    await nextTick()
    // 新会话的响应还没回来：此刻不得残留旧会话的账本。
    expect(ledger.value).toBeNull()

    releaseSecond(available('s2'))
    await flush()
    expect(ledger.value?.session).toBe('s2')
  })

  it('reload only when a turn settles, not when it starts', async () => {
    rpcCall.mockResolvedValue(available('s1'))
    const { isStreaming } = await setup('s1')
    rpcCall.mockClear()

    isStreaming.value = true
    await flush()
    expect(rpcCall).not.toHaveBeenCalled()

    isStreaming.value = false
    await flush()
    expect(rpcCall).toHaveBeenCalledTimes(1)
  })

  it('turns a missing snapshot into null instead of fabricating a ledger', async () => {
    rpcCall.mockResolvedValue(available('s1'))
    const { isStreaming, ledger } = await setup('s1')
    expect(ledger.value).not.toBeNull()

    rpcCall.mockResolvedValue(missing('s1'))
    isStreaming.value = true
    await flush()
    isStreaming.value = false
    await flush()
    expect(ledger.value).toBeNull()
  })

  it('ignores a stale response that lands after the session switched', async () => {
    let releaseFirst: (value: LedgerResponse) => void = () => {}
    const first = new Promise<LedgerResponse>(resolve => {
      releaseFirst = resolve
    })
    rpcCall.mockImplementation((_method: string, params: { session: string }) =>
      params.session === 's1' ? first : Promise.resolve(available('s2')),
    )
    const { sessionKey, ledger } = await setup('s1')
    expect(ledger.value).toBeNull()

    sessionKey.value = 's2'
    await flush()
    expect(ledger.value?.session).toBe('s2')

    releaseFirst(available('s1'))
    await flush()
    expect(ledger.value?.session).toBe('s2')
  })

  it('keeps the last snapshot when a refresh fails', async () => {
    rpcCall.mockResolvedValue(available('s1'))
    const { isStreaming, ledger } = await setup('s1')

    rpcCall.mockRejectedValueOnce(new Error('gateway restarted'))
    isStreaming.value = true
    await flush()
    isStreaming.value = false
    await flush()
    expect(ledger.value?.session).toBe('s1')
  })

  it('does not call a kernel that does not declare the method', async () => {
    declared.ref!.value = []
    rpcCall.mockResolvedValue(available('s1'))
    const { ledger } = await setup('s1')

    expect(rpcCall).not.toHaveBeenCalled()
    expect(ledger.value).toBeNull()
  })

  it('pulls once the method list arrives after a cold start', async () => {
    declared.ref!.value = []
    rpcCall.mockResolvedValue(available('s1'))
    const { ledger } = await setup('s1')
    expect(rpcCall).not.toHaveBeenCalled()

    declared.ref!.value = ['harness.working_ledger']
    await flush()
    expect(rpcCall).toHaveBeenCalledTimes(1)
    expect(ledger.value?.session).toBe('s1')
  })
})
