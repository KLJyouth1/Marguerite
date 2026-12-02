// @vitest-environment happy-dom
/**
 * OfficeStudio.test.ts — vitest + @vue/test-utils.
 * Run from the webui: `npm run test:unit -- OfficeStudio`
 *
 * Merged suite (A5 wiring + design approval/delivery UX):
 * - doc-type switching, citation/figure/table numbering, in-browser
 *   export producing a file (A5, unchanged behaviour);
 * - .docx/.pptx export through the wired office-docs pack
 *   (useCapabilityPacks().run()), but only after the approval card:
 *   every pack test clicks Export, then "approval-allow", then asserts;
 * - each pack outcome lands as a delivery card with the honest status
 *   (downloaded / generated / failed / not-wired) and the status line
 *   tracks the last delivery;
 * - design checks: one-sentence status line, ink-blue accent, sans
 *   chrome with serif document voice.
 *
 * The packs store is mocked (vi.mock): the tests assert what the
 * component asks the store to do and how it reports each outcome —
 * success with/without a download link, pack failure, unregistered
 * pack, and the busy state. They do not call the real gateway.
 */
import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest'
import { readFileSync } from 'node:fs'
// 必须用 Node 自己的 URL：happy-dom 的 URL 会把 file:// 基准解析成
// http://localhost:3000/…，fileURLToPath 随即报 "URL must be of scheme file"。
import { URL as NodeURL, fileURLToPath } from 'node:url'
import { nextTick } from 'vue'
import { flushPromises, mount } from '@vue/test-utils'
import i18n from '@/i18n'
import zhHans from '@/locales/zh-Hans.json'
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

/** Shared download plumbing stubs (jsdom has no createObjectURL). */
const urlStubs = {
  createObjectURL: vi.fn((_blob: Blob) => 'blob:mock-url'),
  revokeObjectURL: vi.fn(),
}

function okResult(format: PackFormat, overrides: Record<string, unknown> = {}) {
  return {
    ok: true,
    packId: 'office-docs',
    action: format,
    summary: '3 pages · 12.0 KB · 120 ms',
    files: [
      {
        name: format === 'docx' ? 'enterprise-document.docx' : 'competition-deck.pptx',
        path: format === 'docx' ? '/srv/out/enterprise-document.docx' : '/srv/out/competition-deck.pptx',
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

type OfficeVm = {
  exportFile: (f: 'md' | 'html') => void
  exportOfficePack: (f: PackFormat) => void
  approvePack: () => void
  denyPack: () => void
  dismissDelivery: (id: string) => void
  switchDocType: (t: 'enterprise' | 'deck' | 'paper') => void
  buildMarkdown: () => string
  buildOutline: () => string
  citationLabel: (i: number) => string
  figureLabel: (i: number) => string
  tableLabel: (i: number) => string
  insertCitation: (i: number) => void
  tickRehearsal: () => void
  pendingPack: PackFormat | null
  deliveries: Array<{ id: string; status: string; filename: string | null; format: string }>
  officeStatus: string
  exportBusy: boolean
  docType: string
  paper: { results: string }
  rehearsalSeconds: number
  formattedTime: string
}

function mountStudio(initialDocType: 'enterprise' | 'deck' | 'paper' = 'enterprise') {
  return mount(OfficeStudio, { props: { initialDocType }, global: { plugins: [i18n] } })
}

/**
 * Drive a pack export through the approval card: click Export, check
 * the card appears and nothing has run yet, then allow and settle.
 */
async function approveExport(wrapper: ReturnType<typeof mountStudio>, format: PackFormat) {
  const runCallsBefore = mocks.run.mock.calls.length
  await wrapper.find(`[data-testid="export-${format}"]`).trigger('click')
  await nextTick()
  expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(true)
  expect(mocks.run.mock.calls.length).toBe(runCallsBefore)
  expect(wrapper.emitted('office-pack-requested')).toBeFalsy()
  await wrapper.find('[data-testid="approval-allow"]').trigger('click')
  await flushPromises()
  await nextTick()
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  vi.clearAllMocks()
  mocks.activePack.value = { id: 'office-docs' }
  mocks.run.mockResolvedValue(okResult('docx'))
  urlStubs.createObjectURL = vi.fn((_blob: Blob) => 'blob:mock-url')
  urlStubs.revokeObjectURL = vi.fn()
  // Subclass rather than spread: `{ ...URL }` drops the constructor, and every
  // later `new URL(...)` (vite's `?raw` resolution included) then dies with
  // "URL is not a constructor".
  class StubURL extends URL {
    static createObjectURL(blob: Blob) {
      return urlStubs.createObjectURL(blob)
    }
    static revokeObjectURL(url: string) {
      return urlStubs.revokeObjectURL(url)
    }
  }
  vi.stubGlobal('URL', StubURL)
})

afterEach(() => {
  vi.unstubAllGlobals()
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
    const vm = wrapper.vm as unknown as OfficeVm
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
    const vm = wrapper.vm as unknown as OfficeVm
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
    const vm = wrapper.vm as unknown as OfficeVm
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})

    try {
      expect(vm.buildMarkdown()).toContain('Marguerite — Quarterly Review')
      vm.exportFile('md')
      await nextTick()
      expect(urlStubs.createObjectURL).toHaveBeenCalledTimes(1)
      const blob = urlStubs.createObjectURL.mock.calls[0][0]
      expect(blob).toBeInstanceOf(Blob)
      expect(blob.type).toBe('text/markdown')
      expect(click).toHaveBeenCalled()
      expect(urlStubs.revokeObjectURL).toHaveBeenCalledWith('blob:mock-url')
      expect(wrapper.find('[data-testid="export-note"]').text()).toContain('Exported enterprise-document.md')
    } finally {
      click.mockRestore()
    }
  })

  it('export .md downloads for real and lands as a delivery card', async () => {
    i18n.global.setLocaleMessage('zh-Hans', zhHans)
    i18n.global.locale.value = 'zh-Hans'
    const wrapper = mountStudio()
    const vm = wrapper.vm as unknown as OfficeVm
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})
    try {
      vm.exportFile('md')
      await nextTick()
      expect(click).toHaveBeenCalled()
      expect(wrapper.emitted('exported')).toEqual([[{ format: 'md', filename: 'enterprise-document.md' }]])
      expect(wrapper.find('[data-testid="export-note"]').text()).toContain('enterprise-document.md')
      const list = wrapper.find('[data-testid="delivery-list"]')
      expect(list.exists()).toBe(true)
      expect(list.text()).toContain('已下载到浏览器')
      expect(list.text()).toContain('助手批注')
      expect(wrapper.find('[data-testid="office-status"]').text()).toContain('最近一次交付')
      // Dismiss removes the card.
      const id = vm.deliveries[0].id
      await wrapper.find(`[data-testid="delivery-dismiss-${id}"]`).trigger('click')
      expect(wrapper.find('[data-testid="delivery-list"]').exists()).toBe(false)
    } finally {
      click.mockRestore()
    }
  })

  it('an .md delivery can be re-downloaded with the latest content', async () => {
    const wrapper = mountStudio('enterprise')
    const vm = wrapper.vm as unknown as OfficeVm
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})

    try {
      vm.exportFile('md')
      await nextTick()
      expect(urlStubs.createObjectURL).toHaveBeenCalledTimes(1)
      const id = vm.deliveries[0].id
      expect(wrapper.find(`[data-testid="delivery-redownload-${id}"]`).exists()).toBe(true)

      await wrapper.find('[data-testid="enterprise-title"]').setValue('Quarterly Review — Revised')
      await wrapper.find(`[data-testid="delivery-redownload-${id}"]`).trigger('click')
      await nextTick()
      expect(urlStubs.createObjectURL).toHaveBeenCalledTimes(2)
      const blob = urlStubs.createObjectURL.mock.calls[1][0] as Blob
      // jsdom's Blob has no .text(); read it back with FileReader.
      const blobText = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader()
        reader.onload = () => resolve(String(reader.result))
        reader.onerror = () => reject(reader.error)
        reader.readAsText(blob)
      })
      expect(blobText).toContain('Quarterly Review — Revised')
      expect(click).toHaveBeenCalled()
    } finally {
      click.mockRestore()
    }
  })

  it('.docx export asks first, then runs the office-docs pack with the document’s own content and downloads the real file', async () => {
    const wrapper = mountStudio('enterprise')
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})

    try {
      await approveExport(wrapper, 'docx')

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
      expect(urlStubs.createObjectURL).not.toHaveBeenCalled()
      expect(click).toHaveBeenCalledTimes(1)
      expect(wrapper.find('[data-testid="export-note"]').text()).toContain('Exported enterprise-document.docx')
      expect(wrapper.find('[data-testid="export-note"]').text()).toContain('download started')
      expect(wrapper.emitted('office-pack-requested')?.[0]).toEqual(['docx'])
      expect(wrapper.emitted('exported')?.[0]).toEqual([
        { format: 'docx', filename: 'enterprise-document.docx' },
      ])

      // The outcome lands as a downloaded delivery card — and a pack
      // file cannot be re-downloaded from this layer (no button).
      const vm = wrapper.vm as unknown as OfficeVm
      expect(vm.deliveries).toHaveLength(1)
      expect(vm.deliveries[0].status).toBe('downloaded')
      const list = wrapper.find('[data-testid="delivery-list"]')
      expect(list.text()).toContain('已下载到浏览器')
      expect(wrapper.find(`[data-testid="delivery-redownload-${vm.deliveries[0].id}"]`).exists()).toBe(false)
      expect(wrapper.find('[data-testid="office-status"]').text()).toContain('已下载')
    } finally {
      click.mockRestore()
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

    try {
      await approveExport(wrapper, 'pptx')

      expect(mocks.selectAction).toHaveBeenCalledWith('pptx')
      const outlineCall = mocks.setParam.mock.calls.find((c) => c[0] === 'outline')
      expect(String(outlineCall?.[1])).toContain('# Marguerite')
      expect(String(outlineCall?.[1])).toContain('- A gentle, work-ready desktop assistant')
      expect(click).not.toHaveBeenCalled()
      expect(urlStubs.createObjectURL).not.toHaveBeenCalled()
      const note = wrapper.find('[data-testid="export-note"]').text()
      expect(note).toContain('Generated competition-deck.pptx')
      expect(note).toContain('/srv/out/competition-deck.pptx')
      expect(note).toContain('no browser download')
      expect(wrapper.emitted('exported')?.[0]).toEqual([
        { format: 'pptx', filename: 'competition-deck.pptx' },
      ])

      const vm = wrapper.vm as unknown as OfficeVm
      expect(vm.deliveries).toHaveLength(1)
      expect(vm.deliveries[0].status).toBe('generated')
      expect(wrapper.find('[data-testid="delivery-list"]').text()).toContain('已生成')
      expect(wrapper.find('[data-testid="delivery-list"]').text()).toContain('/srv/out/competition-deck.pptx')
      expect(wrapper.find('[data-testid="office-status"]').text()).toContain('已生成')
    } finally {
      click.mockRestore()
    }
  })

  it('a failed generation shows the pack’s code and remedy and downloads nothing', async () => {
    mocks.run.mockResolvedValue(failResult('docx'))
    const wrapper = mountStudio('enterprise')
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})

    try {
      await approveExport(wrapper, 'docx')

      expect(click).not.toHaveBeenCalled()
      const note = wrapper.find('[data-testid="export-note"]').text()
      expect(note).toContain('OFFICE_GENERATE_FAILED')
      expect(note).toContain('pyengine gateway unreachable')
      expect(note).toContain('确认侧车（pyengine 网关）在运行，再重试')
      expect(note).toContain('Nothing was downloaded')
      expect(wrapper.emitted('exported')).toBeUndefined()

      const vm = wrapper.vm as unknown as OfficeVm
      expect(vm.deliveries).toHaveLength(1)
      expect(vm.deliveries[0].status).toBe('failed')
      expect(wrapper.find('[data-testid="delivery-list"]').text()).toContain('生成失败')
      expect(wrapper.find('[data-testid="delivery-list"]').text()).toContain('OFFICE_GENERATE_FAILED')
      expect(wrapper.find('[data-testid="office-status"]').text()).toContain('失败')
    } finally {
      click.mockRestore()
    }
  })

  it('an unregistered office-docs pack is reported honestly and run() is never called', async () => {
    mocks.activePack.value = { id: 'audio-editing' }
    const wrapper = mountStudio('paper')
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})

    try {
      await approveExport(wrapper, 'docx')

      expect(mocks.run).not.toHaveBeenCalled()
      expect(click).not.toHaveBeenCalled()
      const note = wrapper.find('[data-testid="export-note"]').text()
      expect(note).toContain('PACK_NOT_WIRED')
      expect(note).toContain('not registered')
      expect(wrapper.emitted('exported')).toBeUndefined()

      // The request itself was still emitted on approval (A5 behaviour:
      // the emit happens when the approved run starts, before the
      // wiring check) — only the pack call is skipped.
      expect(wrapper.emitted('office-pack-requested')?.[0]).toEqual(['docx'])
      const vm = wrapper.vm as unknown as OfficeVm
      expect(vm.deliveries).toHaveLength(1)
      expect(vm.deliveries[0].status).toBe('not-wired')
      expect(wrapper.find('[data-testid="delivery-list"]').text()).toContain('未接线')
      expect(wrapper.find('[data-testid="office-status"]').text()).toContain('未接线')
    } finally {
      click.mockRestore()
    }
  })

  it('the export buttons are disabled while a generation is running', async () => {
    let resolveRun!: (value: unknown) => void
    mocks.run.mockImplementation(() => new Promise((resolve) => { resolveRun = resolve }))
    const wrapper = mountStudio('enterprise')
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})

    try {
      await wrapper.find('[data-testid="export-docx"]').trigger('click')
      await nextTick()
      expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(true)
      expect(wrapper.find('[data-testid="export-docx"]').attributes('disabled')).toBeUndefined()

      await wrapper.find('[data-testid="approval-allow"]').trigger('click')
      await flushPromises()
      await nextTick()
      expect(wrapper.find('[data-testid="export-docx"]').attributes('disabled')).toBeDefined()
      expect(wrapper.find('[data-testid="export-pptx"]').attributes('disabled')).toBeDefined()
      expect(wrapper.find('[data-testid="export-note"]').text()).toContain('Generating .docx')

      resolveRun(okResult('docx'))
      await flushPromises()
      await nextTick()
      expect(wrapper.find('[data-testid="export-docx"]').attributes('disabled')).toBeUndefined()
      expect(wrapper.find('[data-testid="export-note"]').text()).toContain('Exported enterprise-document.docx')
      expect(click).toHaveBeenCalledTimes(1)
    } finally {
      click.mockRestore()
    }
  })

  it('the outline carries each document type’s own content', () => {
    const enterprise = mountStudio('enterprise')
    const enterpriseVm = enterprise.vm as unknown as OfficeVm
    expect(enterpriseVm.buildOutline()).toContain('# Executive summary')
    expect(enterpriseVm.buildOutline()).toContain('Sign-off: — — Approver')

    const deck = mountStudio('deck')
    const deckVm = deck.vm as unknown as OfficeVm
    expect(deckVm.buildOutline()).toContain('# Three modes, one assistant')
    expect(deckVm.buildOutline()).toContain('- Video — industrial post-production canvas')

    const paper = mountStudio('paper')
    const paperVm = paper.vm as unknown as OfficeVm
    expect(paperVm.buildOutline()).toContain('# Abstract')
    expect(paperVm.buildOutline()).toContain('# Results')
    expect(paperVm.buildOutline()).toContain('[S1]')
  })

  it('status line is one sentence by default', () => {
    const wrapper = mountStudio()
    expect(wrapper.find('[data-testid="office-status"]').text()).toContain('就绪')
    expect(wrapper.find('[data-testid="delivery-list"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(false)
  })

  it('denying a pack export requests nothing and never calls run()', async () => {
    const wrapper = mountStudio()
    await wrapper.find('[data-testid="export-pptx"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(true)
    await wrapper.find('[data-testid="approval-deny"]').trigger('click')
    await nextTick()
    expect(wrapper.emitted('office-pack-requested')).toBeFalsy()
    expect(mocks.run).not.toHaveBeenCalled()
    expect(wrapper.find('[data-testid="export-note"]').text()).toContain('declined')
    expect(wrapper.find('[data-testid="delivery-list"]').exists()).toBe(false)
  })

  it('the approval card names office-docs and warns that failures show an error code', async () => {
    i18n.global.setLocaleMessage('zh-Hans', zhHans)
    i18n.global.locale.value = 'zh-Hans'
    const wrapper = mountStudio()
    await wrapper.find('[data-testid="export-docx"]').trigger('click')
    await nextTick()
    const card = wrapper.find('[data-testid="approval-card"]')
    expect(card.exists()).toBe(true)
    expect(card.text()).toContain('office-docs')
    expect(card.text()).toContain('失败会显示错误码')
    expect(card.text()).not.toContain('未接线')
    // Export buttons no longer claim the pack is unwired.
    expect(wrapper.find('[data-testid="export-docx"]').text()).toContain('via office pack')
    expect(wrapper.find('[data-testid="export-docx"]').text()).not.toContain('not wired')
  })

  it('officeStatus tracks the last delivery outcome', async () => {
    mocks.run.mockResolvedValue(failResult('docx'))
    const failed = mountStudio('enterprise')
    await approveExport(failed, 'docx')
    expect(failed.find('[data-testid="office-status"]').text()).toContain('最近一次交付')
    expect(failed.find('[data-testid="office-status"]').text()).toContain('失败')

    mocks.run.mockResolvedValue(
      okResult('pptx', {
        files: [
          {
            name: 'competition-deck.pptx',
            path: '/srv/out/competition-deck.pptx',
            bytes: 54321,
            mime: 'application/octet-stream',
          },
        ],
      }),
    )
    const generated = mountStudio('deck')
    await approveExport(generated, 'pptx')
    expect(generated.find('[data-testid="office-status"]').text()).toContain('最近一次交付')
    expect(generated.find('[data-testid="office-status"]').text()).toContain('已生成')
  })

  it('accent is one ink-blue for every doc type (ref #12, source check)', async () => {
    const raw = await import('./OfficeStudio.vue?raw')
    // ?raw 只对 .vue 可靠，令牌表要按 layers.contract.test.ts 的既有写法从磁盘读。
    const tokens = readFileSync(
      fileURLToPath(new NodeURL('../../assets/base.css', import.meta.url)),
      'utf8',
    )
    // 单一墨蓝登记在令牌表里，SFC 只消费 var(--office-accent)。
    expect(tokens).toContain('--office-accent: #1e4fa3')
    // 组件内不得再声明 --office-accent：per-type 覆盖会重新分裂配色，
    // 而写成 var(--office-accent) 的自我引用会解析为 guaranteed-invalid，把颜色整个吃掉。
    expect(raw.default).not.toMatch(/--office-accent\s*:/)
    expect(raw.default).not.toContain('#b7791f')
    expect(raw.default).not.toContain('#c0392b')
    expect(raw.default).not.toContain('#1e4a7a')
  })

  it('chrome is sans, the document voice stays serif (ref §3.2, source check)', async () => {
    const raw = await import('./OfficeStudio.vue?raw')
    expect(raw.default).toContain("font-family: system-ui, -apple-system, 'Segoe UI', sans-serif;")
    expect(raw.default).toContain('.doc, .doc input, .doc textarea,')
  })
})
