// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { createPinia, getActivePinia, setActivePinia } from 'pinia'
import StudioQualityPanel from './StudioQualityPanel.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject } from '../model'
import en from '../../locales/en.json'

function mount(): { app: App; el: HTMLElement } {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(StudioQualityPanel)
  app.use(getActivePinia()!)
  app.use(createI18n({ legacy: false, locale: 'en', messages: { en } }))
  app.mount(el)
  return { app, el }
}

describe('StudioQualityPanel', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    document.body.replaceChildren()
  })

  it('persists human pass/fail checks on the shot, not in the prompt intent', async () => {
    const store = useStudioStore()
    store.project = normalizeProject(createProject('quality panel'))
    store.selectedShotId = store.project.shots[0].id
    const { app, el } = mount()
    await nextTick()

    const passButtons = el.querySelectorAll<HTMLButtonElement>('.quality__state--pass')
    expect(passButtons.length).toBeGreaterThan(1)
    passButtons[1].click()
    await nextTick()

    const shot = store.project!.shots[0]
    expect(shot.quality?.checks?.mole?.status).toBe('pass')
    expect(shot.intent).toBe('')
    app.unmount()
  })

  it('writes failed checks into the shot negative prompt without duplicating it silently', async () => {
    const store = useStudioStore()
    store.project = normalizeProject(createProject('quality panel'))
    store.selectedShotId = store.project.shots[0].id
    const { app, el } = mount()
    await nextTick()

    const failButtons = el.querySelectorAll<HTMLButtonElement>('.quality__state--fail')
    failButtons[2].click() // hands
    await nextTick()

    const apply = el.querySelector<HTMLButtonElement>('.quality__apply')
    apply?.click()
    await nextTick()

    expect(store.project!.shots[0].stage.negative).toContain('two hands per person')
    app.unmount()
  })
})