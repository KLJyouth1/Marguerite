import { describe, expect, it, vi } from 'vitest'

import {
  PET_ENABLED_KEY,
  defaultPetEnabled,
  isMobilePetViewport,
  readPetEnabled,
  writePetEnabled,
} from './petPreference'

function storageWith(raw: string | null) {
  return {
    getItem: vi.fn((key: string) => (key === PET_ENABLED_KEY ? raw : null)),
    setItem: vi.fn(),
  }
}

describe('petPreference', () => {
  it('treats <=768px as mobile', () => {
    expect(isMobilePetViewport(390)).toBe(true)
    expect(isMobilePetViewport(768)).toBe(true)
    expect(isMobilePetViewport(1024)).toBe(false)
    expect(isMobilePetViewport(1440)).toBe(false)
  })

  it('defaults off on mobile and on for desktop', () => {
    expect(defaultPetEnabled(true)).toBe(false)
    expect(defaultPetEnabled(false)).toBe(true)
  })

  it('mobile default is off when the user never toggled', () => {
    expect(readPetEnabled(storageWith(null), true)).toBe(false)
    expect(readPetEnabled(storageWith(null), false)).toBe(true)
  })

  it('explicit user choice wins on both viewports', () => {
    expect(readPetEnabled(storageWith('true'), true)).toBe(true)
    expect(readPetEnabled(storageWith('false'), false)).toBe(false)
  })

  it('falls back to the viewport default when storage throws', () => {
    const storage = {
      getItem: () => { throw new Error('quota') },
    }
    expect(readPetEnabled(storage, true)).toBe(false)
    expect(readPetEnabled(storage, false)).toBe(true)
  })

  it('writes the explicit preference', () => {
    const storage = storageWith(null)
    writePetEnabled(true, storage)
    expect(storage.setItem).toHaveBeenCalledWith(PET_ENABLED_KEY, 'true')
  })
})
