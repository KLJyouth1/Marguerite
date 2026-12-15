// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mount, type VueWrapper } from '@vue/test-utils'
import { createI18n } from 'vue-i18n'
import { createPinia, setActivePinia } from 'pinia'

const api = vi.hoisted(() => ({
  saveProject: vi.fn(),
  getProject: vi.fn(),
}))

vi.mock('../api', () => ({
  studioApi: api,
  StudioApiError: class StudioApiError extends Error {},
  isRetryableStudioError: () => false,
}))

import StudioCanvas from './StudioCanvas.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject } from '../model'
import en from '../../locales/en.json'

describe('StudioCanvas first-view framing', () => {
  let wrapper: VueWrapper | null = null

  beforeEach(() => {
    setActivePinia(createPinia())
    vi.useFakeTimers()
    api.saveProject.mockReset()
    api.getProject.mockReset()
    api.saveProject.mockImplementation(async (project: { revision: number }, baseRevision: number) => ({
      ok: true,
      project: { ...project, revision: baseRevision + 1 },
    }))
    const store = useStudioStore()
    store.project = normalizeProject(createProject('canvas-framing'))
    store.selectedShotId = store.project.shots[0].id
  })

  afterEach(() => {
    wrapper?.unmount()
    wrapper = null
    vi.useRealTimers()
  })

  it('does not autosave mount framing, but still saves a user zoom', async () => {
    const i18n = createI18n({ legacy: false, locale: 'en', messages: { en } })
    wrapper = mount(StudioCanvas, {
      global: {
        plugins: [i18n],
        stubs: {
          ContentSearchPanel: true,
          StudioProductionBar: true,
          StudioStoryboardStrip: true,
        },
      },
    })
    await vi.advanceTimersByTimeAsync(700)
    expect(api.saveProject).not.toHaveBeenCalled()

    const zoomButtons = wrapper.findAll('.canvas-vitals__zoom button')
    await zoomButtons[1].trigger('click')
    await vi.advanceTimersByTimeAsync(600)

    expect(api.saveProject).toHaveBeenCalledTimes(1)
    expect(api.saveProject.mock.calls[0][0].canvas.viewport.zoom).toBeGreaterThan(0.7)
  })
})
