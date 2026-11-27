// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest'
import { createApp, h, nextTick } from 'vue'
import { createPinia } from 'pinia'
import { createI18n } from 'vue-i18n'
import en from '@/locales/en.json'
import StudioStagePanel from './StudioStagePanel.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject } from '../model'

const hosts: HTMLElement[] = []

function mountPanel() {
  const pinia = createPinia()
  const store = useStudioStore(pinia)
  const project = normalizeProject(createProject('stage-map'))
  project.shots[0].stage.blocking = [
    { actor: 'lead', position: 'center', facing: 'toward', distanceM: 2 },
  ]
  project.shots[0].stage.cameraMove = 'orbit'
  store.project = project
  store.selectedShotId = project.shots[0].id
  const host = document.createElement('div')
  document.body.appendChild(host)
  hosts.push(host)
  const app = createApp({ setup: () => () => h(StudioStagePanel) })
  app.use(pinia)
  app.use(createI18n({ legacy: false, locale: 'en', messages: { en } }))
  app.mount(host)
  return { app, host, store }
}

afterEach(() => {
  for (const host of hosts.splice(0)) host.remove()
})

describe('StudioStagePanel stage map', () => {
  it('keeps real parameter controls and states the 2D projection boundary', () => {
    const { app, host } = mountPanel()

    expect(host.querySelectorAll('input[type="range"]').length).toBeGreaterThan(10)
    expect(host.querySelectorAll('.blocking__actor').length).toBe(1)
    expect(host.querySelector('[data-testid="studio-stage-map"]')).not.toBeNull()
    expect(host.querySelector('[data-testid="studio-stage-map-boundary"]')?.textContent).toContain(
      '2D top-down schematic · not a 3D viewport',
    )
    expect(host.querySelector('[data-stage-map-camera]')?.textContent).toContain('50mm')
    expect(host.querySelector('[data-stage-map-camera]')?.textContent).toContain('Medium')
    expect(host.querySelector('[data-stage-map-camera]')?.textContent).toContain('Orbit')
    app.unmount()
  })

  it('updates the projected blocking node when the real position control changes', async () => {
    const { app, host, store } = mountPanel()
    const node = host.querySelector('[data-stage-map-blocking="blocking:0"]')!
    const before = node.getAttribute('transform')

    const select = host.querySelector<HTMLSelectElement>('.blocking select')!
    select.value = 'right_third'
    select.dispatchEvent(new Event('change'))
    await nextTick()

    expect(store.project?.shots[0].stage.blocking[0].position).toBe('right_third')
    expect(host.querySelector('[data-stage-map-blocking="blocking:0"]')?.getAttribute('transform')).not.toBe(before)
    app.unmount()
  })
})
