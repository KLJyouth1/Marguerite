/** 群聊（group.*）RPC 契约类型：字段名与 Rust `team::group` 的 camelCase 序列化一一对应。 */

export type GroupRoleKind = 'manager' | 'actor' | 'verifier'

/** 群内角色。 */
export interface GroupRole {
  id: string
  name: string
  kind: GroupRoleKind
  modelFamily: string
  systemPrompt: string
  toolDomains: string[]
}

/** 生效的硬预算（后端已钳到硬上限）。 */
export interface GroupLimits {
  maxGroupTurns: number
  maxAgentTurns: number
  maxTaskTokens: number
  maxHandoffTokens: number
  noNewEvidenceLimit: number
  maxConsecutiveSpeaks: number
  verifierRatioBp: number
}

/** 结构化交接四件：目标 / 输出格式 / 工具边界 / 预算。不含原始 transcript。 */
export interface Handoff {
  goal: string
  outputFormat: string
  toolBoundary: string[]
  budgetTokens: number
}

/** 下一轮授权。 */
export interface TurnGrant {
  turnIndex: number
  speaker: string
  kind: GroupRoleKind
  handoff: Handoff
  handoffTokens: number
  reasonCode: string
  reason: string
  remainingGroupTurns: number
  remainingTokens: number
}

/** 一轮回报（由执行方提交）。 */
export interface TurnReport {
  speaker: string
  summary: string
  evidence: string[]
  tokens: number
  toolCalls: number
}

/** 已记录的一轮。 */
export interface TurnRecord {
  index: number
  speaker: string
  kind: GroupRoleKind
  handoffTokens: number
  tokens: number
  newEvidence: number
  toolCalls: number
  summary: string
}

/** 记录一轮后的结果。 */
export interface TurnOutcome {
  turnIndex: number
  newEvidence: number
  tokensUsed: number
  exit: string | null
}

/** 确定性检查（编译 / 测试 / lint / 产物存在）。 */
export interface DeterministicChecks {
  compile: boolean
  test: boolean
  lint: boolean
  artifactsPresent: boolean
  source: string
}

/** 群快照。 */
export interface GroupSnapshot {
  id: string
  goal: string
  roles: GroupRole[]
  limits: GroupLimits
  turns: TurnRecord[]
  tokensUsed: number
  actorTokens: number
  verifierTokens: number
  evidenceCount: number
  noNewEvidenceStreak: number
  deterministicChecks: DeterministicChecks | null
  verifierAdmission: string | null
  exit: string | null
  notes: string[]
}

/** 一个候选角色的确定性打分。 */
export interface RoleScore {
  id: string
  scoreBp: number
  nameHits: number
  descriptionHits: number
  keywordHits: number
  toolHits: number
}

/** 匹配读数。 */
export interface MatchReport {
  scores: RoleScore[]
  coverageBp: number
  marginBp: number
  confidenceBp: number
  thresholdBp: number
  level: string
  llmCalls: number
  llmTokens: number
  reasonCode: string
  reason: string
}

/** `group.create` 响应。 */
export interface GroupCreateResult {
  degraded: boolean
  groupId: string | null
  group: GroupSnapshot | null
  match: MatchReport | null
  soloRole: GroupRole | null
  reason: string
}

/** `group.turn` 响应。 */
export interface GroupTurnResult {
  groupId: string
  verifierAdmission: { admitted: boolean; verifier?: string; tokenCap?: number; code?: string; reason?: string } | null
  outcome: TurnOutcome | null
  grant: TurnGrant | null
  exit: string | null
  group: GroupSnapshot | null
}
