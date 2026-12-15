// @vitest-environment happy-dom
// MallowPetWindow.test.ts — Mallow 桌宠窗口组件自检。
//
// 用真实 DollCompanion.vue 挂载（不 stub 娃娃：本任务的要点就是复用它）。
// 覆盖：无事件待机、真实事件映射、未知事件忽略、单击开聊天、右键菜单
// （零换装项 / 勿扰 / 隐藏 / 恢复）、状态视频零控件、JS 兜底拖拽与贴边、勿扰静止。
//
// Run: `npm run test -- MallowPetWindow`（独立 harness，见 review/harness）。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import i18n from '@/i18n'
import MallowPetWindow from './MallowPetWindow.vue'
import DollCompanion from './DollCompanion.vue'
import type { MallowPetAgentEvent } from '../../composables/useMallowPet'

function mountPet(props: Record<string, unknown> = {}) {
  return mount(MallowPetWindow, {
    props: { ...props },
    attachTo: document.body,
    global: { plugins: [i18n] },
  })
}

/** 冲刷微任务：换源走的是 nextTick + Promise，断言前必须放行。 */
async function flushTicks(): Promise<void> {
  for (let i = 0; i < 8; i += 1) await Promise.resolve()
}

describe('MallowPetWindow — 渲染与真实事件映射', () => {
  beforeEach(() => {
    window.localStorage.clear()
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
    document.body.innerHTML = ''
  })

  it('默认待机：复用真实 DollCompanion，state=idle、mode=home', () => {
    const wrapper = mountPet()
    const doll = wrapper.findComponent(DollCompanion)
    expect(doll.exists()).toBe(true)
    expect(doll.props('state')).toBe('idle')
    expect(doll.props('mode')).toBe('home')
    expect(doll.props('size')).toBe(120)
    expect(wrapper.find('[data-testid="mallow-pet-status"]').text()).toBe('Mallow：待机')
    expect(wrapper.find('[data-testid="mallow-pet-window"]').attributes('data-state')).toBe('idle')
  })

  it('桌宠以状态视频为主形象：显式传 video，按真实状态渲染对应片', async () => {
    vi.setSystemTime(new Date('2026-06-01T14:00:00'))
    const wrapper = mountPet()
    expect(wrapper.findComponent(DollCompanion).props('video')).toBe(true)
    expect(wrapper.findAll('video').length).toBe(2)
    await wrapper.setProps({ agentEvent: { type: 'agent-working' } as MallowPetAgentEvent })
    await flushTicks()
    const active = wrapper.findAll('video').find((v) => v.classes().includes('is-active'))
    expect(active?.attributes('src')).toBe('assets/mallow/states-v3/working-w.mp4')
  })

  it('深夜提醒与成长徽章各只渲染一次（重复块已去重）', async () => {
    vi.setSystemTime(new Date('2026-06-01T23:30:00'))
    const wrapper = mountPet()
    await wrapper.vm.$nextTick()
    await flushTicks()
    expect(wrapper.findAll('[data-testid="mallow-pet-rest-reminder"]')).toHaveLength(1)
    expect(wrapper.findAll('[data-testid="mallow-pet-growth"]')).toHaveLength(1)
  })

  it('agentEvent prop 喂真实事件：thinking/working/done/error 都映射到娃娃', async () => {
    const wrapper = mountPet()
    const doll = () => wrapper.findComponent(DollCompanion)
    await wrapper.setProps({ agentEvent: { type: 'agent-thinking' } as MallowPetAgentEvent })
    expect(doll().props('state')).toBe('thinking')
    await wrapper.setProps({ agentEvent: { type: 'agent-working' } as MallowPetAgentEvent })
    expect(doll().props('state')).toBe('working')
    await wrapper.setProps({ agentEvent: { type: 'agent-error', message: '网关超时' } as MallowPetAgentEvent })
    expect(doll().props('state')).toBe('error')
    expect(wrapper.find('[data-testid="mallow-pet-error-hint"]').exists()).toBe(true)
    await wrapper.setProps({ agentEvent: { type: 'agent-done' } as MallowPetAgentEvent })
    expect(doll().props('state')).toBe('done')
    vi.advanceTimersByTime(4000)
    await wrapper.vm.$nextTick()
    expect(doll().props('state')).toBe('idle')
  })

  it('未知事件不改变娃娃：仍是待机', async () => {
    // 2026-11-30 Mallow 升级：把假时钟钉在下午 14:00——早上打开桌宠会打招呼
    // （greeting 2 秒），那是预期行为，不是未知事件的影响；钉住时间才能只测未知事件。
    vi.setSystemTime(new Date('2026-06-01T14:00:00'))
    const wrapper = mountPet()
    await wrapper.setProps({ agentEvent: { type: 'agent-teleported' } as unknown as MallowPetAgentEvent })
    expect(wrapper.findComponent(DollCompanion).props('state')).toBe('idle')
  })

  it('mode prop 变化跟随换装：video 戴琥珀贝雷帽（DollCompanion 的 mode=video）', async () => {
    const wrapper = mountPet({ mode: 'office' })
    expect(wrapper.findComponent(DollCompanion).props('mode')).toBe('office')
    await wrapper.setProps({ mode: 'video' })
    expect(wrapper.findComponent(DollCompanion).props('mode')).toBe('video')
    expect(wrapper.find('[data-testid="mallow-pet-window"]').attributes('data-mode')).toBe('video')
  })

  it('单击娃娃发出 open-chat，并摸摸头（petted 1.5 秒后回落）', async () => {
    // 2026-11-30 Mallow 升级：点击娃娃在打开聊天的同时摸摸头（petted 1.5 秒），
    // 不是“不改状态”——旧断言已按新行为更新。
    // 2026-12-02：钉住白天时钟——深夜 23–5 点打开桌宠会进入 dozing（预期行为），
    // petted 回落后落到 dozing 而非 idle；不钉时间则本用例每晚 23 点后必红。
    vi.setSystemTime(new Date('2026-06-01T14:00:00'))
    const wrapper = mountPet()
    await wrapper.find('[data-testid="mallow-pet-drag"]').trigger('click')
    expect(wrapper.emitted('open-chat')).toHaveLength(1)
    expect(wrapper.findComponent(DollCompanion).props('state')).toBe('petted')
    vi.advanceTimersByTime(1500)
    await wrapper.vm.$nextTick()
    expect(wrapper.findComponent(DollCompanion).props('state')).toBe('idle')
  })
})

describe('MallowPetWindow — 右键菜单', () => {
  beforeEach(() => {
    window.localStorage.clear()
  })
  afterEach(() => {
    document.body.innerHTML = ''
  })

  async function openMenu() {
    const wrapper = mountPet()
    await wrapper.find('[data-testid="mallow-pet-window"]').trigger('contextmenu')
    expect(wrapper.find('[data-testid="mallow-pet-menu"]').exists()).toBe(true)
    return wrapper
  }

  it('菜单里没有任何换装 / 切态项：状态视频没有 mode 变体，不留可点却无响应的控件', async () => {
    const wrapper = await openMenu()
    expect(wrapper.findAll('[data-testid^="mallow-pet-menu-mode-"]')).toHaveLength(0)
    expect(wrapper.emitted('mode-change')).toBeUndefined()
    // 菜单只剩真实有效的动作：开聊天 / 勿扰 / 隐藏（error 态才多一条“知道了”）。
    expect(
      wrapper.findAll('[data-testid="mallow-pet-menu"] button').map((b) => b.attributes('data-testid')),
    ).toEqual(['mallow-pet-menu-open-chat', 'mallow-pet-menu-dnd', 'mallow-pet-menu-hide'])
  })

  it('桌宠零播放控件：<video> 无 controls，娃娃内部没有任何 button', () => {
    const wrapper = mountPet()
    const videos = wrapper.findAll('video')
    expect(videos.length).toBe(2)
    for (const video of videos) {
      expect(video.attributes('controls')).toBeUndefined()
    }
    expect(wrapper.findAll('[data-testid="mallow-pet-doll"] button')).toHaveLength(0)
  })

  it('勿扰开关：开后真实事件也不改变娃娃，状态文字带“勿扰中”', async () => {
    const wrapper = await openMenu()
    await wrapper.find('[data-testid="mallow-pet-menu-dnd"]').trigger('click')
    expect(wrapper.emitted('dnd-change')).toEqual([[true]])
    expect(wrapper.find('[data-testid="mallow-pet-window"]').attributes('data-dnd')).toBe('true')
    await wrapper.setProps({ agentEvent: { type: 'agent-working' } as MallowPetAgentEvent })
    expect(wrapper.findComponent(DollCompanion).props('state')).toBe('idle')
    expect(wrapper.find('[data-testid="mallow-pet-status"]').text()).toContain('勿扰中')
  })

  it('隐藏：发出 hide，窗口消失；调暴露的 restorePet 恢复并发出 restore', async () => {
    const wrapper = await openMenu()
    await wrapper.find('[data-testid="mallow-pet-menu-hide"]').trigger('click')
    expect(wrapper.emitted('hide')).toHaveLength(1)
    expect(wrapper.find('[data-testid="mallow-pet-window"]').exists()).toBe(false)
    const vm = wrapper.vm as unknown as { restorePet: () => void }
    vm.restorePet()
    await wrapper.vm.$nextTick()
    expect(wrapper.find('[data-testid="mallow-pet-window"]').exists()).toBe(true)
    expect(wrapper.emitted('restore')).toHaveLength(1)
  })

  it('error 时菜单有“知道了”：点后娃娃回待机', async () => {
    const wrapper = mountPet({ agentEvent: { type: 'agent-error' } as MallowPetAgentEvent })
    await wrapper.vm.$nextTick()
    expect(wrapper.findComponent(DollCompanion).props('state')).toBe('error')
    await wrapper.find('[data-testid="mallow-pet-window"]').trigger('contextmenu')
    await wrapper.find('[data-testid="mallow-pet-menu-clear-error"]').trigger('click')
    expect(wrapper.findComponent(DollCompanion).props('state')).toBe('idle')
  })

  it('Esc 关闭菜单', async () => {
    const wrapper = await openMenu()
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await wrapper.vm.$nextTick()
    expect(wrapper.find('[data-testid="mallow-pet-menu"]').exists()).toBe(false)
  })
})

describe('MallowPetWindow — JS 兜底拖拽（无 Tauri 时）', () => {
  beforeEach(() => {
    window.localStorage.clear()
  })
  afterEach(() => {
    document.body.innerHTML = ''
  })

  it('mousedown + mousemove + mouseup 移动窗口位置，松手后写偏好', async () => {
    const wrapper = mountPet()
    const win = wrapper.find('[data-testid="mallow-pet-window"]')
    const before = (win.element as HTMLElement).style.left
    const drag = wrapper.find('[data-testid="mallow-pet-drag"]')
    await drag.trigger('mousedown', { button: 0, clientX: 100, clientY: 100 })
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: 300, clientY: 250 }))
    window.dispatchEvent(new MouseEvent('mouseup'))
    await wrapper.vm.$nextTick()
    const after = (wrapper.find('[data-testid="mallow-pet-window"]').element as HTMLElement).style.left
    expect(after).not.toBe(before)
    expect(after).not.toBe('')
  })

  it('拖到右边缘松手会吸边（left 等于视口宽 - 窗口宽）', async () => {
    const wrapper = mountPet()
    const drag = wrapper.find('[data-testid="mallow-pet-drag"]')
    await drag.trigger('mousedown', { button: 0, clientX: 100, clientY: 100 })
    // jsdom 视口默认 1024×768：窗口宽 168，右边缘 left 应为 856。
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: 1024 - 168 + 5, clientY: 200 }))
    window.dispatchEvent(new MouseEvent('mouseup'))
    await wrapper.vm.$nextTick()
    const left = (wrapper.find('[data-testid="mallow-pet-window"]').element as HTMLElement).style.left
    expect(left).toBe('856px')
  })

  it('右键 mousedown 不开始拖拽', async () => {
    const wrapper = mountPet()
    const before = (wrapper.find('[data-testid="mallow-pet-window"]').element as HTMLElement).style.left
    const drag = wrapper.find('[data-testid="mallow-pet-drag"]')
    await drag.trigger('mousedown', { button: 2, clientX: 100, clientY: 100 })
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: 500, clientY: 500 }))
    window.dispatchEvent(new MouseEvent('mouseup'))
    await wrapper.vm.$nextTick()
    const after = (wrapper.find('[data-testid="mallow-pet-window"]').element as HTMLElement).style.left
    expect(after).toBe(before)
  })
})
