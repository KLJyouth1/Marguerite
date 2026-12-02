// 智能体治理 RPC 客户端（W1 红队盲审 / W2 蓝图门 / W3 角色路由表）。
//
// 数据源全部在 Rust 进程内（core/src/governance/critic.rs、blueprint.rs 与
// config 的 agent.roles 段），形状与后端 serde 序列化一一对应。这里只做
// 「类型 + 直传」与少量只读归一化（normalizeXxx），不做业务判断——打回与放行
// 的裁决在后端，前端只如实渲染。

import { useRpcStore } from '@/stores/rpc'

/** 盲审意见严重级（与 CriticIssue::severity 对齐）。 */
export type CriticSeverity = 'critical' | 'major' | 'minor' | string

/** 盲审状态：pending / completed / resolved。 */
export type CriticStatus = 'pending' | 'completed' | 'resolved' | string

/** 处置：rework = 采纳返工；override = 人工覆盖（须留 reason）。 */
export type CriticResolution = 'rework' | 'override'

export interface CriticIssue {
  severity: CriticSeverity
  kind: string
  /** 证据必填：没有证据的意见不允许出现在打回结论里（后端保证）。 */
  evidence: string
  suggestion: string
}

export interface CriticVerdict {
  approved: boolean
  summary: string
  issues: CriticIssue[]
}

export interface CriticReview {
  id: string
  session: string
  task: string
  artifact: string
  artifact_sha256: string
  /** 批评者不可见：盲审包（blindPacket）里没有这两个身份字段。 */
  executor_model: string
  critic_model: string
  heterogeneous_model: boolean
  context_isolated: boolean
  status: CriticStatus
  /** 盲审不通过即打回；显式处置（rework/override）后复位。 */
  sent_back: boolean
  verdict: CriticVerdict | null
  resolution: CriticResolution | null
  resolved_reason: string | null
  created_at_ms: number
  resolved_at_ms: number | null
}

/** 批评者视角的盲审包：无 session / executor 身份（互盲的机器可验形式）。 */
export interface BlindPacket {
  reviewId: string
  task: string
  artifact: string
  artifactSha256: string
  criticModel: string
  contextIsolated: boolean
}

export interface CriticReviewEnvelope {
  ok: boolean
  error?: string
  review?: CriticReview & { blindPacket: BlindPacket }
}

export interface CriticReviewList {
  ok: boolean
  error?: string
  total: number
  reviews: Array<CriticReview & { blindPacket: BlindPacket }>
}

export interface ReviewStartParams {
  task: string
  session?: string
  /** 被审工件正文；为空时盲审必然打回（缺工件）。 */
  artifact?: string
  executorModel?: string
}

export function reviewStart(params: ReviewStartParams): Promise<CriticReviewEnvelope> {
  const rpc = useRpcStore()
  return rpc.call<CriticReviewEnvelope>('review.start', { ...params })
}

export function reviewGet(id: string): Promise<CriticReviewEnvelope> {
  const rpc = useRpcStore()
  return rpc.call<CriticReviewEnvelope>('review.get', { id })
}

export function reviewList(session?: string): Promise<CriticReviewList> {
  const rpc = useRpcStore()
  const payload: Record<string, unknown> = {}
  if (session) payload.session = session
  return rpc.call<CriticReviewList>('review.list', payload)
}

export function reviewResolve(
  id: string,
  resolution: CriticResolution,
  reason?: string,
): Promise<CriticReviewEnvelope> {
  const rpc = useRpcStore()
  const payload: Record<string, unknown> = { id, resolution }
  // override 必须留痕：不给 reason 后端会拒绝，这里提前同口径拦截。
  if (reason) payload.reason = reason
  return rpc.call<CriticReviewEnvelope>('review.resolve', payload)
}

// ── W2 蓝图门 ─────────────────────────────────────────────────────────────

export type BlueprintStatus = 'draft' | 'approved' | 'rejected' | 'needs_revision'
export type BlueprintKind = 'complex' | 'creative' | 'simple' | string

export interface BlueprintStep {
  title: string
  detail: string
}

export interface Blueprint {
  id: string
  session: string
  task: string
  kind: BlueprintKind
  status: BlueprintStatus
  version: number
  goal: string
  steps: BlueprintStep[]
  constraints: string[]
  acceptance: string[]
  risks: string[]
  created_at_ms: number
  decided_at_ms: number | null
  decided_by: string | null
  revision_note: string | null
}

export interface BlueprintEnvelope {
  ok: boolean
  error?: string
  blueprint?: Blueprint
}

export interface BlueprintAnalyzeResult {
  ok: boolean
  /** 需要 + 未放行时的稳定错误码，编排层与前端据此挡执行。 */
  code?: 'blueprint_required' | string
  error?: string
  kind: BlueprintKind
  blueprintRequired: boolean
  approved: boolean
  blueprint?: Blueprint | null
}

export function blueprintAnalyze(task: string, session?: string): Promise<BlueprintAnalyzeResult> {
  const rpc = useRpcStore()
  const payload: Record<string, unknown> = { task }
  if (session) payload.session = session
  return rpc.call<BlueprintAnalyzeResult>('blueprint.analyze', payload)
}

export function blueprintDraft(task: string, session?: string): Promise<BlueprintEnvelope> {
  const rpc = useRpcStore()
  const payload: Record<string, unknown> = { task }
  if (session) payload.session = session
  return rpc.call<BlueprintEnvelope>('blueprint.draft', payload)
}

export function blueprintGet(id: string): Promise<BlueprintEnvelope> {
  const rpc = useRpcStore()
  return rpc.call<BlueprintEnvelope>('blueprint.get', { id })
}

export function blueprintList(session?: string): Promise<{ ok: boolean; total: number; blueprints: Blueprint[] }> {
  const rpc = useRpcStore()
  const payload: Record<string, unknown> = {}
  if (session) payload.session = session
  return rpc.call('blueprint.list', payload)
}

function blueprintDecide(method: string, id: string, by?: string, note?: string): Promise<BlueprintEnvelope> {
  const rpc = useRpcStore()
  const payload: Record<string, unknown> = { id }
  if (by) payload.by = by
  if (note) payload.note = note
  return rpc.call<BlueprintEnvelope>(method, payload)
}

export const blueprintApprove = (id: string, by?: string) => blueprintDecide('blueprint.approve', id, by)

export const blueprintReject = (id: string, by?: string) => blueprintDecide('blueprint.reject', id, by)

/** 修订必须带 note：批准即失效，回到 draft 等重新审批（后端强校验）。 */
export const blueprintRevise = (id: string, note: string, by?: string) =>
  blueprintDecide('blueprint.revise', id, by, note)

// ── W3 角色路由表（只读配置面） ───────────────────────────────────────────

export interface RoleRouteRow {
  role: string
  model: string
}

export interface AgentRoles {
  builtin: RoleRouteRow[]
  configured: Record<string, string>
  effective: RoleRouteRow[]
  source: string
}

export interface AgentRolesResult {
  ok: boolean
  error?: string
  roles?: AgentRoles
}

export function agentRolesGet(): Promise<AgentRolesResult> {
  const rpc = useRpcStore()
  return rpc.call<AgentRolesResult>('agent.roles.get', {})
}

// ── 只读归一化（供组件与单测复用） ────────────────────────────────────────

/** 把任意响应归一成「错误信息或 null」：ok=false 时 error 缺失也不吞错。 */
export function governanceError(result: { ok: boolean; error?: string }): string | null {
  if (result.ok) return null
  return result.error ?? 'unknown governance error'
}

/** 角色路由行 → 带来源标注的展示行（override 覆盖内置同名角色）。 */
export function effectiveRoleRows(roles: AgentRoles): Array<RoleRouteRow & { overridden: boolean }> {
  const overrides = new Set(Object.keys(roles.configured ?? {}))
  return (roles.effective ?? []).map((row) => ({
    ...row,
    overridden: overrides.has(row.role),
  }))
}
