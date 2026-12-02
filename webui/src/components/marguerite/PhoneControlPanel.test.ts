// @vitest-environment happy-dom
/**
 * PhoneControlPanel.test.ts — App 端权限通道界面草稿：分级展示、
 * 状态只来自 props、P3 明确不做、授权按钮只发事件不改权限。
 *
 * DollCompanion 用轻量 stub 代替；真实娃娃在仓库的 DollCompanion.vue 里。
 *
 * Run: `npm run test:unit -- PhoneControlPanel`（独立 harness，见 review/harness）。
 */
import { beforeEach, describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import i18n from '@/i18n'
import zhHans from '@/locales/zh-Hans.json'
import PhoneControlPanel from './PhoneControlPanel.vue'
import { capabilityStatusLabel, phoneLevelLabel } from './phoneControl'
import type { PhoneCapability } from './phoneControl'

const DollStub = {
  name: 'DollCompanion',
  props: ['state', 'mode', 'size'],
  template: `<div data-testid="doll-stub" :data-state="state" :data-mode="mode" />`,
}

const CAPABILITIES: PhoneCapability[] = [
  {
    id: 'notify',
    name: '通知提醒',
    description: '任务完成时发一条通知。',
    permission: '通知',
    level: 'P1',
    status: 'not-granted',
  },
  {
    id: 'calendar',
    name: '日历读写',
    description: '把定时任务写进系统日历。',
    permission: '日历',
    level: 'P1',
    status: 'granted',
  },
  {
    id: 'a11y',
    name: '无障碍服务代操作',
    description: '代操作第三方 App 的界面。',
    permission: '无障碍服务',
    level: 'P2',
    status: 'not-granted',
  },
  {
    id: 'spy-other-apps',
    name: '读取其他 App 的私有数据',
    description: '后台读取其他 App 的聊天记录与文件。',
    permission: '无',
    level: 'P3',
    status: 'not-available',
  },
]

function mountPanel(props: Record<string, unknown> = {}) {
  return mount(PhoneControlPanel, {
    props: { capabilities: CAPABILITIES, ...props },
    global: { plugins: [i18n], stubs: { DollCompanion: DollStub } },
  })
}

beforeEach(() => {
  i18n.global.setLocaleMessage('zh-Hans', zhHans)
  i18n.global.locale.value = 'zh-Hans'
})

describe('PhoneControlPanel — 未接线诚实态', () => {
  it('默认 backendWired=false：显示未接线说明，开始控制禁用', () => {
    const wrapper = mountPanel()
    expect(wrapper.find('[data-testid="phone-not-wired"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="phone-not-wired"]').text()).toContain('未接线')
    expect(wrapper.find('[data-testid="phone-start"]').attributes('disabled')).toBeDefined()
  })

  it('没有能力时显示空态', () => {
    const wrapper = mountPanel({ capabilities: [] })
    expect(wrapper.find('.phone-panel__cap-empty').exists()).toBe(true)
  })
})

describe('PhoneControlPanel — 权限通道分级展示', () => {
  it('状态只来自 props：已授予 / 未授予 / 设备不支持各行其是', () => {
    const wrapper = mountPanel()
    expect(wrapper.find('[data-testid="phone-cap-status-notify"]').text()).toBe('未授予')
    expect(wrapper.find('[data-testid="phone-cap-status-calendar"]').text()).toBe('已授予')
    expect(wrapper.find('[data-testid="phone-cap-status-spy-other-apps"]').text()).toBe('设备不支持')
    expect(wrapper.find('[data-testid="phone-cap-notify"]').attributes('data-level')).toBe('P1')
    expect(wrapper.find('[data-testid="phone-cap-a11y"]').attributes('data-level')).toBe('P2')
  })

  it('未授予的 P1/P2 能力有“去系统设置开启”按钮，点了只发事件', async () => {
    const wrapper = mountPanel()
    const grant = wrapper.find('[data-testid="phone-cap-grant-notify"]')
    expect(grant.exists()).toBe(true)
    await grant.trigger('click')
    expect(wrapper.emitted('open-system-settings')?.[0][0]).toBe('notify')
    // 面板不改权限：点了之后状态还是未授予
    expect(wrapper.find('[data-testid="phone-cap-status-notify"]').text()).toBe('未授予')
  })

  it('已授予的能力不显示开启按钮，显示“可在系统设置里随时撤销”', () => {
    const wrapper = mountPanel()
    expect(wrapper.find('[data-testid="phone-cap-grant-calendar"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="phone-cap-calendar"]').text()).toContain('随时撤销')
  })

  it('P3 能力明确写“Marguerite 不做这个”，且没有开启按钮', () => {
    const wrapper = mountPanel()
    const row = wrapper.find('[data-testid="phone-cap-spy-other-apps"]')
    expect(row.text()).toContain('Marguerite 不做这个')
    expect(wrapper.find('[data-testid="phone-cap-grant-spy-other-apps"]').exists()).toBe(false)
  })
})

describe('PhoneControlPanel — 控制权交接', () => {
  it('backendWired=true 时开始控制 → 出现接管与停止；接管后可交还', async () => {
    const wrapper = mountPanel({ backendWired: true })
    await wrapper.find('[data-testid="phone-start"]').trigger('click')
    expect(wrapper.find('[data-testid="phone-strip"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="phone-takeover"]').exists()).toBe(true)
    await wrapper.find('[data-testid="phone-takeover"]').trigger('click')
    expect(wrapper.find('[data-testid="phone-hand-back"]').exists()).toBe(true)
    expect(wrapper.emitted('control-changed')).toBeDefined()
  })
})

describe('phoneLevelLabel / capabilityStatusLabel — 文案齐全', () => {
  it('四级与四态都有文案', () => {
    expect(phoneLevelLabel('P0')).toContain('P0')
    expect(phoneLevelLabel('P1')).toContain('P1')
    expect(phoneLevelLabel('P2')).toContain('P2')
    expect(phoneLevelLabel('P3')).toContain('P3')
    expect(capabilityStatusLabel('granted')).toBe('已授予')
    expect(capabilityStatusLabel('not-granted')).toBe('未授予')
    expect(capabilityStatusLabel('not-available')).toBe('设备不支持')
    expect(capabilityStatusLabel('not-wired')).toBe('未接线')
  })
})
