// Guard for the two orthogonal `mode.switch` axes.
//
// `switchUserMode` sends `{ userMode }` (3×3 grid slot, gateway derives the
// runtime kind) and `switchActiveMode` sends `{ kind }` (legacy execution tier).
// They hit the same RPC with different payload shapes on purpose. This test
// pins the shape of both so a future "cleanup" cannot merge them into one
// parameter (which would silently switch the wrong axis).
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'

const rpcCall = vi.fn()
vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({ call: rpcCall }),
}))

import { switchActiveMode, switchUserMode } from '@/composables/useActiveMode'
import { useActiveModeStore } from '@/stores/activeMode'

const pinia = createPinia()
setActivePinia(pinia)

beforeEach(() => {
  const store = useActiveModeStore()
  store.switching = false
  store.switchError = null
  rpcCall.mockReset()
  rpcCall.mockResolvedValue({
    kind: 'bloom',
    mode: 'bloom',
    userMode: 'standard_doit',
  })
})

function payloadOfLastCall(): Record<string, unknown> {
  const call = rpcCall.mock.calls[rpcCall.mock.calls.length - 1]
  expect(call?.[0]).toBe('mode.switch')
  return call?.[1] as Record<string, unknown>
}

describe('mode.switch payload — one axis per call', () => {
  it('sends only { userMode } for the 3×3 grid axis', async () => {
    await switchUserMode('standard_doit')

    const payload = payloadOfLastCall()
    expect(payload).toEqual({ userMode: 'standard_doit' })
    expect(Object.keys(payload)).toEqual(['userMode'])
    expect('kind' in payload).toBe(false)
  })

  it('sends only { kind } for the runtime-kind axis', async () => {
    await switchActiveMode('bloom')

    const payload = payloadOfLastCall()
    expect(payload).toEqual({ kind: 'bloom' })
    expect(Object.keys(payload)).toEqual(['kind'])
    expect('userMode' in payload).toBe(false)
  })

  it('never blends the two axes into one payload', async () => {
    await switchUserMode('extreme_doit')
    const userModePayload = payloadOfLastCall()

    await switchActiveMode('omni-transcend')
    const kindPayload = payloadOfLastCall()

    expect(Object.keys(userModePayload)).toHaveLength(1)
    expect(Object.keys(kindPayload)).toHaveLength(1)
    expect(userModePayload).not.toEqual(kindPayload)
  })
})
