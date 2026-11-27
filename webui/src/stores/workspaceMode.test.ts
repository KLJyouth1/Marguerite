// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import {
  WORKSPACE_MODES,
  useWorkspaceModeStore,
  workspaceModeDef,
  workspaceModeForPath,
} from './workspaceMode'

beforeEach(() => {
  localStorage.clear()
  setActivePinia(createPinia())
})

describe('workspace modes', () => {
  it('declares the three product-level workbenches exactly once', () => {
    expect(WORKSPACE_MODES.map(mode => mode.id)).toEqual(['megvideo', 'work', 'code'])
    expect(new Set(WORKSPACE_MODES.map(mode => mode.defaultRoute)).size).toBe(3)
    for (const mode of WORKSPACE_MODES) {
      expect(mode.ownedPrefixes.length).toBeGreaterThan(0)
      expect(mode.items.length).toBeGreaterThan(0)
    }
  })

  it('infers the workbench from an unambiguous restored route', () => {
    expect(workspaceModeForPath('/studio')).toBe('megvideo')
    expect(workspaceModeForPath('/design')).toBe('megvideo')
    expect(workspaceModeForPath('/task')).toBe('work')
    expect(workspaceModeForPath('/knowledge')).toBe('work')
    expect(workspaceModeForPath('/editor')).toBe('code')
    expect(workspaceModeForPath('/computer-use')).toBe('code')
  })

  it('leaves the chosen mode alone on shared surfaces', () => {
    expect(workspaceModeForPath('/chat')).toBeNull()
    expect(workspaceModeForPath('/artifacts')).toBeNull()
    expect(workspaceModeForPath('/capabilities-hub')).toBeNull()
    const store = useWorkspaceModeStore()
    store.setMode('megvideo')
    store.syncFromPath('/artifacts')
    expect(store.mode).toBe('megvideo')
  })

  it('persists an explicit switch and survives a fresh store instance', () => {
    const store = useWorkspaceModeStore()
    expect(store.mode).toBe('megvideo')
    store.setMode('code')
    expect(store.mode).toBe('code')
    expect(localStorage.getItem('marguerite.workspaceMode.v1')).toBe('code')

    setActivePinia(createPinia())
    expect(useWorkspaceModeStore().mode).toBe('code')
  })

  it('reconciles a restored route over a stale stored mode', () => {
    const store = useWorkspaceModeStore()
    store.setMode('work')
    store.syncFromPath('/studio')
    expect(store.mode).toBe('megvideo')
    expect(localStorage.getItem('marguerite.workspaceMode.v1')).toBe('megvideo')
  })

  it('never treats shared surfaces as owned by a workbench', () => {
    const store = useWorkspaceModeStore()
    const shared = [
      '/chat',
      '/artifacts',
      '/market',
      '/capabilities-hub',
      '/settings',
      '/account',
    ]
    for (const id of ['megvideo', 'work', 'code'] as const) {
      for (const path of shared) {
        expect(store.ownsPath(path, id), `${id} must not own ${path}`).toBe(false)
      }
    }
  })

  it('matches owned route prefixes on segment boundaries', () => {
    const store = useWorkspaceModeStore()
    expect(store.ownsPath('/task', 'work')).toBe(true)
    expect(store.ownsPath('/task/123', 'work')).toBe(true)
    expect(store.ownsPath('/task-archive', 'work')).toBe(false)
    expect(store.ownsPath('/editor', 'code')).toBe(true)
    expect(store.ownsPath('/editor-old', 'code')).toBe(false)
  })

  it('falls back to MegVideo for an unknown id without throwing', () => {
    expect(workspaceModeDef('unknown' as never).id).toBe('megvideo')
  })
})