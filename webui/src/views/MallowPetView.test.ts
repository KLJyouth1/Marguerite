// @vitest-environment happy-dom
//
// MallowPetView.test.ts — Mallow 桌宠窗口宿主（路由 /mallow-pet）自检。
//
// 用真实 MallowPetWindow + DollCompanion 挂载（不 stub 娃娃）。
// 覆盖：渲染出娃娃、单击开聊天调 mallow_pet_open_chat、菜单隐藏调
// mallow_pet_hide、窗口重新可见时把娃娃的 Vue 显隐同步回来、
// 不在桌面壳里时不抛错。
//
// Run: `npm run test -- MallowPetView`（独立 harness，见 review/harness）。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import i18n from '@/i18n'
import MallowPetView from './MallowPetView.vue'
import DollCompanion from '../components/marguerite/DollCompanion.vue'

const invokeMock = vi.fn(async () => undefined)

function setDesktopBridge(): void {
  ;(window as unknown as { MargueriteDesktop?: unknown }).MargueriteDesktop = {
    invoke: invokeMock,
  }
}

function mountView() {
  return mount(MallowPetView, { attachTo: document.body, global: { plugins: [i18n] } })
}

describe('MallowPetView — 渲染与宿主接线', () => {
  beforeEach(() => {
    window.localStorage.clear()
    invokeMock.mockClear()
    setDesktopBridge()
  })

  afterEach(() => {
    delete (window as unknown as { MargueriteDesktop?: unknown }).MargueriteDesktop
    document.body.innerHTML = ''
  })

  it('渲染出真实娃娃：DollCompanion state=idle、mode=home、size=120', () => {
    const wrapper = mountView()
    const doll = wrapper.findComponent(DollCompanion)
    expect(doll.exists()).toBe(true)
    expect(doll.props('state')).toBe('idle')
    expect(doll.props('mode')).toBe('home')
    expect(doll.props('size')).toBe(120)
    expect(wrapper.find('[data-testid="mallow-pet-window"]').exists()).toBe(true)
  })

  it('单击娃娃调 mallow_pet_open_chat，同时摸摸头（state 切到 petted）', async () => {
    const wrapper = mountView()
    await wrapper.find('[data-testid="mallow-pet-drag"]').trigger('click')
    expect(invokeMock).toHaveBeenCalledTimes(1)
    expect(invokeMock).toHaveBeenCalledWith('mallow_pet_open_chat')
    expect(wrapper.findComponent(DollCompanion).props('state')).toBe('petted')
  })

  it('右键菜单“隐藏 Mallow”调 mallow_pet_hide，娃娃随即隐藏', async () => {
    const wrapper = mountView()
    await wrapper.find('[data-testid="mallow-pet-drag"]').trigger('contextmenu')
    await wrapper.find('[data-testid="mallow-pet-menu-hide"]').trigger('click')
    expect(invokeMock).toHaveBeenCalledTimes(1)
    expect(invokeMock).toHaveBeenCalledWith('mallow_pet_hide')
    expect(wrapper.find('[data-testid="mallow-pet-window"]').exists()).toBe(false)
  })

  it('窗口重新可见时把娃娃同步回来（托盘恢复后不是空窗口）', async () => {
    const wrapper = mountView()
    await wrapper.find('[data-testid="mallow-pet-drag"]').trigger('contextmenu')
    await wrapper.find('[data-testid="mallow-pet-menu-hide"]').trigger('click')
    expect(wrapper.find('[data-testid="mallow-pet-window"]').exists()).toBe(false)
    // 原生窗口重新可见：visibilitychange → restorePet
    Object.defineProperty(document, 'visibilityState', { value: 'visible', configurable: true })
    document.dispatchEvent(new Event('visibilitychange'))
    await wrapper.vm.$nextTick()
    expect(wrapper.find('[data-testid="mallow-pet-window"]').exists()).toBe(true)
  })

  it('不在桌面壳里时不抛错（浏览器预览：娃娃照常渲染，命令静默跳过）', async () => {
    delete (window as unknown as { MargueriteDesktop?: unknown }).MargueriteDesktop
    const wrapper = mountView()
    expect(wrapper.find('[data-testid="mallow-pet-window"]').exists()).toBe(true)
    await wrapper.find('[data-testid="mallow-pet-drag"]').trigger('click')
    expect(invokeMock).not.toHaveBeenCalled()
  })
})
