// @vitest-environment happy-dom
/**
 * BrowserControlPanel.test.ts — 代理侧栏 + 控制权交接 + 任务卡片。
 *
 * DollCompanion 用轻量 stub 代替（重依赖 stub 是任务书要求；真实娃娃
 * 在仓库的 DollCompanion.vue 里，harness 不重复测它）。
 *
 * Run: `npm run test:unit -- BrowserControlPanel`（独立 harness，见 review/harness）。
 */
import { beforeEach, describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import i18n from '@/i18n'
import zhHans from '@/locales/zh-Hans.json'
import BrowserControlPanel from './BrowserControlPanel.vue'
import type { AgentTaskItem } from '../../composables/useAgentControl'

const DollStub = {
  name: 'DollCompanion',
  props: ['state', 'mode', 'size'],
  template: `<div data-testid="doll-stub" :data-state="state" :data-mode="mode" />`,
}

const TASKS: AgentTaskItem[] = [
  { id: 't1', title: '把指定 JSON 内容填入文件', detail: 'github.com 上的文件编辑器', status: 'queued' },
  { id: 't2', title: '核对 PR 状态', status: 'not-wired', progress: null },
  { id: 't3', title: '已完成的旧任务', status: 'done' },
]

function mountPanel(props: Record<string, unknown> = {}) {
  return mount(BrowserControlPanel, {
    props: { tasks: TASKS, ...props },
    global: { plugins: [i18n], stubs: { DollCompanion: DollStub } },
  })
}

beforeEach(() => {
  i18n.global.setLocaleMessage('zh-Hans', zhHans)
  i18n.global.locale.value = 'zh-Hans'
})

describe('BrowserControlPanel — 未接线时的诚实状态', () => {
  it('默认 backendWired=false：显示未接线说明，开始控制禁用', () => {
    const wrapper = mountPanel()
    expect(wrapper.find('[data-testid="control-not-wired"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="control-not-wired"]').text()).toContain('未接线')
    const start = wrapper.find('[data-testid="control-start"]')
    expect(start.attributes('disabled')).toBeDefined()
    expect(wrapper.find('[data-testid="control-banner"]').text()).toBe('未在控制浏览器')
    // 未接线时没有任何“正在控制”的断言
    expect(wrapper.find('[data-testid="control-strip"]').exists()).toBe(false)
  })

  it('未接线时“打开标签页”禁用，不发出 open-tab 事件', async () => {
    const wrapper = mountPanel()
    const openBtn = wrapper.find('[data-testid="control-open-tab-t1"]')
    expect(openBtn.attributes('disabled')).toBeDefined()
    await openBtn.trigger('click')
    expect(wrapper.emitted('open-tab')).toBeUndefined()
  })

  it('任务卡片按 props 渲染状态：not-wired 标“未接线”，done 标“已完成”', () => {
    const wrapper = mountPanel()
    expect(wrapper.find('[data-testid="control-task-status-t2"]').text()).toBe('未接线')
    expect(wrapper.find('[data-testid="control-task-status-t3"]').text()).toBe('已完成')
    expect(wrapper.find('[data-testid="control-task-status-t1"]').text()).toBe('排队中')
  })

  it('没有任务时显示空态，不渲染任务列表', () => {
    const wrapper = mountPanel({ tasks: [] })
    expect(wrapper.find('.agent-panel__tasks-empty').exists()).toBe(true)
  })
})

describe('BrowserControlPanel — 控制权交接（backendWired=true）', () => {
  it('开始控制 → 横幅变“正在控制”，娃娃变 working，出现接管与停止', async () => {
    const wrapper = mountPanel({ backendWired: true })
    await wrapper.find('[data-testid="control-start"]').trigger('click')
    expect(wrapper.find('[data-testid="control-banner"]').text()).toBe('Mallow 正在控制浏览器')
    expect(wrapper.find('[data-testid="control-doll"]').attributes('data-state')).toBe('working')
    expect(wrapper.find('[data-testid="control-strip"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="control-takeover"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="control-stop"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="control-active-task"]').text()).toContain('把指定 JSON 内容填入文件')
  })

  it('接管 → 横幅变“你正在控制”，娃娃变 listening；交还 → 回到 running', async () => {
    const wrapper = mountPanel({ backendWired: true })
    await wrapper.find('[data-testid="control-start"]').trigger('click')
    await wrapper.find('[data-testid="control-takeover"]').trigger('click')
    expect(wrapper.find('[data-testid="control-banner"]').text()).toContain('你正在控制浏览器')
    expect(wrapper.find('[data-testid="control-doll"]').attributes('data-state')).toBe('listening')
    // 用户控制时不再显示“接管”，显示“交还给 Mallow”
    expect(wrapper.find('[data-testid="control-takeover"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="control-hand-back"]').exists()).toBe(true)

    await wrapper.find('[data-testid="control-hand-back"]').trigger('click')
    expect(wrapper.find('[data-testid="control-banner"]').text()).toBe('Mallow 正在控制浏览器')
    expect(wrapper.find('[data-testid="control-doll"]').attributes('data-state')).toBe('working')
  })

  it('顶部提示条的“接管控制”同样立即生效', async () => {
    const wrapper = mountPanel({ backendWired: true })
    await wrapper.find('[data-testid="control-start"]').trigger('click')
    await wrapper.find('[data-testid="control-takeover-strip"]').trigger('click')
    expect(wrapper.find('[data-testid="control-banner"]').text()).toContain('你正在控制浏览器')
  })

  it('停止任务 → 回到 idle，横幅与提示条消失，当前任务清空', async () => {
    const wrapper = mountPanel({ backendWired: true })
    await wrapper.find('[data-testid="control-start"]').trigger('click')
    await wrapper.find('[data-testid="control-stop"]').trigger('click')
    expect(wrapper.find('[data-testid="control-banner"]').text()).toBe('未在控制浏览器')
    expect(wrapper.find('[data-testid="control-strip"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="control-active-task"]').exists()).toBe(false)
  })

  it('暂停 → 横幅“已暂停”，继续 → 回到 running', async () => {
    const wrapper = mountPanel({ backendWired: true })
    await wrapper.find('[data-testid="control-start"]').trigger('click')
    await wrapper.find('[data-testid="control-pause"]').trigger('click')
    expect(wrapper.find('[data-testid="control-banner"]').text()).toContain('已暂停')
    await wrapper.find('[data-testid="control-resume"]').trigger('click')
    expect(wrapper.find('[data-testid="control-banner"]').text()).toBe('Mallow 正在控制浏览器')
  })

  it('每次控制权变化都发出 control-changed 事件（宿主借此通知后端）', async () => {
    const wrapper = mountPanel({ backendWired: true })
    await wrapper.find('[data-testid="control-start"]').trigger('click')
    await wrapper.find('[data-testid="control-takeover"]').trigger('click')
    await wrapper.find('[data-testid="control-stop"]').trigger('click')
    const emitted = wrapper.emitted('control-changed') ?? []
    expect(emitted.map((e) => (e[0] as { event: string }).event)).toEqual([
      'start',
      'take-control',
      'stop',
    ])
    expect((emitted[2][0] as { state: string }).state).toBe('idle')
  })

  it('接线后“打开标签页”发出 open-tab 事件', async () => {
    const wrapper = mountPanel({ backendWired: true })
    await wrapper.find('[data-testid="control-open-tab-t1"]').trigger('click')
    expect(wrapper.emitted('open-tab')).toEqual([['t1']])
  })
})
