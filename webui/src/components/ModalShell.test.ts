// @vitest-environment happy-dom
import { createApp, h, nextTick } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'

import ModalShell from './ModalShell.vue'

describe('ModalShell', () => {
  let app: ReturnType<typeof createApp> | null = null

  afterEach(() => {
    app?.unmount()
    app = null
    document.body.innerHTML = ''
  })

  it('keeps the explicit layer/layout/padding classes and emits only on overlay clicks', async () => {
    const onOverlay = vi.fn()
    const root = document.createElement('div')
    document.body.appendChild(root)
    app = createApp({
      render: () => h(ModalShell, {
        open: true,
        layer: 'modal-top',
        layout: 'grid',
        padded: true,
        onOverlay,
      }, {
        default: () => h('div', { class: 'shell-panel', onClick: (event: MouseEvent) => event.stopPropagation() }, 'panel'),
      }),
    })
    app.mount(root)
    await nextTick()

    const overlay = document.querySelector<HTMLElement>('.modal-overlay')
    expect(overlay?.classList.contains('modal-shell')).toBe(true)
    expect(overlay?.classList.contains('modal-shell--top')).toBe(true)
    expect(overlay?.classList.contains('modal-shell--grid')).toBe(true)
    expect(overlay?.classList.contains('modal-shell--padded')).toBe(true)
    expect(overlay?.textContent).toContain('panel')

    overlay?.dispatchEvent(new MouseEvent('click', { bubbles: true }))
    expect(onOverlay).toHaveBeenCalledTimes(1)

    document.querySelector<HTMLElement>('.shell-panel')?.dispatchEvent(new MouseEvent('click', { bubbles: true }))
    expect(onOverlay).toHaveBeenCalledTimes(1)
  })
})
