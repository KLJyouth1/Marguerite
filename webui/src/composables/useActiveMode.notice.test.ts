// @vitest-environment happy-dom
//
// C7：别名类提示（`mode.switch` 回包 / `mode.changed` 事件）必须**看得见**，
// 而且必须与错误态分开：
//   * 提示不是失败 —— 切换成功也会出现提示，塞进错误行会让用户以为切挂了；
//   * 事件路径也要接 —— 只接回包路径时，别的客户端切换、或事件先到，这条提示就丢了。
import { createApp, nextTick, ref } from 'vue'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import i18n from '@/i18n'

const mocks = vi.hoisted(() => ({ rpcCall: vi.fn(), rpcOn: vi.fn() }))
vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({ call: mocks.rpcCall, on: mocks.rpcOn, isConnected: true }),
}))
vi.mock('vue-router', () => ({
  useRouter: () => ({ push: vi.fn() }),
}))

import ModeBadge from '@/components/ModeBadge.vue'
import {
  __resetOrchestrationRunsCache,
  useOrchestrationRuns,
} from '@/composables/chat/useOrchestrationRuns'
import { initActiveMode, switchActiveMode, switchNotice } from '@/composables/useActiveMode'
import { useActiveModeStore } from '@/stores/activeMode'

const pinia = createPinia()
setActivePinia(pinia)

const handlers: Record<string, (frame: unknown) => void> = {}

const ALIAS_NOTICE = {
  code: 'alias_deprecated',
  input: 'swarm',
  kind: 'bloom',
  message: '后端兜底句',
}

function mountBadge() {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(ModeBadge)
  app.use(pinia)
  app.use(i18n)
  app.mount(host)
  return { app, host }
}

beforeEach(() => {
  const store = useActiveModeStore()
  store.mode = { kind: 'agent', mode: 'agent' }
  store.switchError = null
  store.switchNotice = null
  store.switching = false
  __resetOrchestrationRunsCache()
  try { localStorage.clear() } catch { /* node 环境无 localStorage */ }
  mocks.rpcCall.mockReset().mockResolvedValue({ kind: 'agent', mode: 'agent' })
  mocks.rpcOn.mockReset().mockImplementation((event: string, cb: (frame: unknown) => void) => {
    handlers[event] = cb
    return () => {}
  })
  i18n.global.locale.value = 'en'
})

describe('别名提示（mode.switch / mode.changed）', () => {
  it('回包带 notice → store 有值，顶栏出现 role="status" 独立行而非错误行', async () => {
    mocks.rpcCall.mockResolvedValueOnce({ kind: 'bloom', mode: 'bloom', notice: ALIAS_NOTICE })

    await switchActiveMode('bloom')
    expect(switchNotice.value?.code).toBe('alias_deprecated')

    const { app, host } = mountBadge()
    await nextTick()
    const line = host.querySelector('[data-testid="mode-notice"]')
    expect(line).toBeTruthy()
    expect(line?.getAttribute('role')).toBe('status')
    // 键已加 → 走六语言文案（英文界面不得出现中文）
    expect(line?.textContent).toContain('Alias swarm maps to bloom')
    // 提示 ≠ 失败
    expect(host.querySelector('.mode-badge__error')).toBeNull()
    app.unmount()
  })

  it('没有 notice → 不出现空行；一次成功但不带提示的切换会清掉上一条', async () => {
    mocks.rpcCall.mockResolvedValueOnce({ kind: 'bloom', mode: 'bloom', notice: ALIAS_NOTICE })
    await switchActiveMode('bloom')
    expect(switchNotice.value).not.toBeNull()

    mocks.rpcCall.mockResolvedValueOnce({ kind: 'agent', mode: 'agent' })
    await switchActiveMode('agent')
    expect(switchNotice.value).toBeNull()

    const { app, host } = mountBadge()
    await nextTick()
    expect(host.querySelector('[data-testid="mode-notice"]')).toBeNull()
    app.unmount()
  })

  it('失败时不留陈旧提示（提示行不能被上一次成功的告知占着）', async () => {
    const store = useActiveModeStore()
    store.switchNotice = ALIAS_NOTICE
    mocks.rpcCall.mockRejectedValueOnce(new Error('INVALID_REQUEST: nope'))

    await switchActiveMode('bad')
    expect(switchNotice.value).toBeNull()
    expect(store.switchError).toContain('nope')
  })

  it('事件路径也接 notice（只接回包会丢另一客户端/事件先到的提示）', async () => {
    initActiveMode()
    const handler = handlers['session.event.mode.changed']
    expect(handler).toBeTruthy()

    handler({ payload: { to: 'bloom', from: 'agent', notice: ALIAS_NOTICE } })
    await nextTick()
    expect(switchNotice.value?.code).toBe('alias_deprecated')

    const { app, host } = mountBadge()
    await nextTick()
    expect(host.querySelector('[data-testid="mode-notice"]')?.textContent).toContain('Alias swarm maps to bloom')
    app.unmount()
  })

  it('未知码 + 后端 message → 显示兜底句，不空白', async () => {
    mocks.rpcCall.mockResolvedValueOnce({
      kind: 'bloom',
      mode: 'bloom',
      notice: { code: 'future_notice', message: 'Fresh notice from the gateway.' },
    })
    await switchActiveMode('bloom')

    const { app, host } = mountBadge()
    await nextTick()
    expect(host.querySelector('[data-testid="mode-notice"]')?.textContent).toContain(
      'Fresh notice from the gateway.',
    )
    app.unmount()
  })
})

/**
 * 对称断言（用户点名）：两个 carrier 不许串台。
 *
 * `run_started.notice` 属于运行卡那一条线，`mode.switch` / `mode.changed` 的
 * `notice` 属于顶栏徽标那条线。它们的 code 空间将来可能重叠（`cost_gate` 这种
 * 运行期提示一旦被顶栏当成别名提示渲染，用户会以为「模式切坏了」）。所以这里
 * 反向锁一次：编排帧里的 notice 消费后，徽标那行必须仍然不存在。
 */
describe('两个 carrier 不串台', () => {
  it('run_started.notice 存在时，徽标那行不该被点亮', async () => {
    const sessionKey = ref('agent:main:webchat:test')
    const model = useOrchestrationRuns(sessionKey)
    model.handleFrame({
      payload: {
        kind: 'orchestration',
        phase: 'run_started',
        runId: 'orch-sym',
        form: 'swarm',
        goal: '做一份 PPT',
        memberEstimate: 3,
        notice: {
          code: 'cost_gate',
          params: { reason: 'cost_above_cap', roles: 3, members: 5, estimate: null },
        },
      },
      meta: { session: 'agent:main:webchat:test' },
    })
    await nextTick()

    // 编排侧拿到了这条 notice …
    expect(model.runs.value[0].notice?.code).toBe('cost_gate')
    // … 但顶栏那条线一个字都没动。
    expect(switchNotice.value).toBeNull()
    const { app, host } = mountBadge()
    await nextTick()
    expect(host.querySelector('[data-testid="mode-notice"]')).toBeNull()
    expect(host.querySelector('.mode-badge__error')).toBeNull()
    app.unmount()
  })
})
