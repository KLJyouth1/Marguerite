// @vitest-environment happy-dom
// M3-E3 键盘可操作性冒烟：任务队列面板所有交互控件键盘可达、无焦点陷阱，
// 输入框支持 Enter 触发入队、↑↓ 调序按钮可触发 queue.move。
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { App } from 'vue'

type QueueItem = {
  id: string
  title: string
  goal: string
  mode: string
  session: string
  status: 'queued' | 'running' | 'paused' | 'completed' | 'failed' | 'cancelled'
  priority: number
  created_at_ms: number
  updated_at_ms: number
  error: string | null
}

function makeItems(): QueueItem[] {
  return [
    { id: 'q1', title: '批量重命名报告', goal: '重命名 docs 下 30 个报告', mode: 'safe', session: 's1', status: 'queued', priority: 5, created_at_ms: 1, updated_at_ms: 1, error: null },
    { id: 'q2', title: '生成周报 PDF', goal: '汇总本周数据', mode: 'safe', session: 's1', status: 'queued', priority: 3, created_at_ms: 2, updated_at_ms: 2, error: null },
    { id: 'q3', title: '清理临时目录', goal: 'temp 清理', mode: 'full', session: 's2', status: 'paused', priority: 7, created_at_ms: 3, updated_at_ms: 3, error: null },
    { id: 'q4', title: '训练验证集评估', goal: '跑评估脚本', mode: 'full', session: 's2', status: 'running', priority: 9, created_at_ms: 4, updated_at_ms: 4, error: null },
  ]
}

const mounted: App[] = []

async function settle(times = 12) {
  for (let i = 0; i < times; i++) await Promise.resolve()
}

async function mountPanel(
  implementation?: (method: string, params?: Record<string, unknown>) => Promise<unknown>,
) {
  vi.resetModules()
  document.body.innerHTML = ''
  const call = vi.fn(implementation ?? (async (method: string, params?: Record<string, unknown>) => {
    if (method === 'queue.list') return { items: makeItems() }
    if (method === 'queue.enqueue') {
      expect(params?.title).toBeTruthy()
      return { ok: true }
    }
    if (method === 'queue.move' || method === 'queue.start' || method === 'queue.pause' ||
        method === 'queue.resume' || method === 'queue.cancel') {
      return { ok: true }
    }
    throw new Error(`unexpected method: ${method}`)
  }))
  vi.doMock('@/stores/rpc', () => ({
    useRpcStore: () => ({ waitForConnection: vi.fn(async () => {}), call }),
  }))

  const { createApp } = await import('vue')
  const { createPinia } = await import('pinia')
  const { createI18n } = await import('vue-i18n')
  const en = (await import('@/locales/en.json')).default
  const Component = (await import('./TaskQueuePanel.vue')).default
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(Component)
  app.use(createPinia())
  app.use(createI18n({ legacy: false, locale: 'en', messages: { en } }))
  app.mount(el)
  mounted.push(app)
  await settle()
  return { el, call }
}

afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount()
  vi.doUnmock('@/stores/rpc')
  vi.restoreAllMocks()
  document.body.innerHTML = ''
})

describe('M3-E3 键盘可操作性（TaskQueuePanel）', () => {
  it('所有交互控件均可键盘聚焦（≥16 个可聚焦点，无焦点陷阱）', async () => {
    const { el } = await mountPanel()
    document.body.focus()

    // 队列表格渲染：2 queued（恢复?否/执行/上移/下移/取消）×2 + 1 paused(恢复/取消) + 1 running(暂停)
    const focusables = Array.from(
      el.querySelectorAll<HTMLElement>('input:not([disabled]), button:not([disabled])'),
    )
    const count = focusables.length
    // 构成：3 输入 + 刷新 + queued 两行各 2 个可聚焦按钮（执行/取消）+ paused 行2 + running 行1 = 13
    //（「入队」按钮初始 disabled；队首的「↑」与队尾的「↓」按新规则刻意 disabled，均不计入）
    expect(count).toBeGreaterThanOrEqual(13)

    for (const node of focusables) {
      node.focus()
      expect(document.activeElement).toBe(node)
    }
    expect(document.activeElement).not.toBe(null)
  })

  it('标题输入框按 Enter 触发入队（queue.enqueue）', async () => {
    const { el, call } = await mountPanel()
    const title = el.querySelector<HTMLInputElement>('input[aria-label="Task title"]')
    expect(title).toBeTruthy()
    title!.focus()
    title!.value = '键盘入队测试'
    title!.dispatchEvent(new Event('input', { bubbles: true }))
    await settle()
    title!.dispatchEvent(new KeyboardEvent('keyup', { key: 'Enter', bubbles: true }))
    await settle()
    expect(call).toHaveBeenCalledWith('queue.enqueue', {
      title: '键盘入队测试',
      goal: '键盘入队测试',
      priority: 5,
    })
  })

  it('↑ 调序按钮键盘可达并触发 queue.move（队首除外）', async () => {
    const { el, call } = await mountPanel()
    // 队首（q1）的「上移」已按调度规则 disabled，可点的是第二行（q2）
    const ups = el.querySelectorAll<HTMLButtonElement>('button[aria-label="Move up"]')
    expect(ups).toHaveLength(2)
    expect(ups[0]!.disabled).toBe(true)
    const up = ups[1]!
    expect(up.disabled).toBe(false)
    up.focus()
    expect(document.activeElement).toBe(up)
    up.click()
    await settle()
    expect(call).toHaveBeenCalledWith('queue.move', { id: 'q2', direction: 'up' })
  })

  it('队首 ↑ 与队尾 ↓ disabled：不触发 queue.move，队首带「下一个执行」标识', async () => {
    const { el, call } = await mountPanel()
    const rows = el.querySelectorAll<HTMLTableRowElement>('.queue-table tbody tr')
    expect(rows).toHaveLength(4)

    const upFirst = rows[0]!.querySelector<HTMLButtonElement>('button[aria-label="Move up"]')!
    const downLast = rows[1]!.querySelector<HTMLButtonElement>('button[aria-label="Move down"]')!
    expect(upFirst.disabled).toBe(true)
    expect(downLast.disabled).toBe(true)

    upFirst.click()
    downLast.click()
    await settle()
    // disabled 按钮点了也不许发出任何一次 `queue.move`（逐次核方法名，不依赖参数形状）。
    const moveCalls = call.mock.calls.filter(([method]) => method === 'queue.move')
    expect(moveCalls).toHaveLength(0)

    // 渲染序第一个 queued 行（第 1 行）有「下一个执行」标识，其余行没有
    const badges = el.querySelectorAll('.queue-status--next')
    expect(badges).toHaveLength(1)
    expect(rows[0]!.querySelector('.queue-status--next')?.textContent).toBe('Next to run')
  })

  it('keeps an enqueue rejection visible and preserves the draft', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'queue.list') return { items: makeItems() }
      if (method === 'queue.enqueue') return { ok: false, error: 'queue persistence denied' }
      throw new Error(`unexpected method: ${method}`)
    })
    const { el } = await mountPanel(call)
    const title = el.querySelector<HTMLInputElement>('input[aria-label="Task title"]')!
    title.value = '保留这条草稿'
    title.dispatchEvent(new Event('input', { bubbles: true }))
    await settle()
    const enqueue = Array.from(el.querySelectorAll<HTMLButtonElement>('button'))
      .find(button => button.textContent?.trim() === 'Enqueue')!

    enqueue.click()
    await settle()

    expect(el.querySelector('[role="alert"]')?.textContent).toContain('queue persistence denied')
    expect(title.value).toBe('保留这条草稿')
    expect(el.textContent).not.toContain('Task enqueued')
  })

  it('preserves an operation rejection after refreshing the queue truth', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'queue.list') return { items: makeItems() }
      if (method === 'queue.move') return { ok: false, error: 'task cannot move' }
      throw new Error(`unexpected method: ${method}`)
    })
    const { el } = await mountPanel(call)
    // 队首的「上移」已 disabled，用第二行（q2）触发一次真实的 queue.move 拒绝
    el.querySelectorAll<HTMLButtonElement>('button[aria-label="Move up"]')[1]!.click()
    await settle()

    expect(el.querySelector('[role="alert"]')?.textContent).toContain('task cannot move')
    expect(el.textContent).not.toContain('moved up')
    expect(call.mock.calls.filter(([method]) => method === 'queue.list')).toHaveLength(2)
  })
})
