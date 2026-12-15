// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import themeBootSource from '../../public/theme-boot.js?raw'

const KEY = 'marguerite.motionMode'

beforeEach(() => {
  localStorage.clear()
  document.documentElement.removeAttribute('data-motion')
})

afterEach(() => {
  vi.resetModules()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  document.documentElement.removeAttribute('data-motion')
})

describe('useMotionPreference', () => {
  it('defaults to full and normalizes unsupported persisted values', async () => {
    localStorage.setItem(KEY, 'unexpected')
    const { useMotionPreference } = await import('./useMotionPreference')

    expect(useMotionPreference().mode.value).toBe('full')
    expect(document.documentElement.getAttribute('data-motion')).toBe('full')
  })

  it('restores reduced and shares live state between consumers', async () => {
    localStorage.setItem(KEY, 'reduced')
    const { useMotionPreference } = await import('./useMotionPreference')
    const settings = useMotionPreference()
    const shell = useMotionPreference()

    expect(settings.mode.value).toBe('reduced')
    expect(settings.reduced.value).toBe(true)
    expect(shell.mode.value).toBe('reduced')
    expect(document.documentElement.getAttribute('data-motion')).toBe('reduced')
  })

  it('persists full/reduced and updates the root attribute immediately', async () => {
    const setItem = vi.fn()
    vi.stubGlobal('localStorage', {
      getItem: vi.fn(() => null),
      setItem,
    })
    vi.resetModules()
    const { useMotionPreference } = await import('./useMotionPreference')
    const preference = useMotionPreference()

    preference.setReduced(true)
    expect(preference.mode.value).toBe('reduced')
    expect(document.documentElement.getAttribute('data-motion')).toBe('reduced')
    expect(setItem).toHaveBeenCalledWith(KEY, 'reduced')

    preference.setMode('full')
    expect(preference.reduced.value).toBe(false)
    expect(document.documentElement.getAttribute('data-motion')).toBe('full')
    expect(setItem).toHaveBeenCalledWith(KEY, 'full')
  })

  it('keeps the current page usable when storage writes throw', async () => {
    vi.stubGlobal('localStorage', {
      getItem: vi.fn(() => { throw new Error('storage blocked') }),
      setItem: vi.fn(() => { throw new Error('storage blocked') }),
    })
    const { useMotionPreference } = await import('./useMotionPreference')
    const preference = useMotionPreference()

    expect(() => preference.setReduced(true)).not.toThrow()
    expect(document.documentElement.getAttribute('data-motion')).toBe('reduced')
  })

  it('isMotionReduced follows the app attribute even when the OS prefers full motion', async () => {
    vi.stubGlobal('matchMedia', vi.fn(() => ({ matches: false, addEventListener: vi.fn(), removeEventListener: vi.fn() })))
    const { isMotionReduced, useMotionPreference } = await import('./useMotionPreference')
    const preference = useMotionPreference()

    preference.setMode('full')
    expect(isMotionReduced()).toBe(false)

    preference.setMode('reduced')
    expect(isMotionReduced()).toBe(true)
  })

  it('isMotionReduced still follows the OS preference when the app toggle is full', async () => {
    vi.stubGlobal('matchMedia', vi.fn(() => ({ matches: true, addEventListener: vi.fn(), removeEventListener: vi.fn() })))
    const { isMotionReduced, useMotionPreference } = await import('./useMotionPreference')
    useMotionPreference().setMode('full')

    expect(isMotionReduced()).toBe(true)
  })
})

describe('theme-boot motion mode', () => {
  it('writes the stored reduced mode before application code starts', () => {
    const setAttribute = vi.fn()
    const documentStub = { documentElement: { setAttribute } }
    const windowStub = { matchMedia: vi.fn(() => ({ matches: false })) }
    const localStorageStub = {
      getItem: vi.fn((key: string) => (key === KEY ? 'reduced' : null)),
    }

    new Function('window', 'document', 'localStorage', themeBootSource)(
      windowStub,
      documentStub,
      localStorageStub,
    )

    expect(setAttribute).toHaveBeenCalledWith('data-motion', 'reduced')
  })

  it('fails closed to full when storage is unavailable', () => {
    const setAttribute = vi.fn()
    const documentStub = { documentElement: { setAttribute } }
    const windowStub = { matchMedia: vi.fn(() => ({ matches: false })) }
    const localStorageStub = {
      getItem: vi.fn(() => { throw new Error('storage blocked') }),
    }

    new Function('window', 'document', 'localStorage', themeBootSource)(
      windowStub,
      documentStub,
      localStorageStub,
    )

    expect(setAttribute).toHaveBeenCalledWith('data-motion', 'full')
  })
})
