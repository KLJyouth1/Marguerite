/**
 * 编队页的数据契约 —— 全部来自 Rust 网关：
 *   · `formation.compile` 返回真实 `FormationPlan`（角色 / 宽度 / 预算份额）；
 *   · `formation.run` 走 `execute_team`，返回真实节点快照（token / deps / 审批 / 预算）。
 *
 * 前端不做「字段拼装」：缺失值保持 null，UI 显示「未开始 / 无数据」。
 * 本文件不包含任何演示成员、演示 token 或演示百分比。
 */

export type AgentStatus =
  | 'pending'
  | 'running'
  | 'waitingApproval'
  | 'done'
  | 'failed'
  | 'blocked'
  | 'cancelled'
  | 'unknown'

export type RoleKind = 'lead' | 'worker' | 'reviewer' | 'swarm_node' | 'unknown'

export interface FormationConfig {
  mainAgent: boolean
  multiModel: boolean
  subAgents: number
  expertTeam: boolean
  swarm: boolean
  memory: boolean
  experience: boolean
  knowledgeBase: boolean
  toolDomain: boolean
}

export type FormationBoolKey = Exclude<keyof FormationConfig, 'subAgents'>

export interface FormationRole {
  id: string
  kind: RoleKind
  /** 原始 wire 值（`swarmNode` 等），仅用于诊断展示。 */
  kindRaw: string
  task: string
  tier: string
  toolDomains: string[]
  territory: string | null
  readOnly: boolean
  memoryScope: string
  knowledgeScopes: string[]
  budgetBp: number
  rationale: string
}

export interface FormationPlan {
  schemaVersion: number
  formationId: string
  widthLimit: number
  widthCode: string
  widthReason: string
  roles: FormationRole[]
  notes: string[]
}

export interface FormationEdge {
  from: string
  to: string
}

export interface FormationNode {
  id: string
  role: string
  kind: RoleKind
  kindRaw: string
  deps: string[]
  state: AgentStatus
  write: boolean
  territory: string | null
  priority: number
  tokensUsed: number | null
  cacheReadTokens: number | null
  costUnits: number | null
  approvalId: string | null
  approvalStatus: string | null
  evidenceCount: number
  verifiedArtifacts: string[]
  toolCalls: number
  denials: number
  /** 运行结束后由 `formation.run.nodeOutputs[node.id]` 注入。 */
  output: string | null
}

export interface BudgetRole {
  role: string
  /** 授权额度（`formation.compile` 为按份额折算；run 为账本真实授权）。 */
  granted: number | null
  used: number | null
  remaining: number | null
  released: number | null
  shareBp: number | null
}

export interface FormationBudget {
  unit: string
  limit: number | null
  limitSource: string
  used: number | null
  remaining: number | null
  released: number | null
  pool: number | null
  expansions: number | null
  started: boolean
  roles: BudgetRole[]
}

export interface FormationTokenTotals {
  total: number | null
  cacheRead: number | null
  /** 命中率 = cacheRead / total；total 未知或为 0 时为 null。 */
  cacheHitRate: number | null
}

export interface FormationVerdict {
  code: string
  reason: string
  completed: number
  failed: number
  blocked: number
  cancelled: number
}

export interface FormationEvent {
  kind: string
  formationId: string
  nodeId?: string
  role?: string
  reason?: string
  data: unknown
}

export interface FormationBatch {
  width: number
  widthCode: string
  widthReason: string
  readyOrder: string[]
  dispatched: string[]
  deferred: unknown[]
}

export interface FormationEvidence {
  count: number
  verified: number
  artifacts: string[]
}

export interface FormationRelease {
  role: string
  returned: number
  poolAfter: number
}

export interface CompiledFormation {
  formation: FormationPlan
  members: FormationRole[]
  nodes: FormationNode[]
  edges: FormationEdge[]
  dagReason: string | null
  budget: FormationBudget
  unsupportedToggles: string[]
  compiledAtMs: number
}

export interface FormationRun {
  runId: string
  session: string
  formation: FormationPlan
  members: FormationRole[]
  nodes: FormationNode[]
  edges: FormationEdge[]
  budget: FormationBudget
  tokens: FormationTokenTotals
  approvals: {
    count: number
    nodeApprovalRequested: boolean
  }
  verdict: FormationVerdict
  settled: boolean
  leadReply: string
  nodeOutputs: Record<string, string>
  evidence: FormationEvidence
  toolCalls: number
  denials: number
  releases: FormationRelease[]
  events: FormationEvent[]
  batches: FormationBatch[]
  elapsedMs: number
  unsupportedToggles: string[]
}

export interface FormationPreset {
  id: string
  label: string
  hint: string
  config: FormationConfig
}

/** `/api/approvals` 的挂起项（只保留编队页需要的字段）。 */
export interface FormationApproval {
  id: string
  toolName: string
  nodeId: string
  runId: string
  role: string
  territory: string | null
}

export interface CompileRequest {
  config: FormationConfig
  goal?: string
}

export interface RunRequest {
  config: FormationConfig
  goal: string
  nodeApproval: boolean
  sessionKey: string
}
