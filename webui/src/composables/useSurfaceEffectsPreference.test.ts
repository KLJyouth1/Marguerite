// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import themeBootSource from '../../public/theme-boot.js?raw'

const KEY = 'marguerite.surfaceEffects'

beforeEach(() => {
  localStorage.clear()
  document.documentElement.removeAttribute('data-surface-effects')
})

afterEach(() => {
  vi.resetModules()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  document.documentElement.removeAttribute('data-surface-effects')
})

describe('useSurfaceEffectsPreference', () => {
  it('defaults to full and normalizes unsupported persisted values', async () => {
    localStorage.setItem(KEY, 'unexpected')
    const { useSurfaceEffectsPreference } = await import('./useSurfaceEffectsPreference')

    expect(useSurfaceEffectsPreference().mode.value).toBe('full')
    expect(document.documentElement.getAttribute('data-surface-effects')).toBe('full')
  })

  it('restores reduced and shares live state between consumers', async () => {
    localStorage.setItem(KEY, 'reduced')
    const { useSurfaceEffectsPreference } = await import('./useSurfaceEffectsPreference')
    const settings = useSurfaceEffectsPreference()
    const shell = useSurfaceEffectsPreference()

    expect(settings.mode.value).toBe('reduced')
    expect(settings.reduced.value).toBe(true)
    expect(shell.mode.value).toBe('reduced')
    expect(document.documentElement.getAttribute('data-surface-effects')).toBe('reduced')
  })

  it('persists full/reduced and updates the root attribute immediately', async () => {
    const setItem = vi.fn()
    vi.stubGlobal('localStorage', {
      getItem: vi.fn(() => null),
      setItem,
    })
    vi.resetModules()
    const { useSurfaceEffectsPreference } = await import('./useSurfaceEffectsPreference')
    const preference = useSurfaceEffectsPreference()

    preference.setReduced(true)
    expect(preference.mode.value).toBe('reduced')
    expect(document.documentElement.getAttribute('data-surface-effects')).toBe('reduced')
    expect(setItem).toHaveBeenCalledWith(KEY, 'reduced')

    preference.setMode('full')
    expect(preference.reduced.value).toBe(false)
    expect(document.documentElement.getAttribute('data-surface-effects')).toBe('full')
    expect(setItem).toHaveBeenCalledWith(KEY, 'full')
  })

  it('keeps the current page usable when storage reads throw', async () => {
    vi.stubGlobal('localStorage', {
      getItem: vi.fn(() => { throw new Error('storage blocked') }),
      setItem: vi.fn(() => { throw new Error('storage blocked') }),
    })
    const { useSurfaceEffectsPreference } = await import('./useSurfaceEffectsPreference')
    const preference = useSurfaceEffectsPreference()

    expect(() => preference.setReduced(true)).not.toThrow()
    expect(document.documentElement.getAttribute('data-surface-effects')).toBe('reduced')
  })
})

describe('theme-boot surface effects', () => {
  it('writes the same reduced value before application code starts', () => {
    const setAttribute = vi.fn()
    const documentStub = { documentElement: { setAttribute } }
    const windowStub = {
      matchMedia: vi.fn(() => ({ matches: false })),
    }
    const localStorageStub = {
      getItem: vi.fn((key: string) => (key === KEY ? 'reduced' : null)),
    }

    new Function('window', 'document', 'localStorage', themeBootSource)(
      windowStub,
      documentStub,
      localStorageStub,
    )

    expect(setAttribute).toHaveBeenCalledWith('data-surface-effects', 'reduced')
  })

  it('fails closed to full when storage is unavailable', () => {
    const setAttribute = vi.fn()
    const documentStub = { documentElement: { setAttribute } }
    const windowStub = {
      matchMedia: vi.fn(() => ({ matches: false })),
    }
    const localStorageStub = {
      getItem: vi.fn(() => { throw new Error('storage blocked') }),
    }

    new Function('window', 'document', 'localStorage', themeBootSource)(
      windowStub,
      documentStub,
      localStorageStub,
    )

    expect(setAttribute).toHaveBeenCalledWith('data-surface-effects', 'full')
  })
})
