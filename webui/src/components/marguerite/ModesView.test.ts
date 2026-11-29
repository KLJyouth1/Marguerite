/**
 * ModesView.test.ts — vitest-style tests for ModesView.vue.
 *
 * Run in the webui with:  npm run test:unit -- src/components/marguerite/ModesView.test.ts
 *
 * ModesView is the only Marguerite mode component shipped in commit
 * 9c1f189f (2026-11-29) with NO test file — Doll, VideoCanvas,
 * CodingWorkspace and OfficeStudio all have one. These tests close
 * that gap before the router wiring lands, so a routing change cannot
 * silently break mode switching or the doll state linkage.
 *
 * Children are stubbed on purpose: this file tests the switcher, not
 * the workspaces inside it (those have their own test files).
 */
import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest'
import { mount } from '@vue/test-utils'
import ModesView from './ModesView.vue'

const stubs = {
  DollCompanion: {
    name: 'DollCompanion',
    template: '<div data-testid="doll" :data-state="state" :data-mode="mode" />',
    props: ['state', 'mode', 'size'],
  },
  VideoCanvas: {
    name: 'VideoCanvas',
    template:
      '<div data-testid="video-canvas"><button data-testid="regen" @click="$emit(\'regenerate-requested\', { nodeId: \'shot-1\' })">regen</button></div>',
    emits: ['regenerate-requested', 'request-generation'],
  },
  CodingWorkspace: {
    name: 'CodingWorkspace',
    template: '<div data-testid="coding-workspace" />',
  },
  OfficeStudio: {
    name: 'OfficeStudio',
    template: '<div data-testid="office-studio" />',
  },
}

function mountModes(props: Record<string, unknown> = {}) {
  return mount(ModesView, { props, global: { stubs } })
}

function dollState(wrapper: ReturnType<typeof mountModes>) {
  return wrapper.find('[data-testid="doll"]').attributes('data-state')
}

describe('ModesView — default and initial mode', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
  })

  it('defaults to Video: data-mode=video, VideoCanvas shown, 视频 button active', () => {
    const wrapper = mountModes()
    expect(wrapper.attributes('data-mode')).toBe('video')
    expect(wrapper.find('[data-testid="video-canvas"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="coding-workspace"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="office-studio"]').exists()).toBe(false)
    const btn = wrapper.find('[data-testid="mode-switch-video"]')
    expect(btn.classes()).toContain('is-active')
    expect(btn.attributes('aria-pressed')).toBe('true')
  })

  it('initialMode="coding" starts on Coding (router deep-link)', () => {
    const wrapper = mountModes({ initialMode: 'coding' })
    expect(wrapper.attributes('data-mode')).toBe('coding')
    expect(wrapper.find('[data-testid="coding-workspace"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="video-canvas"]').exists()).toBe(false)
  })

  it('initialMode="office" starts on Office', () => {
    const wrapper = mountModes({ initialMode: 'office' })
    expect(wrapper.attributes('data-mode')).toBe('office')
    expect(wrapper.find('[data-testid="office-studio"]').exists()).toBe(true)
  })

  it('initialMode="home" starts on the home panel', () => {
    const wrapper = mountModes({ initialMode: 'home' })
    expect(wrapper.attributes('data-mode')).toBe('home')
    expect(wrapper.text()).toContain('选一个模式开始吧')
  })

  it('an invalid initialMode falls back to Video instead of rendering nothing', () => {
    const wrapper = mountModes({ initialMode: 'bogus' })
    expect(wrapper.attributes('data-mode')).toBe('video')
    expect(wrapper.find('[data-testid="video-canvas"]').exists()).toBe(true)
  })
})

describe('ModesView — switching', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
  })

  it('clicking 编程 switches to Coding and swaps the accent token', async () => {
    const wrapper = mountModes()
    await wrapper.find('[data-testid="mode-switch-coding"]').trigger('click')
    expect(wrapper.attributes('data-mode')).toBe('coding')
    expect(wrapper.find('[data-testid="coding-workspace"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="video-canvas"]').exists()).toBe(false)
    expect(wrapper.attributes('style')).toContain('--mode-accent: #34d399')
    expect(wrapper.find('[data-testid="mode-switch-coding"]').classes()).toContain('is-active')
  })

  it('clicking 办公 switches to Office with the ink-blue accent', async () => {
    const wrapper = mountModes()
    await wrapper.find('[data-testid="mode-switch-office"]').trigger('click')
    expect(wrapper.attributes('data-mode')).toBe('office')
    expect(wrapper.attributes('style')).toContain('--mode-accent: #1e4fa3')
  })

  it('clicking 视频 again returns to Video with the amber accent', async () => {
    const wrapper = mountModes({ initialMode: 'coding' })
    await wrapper.find('[data-testid="mode-switch-video"]').trigger('click')
    expect(wrapper.attributes('data-mode')).toBe('video')
    expect(wrapper.attributes('style')).toContain('--mode-accent: #f5a524')
  })

  it('switching sets the doll to working, then back to idle after 900ms', async () => {
    const wrapper = mountModes()
    expect(dollState(wrapper)).toBe('idle')
    await wrapper.find('[data-testid="mode-switch-coding"]').trigger('click')
    expect(dollState(wrapper)).toBe('working')
    vi.advanceTimersByTime(899)
    await wrapper.vm.$nextTick()
    expect(dollState(wrapper)).toBe('working')
    vi.advanceTimersByTime(1)
    await wrapper.vm.$nextTick()
    expect(dollState(wrapper)).toBe('idle')
  })

  it('a regenerate request from VideoCanvas drives doll working → done → idle', async () => {
    const wrapper = mountModes()
    await wrapper.find('[data-testid="regen"]').trigger('click')
    expect(dollState(wrapper)).toBe('working')
    vi.advanceTimersByTime(1200)
    await wrapper.vm.$nextTick()
    expect(dollState(wrapper)).toBe('done')
    vi.advanceTimersByTime(1200)
    await wrapper.vm.$nextTick()
    expect(dollState(wrapper)).toBe('idle')
  })

  it('all four mode buttons exist, one per mode', () => {
    const wrapper = mountModes()
    for (const id of ['home', 'video', 'coding', 'office']) {
      expect(wrapper.find(`[data-testid="mode-switch-${id}"]`).exists()).toBe(true)
    }
  })
})
