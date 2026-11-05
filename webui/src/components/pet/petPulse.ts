/**
 * 桌宠的编排脉冲（纯函数，可单测）。
 *
 * 数据只有一个来源：网关已经在发的 `session.event.progress` 帧里
 * `kind: "orchestration"` 的那一支。这里只做「跑几路 / 等几路 / 败几路」的计数，
 * 不猜、不补、不把缺失字段当 0：
 *   · 没收到帧 → runs 为空 → 桌宠不显示任何编队信号；
 *   · 终态帧丢失 → run 仍记 running，直到 `prunePetPulse` 按 TTL 收口；
 *   · 产线（`engine: "line"`）有自己回执面，这里直接忽略（与泳道卡同一口径）。
 *
 * 状态词表复用 `features/formation/types` 的 `AgentStatus`，保证桌宠的迷你编队
 * 与 M3 组织视图说同一种语言（running / waiting / failed / done / queued）。
 */

import type { AgentStatus } from '@/features/formation/types'

export type PetMemberStatus = 'running' | 'ok' | 'error'
export type PetRunStatus = 'running' | 'completed' | 'failed'

export interface PetPulseMember {
  id: string
  label: string
  status: PetMemberStatus
}

export interface PetPulseRun {
  runId: string
  form: string
  goal: string
  status: PetRunStatus
  startedAtMs: number
  endedAtMs: number | null
  members: PetPulseMember[]
}

export interface PetPulseState {
  runs: PetPulseRun[]
}

/** 最多保留的 run 数：桌宠只展示最近几路，不为历史无限增长内存。 */
export const PET_PULSE_MAX_RUNS = 8
/** 单个 run 最多保留的成员数。 */
export const PET_PULSE_MAX_MEMBERS = 12
/** 终态 run 在桌宠上继续可见的时长（给用户一个「刚结束」的收尾窗口）。 */
export const PET_PULSE_ENDED_TTL_MS = 45_000

export function emptyPetPulse(): PetPulseState {
  return { runs: [] }
}

export function memberStatusToFormation(status: PetMemberStatus): AgentStatus {
  if (status === 'ok') return 'done'
  if (status === 'error') return 'failed'
  return 'running'
}

function text(value: unknown): string {
  return typeof value === 'string' ? value.trim() : ''
}

function cloneRun(run: PetPulseRun): PetPulseRun {
  return { ...run, members: run.members.map((member) => ({ ...member })) }
}

function sortedRuns(runs: PetPulseRun[]): PetPulseRun[] {
  return [...runs].sort((a, b) => b.startedAtMs - a.startedAtMs).slice(0, PET_PULSE_MAX_RUNS)
}

/**
 * 归约一帧编排进度；返回原 state 表示该帧无关或无需改动（利于浅比较）。
 * 幂等：重连重放同一帧不会重复计数。
 */
export function reducePetPulse(
  state: PetPulseState,
  payload: unknown,
  atMs: number,
): PetPulseState {
  if (!payload || typeof payload !== 'object') return state
  const frame = payload as Record<string, unknown>
  if (frame.kind !== 'orchestration') return state
  if (frame.engine === 'line') return state
  const phase = text(frame.phase)
  const runId = text(frame.runId)
  if (!phase || !runId) return state

  const runs = state.runs.map(cloneRun)
  const index = runs.findIndex((run) => run.runId === runId)
  const memberId = text(frame.memberId)

  if (phase === 'run_started') {
    if (index >= 0) {
      const run = runs[index]
      // 重放不得把已落定的终态改回 running。
      run.form = text(frame.form) || run.form
      run.goal = text(frame.goal) || run.goal
      return state
    }
    runs.push({
      runId,
      form: text(frame.form) || 'swarm',
      goal: text(frame.goal),
      status: 'running',
      startedAtMs: atMs,
      endedAtMs: null,
      members: [],
    })
    return { runs: sortedRuns(runs) }
  }

  if (index < 0) return state
  const run = runs[index]
  if (run.status !== 'running' && phase !== 'run_failed' && phase !== 'run_completed') {
    // 终态之后的迟到帧（重放 / 乱序）不得再制造「运行中」的假成员。
    return state
  }

  if (phase === 'member_started') {
    if (!memberId || run.members.some((member) => member.id === memberId)) return state
    run.members = [
      ...run.members,
      {
        id: memberId,
        label: text(frame.roleLabel) || text(frame.role) || memberId.slice(0, 8),
        status: 'running' as const,
      },
    ].slice(-PET_PULSE_MAX_MEMBERS)
    return { runs: sortedRuns(runs) }
  }

  if (phase === 'member_completed') {
    const status: PetMemberStatus = frame.ok === false ? 'error' : 'ok'
    const member = run.members.find((item) => item.id === memberId)
    if (member) {
      member.status = status
      return { runs: sortedRuns(runs) }
    }
    return state
  }

  if (phase === 'run_completed') {
    const ok = frame.ok !== false
    run.status = ok ? 'completed' : 'failed'
    run.endedAtMs = atMs
    run.members = run.members.map((member) =>
      member.status === 'running' ? { ...member, status: ok ? 'ok' : 'error' } : member,
    )
    return { runs: sortedRuns(runs) }
  }

  if (phase === 'run_failed') {
    run.status = 'failed'
    run.endedAtMs = atMs
    run.members = run.members.map((member) =>
      member.status === 'running' ? { ...member, status: 'error' } : member,
    )
    return { runs: sortedRuns(runs) }
  }

  // member_thinking / tool_call / tool_result / lead_synthesizing 不改计数。
  return state
}

/** 清掉超过 TTL 的终态 run；running 不按年龄清理（长任务可能真的跑很久）。 */
export function prunePetPulse(
  state: PetPulseState,
  nowMs: number,
  ttlMs = PET_PULSE_ENDED_TTL_MS,
): PetPulseState {
  const kept = state.runs.filter(
    (run) => run.endedAtMs === null || nowMs - run.endedAtMs <= ttlMs,
  )
  if (kept.length === state.runs.length) return state
  return { runs: kept }
}

export interface PetPulseSummary {
  runs: PetPulseRun[]
  runningRuns: number
  completedRuns: number
  failedRuns: number
  runningMembers: number
  doneMembers: number
  failedMembers: number
  /** 待审批是全局口径（app store 的 pendingApprovals），不是每个 run 单独统计。 */
  waitingApprovals: number
  /** 是否有任何值得显示的信号（运行 / 等待 / 失败）。 */
  hasSignal: boolean
}

export function summarizePetPulse(
  state: PetPulseState,
  waitingApprovals = 0,
): PetPulseSummary {
  let runningRuns = 0
  let completedRuns = 0
  let failedRuns = 0
  let runningMembers = 0
  let doneMembers = 0
  let failedMembers = 0
  for (const run of state.runs) {
    if (run.status === 'running') runningRuns += 1
    else if (run.status === 'completed') completedRuns += 1
    else failedRuns += 1
    for (const member of run.members) {
      if (member.status === 'running') runningMembers += 1
      else if (member.status === 'ok') doneMembers += 1
      else failedMembers += 1
    }
  }
  const waiting = Number.isFinite(waitingApprovals) ? Math.max(0, Math.trunc(waitingApprovals)) : 0
  return {
    runs: state.runs,
    runningRuns,
    completedRuns,
    failedRuns,
    runningMembers,
    doneMembers,
    failedMembers,
    waitingApprovals: waiting,
    hasSignal: runningRuns > 0 || failedRuns > 0 || waiting > 0,
  }
}

/**
 * 桌宠身上的极简状态条文案：只列非零项，全部为零时返回空串（组件据此整块不渲染）。
 * 例：`⚡ 3 跑 · ⏳ 1 待批 · ✕ 1 败`
 */
export function pulseChipText(summary: PetPulseSummary): string {
  const parts: string[] = []
  if (summary.runningMembers > 0) parts.push(`⚡ ${summary.runningMembers} 跑`)
  else if (summary.runningRuns > 0) parts.push(`⚡ ${summary.runningRuns} 路`)
  if (summary.waitingApprovals > 0) parts.push(`⏳ ${summary.waitingApprovals} 待批`)
  const failed = summary.failedMembers || summary.failedRuns
  if (failed > 0) parts.push(`✕ ${failed} 败`)
  return parts.join(' · ')
}
