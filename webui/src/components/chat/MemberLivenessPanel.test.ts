// @vitest-environment happy-dom
//
// 成员活性与恢复面板（REQ-RUN-03 / REQ-RUN-04 / REQ-NAV-06）。
//
// 这组用例锁的是三件会被「顺手写错」的事：
//   1. 字段缺失一律「—」——不许拿本地时差补算出一个还在涨的数字；
//   2. 终止按钮只在卡片真的给出 `terminate` 且未终态时出现（没有真实行为的按钮不许出现）；
//   3. 写操作走 `{ queue: false }`（自动重放会对同一 run 重复执行控制动作），失败如实显示。
import { createApp, defineComponent, h as vueH, nextTick, type App } from 'vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'

const h = vi.hoisted(() => ({
  call: null as unknown as ReturnType<typeof vi.fn>,
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({ call: h.call }),
}))

import MemberLivenessPanel from './MemberLivenessPanel.vue'

let app: App<Element> | null = null
const flush = () => new Promise(resolve => setTimeout(resolve, 0))

function install(handlers: Record<string, (params: unknown, options: unknown) => unknown>) {
  h.call.mockImplementation(async (method: string, params: unknown, options: unknown) => {
    const handler = handlers[method]
    if (!handler) throw new Error(`unexpected method: ${method}`)
    return handler(params, options)
  })
}

async function mount(runId = 'run-1'): Promise<HTMLElement> {
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp({
    render: () => vueH(MemberLivenessPanel, { runId }),
  })
  app.component('RouterLink', defineComponent({
    name: 'RouterLinkStub',
    setup(_, { slots }) {
      return () => vueH('a', { 'data-router-link': 'true' }, slots.default?.())
    },
  }))
  app.use(i18n)
  app.mount(el)
  await nextTick()
  await flush()
  return el
}

function factValue(el: HTMLElement, label: string): string {
  const row = [...el.querySelectorAll('.orch-live__fact')]
    .find(node => node.querySelector('dt')?.textContent?.trim() === label)
  return row?.querySelector('dd')?.textContent?.trim() ?? ''
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  document.body.innerHTML = ''
  h.call = vi.fn()
})

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.clearAllMocks()
})

describe('MemberLivenessPanel —— 活性字段与恢复动作', () => {
  it('按需拉取 run.liveness.get，不因挂载打任何写操作', async () => {
    install({
      'run.liveness.get': () => ({ ok: true, card: { runId: 'run-1' } }),
    })
    await mount()

    expect(h.call).toHaveBeenCalledTimes(1)
    expect(h.call.mock.calls[0][0]).toBe('run.liveness.get')
    expect(h.call.mock.calls[0][1]).toEqual({ runId: 'run-1' })
  })

  it('字段缺失一律显示「—」，不补算', async () => {
    install({
      'run.liveness.get': () => ({ ok: true, card: { runId: 'run-1' } }),
    })
    const el = await mount()

    const t = (key: string) => i18n.global.t(key)
    expect(factValue(el, t('chat.orchestration.liveness.startedAt'))).toBe('—')
    expect(factValue(el, t('chat.orchestration.liveness.lastHeartbeat'))).toBe('—')
    expect(factValue(el, t('chat.orchestration.liveness.silence'))).toBe('—')
    expect(factValue(el, t('chat.orchestration.liveness.threshold'))).toBe('—')
    expect(factValue(el, t('chat.orchestration.liveness.steps'))).toBe('—')
    expect(factValue(el, t('chat.orchestration.liveness.verdict'))).toBe('—')
    expect(factValue(el, t('chat.orchestration.liveness.evidence'))).toBe('—')
  })

  it('真实字段如实显示：心跳 / 静默 / 阈值 / 步骤 / 判定依据', async () => {
    install({
      'run.liveness.get': () => ({
        ok: true,
        card: {
          runId: 'run-1',
          state: 'stalled',
          isTerminal: false,
          heartbeatAgeSeconds: 95.4,
          silenceSeconds: 120,
          thresholdMs: 90_000,
          step: 3,
          stepsTotal: 8,
          verdict: 'stalled',
          evidenceSummary: ['no file writes', 'no tool calls'],
          stallCode: 'RUN_STALLED',
          stallReason: 'No heartbeat for 95s (threshold 90s)',
          actions: ['terminate'],
        },
      }),
    })
    const el = await mount()

    const t = (key: string) => i18n.global.t(key)
    expect(factValue(el, t('chat.orchestration.liveness.lastHeartbeat'))).toBe('95s')
    expect(factValue(el, t('chat.orchestration.liveness.silence'))).toBe('120s')
    expect(factValue(el, t('chat.orchestration.liveness.threshold'))).toBe('90s')
    expect(factValue(el, t('chat.orchestration.liveness.steps'))).toBe('3/8')
    expect(factValue(el, t('chat.orchestration.liveness.verdict'))).toBe('stalled')
    expect(factValue(el, t('chat.orchestration.liveness.evidence')))
      .toBe('no file writes · no tool calls')
    // 判定依据（REQ-RUN-03）：阈值与无心跳时长必须能被读到，原始码只进 title。
    const stall = el.querySelector('.orch-live__stall')
    expect(stall?.textContent).toContain('No heartbeat for 95s')
    expect(stall?.getAttribute('title')).toBe('RUN_STALLED')
  })

  it('卡片没给 terminate（或已终态）时不出现终止按钮', async () => {
    install({
      'run.liveness.get': () => ({
        ok: true,
        card: { runId: 'run-1', isTerminal: false, actions: ['retry', 'viewTranscript'] },
      }),
    })
    const noAction = await mount()
    expect(noAction.querySelector('.orch-live__btn')).toBeNull()
    // 诊断入口仍然存在（它是真实目的地）
    expect(noAction.querySelector('[data-router-link="true"]')).not.toBeNull()
    app?.unmount()

    install({
      'run.liveness.get': () => ({
        ok: true,
        card: { runId: 'run-1', isTerminal: true, actions: ['terminate'] },
      }),
    })
    const terminal = await mount()
    expect(terminal.querySelector('.orch-live__btn')).toBeNull()
  })

  it('终止走 run.control 且 queue:false，成功后重拉卡片', async () => {
    let terminated = false
    install({
      'run.liveness.get': () => ({
        ok: true,
        card: {
          runId: 'run-1',
          isTerminal: terminated,
          actions: ['terminate'],
          verdict: terminated ? 'cancelled' : 'running',
        },
      }),
      'run.control': (params, options) => {
        expect(params).toEqual({ runId: 'run-1', action: 'terminate', actor: 'webui' })
        // 写操作绝不进断线 outbox：重放会对同一 run 重复执行控制动作。
        expect(options).toEqual({ queue: false })
        terminated = true
        return { ok: true }
      },
    })
    const el = await mount()

    el.querySelector<HTMLButtonElement>('.orch-live__btn')?.click()
    await flush()

    expect(h.call.mock.calls.map(call => call[0])).toEqual(['run.liveness.get', 'run.control', 'run.liveness.get'])
    expect(el.textContent).toContain(i18n.global.t('chat.orchestration.liveness.terminated'))
    // 终止后卡片已终态，按钮随之消失（不留一个点了没反应的按钮）。
    expect(el.querySelector('.orch-live__btn')).toBeNull()
  })

  it('业务拒绝（ok:false）如实显示原因，不画成空卡片', async () => {
    install({
      'run.liveness.get': () => ({ ok: false, code: 'RUN_NOT_FOUND', message: 'no such run' }),
    })
    const el = await mount()

    const error = el.querySelector('.orch-live__error')
    expect(error?.textContent).toContain('no such run')
    expect(el.querySelector('.orch-live__facts')).toBeNull()
  })

  it('终止失败如实显示原因，且不谎报「已终止」', async () => {
    install({
      'run.liveness.get': () => ({
        ok: true,
        card: { runId: 'run-1', isTerminal: false, actions: ['terminate'] },
      }),
      'run.control': () => ({ ok: false, code: 'NOT_ALLOWED', message: 'run already finished' }),
    })
    const el = await mount()

    el.querySelector<HTMLButtonElement>('.orch-live__btn')?.click()
    await flush()

    expect(el.textContent).toContain('run already finished')
    expect(el.textContent).not.toContain(i18n.global.t('chat.orchestration.liveness.terminated'))
  })

  it('没有卡片时如实说明不可用，而不是渲染一排「—」', async () => {
    install({
      'run.liveness.get': () => ({ ok: true }),
    })
    const el = await mount()

    expect(el.querySelector('.orch-live__facts')).toBeNull()
    expect(el.querySelector('.orch-live__error')?.textContent).toContain('no card')
  })
})
