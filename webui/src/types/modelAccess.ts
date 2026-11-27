import type { ModelCapabilityContract } from './modelCapability'

export type ProbeState = 'supported' | 'unsupported' | 'unverified'
export type ProbeFailure = 'none' | 'explicit_unsupported' | 'auth_or_quota' | 'network_or_gateway' | 'invalid_response' | 'skipped'

export interface ProbeUsage {
  input_tokens: number | null
  output_tokens: number | null
  total_tokens: number | null
  cached_input_tokens: number | null
  reasoning_tokens: number | null
}

export interface ProbeEvidence {
  probed_at_ms: number
  request_summary: string
  http_status: number | null
  provider_code: string | null
  duration_ms: number | null
  sample: string
}

export interface ProbeObservation {
  state: ProbeState
  failure: ProbeFailure
  evidence: ProbeEvidence
  detail: string
  accepted_value: string | null
  usage: ProbeUsage | null
  first_token_ms: number | null
  finish_reason: string | null
}

export interface ModelProbeReport {
  fingerprint: string
  requested_model: string
  actual_model: string | null
  routed_to_other_model: boolean | null
  text: ProbeObservation
  capabilities: Record<string, ProbeObservation>
}

export interface PriceWindow {
  timezone: string
  start_minute: number
  end_minute: number
  input_per_million: number
  output_per_million: number
  cache_read_per_million: number | null
  cache_write_per_million: number | null
}

export interface PricingDeclaration {
  currency: string
  input_per_million: number | null
  output_per_million: number | null
  cache_read_per_million: number | null
  cache_write_per_million: number | null
  windows: PriceWindow[]
}

export interface ModelAccessRecord {
  schema_version: number
  revision: string
  quantization: string
  probe_ttl_secs: number
  pricing: PricingDeclaration
  probe_candidates: string[]
  probe: ModelProbeReport | null
}

export interface AccessModelProfile {
  id: string
  label: string
  provider: string
  base_url: string
  model: string
  kind?: string
  builtin?: boolean
  temperature?: number
  max_tokens?: number
  wire_api?: string
  api_key_env?: string
  capabilities: {
    declared: boolean
    text: boolean
    image_input?: boolean
    image_output?: boolean
    audio_input?: boolean
    audio_output?: boolean
    video_output?: boolean
    video_end_frame?: boolean
    video_reference_subject?: boolean
    [key: string]: unknown
  }
  capability: ModelCapabilityContract & { context: ModelCapabilityContract['context'] & { expanded?: boolean } }
  [key: string]: unknown
}

export interface ValidationIssue {
  field: string
  code: string
  message: string
}

export const EMPTY_PRICING: PricingDeclaration = {
  currency: 'USD',
  input_per_million: null,
  output_per_million: null,
  cache_read_per_million: null,
  cache_write_per_million: null,
  windows: [],
}

export function emptyAccess(): ModelAccessRecord {
  return {
    schema_version: 1,
    revision: '',
    quantization: '',
    probe_ttl_secs: 86400,
    pricing: { ...EMPTY_PRICING, windows: [] },
    probe_candidates: [],
    probe: null,
  }
}
