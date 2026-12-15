// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { createApp, nextTick } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import i18n from '@/i18n'
import { useMotionPreference } from '@/composables/useMotionPreference'
import SettingsAppearancePanel from './SettingsAppearancePanel.vue'

const mountedApps: Array<{ app: ReturnType<typeof createApp>; el: HTMLElement }> = []
const motionPreference = useMotionPreference()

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
  motionPreference.setMode('full')
  i18n.global.locale.value = 'en'
})

afterEach(() => {
  while (mountedApps.length) {
    const mounted = mountedApps.pop()!
    mounted.app.unmount()
    mounted.el.remove()
  }
  document.documentElement.removeAttribute('data-motion')
})

describe('SettingsAppearancePanel — motion preference', () => {
  it('renders the reduce-motion switch from the shared preference', async () => {
    motionPreference.setMode('reduced')
    const el = await mountPanel()
    const toggle = el.querySelector<HTMLInputElement>('[data-testid="settings-motion-toggle"]')

    expect(toggle).not.toBeNull()
    expect(toggle?.getAttribute('role')).toBe('switch')
    expect(toggle?.getAttribute('aria-checked')).toBe('true')
    expect(el.textContent).toContain('Reduce motion')
  })

  it('updates root data-motion and persists the same full/reduced enum', async () => {
    const el = await mountPanel()
    const toggle = el.querySelector<HTMLInputElement>('[data-testid="settings-motion-toggle"]')!

    toggle.checked = true
    toggle.dispatchEvent(new Event('change', { bubbles: true }))
    await nextTick()

    expect(toggle.getAttribute('aria-checked')).toBe('true')
    expect(document.documentElement.getAttribute('data-motion')).toBe('reduced')
    expect(localStorage.getItem('marguerite.motionMode')).toBe('reduced')
  })
})
