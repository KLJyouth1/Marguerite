// @vitest-environment happy-dom

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'

import DeviceTwinStage from './DeviceTwinStage.vue'

const sceneMock = vi.hoisted(() => ({
  options: null as {
    onSelect?: (partId: string | null) => void
  } | null,
  select: vi.fn(),
}))

vi.mock('@/components/device-twin/scene/DeviceTwinScene', () => ({
  DeviceTwinScene: class {
    constructor(options: typeof sceneMock.options) {
      sceneMock.options = options
    }
    select(partId: string | null): void {
      sceneMock.select(partId)
    }
    setFrameState(): void {}
    dispose(): void {}
  },
}))

vi.mock('@/components/pet/detectPetRuntime', () => ({
  detectWebGL: () => 'webgl2',
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    waitForConnection: async () => undefined,
    call: async () => ({ configured: false, entities: [] }),
  }),
}))

let app: App | null = null

beforeEach(() => {
  vi.stubGlobal('requestAnimationFrame', vi.fn(() => 1))
  vi.stubGlobal('cancelAnimationFrame', vi.fn())
  sceneMock.options = null
  sceneMock.select.mockClear()
  const host = document.createElement('div')
  document.body.appendChild(host)
  app = createApp(DeviceTwinStage)
  app.use(createI18n({ legacy: false, locale: 'en', missingWarn: false, fallbackWarn: false, messages: { en: {} } }))
  app.mount(host)
})

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

describe('DeviceTwinStage inspect lifecycle', () => {
  it('enters inspect on selection and restores the previous state while clearing highlight on blank', async () => {
    expect(sceneMock.options?.onSelect).toBeTypeOf('function')
    const tabs = () => Array.from(document.querySelectorAll<HTMLButtonElement>('.twin-nav button'))
    expect(tabs()[0]?.getAttribute('aria-selected')).toBe('true')

    sceneMock.options!.onSelect!('upper-door')
    await nextTick()

    expect(tabs()[5]?.getAttribute('aria-selected')).toBe('true')
    expect(document.body.textContent).toContain('上门（冷藏）')
    expect(sceneMock.select).toHaveBeenLastCalledWith('upper-door')

    sceneMock.options!.onSelect!(null)
    await nextTick()

    expect(tabs()[0]?.getAttribute('aria-selected')).toBe('true')
    expect(sceneMock.select).toHaveBeenLastCalledWith(null)
    expect(document.querySelector('.part-toast')).toBeNull()
  })
})
