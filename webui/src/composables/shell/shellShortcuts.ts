/**
 * 四栏外壳快捷键（M0 / M2）。
 *
 * 绑定关系（规格 §6.1）：
 *   Ctrl+B         左栏（复用现有 `toggle-sidebar`，语义即「左栏」）
 *   Ctrl+J         底栏（新增 `toggle-dock`；三态循环）
 *   Ctrl+Shift+E   右栏（新增 `toggle-inspector`）
 *   Ctrl+Shift+J   底部上拉大面板（新增 `toggle-bottom-panel`；与底栏三态分开）
 *   Ctrl+Shift+N   顶部下拉通知/状态（新增 `toggle-top-panel`）
 *   Ctrl+K         命令面板（复用现有 `command-palette`）
 *
 * 纪律：
 *   · **输入框外才生效**：焦点在文本域 / 可编辑区 / 文本类 input 时不拦截浏览器默认键。
 *   · **绑定来自快捷键 store**：已有 id 读 effectiveBinding（禁用后为 null，自然失效）；
 *     新增 id 暂时回落本模块默认值，等 M2 把它们写进 `stores/shortcuts.ts` 后，
 *     这里按同名 id 自动接管，不需要第二套映射。
 *   · **冲突检测**：与现有全局快捷键（quick-open / new-chat / …）和本组内其它
 *     快捷键逐对比较；检测结果暴露给消费方，不静默吞键。
 */
import { computed, onMounted, onUnmounted, type ComputedRef } from 'vue'
import { isMacPlatform } from '@/utils/browser'
import { bindingMatches, bindingsEqual, formatBinding, type Binding } from '@/utils/keychord'
import { SHORTCUT_DEFS, useShortcutsStore, type ShortcutId } from '@/stores/shortcuts'

export type ShellShortcutId =
  | 'toggle-left'
  | 'toggle-dock'
  | 'toggle-inspector'
  | 'toggle-bottom-panel'
  | 'toggle-top-panel'
  | 'command-palette'

export type ShellShortcutBindings = Record<ShellShortcutId, Binding | null>

/** 检查顺序：先长 chord（Shift）、后单 modifier。 */
export const SHELL_SHORTCUT_ORDER: readonly ShellShortcutId[] = [
  'toggle-top-panel',
  'toggle-bottom-panel',
  'toggle-inspector',
  'toggle-dock',
  'toggle-left',
  'command-palette',
]

/** 复用现有 store id 的语义别名；未列出的 id 与 store id 同名。 */
export const SHELL_SHORTCUT_STORE_IDS: Partial<Record<ShellShortcutId, ShortcutId>> = {
  'toggle-left': 'toggle-sidebar',
  'command-palette': 'command-palette',
}

export const SHELL_SHORTCUT_DEFAULTS: Readonly<Record<ShellShortcutId, Binding>> = {
  'toggle-left': { primary: true, key: 'b' },
  'toggle-dock': { primary: true, key: 'j' },
  'toggle-inspector': { primary: true, shift: true, key: 'e' },
  'toggle-bottom-panel': { primary: true, shift: true, key: 'j' },
  'toggle-top-panel': { primary: true, shift: true, key: 'n' },
  'command-palette': { primary: true, key: 'k' },
}

/** 文本类 input；按钮/勾选/文件等控件不算输入框，快捷键仍应生效。 */
const TEXT_INPUT_TYPES = new Set([
  'text',
  'search',
  'email',
  'url',
  'tel',
  'password',
  'number',
  'date',
  'datetime-local',
  'month',
  'week',
  'time',
])

/**
 * 即使焦点在输入框内也生效的结构键。
 *
 * 聊天页的输入框是常驻焦点（实测：进入 /chat 后 activeElement 就是 textarea），
 * 如果 Ctrl+B / Ctrl+Shift+E 也按「输入框内不拦截」处理，它们在真实入口里就是死键。
 * Ctrl+J 仍按规格保持输入框内不拦截（避免和输入换行/历史键冲突）。
 */
const INPUT_SAFE_SHORTCUTS = new Set<ShellShortcutId>(['toggle-left', 'toggle-inspector'])

/**
 * 事件目标是否处在「正在输入」的位置。
 * 与 `AppContextMenu.vue` 的 isEditable 同源，但额外放行非文本 input，
 * 避免在复选框/按钮上按快捷键时被误判为输入区。
 */
export function isTextEntryTarget(target: EventTarget | null | undefined): boolean {
  if (!target || typeof target !== 'object') return false
  const element = target as HTMLElement
  if (typeof element.closest !== 'function') return false
  if (element.closest('textarea, select, [contenteditable="true"], [contenteditable=""]')) {
    return true
  }
  const input = element.closest('input')
  if (!input) return false
  const type = (input.getAttribute('type') || 'text').toLowerCase()
  return TEXT_INPUT_TYPES.has(type)
}

/** ARIA `aria-keyshortcuts` 值（平台相关：Mac 用 Meta，其余 Control）。 */
export function bindingToAriaKeyshortcuts(binding: Binding | null, mac: boolean): string {
  if (!binding) return ''
  const parts: string[] = []
  if (binding.primary) parts.push(mac ? 'Meta' : 'Control')
  if (binding.alt) parts.push('Alt')
  if (binding.shift) parts.push('Shift')
  const key = binding.key
  parts.push(key.length === 1 ? key.toUpperCase() : key.charAt(0).toUpperCase() + key.slice(1))
  return parts.join('+')
}

/** 默认绑定集合（未被 store 覆盖时使用）。 */
export function defaultShellShortcutBindings(): ShellShortcutBindings {
  return {
    'toggle-left': { ...SHELL_SHORTCUT_DEFAULTS['toggle-left'] },
    'toggle-dock': { ...SHELL_SHORTCUT_DEFAULTS['toggle-dock'] },
    'toggle-inspector': { ...SHELL_SHORTCUT_DEFAULTS['toggle-inspector'] },
    'toggle-bottom-panel': { ...SHELL_SHORTCUT_DEFAULTS['toggle-bottom-panel'] },
    'toggle-top-panel': { ...SHELL_SHORTCUT_DEFAULTS['toggle-top-panel'] },
    'command-palette': { ...SHELL_SHORTCUT_DEFAULTS['command-palette'] },
  }
}

export interface ShellShortcutConflict {
  id: ShellShortcutId
  /** 冲突对象：本组另一个 id，或现有全局快捷键 id。 */
  conflictsWith: string
  binding: Binding
}

/**
 * 冲突检测：本组内部 + 与外部全局快捷键逐对比较。
 * 语义别名（toggle-left ↔ toggle-sidebar、command-palette ↔ command-palette）
 * 视为同一条快捷键：外部别名已并入本组绑定，不重复报告。
 */
export function detectShellShortcutConflicts(
  bindings: ShellShortcutBindings,
  external: ReadonlyArray<{ id: string; binding: Binding | null }> = [],
): ShellShortcutConflict[] {
  const conflicts: ShellShortcutConflict[] = []
  const aliasedIds = new Set(Object.values(SHELL_SHORTCUT_STORE_IDS))
  SHELL_SHORTCUT_ORDER.forEach((id, index) => {
    const binding = bindings[id]
    if (!binding) return
    for (const item of external) {
      // 同一语义的 store id（或别名）已在本组里，跳过自身/别名重复报告。
      if (item.id === id || aliasedIds.has(item.id as ShortcutId)) continue
      if (item.binding && bindingsEqual(binding, item.binding)) {
        conflicts.push({ id, conflictsWith: item.id, binding })
      }
    }
    for (const other of SHELL_SHORTCUT_ORDER.slice(index + 1)) {
      const otherBinding = bindings[other]
      if (otherBinding && bindingsEqual(binding, otherBinding)) {
        conflicts.push({ id, conflictsWith: other, binding })
      }
    }
  })
  return conflicts
}

type StoreShortcutState = { enabled?: boolean; binding?: Binding | null }

function readStoreShortcut(
  store: ReturnType<typeof useShortcutsStore>,
  id: string,
): StoreShortcutState | undefined {
  const states = store.states as unknown as Record<string, StoreShortcutState | undefined>
  return states[id]
}

export interface ShellShortcutHandlers {
  toggleLeft: () => void
  toggleDock: () => void
  toggleInspector: () => void
  toggleBottomPanel?: () => void
  toggleTopPanel?: () => void
  openCommandPalette: () => void
}

const HANDLER_BY_ID: Record<ShellShortcutId, keyof ShellShortcutHandlers> = {
  'toggle-left': 'toggleLeft',
  'toggle-dock': 'toggleDock',
  'toggle-inspector': 'toggleInspector',
  'toggle-bottom-panel': 'toggleBottomPanel',
  'toggle-top-panel': 'toggleTopPanel',
  'command-palette': 'openCommandPalette',
}

export interface UseShellShortcutsOptions {
  /** 监听目标，默认 window（单测可注入元素/假 window）。 */
  target?: Window
  mac?: boolean
  /** 覆盖某些绑定（测试/上层实验用）；null 表示禁用。 */
  bindings?: Partial<ShellShortcutBindings>
  /**
   * 是否接管 Ctrl+K 命令面板。App.vue 已有自己的命令面板分支（允许在输入框内
   * 触发），接线时传 false，避免同一次按键被两处处理。
   */
  includeCommandPalette?: boolean
  /** 额外守卫：返回 false 时不拦截（例如设置浮层打开期间）。 */
  guard?: () => boolean
}

export interface UseShellShortcutsApi {
  bindings: ComputedRef<ShellShortcutBindings>
  conflicts: ComputedRef<ShellShortcutConflict[]>
  ariaKeyshortcuts: ComputedRef<Record<ShellShortcutId, string>>
  /** 可见提示用实际绑定生成（用户改键后提示同步）。 */
  hintFor: (id: ShellShortcutId) => string
}

export function useShellShortcuts(
  handlers: ShellShortcutHandlers,
  options: UseShellShortcutsOptions = {},
): UseShellShortcutsApi {
  const store = useShortcutsStore()
  const mac = options.mac ?? isMacPlatform()

  const bindings = computed<ShellShortcutBindings>(() => {
    const resolved = defaultShellShortcutBindings()
    for (const id of SHELL_SHORTCUT_ORDER) {
      if (id === 'command-palette' && options.includeCommandPalette === false) {
        resolved[id] = null
        continue
      }
      const storeId = SHELL_SHORTCUT_STORE_IDS[id] ?? id
      const state = readStoreShortcut(store, storeId)
      if (state) {
        // 已有 id：禁用 → null；否则用用户改过的绑定。
        resolved[id] = state.enabled ? (state.binding ?? resolved[id]) : null
      }
      const override = options.bindings?.[id]
      if (override !== undefined) resolved[id] = override
    }
    return resolved
  })

  const conflicts = computed(() => detectShellShortcutConflicts(
    bindings.value,
    SHORTCUT_DEFS.map(def => ({
      id: def.id as string,
      binding: store.effectiveBinding(def.id),
    })),
  ))

  const ariaKeyshortcuts = computed<Record<ShellShortcutId, string>>(() => {
    const out = {} as Record<ShellShortcutId, string>
    for (const id of SHELL_SHORTCUT_ORDER) {
      out[id] = bindingToAriaKeyshortcuts(bindings.value[id], mac)
    }
    return out
  })

  function hintFor(id: ShellShortcutId): string {
    return formatBinding(bindings.value[id], mac)
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing) return
    if (options.guard && !options.guard()) return
    // 输入框内只拦截「允许在输入区生效」的结构键；其余键不抢浏览器默认行为。
    const inTextEntry = isTextEntryTarget(event.target)
    for (const id of SHELL_SHORTCUT_ORDER) {
      if (inTextEntry && !INPUT_SAFE_SHORTCUTS.has(id)) continue
      const binding = bindings.value[id]
      if (!binding || !bindingMatches(event, binding, mac)) continue
      const handler = handlers[HANDLER_BY_ID[id]]
      if (!handler) continue
      event.preventDefault()
      if (event.repeat) return
      handler()
      return
    }
  }

  const target = options.target
    ?? (typeof window === 'undefined' ? undefined : window)
  onMounted(() => {
    target?.addEventListener('keydown', onKeydown)
  })
  onUnmounted(() => {
    target?.removeEventListener('keydown', onKeydown)
  })

  return { bindings, conflicts, ariaKeyshortcuts, hintFor }
}
