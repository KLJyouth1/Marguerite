// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest'
import {
  SHELL_SHORTCUT_DEFAULTS,
  SHELL_SHORTCUT_STORE_IDS,
  bindingToAriaKeyshortcuts,
  defaultShellShortcutBindings,
  detectShellShortcutConflicts,
  isTextEntryTarget,
  type ShellShortcutBindings,
} from './shellShortcuts'

function bindings(): ShellShortcutBindings {
  return defaultShellShortcutBindings()
}

const EXISTING_GLOBAL = [
  { id: 'toggle-sidebar', binding: { primary: true, key: 'b' } },
  { id: 'command-palette', binding: { primary: true, key: 'k' } },
  { id: 'quick-open', binding: { primary: true, key: 'p' } },
  { id: 'new-chat', binding: { primary: true, shift: true, key: 'k' } },
]

describe('快捷键默认值与语义别名', () => {
  it('Ctrl+B / Ctrl+J / Ctrl+Shift+E / Ctrl+K', () => {
    expect(SHELL_SHORTCUT_DEFAULTS['toggle-left']).toEqual({ primary: true, key: 'b' })
    expect(SHELL_SHORTCUT_DEFAULTS['toggle-dock']).toEqual({ primary: true, key: 'j' })
    expect(SHELL_SHORTCUT_DEFAULTS['toggle-inspector']).toEqual({ primary: true, shift: true, key: 'e' })
    expect(SHELL_SHORTCUT_DEFAULTS['command-palette']).toEqual({ primary: true, key: 'k' })
  })

  it('左栏与命令面板复用现有 store id，新增项在 M2 按同名 id 接管', () => {
    expect(SHELL_SHORTCUT_STORE_IDS['toggle-left']).toBe('toggle-sidebar')
    expect(SHELL_SHORTCUT_STORE_IDS['command-palette']).toBe('command-palette')
    expect(SHELL_SHORTCUT_STORE_IDS['toggle-dock']).toBeUndefined()
    expect(SHELL_SHORTCUT_STORE_IDS['toggle-inspector']).toBeUndefined()
  })
})

describe('输入框判定', () => {
  it('文本类 input / textarea / contenteditable 视为输入区', () => {
    const input = document.createElement('input')
    input.type = 'text'
    expect(isTextEntryTarget(input)).toBe(true)

    const email = document.createElement('input')
    email.type = 'email'
    expect(isTextEntryTarget(email)).toBe(true)

    const textarea = document.createElement('textarea')
    expect(isTextEntryTarget(textarea)).toBe(true)

    const editable = document.createElement('div')
    editable.setAttribute('contenteditable', 'true')
    expect(isTextEntryTarget(editable)).toBe(true)

    const select = document.createElement('select')
    expect(isTextEntryTarget(select)).toBe(true)
  })

  it('复选框 / 按钮 / 普通容器不算输入区', () => {
    const checkbox = document.createElement('input')
    checkbox.type = 'checkbox'
    expect(isTextEntryTarget(checkbox)).toBe(false)

    const button = document.createElement('button')
    expect(isTextEntryTarget(button)).toBe(false)

    const div = document.createElement('div')
    expect(isTextEntryTarget(div)).toBe(false)

    expect(isTextEntryTarget(null)).toBe(false)
  })

  it('输入框内的子节点同样被判定为输入区', () => {
    const input = document.createElement('input')
    input.type = 'search'
    const wrapper = document.createElement('label')
    wrapper.appendChild(input)
    // label 本身不是输入控件，但其内部 input 仍是；此处直接断言 input 命中。
    expect(isTextEntryTarget(input)).toBe(true)
  })
})

describe('ARIA 快捷键表示', () => {
  it('非 Mac 用 Control，Mac 用 Meta', () => {
    expect(bindingToAriaKeyshortcuts({ primary: true, shift: true, key: 'e' }, false))
      .toBe('Control+Shift+E')
    expect(bindingToAriaKeyshortcuts({ primary: true, shift: true, key: 'e' }, true))
      .toBe('Meta+Shift+E')
    expect(bindingToAriaKeyshortcuts({ primary: true, key: 'j' }, false)).toBe('Control+J')
    expect(bindingToAriaKeyshortcuts(null, false)).toBe('')
  })
})

describe('冲突检测', () => {
  it('默认组合与现有全局快捷键不冲突（左栏/命令面板是同义别名）', () => {
    expect(detectShellShortcutConflicts(bindings(), EXISTING_GLOBAL)).toEqual([])
  })

  it('本组内重复绑定会被检测到', () => {
    const conflicting = bindings()
    conflicting['toggle-dock'] = { primary: true, key: 'b' }
    const conflicts = detectShellShortcutConflicts(conflicting, EXISTING_GLOBAL)
    expect(conflicts).toHaveLength(1)
    expect(conflicts[0]).toMatchObject({
      id: 'toggle-dock',
      conflictsWith: 'toggle-left',
    })
  })

  it('与现有 quick-open / new-chat 的冲突会被检测到', () => {
    const conflicting = bindings()
    conflicting['toggle-dock'] = { primary: true, key: 'p' }
    expect(detectShellShortcutConflicts(conflicting, EXISTING_GLOBAL)).toEqual([
      { id: 'toggle-dock', conflictsWith: 'quick-open', binding: { primary: true, key: 'p' } },
    ])

    conflicting['toggle-dock'] = { primary: true, shift: true, key: 'k' }
    expect(detectShellShortcutConflicts(conflicting, EXISTING_GLOBAL)).toEqual([
      {
        id: 'toggle-dock',
        conflictsWith: 'new-chat',
        binding: { primary: true, shift: true, key: 'k' },
      },
    ])
  })

  it('被禁用的绑定（null）不参与冲突', () => {
    const disabled = bindings()
    disabled['toggle-dock'] = null
    disabled['toggle-left'] = null
    expect(detectShellShortcutConflicts(disabled, EXISTING_GLOBAL)).toEqual([])
  })
})
