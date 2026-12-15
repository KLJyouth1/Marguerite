// @vitest-environment happy-dom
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

async function mountReceipt(payload: unknown) {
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

describe('DeliveryReceiptCard completion gate', () => {
  it('does not show the optimistic Delivered/verified label for a contradictory artifact', async () => {
    const payload = goodReceipt({
      artifacts: [{ ...goodReceipt().artifacts[0], present: false }],
    })
    const host = await mountReceipt(payload)
    const badge = host.querySelector<HTMLElement>('[data-testid="receipt-completion-gate"]')!
    expect(badge.getAttribute('data-can-claim-complete')).toBe('false')
    expect(badge.getAttribute('data-gate-reasons')).toContain('artifact_0_missing')
    expect(host.querySelector('.receipt__verdict')?.textContent).toBe('Not delivered')
  })

  it('blocks accepted_unverified and explicitly says it is not a completion claim', async () => {
    const host = await mountReceipt(goodReceipt({
      terminalStatus: 'accepted_unverified',
      acceptance: { status: 'accepted_unverified', missing: ['no_verification'] },
      verification: { status: 'unverified', checks: [] },
    }))
    const badge = host.querySelector<HTMLElement>('[data-testid="receipt-completion-gate"]')!
    expect(badge.getAttribute('data-can-claim-complete')).toBe('false')
    expect(badge.textContent).toContain('Accepted (unverified)')
    expect(badge.textContent).toContain('not counted as complete')
  })

  it('treats absent externalEffects on the real current task.receipt as unreported', async () => {
    const payload: Record<string, unknown> = goodReceipt()
    delete payload.externalEffects
    const host = await mountReceipt(payload)
    const badge = host.querySelector<HTMLElement>('[data-testid="receipt-completion-gate"]')!
    expect(badge.getAttribute('data-external-effects')).toBe('unreported')
    expect(badge.getAttribute('data-can-claim-complete')).toBe('false')
    expect(badge.textContent).toContain('external_effects_unreported')
  })

  it('shows a completion claim only with item evidence and explicit externalEffects=[]', async () => {
    const host = await mountReceipt(goodReceipt())
    const badge = host.querySelector<HTMLElement>('[data-testid="receipt-completion-gate"]')!
    expect(badge.getAttribute('data-external-effects')).toBe('reported')
    expect(badge.getAttribute('data-can-claim-complete')).toBe('true')
    expect(badge.textContent).toContain('Passed')
  })

  it('turns a request failure into unavailable, not completion or an empty success', async () => {
    const host = await mountReceipt({ ok: false, error: 'ledger down' })
    const badge = host.querySelector<HTMLElement>('[data-testid="receipt-completion-gate"]')
    expect(badge).toBeNull()
    expect(host.querySelector('.receipt__verdict')?.textContent).toBe('Receipt unavailable')
  })
})
