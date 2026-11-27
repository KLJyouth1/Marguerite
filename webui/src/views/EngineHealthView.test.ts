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

function installDefaults(overrides: Record<string, () => unknown> = {}) {
  h.call.mockImplementation(async (method: string) => {
    if (overrides[method]) return overrides[method]()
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

async function mountView(overrides: Record<string, () => unknown> = {}): Promise<HTMLElement> {
  installDefaults(overrides)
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
  localStorage.removeItem('marguerite-diagnostics-timeout-ms')
  vi.clearAllMocks()
})

describe('EngineHealthView business failures', () => {
  it('health 打开挂住：整页不阻塞，只有该数据源一行标超时', async () => {
    // 超时上限压到 50ms，用例不必真的等 10s；`health` 的 promise 永不 resolve，
    // 等价于「侧车 SQLite open 挂住 10s 以上」——没有逐条超时的话，Promise.all
    // 永远不 settle，页面会一直停在空态。
    localStorage.setItem('marguerite-diagnostics-timeout-ms', '50')
    const el = await mountView({ health: () => new Promise(() => {}) })

    await new Promise(resolve => setTimeout(resolve, 200))
    await flush()

    // 页面主体已可用：另外五个数据源照常渲染（它们与 health 并行，不等它）。
    expect(el.textContent).toContain(i18n.global.t('engineHealth.profilesTitle'))
    // 该行显示失败态：标出是哪个数据源、为什么没拿到。
    const row = el.querySelector('[data-testid="engine-load-failure-health"]')
    expect(row?.textContent).toContain('health')
    const timeoutText = (i18n.global.t as (key: string, params?: Record<string, unknown>) => string)(
      'engineHealth.diagnostics.timeoutAfter',
      { ms: 50 },
    )
    expect(row?.textContent).toContain(timeoutText)
    // 失败只降级到该行，不冒充整页错误。
    expect(el.querySelector('.engine-error')).toBeNull()
  })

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
    clickButton(routerCard, i18n.global.t('engineHealth.tools.viewRouter'))
    await flush()

    expect(h.call).toHaveBeenCalledWith('capability.router.report', { session: 'session-1', limit: 10 })
    expect(routerCard.querySelector('pre')?.textContent).toContain('"chosen":"fast"')
    expect(routerCard.querySelector('[data-testid="engine-capability-router-report-empty"]')).toBeNull()

    const energyCard = el.querySelector<HTMLElement>('[data-testid="engine-budget-energy-report"]')!
    clickButton(energyCard, i18n.global.t('engineHealth.tools.viewLedger'))
    await flush()

    expect(
      energyCard.querySelector('[data-testid="engine-budget-energy-report-empty"]')?.textContent?.trim(),
    ).toBe(i18n.global.t('engineHealth.liveReportEmpty'))
  })

  it('长时任务表显示静默档位，并区分「活着没输出」与「进程已死」', async () => {
    const t = (key: string, params?: Record<string, unknown>) =>
      (i18n.global.t as (key: string, params?: Record<string, unknown>) => string)(key, params)
    const base = {
      goal: '任务', startedAtMs: 1, lastHeartbeatMs: 1,
      retryCount: 0, maxRetries: 3, checkpoints: [],
    }
    const el = await mountView({
      'long_running.list': () => ({
        tasks: [
          { ...base, taskId: 't-poke', status: 'running', silentSeconds: 900, silenceLevel: 'poke', processAlive: true },
          { ...base, taskId: 't-stuck', status: 'running', silentSeconds: 1800, silenceLevel: 'stuck', processAlive: false },
          { ...base, taskId: 't-active', status: 'running', silentSeconds: 12, silenceLevel: 'active', processAlive: true },
          { ...base, taskId: 't-done', status: 'completed', silentSeconds: 7200, silenceLevel: 'active', processAlive: false },
        ],
      }),
    })

    // 活着但没输出：显示「该催」+ 秒数 + 进程仍在运行，不能说成进程已死。
    const poke = el.querySelector('[data-testid="silence-t-poke"]')!
    expect(poke.textContent).toContain(t('engineHealth.silencePoke'))
    expect(poke.textContent).toContain(t('engineHealth.silenceSeconds', { seconds: 900 }))
    expect(poke.textContent).toContain(t('engineHealth.silenceAlive'))
    expect(poke.textContent).not.toContain(t('engineHealth.silenceDead'))

    // 进程已死：显示「卡死」+ 进程已死，且标 warn。
    const stuck = el.querySelector('[data-testid="silence-t-stuck"]')!
    expect(stuck.textContent).toContain(t('engineHealth.silenceStuck'))
    expect(stuck.textContent).toContain(t('engineHealth.silenceDead'))
    expect(stuck.textContent).not.toContain(t('engineHealth.silenceAlive'))
    expect(stuck.className).toContain('engine-silence--warn')

    expect(el.querySelector('[data-testid="silence-t-active"]')?.textContent)
      .toContain(t('engineHealth.silenceActive'))

    // 已结束任务不能把「进程已死」冒充成异常：静默状态不适用，只显示破折号。
    const done = el.querySelector('[data-testid="silence-t-done"]')!
    expect(done.textContent?.trim()).toBe('—')
    expect(done.textContent).not.toContain(t('engineHealth.silenceDead'))

    // 用户只看到人话，看不到 RPC 里的枚举码。
    expect(el.textContent).not.toContain('tool_retry')
    expect(el.textContent).not.toContain('process_gone')
  })
})

describe('EngineHealthView wiring diagnostics (mcp.servers.status / code.reuse.decisions)', () => {
  it('MCP 宿主运行态：渲染 name/endpoint/statusText/pid/idle/tools/lastError 与诚实性注记', async () => {
    const el = await mountView({
      'mcp.servers.status': () => ({
        ok: true,
        callVerified: false,
        note: 'handshake passed; calls not verified',
        servers: [
          {
            name: 'local', endpoint: 'stdio://node', enabled: true, running: true, ready: true,
            pid: 4321, initializeCount: 3, generation: 1, idleSecs: 12, lastError: null,
            tools: ['a', 'b'], callVerified: false, status: 'ready', statusText: 'ready (calls unverified)',
          },
          {
            name: 'dead', endpoint: null, enabled: true, running: false, ready: false,
            pid: null, initializeCount: null, generation: null, idleSecs: null, lastError: 'spawn ENOENT',
            tools: [], callVerified: false, status: 'failed', statusText: 'failed to start',
          },
        ],
      }),
    })
    expect(h.call).toHaveBeenCalledWith('mcp.servers.status', {})

    const live = el.querySelector('[data-testid="mcp-host-local"]')!
    expect(live.textContent).toContain('local')
    expect(live.textContent).toContain('stdio://node')
    expect(live.textContent).toContain('ready (calls unverified)')
    expect(live.textContent).toContain('4321')
    expect(live.textContent).toContain('12s')
    expect(live.querySelectorAll('td')[4].textContent?.trim()).toBe('2') // tools.length

    // 未启动/失败行：pid 与 idle 为 null 时显示破折号，不伪造 0；lastError 如实展示。
    const dead = el.querySelector('[data-testid="mcp-host-dead"]')!
    expect(dead.textContent).toContain('failed to start')
    expect(dead.textContent).toContain('spawn ENOENT')
    expect(dead.textContent).toContain('—')
    expect(dead.className).not.toContain('engine-io--warn') // 行本身不带；状态格才带
    expect(dead.querySelector('.engine-io--warn')?.textContent).toContain('failed to start')

    expect(el.querySelector('[data-testid="engine-mcp-host-status-note"]')?.textContent)
      .toContain('handshake passed; calls not verified')
    expect(el.querySelector('[data-testid="engine-mcp-host-status-error"]')).toBeNull()
  })

  it('MCP 宿主 ok:false：本卡标错误，不牵连其它数据源', async () => {
    const el = await mountView({
      'mcp.servers.status': () => ({ ok: false, error: 'host unavailable' }),
    })
    const error = el.querySelector('[data-testid="engine-mcp-host-status-error"]')!
    expect(error.textContent).toContain('host unavailable')
    expect(el.querySelector('[data-testid="mcp-host-local"]')).toBeNull()
    expect(el.querySelector('.engine-error')).toBeNull()
  })

  it('复用决策审计：渲染 skill/decision/exemption/hits/reason+证据/时间，blocked 标 warn', async () => {
    const el = await mountView({
      'code.reuse.decisions': () => ({
        count: 2,
        items: [
          {
            id: 1, skill: 'pdf', decision: 'reuse', exemption: 'none', reason: 'catalog hit',
            query: 'pdf merge', keywords: ['pdf'], hitCount: 3, topHits: ['pdf-tools', 'pdf-merge'],
            createdAt: 1700000000,
          },
          {
            id: 2, skill: 'xlsx', decision: 'blocked', exemption: 'user_request', reason: 'high risk',
            query: 'xlsx', keywords: [], hitCount: 0, topHits: [], createdAt: 0,
          },
        ],
      }),
    })
    expect(h.call).toHaveBeenCalledWith('code.reuse.decisions', { limit: 20 })

    const reuse = el.querySelector('[data-testid="reuse-decision-1"]')!
    expect(reuse.textContent).toContain('pdf')
    expect(reuse.textContent).toContain('reuse')
    expect(reuse.textContent).toContain('none')
    expect(reuse.textContent).toContain('3')
    expect(reuse.textContent).toContain('catalog hit')
    expect(reuse.textContent).toContain('pdf merge → pdf-tools, pdf-merge')
    expect(reuse.textContent).toContain('2023-11-14 22:13:20')
    expect(reuse.querySelector('.engine-io--reuse')?.textContent).toContain('reuse')

    const blocked = el.querySelector('[data-testid="reuse-decision-2"]')!
    expect(blocked.textContent).toContain('xlsx')
    expect(blocked.textContent).toContain('user_request')
    expect(blocked.textContent).toContain('high risk')
    expect(blocked.textContent).toContain('xlsx → —') // topHits 空显示破折号
    expect(blocked.textContent).toContain('—') // createdAt=0 不伪造 1970
    expect(blocked.querySelector('.engine-io--warn')?.textContent).toContain('blocked')
  })

  it('复用决策 resolve 形态 error：显式标错误，不冒充「没有决策记录」', async () => {
    const el = await mountView({
      'code.reuse.decisions': () => ({ items: [], count: 0, error: 'codeintel offline' }),
    })
    const error = el.querySelector('[data-testid="engine-reuse-decisions-error"]')!
    expect(error.textContent).toContain('code.reuse.decisions: codeintel offline')
    expect(el.querySelector('[data-testid="engine-reuse-decisions-empty"]')).toBeNull()
    expect(el.querySelector('[data-testid="reuse-decision-1"]')).toBeNull()
  })
})
