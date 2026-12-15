// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { createPinia, getActivePinia, setActivePinia } from 'pinia'

const api = vi.hoisted(() => ({
  saveProject: vi.fn(),
  getProject: vi.fn(),
  getMetrics: vi.fn(),
  getBudget: vi.fn(),
}))
vi.mock('../api', () => ({
  studioApi: api,
  StudioApiError: class StudioApiError extends Error {},
  isRetryableStudioError: () => false,
}))

import ShotBudgetPanel from './ShotBudgetPanel.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject, type Asset, type GenerationJob } from '../model'
import en from '../../locales/en.json'

function mount(): { app: App; el: HTMLElement } {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(ShotBudgetPanel)
  app.use(getActivePinia()!)
  app.use(createI18n({ legacy: false, locale: 'en', fallbackLocale: 'en', messages: { en } }))
  app.mount(el)
  return { app, el }
}

function seed() {
  const store = useStudioStore()
  const project = normalizeProject(createProject('budget'))
  const shot = project.shots[0]
  project.jobs.push(
    { id: 'j1', shotId: shot.id, promptVersionId: 'pv', prompt: 'p', status: 'succeeded', progress: 100, attempts: 1, createdAt: '', updatedAt: '', log: [] } as GenerationJob,
    { id: 'j2', shotId: shot.id, promptVersionId: 'pv', prompt: 'p', status: 'succeeded', progress: 100, attempts: 2, createdAt: '', updatedAt: '', log: [] } as GenerationJob,
  )
  project.assets.push({ id: 'a1', kind: 'video', name: 'a1', relPath: 'a1.mp4', bytes: 10, sha256: 'x', createdAt: '', origin: 'generation', tags: [], text: '', lineage: { shotId: shot.id } } as Asset)
  store.project = project
  store.selectedShotId = shot.id
  api.saveProject.mockImplementation((data: { revision: number }) => ({ ok: true, project: { ...data, revision: (data.revision ?? 0) + 1 } }))
  api.getProject.mockImplementation(() => ({ ok: true, project: store.project }))
  return { store, shot }
}

describe('ShotBudgetPanel', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    document.body.replaceChildren()
    api.saveProject.mockReset()
    api.getProject.mockReset()
    api.getMetrics.mockReset()
    api.getBudget.mockReset()
    api.getMetrics.mockResolvedValue({ metrics: {}, cost: null })
    api.getBudget.mockResolvedValue({ budget: null, gate: null, circuit: null, cost: null })
  })

  it('renders real usage counts from jobs and candidate assets', async () => {
    seed()
    const { app, el } = mount()
    await nextTick()
    const status = el.querySelector('[data-testid="studio-budget-status"]')
    expect(status).not.toBeNull()
    const nums = [...el.querySelectorAll('.metric__num')].map(n => n.textContent?.trim())
    expect(nums).toEqual(['2', '1', 'unknown'])
    app.unmount()
  })

  it('persists an attempt cap onto shot.budget and flags over-budget', async () => {
    const { store, shot } = seed()
    const { app, el } = mount()
    await nextTick()
    const input = el.querySelector<HTMLInputElement>('[data-testid="studio-budget-attempts"]')!
    input.value = '2'
    input.dispatchEvent(new Event('change'))
    await nextTick()
    expect(shot.budget?.maxAttempts).toBe(2)
    expect(store.project!.shots[0].budget?.maxAttempts).toBe(2)
    const alarm = el.querySelector('[data-testid="studio-budget-alarm"]')
    expect(alarm).not.toBeNull()
    app.unmount()
  })

  it('clear resets the budget to empty (no null keys persisted)', async () => {
    const { shot } = seed()
    shot.budget = { maxAttempts: 4 }
    const { app, el } = mount()
    await nextTick()
    el.querySelector<HTMLButtonElement>('[data-testid="studio-budget-clear"]')!.click()
    await nextTick()
    expect(Object.keys(shot.budget || {}).length).toBe(0)
    app.unmount()
  })
})
