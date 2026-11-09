// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { readFileSync } from 'node:fs'
import i18n from '@/i18n'
import ComposerReferenceChips from './ComposerReferenceChips.vue'
import type { ContextRefItem } from '@/composables/chat/contextRefs'
import type { Attachment } from '@/types/chat'

let app: App<Element> | null = null

function refs(count: number): ContextRefItem[] {
  return Array.from({ length: count }, (_, index) => ({
    kind: index % 2 ? 'mcp' : 'skill',
    id: `ref-${index}`,
    label: `ref-${index}`,
  }))
}

function mount(references: ContextRefItem[], attachments: Attachment[] = []) {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const listeners: Array<[string, unknown[]]> = []
  app = createApp(ComposerReferenceChips, {
    references,
    attachments,
    onRemoveReference: (...args: unknown[]) => listeners.push(['removeReference', args]),
    onRemoveAttachment: (...args: unknown[]) => listeners.push(['removeAttachment', args]),
  })
  app.use(i18n)
  app.mount(host)
  return { host, listeners }
}

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  i18n.global.locale.value = 'en'
})

describe('ComposerReferenceChips', () => {
  it('collapses large reference sets with an explicit total and expands without losing removals', async () => {
    const { host, listeners } = mount(refs(7))
    await nextTick()

    expect(host.querySelectorAll('.composer-chip')).toHaveLength(4)
    const toggle = host.querySelector<HTMLButtonElement>('[data-testid="reference-chip-toggle"]')
    expect(toggle?.textContent).toContain('7')
    expect(toggle?.textContent).toContain('3')

    toggle?.click()
    await nextTick()
    expect(host.querySelectorAll('.composer-chip')).toHaveLength(7)

    host.querySelector<HTMLButtonElement>('[data-reference-kind="mcp"] .composer-chip__remove')?.click()
    expect(listeners).toEqual([['removeReference', ['mcp', 'ref-1']]])
  })

  it('keeps a stable zone before chips arrive and reserves 32px removal targets', async () => {
    const { host } = mount([])
    await nextTick()
    expect(host.querySelector('[data-testid="composer-chip-zone"]')).not.toBeNull()

    const source = readFileSync('src/components/chat/ComposerReferenceChips.vue', 'utf8')
    expect(source).toContain('--composer-chip-row-height')
    expect(source).toContain('min-height: 32px')
    expect(source).toContain('min-width: 32px')
  })

  it('uses the existing attachment entities, including image thumbnails and individual removal', async () => {
    const { host, listeners } = mount([], [{
      kind: 'inline',
      local_id: 9,
      name: 'capture.png',
      mime: 'image/png',
      data: 'aW1hZ2U=',
      dataUrl: 'data:image/png;base64,aW1hZ2U=',
    }])
    await nextTick()

    expect(host.querySelector<HTMLImageElement>('.composer-chip__thumb')?.src).toContain('data:image/png')
    host.querySelector<HTMLButtonElement>('.composer-chip__remove')?.click()
    expect(listeners).toEqual([['removeAttachment', [0]]])
  })
})
