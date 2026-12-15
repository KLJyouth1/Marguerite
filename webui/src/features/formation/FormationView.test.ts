// @vitest-environment happy-dom
// 编队页的真实数据路径：compile → run → 节点/会话/预算/时间线，以及空态与审批。
import { createApp, nextTick, type App } from 'vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'
import zhHans from '@/locales/zh-Hans.json'
import { C } from './copy'
import FormationView from './FormationView.vue'

const h = vi.hoisted(() => ({
  call: null as unknown as ReturnType<typeof vi.fn>,
  state: null as unknown as { value: string },
}))

vi.mock('@/stores/rpc', async () => {
  const { ref, computed } = await import('vue')
  const state = ref('connected')
  const call = vi.fn()
  const store = {
    state,
    call,
    get isConnected() {
      return state.value === 'connected'
    },
    waitForConnection: vi.fn(),
    on: vi.fn(() => () => {}),
    isConnecting: computed(() => state.value === 'connecting'),
  }
  h.call = call as unknown as ReturnType<typeof vi.fn>
  h.state = state as unknown as { value: string }
  return { useRpcStore: () => store }
})

const compileFixture = {
  formation: {
    schemaVersion: 1,
    formationId: 'form-test',
    widthLimit: 3,
    widthCode: 'explicit_sub_agents',
    widthReason: '显式子体数量 3',
    roles: [
      { id: 'lead', kind: 'lead', task: 'plan', tier: 'strong', toolDomains: [], territory: null, readOnly: true, memoryScope: 'shared', knowledgeScopes: [], budgetBp: 3000, rationale: '' },
      { id: 'worker-1', kind: 'worker', task: 'codeEdit', tier: 'standard', toolDomains: ['workspace'], territory: 'slice-1', readOnly: false, memoryScope: 'task', knowledgeScopes: [], budgetBp: 4000, rationale: '' },
    ],
    notes: ['宽度 3'],
  },
  members: [],
  dag: null,
  dagReason: 'tasks_missing',
  budget: {
    unit: 'units',
    limit: 10000,
    limitSource: 'default',
    used: null,
    remaining: null,
    released: null,
    started: false,
    roles: [{ role: 'lead', shareBp: 3000, grantedUnits: 3000, used: null, remaining: null }],
  },
  unsupportedToggles: ['experience'],
  compiledAtMs: 1,
}

const runFixture = {
  runId: 'form-test',
  session: 'formation-session',
  formation: compileFixture.formation,
  members: [],
  nodes: [
    {
      id: 'worker-1',
      role: 'worker-1',
      roleKind: 'worker',
      deps: [],
      state: 'done',
      write: true,
      territory: 'slice-1',
      priority: 1,
      tokensUsed: 1200,
      cacheReadTokens: 400,
      costUnits: 3,
      approvalId: 'ap_test_1',
      approvalStatus: 'approved',
      evidenceCount: 1,
      verifiedArtifacts: ['formation/out.md'],
      toolCalls: 2,
      denials: 0,
    },
    {
      id: 'reviewer-1',
      role: 'reviewer',
      roleKind: 'reviewer',
      deps: ['worker-1'],
      state: 'failed',
      write: false,
      territory: null,
      priority: 0,
      tokensUsed: 800,
      cacheReadTokens: 200,
      costUnits: 2,
      approvalId: null,
      approvalStatus: null,
      evidenceCount: 0,
      verifiedArtifacts: [],
      toolCalls: 1,
      denials: 0,
    },
  ],
  edges: [{ from: 'worker-1', to: 'reviewer-1' }],
  budget: {
    unit: 'units',
    limit: 10000,
    used: 5,
    remaining: 9995,
    released: 0,
    pool: 0,
    expansions: 0,
    started: true,
    roles: [{ role: 'worker-1', granted: 4000, used: 5, remaining: 3995, released: 0 }],
  },
  tokens: { total: 2000, cacheRead: 600, cacheHitRate: 0.3 },
  approvals: { count: 1, nodeApprovalRequested: true },
  verdict: { code: 'pass', reason: '节点全部终态，证据 1 条', completed: 1, failed: 1, blocked: 0, cancelled: 0 },
  settled: true,
  leadReply: '主控已收敛：完成 1 个节点，1 个失败。',
  nodeOutputs: { 'worker-1': '完成实现并通过自检。' },
  evidence: { count: 1, verified: 1, artifacts: ['formation/out.md'] },
  toolCalls: 3,
  denials: 0,
  releases: [{ role: 'worker-1', returned: 3995, poolAfter: 3995 }],
  events: [
    { kind: 'team.node.dispatched', formationId: 'form-test', nodeId: 'worker-1', data: { width: 1 } },
    { kind: 'team.node.completed', formationId: 'form-test', nodeId: 'worker-1', data: { tokensUsed: 1200 } },
    { kind: 'team.verdict.issued', formationId: 'form-test', data: { code: 'pass' } },
  ],
  batches: [],
  elapsedMs: 4200,
  unsupportedToggles: [],
}

let app: App<Element> | null = null

async function flush() {
  await nextTick()
  await new Promise((resolve) => setTimeout(resolve, 10))
  await nextTick()
}

function element<T extends Element>(selector: string): T {
  const found = document.querySelector<T>(selector)
  if (!found) throw new Error(`element not found: ${selector}`)
  return found
}

function maybe<T extends Element>(selector: string): T | null {
  return document.querySelector<T>(selector)
}

async function click(target: Element) {
  ;(target as HTMLElement).click()
  await flush()
}

function selectedTab(): string | null {
  return document.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.getAttribute('data-testid') ?? null
}

beforeEach(async () => {
  h.state.value = 'connected'
  h.call.mockReset()
  h.call.mockImplementation((method: string) =>
    method === 'formation.compile' ? Promise.resolve(compileFixture) : Promise.resolve(runFixture),
  )
  vi.stubGlobal(
    'fetch',
    vi.fn(async (input: RequestInfo | URL) => {
      const url = String(input)
      if (url.includes('/api/approvals/resolve')) {
        return { ok: true, json: async () => ({ resolved: true, approved: true }) }
      }
      return { ok: true, json: async () => ({ pending: [] }) }
    }),
  )
  const host = document.createElement('div')
  document.body.appendChild(host)
  app = createApp(FormationView)
  app.mount(host)
  await flush()
})

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
  i18n.global.locale.value = 'en'
})

describe('FormationView: 编译', () => {
  it('展示后端真实角色 / 宽度 / 预算，并在没有任务时明确空 DAG', async () => {
    expect(selectedTab()).toBe('formation-tab-org')
    const roles = document.querySelectorAll('[data-testid="formation-roles"] [data-role]')
    expect(roles).toHaveLength(2)
    expect(roles[0]?.getAttribute('data-role')).toBe('lead')
    expect(element('[data-testid="formation-width"]').textContent).toContain('3')
    expect(element('[data-testid="formation-compile"]').textContent).toContain('10,000')
    expect(element('[data-testid="formation-dag-missing"]').textContent).toContain('DAG')
    expect(element('[data-testid="formation-unsupported"]').textContent).toContain('Experience')
    expect(element('[data-testid="formation-org-empty"]').textContent).toContain('DAG')
  })

  it('断连后忽略仍在途的编译结果', async () => {
    const deferred: { resolve?: (value: unknown) => void } = {}
    h.call.mockImplementation((method: string) => {
      if (method === 'formation.compile') {
        return new Promise((resolve) => { deferred.resolve = resolve })
      }
      return Promise.resolve(runFixture)
    })

    await click(element('[data-testid="formation-compile"] .compiler__refresh'))
    h.state.value = 'disconnected'
    await flush()
    deferred.resolve?.(compileFixture)
    await flush()

    expect(maybe('[data-testid="formation-roles"]')).toBeNull()
    expect(element('[data-testid="formation-gateway"]').textContent).toContain(C.page.gatewayOffline)
  })

  it('编译失败时显示真实错误，不渲染假角色', async () => {
    h.call.mockImplementation(() => Promise.reject(new Error('FORMATION_LEAD_REQUIRED: 编队必须有主控')))
    await click(element('[data-testid="formation-compile"] .compiler__refresh'))
    expect(element('[data-testid="formation-compile-error"]').textContent).toContain('FORMATION_LEAD_REQUIRED')
    expect(maybe('[data-testid="formation-roles"]')).toBeNull()
  })
})

describe('FormationView: 运行与四个面板', () => {
  it('运行后组织图 / 会话 / 预算 / 时间线都读真实快照', async () => {
    const input = element<HTMLInputElement>('[data-testid="formation-goal"]')
    input.value = '完成一次真实编队演示'
    input.dispatchEvent(new Event('input', { bubbles: true }))
    await flush()

    const runButton = element<HTMLButtonElement>('[data-testid="formation-run"]')
    expect(runButton.disabled).toBe(false)
    await click(runButton)

    expect(h.call).toHaveBeenCalledWith('formation.run', expect.objectContaining({ goal: '完成一次真实编队演示' }))

    await click(element('[data-testid="formation-tab-org"]'))
    expect(document.querySelectorAll('#formation-panel-org [data-node-head]')).toHaveLength(2)
    const worker = element('[data-testid="formation-node-worker-1"]')
    expect(worker.textContent).toContain('1.2k')
    expect(worker.textContent).toContain('ap_test_1')
    await click(element('[data-node-head="worker-1"]'))
    expect(element('[data-testid="formation-node-output"]').textContent).toContain('完成实现')

    await click(element('[data-testid="formation-tab-session"]'))
    expect(element('[data-testid="formation-conclusion"]').textContent).toContain('Pass')
    expect(element('[data-testid="formation-lead-reply"]').textContent).toContain('主控已收敛')
    expect(element('[data-testid="formation-agent-count"]').textContent?.trim()).toBe('2')
    const sessionCard = element('[data-testid="formation-session-worker-1"]')
    expect(sessionCard.textContent).toContain('ap_test_1')
    const details = sessionCard.querySelector('details') as HTMLDetailsElement
    expect(details.open).toBe(false)
    const head = element<HTMLElement>('[data-testid="formation-session-worker-1"] .agent-card__head')
    await click(head)
    expect(head.getAttribute('aria-expanded')).toBe('true')

    await click(element('[data-testid="formation-tab-budget"]'))
    expect(element('[data-testid="formation-budget-used"]').textContent?.trim()).toBe('5')
    expect(element('[data-testid="formation-budget-remaining"]').textContent?.trim()).toBe('9,995')
    expect(element('[data-testid="formation-token-total"]').textContent).toContain('2.0k')
    expect(element('[data-testid="formation-cache-rate"]').textContent).toContain('30.0%')
    expect(element('[data-testid="formation-node-usage-worker-1"]').textContent).toContain('1.2k')

    await click(element('[data-testid="formation-tab-timeline"]'))
    expect(document.querySelectorAll('[data-testid="formation-timeline-list"] .event')).toHaveLength(3)
  })

  it('断连后忽略仍在途的运行结果', async () => {
    const deferred: { resolve?: (value: unknown) => void } = {}
    h.call.mockImplementation((method: string) => {
      if (method === 'formation.run') {
        return new Promise((resolve) => { deferred.resolve = resolve })
      }
      return Promise.resolve(compileFixture)
    })
    const input = element<HTMLInputElement>('[data-testid="formation-goal"]')
    input.value = '断连时仍在运行的编队'
    input.dispatchEvent(new Event('input', { bubbles: true }))
    await flush()
    await click(element('[data-testid="formation-run"]'))
    expect(h.call).toHaveBeenCalledWith('formation.run', expect.anything())

    h.state.value = 'disconnected'
    await flush()
    deferred.resolve?.(runFixture)
    await flush()

    expect(maybe('[data-testid="formation-result"]')).toBeNull()
    expect(element('[data-testid="formation-gateway"]').textContent).toContain(C.page.gatewayOffline)
  })
})

describe('FormationView: 审批', () => {
  it('运行中显示真实 pending 审批，节点进入等待审批并可裁决', async () => {
    const deferred: { resolve?: (value: unknown) => void } = {}
    const compileWithDag = {
      ...compileFixture,
      dag: {
        nodes: [
          {
            id: 'worker-1',
            role: 'worker-1',
            roleKind: 'worker',
            deps: [],
            state: 'pending',
            write: true,
            territory: 'slice-1',
            priority: 1,
            tokensUsed: null,
            cacheReadTokens: null,
            costUnits: null,
            approvalId: null,
            approvalStatus: null,
            evidenceCount: 0,
            verifiedArtifacts: [],
            toolCalls: 0,
            denials: 0,
          },
        ],
        edges: [],
      },
      dagReason: null,
    }
    h.call.mockImplementation((method: string) => {
      if (method === 'formation.compile') return Promise.resolve(compileWithDag)
      return new Promise((resolve) => {
        deferred.resolve = resolve
      })
    })
    vi.stubGlobal(
      'fetch',
      vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
        const url = String(input)
        if (url.includes('/api/approvals/resolve')) return { ok: true, json: async () => ({ resolved: true }) }
        if (init?.method === 'POST') return { ok: true, json: async () => ({ resolved: true }) }
        return {
          ok: true,
          json: async () => ({
            pending: [
              {
                id: 'ap_pending_1',
                toolName: 'formation.node',
                args: { nodeId: 'worker-1', runId: 'form-test', role: 'worker-1', territory: 'slice-1' },
              },
            ],
          }),
        }
      }),
    )

    const input = element<HTMLInputElement>('[data-testid="formation-goal"]')
    input.value = '需要审批的编队'
    input.dispatchEvent(new Event('input', { bubbles: true }))
    await flush()
    await click(element('[data-testid="formation-run"]'))
    await new Promise((resolve) => setTimeout(resolve, 0))
    await flush()

    expect(element('[data-testid="formation-approvals"]').textContent).toContain('ap_pending_1')
    await click(element('[data-testid="formation-tab-org"]'))
    expect(element('[data-testid="formation-node-worker-1"]').textContent).toContain('Awaiting approval')

    await click(element('[data-testid="formation-approvals"] .btn--primary'))
    expect(fetch).toHaveBeenCalledWith('/api/approvals/resolve', expect.objectContaining({ method: 'POST' }))

    deferred.resolve?.(runFixture)
    await flush()
    expect(element('[data-testid="formation-result"]')).toBeTruthy()
  })
})

describe('FormationView: 键盘可达', () => {
  it('tablist 支持方向键与 End', async () => {
    const org = element<HTMLElement>('[data-testid="formation-tab-org"]')
    org.focus()
    org.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }))
    await flush()
    expect(selectedTab()).toBe('formation-tab-session')

    element('[data-testid="formation-tab-session"]').dispatchEvent(
      new KeyboardEvent('keydown', { key: 'End', bubbles: true }),
    )
    await flush()
    expect(selectedTab()).toBe('formation-tab-timeline')
  })
})

describe('FormationView: 文案与空态', () => {
  it('未连接时的网关状态可见', async () => {
    h.state.value = 'disconnected'
    await flush()
    expect(element('[data-testid="formation-gateway"]').textContent).toContain(C.page.gatewayOffline)
  })
})

describe('FormationView: 六语文案与 locale 切换', () => {
  it('EN 界面编队 UI 无中文泄漏（tab/预设/角色/状态）', async () => {
    const input = element<HTMLInputElement>('[data-testid="formation-goal"]')
    input.value = 'demo goal'
    input.dispatchEvent(new Event('input', { bubbles: true }))
    await flush()
    await click(element('[data-testid="formation-run"]'))

    // 只查 UI chrome；后端快照数据（widthReason/leadReply 等）本就是后端语言，不在此列。
    const chrome = [
      element('[data-testid="formation-tab-org"]'),
      element('[data-testid="formation-tab-session"]'),
      element('[data-testid="formation-tab-budget"]'),
      element('[data-testid="formation-tab-timeline"]'),
      element('[data-testid="formation-preset-solo"]'),
      element('[data-testid="formation-preset-trio"]'),
      element('[data-testid="formation-preset-expert-swarm"]'),
      element('[data-testid="formation-roles"]'),
      element('[data-testid="formation-node-worker-1"] [data-node-head]'),
    ]
    for (const el of chrome) {
      expect(el.textContent ?? '').not.toMatch(/[\u4e00-\u9fff]/)
    }
    expect(element('[data-testid="formation-tab-org"]').textContent).toContain('Org graph')
    expect(element('[data-testid="formation-preset-solo"]').textContent).toContain('Solo lead')
    expect(element('[data-testid="formation-node-worker-1"]').textContent).toContain('Done')
  })

  it('locale 切换即时生效：zh-Hans 全中文，切回 EN 复原', async () => {
    i18n.global.setLocaleMessage('zh-Hans', zhHans)
    i18n.global.locale.value = 'zh-Hans'
    await flush()
    expect(element('[data-testid="formation-tab-org"]').textContent).toContain('组织图')
    expect(element('[data-testid="formation-preset-solo"]').textContent).toContain('单主控')
    expect(element('[data-testid="formation-run"]').textContent).toContain('运行编队')

    i18n.global.locale.value = 'en'
    await flush()
    expect(element('[data-testid="formation-tab-org"]').textContent).toContain('Org graph')
    expect(element('[data-testid="formation-preset-solo"]').textContent).toContain('Solo lead')
    expect(element('[data-testid="formation-run"]').textContent).toContain('Run formation')
  })
})
