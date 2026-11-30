/**
 * useAgentControl.ts — Marguerite 浏览器控制模式的共用控制权状态机。
 *
 * 借鉴来源：两张 Muse 产品截图里的通用交互模式（代理侧栏、任务卡片、
 * 控制权交接、任务与心跳栏），只借鉴模式，不复制 Muse 的图片、字体、
 * 代码、文案与商标。Mallow 仍是 Marguerite 自己的原创角色。
 *
 * 本模块是**前端本地状态机**，不是真实浏览器控制：
 * - 它只决定“谁在控制”这个界面状态（idle / running / paused /
 *   user-control），以及任务卡片、Heartbeat 节流的派生状态；
 * - 它不打开标签页、不点击页面、不执行任何浏览器动作；
 * - 真实控制需要尚未实现的 Tauri 后端命令（见设计稿
 *   docs/design/browser-control-mode-2026-11-30.md §1.5），未接线时
 *   组件必须明确标为未接线，绝不能把本地状态说成“已控制浏览器”。
 *
 * 写法范例是 useToolchainProbe.ts 的诚实规则：失败/未知一律显式
 * 表达，绝不把未知写成另一种状态；非法输入降级，不抛错。
 *
 * 安全不变式（测试覆盖）：
 * - 接管（take-control）与停止（stop）是本地同步动作，永不等待
 *   后端：用户随时能拿回控制权、随时能停；
 * - 重复接管是幂等的：已在 user-control 时再接管，状态不变；
 * - 停止后状态必为 idle，且当前任务被清空；
 * - 交还（hand-back）只有在接管前有进行中任务时才回到 running，
 *   否则回到 idle，不凭空“恢复”一个不存在的任务。
 */
import { computed, ref } from 'vue'
import type { ComputedRef, Ref } from 'vue'

export type AgentControlState = 'idle' | 'running' | 'paused' | 'user-control'

export type AgentControlEvent =
  | 'start'
  | 'pause'
  | 'resume'
  | 'take-control'
  | 'hand-back'
  | 'stop'

export interface AgentControlTransition {
  state: AgentControlState
  /** 转换是否真的改变了状态（重复接管 / 非法转换返回 false）。 */
  changed: boolean
  /** 未改变时的原因；改变时为 null。 */
  reason: string | null
}

export interface AgentControlHistoryEntry {
  event: AgentControlEvent
  from: AgentControlState
  to: AgentControlState
  changed: boolean
  /** ISO 时间戳。 */
  at: string
}

/** 历史记录上限：只保留最近的条目，避免无界增长。 */
export const AGENT_CONTROL_HISTORY_LIMIT = 50

/**
 * 纯状态转换函数（不依赖 Vue，可无组件单测）。
 *
 * @param state 当前状态
 * @param event 要应用的事件
 * @param hadActiveTask 交还时是否有进行中的任务（决定 hand-back 的去向）
 */
export function transitionControl(
  state: AgentControlState,
  event: AgentControlEvent,
  hadActiveTask = false,
): AgentControlTransition {
  switch (event) {
    case 'start':
      if (state === 'idle') return { state: 'running', changed: true, reason: null }
      return { state, changed: false, reason: `Cannot start while ${state}.` }
    case 'pause':
      if (state === 'running') return { state: 'paused', changed: true, reason: null }
      return { state, changed: false, reason: `Cannot pause while ${state}.` }
    case 'resume':
      if (state === 'paused') return { state: 'running', changed: true, reason: null }
      return { state, changed: false, reason: `Cannot resume while ${state}.` }
    case 'take-control':
      if (state === 'running' || state === 'paused')
        return { state: 'user-control', changed: true, reason: null }
      if (state === 'user-control')
        return { state, changed: false, reason: 'Already in user control.' }
      return { state, changed: false, reason: 'Nothing to take over while idle.' }
    case 'hand-back':
      if (state !== 'user-control')
        return { state, changed: false, reason: `Cannot hand back while ${state}.` }
      return {
        state: hadActiveTask ? 'running' : 'idle',
        changed: true,
        reason: null,
      }
    case 'stop':
      if (state === 'idle')
        return { state, changed: false, reason: 'Already stopped.' }
      return { state: 'idle', changed: true, reason: null }
  }
}

/** 控制状态 → Mallow 表情：控制权变化必须在娃娃身上可见。 */
export function controlToDollState(
  state: AgentControlState,
): 'idle' | 'working' | 'thinking' | 'listening' {
  switch (state) {
    case 'running':
      return 'working'
    case 'paused':
      return 'thinking'
    case 'user-control':
      return 'listening'
    case 'idle':
    default:
      return 'idle'
  }
}

/** 控制状态 → 面板横幅文案（Marguerite 自己的文案，非复制）。 */
export function controlBannerText(state: AgentControlState): string {
  switch (state) {
    case 'running':
      return 'Mallow 正在控制浏览器'
    case 'paused':
      return '已暂停 — Mallow 在等你'
    case 'user-control':
      return '你正在控制浏览器 — Mallow 已让出控制权'
    case 'idle':
    default:
      return '未在控制浏览器'
  }
}

// ---------------------------------------------------------------------------
// 任务卡片
// ---------------------------------------------------------------------------

export type AgentTaskStatus =
  | 'queued'
  | 'running'
  | 'paused'
  | 'done'
  | 'failed'
  | 'stopped'
  | 'not-wired'

export interface AgentTaskItem {
  id: string
  title: string
  detail?: string
  status: AgentTaskStatus
  /** 0–100；只有 running/paused 的任务才有意义，未知时为 null。 */
  progress?: number | null
}

export function taskStatusLabel(status: AgentTaskStatus): string {
  switch (status) {
    case 'queued':
      return '排队中'
    case 'running':
      return '进行中'
    case 'paused':
      return '已暂停'
    case 'done':
      return '已完成'
    case 'failed':
      return '失败'
    case 'stopped':
      return '已停止'
    case 'not-wired':
      return '未接线'
  }
}

/** 任务是否处于“进行中、可被接管/停止”的状态。 */
export function isTaskActive(task: AgentTaskItem): boolean {
  return task.status === 'running' || task.status === 'paused'
}

// ---------------------------------------------------------------------------
// Heartbeat 节流（纯函数，可无组件单测）
// ---------------------------------------------------------------------------

/**
 * 距上次心跳是否已满一个间隔。节流规则：
 * - intervalMs <= 0 → 永不触发（未配置不是“立即触发”）；
 * - 从未跑过（lastRunAtMs 为 null）→ 可以触发；
 * - now 早于 lastRunAt（时钟回拨）→ 不触发，不编造。
 */
export function shouldFireHeartbeat(
  lastRunAtMs: number | null,
  nowMs: number,
  intervalMs: number,
): boolean {
  if (intervalMs <= 0) return false
  if (lastRunAtMs === null) return true
  if (nowMs < lastRunAtMs) return false
  return nowMs - lastRunAtMs >= intervalMs
}

/** 下次心跳时间（毫秒时间戳）；从未跑过或未配置时为 null。 */
export function nextHeartbeatAt(
  lastRunAtMs: number | null,
  intervalMs: number,
): number | null {
  if (intervalMs <= 0 || lastRunAtMs === null) return null
  return lastRunAtMs + intervalMs
}

// ---------------------------------------------------------------------------
// 响应式 composable：组件共用这一份
// ---------------------------------------------------------------------------

export interface UseAgentControlOptions {
  /** 外部通知：每次状态变化后调用（宿主借此通知后端，失败不影响本地状态）。 */
  onChange?: (entry: AgentControlHistoryEntry) => void
}

export interface UseAgentControl {
  state: Ref<AgentControlState>
  /** 当前任务 id；停止或交还无任务时为 null。 */
  activeTaskId: Ref<string | null>
  history: Ref<AgentControlHistoryEntry[]>
  dollState: ComputedRef<'idle' | 'working' | 'thinking' | 'listening'>
  bannerText: ComputedRef<string>
  /** 是否正在由 Mallow 控制（running 或 paused）。 */
  isAgentControlling: ComputedRef<boolean>
  /** 是否由用户控制。 */
  isUserControlling: ComputedRef<boolean>
  dispatch: (event: AgentControlEvent, taskId?: string) => AgentControlTransition
  start: (taskId?: string) => AgentControlTransition
  pause: () => AgentControlTransition
  resume: () => AgentControlTransition
  /** 接管：同步立即生效，永不等待后端。 */
  takeControl: () => AgentControlTransition
  /** 交还：同步立即生效。 */
  handBack: () => AgentControlTransition
  /** 停止：同步立即生效，并清空当前任务。 */
  stop: () => AgentControlTransition
}

export function useAgentControl(options: UseAgentControlOptions = {}): UseAgentControl {
  const state = ref<AgentControlState>('idle')
  const activeTaskId = ref<string | null>(null)
  const history = ref<AgentControlHistoryEntry[]>([])

  const dollState = computed(() => controlToDollState(state.value))
  const bannerText = computed(() => controlBannerText(state.value))
  const isAgentControlling = computed(
    () => state.value === 'running' || state.value === 'paused',
  )
  const isUserControlling = computed(() => state.value === 'user-control')

  function dispatch(
    event: AgentControlEvent,
    taskId?: string,
  ): AgentControlTransition {
    const from = state.value
    const result = transitionControl(from, event, activeTaskId.value !== null)
    if (result.changed) {
      state.value = result.state
      if (event === 'start' && taskId !== undefined) activeTaskId.value = taskId
      if (event === 'stop') activeTaskId.value = null
      if (event === 'hand-back' && result.state === 'idle') activeTaskId.value = null
    }
    const entry: AgentControlHistoryEntry = {
      event,
      from,
      to: result.state,
      changed: result.changed,
      at: new Date().toISOString(),
    }
    history.value = [...history.value, entry].slice(-AGENT_CONTROL_HISTORY_LIMIT)
    options.onChange?.(entry)
    return result
  }

  return {
    state,
    activeTaskId,
    history,
    dollState,
    bannerText,
    isAgentControlling,
    isUserControlling,
    dispatch,
    start: (taskId?: string) => dispatch('start', taskId),
    pause: () => dispatch('pause'),
    resume: () => dispatch('resume'),
    takeControl: () => dispatch('take-control'),
    handBack: () => dispatch('hand-back'),
    stop: () => dispatch('stop'),
  }
}
