import { effectScope, nextTick, type EffectScope } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'

const rpc = vi.hoisted(() => ({
  calls: [] as Array<{ method: string; params?: Record<string, unknown> }>,
  sendResolvers: [] as Array<() => void>,
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    isConnected: true,
    on: () => () => undefined,
    call: (method: string, params?: Record<string, unknown>) => {
      rpc.calls.push({ method, params })
      if (method === 'sessions.list') {
        return Promise.resolve({ sessions: [{ key: 'session-a' }] })
      }
      if (method === 'chat.send') {
        return new Promise(resolve => {
          rpc.sendResolvers.push(() => resolve({ message_id: `m-${rpc.sendResolvers.length}` }))
        })
      }
      return Promise.resolve({})
    },
  }),
}))

import { useWorld3dBridge } from './useWorld3dBridge'

let scope: EffectScope | null = null

function makeBridge() {
  scope = effectScope()
  return scope.run(() => useWorld3dBridge())!
}

function pickup(name: string) {
  return { kind: 'code_crystal' as const, interaction: 'analyze' as const, name }
}

async function flushMicrotasks() {
  for (let index = 0; index < 5; index += 1) {
    await Promise.resolve()
    await nextTick()
  }
}

afterEach(() => {
  rpc.sendResolvers.splice(0).forEach(resolve => resolve())
  scope?.stop()
  scope = null
  rpc.calls.length = 0
})

describe('useWorld3dBridge dispatch', () => {
  it('未显式给会话键时通过 sessions.list 解析并真实发送', async () => {
    const bridge = makeBridge()
    bridge.dispatchPickup(pickup('main.ts'), 'efficient')
    await vi.waitFor(() => {
      expect(rpc.calls.some(call => call.method === 'chat.send')).toBe(true)
    })
    rpc.sendResolvers[0]?.()
    await bridge.flush()

    expect(rpc.calls.some(call => call.method === 'sessions.list')).toBe(true)
    expect(rpc.calls.some(call => call.method === 'session.list')).toBe(false)
    expect(bridge.sessionKey.value).toBe('session-a')
    expect(bridge.deliveredCount.value).toBe(1)
    expect(bridge.outbox.value).toEqual([])
  })

  it('并发拾取按队列顺序发送，前一条未完成时不偷跑后一条', async () => {
    const bridge = makeBridge()
    bridge.dispatchPickup(pickup('first.ts'), 'efficient')
    await vi.waitFor(() => {
      expect(rpc.calls.filter(call => call.method === 'chat.send')).toHaveLength(1)
    })
    bridge.dispatchPickup(pickup('second.ts'), 'efficient')
    await flushMicrotasks()

    expect(rpc.calls.filter(call => call.method === 'chat.send')).toHaveLength(1)
    rpc.sendResolvers[0]?.()
    await vi.waitFor(() => {
      expect(rpc.calls.filter(call => call.method === 'chat.send')).toHaveLength(2)
    })
    const sends = rpc.calls.filter(call => call.method === 'chat.send')
    expect(String(sends[0].params?.message)).toContain('first.ts')
    expect(String(sends[1].params?.message)).toContain('second.ts')
    rpc.sendResolvers[1]?.()
    await bridge.flush()
    expect(bridge.outbox.value).toEqual([])
  })
})
