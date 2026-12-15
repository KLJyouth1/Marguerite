// @vitest-environment happy-dom
//
// 回执的两个诚实性缺口（R6 / REQ-CHAT-05 §5.2.3）：
//   1. 回合已终态、证据还在路上 → 必须显示「等待证据核验」，既不能画成
//      「回执不可用」（谎报失败），也不能先全绿再改回；
//   2. 展开区必须写明外部副作用的三态：已上报为空 / 未上报 / 报了但没逐条回执。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { createPinia } from 'pinia'
import i18n from '@/i18n'
import DeliveryReceiptCard from './DeliveryReceiptCard.vue'

const rpc = vi.hoisted(() => ({
  isConnected: true,
  call: vi.fn(),
  waitForConnection: vi.fn(async () => true),
}))

vi.mock('@/stores/rpc', () => ({ useRpcStore: () => rpc }))

const apps: App[] = []

function goodReceipt(overrides: Record<string, unknown> = {}) {
  return {
    ok: true,
    delivery: { status: 'delivered', reasons: [] },
    terminalStatus: 'verified',
    artifacts: [{
      id: 'a1', name: 'good.txt', path: 'D:/ws/good.txt', kind: 'delivered', size: 4, ts: 1,
      present: true, actualSize: 4, validationError: null,
      registeredSha256: 'abc', actualSha256: 'abc', hashMatches: true,
    }],
    verification: {
      status: 'passed',
      checks: [{ tool: 'shell_exec', command: 'npm run typecheck', ok: true, exitCode: 0, elapsedMs: 5 }],
    },
    acceptance: null,
    unattested: [],
    externalEffects: [],
    ...overrides,
  }
}

async function mountReceipt(payload: unknown, opts: { open?: boolean } = {}) {
  rpc.call.mockImplementation(async (method: string) => {
    if (method === 'task.receipt') return payload
    if (method === 'workspace.file_changes.list') return { items: [] }
    return { ok: true }
  })
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(DeliveryReceiptCard, { sessionKey: 'session-a', since: 1, until: 2 })
  app.use(i18n)
  app.use(createPinia())
  app.mount(host)
  apps.push(app)
  await nextTick()
  await new Promise(resolve => setTimeout(resolve, 0))
  await nextTick()
  if (opts.open) {
    host.querySelector<HTMLButtonElement>('.receipt__head')?.click()
    await nextTick()
  }
  return host
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  rpc.isConnected = true
  rpc.call.mockReset()
})

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

describe('DeliveryReceiptCard —— 等待证据核验 / 外部副作用', () => {
  it('证据还在路上：显示「等待证据核验」，不出绿、也不说不可用', async () => {
    rpc.call.mockImplementation(() => new Promise(() => {}))
    const host = document.createElement('div')
    document.body.appendChild(host)
    const app = createApp(DeliveryReceiptCard, { sessionKey: 'session-a', since: 1, until: 2 })
    app.use(i18n)
    app.use(createPinia())
    app.mount(host)
    apps.push(app)
    await nextTick()
    await new Promise(resolve => setTimeout(resolve, 0))
    await nextTick()

    expect(host.querySelector('.receipt__verdict')?.textContent).toBe('Waiting for evidence')
    // 裁决区不得先全绿：等待态既不是 ok 也不是 danger。
    const card = host.querySelector('.receipt')!
    expect(card.classList.contains('receipt--ok')).toBe(false)
    expect(card.classList.contains('receipt--danger')).toBe(false)
    // 证据行同样不抢先下结论。
    expect(host.querySelector('.receipt__evidence-state')?.textContent).toBe('Waiting for evidence')
  })

  it('读失败仍然是「回执不可用」（等待 ≠ 失败，两者不许混用）', async () => {
    const host = await mountReceipt({ ok: false, error: 'ledger down' })
    expect(host.querySelector('.receipt__verdict')?.textContent).toBe('Receipt unavailable')
  })

  it('展开区写明外部副作用：后端显式给了空数组 → 已上报', async () => {
    const host = await mountReceipt(goodReceipt(), { open: true })
    const section = host.querySelector('[data-testid="receipt-external-effects"]')!
    expect(section.getAttribute('data-state')).toBe('reported')
    expect(section.textContent).toContain(i18n.global.t('chat.receipt.externalEffects.title'))
    expect(section.textContent).toContain('no known external side effects')
  })

  it('后端没有该字段 → 明说「未上报」，不暗示没有发生', async () => {
    const payload: Record<string, unknown> = goodReceipt()
    delete payload.externalEffects
    const host = await mountReceipt(payload, { open: true })
    const section = host.querySelector('[data-testid="receipt-external-effects"]')!
    expect(section.getAttribute('data-state')).toBe('unreported')
    expect(section.textContent).toContain('did not report external side effects')
    expect(section.textContent).toContain('does not mean there were none')
  })

  it('有条目但没逐条回执 → 写出条数，且不计入已证实', async () => {
    const host = await mountReceipt(goodReceipt({
      externalEffects: [{ kind: 'deploy' }, { kind: 'message' }],
    }), { open: true })
    const section = host.querySelector('[data-testid="receipt-external-effects"]')!
    expect(section.getAttribute('data-state')).toBe('unreceipted')
    expect(section.textContent).toContain('2 external side effect(s)')
    expect(section.textContent).toContain('not counted as verified')
  })

  it('形状不可核验 → 不给条数，也不当成「没有」', async () => {
    const host = await mountReceipt(goodReceipt({ externalEffects: { deploy: true } }), { open: true })
    const section = host.querySelector('[data-testid="receipt-external-effects"]')!
    expect(section.getAttribute('data-state')).toBe('unreceipted')
    expect(section.textContent).toContain('shape this build cannot verify')
  })
})
