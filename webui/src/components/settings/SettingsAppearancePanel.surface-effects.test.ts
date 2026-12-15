// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { createApp, nextTick } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import i18n from '@/i18n'
import { useSurfaceEffectsPreference } from '@/composables/useSurfaceEffectsPreference'
import SettingsAppearancePanel from './SettingsAppearancePanel.vue'

const mountedApps: Array<{ app: ReturnType<typeof createApp>; el: HTMLElement }> = []
const surfacePreference = useSurfaceEffectsPreference()

async function mountPanel(): Promise<HTMLElement> {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const pinia = createPinia()
  setActivePinia(pinia)
  const app = createApp(SettingsAppearancePanel)
  app.use(pinia)
  app.use(i18n)
  app.mount(el)
  mountedApps.push({ app, el })
  await nextTick()
  return el
}

beforeEach(() => {
  localStorage.clear()
  surfacePreference.setMode('full')
  i18n.global.locale.value = 'en'
})

afterEach(() => {
  while (mountedApps.length) {
    const mounted = mountedApps.pop()!
    mounted.app.unmount()
    mounted.el.remove()
  }
  document.documentElement.removeAttribute('data-surface-effects')
})

describe('SettingsAppearancePanel — surface effects', () => {
  it('renders the reduced-surface switch from the shared preference', async () => {
    surfacePreference.setMode('reduced')
    const el = await mountPanel()
    const toggle = el.querySelector<HTMLInputElement>('[data-testid="settings-surface-effects-toggle"]')

    expect(toggle).not.toBeNull()
    expect(toggle?.getAttribute('role')).toBe('switch')
    expect(toggle?.getAttribute('aria-checked')).toBe('true')
    expect(el.textContent).toContain('Reduce surface effects')
  })

  it('updates root data and persists the same full/reduced enum', async () => {
    const el = await mountPanel()
    const toggle = el.querySelector<HTMLInputElement>('[data-testid="settings-surface-effects-toggle"]')!

    toggle.checked = true
    toggle.dispatchEvent(new Event('change', { bubbles: true }))
    await nextTick()

    expect(toggle.getAttribute('aria-checked')).toBe('true')
    expect(document.documentElement.getAttribute('data-surface-effects')).toBe('reduced')
    expect(localStorage.getItem('marguerite.surfaceEffects')).toBe('reduced')
  })
})
