// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { App } from 'vue'

// 与 core 的 handler 逐字段对齐的夹具（形状来源见各 RPC 实现）：
// - health            core/src/gateway/system.rs::health
// - events.health     core/src/gateway/methods.rs::events_health
// - taskBall.status   core/src/gateway/task_ball.rs::status
// - run.liveness.list core/src/gateway/liveness_rpc.rs::run_liveness_list
// - harness.status    core/src/gateway/harness_rpc.rs::harness_status
// - usage.status      core/src/usage/mod.rs::status
// - window.monitors / window.list / window.open  core/src/gateway/window_host.rs
// - mcp.servers.status  core/src/mcp/*.rs
// - plugins.list        core/src/gateway/fleet.rs
// - models.list         core/src/gateway/models.rs::models_list
// - host.metrics        core/src/gateway/system.rs::host_metrics

const ALL_METHODS = [
  'health',
  'events.health',
  'taskBall.status',
  'run.liveness.list',
  'harness.status',
  'usage.status',
  'window.monitors',
  'window.list',
  'window.open',
  'mcp.servers.status',
  'plugins.list',
  'models.list',
  'host.metrics',
]

const mounted: Array<{ app: App; el: HTMLElement }> = []

function healthResponse() {
  return {
    status: 'ok',
    engine: 'rust',
    protocol: 3,
    version: '0.2.25',
    uptime_ms: 3_723_000,
    data_dir: 'C:\\Users\\Administrator\\AppData\\Local\\Marguerite',
    api_key_configured: true,
    config_degraded: false,
    config_error: null,
    sidecar: {
      python: 'C:\\Python314\\python.exe',
      pyengine_src: 'D:\\repo\\pyengine\\src',
      missing: ['numpy'],
      degraded: true,
      reason: 'local_ml_router_disabled',
    },
    io: { process_writes: { count: 12, bytes: 4096, scope: 'json_append_exits' } },
  }
}

function eventsResponse() {
  return {
    ok: true,
    droppedEvents: 2,
    terminalLostEvents: 1,
    pendingTerminalResends: 0,
    subscribers: 3,
    historyLen: 7,
    historyCapacity: 512,
    subscriberBufferCapacity: 256,
    maxTerminalResendsInFlight: 4,
    respChannel: { capacity: 128, overflowDropped: 5 },
  }
}

function taskBallResponse() {
  return {
    ok: true,
    exists: true,
    enabled: true,
    pending: 2,
    notifications: [
      { session: 'sess-a', title: 'Build report', status: 'done', severity: 'info', at: 1 },
    ],
    floating: true,
    label: 'task-ball',
  }
}

function runsResponse() {
  return {
    ok: true,
    total: 2,
    cards: [
      {
        runId: 'run-a',
        parentRunId: null,
        kind: 'subagent',
        state: 'running',
        badge: 'green',
        stallCode: null,
        silenceSeconds: 5,
        thresholdMs: 600_000,
        percent: 40,
        step: 2,
        stepsTotal: 5,
        noEvidence: false,
        isTerminal: false,
        actions: ['terminate'],
      },
      {
        runId: 'run-b',
        parentRunId: 'run-a',
        kind: 'main',
        state: 'stalled',
        badge: 'red',
        stallCode: 'RUN_STALLED',
        stallReason: 'idle=1200000ms threshold=600000ms',
        silenceSeconds: 1200,
        thresholdMs: 600_000,
        percent: null,
        step: null,
        stepsTotal: null,
        noEvidence: true,
        isTerminal: false,
        actions: ['terminate', 'reassign'],
      },
    ],
  }
}

function harnessResponse() {
  return {
    ok: true,
    workspace: 'D:\\repo',
    workspaceExists: true,
    dataDir: 'C:\\data',
    dataDirExists: false,
    facade: { wiring: 'wired', wired: true },
    subagents: { maxConcurrent: 3, budgetPerSubagent: 20000, timeoutSecs: 300 },
    routing: { policy: 'balanced', policies: ['balanced'] },
    hooks: [{ phase: 'pre_tool_call', count: 1, names: ['workspace_guard'] }],
    capabilities: [],
    capabilityCounts: { stable: 12, beta: 3, experimental: 1 },
    ledger: {
      available: true,
      enabled: true,
      path: 'C:\\data\\harness.db',
      schemaVersion: 3,
      runs: 9,
      items: 40,
      bytes: 2048,
    },
    problems: ['数据目录不存在：C:\\data'],
  }
}

function usageResponse() {
  return {
    totalTokens: 1234,
    totalInputTokens: 1000,
    totalOutputTokens: 234,
    totalSessions: 2,
    sessions: [
      { session: 'sess-a', model: 'deepseek-chat', calls: 2, totalTokens: 700, costUsd: 0.01 },
      { session: 'sess-b', model: 'deepseek-chat', calls: 1, totalTokens: 534, costUsd: null },
    ],
    runs: 3,
    models: [
      { model: 'deepseek-chat', calls: 3, prompt_tokens: 1000, completion_tokens: 234, total_tokens: 1234 },
    ],
    since: 1_700_000_000_000,
  }
}

function monitorsResponse() {
  return {
    ok: true,
    count: 2,
    monitors: [
      {
        index: 0,
        name: 'Primary',
        primary: true,
        position: { x: 0, y: 0 },
        size: { width: 1920, height: 1080 },
        scaleFactor: 1,
        workArea: { x: 0, y: 0, width: 1920, height: 1032 },
      },
      {
        index: 1,
        name: 'Side',
        primary: false,
        position: { x: 1920, y: 0 },
        size: { width: 2560, height: 1440 },
        scaleFactor: 1.25,
        workArea: { x: 1920, y: 0, width: 2560, height: 1400 },
      },
    ],
  }
}

function windowsResponse() {
  return {
    ok: true,
    count: 2,
    windows: [
      {
        label: 'main',
        title: 'Marguerite',
        route: '/control/chat',
        visible: true,
        alwaysOnTop: false,
        monitor: 0,
        position: { x: 0, y: 0 },
        size: { width: 1280, height: 800 },
      },
      {
        label: 'view-deck',
        title: 'Marguerite /deck',
        route: '/control/deck',
        visible: true,
        alwaysOnTop: false,
        monitor: null,
        position: null,
        size: null,
      },
    ],
  }
}

function mcpStatusResponse() {
  return {
    ok: true,
    servers: [
      {
        name: 'filesystem',
        endpoint: 'stdio://fs',
        enabled: true,
        running: true,
        ready: true,
        pid: 4242,
        initializeCount: 1,
        generation: 1,
        idleSecs: 12,
        lastError: null,
        tools: ['read_file'],
        callVerified: false,
        status: 'ready',
        statusText: 'ready',
      },
      {
        name: 'browser',
        endpoint: 'stdio://browser',
        enabled: true,
        running: false,
        ready: false,
        pid: null,
        initializeCount: 0,
        generation: 0,
        idleSecs: 0,
        lastError: 'spawn failed',
        tools: [],
        callVerified: false,
        status: 'error',
        statusText: 'spawn failed',
      },
    ],
    callVerified: false,
    note: 'callVerified requires one real tools/call',
  }
}

function pluginsResponse() {
  return {
    plugins: [
      { name: 'search', description: 'web search', group: 'tools', tier: 'core', maturity: 'stable' },
      { name: 'vision', description: 'image understanding', group: 'tools', tier: 'pro', maturity: 'beta' },
    ],
    total: 2,
  }
}

function modelsResponse() {
  return {
    ok: true,
    source: 'rust',
    current: {
      provider: 'deepseek',
      model: 'deepseek-chat',
      baseUrl: 'https://api.deepseek.com',
      apiKeyConfigured: true,
      source: 'models.json:active',
    },
    models: [],
    profiles: [],
  }
}

function hostMetricsResponse() {
  return {
    available: true,
    pid: 4242,
    rss_bytes: 134_217_728,
    rss_mb: 128,
    sampled_at_ms: 1_700_000_000_000,
    uptime_ms: 3_600_000,
  }
}

function defaultFixtures(method: string): unknown {
  switch (method) {
    case 'health': return healthResponse()
    case 'events.health': return eventsResponse()
    case 'taskBall.status': return taskBallResponse()
    case 'run.liveness.list': return runsResponse()
    case 'harness.status': return harnessResponse()
    case 'usage.status': return usageResponse()
    case 'window.monitors': return monitorsResponse()
    case 'window.list': return windowsResponse()
    case 'mcp.servers.status': return mcpStatusResponse()
    case 'plugins.list': return pluginsResponse()
    case 'models.list': return modelsResponse()
    case 'host.metrics': return hostMetricsResponse()
    default: return { ok: true }
  }
}

interface MountOptions {
  methods?: string[]
  call?: ReturnType<typeof vi.fn>
}

async function settle(): Promise<void> {
  for (let i = 0; i < 8; i++) await Promise.resolve()
  await new Promise(resolve => setTimeout(resolve, 10))
}

async function waitForText(el: HTMLElement, text: string): Promise<void> {
  await vi.waitFor(() => {
    expect(el.textContent).toContain(text)
  }, { timeout: 1000, interval: 10 })
}

async function mountDeck(options: MountOptions = {}) {
  vi.resetModules()
  document.body.innerHTML = ''
  const methods = options.methods ?? ALL_METHODS
  const call = options.call ?? vi.fn(async (method: string) => defaultFixtures(method))
  const rpc = {
    state: 'connected',
    isConnected: true,
    waitForConnection: vi.fn(async () => {}),
    supportsMethod: vi.fn((method: string) => methods.includes(method)),
    markMethodUnavailable: vi.fn(),
    call,
  }
  vi.doMock('@/stores/rpc', () => ({ useRpcStore: () => rpc }))

  const { createApp, nextTick } = await import('vue')
  const i18n = (await import('@/i18n')).default
  i18n.global.locale.value = 'en'
  const Component = (await import('./DeckView.vue')).default
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(Component)
  app.use(i18n)
  const { createRouter, createMemoryHistory } = await import('vue-router')
  app.use(createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/:pathMatch(.*)*', component: { template: '<div />' } }],
  }))
  app.mount(el)
  mounted.push({ app, el })
  await settle()
  await nextTick()
  return { el, rpc, call, nextTick }
}

function rpcError(code: string, message: string): Error & { code: string } {
  return Object.assign(new Error(message), { code })
}

function callCount(call: ReturnType<typeof vi.fn>, method: string): number {
  return call.mock.calls.filter((entry: unknown[]) => entry[0] === method).length
}

afterEach(() => {
  while (mounted.length) mounted.pop()!.app.unmount()
  vi.doUnmock('@/stores/rpc')
  vi.useRealTimers()
  vi.restoreAllMocks()
  document.body.innerHTML = ''
})

describe('DeckView', () => {
  it('renders the real reading of every source on one screen', async () => {
    const { el, call } = await mountDeck()
    await waitForText(el, 'Command deck')

    expect(call).toHaveBeenCalledWith('health', {})
    expect(call).toHaveBeenCalledWith('run.liveness.list', { limit: 50 })
    expect(call).toHaveBeenCalledWith('window.monitors', {})

    const gateway = el.querySelector('[data-testid="deck-card-gateway"]')!
    expect(gateway.textContent).toContain('0.2.25')
    expect(gateway.textContent).toContain('1h 2m 3s')
    expect(gateway.textContent).toContain('configured')
    expect(gateway.textContent).toContain('degraded')
    expect(gateway.textContent).toContain('missing numpy')
    expect(gateway.textContent).toContain('12 writes')
    expect(gateway.textContent).toContain('4096 bytes')

    const events = el.querySelector('[data-testid="deck-card-events"]')!
    expect(events.textContent).toContain('Dropped events')
    expect(events.textContent).toContain('7 / 512')
    expect(events.textContent).toContain('overflow dropped 5')

    const taskBall = el.querySelector('[data-testid="deck-card-taskball"]')!
    expect(taskBall.textContent).toContain('Build report')
    expect(taskBall.textContent).toContain('sess-a')
    expect(taskBall.textContent).toContain('task-ball')

    const runs = el.querySelector('[data-testid="deck-card-runs"]')!
    expect(runs.textContent).toContain('2 run card(s)')
    expect(runs.textContent).toContain('run-a')
    expect(runs.textContent).toContain('RUN_STALLED')
    expect(el.querySelector('[data-testid="deck-run-run-b"]')?.textContent).toContain('No evidence')

    const harness = el.querySelector('[data-testid="deck-card-harness"]')!
    expect(harness.textContent).toContain('wired')
    expect(harness.textContent).toContain('9 runs')
    expect(harness.textContent).toContain('40 items')
    expect(harness.textContent).toContain('2048 bytes')
    expect(harness.textContent).toContain('missing')
    expect(el.querySelector('[data-testid="deck-harness-problems"]')?.textContent).toContain('数据目录不存在')

    const usage = el.querySelector('[data-testid="deck-card-usage"]')!
    expect(usage.textContent).toContain('1234')
    expect(usage.textContent).toContain('deepseek-chat')
    expect(el.querySelector('[data-testid="deck-usage-session-note"]')?.textContent)
      .toContain('Showing 2 of 2 session row(s)')

    const windows = el.querySelector('[data-testid="deck-card-windows"]')!
    expect(windows.textContent).toContain('2 screen(s)')
    expect(windows.textContent).toContain('2 window(s)')
    expect(windows.textContent).toContain('view-deck')
    expect(windows.textContent).toContain('Screen unknown')
    expect(el.querySelector('[data-testid="deck-failures"]')).toBeNull()
  })

  it('degrades one source without hiding the others', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'harness.status') throw rpcError('INTERNAL', '台账读取失败')
      return defaultFixtures(method)
    })
    const { el } = await mountDeck({ call })
    await waitForText(el, 'Command deck')

    const harnessError = el.querySelector('[data-testid="deck-harness-error"]')
    expect(harnessError?.getAttribute('role')).toBe('alert')
    expect(harnessError?.textContent).toContain('harness.status')
    expect(harnessError?.textContent).toContain('台账读取失败')
    expect(harnessError?.textContent).toContain('INTERNAL')
    expect(el.querySelector('[data-testid="deck-failure-harness.status"]')?.textContent).toContain('台账读取失败')
    expect(el.querySelector('[data-testid="deck-harness-rows"]')).toBeNull()

    // 其余六张卡照常渲染，且失败清单只点名真正失败的那一个。
    expect(el.querySelector('[data-testid="deck-gateway-rows"]')).not.toBeNull()
    expect(el.querySelector('[data-testid="deck-runs-list"]')).not.toBeNull()
    expect(el.querySelectorAll('[data-testid^="deck-failure-"]').length).toBe(1)
  })

  it('never calls a method the gateway does not declare', async () => {
    const call = vi.fn(async () => {
      throw new Error('未声明的方法不该被调用')
    })
    const { el } = await mountDeck({ methods: [], call })
    await waitForText(el, 'Command deck')

    expect(call).not.toHaveBeenCalled()
    for (const id of ['gateway', 'events', 'taskball', 'runs', 'harness', 'usage', 'windows']) {
      const state = el.querySelector(`[data-testid="deck-${id}-unsupported"]`)
      expect(state?.getAttribute('role')).toBe('status')
      expect(state?.textContent).toContain('does not declare')
    }
    // 窗口编排整块降级时不给「打开新窗口」入口：网关没声明方法，按钮点了也只会失败。
    expect(el.querySelector('[data-testid="deck-open-window"]')).toBeNull()
  })

  it('treats a payload-level failure as a failure instead of an empty reading', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'run.liveness.list') {
        return { ok: false, code: 'LEDGER_UNAVAILABLE', message: 'harness 台账未启用', cards: [] }
      }
      return defaultFixtures(method)
    })
    const { el } = await mountDeck({ call })
    await waitForText(el, 'Command deck')

    const runsError = el.querySelector('[data-testid="deck-runs-error"]')
    expect(runsError?.getAttribute('role')).toBe('alert')
    expect(runsError?.textContent).toContain('LEDGER_UNAVAILABLE')
    expect(runsError?.textContent).toContain('harness 台账未启用')
    expect(el.querySelector('[data-testid="deck-runs-total"]')).toBeNull()
    expect(el.querySelector('[data-testid="deck-runs-list"]')).toBeNull()
  })

  it('auto refresh re-reads the light sources and leaves health to manual refresh', async () => {
    vi.useFakeTimers()
    const call = vi.fn(async (method: string) => defaultFixtures(method))
    vi.resetModules()
    document.body.innerHTML = ''
    const rpc = {
      state: 'connected',
      isConnected: true,
      waitForConnection: vi.fn(async () => {}),
      supportsMethod: vi.fn((method: string) => ALL_METHODS.includes(method)),
      markMethodUnavailable: vi.fn(),
      call,
    }
    vi.doMock('@/stores/rpc', () => ({ useRpcStore: () => rpc }))
    const { createApp } = await import('vue')
    const i18n = (await import('@/i18n')).default
    i18n.global.locale.value = 'en'
    const Component = (await import('./DeckView.vue')).default
    const el = document.createElement('div')
    document.body.appendChild(el)
    const app = createApp(Component)
    app.use(i18n)
    const { createRouter, createMemoryHistory } = await import('vue-router')
    app.use(createRouter({
      history: createMemoryHistory(),
      routes: [{ path: '/:pathMatch(.*)*', component: { template: '<div />' } }],
    }))
    app.mount(el)
    mounted.push({ app, el })

    await vi.advanceTimersByTimeAsync(50)
    expect(callCount(call, 'health')).toBe(1)
    expect(callCount(call, 'events.health')).toBe(1)

    // 自动刷新周期内至少再读一轮轻量源；health 因为会开库连接而不再被轮询。
    await vi.advanceTimersByTimeAsync(60_000)
    expect(callCount(call, 'health')).toBe(1)
    expect(callCount(call, 'events.health')).toBeGreaterThan(1)
    expect(callCount(call, 'run.liveness.list')).toBeGreaterThan(1)

    // 手动刷新连 health 一起重读。
    el.querySelector<HTMLButtonElement>('[data-testid="deck-refresh"]')!.click()
    await vi.advanceTimersByTimeAsync(50)
    expect(callCount(call, 'health')).toBe(2)
  })

  it('opens the deck in a new window and reports creation truthfully', async () => {
    let openCalls = 0
    const call = vi.fn(async (method: string) => {
      if (method === 'window.open') {
        openCalls += 1
        return {
          ok: true,
          opened: { created: openCalls === 1, label: 'view-deck', view: '/deck', monitor: 0 },
          verified: true,
          monitor: 0,
          windowCount: 3,
        }
      }
      return defaultFixtures(method)
    })
    const { el } = await mountDeck({ call })
    await waitForText(el, 'Open the deck in a new window')

    el.querySelector<HTMLButtonElement>('[data-testid="deck-open-window"]')!.click()
    await settle()
    expect(call).toHaveBeenCalledWith('window.open', { view: '/deck' })
    await waitForText(el, 'Opened a new window view-deck')

    el.querySelector<HTMLButtonElement>('[data-testid="deck-open-window"]')!.click()
    await settle()
    await waitForText(el, 'view-deck was already open')
  })

  it('reports a missing desktop host instead of pretending the window opened', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'window.open') {
        throw rpcError('UNAVAILABLE', '当前运行环境没有桌面宿主（CLI / TUI / 纯网关）')
      }
      return defaultFixtures(method)
    })
    const { el } = await mountDeck({ call })
    await waitForText(el, 'Open the deck in a new window')

    el.querySelector<HTMLButtonElement>('[data-testid="deck-open-window"]')!.click()
    await settle()
    const error = el.querySelector('[data-testid="deck-open-error"]')
    expect(error?.getAttribute('role')).toBe('alert')
    expect(error?.textContent).toContain('No desktop host in this environment')
    expect(el.querySelector('[data-testid="deck-open-status"]')).toBeNull()
  })

  it('draws the system topology from real readings instead of a fixed picture', async () => {
    const { el } = await mountDeck()
    await waitForText(el, 'System topology')

    for (const id of ['gateway', 'sidecar', 'models', 'mcp', 'plugins', 'windows', 'runs', 'harness']) {
      expect(el.querySelector(`[data-testid="deck-topology-node-${id}"]`)).not.toBeNull()
    }
    expect(el.querySelector('[data-testid="deck-topology-node-gateway"]')?.getAttribute('data-kind')).toBe('hub')

    // MCP：两台里一台就绪、一台带 lastError —— 计数是真的，红也是真的。
    const mcp = el.querySelector('[data-testid="deck-topology-node-mcp"]')!
    expect(mcp.getAttribute('data-status')).toBe('danger')
    expect(mcp.textContent).toContain('1/2 ready')

    // 侧车读数来自 host.metrics 的真实采样。
    expect(el.querySelector('[data-testid="deck-topology-node-sidecar"]')?.textContent).toContain('128 MB')
    // 运行面有停摆卡就是 danger，不是「看起来正常」。
    expect(el.querySelector('[data-testid="deck-topology-node-runs"]')?.getAttribute('data-status')).toBe('danger')
    // harness 自报 problems 也必须落到红上。
    expect(el.querySelector('[data-testid="deck-topology-node-harness"]')?.getAttribute('data-status')).toBe('danger')
    expect(el.querySelector('[data-testid="deck-topology-partial"]')).toBeNull()
  })

  it('draws the run graph from the parent links of the liveness cards', async () => {
    const { el } = await mountDeck()
    await waitForText(el, 'Command deck')

    const graph = el.querySelector('[data-testid="deck-run-graph"]')
    expect(graph).not.toBeNull()
    expect(graph?.getAttribute('role')).toBe('img')
    expect(el.querySelector('[data-testid="deck-run-node-run-a"]')).not.toBeNull()
    expect(el.querySelector('[data-testid="deck-run-node-run-b"]')).not.toBeNull()
    // run-b 的父卡是 run-a：恰好一条连线，父在左、子在右。
    expect(el.querySelectorAll('[data-testid="deck-run-graph"] .deck-graph__edge')).toHaveLength(1)
    expect(el.querySelector('[data-testid="deck-run-node-run-b"]')?.getAttribute('data-badge')).toBe('red')
  })

  it('leaves the topology sources to manual refresh', async () => {
    vi.useFakeTimers()
    const call = vi.fn(async (method: string) => defaultFixtures(method))
    vi.resetModules()
    document.body.innerHTML = ''
    const rpc = {
      state: 'connected',
      isConnected: true,
      waitForConnection: vi.fn(async () => {}),
      supportsMethod: vi.fn((method: string) => ALL_METHODS.includes(method)),
      markMethodUnavailable: vi.fn(),
      call,
    }
    vi.doMock('@/stores/rpc', () => ({ useRpcStore: () => rpc }))
    const { createApp } = await import('vue')
    const i18n = (await import('@/i18n')).default
    i18n.global.locale.value = 'en'
    const Component = (await import('./DeckView.vue')).default
    const el = document.createElement('div')
    document.body.appendChild(el)
    const app = createApp(Component)
    app.use(i18n)
    const { createRouter, createMemoryHistory } = await import('vue-router')
    app.use(createRouter({
      history: createMemoryHistory(),
      routes: [{ path: '/:pathMatch(.*)*', component: { template: '<div />' } }],
    }))
    app.mount(el)
    mounted.push({ app, el })

    await vi.advanceTimersByTimeAsync(50)
    await vi.advanceTimersByTimeAsync(60_000)

    // 拓扑四源会读配置与宿主状态：自动刷新一轮都不该碰它们。
    for (const method of ['mcp.servers.status', 'plugins.list', 'models.list', 'host.metrics']) {
      expect(callCount(call, method)).toBe(1)
    }
    expect(callCount(call, 'events.health')).toBeGreaterThan(1)

    el.querySelector<HTMLButtonElement>('[data-testid="deck-refresh"]')!.click()
    await vi.advanceTimersByTimeAsync(50)
    for (const method of ['mcp.servers.status', 'plugins.list', 'models.list', 'host.metrics']) {
      expect(callCount(call, method)).toBe(2)
    }
  })

  it('says how many topology sources failed and still draws the rest', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'models.list') throw rpcError('INTERNAL', '模型档案读取失败')
      return defaultFixtures(method)
    })
    const { el } = await mountDeck({ call })
    await waitForText(el, 'System topology')

    const partial = el.querySelector('[data-testid="deck-topology-partial"]')
    expect(partial?.getAttribute('role')).toBe('status')
    expect(partial?.textContent).toContain('1 topology source(s) could not be read')
    expect(partial?.textContent).toContain('models.list')

    // 读不到的那个分组如实标 unknown，其余分组照常按真实读数上色。
    const models = el.querySelector('[data-testid="deck-topology-node-models"]')!
    expect(models.getAttribute('data-status')).toBe('unknown')
    expect(models.textContent).toContain('no active profile')
    expect(el.querySelector('[data-testid="deck-topology-node-mcp"]')?.getAttribute('data-status')).toBe('danger')
    expect(el.querySelector('[data-testid="deck-topology-node-gateway"]')?.getAttribute('data-status')).toBe('ok')
  })

  it('aggregates every Observe destination as a direct link on the deck', async () => {
    const { el } = await mountDeck()
    await waitForText(el, 'Command deck')

    const card = el.querySelector('[data-testid="deck-card-observe"]')
    expect(card).not.toBeNull()
    const links = Array.from(card!.querySelectorAll('a[data-observe-path]'))
      .map(link => link.getAttribute('data-observe-path'))
    // 指挥台自身是聚合宿主，不列为入口；其余 Observe 页全部直达。
    expect(links).not.toContain('/deck')
    expect(links).toEqual(expect.arrayContaining(['/engine', '/logs', '/team-board']))
    expect(new Set(links).size).toBe(links.length)
    expect(card!.querySelectorAll('[data-observe-cluster]').length).toBeGreaterThan(0)
    expect(card!.querySelector('a[data-observe-path="/engine"]')?.getAttribute('href')).toBe('/engine')
  })
})
