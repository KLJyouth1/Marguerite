export type CapabilityRuntimeState =
  | 'not_installed'
  | 'needs_target'
  | 'failed'
  | 'verified'
  | 'unverified'

export interface CapabilityEvidence {
  state: CapabilityRuntimeState
  /** Raw backend reason; rendered as diagnostic code, never as a secret. */
  reasonCode: string
  verificationSource: string
  probeVersion: number | null
}

const TARGET_REASONS = new Set([
  'sidecar_offline',
  'sidecar_timeout',
  'software_not_running',
  'database_unreachable',
  'credentials_missing',
])

function text(value: unknown): string {
  return typeof value === 'string' ? value.trim() : ''
}

/**
 * Classify the OS isolation runtime without conflating policy availability,
 * installation, external targets, and an actual verification receipt.
 *
 * `available` on sandbox.capability.status describes the policy/execution
 * layer, NOT this runtime. A `ready` reason alone is not verification: the
 * backend must also name its probe evidence (`verifiedBy`).
 */
export function classifyIsolationRuntime(input: {
  capability?: {
    /** 旧后端可能只给策略可用位；它不能作为运行时验证证据。 */
    available?: unknown
    code?: unknown
    isolationState?: unknown
    isolationDetail?: unknown
    isolation?: unknown
  } | null
  setup?: {
    state?: unknown
    reasonCode?: unknown
    detail?: unknown
    verifiedBy?: unknown
    probeVersion?: unknown
  } | null
  checkFailed?: boolean
}): CapabilityEvidence {
  const setup = input.setup
  const reasonCode = text(setup?.reasonCode)
    || text(input.capability?.isolationState)
    || (input.capability?.isolation === 'not_bundled' ? 'not_installed' : '')
  const verificationSource = text(setup?.verifiedBy)
  const rawVersion = setup?.probeVersion
  const probeVersion = typeof rawVersion === 'number' && Number.isFinite(rawVersion) ? rawVersion : null
  const base = { reasonCode, verificationSource, probeVersion }

  if (input.checkFailed) {
    return { ...base, state: 'failed', reasonCode: reasonCode || 'probe_request_failed' }
  }
  if (TARGET_REASONS.has(reasonCode)) {
    return { ...base, state: 'needs_target' }
  }
  if (reasonCode === 'cannot_install' || setup?.state === 'unavailable') {
    return { ...base, state: 'needs_target' }
  }
  if (reasonCode === 'broken' || setup?.state === 'failed') {
    return { ...base, state: 'failed' }
  }
  if (reasonCode === 'not_installed' || reasonCode === 'not_setup' || setup?.state === 'not_setup') {
    return { ...base, state: 'not_installed' }
  }
  if (reasonCode === 'ready' || setup?.state === 'ready') {
    return verificationSource
      ? { ...base, state: 'verified' }
      : { ...base, state: 'unverified' }
  }
  // setting_up, an older payload without reasonCode, and unknown future codes
  // remain explicitly unverified rather than inheriting the policy's green.
  return { ...base, state: 'unverified' }
}
