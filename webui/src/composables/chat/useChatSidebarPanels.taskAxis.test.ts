// 行为守卫：任务轴只认真实编排数据，聊天消息再多「步骤1」也不会变成任务。
// 同时锁住真实数据链路：plans.list → 节点；plan_run 事件 → 状态实时变化；
// 审批帧 → 带 approvalId 的等待节点。
import { createPinia, setActivePinia } from 'pinia'
import { effectScope, nextTick, ref } from 'vue'
import { beforeEach, describe, expect, it, vi } from 'vitest'

import type { ChatMessage } from '@/types/chat'
import type { PlanRunSnapshot } from '@/types/plans'
import { useChatSidebarPanels } from './useChatSidebarPanels'

type Handler = (payload: unknown, meta?: unknown) => void

function makeRpc(overrides: {
  runs?: unknown[]
  members?: unknown[]
  supported?: string[]
  onCall?: (method: string, params?: Record<string, unknown>) => Promise<unknown>
} = {}) {
  const handlers = new Map<string, Set<Handler>>()
  const supported = new Set(overrides.supported ?? ['plans.list', 'team.members'])
  const calls: Array<{ method: string; params?: Record<string, unknown> }> = []
  const rpc = {
    call: vi.fn(async (method: string, params?: Record<string, unknown>): Promise<unknown> => {
      calls.push({ method, params })
      if (overrides.onCall) return overrides.onCall(method, params)
      if (method === 'plans.list') return { runs: overrides.runs ?? [] }
      if (method === 'team.members') {
        return { ok: true, members: overrides.members ?? [], updatedAt: 1000 }
      }
      return {}
    }) as unknown as <T = unknown>(method: string, params?: Record<string, unknown>) => Promise<T>,
    supportsMethod: (method: string) => supported.has(method),
    on: (event: string, handler: Handler) => {
      const set = handlers.get(event) ?? new Set<Handler>()
      set.add(handler)
      handlers.set(event, set)
      return () => { set.delete(handler) }
    },
  }
  function emit(event: string, payload: unknown, meta?: unknown) {
    for (const handler of handlers.get(event) ?? []) handler(payload, meta)
  }
  return { rpc, emit, calls }
}

function planRun(overrides: Partial<PlanRunSnapshot> = {}): PlanRunSnapshot {
  return {
    runId: 'run-1',
    planRevisionId: 'rev-1',
    status: 'running',
    stateRevision: 2,
    currentStepId: 's1',
    createdAt: 1000,
    steps: [
      { stepId: 's1', title: '安装依赖', status: 'in_progress', deps: [] },
      { stepId: 's2', title: '运行测试', status: 'pending', deps: ['s1'] },
    ],
    ...overrides,
  }
}

function mountPanels(options: {
  runs?: unknown[]
  members?: unknown[]
  messages?: ChatMessage[]
  supported?: string[]
  onCall?: (method: string, params?: Record<string, unknown>) => Promise<unknown>
}) {
  const { rpc, emit, calls } = makeRpc(options)
  const sessionKey = ref('agent:main:webchat:main')
  const messages = ref<ChatMessage[]>(options.messages ?? [])
  const streamToolCalls = ref([])
  const sessionArtifacts = ref([])
  const isStreaming = ref(false)
  const streamArtifacts = ref([])
  const scope = effectScope()
  const panels = scope.run(() => useChatSidebarPanels({
    rpc,
    sessionKey,
    messages,
    streamToolCalls,
    sessionArtifacts,
    loadSessionArtifacts: async () => undefined,
    isStreaming,
    streamArtifacts,
    openArtifact: () => undefined,
    openArtifactInSystem: async () => ({ launched: true }),
  }))!
  return { panels, emit, calls, sessionKey, messages, isStreaming, scope }
}

const flush = async () => {
  await nextTick()
  await Promise.resolve()
  await new Promise(resolve => setTimeout(resolve, 0))
}

beforeEach(() => {
  setActivePinia(createPinia())
})

describe('任务轴不再从消息投影', () => {
  it('消息正文/时间线/工具调用里出现「步骤1」也不生成任何任务', async () => {
    const { panels, scope } = mountPanels({
      runs: [],
      messages: [{
        role: 'assistant',
        text: '步骤1：安装依赖\n步骤2：运行测试',
        ts: 1,
        turnId: 'turn-1',
        reasoning: { text: '我先拆成两步', seconds: 3 },
        timeline: [{ kind: 'status', label: '步骤1 安装依赖', status: 'done' }],
        tool_calls: [{ name: 'run_command', input: { cmd: 'npm i' }, result: 'ok' }],
      } as ChatMessage],
    })
    await flush()
    expect(panels.sidebarTasks.value).toEqual([])
    expect(panels.sidebarExecutions.value).toEqual([])
    scope.stop()
  })

  it('空态下给出「无任务」而不是拿消息凑数', async () => {
    const { panels, scope } = mountPanels({ runs: [] })
    await flush()
    expect(panels.sidebarTasks.value).toHaveLength(0)
    scope.stop()
  })
})

describe('任务轴读真实计划运行', () => {
  it('从 plans.list 读取本会话步骤（含失败与阻塞）', async () => {
    const { panels, calls, scope } = mountPanels({
      runs: [{
        runId: 'run-1',
        planRevisionId: 'rev-1',
        status: 'partial',
        stateRevision: 4,
        createdAt: 1000,
        steps: [
          { stepId: 's1', title: '安装依赖', status: 'completed', deps: [] },
          { stepId: 's2', title: '运行测试', status: 'failed', reason: '断言失败', deps: ['s1'] },
          { stepId: 's3', title: '打包', status: 'blocked', reason: '上游步骤 s2 失败，已阻塞', deps: ['s2'] },
        ],
      }],
    })
    await flush()
    expect(calls.find(c => c.method === 'plans.list')?.params).toEqual({
      sessionKey: 'agent:main:webchat:main',
    })
    expect(panels.sidebarTasks.value.map(node => node.status)).toEqual(['done', 'error', 'blocked'])
    expect(panels.sidebarTasks.value[2].detail).toContain('已阻塞')
    expect(panels.taskAxisRunStatus.value).toBe('partial')
    scope.stop()
  })

  it('plan_run 事件驱动状态实时变化，迟到帧被丢弃', async () => {
    const { panels, emit, scope } = mountPanels({ runs: [planRun()] })
    await flush()
    expect(panels.sidebarTasks.value[0].status).toBe('running')

    emit('session.event.plan_run', {
      plan_run: planRun({
        stateRevision: 3,
        status: 'completed',
        steps: [
          { stepId: 's1', title: '安装依赖', status: 'completed', deps: [] },
          { stepId: 's2', title: '运行测试', status: 'completed', deps: ['s1'] },
        ],
      }),
      session_key: 'agent:main:webchat:main',
    })
    await flush()
    expect(panels.sidebarTasks.value.map(node => node.status)).toEqual(['done', 'done'])
    expect(panels.taskAxisRunStatus.value).toBe('completed')

    // 迟到帧：stateRevision 更小，不得把已完成改回进行中
    emit('session.event.plan_run', {
      plan_run: planRun({ stateRevision: 2, status: 'running' }),
      session_key: 'agent:main:webchat:main',
    })
    await flush()
    expect(panels.sidebarTasks.value.map(node => node.status)).toEqual(['done', 'done'])
    scope.stop()
  })

  it('step_progress started 让待执行步骤立即变为进行中', async () => {
    const { panels, emit, scope } = mountPanels({ runs: [planRun()] })
    await flush()
    expect(panels.sidebarTasks.value[1].status).toBe('pending')
    emit('session.event.progress', {
      kind: 'step_progress',
      phase: 'started',
      stepId: 's2',
      stepTitle: '运行测试',
    }, { session: 'agent:main:webchat:main' })
    await flush()
    expect(panels.sidebarTasks.value[1].status).toBe('running')
    scope.stop()
  })

  it('别的会话的计划事件一律忽略', async () => {
    const { panels, emit, scope } = mountPanels({ runs: [] })
    await flush()
    emit('session.event.plan_run', {
      plan_run: planRun({ runId: 'run-other' }),
      session_key: 'agent:main:webchat:other',
    })
    await flush()
    expect(panels.sidebarTasks.value).toEqual([])
    scope.stop()
  })
})

describe('任务轴会话切换竞态', () => {
  it('旧会话的 plans.list / team.members 迟到响应不得覆盖新会话', async () => {
    let resolveOldPlans!: (value: unknown) => void
    let resolveOldMembers!: (value: unknown) => void
    const oldPlans = new Promise(resolve => { resolveOldPlans = resolve })
    const oldMembers = new Promise(resolve => { resolveOldMembers = resolve })
    const { panels, sessionKey, scope } = mountPanels({
      onCall: async (method, params) => {
        if (method === 'plans.list' && params?.sessionKey === 'agent:main:webchat:main') return oldPlans
        if (method === 'team.members' && params?.session === 'agent:main:webchat:main') return oldMembers
        if (method === 'plans.list') return { runs: [planRun({
          runId: 'run-new',
          steps: [{ stepId: 'new-step', title: '新会话步骤', status: 'in_progress', deps: [] }],
        })] }
        if (method === 'team.members') return {
          ok: true,
          members: [{ id: 'new-member', label: '新会话成员', role: '工程师', status: 'running' }],
          updatedAt: 2000,
        }
        return {}
      },
    })

    sessionKey.value = 'agent:main:webchat:new'
    await flush()
    expect(panels.sidebarTasks.value.some(node => node.title === '新会话步骤')).toBe(true)
    expect(panels.sidebarTasks.value.some(node => node.title === '新会话成员')).toBe(true)

    resolveOldPlans({ runs: [planRun({
      runId: 'run-old',
      steps: [{ stepId: 'old-step', title: '旧会话步骤', status: 'in_progress', deps: [] }],
    })] })
    resolveOldMembers({
      ok: true,
      members: [{ id: 'old-member', label: '旧会话成员', role: '研究员', status: 'running' }],
      updatedAt: 1000,
    })
    await flush()

    expect(panels.sidebarTasks.value.some(node => node.title === '旧会话步骤')).toBe(false)
    expect(panels.sidebarTasks.value.some(node => node.title === '旧会话成员')).toBe(false)
    expect(panels.sidebarTasks.value.some(node => node.title === '新会话步骤')).toBe(true)
    expect(panels.sidebarTasks.value.some(node => node.title === '新会话成员')).toBe(true)
    scope.stop()
  })
})

describe('任务轴读编队节点与审批', () => {
  it('team.members 提供节点状态与 token 用量（未上报保持 null）', async () => {
    const { panels, calls, scope } = mountPanels({
      members: [
        { id: 'm1', label: '调研子体', role: '研究员', kind: 'worker', status: 'running', currentStep: '检索资料', toolCalls: 2, lastActivityMs: 1000, tokensUsed: null },
        { id: 'm2', label: '复核子体', role: '复核', kind: 'expert', status: 'finished', currentStep: '已完成', toolCalls: 1, lastActivityMs: 1200, tokensUsed: 900 },
      ],
    })
    await flush()
    expect(calls.find(c => c.method === 'team.members')?.params).toEqual({
      session: 'agent:main:webchat:main',
    })
    expect(panels.sidebarTasks.value.map(node => node.status)).toEqual(['running', 'done'])
    expect(panels.sidebarTasks.value[0].tokensUsed).toBeNull()
    expect(panels.sidebarTasks.value[1].tokensUsed).toBe(900)
    scope.stop()
  })

  it('审批帧生成等待节点，裁决帧把它移除', async () => {
    const { panels, emit, scope } = mountPanels({ runs: [] })
    await flush()
    emit('session.event.approval', {
      approval_id: 'ap-1',
      tool_name: 'shell',
      command: 'rm -rf dist',
      session_key: 'agent:main:webchat:main',
    })
    await flush()
    expect(panels.sidebarTasks.value).toHaveLength(1)
    expect(panels.sidebarTasks.value[0]).toMatchObject({
      kind: 'approval',
      status: 'waiting',
      approvalId: 'ap-1',
    })

    emit('session.event.approval', {
      approval_id: 'ap-1',
      approved: true,
      resolution: 'approved',
      session_key: 'agent:main:webchat:main',
    })
    await flush()
    expect(panels.sidebarTasks.value).toHaveLength(0)
    scope.stop()
  })
})
