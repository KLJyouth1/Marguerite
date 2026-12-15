// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'

const mounted: Array<{ app: { unmount: () => void }; el: HTMLElement }> = []

async function settle(): Promise<void> {
  for (let i = 0; i < 8; i++) await Promise.resolve()
  await new Promise(resolve => setTimeout(resolve, 10))
}

async function waitForText(el: HTMLElement, text: string): Promise<void> {
  await vi.waitFor(() => {
    expect(el.textContent).toContain(text)
  }, { timeout: 1000, interval: 10 })
}

function statusResult() {
  return { documents: 3, chunks: 9, engine: 'bm25' }
}

function searchResult() {
  return {
    items: [
      { doc_id: 'doc_1', title: 'fps-guide', chunk: '体素竞速游戏使用三缓冲渲染与固定时间步长保证帧率稳定。', score: 0.82 },
      { doc_id: 'doc_2', title: 'rust-compiler', chunk: '词法分析后进入语法分析，产出 AST。', score: 0.51 },
    ],
  }
}

async function mountPanel(options: { methods?: string[]; call?: (method: string, params: unknown) => Promise<unknown> } = {}) {
  vi.resetModules()
  document.body.innerHTML = ''
  const methods = options.methods ?? ['kb.status', 'kb.search']
  const call = options.call ?? vi.fn(async (method: string) => {
    if (method === 'kb.status') return statusResult()
    if (method === 'kb.search') return searchResult()
    return {}
  })
  const rpc = {
    waitForConnection: vi.fn(async () => {}),
    supportsMethod: vi.fn((method: string) => methods.includes(method)),
    markMethodUnavailable: vi.fn(),
    call,
  }
  vi.doMock('@/stores/rpc', () => ({ useRpcStore: () => rpc }))

  const { createApp, nextTick } = await import('vue')
  const i18n = (await import('@/i18n')).default
  i18n.global.locale.value = 'en'
  const Component = (await import('./KnowledgeBasePanel.vue')).default
  const el = document.createElement('div')
  el.style.setProperty('--dur-base', '0ms')
  el.style.setProperty('--dur-fast', '0ms')
  document.body.appendChild(el)
  const app = createApp(Component)
  app.use(i18n)
  app.mount(el)
  mounted.push({ app, el })
  await settle()
  await nextTick()
  return { el, rpc, call, nextTick }
}

async function typeAndSearch(el: HTMLElement, text: string) {
  const { nextTick } = await import('vue')
  const input = el.querySelector<HTMLInputElement>('[data-testid="kb-search-input"]')!
  input.value = text
  input.dispatchEvent(new Event('input'))
  await nextTick()
  el.querySelector<HTMLButtonElement>('[data-testid="kb-search-button"]')!.click()
  await settle()
}

afterEach(() => {
  while (mounted.length) mounted.pop()!.app.unmount()
  vi.doUnmock('@/stores/rpc')
  vi.restoreAllMocks()
  document.body.innerHTML = ''
})

describe('KnowledgeBasePanel', () => {
  it('loads kb.status statistics on mount', async () => {
    const { el } = await mountPanel()
    await waitForText(el, 'Knowledge base')
    await waitForText(el, '3 documents')
    await waitForText(el, '9 chunks')
  })

  it('searches the knowledge base and renders hits', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'kb.status') return statusResult()
      if (method === 'kb.search') return searchResult()
      return {}
    })
    const { el } = await mountPanel({ call })
    await typeAndSearch(el, '三缓冲')
    await waitForText(el, 'fps-guide')
    expect(call).toHaveBeenCalledWith('kb.search', { query: '三缓冲', topK: 8 })
  })

  it('opens a citation through kb.evidence.get and shows the original evidence', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'kb.status') return statusResult()
      if (method === 'kb.search') {
        return { items: [{ doc_id: 'doc_1', title: 'evidence-doc', chunk: '可回读证据', score: 0.9, citation: 'kb://doc_1/chunk/1', evidence: { page: 2, locator: 'page=2' } }] }
      }
      if (method === 'kb.evidence.get') {
        return { ok: true, evidence: { text: '可回读证据', locator: 'page=2', content_sha256: 'a'.repeat(64) } }
      }
      return {}
    })
    const { el } = await mountPanel({ call, methods: ['kb.status', 'kb.search', 'kb.evidence.get'] })
    await typeAndSearch(el, '证据')
    el.querySelector<HTMLButtonElement>('[data-testid="kb-open-evidence"]')!.click()
    await settle()

    expect(call).toHaveBeenCalledWith('kb.evidence.get', { citation: 'kb://doc_1/chunk/1' })
    expect(el.querySelector('[data-testid="kb-evidence-detail"]')?.textContent).toContain('page=2')
    expect(el.querySelector('[data-testid="kb-evidence-detail"]')?.textContent).toContain('可回读证据')
  })

  it('requires explicit cloud consent before compiling a card', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'kb.status') return statusResult()
      if (method === 'kb.list') return { documents: [{ doc_id: 'doc_1', title: 'private-notes', chunks: 2 }] }
      return {}
    })
    const { el } = await mountPanel({ call, methods: ['kb.status', 'kb.list', 'kb.cards.compile'] })
    await waitForText(el, 'private-notes')
    el.querySelector<HTMLButtonElement>('[data-testid="kb-compile-cloud"]')!.click()
    await settle()
    expect(call.mock.calls.some(([method]) => method === 'kb.cards.compile')).toBe(false)
    expect(el.querySelector('[data-testid="kb-cloud-consent"]')).not.toBeNull()

    const consent = el.querySelector<HTMLInputElement>('[data-testid="kb-cloud-consent"] input')!
    consent.checked = true
    consent.dispatchEvent(new Event('change'))
    el.querySelector<HTMLButtonElement>('[data-testid="kb-compile-cloud"]')!.click()
    await settle()
    expect(call).toHaveBeenCalledWith('kb.cards.compile', { doc_id: 'doc_1', mode: 'cloud_model', cloud_consent: true })
  })

  it('renders an empty state for searches without hits', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'kb.status') return statusResult()
      if (method === 'kb.search') return { items: [] }
      return {}
    })
    const { el } = await mountPanel({ call })
    await typeAndSearch(el, 'nothing-here')
    await waitForText(el, 'No matching entries found')
  })

  it('shows an unsupported notice when the gateway lacks kb methods', async () => {
    const { el } = await mountPanel({ methods: [] })
    await waitForText(el, 'Knowledge base interface unavailable')
  })

  it('shows a status failure instead of rendering zeroed statistics as real data', async () => {
    const call = vi.fn(async () => { throw new Error('status store unavailable') })
    const { el } = await mountPanel({ call })
    await settle()

    expect(el.querySelector('[data-testid="kb-status-error"]')?.textContent)
      .toContain('status store unavailable')
    expect(el.querySelector('.kb-panel__stats')).toBeNull()
  })

  it('reports a failed search instead of presenting it as an empty result set', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'kb.status') return statusResult()
      if (method === 'kb.search') throw new Error('index unavailable')
      return {}
    })
    const { el } = await mountPanel({ call })
    await typeAndSearch(el, '三缓冲')

    const error = el.querySelector('[data-testid="kb-search-error"]')
    expect(error?.getAttribute('role')).toBe('alert')
    expect(error?.textContent).toContain('index unavailable')
    expect(el.textContent).not.toContain('No matching entries found')
  })

  it('keeps a rejected document deletion visible without refreshing it away', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'kb.status') return statusResult()
      if (method === 'kb.list') return { documents: [{ doc_id: 'doc_1', title: 'fps-guide', chunks: 2 }] }
      if (method === 'kb.delete') return { ok: false, error: 'RBAC denied' }
      return {}
    })
    const { el } = await mountPanel({ call })
    el.querySelector<HTMLButtonElement>('.kb-doc__del')!.click()
    await settle()

    expect(el.querySelector('[data-testid="kb-docs-error"]')?.textContent).toContain('RBAC denied')
    expect(el.querySelector('.kb-doc__title')?.textContent).toBe('fps-guide')
    expect(call.mock.calls.filter(([method]) => method === 'kb.list')).toHaveLength(1)
  })

  it('does not claim a deduplicated or denoised submission was ingested', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'kb.status') return statusResult()
      if (method === 'kb.ingest') return { ok: true, ingested: false, deduped: true }
      return {}
    })
    const { el } = await mountPanel({ call })
    const open = Array.from(el.querySelectorAll<HTMLButtonElement>('button'))
      .find(button => button.textContent?.includes('Ingest document'))!
    open.click()
    await settle()
    const title = el.querySelector<HTMLInputElement>('.kb-input')!
    const text = el.querySelector<HTMLTextAreaElement>('.kb-textarea')!
    title.value = 'duplicate'
    title.dispatchEvent(new Event('input'))
    text.value = 'already indexed'
    text.dispatchEvent(new Event('input'))
    el.querySelector<HTMLButtonElement>('.kb-ingest .btn--primary')!.click()
    await settle()

    expect(el.querySelector('.kb-ingest__msg')?.textContent).toBe('Failed')
    expect(el.textContent).not.toContain('Ingested')
    expect(title.value).toBe('duplicate')
    expect(text.value).toBe('already indexed')
  })
})
