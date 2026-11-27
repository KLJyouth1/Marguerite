// @vitest-environment happy-dom
// 队列面板「下一个执行」标识 + 拖拽调序（鼠标 HTML5 drag + 键盘 Space/↑↓/Esc）冒烟。
// 真值来源：后端 queue.list 按调度序（priority→created_at_ms→id）返回，与 next_pending 同键；
// 前端据此把渲染序第一个 queued 项标为「下一个执行」，重排后提交 queue.reorder 并回读真值。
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

// 按真实调度序给出：q1(p5)、q2(p5)、q3(p5) 同档，FIFO 得 q1→q2→q3；
// 另有 running / paused 各一，验证「下一个执行」只看 queued、非 queued 不参与拖拽。
function makeItems(): QueueItem[] {
  return [
    { id: 'q1', title: '任务一', goal: 'g1', mode: 'safe', session: 's1', status: 'queued', priority: 5, created_at_ms: 1, updated_at_ms: 1, error: null },
    { id: 'q2', title: '任务二', goal: 'g2', mode: 'safe', session: 's1', status: 'queued', priority: 5, created_at_ms: 2, updated_at_ms: 2, error: null },
    { id: 'q3', title: '任务三', goal: 'g3', mode: 'safe', session: 's1', status: 'queued', priority: 5, created_at_ms: 3, updated_at_ms: 3, error: null },
    { id: 'r1', title: '运行中', goal: '', mode: 'safe', session: 's1', status: 'running', priority: 9, created_at_ms: 4, updated_at_ms: 4, error: null },
    { id: 'p1', title: '已暂停', goal: '', mode: 'safe', session: 's1', status: 'paused', priority: 7, created_at_ms: 5, updated_at_ms: 5, error: null },
  ]
}

const mounted: App[] = []

async function settle(times = 14) {
  for (let i = 0; i < times; i++) await Promise.resolve()
}

function makeDataTransfer() {
  const store = new Map<string, string>()
  return {
    effectAllowed: 'move',
    dropEffect: 'move',
    setData: (k: string, v: string) => void store.set(k, v),
    getData: (k: string) => store.get(k) ?? '',
  } as unknown as DataTransfer
}

async function mountPanel(
  implementation?: (method: string, params?: Record<string, unknown>) => Promise<unknown>,
) {
  vi.resetModules()
  document.body.innerHTML = ''
  let listed = makeItems()
  const call = vi.fn(implementation ?? (async (method: string, params?: Record<string, unknown>) => {
    if (method === 'queue.list') return { items: listed }
    if (method === 'queue.reorder') {
      const ordered = params?.ordered_ids as string[]
      // 后端按 ordered_ids 重编 priority，使 list 渲染序 == 新调度序（模拟持久化后的真值）。
      const byId = new Map(listed.map(i => [i.id, i]))
      const requeued = ordered.map(id => byId.get(id)!)
      const rest = listed.filter(i => i.status !== 'queued')
      listed = [...requeued, ...rest]
      return { ok: true, items: listed, persisted: true }
    }
    if (method === 'queue.move' || method === 'queue.start' || method === 'queue.pause' ||
        method === 'queue.resume' || method === 'queue.cancel' || method === 'queue.enqueue') {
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

function rows(el: HTMLElement) {
  return Array.from(el.querySelectorAll('tbody tr'))
}

describe('队列面板：下一个执行标识 + 拖拽调序', () => {
  it('第一个 queued 项标为「下一个执行」，running/paused 不标', async () => {
    const { el } = await mountPanel()
    const badges = Array.from(el.querySelectorAll('.queue-status--next'))
    expect(badges).toHaveLength(1)
    // 徽章与 q1（第一个 queued）同行
    const firstRow = rows(el).find(r => r.textContent?.includes('任务一'))!
    expect(firstRow.querySelector('.queue-status--next')).toBeTruthy()
    expect(firstRow.classList.contains('queue-row--next')).toBe(true)
    // running / paused 行不带 next 标识
    expect(rows(el).find(r => r.textContent?.includes('运行中'))!.querySelector('.queue-status--next')).toBeNull()
    expect(rows(el).find(r => r.textContent?.includes('已暂停'))!.querySelector('.queue-status--next')).toBeNull()
  })

  it('鼠标拖拽 q3 到 q1 后提交 queue.reorder，回读真值且「下一个执行」移到 q3', async () => {
    const { el, call } = await mountPanel()
    const dt = makeDataTransfer()
    const rowOf = (title: string) => rows(el).find(r => r.textContent?.includes(title))!
    const q3 = rowOf('任务三')
    const q1 = rowOf('任务一')

    // dragstart(q3) → dragover(q1) → drop(q1) → dragend
    q3.dispatchEvent(new DragEvent('dragstart', { bubbles: true, dataTransfer: dt }))
    await settle()
    q1.dispatchEvent(new DragEvent('dragover', { bubbles: true, cancelable: true, dataTransfer: dt }))
    await settle()
    // 落点提示：q1 行被高亮为 drop-target，q3 行为 drag-source
    expect(q1.classList.contains('queue-row--drop-target')).toBe(true)
    expect(q3.classList.contains('queue-row--drag-source')).toBe(true)
    q1.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt }))
    q3.dispatchEvent(new DragEvent('dragend', { bubbles: true }))
    await settle()

    // 一次提交完整有序 id 列表（q3 提到最前）
    const reorderCalls = call.mock.calls.filter(([m]) => m === 'queue.reorder')
    expect(reorderCalls).toHaveLength(1)
    expect(reorderCalls[0]![1]).toEqual({ ordered_ids: ['q3', 'q1', 'q2'] })

    // 提交后回读真值：刷新调用了 queue.list
    expect(call.mock.calls.filter(([m]) => m === 'queue.list').length).toBeGreaterThanOrEqual(2)
    // 真值驱动：「下一个执行」现在标在 q3
    const nextRow = rows(el).find(r => r.querySelector('.queue-status--next'))!
    expect(nextRow.textContent).toContain('任务三')
  })

  it('键盘：空格起拖、↑ 移动、空格放下，提交 queue.reorder', async () => {
    const { el, call } = await mountPanel()
    const handleOf = (title: string) =>
      rows(el).find(r => r.textContent?.includes(title))!
        .querySelector<HTMLButtonElement>('.queue-drag-handle')!
    const q2Handle = handleOf('任务二')
    q2Handle.focus()

    // 空格起拖
    q2Handle.dispatchEvent(new KeyboardEvent('keydown', { key: ' ', bubbles: true, cancelable: true }))
    await settle()
    expect(q2Handle.getAttribute('aria-pressed')).toBe('true')

    // ↑ 上移一位（q2 → 队首）
    q2Handle.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true, cancelable: true }))
    await settle()

    // 空格放下并提交
    q2Handle.dispatchEvent(new KeyboardEvent('keydown', { key: ' ', bubbles: true, cancelable: true }))
    await settle()

    const reorderCalls = call.mock.calls.filter(([m]) => m === 'queue.reorder')
    expect(reorderCalls).toHaveLength(1)
    expect(reorderCalls[0]![1]).toEqual({ ordered_ids: ['q2', 'q1', 'q3'] })
    expect(q2Handle.getAttribute('aria-pressed')).toBe('false')
  })

  it('键盘：Esc 取消不提交、aria-pressed 复位', async () => {
    const { el, call } = await mountPanel()
    const handleOf = (title: string) =>
      rows(el).find(r => r.textContent?.includes(title))!
        .querySelector<HTMLButtonElement>('.queue-drag-handle')!
    const q2Handle = handleOf('任务二')

    q2Handle.dispatchEvent(new KeyboardEvent('keydown', { key: ' ', bubbles: true, cancelable: true }))
    await settle()
    q2Handle.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true, cancelable: true }))
    await settle()
    // Esc 取消
    q2Handle.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
    await settle()

    expect(call.mock.calls.filter(([m]) => m === 'queue.reorder')).toHaveLength(0)
    expect(q2Handle.getAttribute('aria-pressed')).toBe('false')
    // 「下一个执行」仍在 q1
    const nextRow = rows(el).find(r => r.querySelector('.queue-status--next'))!
    expect(nextRow.textContent).toContain('任务一')
  })

  it('非 queued 行不可拖拽（draggable=false）', async () => {
    const { el } = await mountPanel()
    const running = rows(el).find(r => r.textContent?.includes('运行中'))!
    const paused = rows(el).find(r => r.textContent?.includes('已暂停'))!
    expect(running.getAttribute('draggable')).toBe('false')
    expect(paused.getAttribute('draggable')).toBe('false')
    // queued 行可拖拽
    const queued = rows(el).find(r => r.textContent?.includes('任务一'))!
    expect(queued.getAttribute('draggable')).toBe('true')
  })

  it('重排持久化：刷新（再次 queue.list）后顺序不丢，「下一个执行」跟着真值走', async () => {
    const { el } = await mountPanel()
    const dt = makeDataTransfer()
    const rowOf = (title: string) => rows(el).find(r => r.textContent?.includes(title))!
    // 把 q3 拖到队首
    rowOf('任务三').dispatchEvent(new DragEvent('dragstart', { bubbles: true, dataTransfer: dt }))
    await settle()
    rowOf('任务一').dispatchEvent(new DragEvent('dragover', { bubbles: true, cancelable: true, dataTransfer: dt }))
    await settle()
    rowOf('任务一').dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt }))
    rowOf('任务三').dispatchEvent(new DragEvent('dragend', { bubbles: true }))
    await settle()

    // 点「刷新」重新拉真值（模拟刷新页面后的回读）
    const refreshBtn = Array.from(el.querySelectorAll<HTMLButtonElement>('button'))
      .find(b => b.textContent?.trim() === 'Refresh')!
    refreshBtn.click()
    await settle()

    // 顺序保持 q3 在前，「下一个执行」仍是 q3（证明不是仅本地数组变了）
    const nextRow = rows(el).find(r => r.querySelector('.queue-status--next'))!
    expect(nextRow.textContent).toContain('任务三')
    const queuedOrder = rows(el)
      .filter(r => ['任务一', '任务二', '任务三'].some(t => r.textContent?.includes(t)))
      .map(r => r.textContent)
    expect(queuedOrder[0]).toContain('任务三')
  })
})
