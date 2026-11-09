import { computed, getCurrentScope, onScopeDispose, ref, watch, type Ref } from 'vue'

import type { ChatMessage, ChatToolCall } from '@/types/chat'
import type { ArtifactPayload } from '@/types/rpc'
import type { RsArtifact } from '@/components/chat/RightSidebar.vue'
import { useShellLayoutStore } from '@/stores/shellLayout'
import {
  buildTaskAxis,
  latestPlanRunFrom,
  markPlanStepStarted,
  shouldAdoptTaskAxisRun,
  type TaskAxisApproval,
  type TaskAxisNode,
} from '@/utils/chat/taskAxis'
import type { PlanRunSnapshot } from '@/types/plans'
import { normalizePlanRunSnapshot, payloadBelongsToSession } from '@/utils/chat/plans'
import {
  normalizeTeamMembers,
  reduceProgressFrame,
  type MemberActivityMap,
  type TeamMember,
} from '@/composables/useTeamBoard'

/**
 * 右侧侧栏面板状态（从 ChatView 分治迁出）。
 *
 * 承载聊天页右侧边栏的全部面板态：文件变更抽屉、侧栏开关持久化、
 * **任务轴（真实编排状态）**、文件更改列表、产物索引（stale/live 追踪 +
 * artifact.updated 防抖重拉）与系统打开回退。
 * 视图侧只负责把产物索引 / 打开动作等依赖注入进来。
 *
 * ## 任务轴的数据纪律（P1-01）
 *
 * 任务轴只读三条真实来源，绝不从聊天消息投影：
 *   1. `plans.list`（会话过滤）+ `session.event.plan_run` + `session.event.progress`
 *      （kind=step_progress）→ 计划运行步骤的状态 / 依赖 / 失败原因；
 *   2. `team.members` + `session.event.progress`（kind=orchestration）→ 子智能体节点；
 *   3. `session.event.approval` → 挂起的人工审批节点（approvalId）。
 * 找不到任何真实节点时视图显示「本次会话没有计划任务」空态——不用消息冒充。
 *
 * 底部用量计量条**不在这里**：它已改成 ChatView 按会话消息里的真实 usage 求和
 * （`utils/chat/sessionUsage.ts`），不再轮询 usage.status / cache.status。
 */

/** 任务轴行 = 真实编排节点（计划步骤 / 子智能体 / 审批） */
export type SidebarTask = TaskAxisNode

/** 执行流行（Dock 的终端 / 日志切面）：只来自实时工具事件，不读消息正文 */
export interface SidebarExecution {
  title: string
  status: 'running' | 'done' | 'error' | 'pending'
  tools?: string[]
  kind?: 'tool'
  input?: string
  output?: string
  id?: string
}

/** 单条运行记录的正文长度上限（超出截断并标 `…`） */
const RUN_TEXT_LIMIT = 4000

function clipRunText(value: unknown): string {
  const text = typeof value === 'string' ? value : value == null ? '' : JSON.stringify(value, null, 2)
  return text.length > RUN_TEXT_LIMIT ? `${text.slice(0, RUN_TEXT_LIMIT)}\n…` : text
}

/** 侧栏打开时的任务轴轮询间隔：`plans.run.advance` 等手工推进没有事件，靠它对齐。 */
const TASK_AXIS_POLL_MS = 2000
/** 编排帧合并窗口（与团队看板同口径）。 */
const TASK_AXIS_DEBOUNCE_MS = 400

/** 文件更改行（workspace.file_changes.list 归一化） */
export interface SidebarFileChange {
  path: string
  name?: string
  additions: number
  deletions: number
  kind?: 'created' | 'modified' | 'deleted'
}

/** 系统打开结果（artifacts.open_in_system：未启动时携带错误与方法回退标记） */
export interface ArtifactSystemOpenResult {
  launched: boolean
  error?: string
  method?: string
}

type SidebarRpc = {
  call: <T = unknown>(
    method: string,
    params?: Record<string, unknown>,
  ) => Promise<T>
  supportsMethod: (method: string) => boolean
  on: (event: string, handler: (...args: unknown[]) => void) => () => void
}

export interface ChatSidebarPanelsDeps {
  rpc: SidebarRpc
  sessionKey: Ref<string>
  messages: Ref<ChatMessage[]>
  /** 实时工具事件流（只喂 Dock 的执行流切面；任务轴不读它） */
  streamToolCalls: Ref<ChatToolCall[]>
  /** 产物索引（会话级持久索引，stale 判定的对照面） */
  sessionArtifacts: Ref<ArtifactPayload[]>
  loadSessionArtifacts: () => Promise<unknown>
  isStreaming: Ref<boolean>
  streamArtifacts: Ref<ArtifactPayload[]>
  /** 应用内打开（内联编辑 / 预览覆盖层） */
  openArtifact: (artifact: RsArtifact) => void
  /** 系统程序打开（artifacts.open_in_system；未启动成功时由本面板决定回退） */
  openArtifactInSystem: (artifact: RsArtifact) => Promise<ArtifactSystemOpenResult>
}

/** 侧栏产物匹配：id > download_url > 名称 > 路径（与既有行为逐字段一致） */
function findSessionArtifact(artifacts: ArtifactPayload[], a: RsArtifact): RsArtifact | undefined {
  return artifacts.find(art =>
    (art.id && art.id === a.id)
    || (art.download_url && art.download_url === a.download_url)
    || ((art.name || art.filename || '') === (a.name || ''))
    || art.path === a.path,
  )
}

export function useChatSidebarPanels(deps: ChatSidebarPanelsDeps) {
  const { rpc, sessionKey, messages, streamToolCalls, sessionArtifacts } = deps

  // ── 文件更改抽屉 ──
  const fileChangesOpen = ref(false)
  const fileChangesVisible = computed(() => rpc.supportsMethod('workspace.file_changes.list'))

  // ── 侧栏开关（M1 起由 shell store 的 right.v1 单一事实源驱动）──
  // 旧键 `marguerite.chat.rightSidebarOpen` 只在 store 首次 hydrate 时只读回退。
  // 检查器可见 = rightOpen && 面板类型为 inspector；工作台占用同一右槽时让位。
  const shellStore = useShellLayoutStore()
  const rightSidebarOpen = computed<boolean>({
    get: () => shellStore.rightOpen && shellStore.rightPanel === 'inspector',
    set: (open: boolean) => {
      if (open) shellStore.openInspector()
      else shellStore.setRightOpen(false)
    },
  })

  // ── 任务轴：真实编排状态（计划运行 / 子智能体 / 待审批）──
  // 数据只来自 `plans.list` + `team.members` + 三条事件流；**绝不从聊天消息推导**。
  // 运行中的状态变化由 `session.event.plan_run` / `session.event.progress` 实时驱动，
  // 面板打开期间再以 2s 轮询兜底（`plans.run.advance` 这类手工推进不发事件）。
  const taskAxisRun = ref<PlanRunSnapshot | null>(null)
  const taskAxisMembers = ref<TeamMember[]>([])
  const taskAxisActivity = ref<MemberActivityMap>({})
  const taskAxisUpdatedAt = ref<number | null>(null)
  const taskAxisApprovals = ref<TaskAxisApproval[]>([])
  const taskAxisError = ref('')

  const sidebarTasks = computed((): SidebarTask[] => buildTaskAxis({
    planRun: taskAxisRun.value,
    teamMembers: taskAxisMembers.value,
    teamActivity: taskAxisActivity.value,
    teamUpdatedAt: taskAxisUpdatedAt.value,
    approvals: taskAxisApprovals.value,
  }))

  // Dock 的执行流切面只吃实时工具事件（session.event.tool_call/result），
  // 与任务轴分开：任务轴讲「编排进行到哪」，执行流讲「命令跑到哪」。
  const sidebarExecutions = computed((): SidebarExecution[] => streamToolCalls.value.map(tc => ({
    id: `tool:${tc.toolId}`,
    kind: 'tool' as const,
    title: tc.displayName || tc.name,
    status: tc.isRunning ? 'running' as const : (tc.isError ? 'error' as const : 'done' as const),
    tools: [tc.name],
    input: clipRunText(tc.inputRaw || tc.inputPreview || ''),
    output: clipRunText(tc.result || tc.resultPreview || ''),
  })))

  async function refreshTaskAxisRun() {
    if (!rpc.supportsMethod('plans.list')) return
    // 草稿会话没有 key：此时按会话过滤等于「取全局最近一条」，会把别人的计划搬进来。
    const requestedKey = sessionKey.value
    if (!requestedKey) { taskAxisRun.value = null; return }
    try {
      const res = await rpc.call<{ runs?: unknown }>('plans.list', { sessionKey: requestedKey })
      if (sessionKey.value !== requestedKey) return
      const next = latestPlanRunFrom(res)
      if (next) {
        if (shouldAdoptTaskAxisRun(next, taskAxisRun.value)) taskAxisRun.value = next
      } else {
        taskAxisRun.value = null
      }
      taskAxisError.value = ''
    } catch (error) {
      if (sessionKey.value !== requestedKey) return
      // 读取失败如实标注；保留上一份真实快照（它不是编造的，只是可能过期）
      taskAxisError.value = error instanceof Error ? error.message : String(error)
    }
  }

  async function refreshTaskAxisTeam() {
    if (!rpc.supportsMethod('team.members')) return
    // 空 key 时空参会话快照会落到「全局最近一次运行」，同样不能显示。
    const requestedKey = sessionKey.value
    if (!requestedKey) { taskAxisMembers.value = []; taskAxisUpdatedAt.value = null; return }
    try {
      const res = await rpc.call<{ ok?: boolean; members?: unknown; updatedAt?: unknown }>(
        'team.members',
        { session: requestedKey },
      )
      if (sessionKey.value !== requestedKey) return
      if (res?.ok !== true) {
        taskAxisMembers.value = []
        taskAxisUpdatedAt.value = null
        return
      }
      taskAxisMembers.value = normalizeTeamMembers(res.members)
      taskAxisUpdatedAt.value = typeof res.updatedAt === 'number' ? res.updatedAt : null
    } catch {
      // 门控失败不清空：下一轮轮询/事件会再对齐
    }
  }

  async function refreshTaskAxis() {
    await Promise.all([refreshTaskAxisRun(), refreshTaskAxisTeam()])
  }

  function frameSession(payload: Record<string, unknown>, meta?: unknown): string {
    const fromPayload = String(payload.session_key || payload.sessionKey || payload.key || '')
    if (fromPayload) return fromPayload
    const metaRecord = meta && typeof meta === 'object' ? meta as Record<string, unknown> : null
    return String(metaRecord?.session || '')
  }

  function handlePlanRunFrame(payload: unknown) {
    if (!payloadBelongsToSession(payload, sessionKey.value)) return
    const run = normalizePlanRunSnapshot(payload)
    if (!run) return
    if (!shouldAdoptTaskAxisRun(run, taskAxisRun.value)) return
    taskAxisRun.value = run
    taskAxisError.value = ''
  }

  function handleProgressFrame(payload: unknown, meta?: unknown) {
    const record = payload && typeof payload === 'object' ? payload as Record<string, unknown> : null
    if (!record) return
    const owner = frameSession(record, meta)
    if (owner && owner !== sessionKey.value) return
    if (record.kind === 'step_progress') {
      const stepId = String(record.stepId || '')
      if (record.phase === 'started') {
        const next = markPlanStepStarted(taskAxisRun.value, stepId)
        if (next) taskAxisRun.value = next
      } else if (record.phase === 'finished') {
        // 完成态以 `plans.list` 为准（手工推进/重试后快照可能更靠后）
        scheduleTaskAxisRefresh()
      }
      return
    }
    if (record.kind !== 'orchestration') return
    const next = reduceProgressFrame(taskAxisActivity.value, record, Date.now())
    if (next) taskAxisActivity.value = next
    scheduleTaskAxisRefresh()
  }

  function handleApprovalFrame(payload: unknown, meta?: unknown) {
    const record = payload && typeof payload === 'object' ? payload as Record<string, unknown> : null
    if (!record) return
    const id = String(record.approval_id || record.approvalId || record.id || '').trim()
    if (!id) return
    const owner = frameSession(record, meta)
    // 没有会话归属的审批无法确认属于本会话 → 不显示（宁可空态，也不串会话）
    if (!owner || owner !== sessionKey.value) return
    const resolved = typeof record.resolution === 'string' || typeof record.approved === 'boolean'
    if (resolved) {
      taskAxisApprovals.value = taskAxisApprovals.value.filter(item => item.approvalId !== id)
      return
    }
    const next: TaskAxisApproval = {
      approvalId: id,
      toolName: String(record.tool_name || record.toolName || record.tool || ''),
      command: String(record.command || ''),
      ...(record.namespace ? { namespace: String(record.namespace) } : {}),
    }
    const existing = taskAxisApprovals.value.filter(item => item.approvalId !== id)
    taskAxisApprovals.value = [...existing, next]
  }

  let taskAxisDebounceTimer: ReturnType<typeof setTimeout> | null = null
  function scheduleTaskAxisRefresh() {
    if (taskAxisDebounceTimer !== null) return
    taskAxisDebounceTimer = setTimeout(() => {
      taskAxisDebounceTimer = null
      void refreshTaskAxis()
    }, TASK_AXIS_DEBOUNCE_MS)
  }

  // 会话切换：旧会话的节点必须立刻清空，避免「上一单的任务」冒充本次会话。
  watch(sessionKey, () => {
    taskAxisRun.value = null
    taskAxisMembers.value = []
    taskAxisActivity.value = {}
    taskAxisUpdatedAt.value = null
    taskAxisApprovals.value = []
    taskAxisError.value = ''
    void refreshTaskAxis()
  }, { flush: 'sync' })

  // 面板打开期间轮询兜底；关闭即停（不占后台预算）。
  let taskAxisPollTimer: ReturnType<typeof setInterval> | null = null
  watch(rightSidebarOpen, (open) => {
    if (open) {
      void refreshTaskAxis()
      if (taskAxisPollTimer === null) {
        taskAxisPollTimer = setInterval(() => void refreshTaskAxis(), TASK_AXIS_POLL_MS)
      }
      return
    }
    if (taskAxisPollTimer !== null) {
      clearInterval(taskAxisPollTimer)
      taskAxisPollTimer = null
    }
  }, { immediate: true })

  void refreshTaskAxis()
  const taskAxisUnsubs = [
    rpc.on('session.event.plan_run', handlePlanRunFrame),
    rpc.on('session.event.progress', handleProgressFrame),
    rpc.on('session.event.approval', handleApprovalFrame),
    rpc.on('exec.approval.requested', handleApprovalFrame),
    rpc.on('exec.approval.resolved', handleApprovalFrame),
    rpc.on('plugin.approval.requested', handleApprovalFrame),
    rpc.on('plugin.approval.resolved', handleApprovalFrame),
  ]
  if (getCurrentScope()) {
    onScopeDispose(() => {
      taskAxisUnsubs.forEach(unsubscribe => unsubscribe())
      if (taskAxisPollTimer !== null) clearInterval(taskAxisPollTimer)
      if (taskAxisDebounceTimer !== null) clearTimeout(taskAxisDebounceTimer)
    })
  }

  // ── 文件更改列表（侧栏打开时拉取）──
  const sidebarChanges = ref<SidebarFileChange[]>([])
  async function refreshSidebarChanges() {
    if (!rpc.supportsMethod('workspace.file_changes.list')) return
    try {
      const res = await rpc.call<{ changes?: Array<Record<string, unknown>> }>('workspace.file_changes.list', {})
      sidebarChanges.value = (res.changes || []).map(c => {
        const p = String(c.path || '')
        const k = String(c.kind || c.change_type || 'modified')
        return {
          path: p,
          name: p.split(/[\\/]/).pop() || p,
          additions: Number(c.additions || c.lines_added || 0),
          deletions: Number(c.deletions || c.lines_deleted || 0),
          kind: (k === 'created' || k === 'deleted' ? k : 'modified') as SidebarFileChange['kind'],
        }
      })
    } catch { /* ignore */ }
  }
  watch(rightSidebarOpen, (open) => { if (open) refreshSidebarChanges() })

  // ── 产物编辑/系统打开 ──
  const editingArtifact = ref<RsArtifact | null>(null)
  function onSidebarOpenArtifact(a: RsArtifact) {
    // 在应用内：打开内联编辑 / 预览覆盖层（markdown/text/csv 可编辑，其余走预览/系统打开）
    const artifact = findSessionArtifact(sessionArtifacts.value, a)
    if (artifact) {
      editingArtifact.value = artifact
    }
  }
  function onArtifactInlineSaved() {
    void reloadSidebarArtifacts()
  }
  async function onSidebarOpenArtifactSystem(a: RsArtifact) {
    const artifact = findSessionArtifact(sessionArtifacts.value, a)
    if (!artifact) return
    const result = await deps.openArtifactInSystem(artifact)
    if (!result.launched && result.error) {
      // 没有可用的系统启动器时，退化为应用内预览，避免死路
      if (result.method !== 'gateway-fallback') deps.openArtifact(artifact)
    }
  }

  // ── 诊断：消息中引用了产物、但索引侧边栏为空，提示用户重试重载 ──
  const sidebarDiagnostics = computed<string[]>(() => {
    if (sessionArtifacts.value.length > 0) return []
    const referenced = new Set<string>()
    for (const msg of messages.value) {
      const refs = (msg as unknown as { artifact_refs?: Array<Record<string, unknown>> }).artifact_refs
      if (Array.isArray(refs)) {
        for (const r of refs) {
          const p = String(r.path || r.name || '')
          if (p) referenced.add(p)
        }
      }
    }
    return Array.from(referenced)
  })

  async function reloadSidebarArtifacts() {
    try {
      await deps.loadSessionArtifacts()
    } catch (error) {
      // 后台重拉失败：保留旧索引，但必须留痕，否则「有产物却列表空」无从排查。
      console.warn('useChatSidebarPanels: reloadSidebarArtifacts failed', error)
    }
  }

  // ── artifact.updated 订阅：后端一旦发出即重拉索引 ──
  // 防抖 + 去重：单次保存可能触发多次事件（多分片写入），避免并发重拉打满网关。
  let artifactUpdatedTimer: ReturnType<typeof setTimeout> | null = null
  const artifactUpdatedKeys = new Set<string>()
  // 后端有更新版本、但侧边栏当前行仍指向旧内容时，暂存其 key 用于标 stale；
  // 重拉索引后再清除，让状态点回归「就绪」。
  const staleKeySet = new Set<string>()
  const staleKeys = computed<string[]>(() => Array.from(staleKeySet))
  function onArtifactUpdated(payload: { session_key?: string; sessionKey?: string; key?: string; id?: string | number }) {
    const evSession = payload?.session_key || payload?.sessionKey || ''
    if (evSession && evSession !== sessionKey.value) return
    const key = evSession || 'default'
    if (artifactUpdatedKeys.has(key)) return
    artifactUpdatedKeys.add(key)
    // 事件命中侧边栏已有产物 → 先标记 stale，等待重拉。
    const incomingId = payload?.id
    if (incomingId != null && sessionArtifacts.value.some((a) => String(a.id) === String(incomingId))) {
      staleKeySet.add(String(incomingId))
    }
    if (artifactUpdatedTimer) clearTimeout(artifactUpdatedTimer)
    artifactUpdatedTimer = setTimeout(() => {
      artifactUpdatedKeys.clear()
      staleKeySet.clear()
      void reloadSidebarArtifacts()
    }, 250)
  }

  // ── 流式期间的「更新中」态：live 产物 key（仅在 isStreaming 时计入）──
  // turn 结束后 isStreaming 翻 false，自动清空。
  const liveKeys = computed<string[]>(() =>
    deps.isStreaming.value
      ? deps.streamArtifacts.value.map((a) => String(a.id || a.download_url || `${a.path}|${a.name}`))
      : [],
  )

  /** Turn 收尾重同步：兜底重拉索引 + 清 stale（无 artifact.updated 事件的网关也能对齐）。 */
  function resyncArtifactsAfterTurn() {
    void reloadSidebarArtifacts()
    staleKeySet.clear()
  }

  /** 任务轴读取失败的如实说明（空串 = 最近一次读取成功） */
  const taskAxisUnavailable = computed(() => taskAxisError.value)
  /** 计划运行状态（头部展示「运行中 / 已暂停 / 部分完成」；无运行 = 空串） */
  const taskAxisRunStatus = computed(() => taskAxisRun.value?.status ?? '')

  return {
    fileChangesOpen,
    fileChangesVisible,
    rightSidebarOpen,
    sidebarTasks,
    sidebarExecutions,
    taskAxisRunStatus,
    taskAxisUnavailable,
    refreshTaskAxis,
    sidebarChanges,
    refreshSidebarChanges,
    onSidebarOpenArtifact,
    onSidebarOpenArtifactSystem,
    editingArtifact,
    onArtifactInlineSaved,
    sidebarDiagnostics,
    reloadSidebarArtifacts,
    onArtifactUpdated,
    staleKeys,
    liveKeys,
    resyncArtifactsAfterTurn,
  }
}
