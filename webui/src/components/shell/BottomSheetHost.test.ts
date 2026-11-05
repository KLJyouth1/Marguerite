// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import i18n from '@/i18n'
import BottomSheetHost from './BottomSheetHost.vue'

const apps: App[] = []

function mountSheet(open: boolean) {
  const host = document.createElement('div')
  host.className = 'chat'
  document.body.appendChild(host)
  const onClose = vi.fn()
  const onTab = vi.fn()
  const app = createApp(BottomSheetHost, {
    open,
    dockHeight: 32,
    tab: 'terminal',
    shortcutHint: 'Ctrl+Shift+J',
    onClose,
    'onUpdate:tab': onTab,
  })
  app.use(i18n)
  app.mount(host)
  apps.push(app)
  return { host, onClose, onTab }
}

afterEach(() => {
  while (apps.length) apps.pop()?.unmount()
  document.body.innerHTML = ''
})

describe('BottomSheetHost — 模态语义与关闭', () => {
  it('打开时是 aria-modal 对话框，有遮罩与关闭按钮', async () => {
    const { host } = mountSheet(true)
    await nextTick()
    const panel = host.querySelector<HTMLElement>('[data-testid="bottom-sheet"]')!
    expect(panel).not.toBeNull()
    expect(panel.getAttribute('role')).toBe('dialog')
    expect(panel.getAttribute('aria-modal')).toBe('true')
    expect(host.querySelector('[data-testid="bottom-sheet-scrim"]')).not.toBeNull()
    expect(host.querySelector('[data-testid="bottom-sheet-close"]')).not.toBeNull()
    expect(host.querySelector('[data-testid="bottom-sheet-tab-terminal"]')).not.toBeNull()
  })

  it('关闭按钮 emit close；Esc 在 document 捕获阶段关闭', async () => {
    const { host, onClose } = mountSheet(true)
    await nextTick()
    host.querySelector<HTMLElement>('[data-testid="bottom-sheet-close"]')!.click()
    expect(onClose).toHaveBeenCalledTimes(1)

    const escape = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
    document.dispatchEvent(escape)
    expect(escape.defaultPrevented).toBe(true)
    expect(onClose).toHaveBeenCalledTimes(2)
  })

  it('关闭态不渲染任何面板或遮罩', async () => {
    const { host } = mountSheet(false)
    await nextTick()
    expect(host.querySelector('[data-testid="bottom-sheet"]')).toBeNull()
    expect(host.querySelector('[data-testid="bottom-sheet-scrim"]')).toBeNull()
  })
})
