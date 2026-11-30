// @vitest-environment happy-dom

import { createApp, nextTick } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'
import { useRpcStore } from '@/stores/rpc'
import McpView from './McpView.vue'

const mounted: Array<ReturnType<typeof createApp>> = []

afterEach(() => {
  mounted.splice(0).forEach((app) => app.unmount())
  document.body.innerHTML = ''
  vi.restoreAllMocks()
})

async function settle(times = 10) {
  for (let i = 0; i < times; i += 1) {
    await Promise.resolve()
    await nextTick()
  }
}

function pageText(root: HTMLElement): string {
  return (root.textContent || '').replace(/\s+/g, ' ').trim()
}

type Handler = (params?: Record<string, unknown>) => unknown

interface Harness {
  root: HTMLElement
  rpc: ReturnType<typeof useRpcStore>
  calls: Array<{ method: string; params?: Record<string, unknown> }>
}

async function mountMcp(handlers: Record<string, Handler>): Promise<Harness> {
  const pinia = createPinia()
  setActivePinia(pinia)
  const rpc = useRpcStore()
  rpc.state = 'connected'
  rpc.methods = ['mcp.servers.list', 'mcp.tools.list', 'mcp.servers.probe', 'plugins.mcp.list', 'plugins.mcp.call']
  vi.spyOn(rpc, 'waitForConnection').mockResolvedValue(undefined)
  vi.spyOn(rpc, 'supportsMethod').mockReturnValue(true)
  const calls: Harness['calls'] = []
  vi.spyOn(rpc, 'call').mockImplementation((async (method: string, params?: Record<string, unknown>) => {
    calls.push({ method, params })
    const handler = handlers[method]
    if (!handler) throw new Error(`unexpected rpc method: ${method}`)
    return handler(params)
  }) as typeof rpc.call)

  // 每次挂载前清掉上一用例遗留的持久化表单状态。
  sessionStorage.clear()
  const root = document.createElement('div')
  document.body.appendChild(root)
  const app = createApp(McpView)
  app.use(pinia)
  app.use(i18n)
  app.mount(root)
  mounted.push(app)
  await settle()
  return { root, rpc, calls }
}

function setInput(root: HTMLElement, ariaLabel: string, value: string) {
  const input = root.querySelector<HTMLInputElement>(`input[aria-label="${ariaLabel}"]`)
  expect(input, `missing input ${ariaLabel}`).not.toBeNull()
  input!.value = value
  input!.dispatchEvent(new Event('input'))
}

it('keeps official setup links separate from managed servers and tool calls', async () => {
  const { root, calls } = await mountMcp({
    'mcp.servers.list': () => ({ ok: true, servers: [], catalog: [] }),
    'plugins.mcp.list': () => ({ ok: true, plugins: [] }),
  })
  const guide = root.querySelector('details')!
  expect(Array.from(guide.querySelectorAll('a'), a => a.href)).toEqual([
    'https://mcp.didichuxing.com/api', 'https://open.mcd.cn/mcp/doc',
  ])
  expect(guide.textContent).toContain('read-only tools/call')
  expect(root.querySelector('[data-testid="mcp-servers-summary"]')?.textContent).toContain('Managed servers: 0')
  expect(calls.some(c => c.method === 'plugins.mcp.call')).toBe(false)
})

describe('McpView 空态真相 · 已连接插件进程与服务器列表', () => {
  it('does not render the no-servers empty state when a plugin MCP process is connected', async () => {
    const { root } = await mountMcp({
      'mcp.servers.list': () => ({ ok: true, servers: [], catalog: [] }),
      'plugins.mcp.list': () => ({
        ok: true,
        plugins: [{
          name: 'echo-mcp',
          declared: true,
          command: 'node',
          args: ['echo-mcp.js'],
          timeoutMs: 20_000,
          running: true,
          tools: ['echo'],
          error: null,
        }],
      }),
    })

    // 同屏已有 1 条已连接 MCP 进程时，不能再出现「未配置任何 MCP 服务器」空态。
    expect(root.querySelector('[data-testid="mcp-empty"]')).toBeNull()
    const summary = root.querySelector('[data-testid="mcp-servers-summary"]')
    expect(summary).not.toBeNull()
    expect(summary!.textContent).toContain('Managed servers: 0')
    expect(summary!.textContent).toContain('1 connected')
    expect(pageText(root)).not.toContain('No MCP servers configured')
  })
})

describe('McpView M5 · 就绪但 tools/call 失败', () => {
  it('downgrades the plugin row to warn instead of the healthy green state', async () => {
    const tools = Array.from({ length: 12 }, (_, i) => ({
      name: `tool_${i + 1}`,
      description: `description ${i + 1}`,
    }))
    const { root } = await mountMcp({
      'mcp.servers.list': () => ({ ok: true, servers: [], catalog: [] }),
      'plugins.mcp.list': () => ({
        ok: true,
        plugins: [{
          name: 'flaky',
          declared: true,
          command: 'node',
          args: [],
          timeoutMs: 20_000,
          running: true,
          tools: ['do_work'],
          error: null,
        }],
      }),
      'plugins.mcp.call': () => ({
        ok: true,
        name: 'flaky',
        tool: 'do_work',
        result: {
          content: [{ type: 'text', text: 'upstream exploded' }],
          isError: true,
        },
      }),
      'mcp.servers.probe': () => ({ ok: true, tools }),
    })

    setInput(root, 'plugins.mcp.call name', 'flaky')
    setInput(root, 'plugins.mcp.call tool', 'do_work')
    await nextTick()
    const callButton = Array.from(root.querySelectorAll('button'))
      .find((button) => button.textContent?.trim() === 'plugins.mcp.call')
    expect(callButton).toBeTruthy()
    callButton!.click()
    await settle()

    const text = pageText(root)
    expect(text).toContain('Reachable · call failed')
    expect(text).toContain('upstream exploded')
    expect(text).toContain('Retry call')

    const row = root.querySelector('.mcp-table tbody tr')
    expect(row).not.toBeNull()
    expect(row!.textContent).toContain('Reachable · call failed')
    // 反向断言：整页不得再把这一行渲染成健康/运行中。
    expect(row!.querySelector('.mcp-badge--ok')).toBeNull()
    expect(text).not.toContain('Running')
  })

  it('retries the failed call with the same tool and arguments', async () => {
    const { root, calls } = await mountMcp({
      'mcp.servers.list': () => ({ ok: true, servers: [], catalog: [] }),
      'plugins.mcp.list': () => ({
        ok: true,
        plugins: [{
          name: 'flaky',
          declared: true,
          command: 'node',
          args: [],
          timeoutMs: 20_000,
          running: true,
          tools: ['do_work'],
          error: null,
        }],
      }),
      'plugins.mcp.call': () => ({
        ok: true,
        name: 'flaky',
        tool: 'do_work',
        result: { content: [{ type: 'text', text: 'still broken' }], isError: true },
      }),
    })

    setInput(root, 'plugins.mcp.call name', 'flaky')
    setInput(root, 'plugins.mcp.call tool', 'do_work')
    await nextTick()
    Array.from(root.querySelectorAll('button'))
      .find((button) => button.textContent?.trim() === 'plugins.mcp.call')!
      .click()
    await settle()

    const retry = Array.from(root.querySelectorAll('button'))
      .find((button) => button.textContent?.trim() === 'Retry call')
    expect(retry).toBeTruthy()
    retry!.click()
    await settle()

    const callCalls = calls.filter((entry) => entry.method === 'plugins.mcp.call')
    expect(callCalls).toHaveLength(2)
    expect(callCalls[1].params).toMatchObject({ name: 'flaky', tool: 'do_work' })
  })
})

describe('McpView M7 · 工具数超预算被裁剪', () => {
  it('shows shown/total · trimmed, hides the overflow until expanded, and never turns green', async () => {
    const tools = Array.from({ length: 12 }, (_, i) => ({
      name: `tool_${i + 1}`,
      description: `description ${i + 1}`,
    }))
    const { root } = await mountMcp({
      'mcp.servers.list': () => ({
        ok: true,
        servers: [{ name: 'toolsy', command: 'node', args: [], env: [], enabled: true }],
        catalog: [],
      }),
      'plugins.mcp.list': () => ({ ok: true, plugins: [] }),
      'mcp.servers.probe': () => ({ ok: true, tools }),
    })

    const probe = root.querySelector<HTMLButtonElement>('.mcp-table tbody tr .mcp-actions button')
    expect(probe).not.toBeNull()
    probe!.click()
    await settle()

    let text = pageText(root)
    expect(text).toContain('8/12 tools · trimmed')
    expect(text).toContain('Display budget is 8 per server')
    expect(text).toContain('tool_8')
    expect(text).not.toContain('tool_12')
    // 反向断言：裁剪后整页不得出现 ok 绿色徽标。
    expect(root.querySelector('.mcp-badge--ok')).toBeNull()

    const showAll = Array.from(root.querySelectorAll('button'))
      .find((button) => button.textContent?.trim() === 'Show all (12)')
    expect(showAll).toBeTruthy()
    showAll!.click()
    await nextTick()

    text = pageText(root)
    expect(text).toContain('tool_12')
    expect(text).toContain('Collapse')
  })
})

describe('McpView M8 · 需要 DSN', () => {
  it('renders a neutral pending badge and disables probing', async () => {
    const { root } = await mountMcp({
      'mcp.servers.list': () => ({
        ok: true,
        servers: [{ name: 'postgres', command: 'uvx postgres-mcp', args: [], env: [], enabled: true }],
        catalog: [{
          id: 'postgres',
          needsTarget: 'database_unreachable',
          requires: { secrets: [] },
        }],
      }),
      'plugins.mcp.list': () => ({ ok: true, plugins: [] }),
    })

    const text = pageText(root)
    expect(text).toContain('DSN required')
    expect(text).toContain('Not configured · probe disabled')
    // 反向断言：不能把「待配置」渲染成连接失败，也不能出现绿色就绪。
    expect(root.querySelector('.mcp-badge--err')).toBeNull()
    expect(root.querySelector('.mcp-badge--ok')).toBeNull()

    const rowProbe = root.querySelector<HTMLButtonElement>('.mcp-table tbody tr .mcp-actions button')
    expect(rowProbe).not.toBeNull()
    expect(rowProbe!.disabled).toBe(true)
    expect(rowProbe!.getAttribute('title'))
      .toBe('DSN required: probe stays disabled until it is configured (secrets are write-only)')

    const bulk = Array.from(root.querySelectorAll<HTMLButtonElement>('button'))
      .filter((button) => button.textContent?.trim() === 'Probe all')
    expect(bulk.length).toBeGreaterThan(0)
    for (const button of bulk) expect(button.disabled).toBe(true)
  })
})
