// @vitest-environment happy-dom
import { createApp, nextTick, type App } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'

const h = vi.hoisted(() => ({
  call: null as unknown as ReturnType<typeof vi.fn>,
  supports: null as unknown as ReturnType<typeof vi.fn>,
}))

vi.mock('@/stores/rpc', async () => {
  const { reactive } = await import('vue')
  const call = vi.fn()
  const supports = vi.fn(() => false)
  h.call = call
  h.supports = supports
  return {
    useRpcStore: () => reactive({
      call,
      isConnected: true,
      waitForConnection: vi.fn(async () => undefined),
      supportsMethod: supports,
    }),
  }
})

import KnowledgePagesView from './KnowledgePagesView.vue'

let app: App<Element> | null = null
const pages = Array.from({ length: 25 }, (_, index) => ({ id: `p${index + 1}`, title: `Page ${index + 1}`, tags: [] }))
async function flush() {
  for (let index = 0; index < 3; index += 1) {
    await new Promise(resolve => setTimeout(resolve, 0))
    await nextTick()
  }
}

async function mountView(
  listImplementation: () => Promise<{ pages: typeof pages }>,
  extra?: (method: string) => Promise<unknown>,
): Promise<HTMLElement> {
  h.call.mockImplementation(async (method: string) => {
    if (method === 'pages.list') return listImplementation()
    if (extra) return extra(method)
    throw new Error(`unexpected rpc: ${method}`)
  })
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(KnowledgePagesView)
  app.use(i18n)
  app.mount(el)
  await flush()
  return el
}

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  sessionStorage.clear()
  vi.clearAllMocks()
  // clearAllMocks 不还原 implementation：把 supportsMethod 恢复为默认 false，
  // 防止单个用例的 mockImplementation 泄漏进后续用例。
  h.supports.mockImplementation(() => false)
})

describe('KnowledgePagesView recovery and list scale', () => {
  it('offers a working retry after pages.list fails', async () => {
    let attempts = 0
    const el = await mountView(async () => {
      attempts += 1
      if (attempts === 1) throw new Error('temporary outage')
      return { pages }
    })
    const retry = el.querySelector<HTMLButtonElement>('.error-state__retry')
    expect(retry).toBeTruthy()
    expect(retry!.closest('section')!.textContent).not.toContain(i18n.global.t('knowledgePages.all.empty'))
    retry!.click()
    await flush()
    expect(attempts).toBe(2)
    expect(el.querySelector('.error-state')).toBeNull()
    expect(el.textContent).toContain('Page 1')
  })

  it('renders a bounded first page and loads more on demand', async () => {
    const el = await mountView(async () => ({ pages }))
    const allSection = [...el.querySelectorAll('section.kb-card')].find(section => section.textContent?.includes(i18n.global.t('knowledgePages.all.title', { count: pages.length })))!
    expect(allSection.querySelectorAll('li')).toHaveLength(20)
    expect(allSection.querySelector('li code')?.textContent).toBe('p1')
    const loadMore = [...allSection.querySelectorAll('button')].find(button => button.textContent?.trim() === i18n.global.t('artifacts.loadMore'))
    expect(loadMore).toBeTruthy()
    loadMore!.click()
    await flush()
    expect(allSection.querySelectorAll('li')).toHaveLength(25)
    expect([...allSection.querySelectorAll('button')].some(button => button.textContent?.trim() === i18n.global.t('artifacts.loadMore'))).toBe(false)
  })

  it('disables the repo wiki button when kb.wiki.generate is unsupported', async () => {
    const el = await mountView(async () => ({ pages }))
    const button = el.querySelector<HTMLButtonElement>('[data-testid="kb-wiki-generate"]')
    expect(button).not.toBeNull()
    expect(button!.disabled).toBe(true)
  })

  it('generates a repo wiki and surfaces the report', async () => {
    h.supports.mockImplementation((method: unknown) => method === 'kb.wiki.generate')
    const el = await mountView(async () => ({ pages }), async (method: string) => {
      if (method === 'kb.wiki.generate') {
        return {
          ok: true,
          report: {
            pagesCreated: 3,
            removedStale: 1,
            filesInMap: 2,
            symbolsInMap: 5,
            totalFiles: 2,
            totalSymbols: 5,
            truncated: false,
          },
        }
      }
      throw new Error(`unexpected rpc: ${method}`)
    })
    const button = el.querySelector<HTMLButtonElement>('[data-testid="kb-wiki-generate"]')!
    expect(button.disabled).toBe(false)
    button.click()
    await flush()
    expect(h.call).toHaveBeenCalledWith('kb.wiki.generate', {})
    const notice = el.querySelector('[data-testid="kb-wiki"] p[role="status"]')
    expect(notice).not.toBeNull()
    expect(notice!.classList.contains('ok')).toBe(true)
    expect(notice!.textContent).toContain(i18n.global.t('knowledgePages.wiki.done', { pages: 3, files: 2, symbols: 5, stale: 1 }))
  })
})
