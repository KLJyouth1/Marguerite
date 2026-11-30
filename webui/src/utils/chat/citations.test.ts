// @vitest-environment happy-dom

import { describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, ref } from 'vue'
import i18n from '@/i18n'
import SourcesRow from '@/components/chat/SourcesRow.vue'
import { toSources } from './toSources'
import { decorateCitations } from './citations'
import type { SourcePart } from '@/types/parts'

const sources: SourcePart[] = [
  {
    sourceId: 1,
    url: 'https://example.com/a',
    title: 'Example result',
    domain: 'example.com',
  },
]

describe('decorateCitations', () => {
  it('opens the passage from a saved report and only renders safe external links', async () => {
    const report = toSources({ role: 'assistant', displayRole: 'assistant', roleLabel: '', timeStr: '', showHeader: false,
      text: '发现 [S1]\n\n### 参考原文\n\n[S1] [手册] 第一行\n第二行\n  引用: kb://doc_7/chunk/3\n',
    })
    const row = ref<InstanceType<typeof SourcesRow>>()
    const host = document.createElement('div')
    const app = createApp(() => h(SourcesRow, { ref: row, calls: [], sources: [
      ...report, { ...sources[0], sourceId: 2 },
      { ...sources[0], sourceId: 3, url: 'javascript:void(0)' },
    ] }))
    app.use(i18n).mount(host)
    try {
      const body = document.createElement('div')
      body.textContent = '发现 [S1]'
      decorateCitations(body, report, { labelFor: () => '手册', onActivate: id => row.value?.focusSource(id) })
      expect(host.querySelector('ul')).toBeNull()
      body.querySelector('button')!.click()
      await nextTick()
      await nextTick()
      const active = host.querySelector('.sources-row__item--pulse')
      expect(active?.querySelector('p')?.textContent).toBe('第一行\n第二行')
      expect(active?.querySelector('code')?.textContent).toBe('kb://doc_7/chunk/3')
      expect(Array.from(host.querySelectorAll('a'), link => link.href)).toEqual(['https://example.com/a'])
    } finally {
      app.unmount()
    }
  })

  it('activates the KB passage by its tool marker in a mixed turn', () => {
    const root = document.createElement('div')
    root.textContent = '引用 [S1]'
    const onActivate = vi.fn()
    decorateCitations(root, [...sources, { ...sources[0], sourceId: 2, kbMarker: 'S1' }], {
      onActivate, labelFor: () => '手册',
    })
    const button = root.querySelector('button')
    expect(button?.textContent).toBe('[S1]')
    button?.click()
    expect(onActivate).toHaveBeenCalledWith(2)
  })

  it('creates pills for valid citations and reports missing ids', () => {
    const root = document.createElement('div')
    root.textContent = 'Supported [1], missing [9].'
    const onActivate = vi.fn()
    let missing: number[] = []

    const created = decorateCitations(root, sources, {
      onActivate,
      labelFor: () => 'Example result',
      onMissingCitations: ids => {
        missing = ids
      },
    })

    const pill = root.querySelector<HTMLButtonElement>('button.citation-pill')
    expect(created).toBe(1)
    expect(pill?.textContent).toBe('[1]')
    expect(pill?.getAttribute('data-citation')).toBe('1')
    expect(root.textContent).toContain('[9]')
    expect(missing).toEqual([9])
  })

  it('does not report missing citations when there are no sources', () => {
    const root = document.createElement('div')
    root.textContent = 'Nothing should be upgraded [1].'
    const onMissingCitations = vi.fn()

    const created = decorateCitations(root, [], {
      onActivate: vi.fn(),
      labelFor: () => '',
      onMissingCitations,
    })

    expect(created).toBe(0)
    expect(root.querySelector('button.citation-pill')).toBeNull()
    expect(onMissingCitations).not.toHaveBeenCalled()
  })
})
