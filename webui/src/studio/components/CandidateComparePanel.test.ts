// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { createPinia, getActivePinia, setActivePinia } from 'pinia'

const api = vi.hoisted(() => ({ selectClip: vi.fn(), getProject: vi.fn(), startReview: vi.fn(), saveProject: vi.fn() }))
vi.mock('../api', () => ({
  studioApi: api,
  StudioApiError: class StudioApiError extends Error {},
  isRetryableStudioError: () => false,
}))

import CandidateComparePanel from './CandidateComparePanel.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject, type Asset } from '../model'
import en from '../../locales/en.json'

function mount(): { app: App; el: HTMLElement } {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(CandidateComparePanel)
  app.use(getActivePinia()!)
  app.use(createI18n({ legacy: false, locale: 'en', fallbackLocale: 'en', messages: { en } }))
  app.mount(el)
  return { app, el }
}

function video(id: string, shotId: string, verdict?: string): Asset {
  return {
    id,
    kind: 'video',
    name: id,
    relPath: `${id}.mp4`,
    bytes: 20,
    sha256: 'x',
    durationSec: 8,
    createdAt: verdict === 'PASS' ? '2026-12-02T00:00:00.000Z' : '2026-12-01T00:00:00.000Z',
    origin: 'generation',
    tags: [],
    text: '',
    lineage: { shotId },
    ...(verdict ? { review: { status: 'succeeded', verdict: { code: verdict } } } : {}),
  } as Asset
}

function seed(opts: { selected?: string; withCandidates?: boolean } = {}) {
  const store = useStudioStore()
  const project = normalizeProject(createProject('cands'))
  const shot = project.shots[0]
  if (opts.withCandidates !== false) {
    project.assets.push(video('c_fail', shot.id, 'FAIL'), video('c_pass', shot.id, 'PASS'))
  }
  if (opts.selected) shot.selectedClipAssetId = opts.selected
  store.project = project
  store.selectedShotId = shot.id
  api.getProject.mockImplementation(() => ({ ok: true, project: store.project }))
  api.selectClip.mockResolvedValue({ ok: true, shotId: shot.id, selectedClipAssetId: null })
  return { store, shot }
}

describe('CandidateComparePanel', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    document.body.replaceChildren()
    vi.clearAllMocks()
  })

  it('sorts PASS ahead of FAIL and annotates verdicts', async () => {
    seed({ selected: 'c_fail' })
    const { app, el } = mount()
    await nextTick()
    const cards = [...el.querySelectorAll('.cand')]
    expect(cards).toHaveLength(2)
    const firstSrc = cards[0].querySelector('video')?.getAttribute('src') || ''
    expect(firstSrc).toContain('/c_pass')
    const verdicts = [...el.querySelectorAll('[data-testid="studio-cand-verdict"]')].map(n => n.textContent?.trim())
    expect(verdicts).toEqual(['PASS', 'FAIL'])
    app.unmount()
  })

  it('selecting a non-selected candidate calls the real selected-clip endpoint', async () => {
    seed({ selected: 'c_fail' })
    const { app, el } = mount()
    await nextTick()
    el.querySelector<HTMLButtonElement>('[data-testid="studio-cand-select-c_pass"]')!.click()
    await nextTick()
    expect(api.selectClip).toHaveBeenCalledWith(expect.any(String), expect.any(String), 'c_pass')
    app.unmount()
  })

  it('marks the upscale action unavailable (no studio upscale endpoint wired)', async () => {
    seed()
    const { app, el } = mount()
    await nextTick()
    const upscale = el.querySelector<HTMLButtonElement>('[data-testid="studio-cand-upscale"]')
    expect(upscale).not.toBeNull()
    expect(upscale!.disabled).toBe(true)
    expect(el.querySelectorAll('[data-testid="studio-pending-badge"]').length).toBeGreaterThan(0)
    app.unmount()
  })

  it('shows the honest empty state when there are no candidates', async () => {
    seed({ withCandidates: false })
    const { app, el } = mount()
    await nextTick()
    expect(el.querySelector('[data-testid="studio-cands-empty"]')).not.toBeNull()
    expect(el.querySelector('[data-testid="studio-cands-grid"]')).toBeNull()
    app.unmount()
  })
})
