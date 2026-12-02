// @vitest-environment happy-dom
/**
 * DollCompanion — unit tests (vitest style, no runner needed here).
 *
 * Run in the webui with:  npm run test:unit -- DollCompanion
 *
 * Covers:
 *  1. Every state renders a distinct class / data-state.
 *  2. Mode changes the palette (CSS vars) and the accessory.
 *  3. prefers-reduced-motion is respected.
 */
import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest'
import { mount } from '@vue/test-utils'
import DollCompanion from './DollCompanion.vue'
import type { DollState } from './DollCompanion.vue'
import { getModeTokens } from './tokens'
import type { ModeId } from './tokens'

const allStates: DollState[] = [
  'idle',
  'listening',
  'thinking',
  'working',
  'done',
  'error',
  'celebrating',
]

const allModes: ModeId[] = ['video', 'coding', 'office', 'home']

function mockMatchMedia(matches: boolean) {
  const listeners = new Set<(e: MediaQueryListEvent) => void>()
  const mql = {
    matches,
    media: '(prefers-reduced-motion: reduce)',
    addEventListener: vi.fn((_event: string, cb: (e: MediaQueryListEvent) => void) => {
      listeners.add(cb)
    }),
    removeEventListener: vi.fn(),
    dispatchEvent: vi.fn(),
  } as unknown as MediaQueryList
  vi.stubGlobal('matchMedia', vi.fn(() => mql))
  // 2026-11-30 Mallow 升级：组件读的是 window.matchMedia，不是全局 matchMedia——
  // 在 happy-dom 里两者是不同属性，只 stub 全局组件看不到（旧版组件读全局，
  // 所以旧 mock 够用；新版按浏览器惯例读 window.matchMedia）。两个都置上。
  window.matchMedia = vi.fn(() => mql) as unknown as typeof window.matchMedia
  return mql
}

describe('DollCompanion — states', () => {
  beforeEach(() => {
    mockMatchMedia(false)
  })

  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it.each(allStates)('state "%s" renders its own data-state and class', (state) => {
    const wrapper = mount(DollCompanion, { props: { state } })
    expect(wrapper.attributes('data-state')).toBe(state)
    expect(wrapper.classes()).toContain(`doll--${state}`)
    // No other state's class leaks in.
    for (const other of allStates) {
      if (other !== state) expect(wrapper.classes()).not.toContain(`doll--${other}`)
    }
  })

  it('defaults to idle / home when no props are given', () => {
    const wrapper = mount(DollCompanion)
    expect(wrapper.attributes('data-state')).toBe('idle')
    expect(wrapper.attributes('data-mode')).toBe('home')
  })

  it('idle blinks and bobs: eyes are open (not the closed-eye group)', () => {
    const wrapper = mount(DollCompanion, { props: { state: 'idle' } })
    expect(wrapper.find('.eyes-open').exists()).toBe(true)
    expect(wrapper.find('.eyes-closed').exists()).toBe(false)
  })

  it('listening shows ears up and a caption', () => {
    const wrapper = mount(DollCompanion, { props: { state: 'listening' } })
    expect(wrapper.find('.ear-left').exists()).toBe(true)
    expect(wrapper.text()).toContain('Listening')
  })

  it('thinking shows drifting dots and a tilted-head caption', () => {
    const wrapper = mount(DollCompanion, { props: { state: 'thinking' } })
    expect(wrapper.find('.thinking-dots').exists()).toBe(true)
    expect(wrapper.findAll('.thinking-dots .dot')).toHaveLength(3)
    expect(wrapper.text()).toContain('Thinking')
  })

  it('working shows a progress ring and no thinking dots', () => {
    const wrapper = mount(DollCompanion, { props: { state: 'working' } })
    expect(wrapper.find('.progress-ring').exists()).toBe(true)
    expect(wrapper.find('.thinking-dots').exists()).toBe(false)
  })

  it('done shows closed-eye smile, not open eyes', () => {
    const wrapper = mount(DollCompanion, { props: { state: 'done' } })
    expect(wrapper.find('.eyes-closed').exists()).toBe(true)
    expect(wrapper.find('.eyes-open').exists()).toBe(false)
    expect(wrapper.find('.mouth-smile').exists()).toBe(true)
  })

  it('error offers help gently, with no alarming styling hook', () => {
    const wrapper = mount(DollCompanion, { props: { state: 'error' } })
    expect(wrapper.find('.doll-help').exists()).toBe(true)
    expect(wrapper.text()).toContain('Need a hand?')
    // The help chip uses the soft accent wash, never a red alert class.
    expect(wrapper.find('.doll-help').classes()).not.toContain('error')
    expect(wrapper.find('.doll-help').classes()).not.toContain('alert')
  })

  it('celebrating shows sparkles and no progress ring', () => {
    const wrapper = mount(DollCompanion, { props: { state: 'celebrating' } })
    expect(wrapper.find('.sparkles').exists()).toBe(true)
    expect(wrapper.find('.progress-ring').exists()).toBe(false)
  })
})

describe('DollCompanion — modes / palette', () => {
  beforeEach(() => {
    mockMatchMedia(false)
  })

  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it.each(allModes)('mode "%s" sets its own data-mode and accent', (mode) => {
    const wrapper = mount(DollCompanion, { props: { mode } })
    expect(wrapper.attributes('data-mode')).toBe(mode)
    expect(wrapper.classes()).toContain(`doll--${mode}`)

    const expected = getModeTokens(mode).doll.accent
    const style = wrapper.attributes('style') ?? ''
    expect(style).toContain(expected)
  })

  it('no two modes share the same doll accent', () => {
    const accents = allModes.map((m) => getModeTokens(m).doll.accent)
    expect(new Set(accents).size).toBe(allModes.length)
  })

  it('video wears the amber beret, coding wears mint headphones', () => {
    expect(
      mount(DollCompanion, { props: { mode: 'video' } }).find('.accessory-video').exists(),
    ).toBe(true)
    expect(
      mount(DollCompanion, { props: { mode: 'video' } }).find('.accessory-coding').exists(),
    ).toBe(false)
    expect(
      mount(DollCompanion, { props: { mode: 'coding' } }).find('.accessory-coding').exists(),
    ).toBe(true)
  })

  it('office wears the ink-blue bow tie, home wears the flower clip', () => {
    expect(
      mount(DollCompanion, { props: { mode: 'office' } }).find('.accessory-office').exists(),
    ).toBe(true)
    expect(
      mount(DollCompanion, { props: { mode: 'home' } }).find('.accessory-home').exists(),
    ).toBe(true)
    expect(
      mount(DollCompanion, { props: { mode: 'home' } }).find('.accessory-office').exists(),
    ).toBe(false)
  })

  it('size prop controls the rendered SVG size', () => {
    const wrapper = mount(DollCompanion, { props: { size: 160 } })
    expect(wrapper.find('svg').attributes('width')).toBe('160')
    expect(wrapper.find('svg').attributes('height')).toBe('160')
  })

  it('aria-label names the mode and the state', () => {
    const wrapper = mount(DollCompanion, { props: { mode: 'video', state: 'working' } })
    expect(wrapper.attributes('aria-label')).toMatch(/Video/)
    expect(wrapper.attributes('aria-label')).toMatch(/working/i)
  })
})

describe('DollCompanion — reduced motion', () => {
  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it('marks reduced motion when the OS prefers it', async () => {
    mockMatchMedia(true)
    const wrapper = mount(DollCompanion, { props: { state: 'celebrating' } })
    // 2026-11-30 Mallow 升级：组件在 onMounted 里读 matchMedia，ref 变化后的
    // 重渲染要等一个 tick；同步断言只能看到首帧（reducedMotion=false）。
    // 首帧动效本来就由 CSS 的 @media (prefers-reduced-motion) 守住，这里只等 JS 侧更新。
    await wrapper.vm.$nextTick()
    expect(wrapper.attributes('data-reduced-motion')).toBe('true')
    expect(wrapper.classes()).toContain('doll--reduced-motion')
  })

  it('does not mark reduced motion when the OS does not prefer it', () => {
    mockMatchMedia(false)
    const wrapper = mount(DollCompanion, { props: { state: 'celebrating' } })
    expect(wrapper.attributes('data-reduced-motion')).toBe('false')
    expect(wrapper.classes()).not.toContain('doll--reduced-motion')
  })

  it('component CSS contains a prefers-reduced-motion guard', async () => {
    // Source-level guard: the SFC must ship the media query, so motion is
    // killed even if the JS matchMedia path is unavailable.
    // 2026-11-30 Mallow 升级：不用 new URL + readFileSync 读源码——在 Vite 模块
    // 运行器里 import.meta.url 不是 file: URL（new URL 会抛
    // "The URL must be of scheme file"）；改用 ?raw 导入源码文本。
    const src = (await import('./DollCompanion.vue?raw')).default as string
    expect(src).toContain('@media (prefers-reduced-motion: reduce)')
    expect(src).toContain('animation: none')
  })
})
