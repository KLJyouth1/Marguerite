/**
 * 会话执行时间轴的取数 / 范围操作编排。
 *
 * 关键约束：范围不是前端过滤。`load(range)` 把 since/until 原样发给后端
 * `sessions.timeline`，界面上的「范围内 N / 全会话 M」直接读后端 `scopeTotals`；
 * 范围回退走 `sessions.timeline.revert`，后端只把窗内改动放进执行集合。
 */
import { ref } from 'vue'
import {
  normalizeTimelineResponse,
  type SessionTimelineResponse,
  type SelectionRange,
} from './timelineModel'

type TimelineRpc = {
  call: (method: string, params?: Record<string, unknown>) => Promise<unknown>
  supportsMethod?: (method: string) => boolean
}

export type TimelineState = 'idle' | 'loading' | 'list' | 'empty' | 'error' | 'degraded'

export interface ScopeRevertFailure {
  path: string
  code: string
  error: string
}

export interface ScopeRevertResult {
  ok: boolean
  reverted: number
  alreadyReverted: number
  failed: number
  failures: ScopeRevertFailure[]
  paths: number
  candidates: number
  totalSessionChanges: number
  excludedByRange: number
  error?: string
  code?: string
}

/** 请求参数是纯函数，守卫测试可以直接断言「范围真的进了请求」。 */
export function timelineRequestParams(
  sessionKey: string,
  range: SelectionRange | null,
): Record<string, unknown> {
  const params: Record<string, unknown> = { sessionKey: sessionKey.trim() }
  if (range) {
    params.since = Math.floor(range.sinceMs)
    params.until = Math.floor(range.untilMs)
  }
  return params
}

export function revertRequestParams(
  sessionKey: string,
  range: SelectionRange,
): Record<string, unknown> {
  return {
    sessionKey: sessionKey.trim(),
    since: Math.floor(range.sinceMs),
    until: Math.floor(range.untilMs),
  }
}

export function useSessionTimeline(options: {
  rpc: TimelineRpc
  sessionKey: () => string
}) {
  const state = ref<TimelineState>('idle')
  const response = ref<SessionTimelineResponse | null>(null)
  const errorMessage = ref('')
  const loading = ref(false)
  const reverting = ref(false)
  const scopedView = ref(false)
  const revertResult = ref<ScopeRevertResult | null>(null)

  async function load(range: SelectionRange | null = null): Promise<boolean> {
    const session = options.sessionKey().trim()
    if (!session) {
      state.value = 'idle'
      response.value = null
      return false
    }
    if (options.rpc.supportsMethod && !options.rpc.supportsMethod('sessions.timeline')) {
      state.value = 'degraded'
      response.value = null
      return false
    }
    loading.value = true
    errorMessage.value = ''
    scopedView.value = range !== null
    revertResult.value = null
    try {
      const raw = await options.rpc.call(
        'sessions.timeline',
        timelineRequestParams(session, range),
      )
      const normalized = normalizeTimelineResponse(raw)
      response.value = normalized
      if (!normalized.ok) {
        state.value = 'error'
        errorMessage.value = normalized.error || normalized.code || ''
        return false
      }
      state.value = normalized.events.length ? 'list' : 'empty'
      return true
    } catch (error) {
      state.value = 'error'
      errorMessage.value = error instanceof Error ? error.message : String(error)
      response.value = null
      return false
    } finally {
      loading.value = false
    }
  }

  async function revertRange(range: SelectionRange): Promise<ScopeRevertResult | null> {
    const session = options.sessionKey().trim()
    if (!session || reverting.value) return null
    if (options.rpc.supportsMethod && !options.rpc.supportsMethod('sessions.timeline.revert')) {
      return null
    }
    reverting.value = true
    try {
      const raw = await options.rpc.call(
        'sessions.timeline.revert',
        revertRequestParams(session, range),
      ) as Record<string, unknown> | null
      const result: ScopeRevertResult = {
        ok: raw?.ok === true,
        reverted: Number(raw?.reverted ?? 0),
        alreadyReverted: Number(raw?.alreadyReverted ?? 0),
        failed: Number(raw?.failed ?? 0),
        failures: Array.isArray(raw?.failures)
          ? (raw.failures as ScopeRevertFailure[])
          : [],
        paths: Number(raw?.paths ?? 0),
        candidates: Number(raw?.candidates ?? 0),
        totalSessionChanges: Number(raw?.totalSessionChanges ?? 0),
        excludedByRange: Number(raw?.excludedByRange ?? 0),
        error: typeof raw?.error === 'string' ? raw.error : undefined,
        code: typeof raw?.code === 'string' ? raw.code : undefined,
      }
      revertResult.value = result
      return result
    } catch (error) {
      const result: ScopeRevertResult = {
        ok: false,
        reverted: 0,
        alreadyReverted: 0,
        failed: 0,
        failures: [],
        paths: 0,
        candidates: 0,
        totalSessionChanges: 0,
        excludedByRange: 0,
        error: error instanceof Error ? error.message : String(error),
      }
      revertResult.value = result
      return result
    } finally {
      reverting.value = false
    }
  }

  return {
    state,
    response,
    errorMessage,
    loading,
    reverting,
    scopedView,
    revertResult,
    load,
    revertRange,
  }
}
