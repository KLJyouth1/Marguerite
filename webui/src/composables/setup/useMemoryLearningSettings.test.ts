import { beforeEach, describe, expect, it, vi } from 'vitest'

const rpcCall = vi.fn()
const waitForConnection = vi.fn().mockResolvedValue(undefined)
const pushToast = vi.fn()

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({ call: rpcCall, waitForConnection }),
}))
vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast }),
}))

import { useMemoryLearningSettings } from './useMemoryLearningSettings'

describe('useMemoryLearningSettings', () => {
  beforeEach(() => {
    rpcCall.mockReset()
    pushToast.mockClear()
  })

  it('loads toggle state from config.get', async () => {
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'config.get') {
        return {
          memory: { dream: { enabled: true, auto_schedule: true } },
          squilla_router: { self_learning: { enabled: false } },
        }
      }
      return {}
    })
    const ml = useMemoryLearningSettings()
    await ml.load()

    expect(ml.dreamEnabled.value).toBe(true)
    expect(ml.selfLearningEnabled.value).toBe(false)
    expect(ml.trainingPaused.value).toBe(false)
  })

  it('surfaces a config read failure instead of presenting learning as knowingly off', async () => {
    rpcCall.mockRejectedValue(new Error('config read blocked'))
    const ml = useMemoryLearningSettings()

    await ml.load()

    expect(ml.loadError.value).toBe('config read blocked')
    expect(ml.loaded.value).toBe(false)
    expect(pushToast).toHaveBeenCalledWith('config read blocked', { tone: 'danger' })
  })

  it('mirrors the backend dream linkage when enabling self-learning', async () => {
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'config.patch.safe') {
        return {
          linked: ['memory.dream.enabled', 'memory.dream.auto_schedule'],
          linkedLive: true,
        }
      }
      if (method === 'router.selflearning.status') return { enabled: true }
      return {}
    })
    const ml = useMemoryLearningSettings()

    const ok = await ml.setSelfLearning(true)

    expect(ok).toBe(true)
    expect(rpcCall).toHaveBeenCalledWith('config.patch.safe', {
      patches: { 'squilla_router.self_learning.enabled': true },
    })
    expect(ml.selfLearningEnabled.value).toBe(true)
    expect(ml.dreamEnabled.value).toBe(true)
    expect(ml.dreamAutoSchedule.value).toBe(true)
    expect(ml.dreamLinkedOn.value).toBe(true)
    expect(ml.restartRequired.value).toBe(false)
  })

  it('flags restartRequired when the linkage could not hot-apply', async () => {
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'config.patch.safe') {
        return { linked: ['memory.dream.enabled'], linkedLive: false, restartRequired: true }
      }
      if (method === 'router.selflearning.status') return { enabled: true }
      return {}
    })
    const ml = useMemoryLearningSettings()

    await ml.setSelfLearning(true)

    expect(ml.restartRequired.value).toBe(true)
  })

  it('turning dream off alone pauses training but leaves self-learning on', async () => {
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'config.get') {
        return {
          memory: { dream: { enabled: true, auto_schedule: true } },
          squilla_router: { self_learning: { enabled: true } },
        }
      }
      if (method === 'router.selflearning.status') return { enabled: true }
      return {}
    })
    const ml = useMemoryLearningSettings()
    await ml.load()

    await ml.setDream(false)

    expect(rpcCall).toHaveBeenCalledWith('config.patch.safe', {
      patches: { 'memory.dream.enabled': false, 'memory.dream.auto_schedule': false },
    })
    expect(ml.selfLearningEnabled.value).toBe(true)
    expect(ml.trainingPaused.value).toBe(true)
  })

  it('rolls the toggle back when the patch fails', async () => {
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'config.patch.safe') throw new Error('denied')
      return {}
    })
    const ml = useMemoryLearningSettings()

    const ok = await ml.setSelfLearning(true)

    expect(ok).toBe(false)
    expect(ml.selfLearningEnabled.value).toBe(false)
  })

  it('treats a resolved ok:false patch as failure and surfaces the backend reason', async () => {
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'config.patch.safe') return { ok: false, error: 'dream disk blocked' }
      return {}
    })
    const ml = useMemoryLearningSettings()

    const ok = await ml.setSelfLearning(true)

    expect(ok).toBe(false)
    expect(ml.selfLearningEnabled.value).toBe(false)
    expect(ml.dreamEnabled.value).toBe(false)
    expect(pushToast).toHaveBeenCalledWith('Save failed: dream disk blocked', { tone: 'danger' })
  })

  it('does not let a slow initial config.get revert a user toggle', async () => {
    // Reproduces the auto-close bug: load()'s config.get is still in flight
    // when the user flips the switch. The stale (pre-toggle) read must be
    // discarded, not applied over the optimistic value.
    let releaseGet!: (value: unknown) => void
    const getPending = new Promise((resolve) => { releaseGet = resolve })
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'config.get') return getPending
      if (method === 'config.patch.safe') {
        // Release the pending read only AFTER the patch resolves, simulating
        // a slow initial load that lands after the user toggled.
        releaseGet({
          memory: { dream: { enabled: false, auto_schedule: false } },
          squilla_router: { self_learning: { enabled: false } },
        })
        return {
          linked: ['memory.dream.enabled', 'memory.dream.auto_schedule'],
          linkedLive: true,
        }
      }
      if (method === 'router.selflearning.status') return { enabled: true }
      return {}
    })

    const ml = useMemoryLearningSettings()
    const loadDone = ml.load() // config.get stays pending
    const ok = await ml.setSelfLearning(true) // optimistic + patch releases the read
    await loadDone

    expect(ok).toBe(true)
    expect(ml.selfLearningEnabled.value).toBe(true) // must NOT be reverted
    expect(ml.dreamEnabled.value).toBe(true)
  })
})
