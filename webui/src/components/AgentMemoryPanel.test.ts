// @vitest-environment happy-dom
// Agent 记忆面板：验证「列表 → 详情（含版本历史）→ 任务上下文」这条链真的接到了
// `/api/memory/*`，并且读数按后端返回值渲染（不是前端估算）。
import { createApp, nextTick, type App } from 'vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'

const memoryApi = vi.hoisted(() => ({
  memoryStats: vi.fn(),
  listMemory: vi.fn(),
  searchMemory: vi.fn(),
  getMemory: vi.fn(),
  memoryContext: vi.fn(),
  sweepMemory: vi.fn(),
}))

vi.mock('@/api/agentMemory', async () => {
  const actual = await vi.importActual<typeof import('@/api/agentMemory')>('@/api/agentMemory')
  return { ...actual, ...memoryApi }
})

import AgentMemoryPanel from '@/components/AgentMemoryPanel.vue'

const ITEM = {
  id: 'mem_abc',
  kind: 'decision' as const,
  scope: 'project',
  project: 'Marguerite',
  taskId: 't-1',
  title: '检索接口统一到 /api/search',
  body: '三个入口共用一份索引。',
  contentHash: 'h1',
  version: 2,
  status: 'active',
  supersedes: null,
  confidence: 0.9,
  pinned: true,
  ttlSeconds: null,
  expiresAt: null,
  createdAt: 1_700_000_000,
  updatedAt: 1_700_000_500,
  tags: [],
  provenance: {
    sourceKind: 'session',
    sourceRef: 'sess-42',
    session: 'sess-42',
    turn: '7',
    createdBy: 'agent',
    updatedBy: 'user',
  },
}

let app: App<Element> | null = null
let host: HTMLElement | null = null

async function mount(): Promise<HTMLElement> {
  host = document.createElement('div')
  document.body.appendChild(host)
  app = createApp(AgentMemoryPanel)
  app.use(i18n)
  app.mount(host)
  await nextTick()
  await nextTick()
  return host
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  memoryApi.memoryStats.mockResolvedValue({
    ok: true,
    counts: { active: 3, expired: 1 },
    total: 4,
    tasks: 2,
    graphs: 1,
    cache: { entries: 1, hits: 5, lookups: 6, hitRate: 0.8333 },
    dbBytes: 2048,
    dbPath: '/tmp/memory.db',
    generation: 'g1',
  })
  memoryApi.listMemory.mockResolvedValue({ ok: true, total: 1, items: [ITEM] })
  memoryApi.getMemory.mockResolvedValue({
    ok: true,
    item: {
      ...ITEM,
      history: [
        {
          version: 1,
          title: '检索接口',
          body: '旧正文',
          actor: 'agent',
          reason: '首次写入',
          changedAt: 1_700_000_100,
          sourceRef: 'sess-42',
        },
      ],
    },
  })
  memoryApi.memoryContext.mockResolvedValue({
    ok: true,
    taskId: 't-1',
    text: '# 任务态 t-1',
    chars: 9,
    cacheHit: true,
    items: [{ id: 'mem_abc', title: ITEM.title, kind: 'decision', sourceRef: 'sess-42' }],
    truncated: false,
    cacheKey: 'k',
  })
  memoryApi.sweepMemory.mockResolvedValue({ ok: true, expired: 2, at: 1_700_000_600 })
  memoryApi.searchMemory.mockResolvedValue({ ok: true, query: '索引', total: 1, items: [ITEM] })
})

afterEach(() => {
  app?.unmount()
  app = null
  host?.remove()
  host = null
  vi.clearAllMocks()
})

describe('AgentMemoryPanel', () => {
  it('renders backend readings and the memory list', async () => {
    const el = await mount()
    const stats = Array.from(el.querySelectorAll('.agent-memory__stat-value')).map(node =>
      node.textContent?.trim(),
    )
    expect(stats).toContain('4')
    expect(stats).toContain('83.3%')
    expect(el.textContent).toContain(ITEM.title)
    expect(el.querySelector('[data-testid="agent-memory-search"]')).not.toBeNull()
  })

  it('opens the detail with provenance and revision history', async () => {
    const el = await mount()
    const row = el.querySelector<HTMLButtonElement>('.agent-memory__row')
    row?.click()
    await nextTick()
    await nextTick()

    expect(memoryApi.getMemory).toHaveBeenCalledWith('mem_abc')
    expect(el.textContent).toContain('Revision history (1)')
    expect(el.textContent).toContain('sess-42')
    expect(el.textContent).toContain('首次写入')
  })

  it('retries the selected record without refreshing the list', async () => {
    memoryApi.getMemory.mockRejectedValueOnce(new Error('detail unavailable'))
    const el = await mount()
    el.querySelector<HTMLButtonElement>('.agent-memory__row')!.click()
    await nextTick()
    await nextTick()
    const alert = el.querySelector('[role="alert"]')!
    expect(alert.textContent).toContain('detail unavailable')
    alert.querySelector('button')!.click()
    await nextTick()
    await nextTick()
    expect(memoryApi.getMemory.mock.calls).toEqual([[ITEM.id], [ITEM.id]])
    expect(memoryApi.listMemory).toHaveBeenCalledTimes(1)
    expect(el.querySelector('[role="alert"]')).toBeNull()
    expect(el.textContent).toContain('首次写入')
  })

  it('builds task context and reports cache hit plus char count', async () => {
    const el = await mount()
    const input = el.querySelector<HTMLInputElement>('[data-testid="agent-memory-task"]')
    if (input) {
      input.value = 't-1'
      input.dispatchEvent(new Event('input'))
    }
    await nextTick()
    const buttons = Array.from(el.querySelectorAll<HTMLButtonElement>('.agent-memory__btn'))
    buttons.find(button => button.textContent?.includes('Build context'))?.click()
    await nextTick()
    await nextTick()

    expect(memoryApi.memoryContext).toHaveBeenCalledWith({ taskId: 't-1', budgetChars: 4000 })
    expect(el.textContent).toContain('# 任务态 t-1')
    expect(el.textContent).toContain('Hit')
  })
})
