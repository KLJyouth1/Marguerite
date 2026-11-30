/**
 * OfficeStudio.test.ts — vitest + @vue/test-utils.
 * Run from the webui: `npm run test:unit -- OfficeStudio`
 * Covers: doc-type switching, citation/figure/table numbering,
 * in-browser export producing a file, and .docx/.pptx export through
 * the wired office-docs pack (useCapabilityPacks().run()).
 *
 * The packs store is mocked (vi.mock): the tests assert what the
 * component asks the store to do and how it reports each outcome —
 * success with/without a download link, pack failure, unregistered
 * pack, and the busy state. They do not call the real gateway.
 */
import { describe, expect, it, vi, beforeEach } from 'vitest'
import { nextTick } from 'vue'
import { flushPromises, mount } from '@vue/test-utils'
import OfficeStudio from './OfficeStudio.vue'

/** The fake store behind `@/capabilities/packs/store` (hoisted: the
 *  vi.mock factory below runs before these declarations). */
const mocks = vi.hoisted(() => ({
  run: vi.fn(),
  selectPack: vi.fn(),
  selectAction: vi.fn(),
  setParam: vi.fn(),
  activePack: { value: { id: 'office-docs' } },
}))

vi.mock('@/capabilities/packs/store', () => ({
  useCapabilityPacks: () => mocks,
}))

type PackFormat = 'docx' | 'pptx'

function okResult(format: PackFormat, overrides: Record<string, unknown> = {}) {
  return {
    ok: true,
    packId: 'office-docs',
    action: format,
    summary: '3 pages · 12.0 KB · 120 ms',
    files: [
      {
        name: format === 'docx' ? 'enterprise-document.docx' : 'competition-deck.pptx',
        path: '/srv/out/enterprise-document.docx',
        bytes: 12345,
        mime: 'application/octet-stream',
        downloadUrl: '/api/office/download?id=abc',
      },
    ],
    preview: { kind: 'none' },
    warnings: [],
    ...overrides,
  }
}

function failResult(format: PackFormat) {
  return {
    ok: false,
    code: 'OFFICE_GENERATE_FAILED',
    packId: 'office-docs',
    action: format,
    files: [],
    preview: { kind: 'none' },
    error: 'pyengine gateway unreachable',
    remedy: '确认侧车（pyengine 网关）在运行，再重试',
    warnings: [],
  }
}

function mountStudio(initialDocType: 'enterprise' | 'deck' | 'paper' = 'enterprise') {
  return mount(OfficeStudio, { props: { initialDocType } })
}

beforeEach(() => {
  vi.clearAllMocks()
  mocks.activePack.value = { id: 'office-docs' }
  mocks.run.mockResolvedValue(okResult('docx'))
})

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

  it('.docx export runs the office-docs pack with the document’s own content and downloads the real file', async () => {
    const wrapper = mountStudio('enterprise')
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})
    const createObjectURL = vi.fn(() => 'blob:mock-url')
    vi.stubGlobal('URL', { ...URL, createObjectURL, revokeObjectURL: vi.fn() })

    try {
      await wrapper.find('[data-testid="export-docx"]').trigger('click')
      await flushPromises()
      await nextTick()

      // The store was driven in the order it requires: select the pack
      // and action first (both reset params), then set the params.
      expect(mocks.selectPack).toHaveBeenCalledWith('office-docs')
      expect(mocks.selectAction).toHaveBeenCalledWith('docx')
      expect(mocks.setParam).toHaveBeenCalledWith('template', 'formal-report')
      expect(mocks.setParam).toHaveBeenCalledWith('title', 'Marguerite — Quarterly Review')
      const outlineCall = mocks.setParam.mock.calls.find((c) => c[0] === 'outline')
      expect(outlineCall).toBeDefined()
      expect(String(outlineCall?.[1])).toContain('# Executive summary')
      expect(String(outlineCall?.[1])).toContain('| Release | Desktop 0.2.25 |')
      expect(mocks.run).toHaveBeenCalledTimes(1)

      // Real download: the gateway's link, not a fabricated blob.
      expect(createObjectURL).not.toHaveBeenCalled()
      expect(click).toHaveBeenCalledTimes(1)
      expect(wrapper.find('[data-testid="export-note"]').text()).toContain('Exported enterprise-document.docx')
      expect(wrapper.find('[data-testid="export-note"]').text()).toContain('download started')
      expect(wrapper.emitted('office-pack-requested')?.[0]).toEqual(['docx'])
      expect(wrapper.emitted('exported')?.[0]).toEqual([
        { format: 'docx', filename: 'enterprise-document.docx' },
      ])
    } finally {
      click.mockRestore()
      vi.unstubAllGlobals()
    }
  })

  it('.pptx export without a download link reports the real path and downloads nothing', async () => {
    mocks.run.mockResolvedValue(
      okResult('pptx', {
        files: [
          {
            name: 'competition-deck.pptx',
            path: '/srv/out/competition-deck.pptx',
            bytes: 54321,
            mime: 'application/octet-stream',
            // No downloadUrl: the gateway did not return one.
          },
        ],
      }),
    )
    const wrapper = mountStudio('deck')
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})
    const createObjectURL = vi.fn(() => 'blob:mock-url')
    vi.stubGlobal('URL', { ...URL, createObjectURL, revokeObjectURL: vi.fn() })

    try {
      await wrapper.find('[data-testid="export-pptx"]').trigger('click')
      await flushPromises()
      await nextTick()

      expect(mocks.selectAction).toHaveBeenCalledWith('pptx')
      const outlineCall = mocks.setParam.mock.calls.find((c) => c[0] === 'outline')
      expect(String(outlineCall?.[1])).toContain('# Marguerite')
      expect(String(outlineCall?.[1])).toContain('- A gentle, work-ready desktop assistant')
      expect(click).not.toHaveBeenCalled()
      expect(createObjectURL).not.toHaveBeenCalled()
      const note = wrapper.find('[data-testid="export-note"]').text()
      expect(note).toContain('Generated competition-deck.pptx')
      expect(note).toContain('/srv/out/competition-deck.pptx')
      expect(note).toContain('no browser download')
      expect(wrapper.emitted('exported')?.[0]).toEqual([
        { format: 'pptx', filename: 'competition-deck.pptx' },
      ])
    } finally {
      click.mockRestore()
      vi.unstubAllGlobals()
    }
  })

  it('a failed generation shows the pack’s code and remedy and downloads nothing', async () => {
    mocks.run.mockResolvedValue(failResult('docx'))
    const wrapper = mountStudio('enterprise')
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})

    try {
      await wrapper.find('[data-testid="export-docx"]').trigger('click')
      await flushPromises()
      await nextTick()

      expect(click).not.toHaveBeenCalled()
      const note = wrapper.find('[data-testid="export-note"]').text()
      expect(note).toContain('OFFICE_GENERATE_FAILED')
      expect(note).toContain('pyengine gateway unreachable')
      expect(note).toContain('确认侧车（pyengine 网关）在运行，再重试')
      expect(note).toContain('Nothing was downloaded')
      expect(wrapper.emitted('exported')).toBeUndefined()
    } finally {
      click.mockRestore()
    }
  })

  it('an unregistered office-docs pack is reported honestly and run() is never called', async () => {
    mocks.activePack.value = { id: 'audio-editing' }
    const wrapper = mountStudio('paper')
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})

    try {
      await wrapper.find('[data-testid="export-docx"]').trigger('click')
      await flushPromises()
      await nextTick()

      expect(mocks.run).not.toHaveBeenCalled()
      expect(click).not.toHaveBeenCalled()
      const note = wrapper.find('[data-testid="export-note"]').text()
      expect(note).toContain('PACK_NOT_WIRED')
      expect(note).toContain('not registered')
      expect(wrapper.emitted('exported')).toBeUndefined()
    } finally {
      click.mockRestore()
    }
  })

  it('the export buttons are disabled while a generation is running', async () => {
    let resolveRun!: (value: unknown) => void
    mocks.run.mockImplementation(() => new Promise((resolve) => { resolveRun = resolve }))
    const wrapper = mountStudio('enterprise')

    const clickPromise = wrapper.find('[data-testid="export-docx"]').trigger('click')
    await flushPromises()
    await nextTick()
    expect(wrapper.find('[data-testid="export-docx"]').attributes('disabled')).toBeDefined()
    expect(wrapper.find('[data-testid="export-pptx"]').attributes('disabled')).toBeDefined()
    expect(wrapper.find('[data-testid="export-note"]').text()).toContain('Generating .docx')

    resolveRun(okResult('docx'))
    await clickPromise
    await flushPromises()
    await nextTick()
    expect(wrapper.find('[data-testid="export-docx"]').attributes('disabled')).toBeUndefined()
    expect(wrapper.find('[data-testid="export-note"]').text()).toContain('Exported enterprise-document.docx')
  })

  it('the outline carries each document type’s own content', () => {
    const enterprise = mountStudio('enterprise')
    const enterpriseVm = enterprise.vm as unknown as { buildOutline: () => string }
    expect(enterpriseVm.buildOutline()).toContain('# Executive summary')
    expect(enterpriseVm.buildOutline()).toContain('Sign-off: — — Approver')

    const deck = mountStudio('deck')
    const deckVm = deck.vm as unknown as { buildOutline: () => string }
    expect(deckVm.buildOutline()).toContain('# Three modes, one assistant')
    expect(deckVm.buildOutline()).toContain('- Video — industrial post-production canvas')

    const paper = mountStudio('paper')
    const paperVm = paper.vm as unknown as { buildOutline: () => string }
    expect(paperVm.buildOutline()).toContain('# Abstract')
    expect(paperVm.buildOutline()).toContain('# Results')
    expect(paperVm.buildOutline()).toContain('[S1]')
  })
})
