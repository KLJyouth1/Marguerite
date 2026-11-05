/**
 * 右侧「任务」轴的唯一数据源（P1-01）。
 *
 * 这里**只认真实编排状态**，三条来源各司其职：
 *   1. `plans.list` / `session.event.plan_run` → 计划运行的步骤（status / deps / reason / result）；
 *   2. `team.members` / `session.event.progress`（orchestration 帧）→ 子智能体与编队节点
 *      （status / currentStep / tokensUsed）；
 *   3. `session.event.approval` → 挂起的人工审批节点（approvalId）。
 *
 * ⚠️ 铁律：本模块**不读聊天消息**。任务项不得从 `message.text` / `timeline` / `tool_calls`
 * 里「推导」出来——那是投影，不是编排事实。守卫用例 `taskAxis.guard.test.ts` 会扫描
 * 本文件源码，出现消息字段即失败。
 *
 * 字段缺省一律如实缺省：`tokensUsed` 为 null 表示后端未上报，绝不补 0；子智能体
 * 没有 `dependsOn` 线缆字段就不显示依赖，不用别的数据猜。
 */

import type { PlanRunSnapshot, PlanRunStatus, PlanRunStepSnapshot, PlanRunStepStatus } from '@/types/plans'
import type { MemberActivityMap, TeamMember } from '@/composables/useTeamBoard'
import { resolveMemberStatus } from '@/composables/useTeamBoard'
import { normalizePlanRunSnapshot } from '@/utils/chat/plans'

/** 任务轴节点的展示状态（计划步骤 / 子智能体 / 审批共用一套）。 */
export type TaskAxisStatus =
  | 'pending'
  | 'running'
  | 'done'
  | 'error'
  | 'blocked'
  | 'skipped'
  | 'waiting'

export type TaskAxisKind = 'plan-step' | 'subagent' | 'approval'

export interface TaskAxisNode {
  /** 稳定 key：`plan:<runId>:<stepId>` / `member:<runId>:<memberId>` / `approval:<id>` */
  id: string
  kind: TaskAxisKind
  title: string
  status: TaskAxisStatus
  /** 前置步骤 id（仅计划步骤在线上携带；其余来源没有就不填） */
  dependsOn?: string[]
  /** 真实 token 用量；null = 后端未上报（不补 0） */
  tokensUsed?: number | null
  /** 需要人工裁决的审批 id（仅审批节点） */
  approvalId?: string
  /** 步骤失败/阻塞原因、成员当前动作等后端自述文本 */
  detail?: string
  /** 步骤结论（计划运行快照里的 result） */
  result?: string
  /** 子智能体当前步骤（`team.members` 的 currentStep） */
  currentStep?: string
  /** 重规划后从旧计划结算过来的已完成步骤 */
  carriedOver?: boolean
}

/** 挂起审批（由 `session.event.approval` 推送帧归一化而来）。 */
export interface TaskAxisApproval {
  approvalId: string
  toolName: string
  command: string
  namespace?: string
}

export interface TaskAxisInput {
  planRun: PlanRunSnapshot | null
  teamMembers: readonly TeamMember[]
  teamActivity: MemberActivityMap
  teamUpdatedAt: number | null
  approvals: readonly TaskAxisApproval[]
}

const PLAN_STEP_STATUS: Record<PlanRunStepStatus, TaskAxisStatus> = {
  pending: 'pending',
  in_progress: 'running',
  completed: 'done',
  // 后端 `fail_step` 写的是 `failed`（PlanRunStepStatus 早先漏了它，被归一化器丢掉）
  failed: 'error',
  blocked: 'blocked',
  skipped: 'skipped',
}

/**
 * 成员状态映射：先走看板同款合并规则（快照 + 实时帧 + 陈旧判定），再落展示态。
 * `waiting` 是 member_registry 的初始态（尚未开跑），不是「等待审批」。
 */
function memberAxisStatus(snapshotStatus: string): TaskAxisStatus {
  if (snapshotStatus === 'finished' || snapshotStatus === 'done' || snapshotStatus === 'completed') {
    return 'done'
  }
  if (snapshotStatus === 'failed' || snapshotStatus === 'error') return 'error'
  if (snapshotStatus === 'running' || snapshotStatus === 'thinking') return 'running'
  return 'pending'
}

/** `plans.list` 响应 → 最近一条运行快照（按 createdAt，缺失时取列表末尾）。 */
export function latestPlanRunFrom(payload: unknown): PlanRunSnapshot | null {
  if (!payload || typeof payload !== 'object') return null
  const source = payload as Record<string, unknown>
  const rows = Array.isArray(source.runs) ? source.runs : Array.isArray(payload) ? payload : []
  let picked: PlanRunSnapshot | null = null
  for (const row of rows) {
    const run = normalizePlanRunSnapshot(row)
    if (!run) continue
    if (!picked) {
      picked = run
      continue
    }
    const incomingAt = run.createdAt ?? -1
    const currentAt = picked.createdAt ?? -1
    if (incomingAt > currentAt) picked = run
    else if (incomingAt === currentAt && (run.updatedAt ?? -1) >= (picked.updatedAt ?? -1)) picked = run
  }
  return picked
}

/**
 * 迟到事件守卫：同一运行按 `stateRevision` 单调，不同运行按 `createdAt` 新者胜。
 * 终态不被迟到的 running 帧复活（快照是唯一真源时这层只做去抖）。
 */
export function shouldAdoptTaskAxisRun(
  incoming: PlanRunSnapshot,
  current: PlanRunSnapshot | null,
): boolean {
  if (!current) return true
  if (incoming.runId === current.runId) {
    if (
      incoming.stateRevision !== undefined
      && current.stateRevision !== undefined
      && incoming.stateRevision < current.stateRevision
    ) return false
    return true
  }
  if (incoming.createdAt !== undefined && current.createdAt !== undefined) {
    return incoming.createdAt >= current.createdAt
  }
  return true
}

/** `step_progress` phase=started → 把该步置为进行中（纯函数，返回新快照）。 */
export function markPlanStepStarted(
  run: PlanRunSnapshot | null,
  stepId: string,
): PlanRunSnapshot | null {
  if (!run || !stepId) return null
  const index = run.steps.findIndex(step => step.stepId === stepId)
  if (index < 0 || run.steps[index].status === 'in_progress') return null
  const steps = run.steps.map((step, i) => (
    i === index ? { ...step, status: 'in_progress' as const } : step
  ))
  return { ...run, currentStepId: stepId, steps }
}

function planStepNodes(run: PlanRunSnapshot): TaskAxisNode[] {
  return run.steps.map((step: PlanRunStepSnapshot) => {
    const status = PLAN_STEP_STATUS[step.status] ?? 'pending'
    return {
      id: `plan:${run.runId}:${step.stepId}`,
      kind: 'plan-step',
      title: step.title,
      status,
      ...(step.deps && step.deps.length > 0 ? { dependsOn: step.deps } : {}),
      ...(step.reason ? { detail: step.reason } : {}),
      ...(step.result ? { result: step.result } : {}),
      ...(step.carriedOver ? { carriedOver: true } : {}),
    }
  })
}

function memberNodes(input: TaskAxisInput): TaskAxisNode[] {
  const activity = input.teamActivity
  return input.teamMembers.map(member => {
    const key = member.id
    const resolved = resolveMemberStatus(member.status, activity[key], input.teamUpdatedAt)
    return {
      id: member.id.startsWith('lead:') ? member.id : `member:${key}`,
      kind: 'subagent',
      title: member.label || member.role || member.id,
      status: memberAxisStatus(resolved),
      // null 原样保留：没有上报就不显示用量，不写 0
      tokensUsed: member.tokensUsed,
      ...(member.currentStep ? { currentStep: member.currentStep } : {}),
      ...(activity[key]?.summary ? { result: activity[key].summary } : {}),
    }
  })
}

function approvalNodes(approvals: readonly TaskAxisApproval[]): TaskAxisNode[] {
  return approvals.map(item => ({
    id: `approval:${item.approvalId}`,
    kind: 'approval',
    title: item.toolName || item.command || item.approvalId,
    status: 'waiting',
    approvalId: item.approvalId,
    ...(item.command && item.command !== item.toolName ? { detail: item.command } : {}),
  }))
}

/**
 * 组装任务轴。顺序：计划步骤（运行内自然顺序）→ 审批节点 → 子智能体节点。
 * 没有任何真实来源时返回空数组（视图据此显示「本次会话没有计划任务」）。
 */
export function buildTaskAxis(input: TaskAxisInput): TaskAxisNode[] {
  const nodes: TaskAxisNode[] = []
  if (input.planRun) nodes.push(...planStepNodes(input.planRun))
  nodes.push(...approvalNodes(input.approvals))
  nodes.push(...memberNodes(input))
  return nodes
}

/** 运行级状态（视图头部展示「运行中 / 已暂停 / 部分完成…」，同样原样取自后端）。 */
export function planRunStatusLabelKey(status: PlanRunStatus): string {
  return `chat.planRun.status.${status}`
}
