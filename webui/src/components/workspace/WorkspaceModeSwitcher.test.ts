// @vitest-environment happy-dom
// 工单 C·SHELL-2：模式 chips 四个标签必须完整可见（Video / Office / Coding /
// Home），窄侧栏由两列网格承接（CSS 容器查询，见 <style>）——本用例锁死
// DOM 层的标签完整性与切换行为；单排/两列的断点在样式里，不由本测试断言。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, effectScope, h, nextTick, ref, toRaw, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { createPinia, setActivePinia, type Pinia } from 'pinia'

const { routerPush, routeState } = vi.hoisted(() => ({
  routerPush: vi.fn(),
  routeState: { path: '/studio' },
}))

vi.mock('vue-router', async () => {
  const actual = await vi.importActual<typeof import('vue-router')>('vue-router')
  return {
    ...actual,
    // 挂在视频工位页面上：video 拥有 /studio，其余模式切换都应触发导航。
    useRoute: () => routeState,
    useRouter: () => ({ push: routerPush }),
  }
})

import WorkspaceModeSwitcher from './WorkspaceModeSwitcher.vue'
import { useWorkspaceModeStore, type WorkspaceModeId } from '@/stores/workspaceMode'
import { normalizeModePayload, useActiveModeStore } from '@/stores/activeMode'
import { useAppStore } from '@/stores/app'
import { useRpcStore } from '@/stores/rpc'
import { RpcClient } from '@/lib/rpc'
import {
  RUN_MODE_STORAGE_KEY,
  useChatRunModePreference,
} from '@/composables/chat/useChatRunModePreference'
import {
  FULL_AUTHORIZATION_AUDIT_KEY,
  FULL_AUTHORIZATION_PREFS_KEY,
  useFullAuthorization,
} from '@/composables/useFullAuthorization'

const WORKSPACE_STORAGE_KEY = 'marguerite.modes.mode.v1'
const THEME_STORAGE_KEY = 'marguerite-theme'

const FORBIDDEN_WRITE_METHODS = new Set([
  'mode.switch',
  'sandbox.run_mode.preference.set',
  'sandbox.run_context.set',
  'sandbox.policy.update',
  'node.device.revoke',
  'node.device.upgrade',
  'node.device.authorize',
  'node.device.approve',
  'node.device.remove',
  'node.pairing.issue',
  'node.pairing.approve',
  'node.pairing.revoke',
  'node.pairing.deny',
])

function forbiddenWrites(calls: unknown[][]): string[] {
  return rpcMethods(calls).filter(method => FORBIDDEN_WRITE_METHODS.has(method))
}

const mountedApps: App<Element>[] = []
const initialMatchMedia = window.matchMedia
const initialDataTheme = document.documentElement.getAttribute('data-theme')

function i18n() {
  return createI18n({
    legacy: false,
    locale: 'en',
    messages: {
      en: {
        workspace: {
          mode: {
            switcherLabel: 'Workspace mode',
            megvideo: 'Video creation',
            work: 'Work office',
            code: 'Code engineering',
            home: 'Home overview',
          },
        },
      },
    },
  })
}

async function mountSwitcher(options: { clearStorage?: boolean; pinia?: Pinia } = {}) {
  if (options.clearStorage !== false) localStorage.clear()
  const pinia = options.pinia ?? createPinia()
  setActivePinia(pinia)
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(() => h(WorkspaceModeSwitcher))
  app.use(pinia)
  app.use(i18n())
  app.mount(host)
  mountedApps.push(app)
  await nextTick()
  return { host, store: useWorkspaceModeStore(), pinia }
}

function storageSnapshot(): Record<string, string | null> {
  return Object.fromEntries(
    Object.keys(localStorage).sort().map(key => [key, localStorage.getItem(key)]),
  )
}

function withoutWorkspaceKey(snapshot: Record<string, string | null>) {
  return Object.fromEntries(
    Object.entries(snapshot).filter(([key]) => key !== WORKSPACE_STORAGE_KEY),
  )
}

function rpcMethods(calls: unknown[][]): string[] {
  return calls.map(call => String(call[0]))
}

function tab(host: HTMLElement, id: string): HTMLElement | null {
  return host.querySelector<HTMLElement>(`[data-testid="workspace-mode-${id}"]`)
}

afterEach(() => {
  mountedApps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
  localStorage.clear()
  routerPush.mockClear()
  routeState.path = '/studio'
  window.matchMedia = initialMatchMedia
  if (initialDataTheme === null) document.documentElement.removeAttribute('data-theme')
  else document.documentElement.setAttribute('data-theme', initialDataTheme)
  vi.restoreAllMocks()
})

describe('WorkspaceModeSwitcher', () => {
  beforeEach(() => {
    routerPush.mockReset()
    routerPush.mockImplementation((path: string) => {
      // The real router updates useRoute().path after a successful push.
      routeState.path = path
      return Promise.resolve()
    })
    routeState.path = '/studio'
  })

  it('renders all four mode tabs with complete, untruncated labels', async () => {
    const { host } = await mountSwitcher()
    const tabs = [...host.querySelectorAll('[role="tab"]')]
    expect(tabs).toHaveLength(4)
    expect(tabs.map(tab => tab.textContent?.trim())).toEqual(['Video', 'Office', 'Coding', 'Home'])
    // 截断的「Codi...」就是本轮要根治的缺陷：任何省略号形态都算回归。
    expect(host.textContent).not.toMatch(/\.\.\.|…/)
    expect(tab(host, 'coding')?.textContent?.trim()).toBe('Coding')
  })

  it('exposes an accessible tablist and marks the stored mode as selected', async () => {
    const { host } = await mountSwitcher()
    const list = host.querySelector('[role="tablist"]')
    expect(list?.getAttribute('aria-label')).toBe('Workspace mode')
    expect(tab(host, 'video')?.getAttribute('aria-selected')).toBe('true')
    expect(tab(host, 'coding')?.getAttribute('aria-selected')).toBe('false')
  })

  it('switches mode and navigates to the target workbench landing route', async () => {
    const { host, store } = await mountSwitcher()
    tab(host, 'coding')?.click()
    await nextTick()
    expect(store.mode).toBe('coding')
    expect(routerPush).toHaveBeenCalledWith('/editor')
    expect(tab(host, 'coding')?.getAttribute('aria-selected')).toBe('true')

    routerPush.mockClear()
    tab(host, 'home')?.click()
    await nextTick()
    expect(store.mode).toBe('home')
    expect(routerPush).toHaveBeenCalledWith('/modes')
  })

  it('clicking the active mode is a no-op (no re-store, no navigation)', async () => {
    const { host, store } = await mountSwitcher()
    expect(store.mode).toBe('video')
    tab(host, 'video')?.click()
    await nextTick()
    expect(routerPush).not.toHaveBeenCalled()
    expect(store.mode).toBe('video')
  })

  it('keeps the tab title tooltips on the localized mode label keys', async () => {
    const { host } = await mountSwitcher()
    expect(tab(host, 'video')?.getAttribute('title')).toBe('Video creation')
    expect(tab(host, 'coding')?.getAttribute('title')).toBe('Code engineering')
  })

  it('REQ-NAV-01: workbench changes preserve runtime mode, theme, run permission and authorization without write RPCs', async () => {
    const pinia = createPinia()
    setActivePinia(pinia)
    localStorage.clear()
    routeState.path = '/studio'

    // Non-default sentinels make a silent reset/rewrite observable. The
    // workspace store itself is intentionally not used to hold any of them.
    localStorage.setItem(THEME_STORAGE_KEY, 'arctic')
    localStorage.setItem(RUN_MODE_STORAGE_KEY, 'safe')
    const enabledAt = '2026-12-12T10:00:00.000Z'
    localStorage.setItem(FULL_AUTHORIZATION_PREFS_KEY, JSON.stringify({ enabled: true, enabledAt }))
    document.documentElement.setAttribute('data-theme', 'arctic')
    window.matchMedia = vi.fn().mockImplementation((query: string) => ({
      matches: false,
      media: query,
      onchange: null,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
      addListener: vi.fn(),
      removeListener: vi.fn(),
      dispatchEvent: vi.fn(),
    })) as unknown as typeof window.matchMedia

    const rpcStore = useRpcStore()
    const server = {
      runMode: 'safe',
      source: 'preference',
      deviceScopes: ['command', 'interact', 'read'],
    }
    const transportCalls: Array<{ method: string; params?: Record<string, unknown> }> = []
    const clientCall = vi.fn(async (method: string, params?: Record<string, unknown>) => {
      transportCalls.push({ method, params })
      if (method === 'sandbox.run_mode.preference.get') {
        return { runMode: server.runMode, source: server.source }
      }
      if (method === 'sandbox.run_mode.preference.set') {
        server.runMode = String(params?.runMode ?? '')
        server.source = 'preference'
        return { runMode: server.runMode, source: server.source }
      }
      if (method === 'node.devices.list') {
        return {
          ok: true,
          devices: [{ id: 'test-device', scopes: [...server.deviceScopes], revoked: false }],
        }
      }
      return { ok: true }
    })
    const waitForConnection = vi.fn(async () => undefined)
    rpcStore.client = { call: clientCall, waitForConnection } as never
    rpcStore.state = 'connected'
    rpcStore.auth = {
      principal: { isOwner: true },
      runModePolicy: { defaultRunMode: 'full', allowedRunModes: ['safe', 'full'] },
    }
    rpcStore.policy = { runModePolicy: { defaultRunMode: 'full', allowedRunModes: ['safe', 'full'] } }

    const activeMode = useActiveModeStore()
    const sentinelMode = normalizeModePayload({
      kind: 'ensemble',
      userMode: {
        key: 'extreme_plan',
        label: '极致·方案',
        intensity: 'extreme',
        intensityLabel: '极致',
        working: 'plan',
        workingLabel: '方案',
        agentMode: 'expert',
      },
    })
    activeMode.mode = sentinelMode
    activeMode.lastChangedFrom = 'test-sentinel'
    activeMode.switchError = null
    activeMode.switchNotice = null
    activeMode.switching = false
    const activeModeBefore = activeMode.mode

    const appStore = useAppStore()
    appStore.initTheme()
    await nextTick()
    expect(appStore.theme).toBe('arctic')
    expect(appStore.resolvedTheme).toBe('arctic')
    expect(document.documentElement.getAttribute('data-theme')).toBe('arctic')

    const policy = ref({ defaultRunMode: 'full', allowedRunModes: ['safe', 'full'] })
    const runModeScope = effectScope()
    const runModePreference = runModeScope.run(() => useChatRunModePreference({
      runModePolicy: () => policy.value,
      rpc: rpcStore,
    }))!
    // Hydrate the same server-confirmed state ChatView consumes, rather than
    // treating the initial optimistic 'full' value as a permission snapshot.
    await runModePreference.hydrateRunModePreference()
    expect(runModePreference.runMode.value).toBe('safe')
    expect(runModePreference.runModeHydrated.value).toBe(true)

    const fullAuthorization = useFullAuthorization()
    expect(fullAuthorization.enabled.value).toBe(true)
    expect(fullAuthorization.enabledAt.value).toBe(enabledAt)

    // Instrument both the Pinia RPC facade and the underlying client entry.
    // A positive control below proves these spies can observe a write.
    const storeCall = vi.spyOn(rpcStore, 'call')
    // Use the real client class (with its transport replaced) so the prototype
    // observation point is on the actual execution path, not a second stub.
    rpcStore.client = new RpcClient()
    const prototypeCall = vi.spyOn(RpcClient.prototype, 'call').mockImplementation(clientCall)
    await rpcStore.call('sandbox.run_mode.preference.set', { runMode: 'safe' })
    expect(forbiddenWrites(storeCall.mock.calls)).toContain('sandbox.run_mode.preference.set')
    expect(forbiddenWrites(prototypeCall.mock.calls)).toContain('sandbox.run_mode.preference.set')
    expect(transportCalls.map(call => call.method)).toContain('sandbox.run_mode.preference.set')
    storeCall.mockClear()
    prototypeCall.mockClear()
    clientCall.mockClear()
    transportCalls.length = 0

    const before = {
      activeMode: structuredClone(toRaw(activeMode.mode)),
      lastChangedFrom: activeMode.lastChangedFrom,
      theme: appStore.theme,
      resolvedTheme: appStore.resolvedTheme,
      dataTheme: document.documentElement.getAttribute('data-theme'),
      runMode: runModePreference.runMode.value,
      runModeUserSelected: runModePreference.runModeUserSelected.value,
      runModeHydrated: runModePreference.runModeHydrated.value,
      allowedRunModes: [...runModePreference.allowedRunModes.value],
      fullAuthorization: {
        enabled: fullAuthorization.enabled.value,
        enabledAt: fullAuthorization.enabledAt.value,
      },
      storedRunMode: localStorage.getItem(RUN_MODE_STORAGE_KEY),
      storedTheme: localStorage.getItem(THEME_STORAGE_KEY),
      storedFullAuthorization: localStorage.getItem(FULL_AUTHORIZATION_PREFS_KEY),
      storedAudit: localStorage.getItem(FULL_AUTHORIZATION_AUDIT_KEY),
      serverRunMode: server.runMode,
      serverSource: server.source,
      deviceScopes: [...server.deviceScopes],
      auth: structuredClone(toRaw(rpcStore.auth)),
      policy: structuredClone(toRaw(rpcStore.policy)),
      storageExceptWorkspace: withoutWorkspaceKey(storageSnapshot()),
    }
    expect(before.activeMode?.userMode?.key).toBe('extreme_plan')
    expect(before.activeMode?.kind).toBe('ensemble')
    expect(before.storedRunMode).toBe('safe')
    expect(before.storedFullAuthorization).toContain('"enabled":true')

    const { host, store } = await mountSwitcher({ clearStorage: false, pinia })
    const sequence: WorkspaceModeId[] = ['coding', 'video', 'office', 'coding', 'office', 'video']
    for (const id of sequence) {
      tab(host, id)?.click()
      await nextTick()
      expect(store.mode).toBe(id)
    }
    await nextTick()

    expect(store.mode).toBe('video')
    expect(activeMode.mode).toBe(activeModeBefore)
    expect(activeMode.mode).toEqual(before.activeMode)
    expect(activeMode.lastChangedFrom).toBe(before.lastChangedFrom)
    expect(activeMode.switching).toBe(false)
    expect(appStore.theme).toBe(before.theme)
    expect(appStore.resolvedTheme).toBe(before.resolvedTheme)
    expect(document.documentElement.getAttribute('data-theme')).toBe(before.dataTheme)
    expect(runModePreference.runMode.value).toBe(before.runMode)
    expect(runModePreference.runModeUserSelected.value).toBe(before.runModeUserSelected)
    expect(runModePreference.runModeHydrated.value).toBe(before.runModeHydrated)
    expect([...runModePreference.allowedRunModes.value]).toEqual(before.allowedRunModes)
    expect(fullAuthorization.enabled.value).toBe(before.fullAuthorization.enabled)
    expect(fullAuthorization.enabledAt.value).toBe(before.fullAuthorization.enabledAt)
    expect(localStorage.getItem(RUN_MODE_STORAGE_KEY)).toBe(before.storedRunMode)
    expect(localStorage.getItem(THEME_STORAGE_KEY)).toBe(before.storedTheme)
    expect(localStorage.getItem(FULL_AUTHORIZATION_PREFS_KEY)).toBe(before.storedFullAuthorization)
    expect(localStorage.getItem(FULL_AUTHORIZATION_AUDIT_KEY)).toBe(before.storedAudit)
    expect(localStorage.getItem(WORKSPACE_STORAGE_KEY)).toBe('video')
    expect(withoutWorkspaceKey(storageSnapshot())).toEqual(before.storageExceptWorkspace)
    expect(server.runMode).toBe(before.serverRunMode)
    expect(server.source).toBe(before.serverSource)
    expect(server.deviceScopes).toEqual(before.deviceScopes)
    expect(rpcStore.auth).toEqual(before.auth)
    expect(rpcStore.policy).toEqual(before.policy)

    // Workbench navigation can unmount/remount ChatView and the authorization
    // surfaces. Fresh composable instances must reconstruct the same local
    // preferences, not merely keep one already-mounted ref unchanged.
    const remountedRunModeScope = effectScope()
    const remountedRunMode = remountedRunModeScope.run(() => useChatRunModePreference({
      runModePolicy: () => policy.value,
      rpc: rpcStore,
    }))!
    expect(remountedRunMode.runMode.value).toBe(before.runMode)
    expect(remountedRunMode.runModeUserSelected.value).toBe(true)
    const remountedFullAuthorization = useFullAuthorization()
    expect(remountedFullAuthorization.enabled.value).toBe(before.fullAuthorization.enabled)
    expect(remountedFullAuthorization.enabledAt.value).toBe(before.fullAuthorization.enabledAt)

    // No forbidden write crossed either observation point during the clicks.
    // Read RPCs are not forbidden in principle; this widget currently makes no
    // RPC of any kind, but the assertion targets the REQ-NAV-01 boundary.
    expect(forbiddenWrites(storeCall.mock.calls)).toEqual([])
    expect(forbiddenWrites(prototypeCall.mock.calls)).toEqual([])
    expect(forbiddenWrites(clientCall.mock.calls)).toEqual([])
    expect(transportCalls.filter(call => FORBIDDEN_WRITE_METHODS.has(call.method))).toEqual([])
    expect(routerPush.mock.calls).toEqual([
      ['/editor'], ['/studio'], ['/task'], ['/editor'], ['/task'], ['/studio'],
    ])

    // Explicit read-back through the same fake transport. These calls happen
    // after the switch interval and are not evidence about a real gateway or
    // real device grants; they only verify the fixture's server-side sentinel
    // remained untouched by the UI interactions.
    await expect(rpcStore.call('sandbox.run_mode.preference.get')).resolves.toMatchObject({
      runMode: before.serverRunMode,
      source: before.serverSource,
    })
    await expect(rpcStore.call('node.devices.list')).resolves.toMatchObject({
      ok: true,
      devices: [{ id: 'test-device', scopes: before.deviceScopes, revoked: false }],
    })

    remountedRunModeScope.stop()
    runModeScope.stop()
    appStore.destroyTheme()
    vi.restoreAllMocks()
  })

  it('keeps an explicit shared-route selection across a fresh Pinia reload', async () => {
    localStorage.clear()
    routeState.path = '/sessions/session-1'
    const first = await mountSwitcher({ clearStorage: false })
    tab(first.host, 'office')?.click()
    await nextTick()
    expect(first.store.mode).toBe('office')
    // Simulate navigating to the shared project route after choosing Office;
    // the App route watcher calls syncFromPath, which must return null here.
    first.store.syncFromPath(routeState.path)
    expect(first.store.mode).toBe('office')

    const reloaded = await mountSwitcher({ clearStorage: false })
    reloaded.store.syncFromPath(routeState.path)
    expect(reloaded.store.mode).toBe('office')
    expect(localStorage.getItem(WORKSPACE_STORAGE_KEY)).toBe('office')
    expect(tab(reloaded.host, 'office')?.getAttribute('aria-selected')).toBe('true')
  })
})
