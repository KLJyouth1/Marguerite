// @vitest-environment happy-dom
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
import { MCP_AUTHORIZATION_STORAGE_KEY, useMcpAuthorization } from '@/composables/useMcpAuthorization'
import zhHans from '../locales/zh-Hans.json'

const mcpAuth = useMcpAuthorization()

/**
 * Catalog item copy (brand names, scope lists) is rendered through the same
 * locale keys the real zh-Hans catalog shows, so those keys resolve to the
 * real zh-Hans values here; every other key is returned unchanged.
 */
const catalogItems = (
  zhHans as unknown as { mcp: { catalog: { items: Record<string, Record<string, string>> } } }
).mcp.catalog.items
function catalogCopy(key: string): string | undefined {
  const m = /^mcp\.catalog\.items\.([^.]+)\.(.+)$/.exec(key)
  return m && catalogItems[m[1]] ? catalogItems[m[1]][m[2]] : undefined
}

const rpcCalls = vi.hoisted(() => [] as Array<{ method: string; params?: unknown }>)
const tCalls = vi.hoisted(() => [] as Array<{ key: string; params?: Record<string, unknown> }>)

vi.mock('vue-i18n', () => ({
  useI18n: () => ({
    t: (key: string, params?: Record<string, unknown>) => {
      tCalls.push({ key, params })
      // Harness mock returns the key itself (the real locale JSON carries
      // the {id} placeholder); the id is asserted via tCalls below.
      return catalogCopy(key) ?? key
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
    mcpAuth.__resetForTests()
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

  it('a request moves the service into the authorization panel as requested — no RPC, no authorized state', async () => {
    const wrapper = await mountView()
    expect(wrapper.find('[data-testid="mcp-auth-states"]').exists()).toBe(false)
    await requestAuthButton(wrapper, '滴滴出行').trigger('click')
    const panel = wrapper.find('[data-testid="mcp-auth-states"]')
    expect(panel.exists()).toBe(true)
    const row = panel.find('[data-service="didi"]')
    expect(row.exists()).toBe(true)
    expect(row.attributes('data-status')).toBe('requested')
    expect(row.text()).toContain('mcp.auth.status.requested')
    expect(row.text()).toContain('估价（只读）、行程查询（只读）、直接下单（写操作，默认不勾）')
    expect(row.text()).not.toContain('已授权')
    // The request is persisted locally with time + scopes.
    const stored = JSON.parse(localStorage.getItem(MCP_AUTHORIZATION_STORAGE_KEY) as string)
    expect(stored.records.didi.status).toBe('requested')
    expect(stored.records.didi.scopes).toBe('估价（只读）、行程查询（只读）、直接下单（写操作，默认不勾）')
    expect(stored.records.didi.updatedAt).toBeTruthy()
    expect(rpcCalls).toHaveLength(0)
  })

  it('didi can enter the sandbox flow, which ends at sandbox-pending — never authorized', async () => {
    const wrapper = await mountView()
    await requestAuthButton(wrapper, '滴滴出行').trigger('click')
    const row = wrapper.find('[data-service="didi"]')
    const sandboxBtn = row.findAll('button').find((b) => b.text() === 'mcp.auth.openSandbox')!
    expect(sandboxBtn.exists()).toBe(true)
    await sandboxBtn.trigger('click')
    expect(row.attributes('data-status')).toBe('sandbox-pending')
    expect(wrapper.find('[data-testid="mcp-auth-sandbox-note"]').text()).toContain('mcp.auth.sandboxNote')
    expect(wrapper.text()).not.toContain('已授权')
    expect(mcpAuth.canCallService('didi')).toBe(false)
  })

  it('a service without a sandbox guide has no sandbox button', async () => {
    const wrapper = await mountView()
    await requestAuthButton(wrapper, '高德地图').trigger('click')
    const row = wrapper.find('[data-service="amap"]')
    expect(row.attributes('data-status')).toBe('requested')
    expect(row.findAll('button').filter((b) => b.text() === 'mcp.auth.openSandbox')).toHaveLength(0)
  })

  it('deny moves requested → denied; revoke moves requested → revoked and survives remount', async () => {
    const wrapper = await mountView()
    await requestAuthButton(wrapper, '滴滴出行').trigger('click')
    const row = wrapper.find('[data-service="didi"]')
    await row.findAll('button').find((b) => b.text() === 'mcp.auth.deny')!.trigger('click')
    expect(row.attributes('data-status')).toBe('denied')

    await requestAuthButton(wrapper, '麦当劳中国').trigger('click')
    const mcRow = wrapper.find('[data-service="mcdonalds-cn"]')
    await mcRow.findAll('button').find((b) => b.text() === 'mcp.auth.revoke')!.trigger('click')
    expect(mcRow.attributes('data-status')).toBe('revoked')

    // Remount after reloading the store from localStorage: the revoked
    // state must be restored from storage, not from module memory.
    mcpAuth.__reloadForTests()
    const again = await mountView()
    expect(again.find('[data-service="mcdonalds-cn"]').attributes('data-status')).toBe('revoked')
    expect(again.find('[data-service="didi"]').attributes('data-status')).toBe('denied')
  })
})
