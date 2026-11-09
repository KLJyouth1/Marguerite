// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { App } from 'vue'

const mounted: App[] = []

async function settle(): Promise<void> {
  for (let index = 0; index < 8; index++) await Promise.resolve()
  await new Promise(resolve => setTimeout(resolve, 10))
}

const TIER = {
  locked_tier: null,
  thinking_effort: 'medium',
  effective_tier: 'balanced',
  tier_reasons: [],
  budget: {
    tokens_cap: 1000,
    usd_cap: 1,
    tokens_used: 10,
    usd_used: 0.01,
    remaining_ratio: 0.99,
    state: 'healthy',
  },
  tiers: { flagship: ['model-a'], balanced: ['model-b'], turbo: ['model-c'] },
}

async function mountPanel() {
  vi.resetModules()
  document.body.innerHTML = ''
  const call = vi.fn(async (method: string) => {
    if (method === 'model.tier.get') return structuredClone(TIER)
    if (method === 'model.tier.set') return { ok: false, error: 'session state is read-only' }
    throw new Error(`unexpected method: ${method}`)
  })
  vi.doMock('@/stores/rpc', () => ({
    useRpcStore: () => ({ waitForConnection: vi.fn(async () => {}), call }),
  }))

  const { createApp } = await import('vue')
  const i18n = (await import('@/i18n')).default
  i18n.global.locale.value = 'en'
  const Component = (await import('./TierLedgerPanel.vue')).default
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(Component)
  app.use(i18n)
  app.mount(el)
  mounted.push(app)
  await settle()
  return { el, call }
}

afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount()
  vi.doUnmock('@/stores/rpc')
  vi.restoreAllMocks()
  document.body.innerHTML = ''
})

describe('TierLedgerPanel write failures', () => {
  it('keeps a rejected tier lock visible after re-reading the effective tier', async () => {
    const { el, call } = await mountPanel()
    const flagship = Array.from(el.querySelectorAll<HTMLButtonElement>('button'))
      .find(button => button.textContent?.trim() === 'Flagship')!
    flagship.click()
    await settle()

    expect(el.querySelector('[role="alert"]')?.textContent).toContain('session state is read-only')
    expect(el.querySelector('.tierledger__tier-value')?.textContent).toBe('Balanced')
    expect(call.mock.calls.filter(([method]) => method === 'model.tier.get')).toHaveLength(2)
  })
})
