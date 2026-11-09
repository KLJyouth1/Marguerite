// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { togglePetOverlay } from './usePetOverlay'

afterEach(() => {
  delete window.MargueriteDesktop
  localStorage.clear()
})

describe('togglePetOverlay', () => {
  it('uses the shell-visible state even when no new window was created', async () => {
    window.MargueriteDesktop = {
      petOverlayToggle: vi.fn().mockResolvedValue({
        created: false,
        visible: true,
        label: 'pet-overlay',
      }),
    } as unknown as MargueriteDesktopApi

    await expect(togglePetOverlay()).resolves.toEqual({ ok: true, visible: true })
    expect(localStorage.getItem('pet.overlayEnabled')).toBe('true')
  })

  it('keeps the legacy created fallback for older shells', async () => {
    window.MargueriteDesktop = {
      petOverlayToggle: vi.fn().mockResolvedValue({ created: true, label: 'pet-overlay' }),
    } as unknown as MargueriteDesktopApi

    await expect(togglePetOverlay()).resolves.toEqual({ ok: true, visible: true })
  })
})
