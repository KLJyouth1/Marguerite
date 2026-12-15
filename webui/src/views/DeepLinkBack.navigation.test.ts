// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import {
  createRouter,
  createWebHistory,
  type Router,
  type RouteRecordRaw,
} from 'vue-router'

import i18n from '@/i18n'
import AgentsView from './AgentsView.vue'
import GraphView from './GraphView.vue'

const rpcCall = vi.fn(async (method: string) => {
  if (method === 'agents.list') return { agents: [] }
  if (method === 'graph.project.list') return { items: [], total: 0 }
  return {}
})

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    call: rpcCall,
    state: 'connected',
    isConnected: true,
    waitForConnection: vi.fn(async () => undefined),
  }),
}))

const settingsPage = { template: '<div data-testid="settings-page" />' }

const routes: RouteRecordRaw[] = [
  { path: '/agents', name: 'agents', component: AgentsView },
  { path: '/graph', name: 'graph', component: GraphView },
  { path: '/settings/agentPresets', name: 'settings-agent-presets', component: settingsPage },
  { path: '/settings/graph', name: 'settings-graph', component: settingsPage },
  { path: '/:pathMatch(.*)*', name: 'not-found', component: { template: '<div />' } },
]

let router: Router | null = null
let wrapper: VueWrapper | null = null

beforeEach(() => {
  setActivePinia(createPinia())
  rpcCall.mockClear()
})

afterEach(() => {
  wrapper?.unmount()
  wrapper = null
  router = null
  document.body.innerHTML = ''
})

async function mountAt(path: string, previous?: string) {
  window.history.replaceState({}, '', '/')
  router = createRouter({ history: createWebHistory('/'), routes })
  if (previous) {
    await router.push(previous)
  }
  await router.push(path)
  await router.isReady()
  wrapper = mount(path.startsWith('/agents') ? AgentsView : GraphView, {
    global: { plugins: [router, i18n] },
    attachTo: document.body,
  })
  await flushPromises()
  return wrapper
}

describe.each([
  { path: '/agents', fallback: '/settings/agentPresets', previous: '/settings/agentPresets' },
  { path: '/graph', fallback: '/settings/graph', previous: '/settings/graph' },
])('$path explicit return control', ({ path, fallback, previous }) => {
  it(`falls back to ${fallback} for a cold deep link without application history`, async () => {
    const view = await mountAt(path)
    expect(router!.options.history.state.back ?? null).toBeNull()
    const back = view.find('[data-testid="deep-link-back"]')
    expect(back.exists()).toBe(true)

    await back.trigger('click')
    await flushPromises()
    expect(router!.currentRoute.value.path).toBe(fallback)
  })

  it(`does not trust an unregistered previous URL and falls back to ${fallback}`, async () => {
    const view = await mountAt(path, '/not-a-registered-page')
    const back = view.find('[data-testid="deep-link-back"]')
    expect(back.exists()).toBe(true)

    await back.trigger('click')
    await flushPromises()
    expect(router!.currentRoute.value.path).toBe(fallback)
  })

  it('uses router.back() when the previous entry is an in-app settings source', async () => {
    const view = await mountAt(path, previous)
    expect(router!.options.history.state.back).toBe(previous)
    const back = view.find('[data-testid="deep-link-back"]')
    expect(back.exists()).toBe(true)

    await back.trigger('click')
    await flushPromises()
    expect(router!.currentRoute.value.path).toBe(previous)
  })
})
