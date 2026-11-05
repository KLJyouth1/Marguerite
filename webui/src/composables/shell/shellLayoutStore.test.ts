import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import {
  LEGACY_LEFT_ICON_RAIL_KEY,
  LEGACY_RIGHT_OPEN_KEY,
  LEGACY_RIGHT_PANEL_WIDTH_KEY,
  LEGACY_RIGHT_TABS_KEY,
  SHELL_DOCK_STORAGE_KEY,
  SHELL_LEFT_STORAGE_KEY,
  SHELL_RIGHT_STORAGE_KEY,
  useShellLayoutStore,
} from '@/stores/shellLayout'
import { SIDEBAR_WIDTH_STORAGE_KEY } from '@/utils/sidebarLayout'

class MemoryStorage {
  private map = new Map<string, string>()
  failKeys = new Set<string>()

  getItem(key: string): string | null {
    return this.map.has(key) ? this.map.get(key)! : null
  }

  setItem(key: string, value: string): void {
    if (this.failKeys.has(key)) throw new Error(`write blocked: ${key}`)
    this.map.set(key, value)
  }

  removeItem(key: string): void {
    this.map.delete(key)
  }

  clear(): void {
    this.map.clear()
  }

  keys(): string[] {
    return [...this.map.keys()]
  }
}

function installStorage(seed?: Record<string, string>): MemoryStorage {
  const storage = new MemoryStorage()
  for (const [key, value] of Object.entries(seed ?? {})) storage.setItem(key, value)
  ;(globalThis as unknown as { localStorage: unknown }).localStorage = storage
  return storage
}

function readJson(storage: MemoryStorage, key: string): unknown {
  const raw = storage.getItem(key)
  return raw ? (JSON.parse(raw) as unknown) : null
}

afterEach(() => {
  delete (globalThis as unknown as { localStorage?: unknown }).localStorage
})

describe('shellLayoutStore — 默认值与独立状态', () => {
  beforeEach(() => {
    installStorage()
    setActivePinia(createPinia())
  })

  it('首次启动：左展开 260、右关闭 340/context/inspector、底栏 compact/terminal', () => {
    const store = useShellLayoutStore()
    expect(store.leftMode).toBe('expanded')
    expect(store.leftLastMode).toBe('expanded')
    expect(store.leftWidth).toBe(260)
    expect(store.leftDrawerOpen).toBe(false)
    expect(store.rightOpen).toBe(false)
    expect(store.rightWidth).toBe(340)
    expect(store.rightTab).toBe('context')
    expect(store.rightPanel).toBe('inspector')
    expect(store.dockMode).toBe('compact')
    expect(store.dockTab).toBe('terminal')
  })

  it('Ctrl+B 语义：hidden ↔ 上次状态（图标轨会被记住）', () => {
    const store = useShellLayoutStore()
    store.setLeftIconRail(true)
    expect(store.leftMode).toBe('icons')

    store.toggleLeft()
    expect(store.leftMode).toBe('hidden')
    expect(store.leftLastMode).toBe('icons')

    store.toggleLeft()
    expect(store.leftMode).toBe('icons')
  })

  it('左栏宽度被 clamp 到 240–480 并持久化', () => {
    const storage = installStorage()
    setActivePinia(createPinia())
    const store = useShellLayoutStore()
    store.setLeftWidth(100)
    expect(store.leftWidth).toBe(240)
    store.setLeftWidth(380)
    expect(store.leftWidth).toBe(380)
    expect(readJson(storage, SHELL_LEFT_STORAGE_KEY)).toMatchObject({
      version: 1,
      mode: 'expanded',
      lastMode: 'expanded',
      width: 380,
    })
  })

  it('右栏升级工作台再回落：标签与检查器宽度都不丢', () => {
    const store = useShellLayoutStore()
    store.setRightTab('changes')
    store.setRightWidth(420)
    expect(store.rightOpen).toBe(false)

    store.upgradeToWorkbench()
    expect(store.rightOpen).toBe(true)
    expect(store.rightPanel).toBe('workbench')

    store.collapseWorkbench()
    expect(store.rightPanel).toBe('inspector')
    expect(store.rightTab).toBe('changes')
    expect(store.rightWidth).toBe(420)
  })

  it('openInspector 从工作台切回检查器并保持偏好', () => {
    const store = useShellLayoutStore()
    store.setRightWidth(400)
    store.setRightTab('files')
    store.upgradeToWorkbench()
    store.openInspector()
    expect(store.rightPanel).toBe('inspector')
    expect(store.rightOpen).toBe(true)
    expect(store.rightWidth).toBe(400)
    expect(store.rightTab).toBe('files')
  })

  it('关闭工作台态时回落检查器', () => {
    const store = useShellLayoutStore()
    store.upgradeToWorkbench()
    store.setRightOpen(false)
    expect(store.rightPanel).toBe('inspector')
    expect(store.rightOpen).toBe(false)
  })

  it('Ctrl+J 循环三态并持久化', () => {
    const storage = installStorage()
    setActivePinia(createPinia())
    const store = useShellLayoutStore()
    store.cycleDock()
    expect(store.dockMode).toBe('expanded')
    store.cycleDock()
    expect(store.dockMode).toBe('hidden')
    store.cycleDock()
    expect(store.dockMode).toBe('compact')
    expect(readJson(storage, SHELL_DOCK_STORAGE_KEY)).toMatchObject({
      version: 1,
      mode: 'compact',
      tab: 'terminal',
    })
  })

  it('抽屉开合只改内存，不写 left 键', () => {
    const storage = installStorage()
    setActivePinia(createPinia())
    const store = useShellLayoutStore()
    store.setLeftDrawerOpen(true)
    store.toggleLeftDrawer()
    expect(store.leftDrawerOpen).toBe(false)
    expect(storage.getItem(SHELL_LEFT_STORAGE_KEY)).toBeNull()
  })
})

describe('shellLayoutStore — 跨会话持久化', () => {
  it('重新创建 pinia 后从新键恢复（含三栏）', () => {
    const storage = installStorage()
    setActivePinia(createPinia())
    const first = useShellLayoutStore()
    first.setLeftMode('hidden')
    first.setLeftWidth(360)
    first.setRightOpen(true)
    first.setRightWidth(400)
    first.setRightTab('evidence')
    first.upgradeToWorkbench()
    first.setDockMode('expanded')

    setActivePinia(createPinia())
    const second = useShellLayoutStore()
    expect(second.leftMode).toBe('hidden')
    expect(second.leftWidth).toBe(360)
    expect(second.rightOpen).toBe(true)
    expect(second.rightWidth).toBe(400)
    expect(second.rightTab).toBe('evidence')
    expect(second.rightPanel).toBe('workbench')
    expect(second.dockMode).toBe('expanded')

    // 三把新键各自落盘，互不覆盖。
    expect(readJson(storage, SHELL_LEFT_STORAGE_KEY)).toMatchObject({ mode: 'hidden', width: 360 })
    expect(readJson(storage, SHELL_RIGHT_STORAGE_KEY)).toMatchObject({ open: true, width: 400 })
    expect(readJson(storage, SHELL_DOCK_STORAGE_KEY)).toMatchObject({ mode: 'expanded' })
  })

  it('新键损坏时只回落该栏默认值，不影响另外两栏', () => {
    installStorage({
      [SHELL_LEFT_STORAGE_KEY]: JSON.stringify({ version: 1, mode: 'icons', lastMode: 'icons', width: 300 }),
      [SHELL_RIGHT_STORAGE_KEY]: '{not-json',
      [SHELL_DOCK_STORAGE_KEY]: JSON.stringify({ version: 2, mode: 'expanded', tab: 'logs' }),
    })
    setActivePinia(createPinia())
    const store = useShellLayoutStore()
    expect(store.leftMode).toBe('icons')
    expect(store.leftWidth).toBe(300)
    expect(store.rightWidth).toBe(340)
    expect(store.rightTab).toBe('context')
    expect(store.rightPanel).toBe('inspector')
    // dock 版本不匹配 → 默认 compact/terminal
    expect(store.dockMode).toBe('compact')
    expect(store.dockTab).toBe('terminal')
  })

  it('单栏写失败不阻塞另外两栏落盘', () => {
    const storage = installStorage()
    storage.failKeys.add(SHELL_RIGHT_STORAGE_KEY)
    setActivePinia(createPinia())
    const store = useShellLayoutStore()

    store.setLeftWidth(380)
    store.setRightWidth(420)
    store.setDockMode('expanded')

    expect(readJson(storage, SHELL_LEFT_STORAGE_KEY)).toMatchObject({ width: 380 })
    // 右侧写失败 → 没有 right 键，但内存值已生效
    expect(storage.getItem(SHELL_RIGHT_STORAGE_KEY)).toBeNull()
    expect(store.rightWidth).toBe(420)
    expect(readJson(storage, SHELL_DOCK_STORAGE_KEY)).toMatchObject({ mode: 'expanded' })
  })
})

describe('shellLayoutStore — 旧键迁移（只读旧键，不删旧键）', () => {
  it('旧图标轨 + 旧左栏宽 → 新 left 键', () => {
    const seed = {
      [LEGACY_LEFT_ICON_RAIL_KEY]: '1',
      [SIDEBAR_WIDTH_STORAGE_KEY]: JSON.stringify({ version: 1, width: 380, source: 'custom' }),
    }
    const storage = installStorage(seed)
    setActivePinia(createPinia())
    const store = useShellLayoutStore()
    expect(store.leftMode).toBe('icons')
    expect(store.leftLastMode).toBe('icons')
    expect(store.leftWidth).toBe(380)

    // 只读不删：旧键仍在。
    expect(storage.getItem(LEGACY_LEFT_ICON_RAIL_KEY)).toBe('1')
    expect(storage.getItem(SIDEBAR_WIDTH_STORAGE_KEY)).not.toBeNull()
  })

  it('旧右栏宽 300 作为迁移值保留（不擅自抬到 340）', () => {
    installStorage({ [LEGACY_RIGHT_PANEL_WIDTH_KEY]: '300' })
    setActivePinia(createPinia())
    const store = useShellLayoutStore()
    expect(store.rightWidth).toBe(300)
  })

  it('旧右栏标签 tree → files，changes → changes，tasks/artifacts → evidence', () => {
    installStorage({
      [LEGACY_RIGHT_TABS_KEY]: JSON.stringify({ open: ['tasks', 'tree'], active: 'tree' }),
    })
    setActivePinia(createPinia())
    expect(useShellLayoutStore().rightTab).toBe('files')

    installStorage({
      [LEGACY_RIGHT_TABS_KEY]: JSON.stringify({ open: ['changes'], active: 'changes' }),
    })
    setActivePinia(createPinia())
    expect(useShellLayoutStore().rightTab).toBe('changes')

    installStorage({
      [LEGACY_RIGHT_TABS_KEY]: JSON.stringify({ open: ['tasks'], active: 'tasks' }),
    })
    setActivePinia(createPinia())
    expect(useShellLayoutStore().rightTab).toBe('evidence')

    installStorage({
      [LEGACY_RIGHT_TABS_KEY]: JSON.stringify({ open: ['artifacts'], active: 'artifacts' }),
    })
    setActivePinia(createPinia())
    expect(useShellLayoutStore().rightTab).toBe('evidence')
  })

  it('旧 ChatView 右栏开关只在新键缺失时回退', () => {
    installStorage({ [LEGACY_RIGHT_OPEN_KEY]: '1' })
    setActivePinia(createPinia())
    expect(useShellLayoutStore().rightOpen).toBe(true)

    installStorage({
      [SHELL_RIGHT_STORAGE_KEY]: JSON.stringify({
        version: 1, open: false, width: 340, tab: 'context', panel: 'inspector',
      }),
      [LEGACY_RIGHT_OPEN_KEY]: '1',
    })
    setActivePinia(createPinia())
    expect(useShellLayoutStore().rightOpen).toBe(false)
  })

  it('新键存在时不再被旧键覆盖', () => {
    installStorage({
      [SHELL_LEFT_STORAGE_KEY]: JSON.stringify({ version: 1, mode: 'expanded', lastMode: 'expanded', width: 260 }),
      [LEGACY_LEFT_ICON_RAIL_KEY]: '1',
      [SIDEBAR_WIDTH_STORAGE_KEY]: JSON.stringify({ version: 1, width: 480, source: 'custom' }),
    })
    setActivePinia(createPinia())
    const store = useShellLayoutStore()
    expect(store.leftMode).toBe('expanded')
    expect(store.leftWidth).toBe(260)
  })
})

describe('shellLayoutStore — 上下两向浮层互斥', () => {
  beforeEach(() => {
    installStorage()
    setActivePinia(createPinia())
  })

  it('底部上拉：关闭右槽、把 expanded/hidden 底栏收敛为 compact', () => {
    const store = useShellLayoutStore()
    store.setRightOpen(true)
    store.setDockMode('expanded')
    store.openBottomSheet()

    expect(store.bottomSheetOpen).toBe(true)
    expect(store.topSheetOpen).toBe(false)
    expect(store.rightOpen).toBe(false)
    expect(store.dockMode).toBe('compact')
  })

  it('底栏离开 compact（expanded/hidden）会关闭上拉面板', () => {
    const store = useShellLayoutStore()
    store.openBottomSheet()
    store.setDockMode('expanded')
    expect(store.bottomSheetOpen).toBe(false)
    store.openBottomSheet()
    store.setDockMode('hidden')
    expect(store.bottomSheetOpen).toBe(false)
  })

  it('顶部下拉与底部上拉互斥，并同样让右槽退场', () => {
    const store = useShellLayoutStore()
    store.openBottomSheet()
    store.setRightOpen(true)
    expect(store.bottomSheetOpen).toBe(false)

    store.openTopSheet()
    expect(store.topSheetOpen).toBe(true)
    expect(store.bottomSheetOpen).toBe(false)
    expect(store.rightOpen).toBe(false)
  })

  it('右槽重新打开会关闭两个浮层', () => {
    const store = useShellLayoutStore()
    store.openTopSheet()
    store.openInspector()
    expect(store.topSheetOpen).toBe(false)
    expect(store.bottomSheetOpen).toBe(false)
    expect(store.rightOpen).toBe(true)
  })

  it('重置关闭两个浮层', () => {
    const store = useShellLayoutStore()
    store.openBottomSheet()
    store.resetLayout()
    expect(store.bottomSheetOpen).toBe(false)
    expect(store.topSheetOpen).toBe(false)
  })
})

describe('shellLayoutStore — 重置', () => {
  it('重置恢复左 260 / 右 340 关闭 / 底栏 32，并写回默认 envelopes', () => {
    const storage = installStorage()
    setActivePinia(createPinia())
    const store = useShellLayoutStore()
    store.setLeftIconRail(true)
    store.setLeftWidth(400)
    store.setLeftDrawerOpen(true)
    store.setRightOpen(true)
    store.setRightWidth(420)
    store.setRightTab('evidence')
    store.upgradeToWorkbench()
    store.setDockMode('expanded')
    store.setDockTab('logs')

    store.resetLayout()

    expect(store.leftMode).toBe('expanded')
    expect(store.leftLastMode).toBe('expanded')
    expect(store.leftWidth).toBe(260)
    expect(store.leftDrawerOpen).toBe(false)
    expect(store.rightOpen).toBe(false)
    expect(store.rightWidth).toBe(340)
    expect(store.rightTab).toBe('context')
    expect(store.rightPanel).toBe('inspector')
    expect(store.workbenchWidth).toBe(520)
    expect(store.dockMode).toBe('compact')
    expect(store.dockTab).toBe('terminal')

    expect(readJson(storage, SHELL_LEFT_STORAGE_KEY)).toMatchObject({ mode: 'expanded', width: 260 })
    expect(readJson(storage, SHELL_RIGHT_STORAGE_KEY)).toMatchObject({ open: false, width: 340 })
    expect(readJson(storage, SHELL_DOCK_STORAGE_KEY)).toMatchObject({ mode: 'compact' })

    // 冷启动后仍是默认值（默认 envelopes 阻止旧键迁移回潮）。
    setActivePinia(createPinia())
    const restarted = useShellLayoutStore()
    expect(restarted.leftMode).toBe('expanded')
    expect(restarted.rightWidth).toBe(340)
    expect(restarted.dockMode).toBe('compact')
  })

  it('重置不触碰快捷键键（键盘偏好独立）', () => {
    const storage = installStorage({
      'marguerite.shortcuts': JSON.stringify({ 'toggle-sidebar': { enabled: false } }),
    })
    setActivePinia(createPinia())
    useShellLayoutStore().resetLayout()
    expect(storage.getItem('marguerite.shortcuts')).not.toBeNull()
  })

  it('stopSync 在无 BroadcastChannel 的环境下安全', () => {
    installStorage()
    setActivePinia(createPinia())
    const store = useShellLayoutStore()
    expect(() => store.stopSync()).not.toThrow()
  })
})
