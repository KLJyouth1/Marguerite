import type { ArtifactPayload } from './rpc'
import type { IconName } from '@/utils/icons'

export interface Attachment {
  kind: 'inline' | 'staged' | 'inline_pending' | 'uploading' | 'failed'
  local_id: number
  name: string
  mime: string
  size?: number
  data?: string
  dataUrl?: string
  file_uuid?: string
  expires_at?: number
  ttl_seconds?: number
  error?: string
  file?: File
}

export interface DisplayAttachment {
  kind: 'inline' | 'staged' | 'file'
  displayId: string
  renderKey: string
  name: string
  mime: string
  size?: number
  data?: string
  dataUrl?: string
  /** Base64 bytes retained in memory for downloads; never rendered into the DOM. */
  downloadData?: string
  /** Original optimistic upload retained in memory so a sent file stays downloadable. */
  localFile?: File
  download_url?: string
  sha256_ref?: string
}

export interface ChatPendingItem {
  text: string
  attachments: Attachment[]
  intent: string | null
  /** 入队时冻结的外部会话包摘要；普通队列在 drain 时按它发送，不能读取后来修改的卡片。 */
  sessionRefs?: import('@/composables/chat/contextRefs').SessionRefSendRef[]
  /** Delivery state for an explicit steer attempt that still owns this queue item. */
  deliveryState?: 'steering' | 'retryable'
  /** Session that owned this item when it entered the in-memory queue. */
  ownerSessionKey?: string
  /** chat.send request whose canonical response may carry this item to a child. */
  ownerRequestId?: string
  // Hidden control sends (e.g. meta-preflight confirmation) carry the provider
  // text in `text`, the visible bubble in `displayTextOverride`, and skip the
  // normal user-bubble push / composer consumption on drain.
  hiddenControl?: boolean
  displayTextOverride?: string
  // Stable ingress identity for a queued hidden control. Provider-setup
  // handoffs reuse it across remounts/tabs so Gateway idempotency can collapse
  // duplicate resumes of the same original intent.
  clientRequestId?: string
  /** Session that owns a durable hidden-control intent. */
  hiddenControlSessionKey?: string
  /** Stable transport identity for retrying a hidden control exactly once. */
  hiddenClientRequestId?: string
  hiddenClientMessageId?: string
  /** The visible confirmation bubble was already rendered optimistically. */
  hiddenVisibleCommitted?: boolean
  /** Stable identity for retrying a same-turn steer without creating a second input. */
  steerClientRequestId?: string
  steerClientMessageId?: string
  steerExpectedTurnId?: string
  /** The optimistic user row already exists in the transcript surface. */
  steerVisibleCommitted?: boolean
}

export type HiddenControlDispatchStatus =
  | 'accepted'
  | 'queued'
  | 'rejected'
  | 'unknown'

export type HiddenControlDispatchReason =
  | 'accepted'
  | 'queued'
  | 'already_queued'
  | 'queue_full'
  | 'discarded'
  | 'invalid_request'
  | 'outbox_conflict'
  | 'outbox_persist_failed'
  | 'send_rejected'
  | 'response_unknown'

/**
 * Machine-owned result for a hidden control send. `accepted` is the only state
 * that proves the Gateway durably owns the request; `queued` is recoverable
 * local work and must keep its persisted source intent until a later accepted
 * result arrives.
 */
export interface HiddenControlDispatchResult {
  status: HiddenControlDispatchStatus
  reason: HiddenControlDispatchReason
  clientRequestId: string
  sessionKey: string
}

export interface ChatRouterCell {
  kind: 'real' | 'decoy'
  tier: string
  tiers: string[]
  displayName: string
  model?: string
}

export interface ChatRouterTierConfig {
  model: string
  supportsImage: boolean
  imageOnly: boolean
}

export interface ChatToolCall {
  toolId: string
  name: string
  displayName: string
  groupId?: string
  inputRaw?: string
  inputPreview: string
  isRunning: boolean
  status: '' | 'success' | 'error'
  isError: boolean
  result: string
  resultPreview: string
  sources?: unknown
  isOpen: boolean
  /** 工具结果元数据（tool_result 帧的 metadata；当前仅电脑操控截图使用）。 */
  metadata?: Record<string, unknown>
  /**
   * 引擎真实审批裁决（来自 ToolCall 事件的 `approval` 字段）。
   * 缺失表示后端没有给出裁决（例如非高自主本机工具），不补默认值。
   */
  approval?: 'approved' | 'pending' | 'denied'
}

export type ChatToolCallRenderItem = ChatToolCall & {
  renderKey: string
}

// Context travels with an expanded tool payload so the full-result viewer can
// describe the content without trying to reverse-engineer it from its title.
// `inputRaw` is already part of the rendered tool trace; the viewer only uses
// it to extract safe display metadata such as a read_file path.
export interface ToolResultContext {
  toolName?: string
  inputRaw?: string
  section?: 'input' | 'result' | 'error'
}

export interface ChatToolCallGroup {
  groupId: string
  operationKey: string
  label: string
  iconName: IconName
  calls: ChatToolCallRenderItem[]
  secondary: string
  isRunning: boolean
  isError: boolean
  status: '' | 'success' | 'error'
}

export interface ChatStreamSegment {
  type: 'text' | 'tool-group' | 'interrupt'
  raw?: string
  html?: string
  dirty?: boolean
  presentation?: 'intermediate' | 'answer'
  groupId?: string
  operationKey?: string
  approvalId?: string
}

export type ChatStreamTimelineItem =
  | {
      type: 'text'
      key: string
      html: string
      rawText?: string
      presentation?: 'intermediate' | 'answer'
    }
  | { type: 'tool-group'; key: string; group: ChatToolCallGroup }
  | {
      type: 'interrupt'
      key: string
      approvalId: string
      part: Extract<import('./parts').ChatPart, { type: 'interrupt' }>
    }

export type ChatRole = 'user' | 'assistant' | 'system' | 'error' | 'router' | string

export type ChatRunStatusState =
  | 'idle'
  | 'queued'
  | 'running'
  | 'approval_pending'
  | 'interrupted'
  | 'failed'
  | 'timeout'
  | 'cancelled'

export type ChatSteerDisposition =
  | 'steering'
  | 'applied'
  | 'promoted'
  | 'cancelled'
  | 'rejected'

export interface ChatSteerCapability {
  mode: 'same_turn' | 'queue_only' | 'disabled'
  expected_turn_id?: string
  input_kinds?: string[]
  reason?: string
}

export interface ChatTurnOutcome {
  turnId: string
  taskId?: string
  status: string
  kind?: string
  reason?: string
  cancellationSource?: string
  startedAt?: number | string
  finishedAt?: number | string
  retryable?: boolean
}

export interface ChatRunTask {
  status?: string
  task_id?: string
  taskId?: string
  started_at?: number | string
  startedAt?: number | string
  finished_at?: number | string
  finishedAt?: number | string
  terminal_reason?: string
  terminalReason?: string
  task_group_count?: number
  taskGroupCount?: number
  turn_id?: string
  turnId?: string
  steer_capability?: ChatSteerCapability
  steerCapability?: ChatSteerCapability
  turn_outcome?: Record<string, unknown>
  turnOutcome?: Record<string, unknown>
}

export interface ChatRunStatus {
  status: ChatRunStatusState
  label: string
  task: ChatRunTask | null
}

export interface ChatRunStatusSource {
  run_status?: string
  runStatus?: string
  active_task?: ChatRunTask | null
  activeTask?: ChatRunTask | null
  last_task?: ChatRunTask | null
  lastTask?: ChatRunTask | null
}

export interface RawToolCallPayload extends Record<string, unknown> {
  type?: string
  id?: string
  toolId?: string
  tool_use_id?: string
  name?: string
  tool_name?: string
  input?: unknown
  result?: unknown
  user_input_request?: unknown
  content?: unknown
  output?: unknown
  sources?: unknown
  is_error?: boolean
  isError?: boolean
  error?: unknown
  /** 权威成败信号（Rust 网关按落盘的 `tool_ok` 下发；缺省 = 未知）。 */
  ok?: boolean
  execution_status?: { status?: string }
  groupId?: string
  group_id?: string
}

export interface ChatTimelineSegment extends Record<string, unknown> {
  type?: string
  raw?: string
  text?: string
  groupId?: string
  group_id?: string
  approvalId?: string
  approval_id?: string
}

export interface ChatModelCallSegment {
  model_call_id?: string
  modelCallId?: string
  iteration?: number
  start_codepoint?: number
  startCodepoint?: number
  end_codepoint?: number
  endCodepoint?: number
}

/**
 * 单轮真实耗时/成本快照。只由现有事件流采集：
 * `ttftMs` / `firstToolMs` / `totalMs` 取不到就是 null（界面显示 `—`）；
 * `costUsd` 只有服务商回传计价时才有值，前端不按价目表估算。
 */
export interface ChatTurnMetrics {
  startedAt: number
  ttftMs: number | null
  firstToolMs: number | null
  totalMs: number | null
  toolCalls: number
  inputTokens: number | null
  outputTokens: number | null
  costUsd: number | null
  directAnswer: boolean | null
  model: string
}

export interface ChatUsagePayload {
  model?: string
  routed_model?: string
  input_tokens?: number
  inputTokens?: number
  output_tokens?: number
  outputTokens?: number
  cached_tokens?: number
  reasoning_tokens?: number
  cost_usd?: number
  costUsd?: number
  routed_tier?: string
  routing_source?: string
  total_savings_pct?: number
  totalSavingsPct?: number
  total_savings_usd?: number
  totalSavingsUsd?: number
  savings_usd?: number
  savingsUsd?: number
  savings_pct?: number
  savingsPct?: number
  model_usage_breakdown?: ChatEnsembleUsageRow[]
  modelUsageBreakdown?: ChatEnsembleUsageRow[]
  ensemble_trace?: ChatEnsembleTrace
  ensembleTrace?: ChatEnsembleTrace
  route_plan?: Record<string, unknown>
  routePlan?: Record<string, unknown>
  model_call_segments?: ChatModelCallSegment[]
  modelCallSegments?: ChatModelCallSegment[]
  /** V017 routing-decision id — presence is what makes a turn rateable. */
  decision_id?: string
  __savings_ui_suppressed?: boolean
  [key: string]: unknown
}

export interface ChatEnsembleUsageRow {
  role?: string
  profile?: string
  label?: string
  provider?: string
  model?: string
  sample_index?: number
  input_tokens?: number
  inputTokens?: number
  output_tokens?: number
  outputTokens?: number
  reasoning_tokens?: number
  reasoningTokens?: number
  cached_tokens?: number
  cachedTokens?: number
  cache_write_tokens?: number
  cacheWriteTokens?: number
  billed_cost?: number
  billedCost?: number
  cost_usd?: number
  costUsd?: number
  cost_source?: string
  costSource?: string
  elapsed_ms?: number
  elapsedMs?: number
  ok?: boolean
  error?: string
  error_code?: string
  errorCode?: string
  [key: string]: unknown
}

export interface ChatEnsembleTrace {
  mode?: string
  profile?: string
  successful_proposers?: number
  total_candidates?: number
  fallback_used?: boolean
  fallback_reason?: string
  final_request_role?: string
  llm_request_count?: number
  candidates?: ChatEnsembleUsageRow[]
  [key: string]: unknown
}

export interface ChatEnsembleMetaModel {
  role: string
  label: string
  provider: string
  model: string
  modelShort: string
  input: number
  output: number
  costUsd: number
  sampleIndex?: number
  // Per-member lifecycle from live progress or a settled ensemble trace.
  status?: 'running' | 'done' | 'failed' | 'skipped'
  elapsedMs?: number
  error?: string
  errorCode?: string
}

export interface ChatEnsembleMeta {
  profile: string
  modelCount: number
  totalCandidates: number
  requestCount: number
  fallbackUsed: boolean
  fallbackReason: string
  costUsd: number
  savedUsd: number
  savedPct: number
  models: ChatEnsembleMetaModel[]
}

/** Per-turn model reasoning captured from thinking deltas / done backfill. */
export interface ChatReasoning {
  text: string
  seconds: number
}

/** A non-conversational maintenance event rendered inside transcript chronology. */
export interface ChatMaintenanceEvent {
  kind: 'context_compaction'
  compactionId: string
  source: string
  state: 'running' | 'completed' | 'skipped' | 'stale' | 'cancelled' | 'failed'
  durability: string
  detail?: string
  removedCount?: number
  keptCount?: number
}

export interface ChatMessage {
  role: ChatRole
  text: string
  ts: string | number | null
  /** Stable client-only identity for optimistic rows before the backend assigns messageId. */
  clientId?: string
  reasoning?: ChatReasoning
  routerDecision?: import('./rpc').RouterDecisionPayload | null
  /** 自动升档原因；只读展示，不改写用户的手动档位。 */
  effortNotice?: string
  artifacts?: ArtifactPayload[]
  tool_calls?: RawToolCallPayload[]
  planRevisions?: import('./plans').PlanRevisionSnapshot[]
  timeline?: ChatTimelineSegment[]
  attachments?: DisplayAttachment[]
  provenanceKind?: string
  provenanceSourceSessionKey?: string
  provenanceSourceTool?: string
  /** Durable causal turn identity restored from transcript turn_context. */
  turnId?: string
  /** 客户端消息 id：发送失败时错误帧与乐观用户行之间唯一的回合关联。 */
  turnClientId?: string
  /** Same-turn input lifecycle, sourced only from durable context or typed events. */
  inputDisposition?: ChatSteerDisposition
  /** Monotonic server revision for the disposition state machine. */
  inputDispositionRevision?: number
  steerClientRequestId?: string
  steerClientMessageId?: string
  /** Physical model call that durably applied this same-turn adjustment. */
  steerModelCallId?: string
  steerAppliedIteration?: number
  steerRestored?: boolean
  /** Local Stop was requested; the server disposition remains authoritative. */
  steerStopRequested?: boolean
  /** Original turn when this accepted adjustment was promoted into a follow-up. */
  promotedFromTurnId?: string
  turnOutcome?: ChatTurnOutcome
  interrupted?: boolean
  /** 本轮流未收到任何完成标记（引擎 `Done.truncated`），回答可能是残缺的。 */
  truncated?: boolean
  routerState?: string
  routerSettled?: boolean
  // Live-accumulated ensemble members for the in-flight router strip, grown by
  // `session.event.ensemble_progress` deltas before the final `done` arrives.
  ensemble?: ChatEnsembleMeta
  messageId?: string
  usage?: ChatUsagePayload
  turn_usage?: ChatUsagePayload
  /** 本轮小结的真实指标（仅本进程内可测；历史轮次计时为 null）。 */
  turnMetrics?: ChatTurnMetrics
  model?: string
  input?: number
  input_tokens?: number
  output?: number
  output_tokens?: number
  restoredFromHistory?: boolean
  /** Durable transcript maintenance restored from chat.history metadata. */
  maintenance?: ChatMaintenanceEvent
  statusHistory?: import('./parts').StatusPart[]
  /** Live approval/clarify snapshots referenced by interrupt timeline segments. */
  interrupts?: Extract<import('./parts').ChatPart, { type: 'interrupt' }>[]
  stopNotice?: boolean
  /** Client terminal error retained until history contains a durable error row. */
  terminalNotice?: boolean
  /** Typed terminal error code (e.g. 'sandbox_threshold_exceeded') carried on
   *  role:'error' messages so the renderer can offer a recovery action. */
  errorCode?: string
  /** A1-4：预算终止是否允许「继续执行」（病态循环为 false）。 */
  budgetCanContinue?: boolean
  /** 错误卡技术细节（只放后端真实提供的字段，缺项由 UI 显示「未提供」）。 */
  errorDetail?: import('@/utils/chat/providerFailure').ProviderErrorDetail
}

export interface ChatMessageMeta {
  model: string
  modelShort: string
  input: number
  output: number
  hasTokens: boolean
  cachedTokens: number
  reasoningTokens: number
  costUsd: number
  hasSaved: boolean
  savedLabel: string
  turnSavedPct?: number
  ensemble?: ChatEnsembleMeta
  /** Routing-decision id from turn usage; thumbs render only when present. */
  decisionId?: string
}

export interface ChatRenderedMessage {
  id?: string
  clientId?: string
  sourceIndex?: number
  role: string
  displayRole: string
  roleLabel: string
  text: string
  timeStr: string
  /** Raw message timestamp (epoch ms or ISO string) so components can derive a
   *  live relative + absolute label without re-running the renderedMessages map. */
  ts?: string | number | null
  showHeader: boolean
  isStreaming?: boolean
  messageId?: string
  restoredFromHistory?: boolean
  /** Stable identity of the owning user turn for client-only UI continuity. */
  turnKey?: string
  inputDisposition?: ChatSteerDisposition
  maintenance?: ChatMaintenanceEvent
  inputDispositionRevision?: number
  turnOutcome?: ChatTurnOutcome
  /** 本轮小结的真实指标；缺失时组件按历史事实降级，计时显示 `—`。 */
  turnMetrics?: ChatTurnMetrics
  /** 自动升档原因；仅展示，不改变用户的手动档位。 */
  effortNotice?: string
  hasAttachments?: boolean
  attachments?: DisplayAttachment[]
  toolCalls?: ChatToolCall[]
  planRevisions?: import('./plans').PlanRevisionSnapshot[]
  timelineItems?: ChatStreamTimelineItem[]
  artifacts?: ArtifactPayload[]
  meta?: ChatMessageMeta
  reasoning?: ChatReasoning
  interrupted?: boolean
  /** 本轮流未收到任何完成标记（引擎 `Done.truncated`），回答可能是残缺的。 */
  truncated?: boolean
  /** The turn ended with a terminal error after this partial assistant output. */
  terminalFailure?: boolean
  /** 错误卡技术细节（见 ChatMessage.errorDetail）。 */
  errorDetail?: import('@/utils/chat/providerFailure').ProviderErrorDetail
  provenanceKind?: string
  provenanceSourceSessionKey?: string
  provenanceSourceTool?: string
  daySeparator?: boolean
  dayLabel?: string
  isRouterStrip?: boolean
  /** Stable per-turn render identity. Unlike the router event message id, this
   *  does not change when a live strip is replaced by its settled trace. */
  routerTurnKey?: string
  routerState?: string
  routerSource?: string
  routerObserve?: boolean
  routerStatic?: boolean
  routerSettled?: boolean
  routerPanel?: string
  routerMode?: import('./modelRouting').ModelRoutingMode
  /** Bloom 融合路由的 AI 自动编排形态（Solo Agent / MAX Dual-Leader / Expert Team / Cluster）。 */
  routerStrategy?: string
  ensemble?: ChatEnsembleMeta
  gridCells?: ChatRouterCell[]
  winnerIdx?: number
  /** 本回合的失败转移记录（主模型失败、备用模型接住时非空）。
   *  从 `ChatMessage.routerDecision.failover` 带下来，供路由条渲染可见降级徽标。 */
  routerFailover?: import('./rpc').RouterFailoverRecord[]
  parts?: import('./parts').ChatPart[]
  sources?: import('./parts').SourcePart[]
  statusHistory?: import('./parts').StatusPart[]
  stopNotice?: boolean
  /** Typed terminal error code, propagated from the raw message so the error
   *  card can render a recovery action (e.g. resume after a sandbox pause). */
  errorCode?: string
  /** A1-4：预算终止是否允许「继续执行」（病态循环为 false，只给普通重试）。 */
  budgetCanContinue?: boolean
}
