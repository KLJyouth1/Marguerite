/**
 * OfficeStudio.test.ts — vitest + @vue/test-utils.
 * Run from the webui: `npm run test:unit -- OfficeStudio`
 * Covers: doc-type switching, citation/figure/table numbering,
 * in-browser export producing a file, and honest .docx/.pptx handling.
 */
import { describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import { mount } from '@vue/test-utils'
import OfficeStudio from './OfficeStudio.vue'

function mountStudio(initialDocType: 'enterprise' | 'deck' | 'paper' = 'enterprise') {
  return mount(OfficeStudio, { props: { initialDocType } })
}

describe('OfficeStudio', () => {
  it('switches document type and shows only that type’s panel', async () => {
    const wrapper = mountStudio('enterprise')
    expect(wrapper.find('[data-testid="panel-enterprise"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="panel-deck"]').exists()).toBe(false)

    await wrapper.find('[data-testid="doc-type-deck"]').trigger('click')
    expect(wrapper.find('[data-testid="panel-deck"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="slide-canvas"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="panel-enterprise"]').exists()).toBe(false)
    expect(wrapper.emitted('doc-type-change')?.[0]).toEqual(['deck'])

    await wrapper.find('[data-testid="doc-type-paper"]').trigger('click')
    expect(wrapper.find('[data-testid="panel-paper"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="reference-list"]').exists()).toBe(true)
  })

  it('numbers citations [S1]-style, figures and tables from 1', () => {
    const wrapper = mountStudio('paper')
    const vm = wrapper.vm as unknown as {
      citationLabel: (i: number) => string
      figureLabel: (i: number) => string
      tableLabel: (i: number) => string
      insertCitation: (i: number) => void
      paper: { results: string }
    }
    expect(vm.citationLabel(0)).toBe('[S1]')
    expect(vm.citationLabel(1)).toBe('[S2]')
    expect(vm.figureLabel(0)).toBe('Figure 1')
    expect(vm.tableLabel(1)).toBe('Table 2')

    // Inserting a citation appends its slot to Results.
    vm.insertCitation(1)
    expect(vm.paper.results).toContain('[S2]')
  })

  it('the deck has a 16:9 canvas, speaker notes and a rehearsal timer', async () => {
    const wrapper = mountStudio('deck')
    const vm = wrapper.vm as unknown as {
      tickRehearsal: () => void
      formattedTime: string
      rehearsalSeconds: number
    }
    expect(wrapper.find('[data-testid="slide-canvas"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="speaker-notes"]').exists()).toBe(true)

    await wrapper.find('[data-testid="slide-2"]').trigger('click')
    expect(wrapper.find('[data-testid="slide-canvas"]').attributes('data-slide-kind')).toBe('chart')

    vm.tickRehearsal()
    vm.tickRehearsal()
    expect(vm.rehearsalSeconds).toBe(2)
    expect(vm.formattedTime).toBe('00:02')
  })

  it('in-browser export produces a downloadable file', async () => {
    const wrapper = mountStudio('enterprise')
    const vm = wrapper.vm as unknown as { exportFile: (f: 'md' | 'html') => void; buildMarkdown: () => string }

    const createObjectURL = vi.fn((_blob: Blob) => 'blob:mock-url')
    const revokeObjectURL = vi.fn()
    vi.stubGlobal('URL', { ...URL, createObjectURL, revokeObjectURL })
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})

    try {
      expect(vm.buildMarkdown()).toContain('Marguerite — Quarterly Review')
      vm.exportFile('md')
      await nextTick()
      expect(createObjectURL).toHaveBeenCalledTimes(1)
      const blob = createObjectURL.mock.calls[0][0]
      expect(blob).toBeInstanceOf(Blob)
      expect(blob.type).toBe('text/markdown')
      expect(click).toHaveBeenCalled()
      expect(revokeObjectURL).toHaveBeenCalledWith('blob:mock-url')
      expect(wrapper.find('[data-testid="export-note"]').text()).toContain('Exported enterprise-document.md')
    } finally {
      click.mockRestore()
      vi.unstubAllGlobals()
    }
  })

  it('.docx/.pptx export downloads nothing and says the pack is not wired', async () => {
    const wrapper = mountStudio('deck')
    const vm = wrapper.vm as unknown as { exportOfficePack: (f: 'docx' | 'pptx') => void }

    const createObjectURL = vi.fn(() => 'blob:mock-url')
    vi.stubGlobal('URL', { ...URL, createObjectURL, revokeObjectURL: vi.fn() })
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})

    try {
      vm.exportOfficePack('pptx')
      await nextTick()
      expect(createObjectURL).not.toHaveBeenCalled()
      expect(click).not.toHaveBeenCalled()
      expect(wrapper.find('[data-testid="export-note"]').text()).toContain('not wired in this layer')
      expect(wrapper.emitted('office-pack-requested')?.[0]).toEqual(['pptx'])
    } finally {
      click.mockRestore()
      vi.unstubAllGlobals()
    }
  })
})
