// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { App } from 'vue'

// 与 core/src/gateway/window_host.rs 的 handler 逐字段对齐的夹具：
// - window.monitors → {ok, count, monitors:[{index,name,primary,position,size,scaleFactor,workArea}]}
// - window.list     → {ok, count, windows:[{label,title,route,visible,alwaysOnTop,monitor,position,size}]}
// - window.open     → {ok, opened:{created,label,view,monitor}, verified, monitor, windowCount}
// - window.place    → {ok, label, monitor, verified, windowCount}
// - window.close    → {ok, label, existed, windowCount}

const ALL_METHODS = [
  'window.monitors',
  'window.list',
  'window.open',
  'window.place',
  'window.close',
]

const mounted: Array<{ app: App; el: HTMLElement }> = []

async function settle(): Promise<void> {
  for (let i = 0; i < 8; i++) await Promise.resolve()
  await new Promise(resolve => setTimeout(resolve, 10))
}

async function waitForText(el: HTMLElement, text: string): Promise<void> {
  await vi.waitFor(() => {
    expect(el.textContent).toContain(text)
  }, { timeout: 1000, interval: 10 })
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
    count: 3,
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
        monitor: 1,
        position: { x: 1920, y: 0 },
        size: { width: 2560, height: 1400 },
      },
      {
        label: 'task-overlay',
        title: 'Marguerite Tasks',
        route: '/control/task-overlay',
        visible: true,
        alwaysOnTop: true,
        monitor: null,
        position: null,
        size: null,
      },
    ],
  }
}

interface MountOptions {
  methods?: string[]
  call?: ReturnType<typeof vi.fn>
}

async function mountPanel(options: MountOptions = {}) {
  vi.resetModules()
  document.body.innerHTML = ''
  const methods = options.methods ?? ALL_METHODS
  const call = options.call ?? vi.fn(async (method: string) => {
    if (method === 'window.monitors') return monitorsResponse()
    if (method === 'window.list') return windowsResponse()
    return { ok: true }
  })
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
  const Component = (await import('./WindowLayoutPanel.vue')).default
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(Component)
  app.use(i18n)
  app.mount(el)
  mounted.push({ app, el })
  await settle()
  await nextTick()
  return { el, rpc, call, nextTick }
}

function rpcError(code: string, message: string): Error & { code: string } {
  return Object.assign(new Error(message), { code })
}

afterEach(() => {
  while (mounted.length) mounted.pop()!.app.unmount()
  vi.doUnmock('@/stores/rpc')
  vi.restoreAllMocks()
  document.body.innerHTML = ''
})

describe('WindowLayoutPanel', () => {
  it('renders screens and windows from the live window table', async () => {
    const { el, call } = await mountPanel()
    await waitForText(el, 'Multi-screen layout')
    expect(call).toHaveBeenCalledWith('window.monitors', {})
    expect(call).toHaveBeenCalledWith('window.list', {})

    const monitorRows = el.querySelectorAll('[data-testid^="window-layout-monitor-"]')
    expect(monitorRows.length).toBe(2)
    expect(monitorRows[0].textContent).toContain('Primary')
    expect(monitorRows[0].textContent).toContain('1920×1080')
    expect(monitorRows[1].textContent).toContain('Side')
    expect(monitorRows[1].textContent).toContain('2560×1440')

    const windowRows = el.querySelectorAll('[data-testid^="window-layout-window-"]')
    expect(windowRows.length).toBe(3)
    expect(windowRows[1].textContent).toContain('view-deck')
    expect(windowRows[1].textContent).toContain('On screen 1')
    // 拿不到屏幕序号的窗口如实显示「未知」，不编造一块屏。
    expect(windowRows[2].textContent).toContain('Screen unknown')
  })

  it('degrades honestly when the gateway does not declare the methods', async () => {
    const call = vi.fn(async () => {
      throw new Error('window.monitors 不该被调用')
    })
    const { el } = await mountPanel({ methods: [], call })
    await waitForText(el, 'does not support window layout')
    expect(call).not.toHaveBeenCalled()
  })

  it('reports a missing desktop host instead of drawing a fake screen', async () => {
    const call = vi.fn(async () => {
      throw rpcError('UNAVAILABLE', '当前运行环境没有桌面宿主（CLI / TUI / 纯网关）')
    })
    const { el } = await mountPanel({ call })
    await waitForText(el, 'No desktop host')
    expect(
      el.querySelector('[data-testid="window-layout-no-host"]')?.getAttribute('role'),
    ).toBe('status')
    expect(el.querySelectorAll('[data-testid^="window-layout-monitor-"]').length).toBe(0)
  })

  it('opens a view window on the chosen screen and reports creation truthfully', async () => {
    let openCalls = 0
    const call = vi.fn(async (method: string) => {
      if (method === 'window.monitors') return monitorsResponse()
      if (method === 'window.list') return windowsResponse()
      if (method === 'window.open') {
        openCalls += 1
        return {
          ok: true,
          opened: {
            created: openCalls === 1,
            label: 'view-artifacts',
            view: '/artifacts',
            monitor: 1,
          },
          verified: true,
          monitor: 1,
          windowCount: 4,
        }
      }
      return { ok: true }
    })
    const { el, nextTick } = await mountPanel({ call })
    await waitForText(el, 'Open a view window')

    const viewSelect = el.querySelector<HTMLSelectElement>('[data-testid="window-layout-open-view"]')
    expect(viewSelect?.value).toBe('/sessions')
    viewSelect!.value = '/artifacts'
    viewSelect!.dispatchEvent(new Event('change'))
    await nextTick()

    const monitorSelect = el.querySelector<HTMLSelectElement>('[data-testid="window-layout-open-monitor"]')
    monitorSelect!.value = '1'
    monitorSelect!.dispatchEvent(new Event('change'))
    await nextTick()

    el.querySelector<HTMLButtonElement>('[data-testid="window-layout-open-btn"]')!.click()
    await settle()
    expect(call).toHaveBeenCalledWith('window.open', { view: '/artifacts', monitor: 1 })
    await waitForText(el, 'Opened a new window view-artifacts')

    // 第二次开同一个视图：窗口本来就在，core 如实回 created:false，面板不报「新建」。
    el.querySelector<HTMLButtonElement>('[data-testid="window-layout-open-btn"]')!.click()
    await settle()
    await waitForText(el, 'was already open')
  })

  it('moves only orchestratable windows and sends the chosen screen', async () => {
    const { el, call, nextTick } = await mountPanel()
    await waitForText(el, 'view-deck')
    // 悬浮球的位置由它自己的布局逻辑决定：编排面不给入口。
    expect(el.querySelector('[data-testid="window-layout-place-btn-task-overlay"]')).toBeNull()

    const select = el.querySelector<HTMLSelectElement>('[data-testid="window-layout-place-select-main"]')
    // 默认目标 = 窗口当前所在屏（回读值），不是写死的第一块屏。
    expect(select?.value).toBe('0')
    select!.value = '1'
    select!.dispatchEvent(new Event('change'))
    await nextTick()

    el.querySelector<HTMLButtonElement>('[data-testid="window-layout-place-btn-main"]')!.click()
    await settle()
    expect(call).toHaveBeenCalledWith('window.place', { label: 'main', monitor: 1 })
    await waitForText(el, 'Moved main to screen 1')
  })

  it('closes view windows only and reports whether they existed', async () => {
    const call = vi.fn(async (method: string, params?: Record<string, unknown>) => {
      if (method === 'window.monitors') return monitorsResponse()
      if (method === 'window.list') return windowsResponse()
      if (method === 'window.close') {
        return { ok: true, label: params?.label, existed: false, windowCount: 2 }
      }
      return { ok: true }
    })
    const { el } = await mountPanel({ call })
    await waitForText(el, 'view-deck')
    // 主窗口与壳自有窗口不提供关闭入口（关主窗口等于退出应用）。
    expect(el.querySelector('[data-testid="window-layout-close-btn-main"]')).toBeNull()
    expect(el.querySelector('[data-testid="window-layout-close-btn-task-overlay"]')).toBeNull()

    el.querySelector<HTMLButtonElement>('[data-testid="window-layout-close-btn-view-deck"]')!.click()
    await settle()
    expect(call).toHaveBeenCalledWith('window.close', { label: 'view-deck' })
    // existed:false = 本来就不在，面板不报「已关闭」。
    await waitForText(el, 'view-deck was not open')
  })

  it('surfaces the gateway error code when an action fails its readback', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'window.monitors') return monitorsResponse()
      if (method === 'window.list') return windowsResponse()
      if (method === 'window.place') {
        throw rpcError('INTERNAL', '窗口 main 没有落到屏幕 1（回读为 Some(0)）')
      }
      return { ok: true }
    })
    const { el } = await mountPanel({ call })
    await waitForText(el, 'view-deck')
    el.querySelector<HTMLButtonElement>('[data-testid="window-layout-place-btn-main"]')!.click()
    await settle()
    const errorLine = el.querySelector('[data-testid="window-layout-action-error"]')
    expect(errorLine?.getAttribute('role')).toBe('alert')
    expect(errorLine?.textContent).toContain('INTERNAL')
    expect(errorLine?.textContent).toContain('没有落到屏幕 1')
  })
})
