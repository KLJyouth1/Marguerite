// @vitest-environment happy-dom
import { createApp, nextTick, type App } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'

import i18n, { loadLocaleMessages } from '@/i18n'
import CommandPalette from './CommandPalette.vue'
import { useActiveModeStore } from '@/stores/activeMode'

// The palette reads the shared active-mode state, which now lives in a Pinia
// store (it has to be shared across route chunks), so the app under test must
// have a pinia installed.
const pinia = createPinia()
setActivePinia(pinia)

const routerPush = vi.fn()
const rpcCall = vi.fn(async () => ({ sessions: [], messages: [] }))

vi.mock('vue-router', () => ({
  useRouter: () => ({ push: routerPush }),
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({ call: rpcCall }),
}))

vi.mock('@/composables/useBgm', () => ({
  useBgm: () => ({
    enabled: { value: false },
    setEnabled: vi.fn(),
  }),
}))

describe('CommandPalette navigation commands', () => {
  let app: App<Element> | null = null

  afterEach(() => {
    app?.unmount()
    app = null
    document.body.innerHTML = ''
    routerPush.mockReset()
    rpcCall.mockReset()
    useActiveModeStore().mode = null
    i18n.global.locale.value = 'en'
  })

  async function mountPalette() {
    const el = document.createElement('div')
    document.body.appendChild(el)
    app = createApp(CommandPalette, { open: true, recents: [] })
    app.use(pinia)
  app.use(i18n)
    app.mount(el)
    await nextTick()
    return el
  }

  async function search(el: Element, value: string) {
    const input = el.querySelector<HTMLInputElement>('.cmdp-search__input')!
    input.value = value
    input.dispatchEvent(new Event('input', { bubbles: true }))
    await nextTick()
  }

  it('shows one primary usage destination for English and Chinese queries', async () => {
    i18n.global.locale.value = 'en'
    const el = await mountPalette()

    await search(el, 'usage')
    expect(Array.from(el.querySelectorAll('.cmdp-option__label')).map(node => node.textContent))
      .toEqual(['View usage'])

    await search(el, '用量')
    expect(Array.from(el.querySelectorAll('.cmdp-option__label')).map(node => node.textContent))
      .toEqual(['View usage'])
    expect(el.querySelector('.cmdp-group-label')?.textContent).toBe('Work')
  })

  // Gap4: the mode command kind must use the canonical hyphen form so the
  // active marker lights for OmniTranscend (core broadcasts `omni-transcend`).
  it('marks the Omni Transcend command active for the canonical hyphen kind', async () => {
    i18n.global.locale.value = 'en'
    useActiveModeStore().mode = { kind: 'omni-transcend', mode: 'omni-transcend' }
    const el = await mountPalette()

    await search(el, 'omni')
    const options = Array.from(el.querySelectorAll('.cmdp-option'))
    const omni = options.find(option =>
      option.querySelector('.cmdp-option__label')?.textContent?.includes('Omni'),
    )
    expect(omni, 'Omni Transcend command should be listed').toBeInstanceOf(HTMLElement)
    expect(
      omni!.querySelector('.cmdp-option__sub')?.textContent?.trim(),
      'active marker must light for the hyphen kind',
    ).toBe('Active')
    // The palette must resolve the group key (or fall back to the stable group id),
    // never put the raw `shared.cmdp.groupModes` key on screen.
    const groupLabels = Array.from(el.querySelectorAll('.cmdp-group-label'))
      .map(node => node.textContent)
    expect(groupLabels).toContain('Modes')
    expect(groupLabels).not.toContain('shared.cmdp.groupModes')
  })

  it.each([
    { query: 'overview', id: 'nav:/overview', title: 'Overview', group: 'Observe', path: '/overview' },
    { query: 'agents', id: 'nav:/agents', title: 'Agents', group: 'Settings', path: '/agents' },
    { query: 'graph', id: 'nav:/graph', title: 'Graph', group: 'Settings', path: '/graph' },
  ])('registers and executes the explicit $id deep-link command', async ({ query, id, title, group, path }) => {
    i18n.global.locale.value = 'en'
    const el = await mountPalette()

    await search(el, query)
    const option = el.querySelector<HTMLButtonElement>(`[data-command-id="${id}"]`)
    expect(option, `${id} must be a real palette option`).not.toBeNull()
    expect(option?.querySelector('.cmdp-option__label')?.textContent?.trim()).toBe(title)
    expect(option?.getAttribute('data-command-group')).toBe(group)
    const expectedGroupLabel = group === 'Observe' ? 'Overview' : 'Settings'
    const groupLabels = Array.from(el.querySelectorAll('.cmdp-group-label')).map(node => node.textContent?.trim())
    expect(groupLabels).toContain(expectedGroupLabel)

    option!.click()
    await nextTick()
    expect(routerPush).toHaveBeenCalledWith(path)
  })

  it('executes the Overview deep link from keyboard search rather than the Usage command', async () => {
    i18n.global.locale.value = 'en'
    const el = await mountPalette()
    await search(el, 'overview')
    const input = el.querySelector<HTMLInputElement>('.cmdp-search__input')!
    const overview = el.querySelector<HTMLElement>('[data-command-id="nav:/overview"]')!
    const allOptions = Array.from(el.querySelectorAll<HTMLElement>('.cmdp-option'))
    const overviewIndex = allOptions.indexOf(overview)
    expect(overviewIndex).toBeGreaterThanOrEqual(0)
    for (let index = 0; index < overviewIndex; index += 1) {
      input.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }))
    }
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
    await nextTick()
    expect(routerPush).toHaveBeenCalledWith('/overview')
    expect(routerPush).not.toHaveBeenCalledWith('/usage')
  })

  it('keeps each nav:path command unique and excludes shell-only surfaces', async () => {
    i18n.global.locale.value = 'en'
    const el = await mountPalette()
    await search(el, 'a')
    const ids = Array.from(el.querySelectorAll<HTMLElement>('.cmdp-option[data-command-id^="nav:"]'))
      .map(option => option.dataset.commandId!)
    expect(new Set(ids).size).toBe(ids.length)
    for (const path of ['/splash', '/mallow-pet', '/task-overlay', '/conversation-float', '/chat/new']) {
      expect(ids).not.toContain(`nav:${path}`)
    }
    expect(ids.filter(id => id === 'nav:/overview')).toHaveLength(1)
    expect(ids.filter(id => id === 'nav:/agents')).toHaveLength(1)
    expect(ids.filter(id => id === 'nav:/graph')).toHaveLength(1)
  })

  it('中文界面使用术语表：模式名与分组名不再泄漏英文', async () => {
    await loadLocaleMessages('zh-Hans')
    i18n.global.locale.value = 'zh-Hans'
    const el = await mountPalette()

    await search(el, '模式')
    const labels = Array.from(el.querySelectorAll('.cmdp-option__label'))
      .map(node => node.textContent?.trim())
      .filter(Boolean)
    expect(labels).toEqual(expect.arrayContaining([
      '切换模式：安全探索',
      '切换模式：日常协作',
      '切换模式：融合调度',
      '切换模式：蜂群',
      '切换模式：全知超验',
    ]))
    const groupLabels = Array.from(el.querySelectorAll('.cmdp-group-label'))
      .map(node => node.textContent?.trim())
    expect(groupLabels).toContain('模式')
    expect(groupLabels).not.toContain('Modes')
  })
})
