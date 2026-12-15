// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'

const invoke = vi.fn()
const getTauriInvoke = vi.fn<() => typeof invoke | undefined>(() => invoke)
const routerPush = vi.fn()
const router = { push: routerPush } as never
const pushToast = vi.fn()

vi.mock('@/utils/tauriBridge', () => ({
  getTauriInvoke: () => getTauriInvoke(),
}))
vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast }),
}))

import { handleCompanionNavigate } from './companionNavigation'

afterEach(() => {
  invoke.mockReset()
  getTauriInvoke.mockClear()
  routerPush.mockReset()
  pushToast.mockReset()
})

describe('handleCompanionNavigate', () => {
  it('opens the Tauri Mallow window without pushing the shellless main-window route', async () => {
    invoke.mockResolvedValue({ created: true, visible: true, label: 'mallow-pet' })
    await handleCompanionNavigate('/mallow-pet', router)

    expect(invoke).toHaveBeenCalledTimes(1)
    expect(invoke).toHaveBeenCalledWith('mallow_pet_show')
    expect(routerPush).not.toHaveBeenCalled()
    expect(pushToast).not.toHaveBeenCalled()
  })

  it('uses the normal /pet page in a web shell without a Tauri bridge', async () => {
    getTauriInvoke.mockReturnValueOnce(undefined)
    await handleCompanionNavigate('/mallow-pet', router)

    expect(invoke).not.toHaveBeenCalled()
    expect(routerPush).toHaveBeenCalledWith('/pet')
    expect(pushToast).not.toHaveBeenCalled()
  })

  it('surfaces Mallow window failures and does not pretend navigation succeeded', async () => {
    invoke.mockRejectedValue(new Error('native window unavailable'))
    await handleCompanionNavigate('/mallow-pet', router)

    expect(invoke).toHaveBeenCalledWith('mallow_pet_show')
    expect(routerPush).not.toHaveBeenCalled()
    expect(pushToast).toHaveBeenCalledTimes(1)
    expect(pushToast.mock.calls[0][1]).toMatchObject({ tone: 'danger' })
    expect(String(pushToast.mock.calls[0][0])).toContain('native window unavailable')
  })

  it('keeps ordinary companion quick links on router.push', async () => {
    await handleCompanionNavigate('/task', router)
    expect(routerPush).toHaveBeenCalledWith('/task')
    expect(invoke).not.toHaveBeenCalled()
  })
})
