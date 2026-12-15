/**
 * 交付回执的纯函数视图模型。
 *
 * 全部逻辑与 DOM 无关，便于在 vitest 里直接断言；组件只负责渲染。
 * 口径与后端 `task.receipt` 对齐：**没有证据就是未验证**，不做「看起来应该没问题」的推断。
 */

export type ReceiptVerificationStatus = 'passed' | 'failed' | 'unverified' | 'unknown'
export type ReceiptDeliveryStatus = 'delivered' | 'not_delivered'
/** `accepted` 是人工终态（接受未验证），颜色与 `ok` 永远区分。 */
export type ReceiptTone = 'ok' | 'accepted' | 'danger' | 'warn' | 'muted'

export interface ReceiptCheck {
  tool: string
  command: string
  /** null = 旧数据缺少成败标记，既不算通过也不算失败 */
  ok: boolean | null
  /** 交付裁决只接受明确的进程退出码 0，不接受工具自述 */
  exitCode?: number | null
  elapsedMs: number
}

export interface ReceiptChange {
  path: string
  kind: string
  tool: string
  ts: number
  beforeChars?: number
  afterChars?: number
}

export interface ReceiptArtifact {
  id: string
  name: string
  path: string
  kind: string
  size: number
  ts: number
  present: boolean
  actualSize?: number | null
  validationError?: string | null
  registeredSha256?: string | null
  actualSha256?: string | null
  hashMatches?: boolean
}

export interface ReceiptGap {
  code: string
  count?: number
  detail?: string
  paths?: string[]
  status?: string
}

export interface ReceiptCounts {
  userTurns: number
  assistantTurns: number
  toolCalls: number
  toolFailures: number
  toolUnknown: number
  changes: number
  artifacts: number
  artifactsPresent: number
}

export interface ReceiptBudget {
  available: boolean
  runs: number
  tokensIn: number | null
  tokensOut: number | null
  model: string | null
  policy: string | null
  runsElapsedMs: number | null
}

export interface ReceiptAcceptance {
  status: string
  acceptedBy?: string
  acceptedAt?: string
  missing?: string[]
  mode?: string | null
  note?: string | null
}

export interface TaskReceipt {
  ok: boolean
  error?: string
  code?: string
  session?: { key?: string; title?: string; projectPath?: string | null }
  scope?: { since?: string | null; until?: string | null; degraded?: boolean; note?: string }
  counts?: ReceiptCounts
  changes?: ReceiptChange[]
  artifacts?: ReceiptArtifact[]
  delivery?: { status?: ReceiptDeliveryStatus; reasons?: ReceiptGap[] }
  verification?: { status?: ReceiptVerificationStatus; passedChecks?: number; checks?: ReceiptCheck[] }
  /** Q2：人工「接受（未验证）」记录；旧后端没有该字段 → undefined（按原样降级）。 */
  acceptance?: ReceiptAcceptance | null
  /** 终态：verified 只由机器证据产生；accepted_unverified 永不等于 verified。 */
  terminalStatus?: 'verified' | 'accepted_unverified' | 'failed' | 'unverified'
  budget?: ReceiptBudget
  unattested?: ReceiptGap[]
  /**
   * PROPOSED contract only (2026-12-12): current core `task.receipt` does not
   * emit this key. Absence means `unreported`, never "no external effects".
   * An explicit [] means no known effects; a future non-empty list must carry
   * per-effect receipt evidence. Unknown/malformed entries fail closed.
   */
  externalEffects?: unknown
}

/** Three honest reporting states for external side effects. */
export type ExternalEffectsState = 'reported' | 'unreceipted' | 'unreported'

export interface CompletionClaimGate {
  allowed: boolean
  /** Stable machine-readable veto codes; rendered verbatim if no new copy key exists. */
  reasons: string[]
}

/** 验证 / 交付状态 → 视觉基调（只用于配色，不改变语义）。 */
export function receiptTone(status: string | undefined): ReceiptTone {
  switch (status) {
    case 'passed':
    case 'delivered':
    case 'verified':
      return 'ok'
    case 'accepted_unverified':
      // 人工接受：既不是绿（完成），也不是红（失败），用独立的中性蓝灰。
      return 'accepted'
    case 'failed':
    case 'not_delivered':
      return 'danger'
    case 'unknown':
      return 'warn'
    default:
      return 'muted'
  }
}

/** 顶栏摘要：只统计真实存在的条目，缺字段按 0（不猜）。 */
export function receiptCounts(receipt: TaskReceipt | null): {
  changes: number
  artifacts: number
  tools: number
  failures: number
} {
  const c = receipt?.counts
  return {
    changes: c?.changes ?? receipt?.changes?.length ?? 0,
    artifacts: c?.artifacts ?? receipt?.artifacts?.length ?? 0,
    tools: c?.toolCalls ?? 0,
    failures: c?.toolFailures ?? 0,
  }
}

/** 是否值得展开成一张卡：纯对话（无改动/无产物/无工具/无验证）就不打扰用户。 */
export function hasReceiptContent(receipt: TaskReceipt | null): boolean {
  if (!receipt || !receipt.ok) return false
  const c = receiptCounts(receipt)
  // 跑过门禁的回合可能一行代码都没改 —— 验证本身就是回执内容，不能因此把卡片藏掉。
  const checks = receipt.verification?.checks?.length ?? 0
  const accepted = Boolean(receipt.acceptance)
  return c.changes > 0 || c.artifacts > 0 || c.tools > 0 || checks > 0 || accepted
}

/** 是否处于「已接受（未验证）」终态（与完成互斥）。 */
export function isAcceptedUnverified(receipt: TaskReceipt | null): boolean {
  return Boolean(receipt?.acceptance) || receipt?.terminalStatus === 'accepted_unverified'
}

/**
 * 缺口排序：先「没验证」，再其它。信息缺失类永远排在最后，
 * 避免用户第一眼看到的是噪音而不是「这轮没验证」。
 */
const GAP_ORDER = [
  'no_verification',
  'changes_without_verification',
  'artifact_missing_on_disk',
  'artifact_ledger_missing',
  'artifact_empty',
  'artifact_invalid',
  'artifact_hash_unrecorded',
  'artifact_hash_mismatch',
  'verification_not_passed',
  'verification_unattested',
  'tool_result_unknown',
  'usage_ledger_unavailable',
  'session_db_unavailable',
  'history_unreadable',
  'no_deliverables',
]

export function sortGaps(gaps: ReceiptGap[] | undefined): ReceiptGap[] {
  const list = (gaps || []).filter(g => g && typeof g.code === 'string')
  return [...list].sort((a, b) => {
    const ia = GAP_ORDER.indexOf(a.code)
    const ib = GAP_ORDER.indexOf(b.code)
    return (ia < 0 ? GAP_ORDER.length : ia) - (ib < 0 ? GAP_ORDER.length : ib)
  })
}

/** 验证徽标的计数文案数据（本地化交给组件）。 */
export function verificationCounts(receipt: TaskReceipt | null): {
  checks: number
  passed: number
  failed: number
  unknown: number
} {
  const checks = receipt?.verification?.checks || []
  let passed = 0
  let failed = 0
  let unknown = 0
  for (const c of checks) {
    if (c.ok === true) passed += 1
    else if (c.ok === false) failed += 1
    else unknown += 1
  }
  return { checks: checks.length, passed, failed, unknown }
}

/** 产物里「登记了但磁盘上没了」的条目（回执必须如实点出来）。 */
export function missingArtifacts(receipt: TaskReceipt | null): ReceiptArtifact[] {
  return (receipt?.artifacts || []).filter(a => a.present === false)
}

/**
 * External effects are not in the current receipt contract. `null`/absent is
 * unreported; an explicit [] is the only currently accepted "reported" shape
 * (no known effects). Any non-empty/malformed value is unreceipted because the
 * per-effect receipt schema is still unverified — even `status:'receipted'`.
 */
export function externalEffectsState(receipt: TaskReceipt | null): ExternalEffectsState {
  if (!receipt || !Object.prototype.hasOwnProperty.call(receipt, 'externalEffects')) {
    return 'unreported'
  }
  const effects = receipt.externalEffects
  if (effects === undefined || effects === null) return 'unreported'
  if (!Array.isArray(effects)) return 'unreceipted'
  return effects.length === 0 ? 'reported' : 'unreceipted'
}

/**
 * Strict whole-task completion claim. The top-level `delivered`/`passed` labels
 * are necessary but never sufficient: each artifact/check and terminal status
 * must agree, and any unattested gap or acceptance record vetoes the claim.
 *
 * `externalEffects` is currently absent from task.receipt, so real receipts are
 * deliberately blocked from a whole-task "complete" claim even when all local
 * evidence is green. This does not relabel the narrower backend "delivered".
 */
export function canClaimTaskComplete(receipt: TaskReceipt | null): CompletionClaimGate {
  const reasons: string[] = []
  const reject = (code: string) => { if (!reasons.includes(code)) reasons.push(code) }

  if (!receipt || receipt.ok !== true) {
    return { allowed: false, reasons: ['receipt_unavailable'] }
  }
  if (receipt.delivery?.status !== 'delivered') reject('delivery_not_delivered')
  if (!Array.isArray(receipt.delivery?.reasons)) {
    reject('delivery_reasons_unattested')
  } else if (receipt.delivery.reasons.length > 0) {
    reject('delivery_reasons')
  }
  if (receipt.terminalStatus !== 'verified') reject('terminal_not_verified')
  if (receipt.acceptance) reject('accepted_unverified')

  const verification = receipt.verification
  const checks = Array.isArray(verification?.checks) ? verification.checks : []
  if (verification?.status !== 'passed' || checks.length === 0) {
    reject('verification_not_passed')
  }
  checks.forEach((check, index) => {
    if (!check || check.ok !== true || check.exitCode !== 0) {
      reject(`verification_check_${index}_not_attested`)
    }
  })

  const artifacts = Array.isArray(receipt.artifacts) ? receipt.artifacts : []
  if (artifacts.length === 0) reject('artifact_ledger_missing')
  artifacts.forEach((artifact, index) => {
    if (!artifact || artifact.present !== true) {
      reject(`artifact_${index}_missing`)
      return
    }
    if (artifact.validationError) reject(`artifact_${index}_invalid`)
    if (artifact.actualSize !== 0 && typeof artifact.actualSize !== 'number') {
      reject(`artifact_${index}_size_unattested`)
    } else if (artifact.actualSize === 0) {
      reject(`artifact_${index}_empty`)
    }
    if (typeof artifact.registeredSha256 !== 'string' || artifact.registeredSha256.length === 0) {
      reject(`artifact_${index}_hash_unrecorded`)
    }
    if (typeof artifact.actualSha256 !== 'string' || artifact.actualSha256.length === 0
      || artifact.hashMatches !== true) {
      reject(`artifact_${index}_hash_mismatch`)
    }
  })

  if (!Array.isArray(receipt.unattested)) {
    reject('unattested_list_unreported')
  } else if (receipt.unattested.length > 0) {
    reject('unattested_gaps')
  }
  const effects = externalEffectsState(receipt)
  if (effects === 'unreported') reject('external_effects_unreported')
  if (effects === 'unreceipted') reject('external_effects_unreceipted')

  return { allowed: reasons.length === 0, reasons }
}

export type ReceiptSummaryResult = 'complete' | 'partial' | 'failed' | 'unverified' | 'accepted' | 'unavailable'
export type ReceiptNextAction = 'verify' | 'artifacts' | 'gaps' | 'acceptance' | 'review' | 'none' | 'unavailable'

export interface ReceiptSummary {
  result: ReceiptSummaryResult
  hasOutputs: boolean
  /** null = 回执没有该字段/数组，不能按 0 渲染。 */
  changes: number | null
  artifacts: number | null
  artifactsPresent: number | null
  missingArtifacts: number
  /** present=false、校验失败、哈希不一致或空文件；不含仅仅缺少磁盘回读的条目。 */
  invalidArtifacts: number
  gaps: number | null
  checks: { total: number, passed: number, failed: number, unknown: number } | null
  /** 只暴露真实 token 字段；没有金额台账，绝不换算或补 0。 */
  cost: { tokensIn: number | null, tokensOut: number | null } | null
  next: ReceiptNextAction
  completion: CompletionClaimGate
}

function finiteCount(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) && value >= 0 ? value : null
}

/**
 * 折叠态「一屏交付」的唯一派生模型。
 *
 * 与展开区共用原始回执，但摘要采用更严格的验证口径：只有 `ok === true` 且
 * 进程 `exitCode === 0` 才计入 passed；skip / null / 缺少退出码都进 unknown。
 * 缺数组与显式空数组保持区别，避免把「未提供」误写成「没有缺口」。
 */
export function receiptSummary(receipt: TaskReceipt | null): ReceiptSummary {
  const completion = canClaimTaskComplete(receipt)
  const unavailable = !receipt || receipt.ok !== true
  const accepted = isAcceptedUnverified(receipt)

  const changeList = Array.isArray(receipt?.changes) ? receipt.changes : null
  const changes = changeList?.length
    ?? finiteCount(receipt?.counts?.changes)

  const artifactList = Array.isArray(receipt?.artifacts) ? receipt.artifacts : null
  const artifacts = artifactList?.length
    ?? finiteCount(receipt?.counts?.artifacts)
  const artifactsPresent = artifactList
    ? artifactList.filter(artifact => artifact?.present === true).length
    : finiteCount(receipt?.counts?.artifactsPresent)
  const missingArtifacts = artifactList?.filter(artifact => artifact?.present === false).length ?? 0
  const invalidArtifacts = artifactList?.filter((artifact) => {
    if (!artifact || artifact.present === false) return false
    return Boolean(artifact.validationError)
      || artifact.hashMatches === false
      || artifact.actualSize === 0
  }).length ?? 0
  const hasOutputs = (artifactsPresent ?? 0) > 0 || (changes ?? 0) > 0

  const gapList = Array.isArray(receipt?.unattested) ? sortGaps(receipt?.unattested) : null
  const gaps = gapList?.length ?? null

  const checkList = Array.isArray(receipt?.verification?.checks)
    ? receipt.verification.checks
    : null
  let checks: ReceiptSummary['checks'] = null
  if (checkList) {
    const counts = { total: checkList.length, passed: 0, failed: 0, unknown: 0 }
    for (const check of checkList) {
      if (!check) {
        counts.unknown += 1
      } else if (check.ok === false
        || (typeof check.exitCode === 'number' && check.exitCode !== 0)) {
        counts.failed += 1
      } else if (check.ok === true && check.exitCode === 0) {
        counts.passed += 1
      } else {
        counts.unknown += 1
      }
    }
    checks = counts
  }

  const budget = receipt?.budget
  const tokensIn = finiteCount(budget?.tokensIn)
  const tokensOut = finiteCount(budget?.tokensOut)
  const cost = budget ? { tokensIn, tokensOut } : null

  let result: ReceiptSummaryResult
  if (unavailable) result = 'unavailable'
  else if (completion.allowed) result = 'complete'
  else if (accepted) result = 'accepted'
  else if ((checks?.failed ?? 0) > 0 || missingArtifacts > 0 || invalidArtifacts > 0
    || receipt?.terminalStatus === 'failed') {
    result = hasOutputs ? 'partial' : 'failed'
  } else if (hasOutputs || (artifacts ?? 0) > 0) result = 'partial'
  else result = 'unverified'

  let next: ReceiptNextAction
  if (unavailable) next = 'unavailable'
  else if (completion.allowed) next = 'none'
  else if (accepted) next = 'acceptance'
  else if ((checks?.failed ?? 0) > 0) next = 'verify'
  else if (missingArtifacts > 0 || invalidArtifacts > 0) next = 'artifacts'
  else if (!checks || checks.total === 0 || checks.unknown > 0
    || receipt?.verification?.status !== 'passed') next = 'verify'
  else if ((gaps ?? 0) > 0) next = 'gaps'
  else next = 'review'

  return {
    result,
    hasOutputs,
    changes,
    artifacts,
    artifactsPresent,
    missingArtifacts,
    invalidArtifacts,
    gaps,
    checks,
    cost,
    next,
    completion,
  }
}

/** 把字节数格式化成可读体积（回执里的产物大小）。 */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'
  const units = ['B', 'KB', 'MB', 'GB']
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit += 1
  }
  const rounded = unit === 0 ? Math.round(value) : Math.round(value * 10) / 10
  return `${rounded} ${units[unit]}`
}
