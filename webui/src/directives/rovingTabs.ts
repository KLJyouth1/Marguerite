import type { Directive } from 'vue'

/**
 * Roving-tabindex keyboard support for `role="tablist"` containers.
 *
 * The existing tab markup already binds `aria-selected` to view state and
 * activates on click. This directive only adds what is missing: one tab in the
 * Tab order, arrow keys / Home / End to move between tabs, and activation by
 * delegating to the same click handler the pointer uses. It never invents its
 * own selection state, so `aria-selected` can never drift from the view.
 */
type TabEl = HTMLElement & { disabled?: boolean }

function tabsOf(root: HTMLElement): TabEl[] {
  return Array.from(root.querySelectorAll<TabEl>('[role="tab"]'))
    .filter((tab) => !tab.hasAttribute('disabled') && tab.getAttribute('aria-disabled') !== 'true')
}

function selectedIndex(tabs: TabEl[]): number {
  const index = tabs.findIndex((tab) => tab.getAttribute('aria-selected') === 'true')
  return index >= 0 ? index : 0
}

function syncTabindex(root: HTMLElement): void {
  const tabs = tabsOf(root)
  if (!tabs.length) return
  const active = selectedIndex(tabs)
  tabs.forEach((tab, index) => tab.setAttribute('tabindex', index === active ? '0' : '-1'))
}

function onKeydown(event: KeyboardEvent): void {
  const root = event.currentTarget as HTMLElement | null
  if (!root) return
  const tabs = tabsOf(root)
  if (tabs.length < 2) return
  const current = tabs.indexOf(document.activeElement as TabEl)
  if (current < 0) return
  const vertical = root.getAttribute('aria-orientation') === 'vertical'
  const nextKey = vertical ? 'ArrowDown' : 'ArrowRight'
  const prevKey = vertical ? 'ArrowUp' : 'ArrowLeft'
  let target = -1
  if (event.key === nextKey) target = (current + 1) % tabs.length
  else if (event.key === prevKey) target = (current - 1 + tabs.length) % tabs.length
  else if (event.key === 'Home') target = 0
  else if (event.key === 'End') target = tabs.length - 1
  else return
  event.preventDefault()
  const next = tabs[target]
  if (!next) return
  next.focus()
  // Activation goes through the view's own click handler so state and
  // aria-selected stay owned by the component.
  next.click()
  syncTabindex(root)
}

const handlers = new WeakMap<HTMLElement, (event: KeyboardEvent) => void>()

export const vRovingTabs: Directive<HTMLElement> = {
  mounted(root) {
    const handler = (event: KeyboardEvent) => onKeydown(event)
    handlers.set(root, handler)
    root.addEventListener('keydown', handler)
    syncTabindex(root)
  },
  updated(root) {
    syncTabindex(root)
  },
  unmounted(root) {
    const handler = handlers.get(root)
    if (handler) root.removeEventListener('keydown', handler)
    handlers.delete(root)
  },
}
