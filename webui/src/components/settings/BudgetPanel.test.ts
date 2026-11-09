// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { App } from 'vue'

const mounted: App[] = []

async function settle(): Promise<void> {
  for (let index = 0; index < 8; index++) await Promise.resolve()
  await new Promise(resolve => setTimeout(resolve, 10))
}

const BUDGET = {
  ok: true,
  session: 'default',
  threshold_tokens: 1000,
  threshold_usd: 1,
  total_tokens: 200,
  input_tokens: 120,
  output_tokens: 80,
  cost_usd: 0.2,
  currency: 'USD',
  exceeded: false,
}

async function mountPanel() {
  vi.resetModules()
  document.body.innerHTML = ''
  const call = vi.fn(async (method: string) => {
    if (method === 'usage.budget.get') return { ...BUDGET }
    if (method === 'usage.budget.set') return { ok: false, error: 'ledger write denied' }
    throw new Error(`unexpected method: ${method}`)
  })
  vi.doMock('@/stores/rpc', () => ({
    useRpcStore: () => ({ waitForConnection: vi.fn(async () => {}), call }),
  }))

  const { createApp } = await import('vue')
  const i18n = (await import('@/i18n')).default
  i18n.global.locale.value = 'en'
  const Component = (await import('./BudgetPanel.vue')).default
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

describe('BudgetPanel write failures', () => {
  it('keeps a rejected save visible after refreshing the real budget', async () => {
    const { el, call } = await mountPanel()
    const save = Array.from(el.querySelectorAll<HTMLButtonElement>('button'))
      .find(button => button.textContent?.includes('Save thresholds'))!
    save.click()
    await settle()

    expect(el.querySelector('[role="alert"]')?.textContent).toContain('ledger write denied')
    expect(el.textContent).not.toContain('Budget thresholds saved')
    expect(call.mock.calls.filter(([method]) => method === 'usage.budget.get')).toHaveLength(2)
  })
})
