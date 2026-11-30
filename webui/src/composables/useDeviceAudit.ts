/**
 * useDeviceAudit.ts — Marguerite 设备操控的审计台账。
 *
 * 设计见 docs/design/device-control-2026-11-30.md §4.5。
 *
 * 诚实规则（测试覆盖）：
 * - 台账只记**真实发生**的操作：条目只能由两种真实来源产生——
 *   (a) 后端命令的真实返回（`recordFromResult`，要求带执行结果）；
 *   (b) 用户真实点的按钮（`recordUserEvent`，如接管/停止/拒绝审批）；
 *   没有返回结果的动作记为 `not-executed`，绝不写成 `done`；
 * - `done` 的硬证据是真实后端返回 + L2/L3 的审批记录 id：
 *   L2/L3 的 `done` 没有审批记录会被 `isHonestEntry` 降级为
 *   `not-executed`；`denied` 必须写清原因；
 * - 截图是存证完整性，不是 `done` 的生死线：无截图的 `done` 保留，
 *   但 `evidenceGaps` 会标出“无截图存证”，界面原样展示该标注，
 *   不拿占位图冒充，也不把真实成功降级（文件类动作以后端返回的
 *   校验数据——新大小、回收站路径——为证，截图由宿主按需补）；
 * - 回放是只看不重做：`replayEntry` 只返回当时截图与动作描述的展示
 *   数据，绝不重新执行那个动作；
 * - 台账是追加式（append-only）：`appendEntry` 只加不改；上限 200 条，
 *   超了丢最旧的，不静默改写历史。
 */
import { computed, ref } from 'vue'
import type { ComputedRef, Ref } from 'vue'
import type { DeviceAction, DeviceRiskTier } from './useDeviceControl'
import { escalatedTier } from './useDeviceControl'

export type DeviceAuditResult =
  | 'done'
  | 'failed'
  | 'denied'
  | 'stopped'
  | 'not-executed'

export type DeviceAuditSource = 'user' | 'agent'

export interface DeviceAuditEntry {
  id: string
  /** ISO 时间戳。 */
  at: string
  action: DeviceAction
  tier: DeviceRiskTier
  result: DeviceAuditResult
  source: DeviceAuditSource
  /** 审批记录 id；无审批的动作（L0/L1）为 null。 */
  approvalId: string | null
  /** 操作前截图（本地路径）；无则 null，不拿占位图冒充。 */
  screenshotBefore: string | null
  /** 操作后截图（本地路径）；无则 null。 */
  screenshotAfter: string | null
  detail: string
}

/** 台账上限：只保留最近的条目，避免无界增长。 */
export const DEVICE_AUDIT_LIMIT = 200

export function auditResultLabel(result: DeviceAuditResult): string {
  switch (result) {
    case 'done':
      return '已完成'
    case 'failed':
      return '失败'
    case 'denied':
      return '已拒绝'
    case 'stopped':
      return '已停止'
    case 'not-executed':
      return '未执行'
  }
}

/**
 * 条目是否诚实：
 * - `done` 且分级为 L2/L3 时，必须有审批记录 id，否则降级；
 * - `denied` 的条目必须写清原因（detail 非空），否则降级。
 * 截图缺失不是不诚实：见 `evidenceGaps`（只标注，不降级）。
 * 降级 = 返回 `not-executed` 的新条目（原条目不动，由调用方决定是否记入）。
 */
export function isHonestEntry(entry: DeviceAuditEntry): boolean {
  if (entry.result !== 'done') {
    if (entry.result === 'denied' && entry.detail.trim().length === 0) return false
    return true
  }
  if ((entry.tier === 'L2' || entry.tier === 'L3') && entry.approvalId === null) {
    return false
  }
  return true
}

/** 存证缺口（只标注，不降级）：L1 以上动作的 done 没有截图时返回缺口说明。 */
export function evidenceGaps(entry: DeviceAuditEntry): string[] {
  if (entry.result !== 'done') return []
  if (
    entry.tier !== 'L0' &&
    entry.screenshotBefore === null &&
    entry.screenshotAfter === null
  ) {
    return ['无截图存证']
  }
  return []
}

/** 不诚实的 `done` 降级为 `not-executed`，并在 detail 里写清原因。 */
export function downgradeDishonestEntry(entry: DeviceAuditEntry): DeviceAuditEntry {
  if (isHonestEntry(entry)) return entry
  return {
    ...entry,
    result: 'not-executed',
    detail: `${entry.detail}（降级：缺少完成证据——无审批记录或拒绝未写原因，不记为已完成）`,
  }
}

/**
 * 由后端命令的真实返回建条目。
 * `executed` 为 false（门禁拒绝 / invoke 失败 / 超时）时记 `not-executed`，
 * 绝不写成 `done`；`backendOk` 为 false 时记 `failed`。
 */
export function entryFromResult(
  action: DeviceAction,
  executed: boolean,
  backendOk: boolean,
  detail: string,
  extra: {
    approvalId?: string | null
    screenshotBefore?: string | null
    screenshotAfter?: string | null
  } = {},
): DeviceAuditEntry {
  const result: DeviceAuditResult = !executed
    ? 'not-executed'
    : backendOk
      ? 'done'
      : 'failed'
  return downgradeDishonestEntry({
    id: `audit-${Date.now()}-${Math.floor(Math.random() * 1_000_000)}`,
    at: new Date().toISOString(),
    action,
    tier: escalatedTier(action),
    result,
    source: 'agent',
    approvalId: extra.approvalId ?? action.approvalId ?? null,
    screenshotBefore: extra.screenshotBefore ?? null,
    screenshotAfter: extra.screenshotAfter ?? null,
    detail,
  })
}

/** 由用户真实点的按钮建条目（接管/停止/拒绝审批等用户动作）。 */
export function entryFromUserEvent(
  label: string,
  detail: string,
  result: DeviceAuditResult = 'done',
): DeviceAuditEntry {
  return {
    id: `audit-${Date.now()}-${Math.floor(Math.random() * 1_000_000)}`,
    at: new Date().toISOString(),
    action: { kind: 'window-list', target: '—', label },
    tier: 'L0',
    result,
    source: 'user',
    approvalId: null,
    screenshotBefore: null,
    screenshotAfter: null,
    detail,
  }
}

/** 追加式记入：只加不改；超上限丢最旧的。 */
export function appendEntry(
  entries: DeviceAuditEntry[],
  entry: DeviceAuditEntry,
): DeviceAuditEntry[] {
  return [...entries, entry].slice(-DEVICE_AUDIT_LIMIT)
}

export function filterEntries(
  entries: DeviceAuditEntry[],
  filter: { tier?: DeviceRiskTier | null; result?: DeviceAuditResult | null },
): DeviceAuditEntry[] {
  return entries.filter(
    (e) =>
      (filter.tier == null || e.tier === filter.tier) &&
      (filter.result == null || e.result === filter.result),
  )
}

export function summarizeLedger(entries: DeviceAuditEntry[]): {
  total: number
  done: number
  failed: number
  denied: number
  stopped: number
  notExecuted: number
} {
  const summary = { total: entries.length, done: 0, failed: 0, denied: 0, stopped: 0, notExecuted: 0 }
  for (const e of entries) {
    if (e.result === 'done') summary.done += 1
    else if (e.result === 'failed') summary.failed += 1
    else if (e.result === 'denied') summary.denied += 1
    else if (e.result === 'stopped') summary.stopped += 1
    else summary.notExecuted += 1
  }
  return summary
}

/**
 * 回放数据：只看不重做。返回当时截图与动作描述的展示数据；
 * 没有截图时 `screenshots` 为空数组，界面显示“无截图存证”，
 * 绝不拿占位图冒充。
 */
export function replayEntry(entry: DeviceAuditEntry): {
  title: string
  detail: string
  screenshots: string[]
  tier: DeviceRiskTier
  result: DeviceAuditResult
  at: string
} {
  const screenshots: string[] = []
  if (entry.screenshotBefore) screenshots.push(entry.screenshotBefore)
  if (entry.screenshotAfter) screenshots.push(entry.screenshotAfter)
  return {
    title: entry.action.label,
    detail: entry.detail,
    screenshots,
    tier: entry.tier,
    result: entry.result,
    at: entry.at,
  }
}

// ---------------------------------------------------------------------------
// 响应式 composable
// ---------------------------------------------------------------------------

export interface UseDeviceAudit {
  entries: Ref<DeviceAuditEntry[]>
  summary: ComputedRef<ReturnType<typeof summarizeLedger>>
  recordFromResult: (
    action: DeviceAction,
    executed: boolean,
    backendOk: boolean,
    detail: string,
    extra?: {
      approvalId?: string | null
      screenshotBefore?: string | null
      screenshotAfter?: string | null
    },
  ) => DeviceAuditEntry
  recordUserEvent: (label: string, detail: string, result?: DeviceAuditResult) => DeviceAuditEntry
  clear: () => void
}

export function useDeviceAudit(): UseDeviceAudit {
  const entries = ref<DeviceAuditEntry[]>([])
  const summary = computed(() => summarizeLedger(entries.value))

  function recordFromResult(
    action: DeviceAction,
    executed: boolean,
    backendOk: boolean,
    detail: string,
    extra: {
      approvalId?: string | null
      screenshotBefore?: string | null
      screenshotAfter?: string | null
    } = {},
  ): DeviceAuditEntry {
    const entry = entryFromResult(action, executed, backendOk, detail, extra)
    entries.value = appendEntry(entries.value, entry)
    return entry
  }

  function recordUserEvent(
    label: string,
    detail: string,
    result: DeviceAuditResult = 'done',
  ): DeviceAuditEntry {
    const entry = entryFromUserEvent(label, detail, result)
    entries.value = appendEntry(entries.value, entry)
    return entry
  }

  function clear(): void {
    entries.value = []
  }

  return { entries, summary, recordFromResult, recordUserEvent, clear }
}
