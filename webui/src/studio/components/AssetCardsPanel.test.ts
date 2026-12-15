// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { createPinia, getActivePinia, setActivePinia } from 'pinia'

vi.mock('../api', () => ({
  studioApi: { saveProject: vi.fn(), getProject: vi.fn() },
  StudioApiError: class StudioApiError extends Error {},
  isRetryableStudioError: () => false,
}))

import AssetCardsPanel from './AssetCardsPanel.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject, type Asset } from '../model'
import en from '../../locales/en.json'

function mount(): { app: App; el: HTMLElement } {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(AssetCardsPanel)
  app.use(getActivePinia()!)
  app.use(createI18n({ legacy: false, locale: 'en', fallbackLocale: 'en', messages: { en } }))
  app.mount(el)
  return { app, el }
}

function seed() {
  const store = useStudioStore()
  const project = normalizeProject(createProject('cards'))
  const base = project.shots[0]
  const s2 = { ...base, id: 'sh2', index: 2, characters: ['ch1'], props: ['pr1'], locationId: 'loc1' }
  const s3 = { ...base, id: 'sh3', index: 3, characters: ['ch1'], locationId: 'loc1' }
  project.shots = [base, s2, s3]
  project.brief.style = 'warm film grain'
  project.assets.push({ id: 'ref_a', kind: 'image', name: 'Ada', relPath: 'a.png', bytes: 5, sha256: 'x', createdAt: '', origin: 'upload', tags: [], text: '', lineage: {} } as Asset)
  project.continuity = {
    characters: [{ id: 'ch1', name: 'Ada', referenceAssetIds: ['ref_a'], identityAnchors: ['mole'] }],
    props: [{ id: 'pr1', name: 'Letter', referenceAssetIds: [] }],
    locations: [{ id: 'loc1', name: 'Ferry', referenceAssetIds: [] }],
  }
  store.project = project
  store.selectedShotId = base.id
  return { store, project }
}

describe('AssetCardsPanel', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    document.body.replaceChildren()
    vi.clearAllMocks()
  })

  it('groups cards by kind and computes real reference counts as ref chips', async () => {
    seed()
    const { app, el } = mount()
    await nextTick()
    expect(el.querySelector('[data-testid="studio-cards-character"]')).not.toBeNull()
    expect(el.querySelector('[data-testid="studio-cards-style"]')).not.toBeNull()
    // ch1 被 sh2 / sh3 引用 → 两枚跳转芯片
    const charRefs = [...el.querySelectorAll('[data-testid^="studio-card-ref-ch1"]')]
    expect(charRefs).toHaveLength(2)
    app.unmount()
  })

  it('renders a style thumb only from declared reference assets', async () => {
    seed()
    const { app, el } = mount()
    await nextTick()
    const characterCard = el.querySelector('[data-testid="studio-cards-character"] .card')!
    expect(characterCard.querySelector('img.card__thumb')?.getAttribute('src')).toContain('/ref_a')
    app.unmount()
  })

  it('clicking a reference chip selects that shot', async () => {
    const { store } = seed()
    const { app, el } = mount()
    await nextTick()
    el.querySelector<HTMLButtonElement>('[data-testid="studio-card-ref-ch1-sh3"]')!.click()
    await nextTick()
    expect(store.selectedShotId).toBe('sh3')
    app.unmount()
  })

  it('shows the honest cross-project boundary badge', async () => {
    seed()
    const { app, el } = mount()
    await nextTick()
    expect(el.querySelector('[data-testid="studio-pending-badge"]')).not.toBeNull()
    app.unmount()
  })
})
