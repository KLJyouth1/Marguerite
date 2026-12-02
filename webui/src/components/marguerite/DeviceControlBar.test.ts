// @vitest-environment happy-dom
/**
 * DeviceControlBar.test.ts — 设备控制条：未接线诚实态、控制权交接、
 * 审批卡入口（允许一次只发事件，不在前端写成已批准）。
 *
 * DollCompanion 用轻量 stub 代替；真实娃娃在仓库的 DollCompanion.vue 里。
 *
 * Run: `npm run test:unit -- DeviceControlBar`（独立 harness，见 review/harness）。
 */
import { beforeEach, describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import i18n from '@/i18n'
import zhHans from '@/locales/zh-Hans.json'
import DeviceControlBar from './DeviceControlBar.vue'
import type { DeviceAction } from '../../composables/useDeviceControl'

const DollStub = {
  name: 'DollCompanion',
  props: ['state', 'mode', 'size'],
  template: `<div data-testid="doll-stub" :data-state="state" :data-mode="mode" />`,
}

function mountBar(props: Record<string, unknown> = {}) {
  return mount(DeviceControlBar, {
    props: { scopeLabel: '当前项目 · 微信开发者工具', ...props },
    global: { plugins: [i18n], stubs: { DollCompanion: DollStub } },
  })
}

/** 经 defineExpose 拿到组件内的 device 实例（宿主批复审批时就这么调）。 */
function deviceOf(wrapper: ReturnType<typeof mountBar>) {
  return (
    wrapper.vm as unknown as {
      device: {
        requestApproval: (action: DeviceAction) => { id: string }
        pendingApprovals: { value: { id: string }[] }
      }
    }
  ).device
}

const DELETE_FILE: DeviceAction = {
  kind: 'file-delete',
  target: 'C:/proj/old.txt',
  label: '删除旧文件',
}

beforeEach(() => {
  i18n.global.setLocaleMessage('zh-Hans', zhHans)
  i18n.global.locale.value = 'zh-Hans'
})

describe('DeviceControlBar — 未接线时的诚实状态', () => {
  it('默认 backendWired=false：显示未接线说明，开始控制禁用，无控制条', () => {
    const wrapper = mountBar()
    expect(wrapper.find('[data-testid="device-not-wired"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="device-not-wired"]').text()).toContain('未接线')
    expect(wrapper.find('[data-testid="device-start"]').attributes('disabled')).toBeDefined()
    expect(wrapper.find('[data-testid="device-banner"]').text()).toBe('未在控制桌面')
    expect(wrapper.find('[data-testid="device-strip"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="device-scope"]').text()).toContain('微信开发者工具')
  })

  it('未接线时没有待审批，显示空态文案', () => {
    const wrapper = mountBar()
    expect(wrapper.find('.device-bar__approvals-empty').exists()).toBe(true)
    expect(wrapper.find('.device-bar__approvals-empty').text()).toContain('没有待审批')
  })
})

describe('DeviceControlBar — 控制权交接（backendWired=true）', () => {
  it('开始控制 → 横幅变正在控制，娃娃变 working，出现接管与停止', async () => {
    const wrapper = mountBar({ backendWired: true })
    await wrapper.find('[data-testid="device-start"]').trigger('click')
    expect(wrapper.find('[data-testid="device-banner"]').text()).toBe('Mallow 正在控制桌面')
    expect(wrapper.find('[data-testid="device-doll"]').attributes('data-state')).toBe('working')
    expect(wrapper.find('[data-testid="device-strip"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="device-takeover"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="device-stop"]').exists()).toBe(true)
    expect(wrapper.emitted('control-changed')?.[0][0]).toEqual({ state: 'running', event: 'start' })
  })

  it('接管 → 用户控制；交还 → 回到 running；停止 → idle 并发 stop-device-action', async () => {
    const wrapper = mountBar({ backendWired: true })
    await wrapper.find('[data-testid="device-start"]').trigger('click')
    await wrapper.find('[data-testid="device-takeover"]').trigger('click')
    expect(wrapper.find('[data-testid="device-banner"]').text()).toContain('你正在控制桌面')
    expect(wrapper.find('[data-testid="device-hand-back"]').exists()).toBe(true)
    await wrapper.find('[data-testid="device-hand-back"]').trigger('click')
    expect(wrapper.find('[data-testid="device-banner"]').text()).toBe('Mallow 正在控制桌面')
    await wrapper.find('[data-testid="device-stop"]').trigger('click')
    expect(wrapper.find('[data-testid="device-banner"]').text()).toBe('未在控制桌面')
    expect(wrapper.find('[data-testid="device-strip"]').exists()).toBe(false)
    expect(wrapper.emitted('stop-device-action')).toBeDefined()
  })

  it('顶部提示条的接管按钮同样能接管', async () => {
    const wrapper = mountBar({ backendWired: true })
    await wrapper.find('[data-testid="device-start"]').trigger('click')
    await wrapper.find('[data-testid="device-takeover-strip"]').trigger('click')
    expect(wrapper.find('[data-testid="device-banner"]').text()).toContain('你正在控制桌面')
  })

  it('暂停 → 继续回到 running', async () => {
    const wrapper = mountBar({ backendWired: true })
    await wrapper.find('[data-testid="device-start"]').trigger('click')
    await wrapper.find('[data-testid="device-pause"]').trigger('click')
    expect(wrapper.find('[data-testid="device-banner"]').text()).toContain('已暂停')
    await wrapper.find('[data-testid="device-resume"]').trigger('click')
    expect(wrapper.find('[data-testid="device-banner"]').text()).toBe('Mallow 正在控制桌面')
  })
})

describe('DeviceControlBar — 审批卡入口', () => {
  it('待批请求出现后，点“允许一次”只发事件，不在前端写成已批准', async () => {
    const wrapper = mountBar({ backendWired: true })
    const device = deviceOf(wrapper)
    const req = device.requestApproval(DELETE_FILE)
    await wrapper.vm.$nextTick()
    expect(wrapper.find(`[data-testid="device-approval-${req.id}"]`).exists()).toBe(true)
    expect(wrapper.find(`[data-testid="device-approval-${req.id}"]`).text()).toContain('本地不可逆')
    await wrapper.find(`[data-testid="device-approve-${req.id}"]`).trigger('click')
    expect(wrapper.emitted('approval-decided')?.[0][0]).toEqual({ requestId: req.id, approved: true })
    // 前端没把审批写成已批准：待批列表里它还在（等后端 approval_decide 的事实）
    expect(device.pendingApprovals.value.length).toBe(1)
  })

  it('点“拒绝”发出拒绝事件，并把请求移出待批列表', async () => {
    const wrapper = mountBar({ backendWired: true })
    const device = deviceOf(wrapper)
    const req = device.requestApproval(DELETE_FILE)
    await wrapper.vm.$nextTick()
    await wrapper.find(`[data-testid="device-deny-${req.id}"]`).trigger('click')
    expect(wrapper.emitted('approval-decided')?.[0][0]).toEqual({ requestId: req.id, approved: false })
    expect(device.pendingApprovals.value.length).toBe(0)
  })
})
