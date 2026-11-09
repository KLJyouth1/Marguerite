import { beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, ref } from 'vue'

const rpcCall = vi.hoisted(() => vi.fn())
const pushToast = vi.hoisted(() => vi.fn())

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({ call: rpcCall }),
}))
vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast }),
}))

import { useCronRuns } from './useCronRuns'

function deferred<T>() {
  let resolve!: (value: T) => void
  const promise = new Promise<T>((done) => { resolve = done })
  return { promise, resolve }
}

beforeEach(() => {
  rpcCall.mockReset()
  pushToast.mockClear()
})

describe('useCronRuns', () => {
  it('drops an older response after the selected job changes', async () => {
    const first = deferred<Record<string, unknown>>()
    const second = deferred<Record<string, unknown>>()
    rpcCall.mockImplementation((_method: string, params?: Record<string, unknown>) => (
      params?.id === 'first' ? first.promise : second.promise
    ))
    const scope = effectScope()
    const selectedId = ref<string | null>('first')
    const api = scope.run(() => useCronRuns(selectedId))!

    const firstLoad = api.loadRuns('first')
    selectedId.value = 'second'
    const secondLoad = api.loadRuns('second')
    second.resolve({ runs: [{ started_at: 'new', status: 'ok' }] })
    await secondLoad
    first.resolve({ runs: [{ started_at: 'old', status: 'ok' }] })
    await firstLoad

    expect(api.runs.value[0]?.started_at).toBe('new')
    expect(api.runsLoading.value).toBe(false)
    scope.stop()
  })

  it('surfaces a history load failure instead of presenting it as an empty history', async () => {
    rpcCall.mockRejectedValue(new Error('history unavailable'))
    const scope = effectScope()
    const selectedId = ref<string | null>('first')
    const api = scope.run(() => useCronRuns(selectedId))!

    await api.loadRuns('first')

    expect(api.runs.value).toEqual([])
    expect(api.runsError.value).toBe('history unavailable')
    expect(api.runsLoading.value).toBe(false)
    expect(pushToast).toHaveBeenCalledWith(
      expect.stringContaining('history unavailable'),
      { tone: 'danger' },
    )
    scope.stop()
  })
})
