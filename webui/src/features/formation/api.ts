/** 编队 RPC 适配层：唯一允许「读真实字段」的入口。 */

import { useRpcStore } from '@/stores/rpc'
import type {
  AgentStatus,
  BudgetRole,
  CompiledFormation,
  FormationApproval,
  FormationBatch,
  FormationBudget,
  FormationConfig,
  FormationEdge,
  FormationEvent,
  FormationNode,
  FormationPlan,
  FormationRelease,
  FormationRole,
  FormationRun,
  RoleKind,
} from './types'

type Obj = Record<string, unknown>

function rec(value: unknown): Obj {
  return value && typeof value === 'object' && !Array.isArray(value) ? (value as Obj) : {}
}

function arr(value: unknown): unknown[] {
  return Array.isArray(value) ? value : []
}

function str(value: unknown, fallback = ''): string {
  return typeof value === 'string' ? value : fallback
}

function num(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null
}

function bool(value: unknown, fallback = false): boolean {
  return typeof value === 'boolean' ? value : fallback
}

function strings(value: unknown): string[] {
  return arr(value)
    .filter((item): item is string => typeof item === 'string')
    .slice()
}

export function normalizeRoleKind(raw: string): RoleKind {
  const normalized = raw.replace(/[A-Z]/g, (letter) => `_${letter.toLowerCase()}`)
  if (normalized === 'lead' || normalized === 'worker' || normalized === 'reviewer' || normalized === 'swarm_node') {
    return normalized
  }
  return 'unknown'
}

function normalizeRole(raw: unknown): FormationRole {
  const item = rec(raw)
  const kindRaw = str(item.kind, str(item.roleKind, 'unknown'))
  return {
    id: str(item.id),
    kind: normalizeRoleKind(kindRaw),
    kindRaw,
    task: str(item.task),
    tier: str(item.tier),
    toolDomains: strings(item.toolDomains ?? item.tool_domains),
    territory: typeof item.territory === 'string' ? item.territory : null,
    readOnly: bool(item.readOnly ?? item.read_only),
    memoryScope: str(item.memoryScope ?? item.memory_scope),
    knowledgeScopes: strings(item.knowledgeScopes ?? item.knowledge_scopes),
    budgetBp: num(item.budgetBp ?? item.budget_bp) ?? 0,
    rationale: str(item.rationale),
  }
}

function normalizePlan(raw: unknown): FormationPlan {
  const item = rec(raw)
  return {
    schemaVersion: num(item.schemaVersion ?? item.schema_version) ?? 0,
    formationId: str(item.formationId ?? item.formation_id),
    widthLimit: num(item.widthLimit ?? item.width_limit) ?? 0,
    widthCode: str(item.widthCode ?? item.width_code),
    widthReason: str(item.widthReason ?? item.width_reason),
    roles: arr(item.roles).map(normalizeRole),
    notes: strings(item.notes),
  }
}

function normalizeBudgetRole(raw: unknown): BudgetRole {
  const item = rec(raw)
  const released = num(item.released)
  const granted = num(item.granted) ?? num(item.grantedUnits)
  return {
    role: str(item.role),
    granted,
    used: num(item.used),
    remaining: num(item.remaining),
    released,
    shareBp: num(item.shareBp ?? item.share_bp),
  }
}

function normalizeBudget(raw: unknown, startedFallback: boolean): FormationBudget {
  const item = rec(raw)
  return {
    unit: str(item.unit, 'units'),
    limit: num(item.limit) ?? num(item.total),
    limitSource: str(item.limitSource ?? item.limit_source, 'unknown'),
    used: num(item.used),
    remaining: num(item.remaining),
    released: num(item.released),
    pool: num(item.pool),
    expansions: num(item.expansions),
    started: bool(item.started, startedFallback),
    roles: arr(item.roles).map(normalizeBudgetRole),
  }
}

function normalizeState(raw: unknown): AgentStatus {
  const value = str(raw, 'unknown')
  const aliases: Record<string, AgentStatus> = {
    pending: 'pending',
    queued: 'pending',
    running: 'running',
    waiting: 'waitingApproval',
    waiting_approval: 'waitingApproval',
    waitingApproval: 'waitingApproval',
    done: 'done',
    completed: 'done',
    failed: 'failed',
    blocked: 'blocked',
    cancelled: 'cancelled',
    canceled: 'cancelled',
  }
  return aliases[value] ?? 'unknown'
}

export function normalizeNode(raw: unknown): FormationNode {
  const item = rec(raw)
  const kindRaw = str(item.roleKind ?? item.role_kind, 'unknown')
  return {
    id: str(item.id),
    role: str(item.role),
    kind: normalizeRoleKind(kindRaw),
    kindRaw,
    deps: strings(item.deps ?? item.dependsOn ?? item.depends_on),
    state: normalizeState(item.state),
    write: bool(item.write),
    territory: typeof item.territory === 'string' ? item.territory : null,
    priority: num(item.priority) ?? 0,
    tokensUsed: num(item.tokensUsed ?? item.tokens_used),
    cacheReadTokens: num(item.cacheReadTokens ?? item.cache_read_tokens),
    costUnits: num(item.costUnits ?? item.cost_units),
    approvalId: typeof (item.approvalId ?? item.approval_id) === 'string'
      ? str(item.approvalId ?? item.approval_id)
      : null,
    approvalStatus: typeof (item.approvalStatus ?? item.approval_status) === 'string'
      ? str(item.approvalStatus ?? item.approval_status)
      : null,
    evidenceCount: num(item.evidenceCount ?? item.evidence_count) ?? 0,
    verifiedArtifacts: strings(item.verifiedArtifacts ?? item.verified_artifacts),
    toolCalls: num(item.toolCalls ?? item.tool_calls) ?? 0,
    denials: num(item.denials) ?? 0,
    output: null,
  }
}

export function normalizeEdges(raw: unknown, nodes: FormationNode[]): FormationEdge[] {
  const direct = arr(raw).map((edge) => {
    const item = rec(edge)
    return { from: str(item.from), to: str(item.to) }
  }).filter((edge) => edge.from && edge.to)
  if (direct.length > 0) return direct
  // 后端没单独发 edges 时，用节点真实 deps 推导（不是前端编造依赖）。
  return nodes.flatMap((node) => node.deps.map((dep) => ({ from: dep, to: node.id })))
}

function normalizeEvent(raw: unknown): FormationEvent {
  const item = rec(raw)
  return {
    kind: str(item.kind),
    formationId: str(item.formationId ?? item.formation_id),
    nodeId: typeof (item.nodeId ?? item.node_id) === 'string' ? str(item.nodeId ?? item.node_id) : undefined,
    role: typeof item.role === 'string' ? item.role : undefined,
    reason: typeof item.reason === 'string' ? item.reason : undefined,
    data: item.data ?? null,
  }
}

function normalizeBatch(raw: unknown): FormationBatch {
  const item = rec(raw)
  return {
    width: num(item.width) ?? 0,
    widthCode: str(item.widthCode ?? item.width_code),
    widthReason: str(item.widthReason ?? item.width_reason),
    readyOrder: strings(item.readyOrder ?? item.ready_order),
    dispatched: strings(item.dispatched),
    deferred: arr(item.deferred),
  }
}

function normalizeRelease(raw: unknown): FormationRelease {
  const item = rec(raw)
  return {
    role: str(item.role),
    returned: num(item.returned) ?? 0,
    poolAfter: num(item.poolAfter ?? item.pool_after) ?? 0,
  }
}

export function normalizeCompile(raw: unknown): CompiledFormation {
  const item = rec(raw)
  const formation = normalizePlan(item.formation)
  const dag = rec(item.dag)
  const nodes = arr(item.dag ? dag.nodes : item.nodes).map(normalizeNode)
  const members = arr(item.members).map(normalizeRole)
  return {
    formation,
    // 后端 `members` 与 `formation.roles` 同源；缺 `members` 时回落到真实 roles。
    members: members.length > 0 ? members : formation.roles,
    nodes,
    edges: normalizeEdges(item.dag ? dag.edges : item.edges, nodes),
    dagReason: typeof item.dagReason === 'string' ? str(item.dagReason) : null,
    budget: normalizeBudget(item.budget, false),
    unsupportedToggles: strings(item.unsupportedToggles ?? item.unsupported_toggles),
    compiledAtMs: num(item.compiledAtMs ?? item.compiled_at_ms) ?? 0,
  }
}

export function normalizeRun(raw: unknown): FormationRun {
  const item = rec(raw)
  const formation = normalizePlan(item.formation)
  const nodes = arr(item.nodes).map(normalizeNode)
  const outputs = rec(item.nodeOutputs ?? item.node_outputs)
  for (const node of nodes) {
    const output = outputs[node.id]
    node.output = typeof output === 'string' ? output : null
  }
  const tokens = rec(item.tokens)
  const verdict = rec(item.verdict)
  const evidence = rec(item.evidence)
  const members = arr(item.members).map(normalizeRole)
  return {
    runId: str(item.runId ?? item.run_id),
    session: str(item.session),
    formation,
    members: members.length > 0 ? members : formation.roles,
    nodes,
    edges: normalizeEdges(item.edges, nodes),
    budget: normalizeBudget(item.budget, true),
    tokens: {
      total: num(tokens.total),
      cacheRead: num(tokens.cacheRead ?? tokens.cache_read),
      cacheHitRate: num(tokens.cacheHitRate ?? tokens.cache_hit_rate),
    },
    approvals: {
      count: num(rec(item.approvals).count) ?? 0,
      nodeApprovalRequested: bool(rec(item.approvals).nodeApprovalRequested),
    },
    verdict: {
      code: str(verdict.code),
      reason: str(verdict.reason),
      completed: num(verdict.completed) ?? 0,
      failed: num(verdict.failed) ?? 0,
      blocked: num(verdict.blocked) ?? 0,
      cancelled: num(verdict.cancelled) ?? 0,
    },
    settled: bool(item.settled),
    leadReply: str(item.leadReply ?? item.lead_reply),
    nodeOutputs: Object.fromEntries(
      Object.entries(outputs).filter((entry): entry is [string, string] => typeof entry[1] === 'string'),
    ),
    evidence: {
      count: num(evidence.count) ?? 0,
      verified: num(evidence.verified) ?? 0,
      artifacts: strings(evidence.artifacts),
    },
    toolCalls: num(item.toolCalls ?? item.tool_calls) ?? 0,
    denials: num(item.denials) ?? 0,
    releases: arr(item.releases).map(normalizeRelease),
    events: arr(item.events).map(normalizeEvent),
    batches: arr(item.batches).map(normalizeBatch),
    elapsedMs: num(item.elapsedMs ?? item.elapsed_ms) ?? 0,
    unsupportedToggles: strings(item.unsupportedToggles ?? item.unsupported_toggles),
  }
}

export function configPayload(config: FormationConfig): Obj {
  return {
    mainAgent: config.mainAgent,
    multiModel: config.multiModel,
    subAgents: config.subAgents,
    expertTeam: config.expertTeam,
    swarm: config.swarm,
    memory: config.memory,
    experience: config.experience,
    knowledgeBase: config.knowledgeBase,
    toolDomains: config.toolDomain ? ['workspace'] : ['read'],
    taskScale: { modules: 0, steps: 0, difficulty: 'low' },
  }
}

export async function requestCompile(config: FormationConfig, goal = ''): Promise<CompiledFormation> {
  const rpc = useRpcStore()
  const raw = await rpc.call<unknown>('formation.compile', {
    config: configPayload(config),
    goal,
  })
  return normalizeCompile(raw)
}

export async function requestRun(
  config: FormationConfig,
  goal: string,
  nodeApproval: boolean,
  sessionKey: string,
): Promise<FormationRun> {
  const rpc = useRpcStore()
  const raw = await rpc.call<unknown>('formation.run', {
    config: configPayload(config),
    goal,
    nodeApproval,
    sessionKey,
  })
  return normalizeRun(raw)
}

/** REST 面需要与 WS 同源的本地 token（`x-marguerite-token`）。 */
function restHeaders(): Record<string, string> {
  let token = ''
  try {
    token = sessionStorage.getItem('marguerite.wsToken') || ''
  } catch (error) {
    // 隐私模式下 sessionStorage 不可读，改走下方 DOM 注入的 token；留痕便于定位鉴权失败。
    console.warn('formation/api: sessionStorage unavailable, falling back to DOM token', error)
  }
  if (!token) {
    try {
      token = document.getElementById('Marguerite-data')?.getAttribute('data-ws-token') || ''
    } catch (error) {
      // 非 DOM 环境（SSR/测试渲染）：保持无 token，REST 会明确返回鉴权错误而非静默成功。
      console.warn('formation/api: DOM token lookup unavailable', error)
    }
  }
  return token ? { 'x-marguerite-token': token } : {}
}

/** 读取网关挂起的编队节点审批（只取 `formation.node`，其它审批不混入）。 */
export async function listFormationApprovals(
  fetchImpl: typeof fetch = fetch,
): Promise<FormationApproval[]> {
  const response = await fetchImpl('/api/approvals', {
    credentials: 'same-origin',
    headers: restHeaders(),
  })
  if (!response.ok) throw new Error(`approvals HTTP ${response.status}`)
  const body = rec(await response.json())
  return arr(body.pending).flatMap((raw) => {
    const item = rec(raw)
    if (str(item.toolName ?? item.tool_name) !== 'formation.node') return []
    const args = rec(item.args)
    return [{
      id: str(item.id),
      toolName: 'formation.node',
      nodeId: str(args.nodeId ?? args.node_id),
      runId: str(args.runId ?? args.run_id),
      role: str(args.role),
      territory: typeof args.territory === 'string' ? args.territory : null,
    }]
  }).filter((item) => item.id && item.nodeId)
}

export async function resolveFormationApproval(
  id: string,
  approved: boolean,
  fetchImpl: typeof fetch = fetch,
): Promise<void> {
  const response = await fetchImpl('/api/approvals/resolve', {
    method: 'POST',
    credentials: 'same-origin',
    headers: { 'Content-Type': 'application/json', ...restHeaders() },
    body: JSON.stringify({ id, approved }),
  })
  if (!response.ok) throw new Error(`resolve HTTP ${response.status}`)
}

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message
  if (typeof error === 'string') return error
  const item = rec(error)
  const message = str(item.message)
  if (message) return message
  return JSON.stringify(error)
}
