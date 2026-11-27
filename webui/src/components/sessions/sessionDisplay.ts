import i18n from '@/i18n'
import type { IconName } from '@/utils/icons'
import type { SessionItem } from '@/composables/useSessions'
import { sessionRelativeTime } from '@/utils/messageTime'

export interface SessionStatusBadge {
  label: string
  cls: string
}

export interface SessionAgentIdentity {
  kind: 'unknown' | 'known' | 'raw' | 'deleted'
  value: string
}

/** Only call an agent deleted after one authoritative agents.list succeeded. */
export function sessionAgentIdentity(
  id: string | null | undefined,
  agentNames: ReadonlyMap<string, string>,
  agentsLoaded: boolean,
): SessionAgentIdentity {
  const normalized = String(id || '').trim()
  if (!normalized || normalized === 'unknown') return { kind: 'unknown', value: '' }
  const known = agentNames.get(normalized)
  if (known) return { kind: 'known', value: known }
  return agentsLoaded
    ? { kind: 'deleted', value: normalized }
    : { kind: 'raw', value: normalized }
}

export type SessionStatusBadgeClasses = Partial<Record<
  'needsInput' | 'running' | 'queued' | 'failed' | 'timeout' | 'interrupted' | 'cancelled',
  string
>>

const DEFAULT_STATUS_CLASSES: Required<SessionStatusBadgeClasses> = {
  needsInput: 'is-needs-input',
  running: 'is-running',
  queued: 'is-queued',
  failed: 'is-failed',
  timeout: 'is-failed',
  interrupted: 'is-queued',
  cancelled: 'is-off',
}

export function sessionSurfaceIcon(item: SessionItem): IconName {
  if (item.sessionKind === 'cron') return 'cron'
  if (item.sessionKind === 'channel') return 'channels'
  if (item.sessionKind === 'task' || item.surface === 'subagent') return 'agents'
  if (item.sessionKind === 'chat') return 'chat'
  return 'sessions'
}

export function sessionStatusBadge(
  item: SessionItem,
  needsInput = false,
  classes: SessionStatusBadgeClasses = {},
): SessionStatusBadge | null {
  const t = i18n.global.t
  if (needsInput) {
    return {
      label: t('sessions.status.needsInput'),
      cls: classes.needsInput || DEFAULT_STATUS_CLASSES.needsInput,
    }
  }
  const map: Record<string, { labelKey: string; classKey: keyof SessionStatusBadgeClasses }> = {
    running: { labelKey: 'sessions.status.running', classKey: 'running' },
    queued: { labelKey: 'sessions.status.queued', classKey: 'queued' },
    failed: { labelKey: 'sessions.status.failed', classKey: 'failed' },
    timeout: { labelKey: 'sessions.status.timeout', classKey: 'timeout' },
    // `partial` = 回合跑完但未完整交付；它不是成功，必须像失败一样可见。
    partial: { labelKey: 'sessions.status.partial', classKey: 'failed' },
    interrupted: { labelKey: 'sessions.status.interrupted', classKey: 'interrupted' },
    cancelled: { labelKey: 'sessions.status.cancelled', classKey: 'cancelled' },
  }
  const entry = map[item.runStatus]
  if (!entry) return null
  const stoppedLabel =
    (item.runStatus === 'cancelled' || item.runStatus === 'interrupted') && item.runLabel
      ? item.runLabel
      : ''
  return {
    label: stoppedLabel || t(entry.labelKey),
    cls: classes[entry.classKey] || DEFAULT_STATUS_CLASSES[entry.classKey],
  }
}

/** 会话终止态的归一类别；`unavailable` = 后端没有给出终态（不得冒充正常结束）。 */
export type SessionTerminalKind =
  | 'completed'
  | 'failed'
  | 'timeout'
  | 'cancelled'
  | 'interrupted'
  | 'partial'
  | 'unknown'
  | 'unavailable'

export interface SessionTerminalView {
  kind: SessionTerminalKind
  /** 后端原始 terminalStatus；空串 = 后端未下发终态。 */
  status: string
  label: string
  /** 后端下发的 terminalMessage（或落库失败原因）；空串 = 没有原因。 */
  message: string
  atMs: number | null
  /** 终态是否来自后端的真实信号（false 时 UI 只能显示「不可用」）。 */
  visible: boolean
  source: 'live' | 'session' | 'none'
}

/** 把后端各种终态词表归一到可展示的类别；无法识别时返回 null（不猜）。 */
function terminalKindOf(status: string): SessionTerminalKind | null {
  switch (status.trim().toLowerCase()) {
    case 'succeeded':
    case 'success':
    case 'complete':
    case 'completed':
    case 'done':
    case 'ok':
    case 'passed':
      return 'completed'
    case 'failed':
    case 'error':
      return 'failed'
    case 'timeout':
    case 'timed_out':
      return 'timeout'
    case 'cancelled':
    case 'canceled':
    case 'aborted':
    case 'killed':
      return 'cancelled'
    case 'interrupted':
    case 'abandoned':
      return 'interrupted'
    case 'partial':
      return 'partial'
    default:
      return null
  }
}

const TERMINAL_LABEL_KEYS: Record<string, string> = {
  completed: 'sessions.terminalState.completed',
  failed: 'sessions.terminalState.failed',
  timeout: 'sessions.terminalState.timeout',
  cancelled: 'sessions.terminalState.cancelled',
  interrupted: 'sessions.terminalState.interrupted',
  partial: 'sessions.terminalState.partial',
}

function terminalLabel(kind: SessionTerminalKind, rawStatus = ''): string {
  const t = i18n.global.t
  if (kind === 'unavailable') return t('sessions.terminalState.unavailable')
  // 后端给了无法识别的词：原样展示它，比自己编一个状态诚实。
  if (kind === 'unknown') return rawStatus || t('sessions.terminalState.unavailable')
  return t(TERMINAL_LABEL_KEYS[kind])
}

/**
 * 会话终止态（列表行 / 检查器共用）。
 *
 * 数据来源优先级：
 * 1. `live.terminalStatus`（事件投影；DB 尚未收口时由它补位），消息取
 *    `live.terminalMessage` / `live.terminalAtMs`；
 * 2. 行级 `terminalStatus`（`turn_attempts` 落库事实），消息取 `failure.message`；
 * 3. 以上都没有、但后端明确记录了一次已收口且成功的回合
 *    （`attemptKnown === true` 且 `lastTask.status` 为成功词）→ 正常结束；
 * 4. 其余一律 `unavailable` —— 没有证据就不宣称「跑完了」。
 *
 * 运行中 / 排队中的会话不展示终态：上一轮的事件终态不能冒充本轮结果。
 */
export function sessionTerminalView(item: SessionItem): SessionTerminalView {
  const unavailable = (): SessionTerminalView => ({
    kind: 'unavailable',
    status: '',
    label: terminalLabel('unavailable'),
    message: '',
    atMs: null,
    visible: false,
    source: 'none',
  })
  if (item.runStatus === 'running' || item.runStatus === 'queued') return unavailable()

  const live = item.live || null
  const liveStatus = String(live?.terminalStatus || '').trim()
  const rawStatus = String(item.raw?.terminalStatus || item.raw?.terminal_status || '').trim()
  const status = liveStatus || rawStatus
  const source: SessionTerminalView['source'] = liveStatus ? 'live' : rawStatus ? 'session' : 'none'

  if (status) {
    const kind = terminalKindOf(status) || 'unknown'
    return {
      kind,
      status,
      label: terminalLabel(kind, status),
      message: (liveStatus ? String(live?.terminalMessage || '').trim() : '') || item.failure?.message || '',
      atMs: liveStatus
        ? live?.terminalAtMs ?? item.finishedAtMs ?? null
        : item.finishedAtMs ?? null,
      visible: true,
      source,
    }
  }

  const lastTask = item.raw?.last_task || item.raw?.lastTask || null
  const attemptKind = terminalKindOf(String(lastTask?.status || ''))
  if (item.attemptKnown === true && attemptKind) {
    return {
      kind: attemptKind,
      status: String(lastTask?.status || ''),
      label: terminalLabel(attemptKind),
      message: item.failure?.message || '',
      atMs: item.finishedAtMs ?? null,
      visible: true,
      // 证据来自行级回合记录，不是 live 投影。
      source: 'session',
    }
  }

  return unavailable()
}

/**
 * Shared relative-time formatter for every session ledger row (and any other
 * surface that lists sessions). Delegates to the single implementation in
 * `utils/messageTime.ts::sessionRelativeTime` (R65 收敛) so the ledger, the
 * sidebar and the inspect drawer cannot drift. Missing/invalid timestamps
 * render an em dash — the ledger's long-standing placeholder.
 */
export function formatRelativeTime(timestamp: number | null | undefined): string {
  if (!timestamp) return '—'
  const d = new Date(timestamp)
  if (isNaN(d.getTime())) return '—'
  return sessionRelativeTime(timestamp)
}

/** Back-compat alias; prefer {@link formatRelativeTime} for new call sites. */
export const sessionRelTime = formatRelativeTime

/**
 * Ledger title for a subagent row: "↳ Subagent · {parent title}" when the
 * parent title is known, otherwise a plain "↳ Subagent" so we never surface a
 * raw key. The arrow + label conveys lineage without rendering UUIDs.
 */
/**
 * 「fork 自」的父会话标题。父会话不在当前加载页里时返回空串 —— 调用方退回到
 * 不带名字的说明，而不是把原始会话键丢给用户看。
 */
export function forkSourceTitle(
  item: SessionItem,
  lookup: (key: string) => SessionItem | undefined,
): string {
  const key = String(item.parentSessionKey || '').trim()
  if (!key) return ''
  return String(lookup(key)?.title || '').trim()
}

export function subagentRowTitle(parentTitle: string | null | undefined): string {
  const t = i18n.global.t
  const parent = (parentTitle || '').trim()
  return parent
    ? `↳ ${t('sessions.ledger.subagentWithParent', { parent })}`
    : `↳ ${t('sessions.ledger.subagent')}`
}

export interface WorkspaceBadge {
  label: string
  cls: string
  icon: IconName
}

/** The resolved workspace root, as returned by `workspace.status`. */
export interface WorkspaceBadgeInput {
  root: string
  source: string
}

/**
 * Workspace root → status chip for the session inspect drawer.
 *
 * Only `bound` means file tools touch the user's real project; the other states
 * write into the app data dir (or a missing dir). Treating them as neutral
 * would hide the very condition that produced "why did this task fail" — hence
 * `alertTriangle` plus a distinct class for both non-bound states.
 */
export function workspaceBadge(status: WorkspaceBadgeInput): WorkspaceBadge {
  const t = i18n.global.t
  switch (status.source) {
    case 'bound':
      return { label: t('sessions.inspect.workspaceBound'), cls: 'is-bound', icon: 'folder' }
    case 'missing':
      return {
        label: t('sessions.inspect.workspaceMissing'),
        cls: 'is-missing',
        icon: 'alertTriangle',
      }
    default:
      return {
        label: t('sessions.inspect.workspaceUnbound'),
        cls: 'is-unbound',
        icon: 'alertTriangle',
      }
  }
}
