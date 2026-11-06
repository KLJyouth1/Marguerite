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
const rpcCall = vi.fn(async (): Promise<Record<string, unknown>> => ({ sessions: [], messages: [] }))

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

  async function mountPalette(onSelectSession?: (key: string, messageId?: string) => void) {
    const el = document.createElement('div')
    document.body.appendChild(el)
    app = createApp(CommandPalette, { open: true, recents: [], onSelectSession })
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
    expect(omni, 'Omni Transcend command should be listed').toBeTruthy()
    expect(
      omni!.querySelector('.cmdp-option__sub')?.textContent?.trim(),
      'active marker must light for the hyphen kind',
    ).toBeTruthy()
    // The palette must resolve the group key (or fall back to the stable group id),
    // never put the raw `shared.cmdp.groupModes` key on screen.
    const groupLabels = Array.from(el.querySelectorAll('.cmdp-group-label'))
      .map(node => node.textContent)
    expect(groupLabels).toContain('Modes')
    expect(groupLabels).not.toContain('shared.cmdp.groupModes')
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

  it('emits the stable message id when a transcript hit is selected', async () => {
    rpcCall.mockResolvedValueOnce({
      sessions: [],
      messages: [{
        key: 'web.target',
        title: 'Target session',
        messageId: 'hist-41',
        snippet: '>>>needle<<<',
      }],
    })
    const onSelectSession = vi.fn()
    const el = await mountPalette(onSelectSession)
    await search(el, 'needle')
    await vi.waitFor(() => {
      expect(el.querySelector('.cmdp-option__snippet')).not.toBeNull()
    })

    el.querySelector('.cmdp-option__snippet')!.closest('button')!.click()
    await nextTick()

    expect(onSelectSession).toHaveBeenCalledWith('web.target', 'hist-41')
  })
})
