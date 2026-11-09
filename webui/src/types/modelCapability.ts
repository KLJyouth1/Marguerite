import { EFFORT_LEVELS, type EffortLevel } from './effort'

export type ThinkingProtocol =
  | 'disabled'
  | 'reasoning_effort'
  | 'responses_reasoning'
  | 'anthropic_thinking'
  | 'qwen_thinking'
  | 'glm_thinking'

export interface ThinkingEffortMapping {
  effort?: string
  budget_tokens?: number
}

export interface ThinkingCapability {
  protocol: ThinkingProtocol
  efforts: Partial<Record<EffortLevel, ThinkingEffortMapping>>
  reasoning_billing?: 'unknown' | 'included_in_output' | 'separate'
}

export type ContextActivation =
  | { kind: 'automatic' }
  | { kind: 'header'; name: string; value: string }
  | { kind: 'request_field'; name: string; value: unknown }
  | { kind: 'model_alias'; model: string }

export interface ContextCapability {
  default_tokens: number
  max_tokens: number
  max_output_tokens: number
  activation: ContextActivation
}

export interface CacheCapability {
  semantics: 'unknown' | 'disabled' | 'automatic' | 'explicit_breakpoints'
}

export interface BudgetLedger {
  system_tokens: number
  tools_tokens: number
  history_tokens: number
  retrieval_tokens: number
  output_reserve_tokens: number
}

export interface UsageReconciliation {
  local_prompt_tokens: number
  provider_prompt_tokens: number
  provider_completion_tokens: number
  delta_tokens: number
  relative_error: number
  within_tolerance: boolean
  cache_read_tokens: number
  cache_creation_tokens: number
  reasoning_tokens: number
}

export interface LedgerRecord {
  ledger: BudgetLedger | null
  reconciliation: UsageReconciliation | null
}

export interface AutoContextStatus {
  activated: boolean
  effective_window: number
  default_window: number
  max_window: number
  estimated_tokens: number
  threshold_ratio: number
  threshold_tokens: number
  output_reserve_tokens: number
  trigger: 'threshold' | null
  token_basis: 'local_estimate' | 'provider_usage'
  local_estimated_tokens: number
  provider_tokens: number | null
  calibration_delta_tokens: number | null
  /** 实际用于阈值判断的 token 数（保守系数已乘入；provider 用量时为真实值）。 */
  judged_tokens?: number
  /** 本次判断使用的保守系数；1.0 = 原始估算。 */
  estimate_multiplier?: number
  /** 保守系数的官方证据来源；null = 没有加系数。 */
  estimate_multiplier_evidence?: string | null
  /** 本次判断用的是保守估算还是原始估算。 */
  conservative_estimate?: boolean
}

export interface ModelCapabilityContract {
  thinking: ThinkingCapability
  context: ContextCapability
  cache: CacheCapability
}

export function supportsEffort(capability: ModelCapabilityContract | null | undefined, level: EffortLevel): boolean {
  if (!capability) return false
  if (!capability.thinking?.efforts?.[level]) return false
  return level === 'off' || capability.thinking.protocol !== 'disabled'
}

export function lowestSupportedEffort(capability: ModelCapabilityContract | null | undefined): EffortLevel {
  return EFFORT_LEVELS.find(level => supportsEffort(capability, level)) ?? 'normal'
}

export function supportsContextExpansion(capability: ModelCapabilityContract | null | undefined): boolean {
  return Boolean(
    capability
    && capability.context.max_tokens > capability.context.default_tokens
    && capability.context.max_tokens > 0,
  )
}
