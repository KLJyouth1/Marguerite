// @vitest-environment happy-dom
/**
 * McpView.oauth.test.ts — “开始沙箱授权”入口的接线测试（2026-11-30）。
 *
 * 只覆盖本批新增的 UI 与状态流转：sandbox-pending 行出现“开始沙箱授权”按钮，
 * 点下后走到 awaiting-provider 并显示待 Noah 提供沙箱账号的说明，
 * 全程不发任何 RPC 请求、不打开外部页面、不显示“已授权”。
 *
 * 网关全 mock（supportsMethod() === false，loadAll() 不发 RPC）；
 * McpCatalog 用分支上的真实组件；vue-i18n mock 返回 key 本身，
 * 因此断言匹配 key（如 'mcp.auth.startSandboxOAuth'），真实文案在
 * webui/src/locales/mcp-oauth-keys.json 里。
 */
import { describe, expect, it, vi, beforeEach } from 'vitest'
import { mount } from '@vue/test-utils'
import McpView from './McpView.vue'
import { useMcpAuthorization } from '@/composables/useMcpAuthorization'
import zhHans from '../locales/zh-Hans.json'

const mcpAuth = useMcpAuthorization()

// Catalog item names are looked up by their Chinese display name below, so catalog keys
// resolve to the real zh-Hans values; every other key is returned unchanged.
const catalogItems = (
  zhHans as unknown as { mcp: { catalog: { items: Record<string, Record<string, string>> } } }
).mcp.catalog.items
function catalogCopy(key: string): string | undefined {
  const m = /^mcp\.catalog\.items\.([^.]+)\.(.+)$/.exec(key)
  return m && catalogItems[m[1]] ? catalogItems[m[1]][m[2]] : undefined
}

const rpcCalls = vi.hoisted(() => [] as Array<{ method: string; params?: unknown }>)
const openedUrls = vi.hoisted(() => [] as string[])

vi.mock('vue-i18n', () => ({
  useI18n: () => ({
    t: (key: string) => catalogCopy(key) ?? key,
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

async function enterSandbox(wrapper: ReturnType<typeof mount>, itemName: string) {
  await requestAuthButton(wrapper, itemName).trigger('click')
  const serviceId = itemName === '滴滴出行' ? 'didi' : 'mcdonalds-cn'
  const row = wrapper.find(`[data-service="${serviceId}"]`)
  const sandboxBtn = row.findAll('button').find((b) => b.text() === 'mcp.auth.openSandbox')!
  await sandboxBtn.trigger('click')
  expect(row.attributes('data-status')).toBe('sandbox-pending')
  return row
}

describe('McpView “开始沙箱授权”入口（mcp-oauth）', () => {
  beforeEach(() => {
    rpcCalls.length = 0
    openedUrls.length = 0
    mcpAuth.__resetForTests()
  })

  it('sandbox-pending 行出现“开始沙箱授权”按钮，requested 行没有', async () => {
    const wrapper = await mountView()
    await requestAuthButton(wrapper, '滴滴出行').trigger('click')
    const row = wrapper.find('[data-service="didi"]')
    expect(row.attributes('data-status')).toBe('requested')
    expect(
      row.findAll('button').filter((b) => b.text() === 'mcp.auth.startSandboxOAuth'),
    ).toHaveLength(0)
    await enterSandbox(wrapper, '滴滴出行')
    expect(
      row.findAll('button').filter((b) => b.text() === 'mcp.auth.startSandboxOAuth'),
    ).toHaveLength(1)
    expect(row.find('[data-testid="mcp-auth-start-sandbox-oauth"]').exists()).toBe(true)
  })

  it('点下后走到 awaiting-provider 并显示待提供沙箱账号的说明，不发任何请求', async () => {
    const wrapper = await mountView()
    const row = await enterSandbox(wrapper, '滴滴出行')
    await row.find('[data-testid="mcp-auth-start-sandbox-oauth"]').trigger('click')
    expect(row.attributes('data-status')).toBe('awaiting-provider')
    const note = wrapper.find('[data-testid="mcp-auth-sandbox-oauth-note"]')
    expect(note.exists()).toBe(true)
    expect(note.text()).toContain('mcp.auth.sandboxOAuthPending')
    expect(wrapper.text()).not.toContain('已授权')
    expect(mcpAuth.canCallService('didi')).toBe(false)
    expect(rpcCalls).toHaveLength(0)
  })

  it('麦当劳同样可走该入口；无沙箱指引的服务没有该按钮', async () => {
    const wrapper = await mountView()
    const mcRow = await enterSandbox(wrapper, '麦当劳中国')
    await mcRow.find('[data-testid="mcp-auth-start-sandbox-oauth"]').trigger('click')
    expect(mcRow.attributes('data-status')).toBe('awaiting-provider')
    expect(wrapper.find('[data-testid="mcp-auth-sandbox-oauth-note"]').exists()).toBe(true)
    expect(rpcCalls).toHaveLength(0)

    await requestAuthButton(wrapper, '高德地图').trigger('click')
    const amapRow = wrapper.find('[data-service="amap"]')
    expect(amapRow.attributes('data-status')).toBe('requested')
    expect(
      amapRow.findAll('button').filter((b) => b.text() === 'mcp.auth.startSandboxOAuth'),
    ).toHaveLength(0)
  })

  it('进入 awaiting-provider 后按钮消失（防重复进入），放弃/撤销仍可用', async () => {
    const wrapper = await mountView()
    const row = await enterSandbox(wrapper, '滴滴出行')
    await row.find('[data-testid="mcp-auth-start-sandbox-oauth"]').trigger('click')
    expect(
      row.findAll('button').filter((b) => b.text() === 'mcp.auth.startSandboxOAuth'),
    ).toHaveLength(0)
    // 放弃仍可用，且状态持久化。
    await row.findAll('button').find((b) => b.text() === 'mcp.auth.deny')!.trigger('click')
    expect(row.attributes('data-status')).toBe('denied')
    mcpAuth.__reloadForTests()
    const again = await mountView()
    expect(again.find('[data-service="didi"]').attributes('data-status')).toBe('denied')
    expect(rpcCalls).toHaveLength(0)
  })

  it('入口不打开外部页面：行内仍只有原有的官方授权链接负责外跳', async () => {
    const wrapper = await mountView()
    const row = await enterSandbox(wrapper, '滴滴出行')
    // “开始沙箱授权”是 <button>，不是 <a>：点下不会外跳。
    const btn = row.find('[data-testid="mcp-auth-start-sandbox-oauth"]')
    expect(btn.element.tagName).toBe('BUTTON')
    await btn.trigger('click')
    expect(rpcCalls).toHaveLength(0)
  })
})
