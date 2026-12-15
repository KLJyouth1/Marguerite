// @vitest-environment happy-dom
import { describe, it, expect, beforeEach, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { nextTick } from 'vue'

/* ── 官方托管 MCP：预设 endpoint / Key 不落盘 / 握手失败展示真实错误码 ──
   链路事实：浏览器不能直连官方端点（server/app 无 CORSMiddleware），
   所以诊断走网关 `mcp.servers.probe`（真发 initialize + tools/list），
   Key 经 `mcp.servers.add` 的 `bearerToken` 交给网关加密台账。 */

const rpcCalls: Array<{ method: string; params: unknown }> = []
let rpcHandler: (method: string, params: unknown) => unknown = () => ({})
let siteBaseUrl = 'https://mg.example.com'

vi.mock('vue-i18n', () => ({
  useI18n: () => ({
    t: (key: string) => key,
    te: () => true,
    locale: { value: 'zh-Hans' },
  }),
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    call: async (method: string, params: unknown) => {
      rpcCalls.push({ method, params })
      return rpcHandler(method, params)
    },
    waitForConnection: async () => {},
    connected: true,
    supportsMethod: (m: string) => m.startsWith('mcp.'),
    status: { connected: true },
    disconnect: () => {},
  }),
}))

vi.mock('@/composables/useConfirm', () => ({
  useConfirm: () => ({ confirm: vi.fn().mockResolvedValue(true) }),
}))

vi.mock('@/platform', () => ({
  usePlatform: () => ({
    license: {
      getStatus: async () => (
        siteBaseUrl ? { siteBaseUrl, state: 'active' } : { state: 'unavailable' }
      ),
    },
  }),
}))

import McpView from './McpView.vue'

const SECRET = 'mgmcp_alice_s3cr3tvalue'

function storageDump(store: Storage): string {
  const out: string[] = []
  for (let i = 0; i < store.length; i++) {
    const k = store.key(i)
    if (k) out.push(`${k}=${store.getItem(k)}`)
  }
  return out.join('|')
}

async function openForm() {
  const wrapper = mount(McpView, {
    global: { stubs: { McpCatalog: true, Icon: true } },
  })
  await nextTick()
  await Promise.resolve()
  await nextTick()
  await wrapper.find('.control-stage__actions .btn--primary').trigger('click')
  await nextTick()
  return wrapper
}

function urlInput(wrapper: ReturnType<typeof mount>) {
  return wrapper.find('input[placeholder="mcp.page.urlPlaceholder"]')
}

describe('McpView · 官方托管 MCP', () => {
  beforeEach(() => {
    rpcCalls.length = 0
    siteBaseUrl = 'https://mg.example.com'
    rpcHandler = () => ({})
    localStorage.clear()
    sessionStorage.clear()
  })

  it('预设选中后 endpoint 填成站点 /api/mcp/v1，且不硬编码本机路径', async () => {
    const wrapper = await openForm()
    await wrapper.find('[data-testid="mcp-official-preset"]').trigger('click')
    await nextTick()

    expect((urlInput(wrapper).element as HTMLInputElement).value)
      .toBe('https://mg.example.com/api/mcp/v1')
    expect((wrapper.find('input[placeholder="mcp.page.namePlaceholder"]')
      .element as HTMLInputElement).value).toBe('marguerite-official')
    expect(urlInput(wrapper).attributes('placeholder')).not.toContain('127.0.0.1')
  })

  it('站点 base 不可用时如实提示，不伪造 endpoint', async () => {
    siteBaseUrl = ''
    const wrapper = await openForm()
    await wrapper.find('[data-testid="mcp-official-preset"]').trigger('click')
    await nextTick()

    expect((urlInput(wrapper).element as HTMLInputElement).value).toBe('')
    expect(wrapper.find('[data-testid="mcp-official-notice"]').text())
      .toContain('mcp.official.siteBaseMissing')
  })

  it('Key 只驻留内存：不落盘、不进 DOM 文本、不进错误提示', async () => {
    rpcHandler = (method) => {
      if (method === 'mcp.servers.probe') {
        return { ok: true, endpoint: 'https://mg.example.com/api/mcp/v1', tools: [], callVerified: true }
      }
      return { ok: true }
    }
    const wrapper = await openForm()
    await wrapper.find('[data-testid="mcp-official-preset"]').trigger('click')
    const keyInput = wrapper.find('[data-testid="mcp-official-key"]')
    await keyInput.setValue(SECRET)
    // 显隐切换：默认遮蔽
    expect(keyInput.attributes('type')).toBe('password')
    await wrapper.find('[data-testid="mcp-official-key-toggle"]').trigger('click')
    expect(wrapper.find('[data-testid="mcp-official-key"]').attributes('type')).toBe('text')

    await wrapper.find('[data-testid="mcp-official-diagnose"]').trigger('click')
    await nextTick()
    await Promise.resolve()
    await nextTick()

    // Key 确实交给了网关（否则功能是假的）
    const add = rpcCalls.find(c => c.method === 'mcp.servers.add')
    expect((add?.params as Record<string, unknown>)?.bearerToken).toBe(SECRET)

    // 落盘断言：localStorage / sessionStorage 都不含明文
    expect(storageDump(localStorage)).not.toContain(SECRET)
    expect(storageDump(sessionStorage)).not.toContain(SECRET)
    // DOM 文本与整棵渲染树都不含明文（成功后内存里的 Key 已清空）
    expect(wrapper.text()).not.toContain(SECRET)
    expect(wrapper.html()).not.toContain(SECRET)
    expect((wrapper.find('[data-testid="mcp-official-key"]').element as HTMLInputElement).value)
      .toBe('')
  })

  it('握手失败时展示真实错误码 INSUFFICIENT_SCOPE，不伪造成功', async () => {
    rpcHandler = (method) => {
      if (method === 'mcp.servers.probe') {
        return {
          ok: false,
          code: 'MCP_PROBE_FAILED',
          error: '探测 marguerite-official 失败：HTTP 403 (INSUFFICIENT_SCOPE)',
        }
      }
      return { ok: true }
    }
    const wrapper = await openForm()
    await wrapper.find('[data-testid="mcp-official-preset"]').trigger('click')
    await wrapper.find('[data-testid="mcp-official-diagnose"]').trigger('click')
    await nextTick()
    await Promise.resolve()
    await nextTick()

    const card = wrapper.find('[data-testid="mcp-official-result"]')
    expect(card.attributes('data-ok')).toBe('false')
    expect(wrapper.find('[data-testid="mcp-official-code"]').text()).toContain('INSUFFICIENT_SCOPE')
    expect(wrapper.find('[data-testid="mcp-official-error"]').text()).toContain('HTTP 403')
    expect(wrapper.text()).not.toContain('mcp.official.resultOk')
  })

  it('握手成功时列出工具与对应 scope', async () => {
    rpcHandler = (method) => {
      if (method === 'mcp.servers.probe') {
        return {
          ok: true,
          endpoint: 'https://mg.example.com/api/mcp/v1',
          callVerified: true,
          tools: [
            { name: 'market.daily_bars', description: '日线' },
            { name: 'backtest.sma', description: '回测' },
            { name: 'some.unknown_tool', description: '?' },
          ],
        }
      }
      return { ok: true }
    }
    const wrapper = await openForm()
    await wrapper.find('[data-testid="mcp-official-preset"]').trigger('click')
    await wrapper.find('[data-testid="mcp-official-diagnose"]').trigger('click')
    await nextTick()
    await Promise.resolve()
    await nextTick()

    const card = wrapper.find('[data-testid="mcp-official-result"]')
    expect(card.attributes('data-ok')).toBe('true')
    const text = card.text()
    expect(text).toContain('market.daily_bars')
    expect(text).toContain('market.read')
    expect(text).toContain('backtest.sma')
    expect(text).toContain('backtest.run')
    // 未登记的工具如实标「未知」，不猜 scope
    expect(text).toContain('mcp.official.scopeUnknown')
  })
})
