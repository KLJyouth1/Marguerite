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

function artifact(overrides: Record<string, unknown> = {}) {
  return {
    id: 'a1',
    name: 'report.html',
    path: 'D:/ws/report.html',
    kind: 'delivered',
    size: 120,
    ts: 1,
    present: true,
    actualSize: 120,
    validationError: null,
    registeredSha256: 'abc',
    actualSha256: 'abc',
    hashMatches: true,
    ...overrides,
  }
}

function goodReceipt(overrides: Record<string, unknown> = {}) {
  return {
    ok: true,
    delivery: { status: 'delivered', reasons: [] },
    terminalStatus: 'verified',
    changes: [{ path: 'src/report.ts', kind: 'modify', tool: 'edit_file', ts: 1 }],
    artifacts: [artifact()],
    verification: {
      status: 'passed',
      checks: [{ tool: 'shell_exec', command: 'npm run typecheck', ok: true, exitCode: 0, elapsedMs: 5 }],
    },
    budget: { available: true, runs: 1, tokensIn: 100, tokensOut: 20, model: 'm', policy: 'standard' },
    acceptance: null,
    unattested: [],
    externalEffects: [],
    ...overrides,
  }
}

async function settle() {
  await nextTick()
  await new Promise(resolve => setTimeout(resolve, 0))
  await nextTick()
}

async function mountReceipt(payload: unknown): Promise<HTMLElement> {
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
  await settle()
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

describe('DeliveryReceiptCard · collapsed one-screen glance', () => {
  it('shows partial completion and failed verification with outputs and gaps while collapsed; expansion keeps evidence', async () => {
    const payload = goodReceipt({
      verification: {
        status: 'failed',
        checks: [{ tool: 'shell_exec', command: 'npm test', ok: false, exitCode: 1, elapsedMs: 8 }],
      },
      unattested: [{ code: 'verification_not_passed' }],
    })
    const host = await mountReceipt(payload)
    const glance = host.querySelector<HTMLElement>('[data-testid="receipt-glance"]')!
    expect(glance).toBeTruthy()
    expect(glance.getAttribute('data-result')).toBe('partial')
    expect(glance.getAttribute('data-can-claim-complete')).toBe('false')
    expect(host.querySelector('[data-testid="receipt-glance-result"]')?.textContent).toContain('Partially complete')
    expect(host.querySelector('[data-testid="receipt-glance-verification"]')?.textContent)
      .toContain('0 passed · 1 failed · 0 unknown (1 total)')
    expect(host.querySelector('[data-testid="receipt-glance-unfinished"]')?.textContent)
      .toContain('Failed checks: 1')
    expect(host.querySelector('[data-testid="receipt-glance-unfinished"]')?.textContent)
      .toContain('Unattested gaps: 1')
    expect(host.querySelector('[data-testid="receipt-glance-next"]')?.getAttribute('data-action')).toBe('verify')
    // 默认折叠：摘要可见，原证据区尚未挂载。
    expect(host.querySelector('.receipt__body')).toBeNull()

    host.querySelector<HTMLButtonElement>('.receipt__head')?.click()
    await settle()
    expect(host.querySelector('.receipt__body')).not.toBeNull()
    expect(host.querySelector('.receipt__body')?.textContent).toContain('npm test')
    expect(host.querySelector('.receipt__body')?.textContent).toContain('report.html')
    expect(host.querySelector('.receipt__body')?.textContent).toContain('Machine verification did not pass')
  })

  it('allows a complete claim only for fully attested checks and on-disk, reconciled artifacts', async () => {
    const complete = await mountReceipt(goodReceipt())
    expect(complete.querySelector('[data-testid="receipt-glance"]')?.getAttribute('data-result')).toBe('complete')
    expect(complete.querySelector('[data-testid="receipt-glance"]')?.getAttribute('data-can-claim-complete')).toBe('true')
    expect(complete.querySelector('[data-testid="receipt-glance-result"]')?.textContent).toContain('Complete')
    expect(complete.querySelector('[data-testid="receipt-glance-cost"]')?.textContent).toContain('100 in / 20 out tokens')

    const missing = await mountReceipt(goodReceipt({
      artifacts: [artifact({ present: false, actualSize: null })],
    }))
    expect(missing.querySelector('[data-testid="receipt-glance"]')?.getAttribute('data-result')).toBe('partial')
    expect(missing.querySelector('[data-testid="receipt-glance"]')?.getAttribute('data-can-claim-complete')).toBe('false')
    expect(missing.querySelector('[data-testid="receipt-glance-unfinished"]')?.textContent)
      .toContain('Missing on disk: 1')

    const hashMissing = await mountReceipt(goodReceipt({
      artifacts: [artifact({ registeredSha256: null, actualSha256: null, hashMatches: undefined })],
    }))
    expect(hashMissing.querySelector('[data-testid="receipt-glance"]')?.getAttribute('data-can-claim-complete')).toBe('false')
  })

  it('never counts null/skipped or missing exitCode as passed, and says unavailable when arrays are absent', async () => {
    const host = await mountReceipt(goodReceipt({
      verification: {
        status: 'unknown',
        checks: [
          { tool: 'shell_exec', command: 'skip-me', ok: null, exitCode: null, elapsedMs: 0 },
          { tool: 'shell_exec', command: 'self-report', ok: true, elapsedMs: 0 },
        ],
      },
      budget: undefined,
      unattested: undefined,
    }))
    const verification = host.querySelector('[data-testid="receipt-glance-verification"]')
    expect(verification?.getAttribute('data-state')).toBe('unverified')
    expect(verification?.textContent).toContain('0 passed · 0 failed · 2 unknown (2 total)')
    expect(host.querySelector('[data-testid="receipt-glance"]')?.getAttribute('data-can-claim-complete')).toBe('false')
    expect(host.querySelector('[data-testid="receipt-glance-cost"]')?.textContent).toContain('Not provided')
    expect(host.querySelector('[data-testid="receipt-glance-unfinished"]')?.textContent)
      .toContain('Gap list not provided')

    const noChecks = await mountReceipt(goodReceipt({ verification: undefined }))
    expect(noChecks.querySelector('[data-testid="receipt-glance-verification"]')?.textContent).toContain('Not provided')
  })

  it('shows no success or completion claim when no usable receipt exists', async () => {
    const empty = await mountReceipt({
      ok: true,
      counts: { userTurns: 1, assistantTurns: 1, toolCalls: 0, changes: 0, artifacts: 0 },
      changes: [],
      artifacts: [],
      verification: { status: 'unverified', checks: [] },
      unattested: [],
    })
    expect(empty.querySelector('[data-testid="receipt-glance"]')).toBeNull()
    expect(empty.querySelector('[data-testid="receipt-completion-gate"]')).toBeNull()
    expect(empty.querySelector('.receipt__verdict')?.textContent).toBe('Receipt unavailable')
    expect(empty.textContent).toContain('No receipt was generated for this turn.')

    const failed = await mountReceipt({ ok: false, error: 'ledger down' })
    expect(failed.querySelector('[data-testid="receipt-glance"]')).toBeNull()
    expect(failed.querySelector('[data-testid="receipt-completion-gate"]')).toBeNull()
    expect(failed.querySelector('[data-testid="receipt-glance-result"]')).toBeNull()
    expect(failed.querySelector('.receipt__verdict')?.textContent).toBe('Receipt unavailable')
  })
})
