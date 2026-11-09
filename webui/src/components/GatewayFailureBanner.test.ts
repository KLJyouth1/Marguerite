// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { App } from 'vue'

const mocks = vi.hoisted(() => ({
  state: 'disconnected',
  error: null as string | null,
  reconnect: vi.fn(),
  restart: vi.fn(async () => ({ ok: true, action: 'restarted' })),
  push: vi.fn(),
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    state: mocks.state,
    error: mocks.error,
    reconnect: mocks.reconnect,
  }),
}))

vi.mock('@/utils/desktopSidecar', () => ({
  restartDesktopSidecar: mocks.restart,
}))

vi.mock('vue-router', () => ({
  useRouter: () => ({ push: mocks.push }),
}))

const mountedApps: Array<{ app: App; el: HTMLElement }> = []

async function flush(): Promise<void> {
  const { nextTick } = await import('vue')
  for (let index = 0; index < 8; index += 1) await Promise.resolve()
  await nextTick()
  await nextTick()
}

async function mountBanner(): Promise<HTMLElement> {
  document.body.innerHTML = ''
  const { createApp } = await import('vue')
  const i18n = (await import('@/i18n')).default
  i18n.global.locale.value = 'en'
  const Component = (await import('./GatewayFailureBanner.vue')).default
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(Component)
  app.use(i18n)
  app.mount(el)
  mountedApps.push({ app, el })
  await flush()
  return el
}

function healthOk(version: string) {
  return vi.fn(async () => ({
    ok: true,
    json: async () => ({ status: 'ok', version }),
  }))
}

beforeEach(() => {
  vi.useFakeTimers()
  mocks.state = 'disconnected'
  mocks.error = null
  mocks.reconnect.mockClear()
  mocks.restart.mockClear()
  mocks.push.mockClear()
})

afterEach(() => {
  while (mountedApps.length) {
    const { app, el } = mountedApps.pop()!
    app.unmount()
    el.remove()
  }
  document.body.innerHTML = ''
  Object.defineProperty(navigator, 'onLine', { value: true, configurable: true })
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

describe('GatewayFailureBanner four readable failure kinds', () => {
  it('names a dead local gateway and offers restart/reconnect/logs', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => { throw new TypeError('Failed to fetch') }))
    const el = await mountBanner()
    await vi.advanceTimersByTimeAsync(9_000)
    await flush()

    const banner = el.querySelector('[data-testid="gateway-failure-banner"]')
    expect(banner).toBeTruthy()
    expect(banner?.textContent).toContain('The local gateway is not running')
    expect(banner?.textContent).toContain('so the connection was refused')
    expect(el.querySelector('[data-testid="gateway-action-restartGateway"]')).toBeTruthy()
    expect(el.querySelector('[data-testid="gateway-action-reconnect"]')).toBeTruthy()
    expect(el.querySelector('[data-testid="gateway-action-viewLogs"]')).toBeTruthy()
  })

  it('names a handshake timeout when health is up but the WebSocket never connects', async () => {
    mocks.state = 'connecting'
    vi.stubGlobal('fetch', healthOk(__APP_VERSION__))
    const el = await mountBanner()
    await vi.advanceTimersByTimeAsync(16_500)
    await flush()

    const banner = el.querySelector('[data-testid="gateway-failure-banner"]')
    expect(banner?.textContent).toContain('The gateway is up, but the handshake timed out')
    expect(banner?.textContent).toContain('15 seconds')
    expect(el.querySelector('[data-testid="gateway-action-reconnect"]')).toBeTruthy()
    expect(el.querySelector('[data-testid="gateway-action-restartGateway"]')).toBeNull()
  })

  it('names a version mismatch with both versions', async () => {
    mocks.state = 'connecting'
    vi.stubGlobal('fetch', healthOk('0.2.13'))
    const el = await mountBanner()
    await vi.advanceTimersByTimeAsync(9_000)
    await flush()

    const banner = el.querySelector('[data-testid="gateway-failure-banner"]')
    expect(banner?.textContent).toContain('The interface and gateway versions differ')
    expect(banner?.textContent).toContain(__APP_VERSION__)
    expect(banner?.textContent).toContain('0.2.13')
    expect(el.querySelector('[data-testid="gateway-action-reload"]')).toBeTruthy()
  })

  it('does not schedule another health probe after unmount during an in-flight request', async () => {
    let rejectRequest!: (error: Error) => void
    const fetchMock = vi.fn(() => new Promise<Response>((_resolve, reject) => {
      rejectRequest = reject
    }))
    vi.stubGlobal('fetch', fetchMock)
    const el = await mountBanner()
    const mounted = mountedApps.find(item => item.el === el)!
    expect(fetchMock).toHaveBeenCalledTimes(1)

    mounted.app.unmount()
    mountedApps.splice(mountedApps.indexOf(mounted), 1)
    rejectRequest(new Error('socket closed'))
    await flush()
    await vi.advanceTimersByTimeAsync(20_000)

    expect(fetchMock).toHaveBeenCalledTimes(1)
  })

  it('names network unreachable and offers retry plus connection settings', async () => {
    Object.defineProperty(navigator, 'onLine', { value: false, configurable: true })
    vi.stubGlobal('fetch', vi.fn(async () => { throw new TypeError('Failed to fetch') }))
    const el = await mountBanner()
    await vi.advanceTimersByTimeAsync(9_000)
    await flush()

    const banner = el.querySelector('[data-testid="gateway-failure-banner"]')
    expect(banner?.textContent).toContain('Network unreachable')
    expect(banner?.textContent).toContain('proxy/firewall')
    expect(el.querySelector('[data-testid="gateway-action-retry"]')).toBeTruthy()
    expect(el.querySelector('[data-testid="gateway-action-openConnectionSettings"]')).toBeTruthy()
  })
})
