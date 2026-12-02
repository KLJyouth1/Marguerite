// @vitest-environment happy-dom
// MallowPetWindow.test.ts — Mallow 升级第 4 路（桌宠与聊天页集成）。
//
// 覆盖：摸摸头切态与回落 + recordPat、拖动 squash 类与拖后 click 抑制、
// 早上打招呼只在 6–10 点、深夜提醒只在 23–5 点（只显示一次）、
// 养成接线（recordVisit / 真实 agent-done 记 recordTaskDone / 最新装扮 / 徽章）。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import { mount } from '@vue/test-utils'
import i18n from '@/i18n'
import MallowPetWindow from './MallowPetWindow.vue'
import { MALLOW_GROWTH_STORAGE_KEY } from '../../composables/useMallowGrowth'
import { MALLOW_PET_PAT_MS } from '../../composables/useMallowPet'

const GROWTH_KEY = MALLOW_GROWTH_STORAGE_KEY

interface StoredGrowth {
  affection: number
  pats: number
  tasksDone: number
  streakDays: number
  lastActiveDay: string
  unlockedOutfits: string[]
}

function readGrowth(): StoredGrowth | null {
  const raw = window.localStorage.getItem(GROWTH_KEY)
  return raw ? (JSON.parse(raw) as StoredGrowth) : null
}

function seedGrowth(partial: Partial<StoredGrowth>): void {
  window.localStorage.setItem(
    GROWTH_KEY,
    JSON.stringify({
      affection: 0,
      pats: 0,
      tasksDone: 0,
      streakDays: 0,
      lastActiveDay: '',
      unlockedOutfits: [],
      ...partial,
    }),
  )
}

function mountPet(props: Record<string, unknown> = {}) {
  const wrapper = mount(MallowPetWindow, { props, attachTo: document.body, global: { plugins: [i18n] } })
  const windowEl = () => wrapper.find('[data-testid="mallow-pet-window"]')
  const doll = () => wrapper.find('[data-testid="mallow-pet-drag"]')
  const state = () => windowEl().attributes('data-state')
  return { wrapper, windowEl, doll, state }
}

describe('MallowPetWindow（摸摸头 / 拖动 / 问候 / 深夜提醒 / 养成）', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    window.localStorage.clear()
  })

  afterEach(() => {
    vi.useRealTimers()
    document.body.innerHTML = ''
  })

  it('点娃娃：petted 1.5 秒后回落，养成记一次摸摸，仍打开聊天', async () => {
    vi.setSystemTime(new Date(2026, 10, 30, 14, 0, 0))
    const { wrapper, doll, state } = mountPet()
    await nextTick()
    expect(state()).toBe('idle')
    await doll().trigger('click')
    await nextTick()
    expect(state()).toBe('petted')
    expect(readGrowth()?.pats).toBe(1)
    expect(wrapper.emitted('open-chat')?.length).toBe(1)
    vi.advanceTimersByTime(MALLOW_PET_PAT_MS)
    await nextTick()
    expect(state()).toBe('idle')
    wrapper.unmount()
  })

  it('拖动时娃娃 squash，松开回弹；拖出距离后的 click 不算摸头', async () => {
    vi.setSystemTime(new Date(2026, 10, 30, 14, 0, 0))
    const { wrapper, windowEl, doll, state } = mountPet()
    await nextTick()
    await doll().trigger('mousedown', { button: 0, clientX: 100, clientY: 100 })
    await nextTick()
    expect(windowEl().classes()).toContain('pet-window--dragging')
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: 200, clientY: 200 }))
    window.dispatchEvent(new MouseEvent('mouseup'))
    await nextTick()
    expect(windowEl().classes()).not.toContain('pet-window--dragging')
    // 拖出一段距离后的 click：不摸头、不开聊天。
    await doll().trigger('click')
    await nextTick()
    expect(state()).toBe('idle')
    expect(wrapper.emitted('open-chat')).toBeUndefined()
    expect(readGrowth()?.pats).toBe(0)
    // 下一次正常点击恢复摸头。
    await doll().trigger('click')
    await nextTick()
    expect(state()).toBe('petted')
    expect(wrapper.emitted('open-chat')?.length).toBe(1)
    wrapper.unmount()
  })

  it('小幅移动（≤4px）不算拖动，点击仍是摸头', async () => {
    vi.setSystemTime(new Date(2026, 10, 30, 14, 0, 0))
    const { wrapper, doll, state } = mountPet()
    await nextTick()
    await doll().trigger('mousedown', { button: 0, clientX: 100, clientY: 100 })
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: 102, clientY: 101 }))
    window.dispatchEvent(new MouseEvent('mouseup'))
    await nextTick()
    await doll().trigger('click')
    await nextTick()
    expect(state()).toBe('petted')
    expect(wrapper.emitted('open-chat')?.length).toBe(1)
    wrapper.unmount()
  })

  it('早上 6–10 点打开：先 greeting 2 秒再回落', async () => {
    vi.setSystemTime(new Date(2026, 10, 30, 8, 0, 0))
    const { wrapper, state } = mountPet()
    await nextTick()
    expect(state()).toBe('greeting')
    vi.advanceTimersByTime(2000)
    await nextTick()
    expect(state()).toBe('idle')
    wrapper.unmount()
  })

  it('早上 10 点仍打招呼，11 点不再打招呼', async () => {
    vi.setSystemTime(new Date(2026, 10, 30, 10, 0, 0))
    const first = mountPet()
    await nextTick()
    expect(first.state()).toBe('greeting')
    first.wrapper.unmount()

    vi.setSystemTime(new Date(2026, 10, 30, 11, 0, 0))
    const second = mountPet()
    await nextTick()
    expect(second.state()).toBe('idle')
    second.wrapper.unmount()
  })

  it('深夜 23 点半打开：dozing + 一句克制提醒，点“知道了”后不再显示', async () => {
    vi.setSystemTime(new Date(2026, 10, 30, 23, 30, 0))
    const { wrapper, state } = mountPet()
    await nextTick()
    expect(state()).toBe('dozing')
    const reminder = wrapper.find('[data-testid="mallow-pet-rest-reminder"]')
    expect(reminder.exists()).toBe(true)
    expect(reminder.text()).toContain('夜深了，早点休息')
    // 提醒是粘性 dozing 的附带文案：等再久也不会自己变回 idle。
    vi.advanceTimersByTime(60_000)
    await nextTick()
    expect(state()).toBe('dozing')
    await wrapper.find('[data-testid="mallow-pet-rest-reminder-dismiss"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="mallow-pet-rest-reminder"]').exists()).toBe(false)
    expect(state()).toBe('dozing')
    wrapper.unmount()
  })

  it('深夜 5 点仍提醒，6 点不再提醒', async () => {
    vi.setSystemTime(new Date(2026, 10, 30, 5, 0, 0))
    const first = mountPet()
    await nextTick()
    expect(first.state()).toBe('dozing')
    expect(first.wrapper.find('[data-testid="mallow-pet-rest-reminder"]').exists()).toBe(true)
    first.wrapper.unmount()

    vi.setSystemTime(new Date(2026, 10, 30, 6, 0, 0))
    const second = mountPet()
    await nextTick()
    // 6 点是早上打招呼时段，不是深夜。
    expect(second.state()).toBe('greeting')
    expect(second.wrapper.find('[data-testid="mallow-pet-rest-reminder"]').exists()).toBe(false)
    second.wrapper.unmount()
  })

  it('下午打开：既不打招呼也不提醒', async () => {
    vi.setSystemTime(new Date(2026, 10, 30, 14, 0, 0))
    const { wrapper, state } = mountPet()
    await nextTick()
    expect(state()).toBe('idle')
    expect(wrapper.find('[data-testid="mallow-pet-rest-reminder"]').exists()).toBe(false)
    wrapper.unmount()
  })

  it('养成接线：打开记一次访问；真实 agent-done 记任务完成', async () => {
    vi.setSystemTime(new Date(2026, 10, 30, 14, 0, 0))
    const { wrapper, state } = mountPet({ agentEvent: { type: 'agent-done' } })
    await nextTick()
    expect(state()).toBe('done')
    const afterMount = readGrowth()
    expect(afterMount?.lastActiveDay).toBe('2026-11-30')
    expect(afterMount?.streakDays).toBe(1)
    expect(afterMount?.tasksDone).toBe(1)
    // 再来一个真实 agent-done：再记一次。
    await wrapper.setProps({ agentEvent: { type: 'agent-done' } })
    await nextTick()
    expect(readGrowth()?.tasksDone).toBe(2)
    wrapper.unmount()
  })

  it('养成接线：当前解锁的最新一件装扮传给娃娃，角落有成长徽章', async () => {
    vi.setSystemTime(new Date(2026, 10, 30, 14, 0, 0))
    // 摸 10 次解锁雏菊冠、完成 20 个任务解锁金丝带：最新一件是金丝带。
    seedGrowth({ pats: 10, tasksDone: 20 })
    const { wrapper } = mountPet()
    await nextTick()
    expect(wrapper.find('[data-testid="mallow-pet-doll"]').attributes('data-outfit')).toBe(
      'golden-ribbon',
    )
    const badge = wrapper.find('[data-testid="mallow-pet-growth"] .growth-badge')
    expect(badge.exists()).toBe(true)
    expect(badge.attributes('data-stage')).toBe('seed')
    wrapper.unmount()
  })

  it('养成接线：一件都没解锁时不传 outfit', async () => {
    vi.setSystemTime(new Date(2026, 10, 30, 14, 0, 0))
    const { wrapper } = mountPet()
    await nextTick()
    expect(wrapper.find('[data-testid="mallow-pet-doll"]').attributes('data-outfit')).toBe('')
    wrapper.unmount()
  })
})
