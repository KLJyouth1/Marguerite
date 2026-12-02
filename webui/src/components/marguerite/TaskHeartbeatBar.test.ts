// @vitest-environment happy-dom
/**
 * TaskHeartbeatBar.test.ts — 预定任务、Heartbeat、今日列表。
 *
 * 心跳节流用注入的 nowMs 做确定性断言（不依赖真实时钟）。
 *
 * Run: `npm run test:unit -- TaskHeartbeatBar`（独立 harness，见 review/harness）。
 */
import { beforeEach, describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import i18n from '@/i18n'
import zhHans from '@/locales/zh-Hans.json'
import TaskHeartbeatBar from './TaskHeartbeatBar.vue'

const NOW = Date.parse('2026-11-30T12:00:00+08:00')

function mountBar(props: Record<string, unknown> = {}) {
  return mount(TaskHeartbeatBar, {
    props: {
      nowMs: NOW,
      scheduledTasks: [
        { id: 's1', title: '智能功能导览', scheduledAt: '2026-11-30T11:45:00+08:00', status: 'scheduled' },
        { id: 's2', title: '夜间备份检查', scheduledAt: '2026-11-30T23:00:00+08:00', status: 'running' },
      ],
      heartbeat: {
        intervalMinutes: 30,
        lastRunAt: '2026-11-30T11:20:00+08:00',
        enabled: true,
      },
      todayTasks: [
        { id: 'd1', title: '重构官网、APP 和桌面端', detail: '核对 Marguerite 仓库提交记录', time: '20:23', done: false },
        { id: 'd2', title: '升级 MySQL 和可视化部署', time: '20:20', done: true },
      ],
      ...props,
    },
    global: { plugins: [i18n] },
  })
}

beforeEach(() => {
  i18n.global.setLocaleMessage('zh-Hans', zhHans)
  i18n.global.locale.value = 'zh-Hans'
})

describe('TaskHeartbeatBar — 渲染', () => {
  it('预定任务计数与状态如实渲染', () => {
    const wrapper = mountBar()
    expect(wrapper.find('[data-testid="heartbeat-scheduled-count"]').text()).toBe('2 项')
    expect(wrapper.find('[data-testid="heartbeat-scheduled-s1"]').text()).toContain('已预定')
    expect(wrapper.find('[data-testid="heartbeat-scheduled-s2"]').text()).toContain('进行中')
  })

  it('Heartbeat 显示间隔、上次运行与下次运行', () => {
    const wrapper = mountBar()
    expect(wrapper.find('[data-testid="heartbeat-interval"]').text()).toContain('每 30 分钟')
    // 组件按进程本地时区显示；测试进程的时区并不固定（可能不是 +08:00），
    // 期望值必须由同一输入按同一规则推出，不能写死“11:20”。
    const lastRunLocal = new Date('2026-11-30T11:20:00+08:00')
    const expectedLastRun = `${lastRunLocal.getMonth() + 1}月${lastRunLocal.getDate()}日 ${String(lastRunLocal.getHours()).padStart(2, '0')}:${String(lastRunLocal.getMinutes()).padStart(2, '0')}`
    expect(wrapper.find('[data-testid="heartbeat-last-run"]').text()).toContain(expectedLastRun)
    // 上次 11:20 + 30 分钟 = 11:50，已过期（now 12:00）→ 即将运行
    expect(wrapper.find('[data-testid="heartbeat-next-run"]').text()).toContain('即将运行')
  })

  it('从未运行过的心跳写“尚未运行过”，下次写“待首次运行”', () => {
    const wrapper = mountBar({
      heartbeat: { intervalMinutes: 30, lastRunAt: null, enabled: true },
    })
    expect(wrapper.find('[data-testid="heartbeat-last-run"]').text()).toContain('尚未运行过')
    expect(wrapper.find('[data-testid="heartbeat-next-run"]').text()).toContain('待首次运行')
  })

  it('今日任务计数与完成态如实渲染', () => {
    const wrapper = mountBar()
    expect(wrapper.find('[data-testid="heartbeat-today-count"]').text()).toBe('1 / 2 已完成')
    expect(wrapper.find('[data-testid="heartbeat-today-d1"]').attributes('data-today-done')).toBe('false')
    expect(wrapper.find('[data-testid="heartbeat-today-d2"]').attributes('data-today-done')).toBe('true')
  })

  it('空态：三栏都显示“没有/还没有”', () => {
    const wrapper = mountBar({ scheduledTasks: [], todayTasks: [] })
    expect(wrapper.text()).toContain('没有预定任务')
    expect(wrapper.text()).toContain('今天还没有任务')
  })
})

describe('TaskHeartbeatBar — 心跳节流', () => {
  it('未到间隔时“立即运行心跳”禁用且不发事件', async () => {
    const wrapper = mountBar({
      heartbeat: {
        intervalMinutes: 30,
        lastRunAt: '2026-11-30T11:50:00+08:00', // 距 now 仅 10 分钟
        enabled: true,
      },
    })
    const btn = wrapper.find('[data-testid="heartbeat-fire-now"]')
    expect(btn.attributes('disabled')).toBeDefined()
    expect(wrapper.find('[data-testid="heartbeat-next-run"]').text()).toContain('约 20 分钟后')
    await btn.trigger('click')
    expect(wrapper.emitted('heartbeat-now')).toBeUndefined()
  })

  it('已满间隔时“立即运行心跳”可用并发出事件', async () => {
    const wrapper = mountBar({
      heartbeat: {
        intervalMinutes: 30,
        lastRunAt: '2026-11-30T11:20:00+08:00', // 距 now 40 分钟
        enabled: true,
      },
    })
    const btn = wrapper.find('[data-testid="heartbeat-fire-now"]')
    expect(btn.attributes('disabled')).toBeUndefined()
    await btn.trigger('click')
    expect(wrapper.emitted('heartbeat-now')?.length).toBe(1)
  })

  it('心跳暂停时显示已暂停，立即运行禁用', () => {
    const wrapper = mountBar({
      heartbeat: { intervalMinutes: 30, lastRunAt: '2026-11-30T11:20:00+08:00', enabled: false },
    })
    expect(wrapper.find('[data-testid="heartbeat-interval"]').text()).toContain('已暂停')
    expect(wrapper.find('[data-testid="heartbeat-next-run"]').text()).toContain('已暂停')
    expect(wrapper.find('[data-testid="heartbeat-fire-now"]').attributes('disabled')).toBeDefined()
  })
})

describe('TaskHeartbeatBar — 事件', () => {
  it('立即运行某预定任务、切换心跳、切换今日任务都发出对应事件', async () => {
    const wrapper = mountBar()
    await wrapper.find('[data-testid="heartbeat-run-now-s1"]').trigger('click')
    expect(wrapper.emitted('run-task-now')).toEqual([['s1']])
    await wrapper.find('[data-testid="heartbeat-toggle"]').trigger('click')
    expect(wrapper.emitted('toggle-heartbeat')?.length).toBe(1)
    await wrapper.find('[data-testid="heartbeat-today-toggle-d1"]').trigger('click')
    expect(wrapper.emitted('toggle-today-task')).toEqual([['d1']])
  })

  it('进行中的预定任务“立即运行”禁用', () => {
    const wrapper = mountBar()
    expect(
      wrapper.find('[data-testid="heartbeat-run-now-s2"]').attributes('disabled'),
    ).toBeDefined()
  })
})
