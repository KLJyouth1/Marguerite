// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'

const audioUnlock = vi.hoisted(() => vi.fn(async () => undefined))
const engineState = vi.hoisted(() => ({
  supported: false,
  context: null as AudioContext | null,
}))

vi.mock('./audioEngine', () => ({
  audioEngine: {
    unlock: audioUnlock,
    supported: () => engineState.supported,
    context: () => engineState.context,
  },
}))

describe('useAmbience autoplay recovery', () => {
  beforeEach(() => {
    vi.resetModules()
    localStorage.clear()
    audioUnlock.mockClear()
    engineState.supported = false
    engineState.context = null
  })

  it('waits for a real gesture instead of unlocking during startup restore', async () => {
    localStorage.setItem('marguerite.ambience', JSON.stringify({ enabled: true, volume: 0.35 }))
    const { ambience } = await import('./useAmbience')

    ambience.init()

    expect(audioUnlock).not.toHaveBeenCalled()
    window.dispatchEvent(new Event('pointerdown'))
    await Promise.resolve()
    expect(audioUnlock).toHaveBeenCalledTimes(1)
    ambience.dispose()
  })

  it('keeps the enable intent without reporting playback while the context stays suspended', async () => {
    engineState.supported = true
    engineState.context = { state: 'suspended' } as AudioContext
    const { ambience, ambienceState } = await import('./useAmbience')

    const ok = await ambience.setEnabled(true)

    expect(ok).toBe(false)
    expect(ambienceState.supported).toBe(true)
    expect(ambienceState.running).toBe(false)
    expect(ambienceState.enabled).toBe(true)
    expect(JSON.parse(localStorage.getItem('marguerite.ambience') || '{}').enabled).toBe(true)

    await ambience.setEnabled(false)
    window.dispatchEvent(new Event('pointerdown'))
    ambience.dispose()
  })
})
