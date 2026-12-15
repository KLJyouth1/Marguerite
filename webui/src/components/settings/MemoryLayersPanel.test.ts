// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { App } from 'vue'

const mounted: App[] = []

async function settle(): Promise<void> {
  for (let index = 0; index < 8; index++) await Promise.resolve()
  await new Promise(resolve => setTimeout(resolve, 10))
}

async function mountPanel(
  layers: Array<Record<string, unknown>> = [],
  injectPayload: Record<string, unknown> | null = null,
) {
  vi.resetModules()
  document.body.innerHTML = ''
  const methods = ['memory.layers.status', 'memory.short_term.search']
  if (injectPayload) methods.push('memory.inject.last')
  const call = vi.fn(async (method: string) => {
    if (method === 'memory.layers.status') return { layers }
    if (method === 'memory.inject.last') return injectPayload
    if (method === 'memory.short_term.search') throw new Error('short-term index unavailable')
    return {}
  })
  vi.doMock('@/stores/rpc', () => ({
    useRpcStore: () => ({
      waitForConnection: vi.fn(async () => {}),
      supportsMethod: vi.fn((method: string) => methods.includes(method)),
      call,
    }),
  }))

  const { createApp, nextTick } = await import('vue')
  const i18n = (await import('@/i18n')).default
  i18n.global.locale.value = 'en'
  const Component = (await import('./MemoryLayersPanel.vue')).default
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(Component)
  app.use(i18n)
  app.mount(el)
  mounted.push(app)
  await settle()
  return { el, nextTick }
}

afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount()
  vi.doUnmock('@/stores/rpc')
  vi.restoreAllMocks()
  document.body.innerHTML = ''
})

describe('MemoryLayersPanel search failures', () => {
  it('shows the search error instead of an empty-result message', async () => {
    const { el, nextTick } = await mountPanel()
    const input = el.querySelector<HTMLInputElement>('.memory-layers__query input')!
    input.value = 'missing memory'
    input.dispatchEvent(new Event('input'))
    await nextTick()
    el.querySelector<HTMLButtonElement>('.memory-layers__query button')!.click()
    await settle()

    const error = el.querySelector('[data-testid="memory-layer-search-error"]')
    expect(error?.getAttribute('role')).toBe('alert')
    expect(error?.textContent).toContain('short-term index unavailable')
    expect(el.textContent).not.toContain('No results for this layer')
  })

  it('renders the tiered sparse layer returned by the status RPC', async () => {
    const { el } = await mountPanel([
      {
        id: 'tiered',
        name: 'Tiered sparse',
        module: 'memory::inject',
        reachable: true,
        rpc: ['memory.tiered.status'],
        count: 3,
      },
    ])

    const layer = el.querySelector('[data-testid="memory-layers-panel"] .memory-layers__layer')!
    expect(layer.querySelector('.memory-layers__layer-name')?.textContent).toBe('Tiered sparse')
    expect(layer.querySelector('.memory-layers__layer-count')?.textContent).toBe('3')
    expect(layer.getAttribute('data-reachable')).toBe('true')
  })
})

describe('MemoryLayersPanel inject attribution', () => {
  it('separates "trimmed to a lead" from "dropped by budget"', async () => {
    // 真实缺陷证据：单条 17k 字符的记忆在 1200 token 预算下曾被整条丢弃。
    // 现在改成截断后保留，界面必须能区分「截断」与「整条没进」。
    const { el } = await mountPanel([], {
      available: true,
      session: 's1',
      hits: 4,
      kept: 3,
      tokens: 900,
      budget: 1200,
      trimmed: 1,
      truncated: 2,
      item_max_tokens: 300,
      layers: [
        { layer: 'long_term', hits: 2, kept: 2, truncated: 2 },
        { layer: 'recall', hits: 2, kept: 1, truncated: 0 },
      ],
    })
    const refresh = el.querySelector<HTMLButtonElement>(
      '[data-testid="memory-inject-last"] .memory-inject__refresh',
    )!
    expect(refresh.disabled).toBe(false)
    refresh.click()
    await settle()

    const text = el.querySelector('[data-testid="memory-inject-last"]')!.textContent || ''
    expect(text).toContain('2 entries trimmed')
    expect(text).toContain('300')
    // 逐层也要标出截断条数，否则用户无法判断是哪一层的正文被切了
    const longTerm = Array.from(el.querySelectorAll('.memory-inject__layer')).find(
      node => node.textContent?.includes('long_term'),
    )!
    expect(longTerm.textContent).toContain('2 trimmed')
  })
})

describe('MemoryLayersPanel lifecycle maintenance', () => {
  it('exposes a real maintenance action in the memory settings surface', async () => {
    const { el } = await mountPanel()
    const button = el.querySelector(
      '[data-testid="memory-maintenance-run"]',
    )

    expect(button).toBeTruthy()
  })
})
