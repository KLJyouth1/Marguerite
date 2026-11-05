// @vitest-environment happy-dom
// 停靠区内容槽：把真实任务流投影成 queue / terminal / logs 三种切面。
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import i18n from '@/i18n'
import DockTaskFeed, { type DockFeedTask } from './DockTaskFeed.vue'

const apps: App[] = []

function mountFeed(tasks: DockFeedTask[], mode: 'terminal' | 'logs' | 'queue') {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(DockTaskFeed, { tasks, mode })
  app.use(i18n)
  app.mount(el)
  apps.push(app)
  return el
}

const TASKS: DockFeedTask[] = [
  { id: 't1', title: 'run_command', status: 'running', input: 'npm test', tools: ['run_command'] },
  { id: 't2', kind: 'thinking', title: 'Thinking', status: 'done', output: '先读 package.json' },
  { id: 't3', title: 'web_search', status: 'error', detail: 'NET_ERROR', duration: '8.4s', tools: ['web_search'] },
]

beforeEach(() => {
  i18n.global.locale.value = 'en'
  document.body.innerHTML = ''
})

afterEach(() => {
  while (apps.length) apps.pop()?.unmount()
  document.body.innerHTML = ''
  i18n.global.locale.value = 'en'
})

describe('DockTaskFeed', () => {
  it('queue 渲染全部真实任务与状态', async () => {
    const el = mountFeed(TASKS, 'queue')
    await nextTick()
    const rows = el.querySelectorAll('.dock-feed__row')
    expect(rows).toHaveLength(3)
    expect(el.textContent).toContain('run_command')
    expect(el.textContent).toContain('Running')
    expect(el.textContent).toContain('8.4s')
    expect(el.querySelector('[data-status="error"]')).toBeTruthy()
  })

  it('terminal 只保留带命令/工具的条目', async () => {
    const el = mountFeed(TASKS, 'terminal')
    await nextTick()
    const rows = Array.from(el.querySelectorAll('.dock-feed__row'))
    expect(rows).toHaveLength(2)
    expect(rows[0]?.textContent).toContain('run_command')
    expect(rows[1]?.textContent).toContain('web_search')
    expect(el.textContent).not.toContain('Thinking')
  })

  it('logs 只保留有 detail/output 的条目', async () => {
    const el = mountFeed(TASKS, 'logs')
    await nextTick()
    const rows = Array.from(el.querySelectorAll('.dock-feed__row'))
    expect(rows).toHaveLength(2)
    expect(el.textContent).toContain('先读 package.json')
    expect(el.textContent).toContain('NET_ERROR')
  })

  it('空数据时按标签给出诚实空态', async () => {
    const terminal = mountFeed([], 'terminal')
    await nextTick()
    expect(terminal.querySelector('[data-testid="dock-feed-empty"]')?.textContent)
      .toContain('No commands')

    const logs = mountFeed([], 'logs')
    await nextTick()
    expect(logs.querySelector('[data-testid="dock-feed-empty"]')?.textContent)
      .toContain('No log lines')

    const queue = mountFeed([], 'queue')
    await nextTick()
    expect(queue.querySelector('[data-testid="dock-feed-empty"]')?.textContent)
      .toContain('No background activity')
  })
})
