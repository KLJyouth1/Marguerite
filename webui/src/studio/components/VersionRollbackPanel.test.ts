// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { createPinia, getActivePinia, setActivePinia } from 'pinia'

const api = vi.hoisted(() => ({ saveProject: vi.fn(), getProject: vi.fn() }))
vi.mock('../api', () => ({
  studioApi: api,
  StudioApiError: class StudioApiError extends Error {},
  isRetryableStudioError: () => false,
}))

import VersionRollbackPanel from './VersionRollbackPanel.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject, defaultStage, type Asset, type GenerationJob } from '../model'
import en from '../../locales/en.json'

function mount(): { app: App; el: HTMLElement } {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(VersionRollbackPanel)
  app.use(getActivePinia()!)
  app.use(createI18n({ legacy: false, locale: 'en', fallbackLocale: 'en', messages: { en } }))
  app.mount(el)
  return { app, el }
}

function seed() {
  const store = useStudioStore()
  const project = normalizeProject(createProject('versions'))
  const shot = project.shots[0]
  shot.promptVersions = [
    { id: 'pv1', version: 1, text: 'old prompt', lang: 'en', params: { ...defaultStage(), focalLengthMm: 35 }, note: 'first', compiledAt: '2026-12-01T08:00:00.000Z' },
    { id: 'pv2', version: 2, text: 'new prompt', lang: 'en', params: { ...defaultStage(), focalLengthMm: 85 }, note: 'second', compiledAt: '2026-12-02T09:00:00.000Z' },
  ]
  shot.activePromptVersionId = 'pv2'
  project.jobs.push({ id: 'j1', shotId: shot.id, promptVersionId: 'pv1', prompt: 'old prompt', status: 'succeeded', progress: 100, attempts: 1, artifactId: 'c1', createdAt: '', updatedAt: '', log: [] } as GenerationJob)
  project.assets.push({ id: 'c1', kind: 'video', name: 'c1', relPath: 'c1.mp4', bytes: 20, sha256: 'x', createdAt: '', origin: 'generation', tags: [], text: '', lineage: { promptVersionId: 'pv1' }, review: { status: 'succeeded', verdict: { code: 'PASS' } } } as Asset)
  store.project = project
  store.selectedShotId = shot.id
  api.saveProject.mockImplementation((data: { revision: number }) => ({ ok: true, project: { ...data, revision: (data.revision ?? 0) + 1 } }))
  api.getProject.mockImplementation(() => ({ ok: true, project: store.project }))
  return { store, shot }
}

describe('VersionRollbackPanel', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    document.body.replaceChildren()
    vi.clearAllMocks()
  })

  it('lists history newest-first and marks the current version', async () => {
    seed()
    const { app, el } = mount()
    await nextTick()
    const items = [...el.querySelectorAll('.ver')]
    expect(items).toHaveLength(2)
    expect(items[0].classList.contains('is-current')).toBe(true)
    expect(items[0].querySelector('.ver__no')?.textContent).toBe('v2')
    app.unmount()
  })

  it('activating an old version rolls activePromptVersionId back (real project PUT)', async () => {
    const { store, shot } = seed()
    const { app, el } = mount()
    await nextTick()
    const activate = el.querySelector<HTMLButtonElement>('[data-testid="studio-version-activate-pv1"]')
    expect(activate).not.toBeNull()
    expect(shot.activePromptVersionId).toBe('pv2')
    activate!.click()
    await nextTick()
    await vi.waitFor(() => {
      expect(store.project!.shots[0].activePromptVersionId).toBe('pv1')
    })
    expect(api.saveProject).toHaveBeenCalled()
    app.unmount()
  })

  it('shows per-version real job/candidate/verdict footprint', async () => {
    seed()
    const { app, el } = mount()
    await nextTick()
    const pv1Item = el.querySelector('[data-testid="studio-version-activate-pv1"]')!.closest('.ver')!
    const chips = [...pv1Item.querySelectorAll('[data-testid="studio-version-verdict"]')].map(n => n.textContent?.trim())
    expect(chips).toContain('PASS')
    app.unmount()
  })
})
