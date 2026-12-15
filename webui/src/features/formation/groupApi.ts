/** 群聊 RPC 适配层：唯一允许「读 group.* 真实字段」的入口。 */

import { useRpcStore } from '@/stores/rpc'
import type {
  DeterministicChecks,
  GroupCreateResult,
  GroupLimits,
  GroupRole,
  GroupRoleKind,
  GroupSnapshot,
  GroupTurnResult,
  Handoff,
  MatchReport,
  RoleScore,
  TurnGrant,
  TurnOutcome,
  TurnRecord,
  TurnReport,
} from './groupTypes'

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

function num(value: unknown, fallback = 0): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : fallback
}

function bool(value: unknown, fallback = false): boolean {
  return typeof value === 'boolean' ? value : fallback
}

function strings(value: unknown): string[] {
  return arr(value).filter((item): item is string => typeof item === 'string')
}

function nullable<T>(value: unknown, normalize: (raw: unknown) => T): T | null {
  return value === null || value === undefined ? null : normalize(value)
}

const ROLE_KINDS: readonly GroupRoleKind[] = ['manager', 'actor', 'verifier']

function normalizeKind(raw: unknown): GroupRoleKind {
  const value = str(raw, 'actor')
  return (ROLE_KINDS as readonly string[]).includes(value) ? (value as GroupRoleKind) : 'actor'
}

function normalizeRole(raw: unknown): GroupRole {
  const item = rec(raw)
  return {
    id: str(item.id),
    name: str(item.name),
    kind: normalizeKind(item.kind),
    modelFamily: str(item.modelFamily ?? item.model_family),
    systemPrompt: str(item.systemPrompt ?? item.system_prompt),
    toolDomains: strings(item.toolDomains ?? item.tool_domains),
  }
}

function normalizeLimits(raw: unknown): GroupLimits {
  const item = rec(raw)
  return {
    maxGroupTurns: num(item.maxGroupTurns ?? item.max_group_turns),
    maxAgentTurns: num(item.maxAgentTurns ?? item.max_agent_turns),
    maxTaskTokens: num(item.maxTaskTokens ?? item.max_task_tokens),
    maxHandoffTokens: num(item.maxHandoffTokens ?? item.max_handoff_tokens),
    noNewEvidenceLimit: num(item.noNewEvidenceLimit ?? item.no_new_evidence_limit),
    maxConsecutiveSpeaks: num(item.maxConsecutiveSpeaks ?? item.max_consecutive_speaks),
    verifierRatioBp: num(item.verifierRatioBp ?? item.verifier_ratio_bp),
  }
}

function normalizeHandoff(raw: unknown): Handoff {
  const item = rec(raw)
  return {
    goal: str(item.goal),
    outputFormat: str(item.outputFormat ?? item.output_format),
    toolBoundary: strings(item.toolBoundary ?? item.tool_boundary),
    budgetTokens: num(item.budgetTokens ?? item.budget_tokens),
  }
}

function normalizeGrant(raw: unknown): TurnGrant {
  const item = rec(raw)
  return {
    turnIndex: num(item.turnIndex ?? item.turn_index),
    speaker: str(item.speaker),
    kind: normalizeKind(item.kind),
    handoff: normalizeHandoff(item.handoff),
    handoffTokens: num(item.handoffTokens ?? item.handoff_tokens),
    reasonCode: str(item.reasonCode ?? item.reason_code),
    reason: str(item.reason),
    remainingGroupTurns: num(item.remainingGroupTurns ?? item.remaining_group_turns),
    remainingTokens: num(item.remainingTokens ?? item.remaining_tokens),
  }
}

function normalizeTurn(raw: unknown): TurnRecord {
  const item = rec(raw)
  return {
    index: num(item.index),
    speaker: str(item.speaker),
    kind: normalizeKind(item.kind),
    handoffTokens: num(item.handoffTokens ?? item.handoff_tokens),
    tokens: num(item.tokens),
    newEvidence: num(item.newEvidence ?? item.new_evidence),
    toolCalls: num(item.toolCalls ?? item.tool_calls),
    summary: str(item.summary),
  }
}

function normalizeOutcome(raw: unknown): TurnOutcome {
  const item = rec(raw)
  return {
    turnIndex: num(item.turnIndex ?? item.turn_index),
    newEvidence: num(item.newEvidence ?? item.new_evidence),
    tokensUsed: num(item.tokensUsed ?? item.tokens_used),
    exit: typeof item.exit === 'string' ? item.exit : null,
  }
}

function normalizeChecks(raw: unknown): DeterministicChecks {
  const item = rec(raw)
  return {
    compile: bool(item.compile),
    test: bool(item.test),
    lint: bool(item.lint),
    artifactsPresent: bool(item.artifactsPresent ?? item.artifacts_present),
    source: str(item.source),
  }
}

function normalizeScore(raw: unknown): RoleScore {
  const item = rec(raw)
  return {
    id: str(item.id),
    scoreBp: num(item.scoreBp ?? item.score_bp),
    nameHits: num(item.nameHits ?? item.name_hits),
    descriptionHits: num(item.descriptionHits ?? item.description_hits),
    keywordHits: num(item.keywordHits ?? item.keyword_hits),
    toolHits: num(item.toolHits ?? item.tool_hits),
  }
}

function normalizeMatch(raw: unknown): MatchReport {
  const item = rec(raw)
  return {
    scores: arr(item.scores).map(normalizeScore),
    coverageBp: num(item.coverageBp ?? item.coverage_bp),
    marginBp: num(item.marginBp ?? item.margin_bp),
    confidenceBp: num(item.confidenceBp ?? item.confidence_bp),
    thresholdBp: num(item.thresholdBp ?? item.threshold_bp),
    level: str(item.level),
    llmCalls: num(item.llmCalls ?? item.llm_calls),
    llmTokens: num(item.llmTokens ?? item.llm_tokens),
    reasonCode: str(item.reasonCode ?? item.reason_code),
    reason: str(item.reason),
  }
}

function normalizeSnapshot(raw: unknown): GroupSnapshot {
  const item = rec(raw)
  return {
    id: str(item.id),
    goal: str(item.goal),
    roles: arr(item.roles).map(normalizeRole),
    limits: normalizeLimits(item.limits),
    turns: arr(item.turns).map(normalizeTurn),
    tokensUsed: num(item.tokensUsed ?? item.tokens_used),
    actorTokens: num(item.actorTokens ?? item.actor_tokens),
    verifierTokens: num(item.verifierTokens ?? item.verifier_tokens),
    evidenceCount: num(item.evidenceCount ?? item.evidence_count),
    noNewEvidenceStreak: num(item.noNewEvidenceStreak ?? item.no_new_evidence_streak),
    deterministicChecks: nullable(item.deterministicChecks ?? item.deterministic_checks, normalizeChecks),
    verifierAdmission: typeof item.verifierAdmission === 'string' ? item.verifierAdmission : null,
    exit: typeof item.exit === 'string' ? item.exit : null,
    notes: strings(item.notes),
  }
}

/** 建群：不传 `roles` 时后端走确定性角色匹配，置信度不足会 `degraded`。 */
export async function requestGroupCreate(goal: string): Promise<GroupCreateResult> {
  const rpc = useRpcStore()
  const raw = rec(await rpc.call<unknown>('group.create', { goal }))
  return {
    degraded: bool(raw.degraded),
    groupId: typeof raw.groupId === 'string' ? raw.groupId : null,
    group: nullable(raw.group, normalizeSnapshot),
    match: nullable(raw.match, normalizeMatch),
    soloRole: nullable(raw.soloRole, normalizeRole),
    reason: str(raw.reason),
  }
}

/** 推进一轮：可选提交确定性检查与上一轮回报。 */
export async function requestGroupTurn(
  groupId: string,
  options: { report?: TurnReport; deterministicChecks?: DeterministicChecks } = {},
): Promise<GroupTurnResult> {
  const rpc = useRpcStore()
  const params: Obj = { groupId }
  if (options.report) params.report = options.report
  if (options.deterministicChecks) params.deterministicChecks = options.deterministicChecks
  const raw = rec(await rpc.call<unknown>('group.turn', params))
  const admission = rec(raw.verifierAdmission)
  return {
    groupId: str(raw.groupId, groupId),
    verifierAdmission: raw.verifierAdmission ? {
      admitted: bool(admission.admitted),
      verifier: typeof admission.verifier === 'string' ? admission.verifier : undefined,
      tokenCap: typeof admission.tokenCap === 'number' ? admission.tokenCap : undefined,
      code: typeof admission.code === 'string' ? admission.code : undefined,
      reason: typeof admission.reason === 'string' ? admission.reason : undefined,
    } : null,
    outcome: nullable(raw.outcome, normalizeOutcome),
    grant: nullable(raw.grant, normalizeGrant),
    exit: typeof raw.exit === 'string' ? raw.exit : null,
    group: nullable(raw.group, normalizeSnapshot),
  }
}

/** 关闭群。 */
export async function requestGroupClose(groupId: string): Promise<GroupSnapshot | null> {
  const rpc = useRpcStore()
  const raw = rec(await rpc.call<unknown>('group.close', { groupId }))
  return nullable(raw.group, normalizeSnapshot)
}

/** 列出本进程内所有群。 */
export async function requestGroupList(): Promise<GroupSnapshot[]> {
  const rpc = useRpcStore()
  const raw = rec(await rpc.call<unknown>('group.list', {}))
  return arr(raw.groups).map(normalizeSnapshot)
}
