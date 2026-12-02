// @vitest-environment happy-dom
// useMallowChatState.test.ts — Mallow 升级第 4 路（桌宠与聊天页集成）。
//
// 覆盖：resolveMallowChatState 仍是纯函数、只返回真实信号态（绝不返回新表达态）；
// pat() 的 transient petted 覆盖 1.5 秒后回落；MALLOW_DONE_FLASH_MS 不变。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h, nextTick, ref } from 'vue'
import { mount } from '@vue/test-utils'
import {
  MALLOW_CHAT_PAT_MS,
  MALLOW_DONE_FLASH_MS,
  resolveMallowChatState,
  useMallowChatState,
} from './useMallowChatState'
import type { DollState } from '@/components/marguerite/DollCompanion.vue'

/** resolve 只允许返回的真实信号态。 */
const REAL_SIGNAL_STATES: DollState[] = [
  'idle',
  'listening',
  'thinking',
  'working',
  'done',
  'error',
  'celebrating',
]

/** 新表达态：resolve 绝不许返回这些。 */
const EXPRESSIVE_STATES: DollState[] = [
  'looking',
  'puzzled',
  'dozing',
  'petted',
  'proud',
  'shy',
  'greeting',
  'attentive',
]

describe('resolveMallowChatState（纯函数，只返回真实信号态）', () => {
  it('穷举 8 种输入组合，绝不返回任何表达态', () => {
    for (const thinking of [false, true]) {
      for (const streaming of [false, true]) {
        for (const doneFlash of [false, true]) {
          const state = resolveMallowChatState({ streaming, thinking, doneFlash })
          expect(REAL_SIGNAL_STATES).toContain(state)
          expect(EXPRESSIVE_STATES).not.toContain(state)
        }
      }
    }
  })

  it('优先级 thinking > working > done > idle 不变', () => {
    expect(resolveMallowChatState({ streaming: false, thinking: false, doneFlash: false })).toBe('idle')
    expect(resolveMallowChatState({ streaming: false, thinking: false, doneFlash: true })).toBe('done')
    expect(resolveMallowChatState({ streaming: true, thinking: false, doneFlash: true })).toBe('working')
    expect(resolveMallowChatState({ streaming: true, thinking: true, doneFlash: true })).toBe('thinking')
  })

  it('MALLOW_DONE_FLASH_MS 仍为 2400', () => {
    expect(MALLOW_DONE_FLASH_MS).toBe(2400)
  })
})

describe('useMallowChatState.pat（摸摸头覆盖）', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  function mountChatState(initial: { streaming?: boolean; thinking?: boolean; output?: boolean } = {}) {
    const isStreaming = ref(initial.streaming ?? false)
    const thinkingVisible = ref(initial.thinking ?? false)
    const streamHasVisibleOutput = ref(initial.output ?? false)
    const Comp = defineComponent({
      setup() {
        const { mallowState, pat } = useMallowChatState({
          isStreaming,
          thinkingVisible,
          streamHasVisibleOutput,
        })
        return { mallowState, pat }
      },
      render() {
        return h('div')
      },
    })
    const wrapper = mount(Comp)
    const vm = wrapper.vm as unknown as { mallowState: DollState; pat: () => boolean }
    return { wrapper, vm, isStreaming, thinkingVisible, streamHasVisibleOutput }
  }

  it('pat() 挂上 petted 覆盖，1.5 秒后回落到 idle', async () => {
    const { wrapper, vm } = mountChatState()
    expect(vm.mallowState).toBe('idle')
    expect(vm.pat()).toBe(true)
    await nextTick()
    expect(vm.mallowState).toBe('petted')
    vi.advanceTimersByTime(MALLOW_CHAT_PAT_MS - 1)
    await nextTick()
    expect(vm.mallowState).toBe('petted')
    vi.advanceTimersByTime(1)
    await nextTick()
    expect(vm.mallowState).toBe('idle')
    wrapper.unmount()
  })

  it('回落目标是信号推导态：流式中摸完头回到 working', async () => {
    const { wrapper, vm, isStreaming } = mountChatState({ streaming: true })
    await nextTick()
    expect(vm.mallowState).toBe('working')
    vm.pat()
    await nextTick()
    expect(vm.mallowState).toBe('petted')
    vi.advanceTimersByTime(MALLOW_CHAT_PAT_MS)
    await nextTick()
    expect(vm.mallowState).toBe('working')
    isStreaming.value = false
    await nextTick()
    wrapper.unmount()
  })

  it('重复摸头重新计时，不把 petted 当成回落目标', async () => {
    const { wrapper, vm } = mountChatState()
    vm.pat()
    await nextTick()
    vi.advanceTimersByTime(1000)
    vm.pat()
    await nextTick()
    vi.advanceTimersByTime(1000)
    await nextTick()
    expect(vm.mallowState).toBe('petted')
    vi.advanceTimersByTime(MALLOW_CHAT_PAT_MS - 1000)
    await nextTick()
    expect(vm.mallowState).toBe('idle')
    wrapper.unmount()
  })

  it('摸头覆盖不破坏 done 闪现：到期回到 done，走完闪现才回 idle', async () => {
    const { wrapper, vm, isStreaming, streamHasVisibleOutput } = mountChatState()
    isStreaming.value = true
    streamHasVisibleOutput.value = true
    await nextTick()
    isStreaming.value = false
    await nextTick()
    expect(vm.mallowState).toBe('done')
    vm.pat()
    await nextTick()
    expect(vm.mallowState).toBe('petted')
    vi.advanceTimersByTime(MALLOW_CHAT_PAT_MS)
    await nextTick()
    expect(vm.mallowState).toBe('done')
    vi.advanceTimersByTime(MALLOW_DONE_FLASH_MS - MALLOW_CHAT_PAT_MS)
    await nextTick()
    expect(vm.mallowState).toBe('idle')
    wrapper.unmount()
  })

  it('卸载清掉 pat 计时，不留野指针', async () => {
    const { wrapper, vm } = mountChatState()
    vm.pat()
    await nextTick()
    expect(vm.mallowState).toBe('petted')
    wrapper.unmount()
    vi.advanceTimersByTime(MALLOW_CHAT_PAT_MS + 1000)
    // 已卸载：推进时钟不再抛错（本断言只保证计时器已清、无异常）。
    expect(vi.getTimerCount()).toBe(0)
  })
})
