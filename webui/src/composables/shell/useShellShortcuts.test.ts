// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, defineComponent, h, type App } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import {
  useShellShortcuts,
  type ShellShortcutHandlers,
  type UseShellShortcutsOptions,
  type UseShellShortcutsApi,
} from './shellShortcuts'
import { useShortcutsStore } from '@/stores/shortcuts'

const apps: App[] = []

function mountShortcuts(
  handlers: ShellShortcutHandlers,
  options: UseShellShortcutsOptions = {},
  configure?: (store: ReturnType<typeof useShortcutsStore>) => void,
): UseShellShortcutsApi {
  const pinia = createPinia()
  setActivePinia(pinia)
  const store = useShortcutsStore()
  configure?.(store)

  const host = document.createElement('div')
  document.body.appendChild(host)
  let api!: UseShellShortcutsApi
  const Root = defineComponent({
    setup() {
      api = useShellShortcuts(handlers, options)
      return () => h('div')
    },
  })
  const app = createApp(Root)
  app.use(pinia)
  app.mount(host)
  apps.push(app)
  return api
}

function press(
  key: string,
  modifiers: { ctrlKey?: boolean; shiftKey?: boolean; metaKey?: boolean } = {},
  target: EventTarget = document.body,
): KeyboardEvent {
  const event = new KeyboardEvent('keydown', {
    key,
    bubbles: true,
    cancelable: true,
    ...modifiers,
  })
  target.dispatchEvent(event)
  return event
}

beforeEach(() => {
  // 快捷键 store 会把禁用状态写进 localStorage；不清理会让后一个用例继承
  // 前一个用例的「toggle-sidebar 已禁用」。
  localStorage.clear()
  document.body.innerHTML = ''
})

afterEach(() => {
  while (apps.length) apps.pop()?.unmount()
  document.body.innerHTML = ''
  localStorage.clear()
})

describe('useShellShortcuts — 四个快捷键', () => {
  it('Ctrl+B 左栏 / Ctrl+J 底栏 / Ctrl+Shift+E 右栏 / Ctrl+K 命令面板', () => {
    const handlers: ShellShortcutHandlers = {
      toggleLeft: vi.fn(),
      toggleDock: vi.fn(),
      toggleInspector: vi.fn(),
      openCommandPalette: vi.fn(),
    }
    mountShortcuts(handlers)

    const b = press('b', { ctrlKey: true })
    expect(b.defaultPrevented).toBe(true)
    expect(handlers.toggleLeft).toHaveBeenCalledTimes(1)

    const j = press('j', { ctrlKey: true })
    expect(j.defaultPrevented).toBe(true)
    expect(handlers.toggleDock).toHaveBeenCalledTimes(1)

    const e = press('e', { ctrlKey: true, shiftKey: true })
    expect(e.defaultPrevented).toBe(true)
    expect(handlers.toggleInspector).toHaveBeenCalledTimes(1)

    const k = press('k', { ctrlKey: true })
    expect(k.defaultPrevented).toBe(true)
    expect(handlers.openCommandPalette).toHaveBeenCalledTimes(1)
  })

  it('Ctrl+Shift+J 底部上拉 / Ctrl+Shift+N 顶部下拉', () => {
    const handlers: ShellShortcutHandlers = {
      toggleLeft: vi.fn(),
      toggleDock: vi.fn(),
      toggleInspector: vi.fn(),
      toggleBottomPanel: vi.fn(),
      toggleTopPanel: vi.fn(),
      openCommandPalette: vi.fn(),
    }
    mountShortcuts(handlers)
    const bottom = press('j', { ctrlKey: true, shiftKey: true })
    expect(bottom.defaultPrevented).toBe(true)
    expect(handlers.toggleBottomPanel).toHaveBeenCalledTimes(1)
    const top = press('n', { ctrlKey: true, shiftKey: true })
    expect(top.defaultPrevented).toBe(true)
    expect(handlers.toggleTopPanel).toHaveBeenCalledTimes(1)
  })

  it('输入框内只放行结构键：Ctrl+B / Ctrl+Shift+E 生效，Ctrl+J / Ctrl+K 不拦截', () => {
    const handlers: ShellShortcutHandlers = {
      toggleLeft: vi.fn(),
      toggleDock: vi.fn(),
      toggleInspector: vi.fn(),
      openCommandPalette: vi.fn(),
    }
    mountShortcuts(handlers)

    const input = document.createElement('input')
    input.type = 'text'
    document.body.appendChild(input)
    const fromInput = press('j', { ctrlKey: true }, input)
    expect(fromInput.defaultPrevented).toBe(false)
    expect(handlers.toggleDock).not.toHaveBeenCalled()

    const paletteInInput = press('k', { ctrlKey: true }, input)
    expect(paletteInInput.defaultPrevented).toBe(false)
    expect(handlers.openCommandPalette).not.toHaveBeenCalled()

    // 聊天页输入框常驻焦点：结构键必须在输入区内也能用，否则是死键。
    const textarea = document.createElement('textarea')
    document.body.appendChild(textarea)
    const bInTextarea = press('b', { ctrlKey: true }, textarea)
    expect(bInTextarea.defaultPrevented).toBe(true)
    expect(handlers.toggleLeft).toHaveBeenCalledTimes(1)

    const editable = document.createElement('div')
    editable.setAttribute('contenteditable', 'true')
    document.body.appendChild(editable)
    const eInEditable = press('e', { ctrlKey: true, shiftKey: true }, editable)
    expect(eInEditable.defaultPrevented).toBe(true)
    expect(handlers.toggleInspector).toHaveBeenCalledTimes(1)
  })

  it('复选框上快捷键仍生效（非文本 input 不算输入区）', () => {
    const handlers: ShellShortcutHandlers = {
      toggleLeft: vi.fn(),
      toggleDock: vi.fn(),
      toggleInspector: vi.fn(),
      openCommandPalette: vi.fn(),
    }
    mountShortcuts(handlers)
    const checkbox = document.createElement('input')
    checkbox.type = 'checkbox'
    document.body.appendChild(checkbox)
    press('j', { ctrlKey: true }, checkbox)
    expect(handlers.toggleDock).toHaveBeenCalledTimes(1)
  })

  it('store 里禁用 toggle-sidebar 后 Ctrl+B 不再触发', () => {
    const handlers: ShellShortcutHandlers = {
      toggleLeft: vi.fn(),
      toggleDock: vi.fn(),
      toggleInspector: vi.fn(),
      openCommandPalette: vi.fn(),
    }
    mountShortcuts(handlers, {}, (store) => {
      store.setEnabled('toggle-sidebar', false)
    })
    const event = press('b', { ctrlKey: true })
    expect(event.defaultPrevented).toBe(false)
    expect(handlers.toggleLeft).not.toHaveBeenCalled()
  })
})

describe('useShellShortcuts — 冲突与提示', () => {
  it('覆盖成重复键时暴露 conflicts', () => {
    const handlers: ShellShortcutHandlers = {
      toggleLeft: vi.fn(),
      toggleDock: vi.fn(),
      toggleInspector: vi.fn(),
      openCommandPalette: vi.fn(),
    }
    const api = mountShortcuts(handlers, {
      bindings: { 'toggle-dock': { primary: true, key: 'b' } },
    })
    expect(api.bindings.value['toggle-dock']).toEqual({ primary: true, key: 'b' })
    expect(api.conflicts.value).toEqual([
      {
        id: 'toggle-dock',
        conflictsWith: 'toggle-left',
        binding: { primary: true, key: 'b' },
      },
    ])
  })

  it('aria-keyshortcuts 与可见提示同步实际绑定', () => {
    const handlers: ShellShortcutHandlers = {
      toggleLeft: vi.fn(),
      toggleDock: vi.fn(),
      toggleInspector: vi.fn(),
      openCommandPalette: vi.fn(),
    }
    const api = mountShortcuts(handlers, { mac: false })
    expect(api.ariaKeyshortcuts.value['toggle-inspector']).toBe('Control+Shift+E')
    expect(api.ariaKeyshortcuts.value['toggle-dock']).toBe('Control+J')
    expect(api.hintFor('toggle-inspector')).toBe('Ctrl+Shift+E')
    expect(api.hintFor('toggle-dock')).toBe('Ctrl+J')
  })

  it('用户改键后提示随之变化，且冲突按新键重算', () => {
    const handlers: ShellShortcutHandlers = {
      toggleLeft: vi.fn(),
      toggleDock: vi.fn(),
      toggleInspector: vi.fn(),
      openCommandPalette: vi.fn(),
    }
    const api = mountShortcuts(handlers, {
      bindings: { 'toggle-dock': { primary: true, alt: true, key: 'j' } },
      mac: false,
    })
    expect(api.hintFor('toggle-dock')).toBe('Ctrl+Alt+J')
    expect(api.conflicts.value).toEqual([])
  })

  it('includeCommandPalette=false 时不接管 Ctrl+K（App 保留自己的面板分支）', () => {
    const handlers: ShellShortcutHandlers = {
      toggleLeft: vi.fn(),
      toggleDock: vi.fn(),
      toggleInspector: vi.fn(),
      openCommandPalette: vi.fn(),
    }
    const api = mountShortcuts(handlers, { includeCommandPalette: false })
    expect(api.bindings.value['command-palette']).toBeNull()
    const event = press('k', { ctrlKey: true })
    expect(event.defaultPrevented).toBe(false)
    expect(handlers.openCommandPalette).not.toHaveBeenCalled()
  })

  it('guard 返回 false 时不拦截（设置浮层打开期间）', () => {
    const handlers: ShellShortcutHandlers = {
      toggleLeft: vi.fn(),
      toggleDock: vi.fn(),
      toggleInspector: vi.fn(),
      openCommandPalette: vi.fn(),
    }
    const gate = { open: true }
    mountShortcuts(handlers, { guard: () => !gate.open })
    const blocked = press('j', { ctrlKey: true })
    expect(blocked.defaultPrevented).toBe(false)
    expect(handlers.toggleDock).not.toHaveBeenCalled()

    gate.open = false
    const allowed = press('j', { ctrlKey: true })
    expect(allowed.defaultPrevented).toBe(true)
    expect(handlers.toggleDock).toHaveBeenCalledTimes(1)
  })
})
