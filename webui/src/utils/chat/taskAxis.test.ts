// 任务轴纯函数契约：节点只来自计划运行快照 / 编队成员 / 挂起审批。
//
// 锁的契约：
//   1. 计划步骤的 status / deps / reason / result 原样映射（failed → error、
//      blocked → blocked），不补任何猜测字段；
//   2. 子智能体 tokensUsed 为 null 时如实保留 null（不补 0）；
//   3. 空输入 → 空数组（视图据此显示「本次会话没有计划任务」）；
//   4. `plans.list` 取最近一条运行；迟到事件不把状态改回旧值。
import { describe, expect, it } from 'vitest'

import type { PlanRunSnapshot } from '@/types/plans'
import type { MemberActivityMap, TeamMember } from '@/composables/useTeamBoard'
import {
  buildTaskAxis,
  latestPlanRunFrom,
  markPlanStepStarted,
  shouldAdoptTaskAxisRun,
} from './taskAxis'

function run(overrides: Partial<PlanRunSnapshot> = {}): PlanRunSnapshot {
  return {
    runId: 'run-1',
    planRevisionId: 'rev-1',
    status: 'running',
    stateRevision: 3,
    currentStepId: 's2',
    createdAt: 1000,
    steps: [
      { stepId: 's1', title: '安装依赖', status: 'completed', deps: [] },
      {
        stepId: 's2',
        title: '构建产物',
        status: 'failed',
        reason: '编译失败',
        deps: ['s1'],
        result: '退出码 1',
      },
      { stepId: 's3', title: '部署', status: 'blocked', reason: '上游步骤 s2 失败，已阻塞', deps: ['s2'] },
      { stepId: 's4', title: '补写文档', status: 'pending', deps: [] },
      { stepId: 's5', title: '清理缓存', status: 'skipped', deps: [] },
    ],
    ...overrides,
  }
}

function member(overrides: Partial<TeamMember> = {}): TeamMember {
  return {
    id: 'm1',
    label: '调研子体',
    role: '研究员',
    kind: 'worker',
    status: 'running',
    currentStep: '检索资料',
    toolCalls: 2,
    lastActivityMs: 1000,
    tokensUsed: null,
    ...overrides,
  }
}

const emptyActivity: MemberActivityMap = {}

describe('buildTaskAxis · 计划步骤', () => {
  it('maps real plan step statuses (failed is red, blocked waits on upstream)', () => {
    const nodes = buildTaskAxis({
      planRun: run(),
      teamMembers: [],
      teamActivity: emptyActivity,
      teamUpdatedAt: null,
      approvals: [],
    })
    expect(nodes.map(n => [n.id, n.status])).toEqual([
      ['plan:run-1:s1', 'done'],
      ['plan:run-1:s2', 'error'],
      ['plan:run-1:s3', 'blocked'],
      ['plan:run-1:s4', 'pending'],
      ['plan:run-1:s5', 'skipped'],
    ])
    // 真实依赖边与后端自述原因原样透出
    expect(nodes[1].dependsOn).toEqual(['s1'])
    expect(nodes[1].detail).toBe('编译失败')
    expect(nodes[1].result).toBe('退出码 1')
    expect(nodes[2].detail).toBe('上游步骤 s2 失败，已阻塞')
  })

  it('returns an empty axis when no real source exists', () => {
    const nodes = buildTaskAxis({
      planRun: null,
      teamMembers: [],
      teamActivity: emptyActivity,
      teamUpdatedAt: null,
      approvals: [],
    })
    expect(nodes).toEqual([])
  })
})

describe('buildTaskAxis · 子智能体与审批', () => {
  it('keeps unreported tokens as null and never fabricates 0', () => {
    const nodes = buildTaskAxis({
      planRun: null,
      teamMembers: [member(), member({ id: 'm2', label: '复核', tokensUsed: 1234, status: 'finished' })],
      teamActivity: emptyActivity,
      teamUpdatedAt: null,
      approvals: [],
    })
    expect(nodes[0].kind).toBe('subagent')
    expect(nodes[0].tokensUsed).toBeNull()
    expect(nodes[1].tokensUsed).toBe(1234)
    expect(nodes[1].status).toBe('done')
  })

  it('merges live orchestration frames into member status', () => {
    const activity: MemberActivityMap = {
      m1: {
        key: 'm1',
        runId: 'r',
        lastEventAtMs: 2000,
        lastPhase: 'member_completed',
        liveStatus: null,
        terminalStatus: 'failed',
        startedAtMs: 1000,
        thinking: '',
        thinkingRound: null,
        lastTool: 'read_file',
        lastToolOk: false,
        lastToolElapsedMs: 20,
        elapsedMs: 300,
        summary: '超时未完成',
        timedOut: true,
        cancelled: null,
        error: '',
        synthesizing: false,
      },
    }
    const nodes = buildTaskAxis({
      planRun: null,
      teamMembers: [member()],
      teamActivity: activity,
      teamUpdatedAt: 1000,
      approvals: [],
    })
    expect(nodes[0].status).toBe('error')
    expect(nodes[0].result).toBe('超时未完成')
  })

  it('adds pending approvals as waiting nodes with their approvalId', () => {
    const nodes = buildTaskAxis({
      planRun: null,
      teamMembers: [],
      teamActivity: emptyActivity,
      teamUpdatedAt: null,
      approvals: [{ approvalId: 'ap-9', toolName: 'shell', command: 'rm -rf build' }],
    })
    expect(nodes).toHaveLength(1)
    expect(nodes[0]).toMatchObject({
      kind: 'approval',
      status: 'waiting',
      approvalId: 'ap-9',
      title: 'shell',
      detail: 'rm -rf build',
    })
  })
})

describe('最新运行选择与迟到事件守卫', () => {
  it('picks the newest run from a plans.list payload', () => {
    const payload = {
      runs: [run({ runId: 'run-old', createdAt: 100 }), run({ runId: 'run-new', createdAt: 900 })],
    }
    expect(latestPlanRunFrom(payload)?.runId).toBe('run-new')
    expect(latestPlanRunFrom({ runs: [] })).toBeNull()
    expect(latestPlanRunFrom(null)).toBeNull()
  })

  it('drops a late plan_run with a smaller stateRevision', () => {
    const current = run({ stateRevision: 5, status: 'completed' })
    expect(shouldAdoptTaskAxisRun(run({ stateRevision: 4, status: 'running' }), current)).toBe(false)
    expect(shouldAdoptTaskAxisRun(run({ stateRevision: 6, status: 'running' }), current)).toBe(true)
    // 换了一条新运行 → 按 createdAt 新者胜
    expect(shouldAdoptTaskAxisRun(run({ runId: 'run-2', createdAt: 1001 }), current)).toBe(true)
    expect(shouldAdoptTaskAxisRun(run({ runId: 'run-0', createdAt: 999 }), current)).toBe(false)
  })

  it('marks a started step as in_progress without touching the others', () => {
    const next = markPlanStepStarted(run({ steps: run().steps }), 's4')
    expect(next).not.toBeNull()
    expect(next!.steps.find(s => s.stepId === 's4')?.status).toBe('in_progress')
    expect(next!.steps.find(s => s.stepId === 's2')?.status).toBe('failed')
    expect(next!.currentStepId).toBe('s4')
    // 未知步骤 / 已在跑 → 不产生假变更
    expect(markPlanStepStarted(next, 'nope')).toBeNull()
    expect(markPlanStepStarted(next, 's4')).toBeNull()
  })
})
