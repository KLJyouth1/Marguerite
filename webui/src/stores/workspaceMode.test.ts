// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import {
  WORKSPACE_MODES,
  useWorkspaceModeStore,
  workspaceModeDef,
  workspaceModeForPath,
} from './workspaceMode'

/** ModesView's key — the single source of truth since A-08. */
const STORAGE_KEY = 'marguerite.modes.mode.v1'
/** Pre-A-08 key: read once for migration, then removed. */
const LEGACY_STORAGE_KEY = 'marguerite.workspaceMode.v1'

beforeEach(() => {
  localStorage.clear()
  setActivePinia(createPinia())
})

describe('workspace modes', () => {
  it('declares the four unified modes exactly once', () => {
    expect(WORKSPACE_MODES.map(mode => mode.id)).toEqual(['video', 'office', 'coding', 'home'])
    expect(new Set(WORKSPACE_MODES.map(mode => mode.defaultRoute)).size).toBe(4)
    for (const mode of WORKSPACE_MODES) {
      if (mode.id === 'home') {
        // Home is the mode chooser, not a workbench: no owned routes, no
        // workbench destinations.
        expect(mode.ownedPrefixes).toEqual([])
        expect(mode.items).toEqual([])
      } else {
        expect(mode.ownedPrefixes.length).toBeGreaterThan(0)
        expect(mode.items.length).toBeGreaterThan(0)
      }
    }
  })

  it('infers the workbench from an unambiguous restored route', () => {
    expect(workspaceModeForPath('/studio')).toBe('video')
    expect(workspaceModeForPath('/design')).toBe('video')
    expect(workspaceModeForPath('/task')).toBe('office')
    expect(workspaceModeForPath('/knowledge')).toBe('office')
    expect(workspaceModeForPath('/editor')).toBe('coding')
    expect(workspaceModeForPath('/computer-use')).toBe('coding')
    expect(workspaceModeForPath('/modes/coding')).toBe('coding')
    expect(workspaceModeForPath('/modes/video')).toBe('video')
    expect(workspaceModeForPath('/modes')).toBeNull()
    expect(workspaceModeForPath('/modes/unknown')).toBeNull()
  })

  it('leaves the chosen mode alone on shared surfaces', () => {
    expect(workspaceModeForPath('/chat')).toBeNull()
    expect(workspaceModeForPath('/artifacts')).toBeNull()
    expect(workspaceModeForPath('/capabilities-hub')).toBeNull()
    expect(workspaceModeForPath('/sessions')).toBeNull()
    const store = useWorkspaceModeStore()
    store.setMode('video')
    store.syncFromPath('/artifacts')
    expect(store.mode).toBe('video')
  })

  it('M-2: clicking 项目 (/sessions) from Video must not silently switch to Office', () => {
    const store = useWorkspaceModeStore()
    store.setMode('video')
    store.syncFromPath('/sessions')
    expect(store.mode).toBe('video')
    expect(localStorage.getItem(STORAGE_KEY)).toBe('video')
    // 深链子路由同样共享；显式切到 Office 仍落在 /task 工作台。
    store.syncFromPath('/sessions/some-session')
    expect(store.mode).toBe('video')
    expect(store.ownsPath('/sessions', 'office')).toBe(false)
  })

  it('persists an explicit switch and survives a fresh store instance', () => {
    const store = useWorkspaceModeStore()
    expect(store.mode).toBe('video')
    store.setMode('coding')
    expect(store.mode).toBe('coding')
    expect(localStorage.getItem(STORAGE_KEY)).toBe('coding')
    expect(localStorage.getItem(LEGACY_STORAGE_KEY)).toBeNull()

    setActivePinia(createPinia())
    expect(useWorkspaceModeStore().mode).toBe('coding')
  })

  it('reconciles a restored route over a stale stored mode', () => {
    const store = useWorkspaceModeStore()
    store.setMode('office')
    store.syncFromPath('/studio')
    expect(store.mode).toBe('video')
    expect(localStorage.getItem(STORAGE_KEY)).toBe('video')
  })

  it.each([
    ['/editor', 'coding'],
    ['/studio', 'video'],
    ['/task', 'office'],
  ] as const)('reconciles the %s deep link to %s after reload', (path, expected) => {
    const store = useWorkspaceModeStore()
    store.setMode('home')
    store.syncFromPath(path)
    expect(store.mode).toBe(expected)
    expect(localStorage.getItem(STORAGE_KEY)).toBe(expected)

    setActivePinia(createPinia())
    const reloaded = useWorkspaceModeStore()
    reloaded.syncFromPath(path)
    expect(reloaded.mode).toBe(expected)
    expect(localStorage.getItem(STORAGE_KEY)).toBe(expected)
  })

  it.each(['video', 'office', 'coding'] as const)(
    'explicit %s selection survives reload on shared /chat and /sessions routes',
    selected => {
      for (const path of ['/chat', '/chat/session-1', '/sessions', '/sessions/session-1']) {
        localStorage.clear()
        setActivePinia(createPinia())
        const store = useWorkspaceModeStore()
        store.setMode(selected)
        // Navigate to a shared surface after the explicit workbench choice.
        store.syncFromPath(path)
        expect(store.mode).toBe(selected)

        // A fresh Pinia instance + the App route watcher's immediate sync is
        // the unit-level equivalent of reloading this shared deep link.
        setActivePinia(createPinia())
        const reloaded = useWorkspaceModeStore()
        reloaded.syncFromPath(path)
        expect(reloaded.mode).toBe(selected)
        expect(localStorage.getItem(STORAGE_KEY)).toBe(selected)
      }
    },
  )

  it('never treats shared surfaces as owned by a workbench', () => {
    const store = useWorkspaceModeStore()
    const shared = [
      '/chat',
      '/artifacts',
      '/market',
      '/capabilities-hub',
      '/settings',
      '/account',
      '/sessions',
    ]
    for (const id of ['video', 'office', 'coding', 'home'] as const) {
      for (const path of shared) {
        expect(store.ownsPath(path, id), `${id} must not own ${path}`).toBe(false)
      }
    }
  })

  it('matches owned route prefixes on segment boundaries', () => {
    const store = useWorkspaceModeStore()
    expect(store.ownsPath('/task', 'office')).toBe(true)
    expect(store.ownsPath('/task/123', 'office')).toBe(true)
    expect(store.ownsPath('/task-archive', 'office')).toBe(false)
    expect(store.ownsPath('/editor', 'coding')).toBe(true)
    expect(store.ownsPath('/editor-old', 'coding')).toBe(false)
    expect(store.ownsPath('/studio', 'home')).toBe(false)
  })

  it('falls back to Video for an unknown id without throwing', () => {
    expect(workspaceModeDef('unknown' as never).id).toBe('video')
  })

  it('migrates the legacy key once and prefers the new key', () => {
    const cases = [
      ['megvideo', 'video'],
      ['work', 'office'],
      ['code', 'coding'],
    ] as const
    for (const [legacy, next] of cases) {
      localStorage.clear()
      setActivePinia(createPinia())
      localStorage.setItem(LEGACY_STORAGE_KEY, legacy)
      expect(useWorkspaceModeStore().mode).toBe(next)
      expect(localStorage.getItem(STORAGE_KEY)).toBe(next)
      expect(localStorage.getItem(LEGACY_STORAGE_KEY)).toBeNull()
    }

    // A stored new key wins over a stale legacy value; the legacy row is
    // only consumed by migration, so it is left alone on this boot.
    localStorage.clear()
    setActivePinia(createPinia())
    localStorage.setItem(STORAGE_KEY, 'coding')
    localStorage.setItem(LEGACY_STORAGE_KEY, 'megvideo')
    expect(useWorkspaceModeStore().mode).toBe('coding')
    expect(localStorage.getItem(LEGACY_STORAGE_KEY)).toBe('megvideo')
  })
})
