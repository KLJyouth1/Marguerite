// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, defineComponent, h, KeepAlive, nextTick, type App } from 'vue'

const rpcCall = vi.hoisted(() => vi.fn(async (_method: string) => ({ jobs: [] })))
const pushToast = vi.hoisted(() => vi.fn())

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    isConnected: true,
    call: rpcCall,
    waitForConnection: vi.fn(async () => undefined),
    on: () => () => undefined,
  }),
}))
vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast }),
}))

import { useCronJobs } from './useCronJobs'

let app: App | null = null

beforeEach(() => {
  rpcCall.mockClear()
  pushToast.mockClear()
  document.body.innerHTML = ''
})

afterEach(() => {
  app?.unmount()
  app = null
})

describe('useCronJobs first activation', () => {
  it('issues cron.list only once on first paint', async () => {
    const host = document.createElement('div')
    document.body.appendChild(host)
    const CronHost = defineComponent({
      setup() {
        useCronJobs()
        return () => h('div')
      },
    })
    app = createApp(defineComponent({
      setup() {
        return () => h(KeepAlive, () => h(CronHost))
      },
    }))
    app.mount(host)

    await nextTick()
    for (let index = 0; index < 6; index += 1) await Promise.resolve()

    expect(rpcCall.mock.calls.filter(([method]) => method === 'cron.list')).toHaveLength(1)
  })
})
