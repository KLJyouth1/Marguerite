// @vitest-environment happy-dom
/**
 * 统一检索覆盖层：三个入口共用同一组件与同一 `/api/search` 契约。
 * 这里验证查询串确实带上了预设类型/项目、结果能渲染、点击会跳转、Esc 会关闭。
 */
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { createMemoryHistory, createRouter } from 'vue-router'
import { afterEach, describe, expect, it, vi } from 'vitest'
import ContentSearchPanel from './ContentSearchPanel.vue'

const i18n = createI18n({
  legacy: false,
  locale: 'en',
  missingWarn: false,
  fallbackWarn: false,
  messages: { en: {} },
})

const router = createRouter({
  history: createMemoryHistory(),
  routes: [
    { path: '/', component: { template: '<div />' } },
    { path: '/artifacts', component: { template: '<div />' } },
    { path: '/studio', component: { template: '<div />' } },
    { path: '/skills', component: { template: '<div />' } },
  ],
})

let app: App<Element> | null = null

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

function payload(url: string): unknown {
  if (url.startsWith('/api/search/stats')) {
    return {
      ok: true,
      docs: 10,
      byType: { media: 4, canvas: 2 },
      byProject: { st_demo: 6 },
      indexBytes: 2048,
      dbPath: '/tmp/index.db',
      fts: true,
      backend: 'hybrid-hashed-v1',
      lastBuild: { elapsedMs: 12, builtAt: '2026-11-15T00:00:00' },
    }
  }
  return {
    ok: true,
    query: '推近',
    total: 1,
    limit: 20,
    offset: 0,
    tookMs: 3.2,
    backend: 'hybrid-hashed-v1',
    items: [
      {
        id: 'media:st_demo:as_1',
        type: 'media',
        project: 'st_demo',
        title: '背影推近',
        path: '/tmp/st_demo.json',
        score: 3.1,
        matchedFields: ['title', 'body'],
        snippet: '海风里背影推近的镜头',
        meta: { route: '/studio?project=st_demo&asset=as_1' },
        updatedAt: 1_700_000_000,
      },
    ],
  }
}

async function mount(props: Record<string, unknown>): Promise<HTMLElement> {
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(ContentSearchPanel, props)
  app.use(i18n)
  app.use(router)
  app.mount(el)
  await nextTick()
  await new Promise(resolve => setTimeout(resolve, 0))
  await nextTick()
  return el
}

describe('ContentSearchPanel（统一内容检索）', () => {
  it('把预设类型/项目带进同一次 /api/search 请求', async () => {
    const fetchMock = vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input)
      return new Response(JSON.stringify(payload(url)), { status: 200 })
    })
    vi.stubGlobal('fetch', fetchMock)

    const el = await mount({
      open: true,
      initialQuery: '推近',
      presetTypes: ['media'],
      presetProject: 'st_demo',
      onClose: vi.fn(),
    })

    const searchCall = fetchMock.mock.calls
      .map(call => String(call[0]))
      .find(url => url.startsWith('/api/search?'))
    expect(searchCall).toBeTruthy()
    const parsed = new URL(`http://local${searchCall}`)
    expect(parsed.searchParams.get('q')).toBe('推近')
    expect(parsed.searchParams.get('types')).toBe('media')
    expect(parsed.searchParams.get('project')).toBe('st_demo')
    expect(el.textContent).toContain('背影推近')
    expect(el.textContent).toContain('hybrid-hashed-v1')
  })

  it('点击结果跳到统一索引给出的 route，Esc 触发关闭', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL) => {
        const url = String(input)
        return new Response(JSON.stringify(payload(url)), { status: 200 })
      }),
    )
    const onClose = vi.fn()
    const el = await mount({ open: true, initialQuery: '推近', onClose })

    const hit = el.querySelector<HTMLButtonElement>('.content-search__hit')
    expect(hit).toBeTruthy()
    hit?.click()
    await new Promise(resolve => setTimeout(resolve, 0))
    expect(router.currentRoute.value.fullPath).toContain('/studio?project=st_demo')
    expect(onClose).toHaveBeenCalled()

    const dialog = el.querySelector<HTMLElement>('.content-search')
    dialog?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    expect(onClose).toHaveBeenCalledTimes(2)
  })
})
