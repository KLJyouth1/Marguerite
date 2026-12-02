// @vitest-environment happy-dom
/**
 * AuditLedger.test.ts — 审计台账渲染：汇总、筛选、截图存证、回放只看不重做。
 *
 * Run: `npm run test:unit -- AuditLedger`（独立 harness，见 review/harness）。
 */
import { beforeEach, describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import i18n from '@/i18n'
import zhHans from '@/locales/zh-Hans.json'
import AuditLedger from './AuditLedger.vue'
import type { DeviceAuditEntry } from '../../composables/useDeviceAudit'

const ENTRIES: DeviceAuditEntry[] = [
  {
    id: 'e1',
    at: '2026-11-30T10:00:00.000Z',
    action: { kind: 'mouse-click', target: '微信开发者工具', label: '点击运行按钮', x: 100, y: 200 },
    tier: 'L1',
    result: 'done',
    source: 'agent',
    approvalId: null,
    screenshotBefore: '/data/before-1.png',
    screenshotAfter: '/data/after-1.png',
    detail: '已点击：100,200',
  },
  {
    id: 'e2',
    at: '2026-11-30T10:05:00.000Z',
    action: { kind: 'file-delete', target: 'C:/proj/old.txt', label: '删除旧文件' },
    tier: 'L2',
    result: 'denied',
    source: 'agent',
    approvalId: null,
    screenshotBefore: null,
    screenshotAfter: null,
    detail: '用户拒绝：删文件风险高',
  },
  {
    id: 'e3',
    at: '2026-11-30T10:10:00.000Z',
    action: { kind: 'window-list', target: '全部窗口', label: '列出窗口' },
    tier: 'L0',
    result: 'not-executed',
    source: 'agent',
    approvalId: null,
    screenshotBefore: null,
    screenshotAfter: null,
    detail: '设备控制未接线，无法执行',
  },
]

function mountLedger(props: Record<string, unknown> = {}) {
  return mount(AuditLedger, {
    props: { entries: ENTRIES, ...props },
    global: { plugins: [i18n] },
  })
}

beforeEach(() => {
  i18n.global.setLocaleMessage('zh-Hans', zhHans)
  i18n.global.locale.value = 'zh-Hans'
})

describe('AuditLedger — 汇总与渲染', () => {
  it('汇总只数已记入的条目', () => {
    const wrapper = mountLedger()
    expect(wrapper.find('[data-testid="audit-summary"]').text()).toContain('共 3 条')
    expect(wrapper.find('[data-testid="audit-summary"]').text()).toContain('已完成 1')
    expect(wrapper.find('[data-testid="audit-summary"]').text()).toContain('已拒绝 1')
    expect(wrapper.find('[data-testid="audit-summary"]').text()).toContain('未执行 1')
  })

  it('条目按 props 渲染结果与分级；L2 无审批写“无审批记录”', () => {
    const wrapper = mountLedger()
    expect(wrapper.find('[data-testid="audit-result-e1"]').text()).toBe('已完成')
    expect(wrapper.find('[data-testid="audit-result-e2"]').text()).toBe('已拒绝')
    expect(wrapper.find('[data-testid="audit-result-e3"]').text()).toBe('未执行')
    expect(wrapper.find('[data-testid="audit-entry-e2"]').text()).toContain('无（此条未记为已完成）')
    expect(wrapper.find('[data-testid="audit-entry-e2"]').attributes('data-tier')).toBe('L2')
  })

  it('有截图的条目展示图片；无截图的写“无截图存证”，不拿占位图冒充', () => {
    const wrapper = mountLedger()
    expect(wrapper.find('[data-testid="audit-entry-e1"]').find('img').exists()).toBe(true)
    expect(wrapper.find('[data-testid="audit-entry-e2"]').find('img').exists()).toBe(false)
    expect(wrapper.find('[data-testid="audit-entry-e2"]').text()).toContain('无截图存证')
    expect(wrapper.find('[data-testid="audit-entry-e3"]').text()).toContain('无截图存证')
  })

  it('没有条目时显示空态，不渲染列表', () => {
    const wrapper = mountLedger({ entries: [] })
    expect(wrapper.find('.audit-ledger__empty').exists()).toBe(true)
    expect(wrapper.find('.audit-ledger__empty').text()).toContain('还没有操作记录')
    expect(wrapper.find('[data-testid="audit-summary"]').text()).toContain('共 0 条')
  })
})

describe('AuditLedger — 筛选', () => {
  it('按分级筛选只留该档', async () => {
    const wrapper = mountLedger()
    await wrapper.find('[data-testid="audit-filter-tier"]').setValue('L2')
    expect(wrapper.find('[data-testid="audit-entry-e2"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="audit-entry-e1"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="audit-entry-e3"]').exists()).toBe(false)
  })

  it('按结果筛选只留该结果', async () => {
    const wrapper = mountLedger()
    await wrapper.find('[data-testid="audit-filter-result"]').setValue('done')
    expect(wrapper.find('[data-testid="audit-entry-e1"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="audit-entry-e2"]').exists()).toBe(false)
  })
})

describe('AuditLedger — 回放只看不重做', () => {
  it('点回放发出 replay-entry 事件并打开回放视图，视图里写明不重做', async () => {
    const wrapper = mountLedger()
    await wrapper.find('[data-testid="audit-replay-e1"]').trigger('click')
    const emitted = wrapper.emitted('replay-entry')
    expect(emitted).toBeDefined()
    expect(emitted?.[0][0]).toMatchObject({ id: 'e1', title: '点击运行按钮' })
    expect(wrapper.find('[data-testid="audit-replay-view"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="audit-replay-view"]').text()).toContain('不会重新执行该操作')
    await wrapper.find('[data-testid="audit-replay-close"]').trigger('click')
    expect(wrapper.find('[data-testid="audit-replay-view"]').exists()).toBe(false)
  })

  it('无截图条目的回放视图写“无截图存证”', async () => {
    const wrapper = mountLedger()
    await wrapper.find('[data-testid="audit-replay-e2"]').trigger('click')
    expect(wrapper.find('[data-testid="audit-replay-view"]').text()).toContain('无截图存证')
  })

  it('点清空只发 clear-ledger 事件，不自己删数据', async () => {
    const wrapper = mountLedger()
    await wrapper.find('[data-testid="audit-clear"]').trigger('click')
    expect(wrapper.emitted('clear-ledger')).toBeDefined()
    expect(wrapper.find('[data-testid="audit-entry-e1"]').exists()).toBe(true)
  })
})
