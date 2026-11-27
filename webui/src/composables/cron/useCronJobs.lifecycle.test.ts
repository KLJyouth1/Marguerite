// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, defineComponent, h, KeepAlive, nextTick, type App } from 'vue'

const rpcCall = vi.hoisted(() =>
  vi.fn(
    async (_method: string, _params?: Record<string, unknown>): Promise<Record<string, unknown>> => ({
      jobs: [],
    }),
  ),
)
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

/** 挂载一次组合式函数，拿到 `runJob` 等操作入口。 */
function mountCronJobs() {
  const host = document.createElement('div')
  document.body.appendChild(host)
  let api: ReturnType<typeof useCronJobs> | null = null
  const CronHost = defineComponent({
    setup() {
      api = useCronJobs()
      return () => h('div')
    },
  })
  app = createApp(CronHost)
  app.mount(host)
  return api!
}

describe('useCronJobs runJob honesty', () => {
  /** 后端显式失败（Rust 网关错误是 `{code,message}` 对象）必须显示真实原因。 */
  it('shows the gateway error object instead of claiming the job was triggered', async () => {
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'cron.run') {
        return { ok: false, error: { code: 'cron.not_found', message: 'reminder rem_x does not exist' } }
      }
      return { jobs: [] }
    })
    const api = mountCronJobs()

    await api.runJob('rem_x')

    expect(pushToast).toHaveBeenCalledTimes(1)
    const [message, options] = pushToast.mock.calls[0]
    expect(String(message)).toContain('reminder rem_x does not exist')
    expect(String(message)).not.toContain('triggered')
    expect(options).toEqual({ tone: 'danger' })
  })

  /** `ok:true` 但没有任何执行回执（旧 Rust 的 `{ok:true,triggered:[]}`）不得说「已触发」。 */
  it('refuses to announce success when the gateway returns no run receipt', async () => {
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'cron.run') return { ok: true, triggered: [] }
      return { jobs: [] }
    })
    const api = mountCronJobs()

    await api.runJob('rem_x')

    expect(pushToast).toHaveBeenCalledTimes(1)
    const [message, options] = pushToast.mock.calls[0]
    expect(String(message)).not.toContain('Job triggered')
    expect(options).toEqual({ tone: 'danger' })
  })

  /** 真触发（拿到 runId）才说「已触发」。 */
  it('announces a real trigger when the gateway returns a runId', async () => {
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'cron.run') return { ok: true, runId: 'rem_x@manual@1', delivered: true }
      return { jobs: [] }
    })
    const api = mountCronJobs()

    await api.runJob('rem_x')

    expect(pushToast).toHaveBeenCalledTimes(1)
    const [message, options] = pushToast.mock.calls[0]
    expect(String(message)).toContain('triggered')
    expect(options).toEqual({ tone: 'ok' })
  })
})

/** 暂停 / 恢复同样不能只凭「调用没抛异常」就宣布成功。 */
describe('useCronJobs toggleJob honesty', () => {
  it('shows the gateway error instead of claiming the job was paused', async () => {
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'cron.update') {
        return { ok: false, error: { code: 'cron.cancel_failed', message: 'db write failed' } }
      }
      return { jobs: [] }
    })
    const api = mountCronJobs()

    await api.toggleJob({ id: 'rem_x', enabled: true })

    expect(pushToast).toHaveBeenCalledTimes(1)
    const [message, options] = pushToast.mock.calls[0]
    expect(String(message)).toContain('db write failed')
    expect(options).toEqual({ tone: 'danger' })
  })

  /** 网关按声明的 `agentId` 校验归属，不带条目归属时 bot 所属提醒将无法暂停。 */
  it('declares the job owner so bot-owned reminders stay manageable', async () => {
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'cron.update') return { ok: true, enabled: false }
      return { jobs: [] }
    })
    const api = mountCronJobs()

    await api.toggleJob({ id: 'rem_x', enabled: true, agentId: 'bot-a' })

    const updateCall = rpcCall.mock.calls.find(([method]) => method === 'cron.update')
    expect(updateCall?.[1]).toEqual({ id: 'rem_x', enabled: false, agentId: 'bot-a' })
  })
})

/** 删除此前无条件弹「已删除」：`cron.remove` 现在会回归属冲突 / 不存在等错误码。 */
describe('useCronJobs removeJob honesty', () => {
  it('shows the gateway error instead of claiming the job was deleted', async () => {
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'cron.remove') {
        return { ok: false, error: { code: 'cron.agent_scope_conflict', message: '该提醒归属其他 bot' } }
      }
      return { jobs: [] }
    })
    const api = mountCronJobs()

    await api.removeJob('rem_x')

    expect(pushToast).toHaveBeenCalledTimes(1)
    const [message, options] = pushToast.mock.calls[0]
    expect(String(message)).toContain('该提醒归属其他 bot')
    expect(String(message)).not.toContain('Job deleted')
    expect(options).toEqual({ tone: 'danger' })
  })
})
