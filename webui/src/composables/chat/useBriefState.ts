// 任务简报状态层（task #20 · 桌面端「任务简报卡」）。
//
// 铁律（与 `utils/chat/taskAxis.ts` 同源）：简报数据**只能**来自 `brief.*` RPC
// 响应与 `session.event.brief_updated` 事件，绝不从消息文本推导。唯一例外是
// distill 失败桩记录里的 `verbatim`——它是本次请求**原样提交出去的那句话**的
// 回显（请求输入，不是从转录里猜出来的简报内容），用于「重新生成」重试闭环。
//
// RPC 契约（core 侧并行施工，字段名逐字对齐；单测全部 mock 这一层）：
//   brief.distill {sessionKey,message,profileId?,contextDepth?}
//     -> {ok,briefId,revision,profileId,verbatim,brief:{...}}
//   brief.get {briefId}
//   brief.update {briefId,brief} -> {ok,revision}；冲突 code=brief_revision_conflict
//   brief.confirmRun {briefId} -> {ok,runId,sessionKey,taskId}
//   错误 code：brief_llm_unavailable（可重试）；method-not-found（旧网关，降级提示）。
//
// 两层结构（沿用 useTaskWorkspace 的惯例）：
//   1. `createBriefState()` —— 纯状态机（无 Pinia/RPC 依赖），可单测。
//   2. `useBriefStateStore` —— 跨组件共享的 Pinia 单例（卡片与事件分发共用一份）。
// `createBriefController` 是 RPC 编排层：pendingAction 重入守卫照抄
// useChatPlans 的 owner-Symbol 模式（同一时刻只允许一个 brief.* 变更在飞）。
import { ref, type Ref } from 'vue'
import { defineStore } from 'pinia'

/** distill/get 响应与 brief_updated 帧里的简报七段 + openQuestions。 */
export interface BriefResourceItem { label: string; ref: string }
export interface BriefConstraintItem { text: string; kind: string }
export interface BriefStepItem { title: string; detail: string; parallelizable: boolean }
export interface BriefAcceptanceItem { text: string }
export interface BriefOpenQuestion { text: string; blocking: boolean }
export interface BriefSections {
  goal: string
  background: string
  resources: BriefResourceItem[]
  constraints: BriefConstraintItem[]
  steps: BriefStepItem[]
  acceptance: BriefAcceptanceItem[]
  deliverableFormat: string
  openQuestions: BriefOpenQuestion[]
}

/** draft → edited → confirmed → executing → done，只进不退（远端事件不得把执行中卡片降回草稿）。 */
export type BriefPhase = 'draft' | 'edited' | 'confirmed' | 'executing' | 'done'
/** 如实记录的失败类别（空串 = 无错误）。method_not_found = 旧网关无 brief.*。 */
export type BriefErrorCode = '' | 'llm_unavailable' | 'method_not_found' | 'unknown'
/** 在飞的变更动作；null = 空闲。按钮 working 文案与禁用以它为准。 */
export type BriefActionKind = 'distill' | 'update' | 'confirm' | 'reload' | null

export interface BriefRecord {
  briefId: string
  sessionKey: string
  revision: number
  profileId: string
  /** 用户原话（RPC 响应字段；失败桩为请求回显，见文件头铁律说明）。 */
  verbatim: string
  brief: BriefSections
  phase: BriefPhase
  /** brief.confirmRun 返回的运行身份（未确认时为空串）。 */
  runId: string
  taskId: string
  /** brief.update 撞上 brief_revision_conflict：卡片提示重载而非静默覆盖。 */
  conflict: boolean
  errorCode: BriefErrorCode
  updatedAt: number
}

const PHASE_ORDER: Record<BriefPhase, number> = {
  draft: 0,
  edited: 1,
  confirmed: 2,
  executing: 3,
  done: 4,
}

/** 会话内最多保留的简报条数（新旧排序：最新在前）。 */
const MAX_BRIEFS_PER_SESSION = 8

type RpcClient = {
  call: <T = unknown>(method: string, params?: Record<string, unknown>) => Promise<T>
}

function asRecord(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' ? (value as Record<string, unknown>) : {}
}

function asString(value: unknown): string {
  return typeof value === 'string' ? value : ''
}

function asBoolean(value: unknown): boolean {
  return value === true
}

function asRevision(value: unknown): number | null {
  if (typeof value === 'number' && Number.isFinite(value) && value >= 0) return Math.floor(value)
  if (typeof value === 'string' && value.trim() !== '' && Number.isFinite(Number(value))) {
    return Math.max(0, Math.floor(Number(value)))
  }
  return null
}

function pick(record: Record<string, unknown>, ...keys: string[]): unknown {
  for (const key of keys) {
    if (record[key] !== undefined) return record[key]
  }
  return undefined
}

/** 数组条目归一化：容忍对象/字符串两种线上形状，缺字段补空而不是丢整段。 */
function asList(value: unknown): Record<string, unknown>[] {
  if (!Array.isArray(value)) return []
  const out: Record<string, unknown>[] = []
  for (const item of value) {
    if (typeof item === 'string') out.push({ text: item })
    else if (item && typeof item === 'object') out.push(item as Record<string, unknown>)
  }
  return out
}

/**
 * Minimal client-side defense for unresolved blocking questions.
 * This is NOT the backend authorization/resolution closure: core currently
 * emits no resolved/answer field and confirm_run has no matching guard.
 */
export function unresolvedBlockingQuestions(sections: BriefSections | null | undefined): number {
  if (!sections || !Array.isArray(sections.openQuestions)) return 0
  return sections.openQuestions.filter(q => q && q.blocking === true).length
}

export function emptyBriefSections(): BriefSections {
  return {
    goal: '',
    background: '',
    resources: [],
    constraints: [],
    steps: [],
    acceptance: [],
    deliverableFormat: '',
    openQuestions: [],
  }
}

/** 深拷贝编辑草稿：编辑态改动不回写记录，直到 brief.update 被接受。 */
export function cloneBriefSections(sections: BriefSections): BriefSections {
  return {
    goal: sections.goal,
    background: sections.background,
    resources: sections.resources.map(item => ({ ...item })),
    constraints: sections.constraints.map(item => ({ ...item })),
    steps: sections.steps.map(item => ({ ...item })),
    acceptance: sections.acceptance.map(item => ({ ...item })),
    deliverableFormat: sections.deliverableFormat,
    openQuestions: sections.openQuestions.map(item => ({ ...item })),
  }
}

/**
 * 归一化 `brief` 对象（camelCase 为主，snake_case 兜底 —— 与网关其它帧的双拼写
 * 容忍惯例一致）。缺字段 = 空串/空数组：卡片会如实显示「未提供」，绝不造假数据。
 */
export function normalizeBriefSections(raw: unknown): BriefSections {
  const p = asRecord(raw)
  const sections = emptyBriefSections()
  sections.goal = asString(pick(p, 'goal'))
  sections.background = asString(pick(p, 'background'))
  sections.deliverableFormat = asString(pick(p, 'deliverableFormat', 'deliverable_format'))
  sections.resources = asList(p.resources).map(item => ({
    label: asString(item.label),
    ref: asString(item.ref),
  }))
  sections.constraints = asList(p.constraints).map(item => ({
    text: asString(item.text),
    kind: asString(item.kind),
  }))
  sections.steps = asList(p.steps).map(item => ({
    // 裸字符串步骤（降级帧）落到 title，不丢内容。
    title: asString(item.title) || asString(item.text),
    detail: asString(item.detail),
    parallelizable: asBoolean(item.parallelizable),
  }))
  sections.acceptance = asList(p.acceptance).map(item => ({
    text: asString(item.text),
  }))
  sections.openQuestions = asList(pick(p, 'openQuestions', 'open_questions')).map(item => ({
    text: asString(item.text),
    blocking: asBoolean(item.blocking),
  }))
  return sections
}

function normalizePhase(value: unknown): BriefPhase | null {
  const phase = asString(value)
  return phase === 'draft' || phase === 'edited' || phase === 'confirmed'
    || phase === 'executing' || phase === 'done'
    ? phase
    : null
}

function frameSessionKeyOf(payload: Record<string, unknown>): string {
  return asString(pick(payload, 'session_key', 'sessionKey', 'key'))
}

/**
 * 错误分类（lib/rpc.ts 在 rejection 上挂 `error.code`，数字/字符串都可能）：
 * - `brief_revision_conflict` → 乐观锁冲突（调用方特判，不走这里）
 * - `brief_llm_unavailable`   → llm_unavailable（可重试文案）
 * - -32601 / method_not_found / 「method 不存在」话术 → method_not_found（旧网关降级）
 * - 其余 → unknown（toast 原文兜底）
 */
export function classifyBriefError(error: unknown): BriefErrorCode {
  if (!error || typeof error !== 'object') return 'unknown'
  const err = error as { code?: unknown; message?: unknown }
  const code = String(err.code ?? '')
  if (code === 'brief_llm_unavailable') return 'llm_unavailable'
  if (code === 'method_not_found' || code === '-32601') return 'method_not_found'
  const message = String(err.message ?? '').toLowerCase()
  if (message.includes('method') && (message.includes('not found') || message.includes('unknown'))) {
    return 'method_not_found'
  }
  return 'unknown'
}

/** code === 'brief_revision_conflict'（乐观锁冲突，非通用错误分类）。 */
export function isRevisionConflict(error: unknown): boolean {
  const code = (error as { code?: unknown } | null)?.code
  return String(code ?? '') === 'brief_revision_conflict'
}

export function createBriefState() {
  /** 最新在前；按 sessionKey 归属（跨会话不串数据）。 */
  const records = ref<BriefRecord[]>([])

  function indexOf(briefId: string): number {
    return records.value.findIndex(record => record.briefId && record.briefId === briefId)
  }

  function find(briefId: string): BriefRecord | undefined {
    const index = indexOf(briefId)
    return index >= 0 ? records.value[index] : undefined
  }

  function latestFor(sessionKey: string): BriefRecord | undefined {
    if (!sessionKey) return undefined
    return records.value.find(record => record.sessionKey === sessionKey)
  }

  function unshift(record: BriefRecord) {
    records.value.unshift(record)
    const others = records.value.filter(item => item.sessionKey === record.sessionKey)
    if (others.length > MAX_BRIEFS_PER_SESSION) {
      for (const stale of others.slice(MAX_BRIEFS_PER_SESSION)) {
        const index = records.value.indexOf(stale)
        if (index >= 0) records.value.splice(index, 1)
      }
    }
  }

  /** 只进不退的相位推进。 */
  function advancePhase(record: BriefRecord, next: BriefPhase) {
    if (PHASE_ORDER[next] > PHASE_ORDER[record.phase]) record.phase = next
  }

  /**
   * distill/get 成功响应 → 记录。已有同 briefId 记录时按 revision 收敛
   * （响应修订号 ≥ 本地才覆盖内容；相位只进不退）；新响应插到最前。
   */
  function upsertResponse(payload: unknown, sessionKey: string): BriefRecord | null {
    const p = asRecord(payload)
    if (p.ok === false) return null
    const briefId = asString(pick(p, 'briefId', 'brief_id'))
    const revision = asRevision(p.revision) ?? 0
    const sections = normalizeBriefSections(p.brief)
    const verbatim = asString(p.verbatim)
    const profileId = asString(pick(p, 'profileId', 'profile_id'))
    if (!briefId) return null
    const existing = find(briefId)
    if (existing) {
      if (revision >= existing.revision) {
        existing.revision = revision
        existing.brief = sections
        if (verbatim) existing.verbatim = verbatim
        if (profileId) existing.profileId = profileId
        const phase = normalizePhase(p.phase)
        if (phase) advancePhase(existing, phase)
        existing.conflict = false
        existing.errorCode = ''
        existing.updatedAt = Date.now()
      }
      return existing
    }
    const record: BriefRecord = {
      briefId,
      sessionKey,
      revision,
      profileId,
      verbatim,
      brief: sections,
      phase: normalizePhase(p.phase) ?? 'draft',
      runId: '',
      taskId: '',
      conflict: false,
      errorCode: '',
      updatedAt: Date.now(),
    }
    advancePhase(record, 'draft')
    unshift(record)
    return record
  }

  /**
   * `session.event.brief_updated` 分发（ChatView 事件层已按会话过滤，这里再
   * 自守一次 —— 双通道订阅下同一帧可能到达两次，revision 门保证幂等）。
   * 未见过该 briefId 且帧自带全量数据时直接收养（新窗口/刷新后的补课路径）。
   */
  function applyEvent(payload: unknown): boolean {
    const p = asRecord(payload)
    const briefId = asString(pick(p, 'briefId', 'brief_id'))
    if (!briefId) return false
    const revision = asRevision(p.revision)
    const existing = find(briefId)
    if (existing) {
      if (revision === null || revision <= existing.revision) return false
      existing.revision = revision
      if (p.brief !== undefined) existing.brief = normalizeBriefSections(p.brief)
      const verbatim = asString(p.verbatim)
      if (verbatim) existing.verbatim = verbatim
      const phase = normalizePhase(p.phase)
      if (phase) advancePhase(existing, phase)
      const runId = asString(pick(p, 'runId', 'run_id'))
      if (runId) existing.runId = runId
      const taskId = asString(pick(p, 'task_id', 'taskId'))
      if (taskId) existing.taskId = taskId
      existing.conflict = false
      existing.errorCode = ''
      existing.updatedAt = Date.now()
      return true
    }
    const sessionKey = frameSessionKeyOf(p)
    if (!sessionKey || revision === null) return false
    const record: BriefRecord = {
      briefId,
      sessionKey,
      revision,
      profileId: asString(pick(p, 'profileId', 'profile_id')),
      verbatim: asString(p.verbatim),
      brief: normalizeBriefSections(p.brief),
      phase: normalizePhase(p.phase) ?? 'draft',
      runId: asString(pick(p, 'runId', 'run_id')),
      taskId: asString(pick(p, 'task_id', 'taskId')),
      conflict: false,
      errorCode: '',
      updatedAt: Date.now(),
    }
    unshift(record)
    return true
  }

  /** distill 失败桩：卡片仍能呈现原话 + 诚实错误 + 「重新生成」重试入口。 */
  function beginFailure(sessionKey: string, verbatim: string, code: BriefErrorCode): BriefRecord {
    const record: BriefRecord = {
      briefId: '',
      sessionKey,
      revision: 0,
      profileId: '',
      verbatim,
      brief: emptyBriefSections(),
      phase: 'draft',
      runId: '',
      taskId: '',
      conflict: false,
      errorCode: code,
      updatedAt: Date.now(),
    }
    unshift(record)
    return record
  }

  /** brief.update 被接受：新修订号 + 编辑相位 + 清除冲突/错误。 */
  function markSaved(briefId: string, revision: number | null) {
    const record = find(briefId)
    if (!record) return
    if (revision !== null) record.revision = revision
    advancePhase(record, 'edited')
    record.conflict = false
    record.errorCode = ''
    record.updatedAt = Date.now()
  }

  /** 乐观锁冲突：保留本地修订号，标记冲突让 UI 提供「重载最新」。 */
  function markConflict(briefId: string) {
    const record = find(briefId)
    if (!record) return
    record.conflict = true
    record.updatedAt = Date.now()
  }

  /** brief.confirmRun 成功：卡片进入执行态，执行活动由既有事件流承载。 */
  function markConfirmed(briefId: string, runId: string, taskId: string) {
    const record = find(briefId)
    if (!record) return
    record.runId = runId
    record.taskId = taskId
    advancePhase(record, 'executing')
    record.conflict = false
    record.errorCode = ''
    record.updatedAt = Date.now()
  }

  function reset() {
    records.value = []
  }

  return {
    records,
    find,
    latestFor,
    upsertResponse,
    applyEvent,
    beginFailure,
    markSaved,
    markConflict,
    markConfirmed,
    reset,
  }
}

export type BriefState = ReturnType<typeof createBriefState>

/**
 * 控制器需要的状态子集。Pinia 会把 setup store 里的 ref 解包，`BriefState`
 * 整体结构在 store 上并不成立（records 变数组）——控制器只调方法，
 * 这个接口让「纯工厂」与「store 单例」两侧都能结构满足。
 */
export interface BriefStateSource {
  find?(briefId: string): BriefRecord | undefined
  upsertResponse(payload: unknown, sessionKey: string): BriefRecord | null
  applyEvent(payload: unknown): boolean
  beginFailure(sessionKey: string, verbatim: string, code: BriefErrorCode): BriefRecord
  markSaved(briefId: string, revision: number | null): void
  markConflict(briefId: string): void
  markConfirmed(briefId: string, runId: string, taskId: string): void
}

/**
 * Pinia 单例：卡片（读写视图）与 ChatView 的事件分发必须共享同一份记录，
 * 否则 brief_updated 帧更新了没人看的那份。理由同 `useTaskWorkspaceStore`。
 */
export const useBriefStateStore = defineStore('chatBrief', () => createBriefState())

/**
 * RPC 编排层。重入守卫照抄 useChatPlans：`pendingAction` 非空直接返回 false，
 * finally 里只有 owner Symbol 仍匹配才清空（防止迟到的旧请求清掉新状态）。
 */
export function createBriefController<S extends BriefStateSource = BriefState>(deps: {
  rpc: RpcClient
  sessionKey: Ref<string>
  notifyError: (message: string) => void
  state?: S
}) {
  const state: S = deps.state ?? (createBriefState() as unknown as S)
  const pendingAction = ref<BriefActionKind>(null)
  let mutationOwner: symbol | null = null

  function errorMessage(error: unknown): string {
    return error instanceof Error ? error.message : String(error)
  }

  /** 契约参数逐字：{sessionKey,message,profileId?,contextDepth?}（可选参数本期不发）。 */
  async function distill(rawMessage: string, options?: { profileId?: string; contextDepth?: number }): Promise<boolean> {
    const key = deps.sessionKey.value
    const message = rawMessage.trim()
    if (!key || !message || pendingAction.value) return false
    const owner = Symbol('brief-mutation')
    mutationOwner = owner
    pendingAction.value = 'distill'
    try {
      const params: Record<string, unknown> = { sessionKey: key, message }
      if (options?.profileId) params.profileId = options.profileId
      if (options?.contextDepth !== undefined) params.contextDepth = options.contextDepth
      const response = await deps.rpc.call<unknown>('brief.distill', params)
      const record = state.upsertResponse(response, key)
      if (!record) {
        state.beginFailure(key, message, 'unknown')
        deps.notifyError('brief.distill returned an unusable payload')
        return false
      }
      return true
    } catch (error) {
      const code = classifyBriefError(error)
      state.beginFailure(key, message, code)
      // llm / 旧网关两种失败由卡片给出可行动 i18n 文案；其余原样 toast。
      if (code === 'unknown') deps.notifyError(errorMessage(error))
      return false
    } finally {
      if (mutationOwner === owner) {
        mutationOwner = null
        pendingAction.value = null
      }
    }
  }

  async function update(briefId: string, brief: BriefSections): Promise<boolean> {
    if (!briefId || pendingAction.value) return false
    const owner = Symbol('brief-mutation')
    mutationOwner = owner
    pendingAction.value = 'update'
    try {
      const response = await deps.rpc.call<unknown>('brief.update', { briefId, brief })
      const result = asRecord(response)
      if (result.ok === false) {
        deps.notifyError('brief.update was rejected')
        return false
      }
      state.markSaved(briefId, asRevision(result.revision))
      return true
    } catch (error) {
      if (isRevisionConflict(error)) {
        // 乐观锁冲突不是「失败后重试」，而是「他方已改」：卡片提示重载合并。
        state.markConflict(briefId)
        return false
      }
      const code = classifyBriefError(error)
      if (code === 'unknown') deps.notifyError(errorMessage(error))
      return false
    } finally {
      if (mutationOwner === owner) {
        mutationOwner = null
        pendingAction.value = null
      }
    }
  }

  async function confirmRun(briefId: string): Promise<boolean> {
    if (!briefId || pendingAction.value) return false
    // Defense in depth for direct controller calls. A state source without
    // lookup cannot prove resolution; refuse rather than send an unguarded RPC.
    const record = state.find?.(briefId)
    if (!record || unresolvedBlockingQuestions(record.brief) > 0) return false
    const owner = Symbol('brief-mutation')
    mutationOwner = owner
    pendingAction.value = 'confirm'
    try {
      const response = await deps.rpc.call<unknown>('brief.confirmRun', { briefId })
      const result = asRecord(response)
      if (result.ok === false) {
        deps.notifyError('brief.confirmRun was rejected')
        return false
      }
      state.markConfirmed(
        briefId,
        asString(pick(result, 'runId', 'run_id')),
        asString(pick(result, 'task_id', 'taskId')),
      )
      return true
    } catch (error) {
      const code = classifyBriefError(error)
      if (code === 'unknown') deps.notifyError(errorMessage(error))
      return false
    } finally {
      if (mutationOwner === owner) {
        mutationOwner = null
        pendingAction.value = null
      }
    }
  }

  /** 冲突后的补课读取：以网关修订号为准重新收养，清掉冲突标记。 */
  async function reload(briefId: string): Promise<boolean> {
    if (!briefId || pendingAction.value) return false
    const key = deps.sessionKey.value
    const owner = Symbol('brief-mutation')
    mutationOwner = owner
    pendingAction.value = 'reload'
    try {
      const response = await deps.rpc.call<unknown>('brief.get', { briefId })
      const record = state.upsertResponse(response, key)
      if (!record) {
        deps.notifyError('brief.get returned an unusable payload')
        return false
      }
      return true
    } catch (error) {
      const code = classifyBriefError(error)
      if (code === 'unknown') deps.notifyError(errorMessage(error))
      return false
    } finally {
      if (mutationOwner === owner) {
        mutationOwner = null
        pendingAction.value = null
      }
    }
  }

  return {
    state,
    pendingAction,
    distill,
    update,
    confirmRun,
    reload,
  }
}

export type BriefController = ReturnType<typeof createBriefController>
