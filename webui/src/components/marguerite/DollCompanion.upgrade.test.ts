// @vitest-environment happy-dom
/**
 * DollCompanion.test.ts — Mallow upgrade (2026-11-30, route 1).
 * Scratch vitest harness: mount the component in isolation and check the
 * 15-state contract. Run from the mallow-upgrade-harness directory:
 *   npx vitest run webui/src/components/marguerite/DollCompanion.test.ts
 *
 * Note: <script setup> cannot export runtime values, so the component's
 * micro-expression table is verified through the DOM (CSS variables and
 * mouth paths), not by importing it.
 */
import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest'
import { mount } from '@vue/test-utils'
import { nextTick } from 'vue'
import DollCompanion from './DollCompanion.vue'
import type { DollState, MallowOutfit } from './DollCompanion.vue'

// The 15-state standard list (whole project, no aliases).
const ALL_STATES: DollState[] = [
  'idle', 'listening', 'thinking', 'working', 'done', 'error', 'celebrating',
  'looking', 'puzzled', 'dozing', 'petted', 'proud', 'shy', 'greeting', 'attentive',
]
const ALL_OUTFITS: MallowOutfit[] = ['daisy-crown', 'star-pin', 'golden-ribbon', 'cloud-cape']

// Expected micro-expression values, mirrored from the component's table —
// the test guards the table against drift by reading the rendered CSS vars.
const EXPECTED_MICRO: Record<DollState, { headTilt: number; browTilt: number; blush: number; eyeOpen: number }> = {
  idle: { headTilt: 0, browTilt: 0, blush: 0.65, eyeOpen: 1 },
  listening: { headTilt: 2, browTilt: 0, blush: 0.65, eyeOpen: 1.05 },
  thinking: { headTilt: -7, browTilt: 4, blush: 0.5, eyeOpen: 0.9 },
  working: { headTilt: 0, browTilt: 0, blush: 0.45, eyeOpen: 0.75 },
  done: { headTilt: 0, browTilt: 0, blush: 0.85, eyeOpen: 0 },
  error: { headTilt: 2, browTilt: 8, blush: 0.4, eyeOpen: 0.7 },
  celebrating: { headTilt: 0, browTilt: 0, blush: 0.9, eyeOpen: 1.1 },
  looking: { headTilt: 3, browTilt: 0, blush: 0.55, eyeOpen: 1.05 },
  puzzled: { headTilt: -9, browTilt: 10, blush: 0.5, eyeOpen: 0.95 },
  dozing: { headTilt: 5, browTilt: 0, blush: 0.4, eyeOpen: 0 },
  petted: { headTilt: 4, browTilt: 0, blush: 1, eyeOpen: 0 },
  proud: { headTilt: -3, browTilt: 0, blush: 0.8, eyeOpen: 1.1 },
  shy: { headTilt: 6, browTilt: 6, blush: 1, eyeOpen: 0.8 },
  greeting: { headTilt: -2, browTilt: 0, blush: 0.85, eyeOpen: 1.1 },
  attentive: { headTilt: 0, browTilt: 0, blush: 0.6, eyeOpen: 1.15 },
}

function mountDoll(props: Record<string, unknown> = {}) {
  return mount(DollCompanion as never, {
    props: { state: 'idle', mode: 'home', size: 120, ...props } as never,
  })
}

// The template starts with an HTML comment, so the mount wrapper's root
// node is that comment — the real root is the .doll div.
function rootEl(w: ReturnType<typeof mountDoll>) {
  return w.find('.doll')
}

describe('15 states are reachable and render', () => {
  it('covers exactly the 15 standard states, no aliases', () => {
    expect(ALL_STATES).toHaveLength(15)
    expect(new Set(ALL_STATES).size).toBe(15)
  })

  it.each(ALL_STATES)('state %s renders with its data-state and aria-label', (state) => {
    const w = mountDoll({ state })
    expect(rootEl(w).attributes('data-state')).toBe(state)
    expect(rootEl(w).classes()).toContain(`doll--${state}`)
    const label = rootEl(w).attributes('aria-label') ?? ''
    expect(label).toContain('Mallow')
    expect(label).toContain('Home mode')
    // Each state's aria text is distinct.
    const others = ALL_STATES.filter((s) => s !== state)
    const otherLabels = others.map((s) => rootEl(mountDoll({ state: s })).attributes('aria-label'))
    expect(otherLabels).not.toContain(label)
    w.unmount()
  })

  it('old 7 states keep their original aria wording core', () => {
    expect(rootEl(mountDoll({ state: 'idle' })).attributes('aria-label')).toContain('Mallow is resting')
    expect(rootEl(mountDoll({ state: 'working' })).attributes('aria-label')).toContain('Mallow is working on it')
    expect(rootEl(mountDoll({ state: 'error' })).attributes('aria-label')).toContain('Mallow is stuck')
  })

  it('closed-eye states render closed eyes, open states render open eyes', () => {
    for (const s of ['done', 'petted'] as DollState[]) {
      const w = mountDoll({ state: s })
      expect(w.find('.eyes-closed').exists()).toBe(true)
      expect(w.find('.eyes-open').exists()).toBe(false)
      w.unmount()
    }
    const dozing = mountDoll({ state: 'dozing' })
    expect(dozing.find('.eyes-dozing').exists()).toBe(true)
    expect(dozing.find('.dozing-zzz').exists()).toBe(true)
    dozing.unmount()
    const idle = mountDoll({ state: 'idle' })
    expect(idle.find('.eyes-open').exists()).toBe(true)
    idle.unmount()
  })

  it('state-specific decorations render', () => {
    expect(mountDoll({ state: 'working' }).find('.progress-ring').exists()).toBe(true)
    expect(mountDoll({ state: 'thinking' }).find('.thinking-dots').exists()).toBe(true)
    expect(mountDoll({ state: 'celebrating' }).find('.sparkles').exists()).toBe(true)
    expect(mountDoll({ state: 'proud' }).find('.sparkles').exists()).toBe(true)
    expect(mountDoll({ state: 'error' }).find('.doll-help').exists()).toBe(true)
    expect(mountDoll({ state: 'greeting' }).find('.doll-caption').text()).toContain('Hello')
    expect(mountDoll({ state: 'puzzled' }).find('.doll-caption').text()).toContain('Hmm')
    expect(mountDoll({ state: 'attentive' }).find('.doll-caption').text()).toContain('all ears')
  })

  it('status dot breathes for working/thinking/listening/attentive only', () => {
    for (const s of ['working', 'thinking', 'listening', 'attentive'] as DollState[]) {
      expect(mountDoll({ state: s }).find('[data-testid="doll-status-dot"]').exists()).toBe(true)
    }
    for (const s of ['idle', 'done', 'error', 'celebrating', 'dozing'] as DollState[]) {
      expect(mountDoll({ state: s }).find('[data-testid="doll-status-dot"]').exists()).toBe(false)
    }
  })
})

describe('invalid state falls back to idle', () => {
  it('unknown runtime value renders idle, never a broken face', () => {
    const w = mountDoll({ state: 'hyper' as never })
    expect(rootEl(w).attributes('data-state')).toBe('idle')
    expect(rootEl(w).classes()).toContain('doll--idle')
    expect(w.find('.eyes-open').exists()).toBe(true)
    expect(rootEl(w).attributes('aria-label')).toContain('Mallow is resting')
  })
})

describe('micro-expression parameters', () => {
  it.each(ALL_STATES)('state %s exposes a complete micro-expression set as CSS vars', (state) => {
    const w = mountDoll({ state })
    const style = rootEl(w).attributes('style') ?? ''
    const exp = EXPECTED_MICRO[state]
    expect(style).toContain(`--doll-head-tilt: ${exp.headTilt}deg`)
    expect(style).toContain(`--doll-brow-tilt: ${exp.browTilt}deg`)
    expect(style).toContain(`--doll-blush-opacity: ${exp.blush}`)
    expect(style).toContain(`--doll-eye-open: ${exp.eyeOpen}`)
    // All seven micro-expression vars present, with sane ranges.
    expect(style).toContain('--doll-brow-lift:')
    expect(style).toContain('--doll-breathe-amp:')
    const amp = Number(/--doll-breathe-amp: ([\d.]+)/.exec(style)?.[1])
    expect(amp).toBeGreaterThanOrEqual(0)
    expect(amp).toBeLessThanOrEqual(1)
    w.unmount()
  })

  it('mouth path differs across mouth shapes and is always a valid path', () => {
    const paths = new Set<string>()
    for (const s of ALL_STATES) {
      const w = mountDoll({ state: s })
      const d = w.find('.mouth').attributes('d') ?? ''
      expect(d).toMatch(/^M[\d\s.,Q]+$/)
      paths.add(d)
      w.unmount()
    }
    // At least 7 distinct mouth shapes across the 15 states.
    expect(paths.size).toBeGreaterThanOrEqual(7)
  })

  it('petted and shy blush hardest, error blushes least', () => {
    expect(EXPECTED_MICRO.petted.blush).toBe(1)
    expect(EXPECTED_MICRO.shy.blush).toBe(1)
    expect(EXPECTED_MICRO.error.blush).toBeLessThan(EXPECTED_MICRO.idle.blush)
  })
})

describe('randomised blink (micro-expression, not a state)', () => {
  beforeEach(() => { vi.useFakeTimers() })
  afterEach(() => { vi.useRealTimers() })

  it('blinks after a random 2.5–6s delay, for 120–180ms, then reschedules', async () => {
    const w = mountDoll({ state: 'idle' })
    await nextTick()
    expect(rootEl(w).classes()).not.toContain('doll--blinking')
    // Worst-case delay is 6000ms. Step in 100ms slices: a single 6000ms
    // jump would skip straight past the 120–180ms blink itself.
    let blinked = false
    for (let i = 0; i < 60 && !blinked; i++) {
      vi.advanceTimersByTime(100)
      await nextTick()
      blinked = rootEl(w).classes().includes('doll--blinking')
    }
    expect(blinked).toBe(true)
    vi.advanceTimersByTime(200)
    await nextTick()
    expect(rootEl(w).classes()).not.toContain('doll--blinking')
    w.unmount()
  })

  it('never blinks for closed-eye states', () => {
    const w = mountDoll({ state: 'done' })
    vi.advanceTimersByTime(20000)
    expect(rootEl(w).classes()).not.toContain('doll--blinking')
    w.unmount()
  })
})

describe('petal burst is one-shot', () => {
  beforeEach(() => { vi.useFakeTimers() })
  afterEach(() => { vi.useRealTimers() })

  it('bursts on mount when already done / celebrating', async () => {
    const w = mountDoll({ state: 'celebrating' })
    await nextTick()
    expect(w.find('[data-testid="petal-burst"]').exists()).toBe(true)
    w.unmount()
  })

  it('bursts once on entering done / celebrating, then clears', async () => {
    const w = mountDoll({ state: 'idle' })
    expect(w.find('[data-testid="petal-burst"]').exists()).toBe(false)
    await w.setProps({ state: 'celebrating' } as never)
    expect(w.find('[data-testid="petal-burst"]').exists()).toBe(true)
    vi.advanceTimersByTime(900)
    await nextTick()
    expect(w.find('[data-testid="petal-burst"]').exists()).toBe(false)
    w.unmount()
  })

  it('does not burst for other states', async () => {
    const w = mountDoll({ state: 'idle' })
    await w.setProps({ state: 'proud' } as never)
    expect(w.find('[data-testid="petal-burst"]').exists()).toBe(false)
    w.unmount()
  })
})

describe('outfits', () => {
  it.each(ALL_OUTFITS)('outfit %s renders its accessory', (outfit) => {
    const w = mountDoll({ outfit })
    expect(rootEl(w).attributes('data-outfit')).toBe(outfit)
    expect(w.find(`[data-testid="outfit-${outfit}"]`).exists()).toBe(true)
    w.unmount()
  })

  it('no outfit by default', () => {
    const w = mountDoll({})
    expect(rootEl(w).attributes('data-outfit')).toBe('')
    for (const o of ALL_OUTFITS) {
      expect(w.find(`[data-testid="outfit-${o}"]`).exists()).toBe(false)
    }
  })

  it('outfit composes with mode dressing', () => {
    const w = mountDoll({ mode: 'video', outfit: 'daisy-crown' })
    expect(w.find('.accessory-video').exists()).toBe(true)
    expect(w.find('[data-testid="outfit-daisy-crown"]').exists()).toBe(true)
  })
})

describe('reduced motion and small sizes', () => {
  it('reduced-motion adds the class and data attribute', async () => {
    const orig = window.matchMedia
    window.matchMedia = ((q: string) => ({
      matches: q.includes('reduce'),
      media: q,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    })) as never
    const w = mountDoll({ state: 'idle' })
    await nextTick()
    expect(rootEl(w).classes()).toContain('doll--reduced-motion')
    expect(rootEl(w).attributes('data-reduced-motion')).toBe('true')
    w.unmount()
    window.matchMedia = orig
  })

  it('small dolls (<44px) are static with no animation classes in effect', () => {
    const w = mountDoll({ size: 32 })
    expect(rootEl(w).classes()).toContain('doll--static')
    expect(rootEl(w).attributes('data-static')).toBe('true')
    const big = mountDoll({ size: 44 })
    expect(rootEl(big).classes()).not.toContain('doll--static')
  })

  it('small dolls never burst petals', async () => {
    const w = mountDoll({ size: 32, state: 'celebrating' })
    expect(w.find('[data-testid="petal-burst"]').exists()).toBe(false)
    w.unmount()
  })
})

describe('mode dressing is untouched', () => {
  it.each([
    ['video', '.accessory-video'],
    ['coding', '.accessory-coding'],
    ['office', '.accessory-office'],
    ['home', '.accessory-home'],
  ] as const)('mode %s keeps its accessory', (mode, sel) => {
    expect(mountDoll({ mode }).find(sel).exists()).toBe(true)
  })
})
