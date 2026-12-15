/**
 * Projection of the real `run.liveness` card into a task-row view model.
 *
 * Contract source: core/src/harness/liveness.rs `run_card`.
 * - six liveness states only; an unparseable raw state becomes display-only `unknown`
 * - `state` (is it moving) and `verdict` (was it accepted) stay separate axes
 * - missing values remain null. No zero, 100%, step title or failure is inferred
 * - clock age never changes the liveness state
 */

export const RUN_LIVENESS_STATES = [
  'queued',
  'running',
  'stalled',
  'blocked',
  'failed',
  'succeeded',
] as const

export type RunLivenessState = (typeof RUN_LIVENESS_STATES)[number]
export type RunRowState = RunLivenessState | 'unknown'

export interface RunStepProjection {
  step: number
  stepsTotal: number | null
  label: string
}

export interface RunRow {
  /** Original card, retained only for narrowly-scoped event patching. */
  raw: Record<string, unknown> | null
  rawState: unknown
  state: RunRowState
  runId: string | null
  kind: string | null
  badge: string | null
  verdict: string | null
  startedAtMs: number | null
  endedAtMs: number | null
  elapsedMs: number | null
  lastHeartbeatAtMs: number | null
  lastActivityAtMs: number | null
  step: number | null
  stepsTotal: number | null
  stallCode: string | null
  stallReason: string | null
  noEvidence: boolean | null
  evidence: Record<string, unknown> | null
  actions: string[]
  /** `at_ms` of the newest applied event; this is not a heartbeat timestamp. */
  lastPatchAtMs: number | null
  /** Run-level verdict only. It does not attest task/brief acceptance or side effects. */
  canClaimComplete: boolean
}

function record(value: unknown): Record<string, unknown> | null {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
    ? value as Record<string, unknown>
    : null
}

function finiteNumber(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null
}

function nonNegativeNumber(value: unknown): number | null {
  const n = finiteNumber(value)
  return n !== null && n >= 0 ? n : null
}

function nonEmptyString(value: unknown): string | null {
  return typeof value === 'string' && value.length > 0 ? value : null
}

export function normalizeRunCard(raw: unknown): RunRow {
  const value = record(raw)
  // Non-object input itself is the raw value; object with no state key is null.
  const rawState = value ? (value.state ?? null) : raw
  const state = value && typeof rawState === 'string'
    && (RUN_LIVENESS_STATES as readonly string[]).includes(rawState)
    ? rawState as RunLivenessState
    : 'unknown'
  const verdict = nonEmptyString(value?.verdict)
  const evidence = record(value?.evidence)
  return {
    raw: value,
    rawState,
    state,
    runId: nonEmptyString(value?.runId),
    kind: nonEmptyString(value?.kind),
    // The backend badge is useful only when the raw state itself is one of six.
    badge: state === 'unknown' ? null : nonEmptyString(value?.badge),
    verdict,
    startedAtMs: finiteNumber(value?.startedAtMs),
    endedAtMs: finiteNumber(value?.endedAtMs),
    elapsedMs: nonNegativeNumber(value?.elapsedMs),
    lastHeartbeatAtMs: finiteNumber(value?.lastHeartbeatAtMs),
    lastActivityAtMs: finiteNumber(value?.lastActivityAtMs),
    step: nonNegativeNumber(value?.step),
    stepsTotal: nonNegativeNumber(value?.stepsTotal),
    stallCode: nonEmptyString(value?.stallCode),
    stallReason: nonEmptyString(value?.stallReason),
    noEvidence: typeof value?.noEvidence === 'boolean' ? value.noEvidence : null,
    evidence,
    actions: Array.isArray(value?.actions)
      ? value.actions.filter((action): action is string => typeof action === 'string')
      : [],
    lastPatchAtMs: null,
    canClaimComplete: state === 'succeeded' && verdict === 'passed',
  }
}

export function heartbeatAgeMs(row: RunRow, nowMs: number): number | null {
  if (row.lastHeartbeatAtMs === null || !Number.isFinite(nowMs)) return null
  return Math.max(0, nowMs - row.lastHeartbeatAtMs)
}

/**
 * Live elapsed uses `endedAtMs ?? nowMs`; a server-computed elapsed is the
 * fallback only when startedAtMs is absent. Never substitutes 0 for missing data.
 */
export function elapsedMsAt(row: RunRow, nowMs: number): number | null {
  if (row.startedAtMs !== null && Number.isFinite(nowMs)) {
    const end = row.endedAtMs ?? nowMs
    return Math.max(0, end - row.startedAtMs)
  }
  return row.elapsedMs
}

export function currentStep(row: RunRow): RunStepProjection | null {
  if (row.step === null) return null
  return {
    step: row.step,
    stepsTotal: row.stepsTotal,
    label: row.stepsTotal === null ? String(row.step) : `${row.step}/${row.stepsTotal}`,
  }
}

/**
 * Patch an existing row with `session.event.run_liveness`.
 *
 * That event intentionally lacks started/elapsed/step/heartbeat fields. Missing
 * keys therefore leave the previous card values untouched. An event alone never
 * creates a row because it cannot supply a complete run identity/projection.
 */
export function applyLivenessEvent(row: RunRow | null, rawEvent: unknown): RunRow | null {
  if (!row || !row.raw) return null
  const event = record(rawEvent)
  if (!event) return row

  const eventRunId = nonEmptyString(event.run_id ?? event.runId)
  if (eventRunId && row.runId && eventRunId !== row.runId) return row

  const atMs = finiteNumber(event.at_ms ?? event.atMs)
  if (atMs !== null && row.lastPatchAtMs !== null && atMs < row.lastPatchAtMs) return row

  const patch: Record<string, unknown> = { ...row.raw }
  if (event.state !== undefined) patch.state = event.state
  if (event.badge !== undefined) patch.badge = event.badge
  if (event.code !== undefined) patch.stallCode = event.code
  if (event.reason !== undefined) patch.stallReason = event.reason
  if (event.evidence !== undefined) patch.evidence = event.evidence

  const next = normalizeRunCard(patch)
  next.lastPatchAtMs = atMs ?? row.lastPatchAtMs
  return next
}
