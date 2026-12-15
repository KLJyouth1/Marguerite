// @vitest-environment happy-dom
// 「设置 → 宠物 → 顶栏状态头像」开关：撤掉 DesktopPet 后它控制外壳的次要状态位，
// 且必须与设置面板写同一个 localStorage 键（不能两处各写一份判据）。
import { createApp, h, defineComponent, nextTick, type App } from 'vue'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'

import {
  TOPBAR_AVATAR_PREF_KEY,
  readTopbarAvatarPref,
  useTopbarAvatarPref,
} from './useTopbarAvatarPref'

const apps: App[] = []

beforeEach(() => {
  localStorage.clear()
  document.body.innerHTML = ''
})

afterEach(() => {
  apps.splice(0).forEach((app) => app.unmount())
  document.body.innerHTML = ''
  localStorage.clear()
})

function mountProbe() {
  let exposed: { visible: { value: boolean } } | null = null
  const Probe = defineComponent({
    setup() {
      const { visible } = useTopbarAvatarPref()
      exposed = { visible }
      return () => h('div', { class: 'probe' }, String(visible.value))
    },
  })
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(Probe)
  apps.push(app)
  app.mount(el)
  return { el, exposed: exposed! }
}

describe('topbar avatar preference', () => {
  it('reuses the pet.desktopEnabled key so old installs keep their choice', () => {
    expect(TOPBAR_AVATAR_PREF_KEY).toBe('pet.desktopEnabled')
  })

  it('defaults to visible and only hides on an explicit false', () => {
    expect(readTopbarAvatarPref()).toBe(true)

    localStorage.setItem(TOPBAR_AVATAR_PREF_KEY, 'false')
    expect(readTopbarAvatarPref()).toBe(false)

    // 其它值（包括旧版本可能留下的空串）都不算关。
    localStorage.setItem(TOPBAR_AVATAR_PREF_KEY, '')
    expect(readTopbarAvatarPref()).toBe(true)
  })

  it('follows the settings toggle live, without a page reload', async () => {
    const { el, exposed } = mountProbe()
    await nextTick()
    expect(exposed.visible.value).toBe(true)
    expect(el.textContent).toBe('true')

    localStorage.setItem(TOPBAR_AVATAR_PREF_KEY, 'false')
    window.dispatchEvent(new StorageEvent('storage', { key: TOPBAR_AVATAR_PREF_KEY }))
    await nextTick()
    expect(exposed.visible.value).toBe(false)
    expect(el.textContent).toBe('false')
  })

  it('ignores storage events for other keys', async () => {
    const { exposed } = mountProbe()
    await nextTick()

    localStorage.setItem('some.other.pref', 'false')
    window.dispatchEvent(new StorageEvent('storage', { key: 'some.other.pref' }))
    await nextTick()
    expect(exposed.visible.value).toBe(true)
  })

  it('stops listening after unmount', async () => {
    const { exposed } = mountProbe()
    await nextTick()
    const app = apps.pop()!
    app.unmount()

    localStorage.setItem(TOPBAR_AVATAR_PREF_KEY, 'false')
    window.dispatchEvent(new StorageEvent('storage', { key: TOPBAR_AVATAR_PREF_KEY }))
    await nextTick()
    expect(exposed.visible.value).toBe(true)
  })
})
