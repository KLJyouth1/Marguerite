// @vitest-environment happy-dom
//
// MallowPetView.test.ts — Mallow 桌宠窗口宿主（路由 /mallow-pet）自检。
//
// 用真实 MallowPetWindow + DollCompanion 挂载（不 stub 娃娃）。
// 覆盖：渲染出娃娃、单击开聊天调 mallow_pet_open_chat、菜单隐藏调
// mallow_pet_hide、窗口重新可见时把娃娃的 Vue 显隐同步回来、
// 网关真实事件驱动娃娃状态、不在桌面壳里时不抛错。
//
// 网关连接用假事件源替身：桌宠窗口是独立 webview，宿主的职责就是「订阅真实事件并
// 喂给娃娃」，翻译逻辑本身由 useMallowPetAgentFeed.test.ts 覆盖。
//
// Run: `npm run test -- MallowPetView`（独立 harness，见 review/harness）。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import i18n from '@/i18n'
import MallowPetView from './MallowPetView.vue'
import DollCompanion from '../components/marguerite/DollCompanion.vue'

const rpcMock = vi.hoisted(() => {
  const handlers = new Map<string, Set<(payload: unknown) => void>>()
  return {
    handlers,
    useRpcStore: () => ({
      on: (event: string, handler: (payload: unknown) => void) => {
        if (!handlers.has(event)) handlers.set(event, new Set())
        handlers.get(event)!.add(handler)
        return () => {
          handlers.get(event)?.delete(handler)
        }
      },
    }),
  }
})

vi.mock('@/stores/rpc', () => ({ useRpcStore: rpcMock.useRpcStore }))

const invokeMock = vi.fn(async () => undefined)

function setDesktopBridge(): void {
  ;(window as unknown as { MargueriteDesktop?: unknown }).MargueriteDesktop = {
    invoke: invokeMock,
  }
}

function mountView() {
  return mount(MallowPetView, { attachTo: document.body, global: { plugins: [i18n] } })
}

/** 模拟网关推来一帧真实事件；未被订阅的事件直接判红（防止「以为接了其实没接」）。 */
function emitRpc(event: string, payload: unknown): void {
  const set = rpcMock.handlers.get(event)
  if (!set || set.size === 0) throw new Error(`事件未被订阅：${event}`)
  for (const handler of [...set]) handler(payload)
}

async function flush(): Promise<void> {
  for (let i = 0; i < 4; i += 1) await Promise.resolve()
  await new Promise((done) => setTimeout(done, 0))
}

describe('MallowPetView — 渲染与宿主接线', () => {
  beforeEach(() => {
    window.localStorage.clear()
    invokeMock.mockClear()
    rpcMock.handlers.clear()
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

  it('网关真实事件驱动娃娃状态：state_change(thinking) → thinking；turn_end(error) → error', async () => {
    const wrapper = mountView()
    emitRpc('session.event.state_change', { to_state: 'thinking', session_key: 's1' })
    await flush()
    expect(wrapper.findComponent(DollCompanion).props('state')).toBe('thinking')

    emitRpc('sessions.changed', {
      occasion: 'turn_end',
      run_status: 'error',
      terminal_message: '网关超时',
    })
    await flush()
    expect(wrapper.findComponent(DollCompanion).props('state')).toBe('error')
  })

  it('未知的 to_state 不驱动娃娃（不发明状态）', async () => {
    const wrapper = mountView()
    await flush()
    // 初始状态随时段变化（深夜 23–5 点为 dozing），断言“事件前后不变”而不是写死 idle。
    const before = wrapper.findComponent(DollCompanion).props('state')
    emitRpc('session.event.state_change', { to_state: 'teleporting' })
    await flush()
    expect(wrapper.findComponent(DollCompanion).props('state')).toBe(before)
  })

  it('卸载后退订：事件源不再有监听', () => {
    const wrapper = mountView()
    expect(rpcMock.handlers.get('session.event.state_change')?.size).toBe(1)
    wrapper.unmount()
    expect(rpcMock.handlers.get('session.event.state_change')?.size ?? 0).toBe(0)
    expect(rpcMock.handlers.get('sessions.changed')?.size ?? 0).toBe(0)
  })

  it('不在桌面壳里时不抛错（浏览器预览：娃娃照常渲染，命令静默跳过）', async () => {
    delete (window as unknown as { MargueriteDesktop?: unknown }).MargueriteDesktop
    const wrapper = mountView()
    expect(wrapper.find('[data-testid="mallow-pet-window"]').exists()).toBe(true)
    await wrapper.find('[data-testid="mallow-pet-drag"]').trigger('click')
    expect(invokeMock).not.toHaveBeenCalled()
  })
})
