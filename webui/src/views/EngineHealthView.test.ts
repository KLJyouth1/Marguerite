// @vitest-environment happy-dom
import { createApp, nextTick, ref, type App } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'

const h = vi.hoisted(() => ({
  call: null as unknown as ReturnType<typeof vi.fn>,
}))

vi.mock('@/stores/rpc', async () => {
  const { reactive } = await import('vue')
  const call = vi.fn()
  h.call = call
  return {
    useRpcStore: () => reactive({
      call,
      state: 'connected',
      isConnected: true,
      waitForConnection: vi.fn(async () => undefined),
      supportsMethod: (method: string) =>
        method === 'capability.router.report' || method === 'budget.energy.report',
      on: () => () => {},
    }),
  }
})

vi.mock('@/composables/useActiveMode', () => ({
  useActiveMode: () => ({ activeMode: ref(null) }),
  switchActiveMode: vi.fn(),
}))

import EngineHealthView from './EngineHealthView.vue'

let app: App<Element> | null = null
const flush = () => new Promise(resolve => setTimeout(resolve, 0))

function installDefaults() {
  h.call.mockImplementation(async (method: string) => {
    switch (method) {
      case 'runtime.status': return []
      case 'models.profiles.list': return { ok: true, active: null, copilot: null, profiles: [] }
      case 'plans.capabilities': return { stats: { total: 0, real: 0, partial: 0, implemented: 0, narrative: 0 }, narrativeIds: [] }
      case 'mcp.servers.list': return { ok: true, servers: [] }
      case 'long_running.list': return { tasks: [] }
      case 'health': return {}
      case 'models.config_path': return { ok: true, path: 'D:/cfg/models.json', exists: true }
      case 'artifacts.open_in_system': return { code: 1502, message: 'launch denied', data: null }
      case 'mcp.servers.add': return { ok: false, error: 'duplicate server' }
      default: return {}
    }
  })
}

async function mountView(): Promise<HTMLElement> {
  installDefaults()
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(EngineHealthView)
  app.use(i18n)
  app.mount(el)
  await nextTick()
  await flush()
  return el
}

function clickButton(el: HTMLElement, label: string): void {
  const button = [...el.querySelectorAll('button')]
    .find(candidate => candidate.textContent?.trim() === label)
  if (!button) throw new Error(`button not found: ${label}`)
  button.click()
}

function setInput(input: HTMLInputElement, value: string): void {
  input.value = value
  input.dispatchEvent(new Event('input', { bubbles: true }))
}

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.clearAllMocks()
})

describe('EngineHealthView business failures', () => {
  it('打开模型配置 code!=0：展示后端 message，不清空错误', async () => {
    const el = await mountView()
    clickButton(el, i18n.global.t('engineHealth.openConfig'))
    await flush()

    expect(el.querySelector('.engine-error')?.textContent).toContain('launch denied')
  })

  it('新增 MCP ok:false：显示 error 且保留表单输入', async () => {
    const el = await mountView()
    const name = el.querySelector<HTMLInputElement>(`input[placeholder="${i18n.global.t('engineHealth.mcpNamePlaceholder')}"]`)!
    const command = el.querySelector<HTMLInputElement>(`input[placeholder="${i18n.global.t('engineHealth.mcpCommandPlaceholder')}"]`)!
    setInput(name, 'local')
    setInput(command, 'node server.js')
    await nextTick()
    const form = command.closest('.engine-form') as HTMLElement
    clickButton(form, i18n.global.t('engineHealth.add'))
    await flush()

    expect(h.call).toHaveBeenCalledWith('mcp.servers.add', {
      name: 'local', url: '', command: 'node server.js',
    })
    expect(el.textContent).toContain('duplicate server')
    expect(name.value).toBe('local')
    expect(command.value).toBe('node server.js')
  })

  it('只读报告：有数据渲染 JSON，空返回明说「后端未返回」', async () => {
    const el = await mountView()
    h.call.mockImplementation(async (method: string) =>
      method === 'capability.router.report'
        ? { ok: true, decisions: [{ chosen: 'fast' }] }
        : {},
    )

    const routerCard = el.querySelector<HTMLElement>('[data-testid="engine-capability-router-report"]')!
    setInput(routerCard.querySelector<HTMLInputElement>('input')!, 'session-1')
    await nextTick()
    clickButton(routerCard, 'capability.router.report')
    await flush()

    expect(h.call).toHaveBeenCalledWith('capability.router.report', { session: 'session-1', limit: 10 })
    expect(routerCard.querySelector('pre')?.textContent).toContain('"chosen":"fast"')
    expect(routerCard.querySelector('[data-testid="engine-capability-router-report-empty"]')).toBeNull()

    const energyCard = el.querySelector<HTMLElement>('[data-testid="engine-budget-energy-report"]')!
    clickButton(energyCard, 'budget.energy.report')
    await flush()

    expect(
      energyCard.querySelector('[data-testid="engine-budget-energy-report-empty"]')?.textContent?.trim(),
    ).toBe(i18n.global.t('engineHealth.liveReportEmpty'))
  })
})
