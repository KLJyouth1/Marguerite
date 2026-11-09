/**
 * 会话执行时间轴的纯数据模型。
 *
 * 事件只来自后端 `sessions.timeline`：前端不做「按时间猜」的二次加工，
 * 也不把模型文本变成时间轴节点。这里的函数只负责归一、分道与坐标换算。
 */

export type TimelineLaneId = 'tool' | 'orchestration' | 'approval' | 'failure' | 'change' | 'config'

export interface SessionTimelineEvent {
  id: string
  kind: string
  lane: TimelineLaneId
  ts: number
  at: string
  label: string
  status: string
  detail: string
  source: string
  tool: string | null
  path: string | null
  elapsedMs: number | null
  runId: string | null
  nodeId: string | null
}

export interface TimelineCounts {
  events: number
  byKind: Record<string, number>
}

export interface TimelineScopeTotals extends TimelineCounts {
  returned?: number
  truncated?: boolean
  excludedByRange?: number
}

export interface TimelineCapabilities {
  view: boolean
  revert: boolean
  rerun: boolean
  rerunReason: string
}

export interface SessionTimelineResponse {
  ok: boolean
  events: SessionTimelineEvent[]
  totals: TimelineCounts
  scopeTotals: TimelineScopeTotals
  scope: {
    scoped: boolean
    sinceMs: number | null
    untilMs: number | null
  }
  capabilities: TimelineCapabilities
  error?: string
  code?: string
  sources?: Record<string, unknown>
  empty?: boolean
}

export const TIMELINE_LANES: Array<{ id: TimelineLaneId, labelKey: string }> = [
  { id: 'tool', labelKey: 'chat.timeline.lane.tool' },
  { id: 'orchestration', labelKey: 'chat.timeline.lane.orchestration' },
  { id: 'approval', labelKey: 'chat.timeline.lane.approval' },
  { id: 'failure', labelKey: 'chat.timeline.lane.failure' },
  { id: 'change', labelKey: 'chat.timeline.lane.change' },
  { id: 'config', labelKey: 'chat.timeline.lane.config' },
]

const LANE_IDS = new Set<string>(TIMELINE_LANES.map(lane => lane.id))

function asRecord(value: unknown): Record<string, unknown> | null {
  return value && typeof value === 'object' && !Array.isArray(value)
    ? value as Record<string, unknown>
    : null
}

function text(value: unknown): string {
  return typeof value === 'string' ? value : ''
}

function nullableText(value: unknown): string | null {
  const out = text(value).trim()
  return out || null
}

function finiteNumber(value: unknown): number | null {
  if (value === null || value === undefined) return null
  const n = Number(value)
  return Number.isFinite(n) ? n : null
}

function countMap(value: unknown): Record<string, number> {
  const record = asRecord(value)
  if (!record) return {}
  const out: Record<string, number> = {}
  for (const [key, raw] of Object.entries(record)) {
    const n = Number(raw)
    if (Number.isFinite(n) && n >= 0) out[key] = Math.floor(n)
  }
  return out
}

function normalizeEvent(raw: unknown): SessionTimelineEvent | null {
  const row = asRecord(raw)
  if (!row) return null
  const ts = finiteNumber(row.ts)
  if (ts === null) return null
  const laneRaw = text(row.lane)
  const lane: TimelineLaneId = LANE_IDS.has(laneRaw)
    ? laneRaw as TimelineLaneId
    : 'tool'
  const id = text(row.id).trim()
  if (!id) return null
  return {
    id,
    kind: text(row.kind) || 'tool',
    lane,
    ts,
    at: text(row.at),
    label: text(row.label) || text(row.kind) || id,
    status: text(row.status) || 'unknown',
    detail: text(row.detail),
    source: text(row.source) || 'unknown',
    tool: nullableText(row.tool),
    path: nullableText(row.path),
    elapsedMs: finiteNumber(row.elapsedMs),
    runId: nullableText(row.runId),
    nodeId: nullableText(row.nodeId),
  }
}

/** 后端响应归一；`ok:false` 时保留错误码，由调用方如实展示。 */
export function normalizeTimelineResponse(raw: unknown): SessionTimelineResponse {
  const row = asRecord(raw)
  const emptyCounts: TimelineCounts = { events: 0, byKind: {} }
  if (!row) {
    return {
      ok: false,
      events: [],
      totals: emptyCounts,
      scopeTotals: { ...emptyCounts },
      scope: { scoped: false, sinceMs: null, untilMs: null },
      capabilities: { view: false, revert: false, rerun: false, rerunReason: '' },
      error: '响应不是对象',
    }
  }
  const events = Array.isArray(row.events)
    ? row.events.map(normalizeEvent).filter((event): event is SessionTimelineEvent => event !== null)
    : []
  const totals = asRecord(row.totals)
  const scopeTotals = asRecord(row.scopeTotals)
  const scope = asRecord(row.scope)
  const capabilities = asRecord(row.capabilities)
  return {
    ok: row.ok !== false,
    events,
    totals: {
      events: finiteNumber(totals?.events) ?? events.length,
      byKind: countMap(totals?.byKind),
    },
    scopeTotals: {
      events: finiteNumber(scopeTotals?.events) ?? events.length,
      byKind: countMap(scopeTotals?.byKind),
      returned: finiteNumber(scopeTotals?.returned) ?? events.length,
      truncated: scopeTotals?.truncated === true,
      excludedByRange: finiteNumber(scopeTotals?.excludedByRange) ?? 0,
    },
    scope: {
      scoped: scope?.scoped === true,
      sinceMs: finiteNumber(scope?.sinceMs),
      untilMs: finiteNumber(scope?.untilMs),
    },
    capabilities: {
      view: capabilities?.view === true,
      revert: capabilities?.revert === true,
      rerun: capabilities?.rerun === true,
      rerunReason: text(capabilities?.rerunReason),
    },
    error: text(row.error) || undefined,
    code: text(row.code) || undefined,
    sources: asRecord(row.sources) || undefined,
    empty: row.empty === true,
  }
}

export interface SelectionRange {
  sinceMs: number
  untilMs: number
}

export function eventsInRange(events: SessionTimelineEvent[], range: SelectionRange | null) {
  if (!range) return events
  return events.filter(event => event.ts >= range.sinceMs && event.ts <= range.untilMs)
}

/** 时间域：最早/最晚事件；只有一个事件时向后扩展 1 秒，避免宽度为 0。 */
export function timelineDomain(events: SessionTimelineEvent[]): { start: number, end: number } {
  if (events.length === 0) {
    const now = Date.now()
    return { start: now - 60_000, end: now }
  }
  let start = events[0].ts
  let end = events[0].ts
  for (const event of events) {
    if (event.ts < start) start = event.ts
    if (event.ts > end) end = event.ts
  }
  if (end <= start) end = start + 1_000
  return { start, end }
}

export function clampRange(start: number, end: number, domainStart: number, domainEnd: number): SelectionRange {
  const since = Math.min(domainEnd, Math.max(domainStart, Math.min(start, end)))
  const until = Math.max(domainStart, Math.min(domainEnd, Math.max(start, end)))
  return { sinceMs: since, untilMs: until }
}

export function zoomedPxPerSecond(zoom: number): number {
  return Math.min(60, Math.max(0.2, zoom))
}

/** 刻度间隔：随缩放自动选择「人类可读」档位（毫秒）。 */
export function tickIntervalMs(pxPerSecond: number): number {
  const targetPx = 96
  const candidates = [
    1_000, 5_000, 10_000, 30_000, 60_000, 300_000, 600_000,
    1_800_000, 3_600_000, 6 * 3_600_000, 12 * 3_600_000, 86_400_000,
  ]
  for (const candidate of candidates) {
    if (candidate / 1000 * pxPerSecond >= targetPx) return candidate
  }
  return candidates[candidates.length - 1]
}

export function formatTimelineClock(ts: number, withSeconds = true): string {
  const date = new Date(ts)
  if (!Number.isFinite(date.getTime())) return '—'
  const pad = (value: number) => String(value).padStart(2, '0')
  const base = `${pad(date.getHours())}:${pad(date.getMinutes())}`
  return withSeconds ? `${base}:${pad(date.getSeconds())}` : base
}

export function formatTimelineTime(ts: number): string {
  const date = new Date(ts)
  if (!Number.isFinite(date.getTime())) return '—'
  return date.toLocaleString()
}

export function formatElapsed(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms) || ms < 0) return ''
  if (ms < 1000) return `${Math.round(ms)}ms`
  const seconds = ms / 1000
  if (seconds < 60) return `${seconds < 10 ? seconds.toFixed(1) : Math.round(seconds)}s`
  return `${Math.floor(seconds / 60)}m ${Math.round(seconds % 60)}s`
}

/** 范围证据文案：后端返回的「范围内 / 全会话 / 排除」三个计数，不靠前端估算。 */
export function scopeEvidenceText(totals: TimelineCounts, scopeTotals: TimelineScopeTotals): string {
  const total = totals.events
  const inScope = scopeTotals.events
  const excluded = scopeTotals.excludedByRange ?? Math.max(0, total - inScope)
  return `${inScope}/${total} · 排除 ${excluded}`
}
