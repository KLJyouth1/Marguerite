import type { OrchestrationMember, OrchestrationRun } from '@/composables/chat/useOrchestrationRuns'
import { resolveBlockedOn, type BlockedResolution } from '@/utils/orchestrationBlocked'

/**
 * 后台 run 卡片的活性投影。
 *
 * 这里只读取既有编排快照：不订阅心跳、不估算进度、不把耗时或缺省时间补成 0。
 * 工具的 `at` 是聚合层已经格式化的本地时间字符串；started/ended 是 epoch ms，
 * 两类值分开保留，调用方不得把展示字符串伪装成可比较的时间戳。
 */

export type RunBlockedState = 'absent' | 'empty' | 'present'
export type RunErrorState = 'absent' | 'empty' | 'present'

export interface RunBlocker {
  scope: 'run' | 'member'
  memberId: string
  memberLabel: string
  state: Exclude<RunBlockedState, 'absent'>
  resolution: BlockedResolution
}

export type RunActivity =
  | { source: 'ended', atMs: number }
  | { source: 'tool', at: string }
  | { source: 'started', atMs: number }

function positiveTime(value: unknown): number | null {
  if (typeof value !== 'number' || !Number.isFinite(value) || value <= 0) return null
  return Number.isNaN(new Date(value).getTime()) ? null : value
}

function nonEmptyText(value: unknown): string {
  return typeof value === 'string' ? value.trim() : ''
}

/**
 * 运行中允许使用父级统一 ticker 的 now；终态没有 endedAtMs 时返回 null，
 * 不能用当前时间让一个已经结束的 run 的耗时继续增长。
 */
export function runElapsedSeconds(run: OrchestrationRun, now: number): number | null {
  const started = positiveTime(run.startedAtMs)
  if (started === null) return null
  let ended = positiveTime(run.endedAtMs)
  if (ended === null && run.status === 'running') ended = positiveTime(now)
  if (ended === null) return null
  return Math.max(0, Math.round((ended - started) / 1000))
}

export interface RunCurrentStep {
  kind: 'tool' | 'member'
  label: string
  memberId: string
  memberLabel: string
}

/** 最后一个仍在运行的工具优先；没有时回退到最后一个 running 成员。 */
export function currentRunStep(run: OrchestrationRun): RunCurrentStep | null {
  const members = Array.isArray(run.members) ? run.members : []
  for (let mi = members.length - 1; mi >= 0; mi -= 1) {
    const member = members[mi]
    const tools = Array.isArray(member?.tools) ? member.tools : []
    for (let ti = tools.length - 1; ti >= 0; ti -= 1) {
      const tool = tools[ti]
      const label = nonEmptyText(tool?.tool)
      if (tool?.status === 'running' && label) {
        return {
          kind: 'tool',
          label,
          memberId: member.id,
          memberLabel: memberLabel(member),
        }
      }
    }
  }
  for (let mi = members.length - 1; mi >= 0; mi -= 1) {
    const member = members[mi]
    if (member?.status === 'running') {
      return {
        kind: 'member',
        label: nonEmptyText(member.task) || memberLabel(member),
        memberId: member.id,
        memberLabel: memberLabel(member),
      }
    }
  }
  return null
}

function memberLabel(member: OrchestrationMember): string {
  return nonEmptyText(member?.roleLabel) || nonEmptyText(member?.role) || member?.id || '—'
}

/**
 * 最后活动只采用真实 ended、工具自带 at、已知 started。
 * 没有任何时间证据时返回 null；elapsedMs 是时长，不能反推某个时刻。
 */
export function lastRunActivity(run: OrchestrationRun): RunActivity | null {
  const ended = positiveTime(run.endedAtMs)
  if (ended !== null) return { source: 'ended', atMs: ended }

  const members = Array.isArray(run.members) ? run.members : []
  for (let mi = members.length - 1; mi >= 0; mi -= 1) {
    const tools = Array.isArray(members[mi]?.tools) ? members[mi].tools : []
    for (let ti = tools.length - 1; ti >= 0; ti -= 1) {
      const at = nonEmptyText(tools[ti]?.at)
      if (at) return { source: 'tool', at }
    }
  }

  const starts = [
    positiveTime(run.startedAtMs),
    ...members.map(member => positiveTime(member?.startedAtMs)),
  ].filter((value): value is number => value !== null)
  if (starts.length) return { source: 'started', atMs: Math.max(...starts) }
  return null
}

/** `blockedOn` 缺键 / null / undefined = absent；{} 或空 code = empty；有可识别内容 = present。 */
function blockerFrom(raw: unknown, scope: RunBlocker['scope'], member?: OrchestrationMember): RunBlocker | null {
  const resolution = resolveBlockedOn(raw)
  if (!resolution) return null
  const empty = resolution.code === 'unknown' && !resolution.rawCode
  return {
    scope,
    memberId: member?.id ?? '',
    memberLabel: member ? memberLabel(member) : '',
    state: empty ? 'empty' : 'present',
    resolution,
  }
}

export function runBlockers(run: OrchestrationRun): RunBlocker[] {
  const blockers: RunBlocker[] = []
  const runExtra = run as OrchestrationRun & { blockedOn?: unknown }
  if ('blockedOn' in runExtra) {
    const runBlocker = blockerFrom(runExtra.blockedOn, 'run')
    if (runBlocker) blockers.push(runBlocker)
  }
  for (const member of Array.isArray(run.members) ? run.members : []) {
    if (!member || typeof member !== 'object' || !('blockedOn' in member)) continue
    const raw = (member as OrchestrationMember & { blockedOn?: unknown }).blockedOn
    const memberBlocker = blockerFrom(raw, 'member', member)
    if (memberBlocker) blockers.push(memberBlocker)
  }
  return blockers
}

export function runBlockedState(run: OrchestrationRun): RunBlockedState {
  const blockers = runBlockers(run)
  if (!blockers.length) return 'absent'
  return blockers.some(blocker => blocker.state === 'present') ? 'present' : 'empty'
}

/** error 缺键/null = absent；空字符串 = empty；非空原句 = present。 */
export function runErrorState(run: OrchestrationRun): RunErrorState {
  if (!('error' in run) || run.error === null || run.error === undefined) return 'absent'
  return nonEmptyText(run.error) ? 'present' : 'empty'
}
