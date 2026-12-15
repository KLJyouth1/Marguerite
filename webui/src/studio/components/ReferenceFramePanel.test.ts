// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { createPinia, getActivePinia, setActivePinia } from 'pinia'

const api = vi.hoisted(() => ({
  setFirstFrame: vi.fn(),
  clearFirstFrame: vi.fn(),
  extractFrame: vi.fn(),
  getProject: vi.fn(),
  saveProject: vi.fn(),
}))
vi.mock('../api', () => ({
  studioApi: api,
  StudioApiError: class StudioApiError extends Error {},
  isRetryableStudioError: () => false,
}))

import ReferenceFramePanel from './ReferenceFramePanel.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject, type Asset } from '../model'
import en from '../../locales/en.json'

function mount(): { app: App; el: HTMLElement } {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(ReferenceFramePanel)
  app.use(getActivePinia()!)
  app.use(createI18n({ legacy: false, locale: 'en', fallbackLocale: 'en', messages: { en } }))
  app.mount(el)
  return { app, el }
}

function seed(opts: { firstFrame?: string; refs?: string[]; selected?: string; clipForShot?: boolean } = {}) {
  const store = useStudioStore()
  const project = normalizeProject(createProject('refs'))
  const shot = project.shots[0]
  project.assets.push(
    { id: 'ref_a', kind: 'image', name: 'Ada ref', relPath: 'a.png', bytes: 5, sha256: 'x', createdAt: '', origin: 'upload', tags: [], text: '', lineage: {} } as Asset,
    { id: 'ref_b', kind: 'image', name: 'Ferry ref', relPath: 'b.png', bytes: 5, sha256: 'x', createdAt: '', origin: 'upload', tags: [], text: '', lineage: {} } as Asset,
  )
  if (opts.clipForShot !== false) {
    project.assets.push({ id: 'c1', kind: 'video', name: 'c1', relPath: 'c1.mp4', bytes: 20, sha256: 'x', durationSec: 8, createdAt: '', origin: 'generation', tags: [], text: '', lineage: { shotId: shot.id } } as Asset)
  }
  if (opts.firstFrame) shot.firstFrameAssetId = opts.firstFrame
  if (opts.refs) shot.referenceAssetIds = opts.refs
  if (opts.selected) shot.selectedClipAssetId = opts.selected
  store.project = project
  store.selectedShotId = shot.id
  return { store, shot }
}

describe('ReferenceFramePanel', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    document.body.replaceChildren()
    vi.clearAllMocks()
  })

  it('renders the wired first frame and honest boundary badges', async () => {
    seed({ firstFrame: 'ref_a', selected: 'c1' })
    const { app, el } = mount()
    await nextTick()
    expect(el.querySelector('[data-testid="studio-refs-first"]')).not.toBeNull()
    const ffSrc = el.querySelector('.ff__img')?.getAttribute('src') || ''
    expect(ffSrc).toContain('/ref_a')
    expect(el.querySelectorAll('[data-testid="studio-pending-badge"]').length).toBeGreaterThanOrEqual(2)
    app.unmount()
  })

  it('toggles a reference asset onto the shot (round-trips via project JSON)', async () => {
    const { shot } = seed({ firstFrame: 'ref_a' })
    const { app, el } = mount()
    await nextTick()
    el.querySelector<HTMLButtonElement>('[data-testid="studio-refs-ref-ref_b"]')!.click()
    await nextTick()
    expect(shot.referenceAssetIds).toContain('ref_b')
    // 再点一次取消选择
    el.querySelector<HTMLButtonElement>('[data-testid="studio-refs-ref-ref_b"]')!.click()
    await nextTick()
    expect(shot.referenceAssetIds).not.toContain('ref_b')
    app.unmount()
  })

  it('enables last-frame extraction only when there is a clip to sample', async () => {
    seed({ clipForShot: false })
    const { app, el } = mount()
    await nextTick()
    expect(el.querySelector<HTMLButtonElement>('[data-testid="studio-refs-extract-last"]')!.disabled).toBe(true)
    app.unmount()

    document.body.replaceChildren()
    seed({ selected: 'c1' })
    const second = mount()
    await nextTick()
    expect(second.el.querySelector<HTMLButtonElement>('[data-testid="studio-refs-extract-last"]')!.disabled).toBe(false)
    second.app.unmount()
  })
})
