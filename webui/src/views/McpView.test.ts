/**
 * McpView.test.ts — vitest-style tests for the McpCatalog wiring in McpView.vue.
 *
 * Run in the webui with:
 *   npm run test:unit -- src/views/McpView.test.ts
 *
 * McpView had NO test file before this wiring. These tests lock in the wiring
 * only: the preconfigured catalog renders as a new section (⑤) after the
 * tools section, the existing server/plugin/tools sections still render, and
 * a catalog "request authorization" click only records an honest notice —
 * it never calls the gateway and never claims an authorized state.
 *
 * The gateway is fully mocked (supportsMethod() === false, so loadAll() makes
 * no RPC calls); Icon / EmptyState / ControlSwitch are inert harness stubs.
 * McpCatalog itself is the REAL component, so the wiring is exercised end to
 * end at the view level.
 *
 * NOTE (A2, 2026-11-30): McpCatalog renders its labels through vue-i18n, and
 * this file mocks vue-i18n so t() returns the key itself. Button/label
 * assertions therefore match keys (e.g. 'mcp.catalog.requestAuthorization'),
 * not the Chinese copy. The real copy lives in webui/src/locales/*.json
 * and is covered by McpCatalog.test.ts's locale-files block.
 */
import { describe, expect, it, vi, beforeEach } from 'vitest'
import { mount } from '@vue/test-utils'
import McpView from './McpView.vue'

const rpcCalls = vi.hoisted(() => [] as Array<{ method: string; params?: unknown }>)
const tCalls = vi.hoisted(() => [] as Array<{ key: string; params?: Record<string, unknown> }>)

vi.mock('vue-i18n', () => ({
  useI18n: () => ({
    t: (key: string, params?: Record<string, unknown>) => {
      tCalls.push({ key, params })
      // Harness mock returns the key itself (the real locale JSON carries
      // the {id} placeholder); the id is asserted via tCalls below.
      return key
    },
  }),
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    waitForConnection: async () => {},
    supportsMethod: () => false,
    call: async (method: string, params?: unknown) => {
      rpcCalls.push({ method, params })
      return {}
    },
  }),
}))

vi.mock('@/composables/useConfirm', () => ({
  useConfirm: () => ({ confirm: async () => true }),
}))

async function mountView() {
  const wrapper = mount(McpView)
  // onMounted loadAll() awaits the mocked connection; let it settle.
  await new Promise((resolve) => setTimeout(resolve, 0))
  await wrapper.vm.$nextTick()
  return wrapper
}

function requestAuthButton(wrapper: ReturnType<typeof mount>, itemName: string) {
  const card = wrapper.findAll('li.mcp-card').find((c) => c.find('strong').text() === itemName)
  if (!card) throw new Error(`catalog card not found: ${itemName}`)
  const btn = card.findAll('button').find((b) => b.text() === 'mcp.catalog.requestAuthorization')
  if (!btn) throw new Error(`request-authorization button not found for: ${itemName}`)
  return btn
}

describe('McpView + McpCatalog wiring', () => {
  beforeEach(() => {
    rpcCalls.length = 0
    tCalls.length = 0
  })

  it('still renders the existing sections (servers, plugins, tools)', async () => {
    const wrapper = await mountView()
    const text = wrapper.text()
    expect(text).toContain('mcp.page.serversTitle')
    expect(text).toContain('mcp.page.sectionPluginsTitle')
    expect(text).toContain('mcp.page.sectionToolsTitle')
  })

  it('renders the preconfigured catalog as a new section with its title, hint and items', async () => {
    const wrapper = await mountView()
    const text = wrapper.text()
    expect(text).toContain('mcp.page.catalogTitle')
    expect(text).toContain('mcp.page.catalogHint')
    expect(text).toContain('滴滴出行')
    expect(text).toContain('麦当劳中国')
    expect(wrapper.findAll('li.mcp-card')).toHaveLength(44)
  })

  it('places the catalog section after the tools section in DOM order', async () => {
    const wrapper = await mountView()
    const html = wrapper.html()
    expect(html.indexOf('mcp.page.sectionToolsTitle')).toBeGreaterThan(-1)
    expect(html.indexOf('mcp.page.catalogTitle')).toBeGreaterThan(
      html.indexOf('mcp.page.sectionToolsTitle'),
    )
  })

  it('a catalog authorization request only records an honest notice — no RPC call, no authorized state', async () => {
    const wrapper = await mountView()
    expect(wrapper.find('[data-testid="mcp-catalog-notice"]').exists()).toBe(false)
    await requestAuthButton(wrapper, '滴滴出行').trigger('click')
    const notice = wrapper.find('[data-testid="mcp-catalog-notice"]')
    expect(notice.exists()).toBe(true)
    expect(notice.text()).toContain('mcp.page.catalogRequestRecorded')
    expect(notice.text()).not.toContain('已授权')
    // The handler must pass the clicked service id through to the notice.
    expect(tCalls).toContainEqual({ key: 'mcp.page.catalogRequestRecorded', params: { id: 'didi' } })
    expect(rpcCalls).toHaveLength(0)
  })

  it('pending catalog items stay disabled inside McpView', async () => {
    const wrapper = await mountView()
    const card = wrapper.findAll('li.mcp-card').find((c) => c.find('strong').text() === 'DoorDash')!
    const disabled = card.find('button[disabled]')
    expect(disabled.exists()).toBe(true)
    expect(disabled.text()).toContain('mcp.catalog.notConnectable')
  })

  it('the catalog filter still works inside McpView (社交 → 10 items)', async () => {
    const wrapper = await mountView()
    const btn = wrapper.findAll('.mcp-catalog__filters button').find((b) => b.text().startsWith('mcp.catalog.categorySocial'))!
    await btn.trigger('click')
    expect(wrapper.findAll('li.mcp-card')).toHaveLength(10)
  })
})
