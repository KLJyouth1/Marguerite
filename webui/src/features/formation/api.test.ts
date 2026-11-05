import { describe, expect, it } from 'vitest'
import {
  configPayload,
  normalizeCompile,
  normalizeNode,
  normalizeRoleKind,
  normalizeRun,
} from './api'
import type { FormationConfig } from './types'

const config: FormationConfig = {
  mainAgent: true,
  multiModel: true,
  subAgents: 3,
  expertTeam: true,
  swarm: true,
  memory: true,
  experience: false,
  knowledgeBase: true,
  toolDomain: true,
}

describe('configPayload', () => {
  it('把开关原样映射到 TeamSwitches，不注入任何演示字段', () => {
    const payload = configPayload(config)
    expect(payload.mainAgent).toBe(true)
    expect(payload.subAgents).toBe(3)
    expect(payload.toolDomains).toEqual(['workspace'])
    expect(payload.taskScale).toEqual({ modules: 0, steps: 0, difficulty: 'low' })
    expect(payload).not.toHaveProperty('members')
    expect(payload).not.toHaveProperty('nodes')
  })
})

describe('normalizeRoleKind', () => {
  it('同时接受 snake_case 与 camelCase 的 wire 值', () => {
    expect(normalizeRoleKind('swarm_node')).toBe('swarm_node')
    expect(normalizeRoleKind('swarmNode')).toBe('swarm_node')
    expect(normalizeRoleKind('reviewer')).toBe('reviewer')
    expect(normalizeRoleKind('unknown-kind')).toBe('unknown')
  })
})

describe('normalizeCompile', () => {
  const raw = {
    formation: {
      schemaVersion: 1,
      formationId: 'form-deadbeef',
      widthLimit: 4,
      widthCode: 'scale_derived',
      widthReason: '按规模推导',
      roles: [
        {
          id: 'lead',
          kind: 'lead',
          task: 'plan',
          tier: 'strong',
          toolDomains: ['plan', 'verdict'],
          territory: null,
          readOnly: true,
          memoryScope: 'shared',
          knowledgeScopes: ['kb:workspace'],
          budgetBp: 3000,
          rationale: '主控只规划',
        },
        {
          id: 'worker-1',
          kind: 'worker',
          task: 'codeEdit',
          tier: 'standard',
          toolDomains: ['workspace'],
          territory: 'slice-1',
          readOnly: false,
          memoryScope: 'task',
          knowledgeScopes: [],
          budgetBp: 4000,
          rationale: '子体按领地',
        },
      ],
      notes: ['宽度 4'],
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

  it('保留后端真实字段，并把缺失的 used/remaining 保持为 null', () => {
    const result = normalizeCompile(raw)
    expect(result.formation.formationId).toBe('form-deadbeef')
    expect(result.formation.roles).toHaveLength(2)
    expect(result.formation.roles[1].kind).toBe('worker')
    expect(result.formation.roles[1].budgetBp).toBe(4000)
    expect(result.nodes).toEqual([])
    expect(result.edges).toEqual([])
    expect(result.dagReason).toBe('tasks_missing')
    expect(result.budget.started).toBe(false)
    expect(result.budget.used).toBeNull()
    expect(result.budget.remaining).toBeNull()
    expect(result.budget.roles[0].granted).toBe(3000)
    expect(result.budget.roles[0].used).toBeNull()
    expect(result.unsupportedToggles).toEqual(['experience'])
  })

  it('有 DAG 时读取真实 nodes / edges，不按角色数量伪造节点', () => {
    const nodes = [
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
      {
        id: 'reviewer-1',
        role: 'reviewer',
        roleKind: 'reviewer',
        deps: ['worker-1'],
        state: 'pending',
        write: false,
        territory: null,
        priority: 0,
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
    ]
    const result = normalizeCompile({ ...raw, dag: { nodes, edges: [{ from: 'worker-1', to: 'reviewer-1' }] } })
    expect(result.nodes.map((node) => node.id)).toEqual(['worker-1', 'reviewer-1'])
    expect(result.edges).toEqual([{ from: 'worker-1', to: 'reviewer-1' }])
    expect(result.nodes[0].tokensUsed).toBeNull()
    expect(result.nodes[0].approvalId).toBeNull()
  })
})

describe('normalizeRun', () => {
  it('读取真实 token / 预算 / 审批 / 事件，null 保持 null', () => {
    const run = normalizeRun({
      runId: 'form-run-1',
      session: 'formation-test',
      formation: { formationId: 'form-1', roles: [] },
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
          approvalId: 'ap_123',
          approvalStatus: 'approved',
          evidenceCount: 1,
          verifiedArtifacts: ['out.md'],
          toolCalls: 2,
          denials: 0,
        },
      ],
      edges: [],
      budget: {
        unit: 'units',
        limit: 10000,
        used: 3,
        remaining: 9997,
        released: 0,
        pool: 0,
        expansions: 0,
        started: true,
        roles: [{ role: 'worker-1', granted: 4000, used: 3, remaining: 3997, released: 0 }],
      },
      tokens: { total: 1200, cacheRead: 400, cacheHitRate: 1 / 3 },
      approvals: { count: 1, nodeApprovalRequested: true },
      verdict: { code: 'pass', reason: '全部节点完成', completed: 1, failed: 0, blocked: 0, cancelled: 0 },
      settled: true,
      leadReply: '主控答复',
      nodeOutputs: { 'worker-1': '成员产出' },
      evidence: { count: 1, verified: 1, artifacts: ['out.md'] },
      toolCalls: 2,
      denials: 0,
      releases: [],
      events: [{ kind: 'team.node.completed', formationId: 'form-1', nodeId: 'worker-1', data: { tokensUsed: 1200 } }],
      batches: [{ width: 1, widthCode: 'serial', widthReason: '串行', readyOrder: ['worker-1'], dispatched: ['worker-1'], deferred: [] }],
      elapsedMs: 2500,
      unsupportedToggles: [],
    })

    expect(run.nodes[0].tokensUsed).toBe(1200)
    expect(run.nodes[0].approvalId).toBe('ap_123')
    expect(run.nodes[0].approvalStatus).toBe('approved')
    expect(run.nodes[0].output).toBe('成员产出')
    expect(run.budget.started).toBe(true)
    expect(run.budget.used).toBe(3)
    expect(run.budget.roles[0].granted).toBe(4000)
    expect(run.tokens.cacheHitRate).toBeCloseTo(1 / 3)
    expect(run.events[0].kind).toBe('team.node.completed')
    expect(run.verdict.code).toBe('pass')
  })

  it('后端不给 token 时保持 null，不用 0 冒充', () => {
    const run = normalizeRun({
      formation: { formationId: 'form-2', roles: [] },
      nodes: [{ id: 'worker-1', role: 'worker-1', roleKind: 'worker', state: 'pending' }],
      budget: { started: true, limit: 10000, used: 0, remaining: 10000, roles: [] },
      tokens: { total: null, cacheRead: null, cacheHitRate: null },
    })
    expect(run.nodes[0].tokensUsed).toBeNull()
    expect(run.nodes[0].costUnits).toBeNull()
    expect(run.tokens.total).toBeNull()
    expect(run.tokens.cacheHitRate).toBeNull()
  })
})

describe('normalizeNode', () => {
  it('依赖来自后端 deps，缺失时为空数组', () => {
    const node = normalizeNode({ id: 'n1', role: 'worker-1', roleKind: 'worker', deps: ['a', 'b'] })
    expect(node.deps).toEqual(['a', 'b'])
    expect(normalizeNode({ id: 'n2' }).deps).toEqual([])
  })
})
