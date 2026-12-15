// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { App } from 'vue'

const mounted: App[] = []

async function settle(): Promise<void> {
  for (let index = 0; index < 10; index++) await Promise.resolve()
  await new Promise(resolve => setTimeout(resolve, 10))
}

const totals = {
  inputTokens: 1000,
  outputTokens: 200,
  totalTokens: 1200,
  cacheReadTokens: 0,
  cacheWriteTokens: 0,
  costNanos: 0,
  costSource: 'unavailable',
  costSourceCounts: { unavailable: 1 },
  missingCostEntries: 1,
  estimatedEventCount: 0,
  eventCount: 1,
  sessionCount: 1,
}

async function mountPanel() {
  vi.resetModules()
  document.body.innerHTML = ''
  const call = vi.fn(async (method: string) => {
    if (method === 'usage.query') {
      return {
        schemaVersion: 1,
        range: { preset: 'all', timezone: 'UTC', fromMs: null, toMs: 999 },
        totals,
        models: [{ model: 'vendor-private-model', provider: 'vendor', totals }],
        sessions: [{
          sessionKey: 'session-unpriced',
          costSource: 'unavailable',
          totals,
        }],
        days: [{ date: '2026-12-12', totals }],
        coverage: { status: 'partial', pricing: 'partial' },
      }
    }
    throw new Error(`unexpected method: ${method}`)
  })
  vi.doMock('@/stores/rpc', () => ({
    useRpcStore: () => ({
      supportsMethod: () => true,
      markMethodUnavailable: vi.fn(),
      waitForConnection: vi.fn(async () => {}),
      call,
    }),
  }))

  const { createApp } = await import('vue')
  const i18n = (await import('@/i18n')).default
  i18n.global.locale.value = 'en'
  const Component = (await import('./LocalUsagePanel.vue')).default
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

describe('LocalUsagePanel honest cost states', () => {
  it('shows unknown costs in summary, model, session and day rows instead of $0.0000', async () => {
    const { el } = await mountPanel()
    const costs = Array.from(el.querySelectorAll('.localusage__value--cost, .localusage-table td:last-child'))
      .map(node => node.textContent?.trim() || '')

    expect(costs.length).toBeGreaterThanOrEqual(4)
    for (const cost of costs) {
      expect(cost).toBe('—')
      expect(cost).not.toContain('0.0000')
    }
  })
})
