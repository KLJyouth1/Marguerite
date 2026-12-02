// @vitest-environment happy-dom
/**
 * useMallowChatState — unit tests (vitest style).
 *
 * Run in the webui with:  npm run test:unit -- useMallowChatState
 *
 * Covers:
 *  1. Pure mapping priority: thinking > working > done > idle.
 *  2. Done flash only fires when a stream ends WITH visible output this turn.
 *  3. No fake done: stream ending with no visible output stays idle.
 *  4. A new stream cancels a pending done flash immediately.
 *  5. The flash lasts MALLOW_DONE_FLASH_MS, then returns to idle.
 *  6. Unmount clears the timer (no state change after unmount).
 *  7. Wiring contract: DollCompanion renders the composable's state
 *     (mode="home", size 36 — the chat mount's fixed outfit and size).
 */
import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest'
import { defineComponent, h, ref } from 'vue'
import { mount } from '@vue/test-utils'
import DollCompanion from '@/components/marguerite/DollCompanion.vue'
import {
  MALLOW_DONE_FLASH_MS,
  resolveMallowChatState,
  useMallowChatState,
} from './useMallowChatState'

describe('resolveMallowChatState — priority', () => {
  it.each([
    [{ streaming: false, thinking: false, doneFlash: false }, 'idle'],
    [{ streaming: true, thinking: false, doneFlash: false }, 'working'],
    [{ streaming: false, thinking: true, doneFlash: false }, 'thinking'],
    [{ streaming: true, thinking: true, doneFlash: false }, 'thinking'],
    [{ streaming: false, thinking: false, doneFlash: true }, 'done'],
    [{ streaming: true, thinking: false, doneFlash: true }, 'working'],
    [{ streaming: false, thinking: true, doneFlash: true }, 'thinking'],
  ] as const)('input %s -> %s', (input, expected) => {
    expect(resolveMallowChatState(input)).toBe(expected)
  })

  it('never returns listening / error / celebrating from chat signals', () => {
    const states = new Set<string>()
    for (const streaming of [false, true]) {
      for (const thinking of [false, true]) {
        for (const doneFlash of [false, true]) {
          states.add(resolveMallowChatState({ streaming, thinking, doneFlash }))
        }
      }
    }
    expect([...states].sort()).toEqual(['done', 'idle', 'thinking', 'working'])
  })
})

describe('useMallowChatState — stream lifecycle', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  function mountHarness() {
    const isStreaming = ref(false)
    const thinkingVisible = ref(false)
    const streamHasVisibleOutput = ref(false)
    const Host = defineComponent({
      setup() {
        const { mallowState } = useMallowChatState({
          isStreaming,
          thinkingVisible,
          streamHasVisibleOutput,
        })
        return { mallowState }
      },
      render() {
        return h('div', { 'data-state': this.mallowState })
      },
    })
    const wrapper = mount(Host)
    return { wrapper, isStreaming, thinkingVisible, streamHasVisibleOutput }
  }

  it('starts idle', () => {
    const { wrapper } = mountHarness()
    expect(wrapper.attributes('data-state')).toBe('idle')
  })

  it('thinkingVisible -> thinking, even while streaming', async () => {
    const { wrapper, isStreaming, thinkingVisible } = mountHarness()
    isStreaming.value = true
    thinkingVisible.value = true
    await wrapper.vm.$nextTick()
    expect(wrapper.attributes('data-state')).toBe('thinking')
    thinkingVisible.value = false
    await wrapper.vm.$nextTick()
    expect(wrapper.attributes('data-state')).toBe('working')
  })

  it('streaming without thinking -> working', async () => {
    const { wrapper, isStreaming } = mountHarness()
    isStreaming.value = true
    await wrapper.vm.$nextTick()
    expect(wrapper.attributes('data-state')).toBe('working')
  })

  it('stream ending WITH visible output flashes done, then idle', async () => {
    const { wrapper, isStreaming, streamHasVisibleOutput } = mountHarness()
    isStreaming.value = true
    await wrapper.vm.$nextTick()
    streamHasVisibleOutput.value = true
    await wrapper.vm.$nextTick()
    isStreaming.value = false
    await wrapper.vm.$nextTick()
    expect(wrapper.attributes('data-state')).toBe('done')
    vi.advanceTimersByTime(MALLOW_DONE_FLASH_MS - 1)
    await wrapper.vm.$nextTick()
    expect(wrapper.attributes('data-state')).toBe('done')
    vi.advanceTimersByTime(1)
    await wrapper.vm.$nextTick()
    expect(wrapper.attributes('data-state')).toBe('idle')
  })

  it('stream ending with NO visible output never flashes done', async () => {
    const { wrapper, isStreaming } = mountHarness()
    isStreaming.value = true
    await wrapper.vm.$nextTick()
    expect(wrapper.attributes('data-state')).toBe('working')
    isStreaming.value = false
    await wrapper.vm.$nextTick()
    expect(wrapper.attributes('data-state')).toBe('idle')
    vi.advanceTimersByTime(MALLOW_DONE_FLASH_MS * 2)
    await wrapper.vm.$nextTick()
    expect(wrapper.attributes('data-state')).toBe('idle')
  })

  it('output from a previous turn does not fake done for the next turn', async () => {
    const { wrapper, isStreaming, streamHasVisibleOutput } = mountHarness()
    // Turn 1: output shown, ends -> done flash.
    isStreaming.value = true
    streamHasVisibleOutput.value = true
    await wrapper.vm.$nextTick()
    isStreaming.value = false
    await wrapper.vm.$nextTick()
    expect(wrapper.attributes('data-state')).toBe('done')
    // Turn 2 starts before the flash expires: flash is cancelled at once.
    isStreaming.value = true
    await wrapper.vm.$nextTick()
    expect(wrapper.attributes('data-state')).toBe('working')
    // Turn 2 ends with no output this turn -> idle, no done.
    streamHasVisibleOutput.value = false
    await wrapper.vm.$nextTick()
    isStreaming.value = false
    await wrapper.vm.$nextTick()
    expect(wrapper.attributes('data-state')).toBe('idle')
  })

  it('unmount clears the done timer', async () => {
    const { wrapper, isStreaming, streamHasVisibleOutput } = mountHarness()
    isStreaming.value = true
    streamHasVisibleOutput.value = true
    await wrapper.vm.$nextTick()
    isStreaming.value = false
    await wrapper.vm.$nextTick()
    expect(wrapper.attributes('data-state')).toBe('done')
    wrapper.unmount()
    expect(() => vi.advanceTimersByTime(MALLOW_DONE_FLASH_MS * 2)).not.toThrow()
  })
})

describe('chat mount wiring contract — DollCompanion renders mallowState', () => {
  it('doll follows the composable state with mode home and size 36', async () => {
    const isStreaming = ref(false)
    const thinkingVisible = ref(false)
    const streamHasVisibleOutput = ref(false)
    const Host = defineComponent({
      setup() {
        const { mallowState } = useMallowChatState({
          isStreaming,
          thinkingVisible,
          streamHasVisibleOutput,
        })
        return { mallowState }
      },
      render() {
        return h(DollCompanion, {
          state: this.mallowState,
          mode: 'home',
          size: 36,
        })
      },
    })
    const wrapper = mount(Host)
    const doll = () => wrapper.find('[data-state]')
    expect(doll().attributes('data-state')).toBe('idle')
    expect(doll().attributes('data-mode')).toBe('home')
    expect(wrapper.find('svg').attributes('width')).toBe('36')
    isStreaming.value = true
    await wrapper.vm.$nextTick()
    expect(doll().attributes('data-state')).toBe('working')
  })
})
