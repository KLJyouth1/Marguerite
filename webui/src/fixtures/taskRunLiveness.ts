/**
 * Real `run.liveness.list/get` card shapes, checked against
 * core/src/harness/liveness.rs `run_card` (json! fields around lines 2503-2549).
 *
 * These fixtures deliberately contain no `currentStepTitle`, `lastHeartbeat`
 * (without AtMs), inferred failure, or external-side-effect receipt fields.
 */
export const RUN_STARTED_AT_MS = 1_700_000_000_000
export const RUN_NOW_MS = RUN_STARTED_AT_MS + 65_000

const aliveEvidence = {
  proc: 'alive',
  procDetail: 'pid:4242',
  log: { mtime_ms: RUN_STARTED_AT_MS + 60_000, bytes: 2048, delta: 128 },
  files: { changed: 1, present: 2, max_mtime_ms: RUN_STARTED_AT_MS + 55_000 },
  tool: { ledger_rows: 3, delta: 1, last_state: 'ok' },
  observed_at: RUN_STARTED_AT_MS + 60_000,
}

export const runningCard = {
  runId: 'run-running',
  sessionId: 'session-a',
  kind: 'subagent',
  parentRunId: null,
  target: null,
  state: 'running',
  badge: 'green',
  isTerminal: false,
  verdict: 'unverified',
  errorCode: null,
  startedAtMs: RUN_STARTED_AT_MS,
  endedAtMs: null,
  elapsedMs: 60_000,
  step: 2,
  stepsTotal: 5,
  percent: 40,
  lastHeartbeatAtMs: RUN_STARTED_AT_MS + 60_000,
  heartbeatAgeSeconds: 5,
  lastActivityAtMs: RUN_STARTED_AT_MS + 60_000,
  silenceSeconds: 5,
  stallCode: null,
  stallReason: null,
  thresholdMs: 600_000,
  evidence: aliveEvidence,
  evidenceSummary: ['log', 'files', 'tool'],
  noEvidence: false,
  detachedAtMs: null,
  leaseOwner: 'worker-a',
  resumable: false,
  resumeAvailable: false,
  supersededByRun: null,
  contractHash: null,
  retryGate: { allowed: false, code: 'tool_calls_parsed', reason: 'already executed', resumeOnly: false },
  fromLedger: false,
  live: true,
  actions: ['terminate', 'reassign', 'viewTranscript'],
}

export const staleHeartbeatRunningCard = {
  ...runningCard,
  runId: 'run-heartbeat-stale',
  lastHeartbeatAtMs: RUN_STARTED_AT_MS + 5_000,
  heartbeatAgeSeconds: 60,
  lastActivityAtMs: RUN_STARTED_AT_MS + 5_000,
  silenceSeconds: 60,
  stallCode: null,
  noEvidence: false,
}

export const stalledCard = {
  ...runningCard,
  runId: 'run-stalled',
  state: 'stalled',
  badge: 'yellow',
  stallCode: 'RUN_STALL_SUSPECTED',
  stallReason: 'idle=600000ms threshold=600000ms',
  noEvidence: false,
}

export const confirmedStalledCard = {
  ...stalledCard,
  runId: 'run-stalled-confirmed',
  badge: 'red',
  stallCode: 'RUN_STALLED',
  stallReason: 'idle=1200000ms threshold=600000ms',
}

export const noEvidenceCard = {
  ...stalledCard,
  runId: 'run-no-evidence',
  stallCode: 'RUN_NO_EVIDENCE',
  stallReason: 'no_evidence idle=600000ms',
  evidence: {
    proc: 'unknown',
    procDetail: null,
    log: null,
    files: null,
    tool: null,
    observed_at: RUN_STARTED_AT_MS + 60_000,
  },
  noEvidence: true,
}

export const terminalUnverifiedCard = {
  ...runningCard,
  runId: 'run-succeeded-unverified',
  state: 'succeeded',
  badge: 'green',
  isTerminal: true,
  verdict: 'unverified',
  endedAtMs: RUN_STARTED_AT_MS + 120_000,
  elapsedMs: 120_000,
  step: 5,
  stepsTotal: 5,
  percent: 100,
  stallCode: null,
  stallReason: null,
  noEvidence: false,
  retryGate: null,
  live: false,
  actions: ['viewTranscript'],
}

export const unknownWireCard = {
  ...runningCard,
  runId: 'run-unknown-wire',
  state: 'mystery',
  badge: 'green',
}

/** Missing keys stay missing; consumers must render null/— rather than 0/100%. */
export const missingFieldsCard = {
  runId: 'run-missing-fields',
  state: 'running',
}

/** Strict subset emitted by `session.event.run_liveness`; no timing/step fields. */
export const livenessEventPatch = {
  run_id: 'run-running',
  kind: 'run_liveness',
  state: 'stalled',
  badge: 'yellow',
  transition: 'stall_suspected',
  code: 'RUN_STALL_SUSPECTED',
  reason: 'idle=600000ms',
  idle_ms: 600_000,
  heartbeat_idle_ms: 600_000,
  threshold_ms: 600_000,
  factor: 2,
  stale_pieces: 2,
  silent_pieces: ['log', 'files'],
  unknown_pieces: [],
  evidence: aliveEvidence,
  at_ms: RUN_NOW_MS,
}
