/**
 * useMallowPetAgentFeed — 把网关的真实会话 / 任务事件翻译成桌宠事件。
 *
 * 为什么需要它：`MallowPetWindow` 早就有真实事件入口（`agentEvent` prop 与
 * `defineExpose().applyAgentEvent`），但**没有任何生产者** —— 桌宠窗口是独立
 * webview，主窗口的事件流到不了它，于是娃娃在真实应用里只会 idle / dozing /
 * greeting / petted，「系统按状态自动切换」在真机上并不成立。这里只做
 * 「真实事件 → 桌宠事件」的翻译，不发明状态、不编造文案。
 *
 * 纪律：
 *  · 只订阅 `RpcEventMap` 里真实存在的事件名；`to_state` 不在表内一律忽略，
 *    绝不映射成某个「看起来合理」的状态；
 *  · 终止事件（done / error）在一个回合内只放行一次：`sessions.changed(turn_end)`
 *    与 `session.event.task_group.done` 可能为同一回合各来一条，放行两次会让养成把
 *    一次任务记成两次；
 *  · `message` / `taskId` 只透传事件里真实存在的原文，没有就不传；
 *  · `at` 用收到事件的时间（契约允许「宿主没给就用收到时的时间」），不伪造事件时间。
 */
import { ref, type Ref } from 'vue'
import type { MallowPetAgentEvent, MallowPetAgentEventType } from './useMallowPet'

/** 最小事件源契约：`stores/rpc` 的 `on` 与 `lib/rpc` 的 `RpcClient.on` 都满足。 */
export interface MallowPetEventSource {
  on(event: string, handler: (payload: unknown) => void): () => void
}

/** `session.event.state_change` 的 `to_state` → 桌宠事件；表外的一律忽略。 */
const STATE_CHANGE_MAP: Record<string, MallowPetAgentEventType> = {
  thinking: 'agent-thinking',
  streaming: 'agent-working',
  tool_calling: 'agent-working',
  tool_use: 'agent-working',
  running: 'agent-working',
}

interface RawEventPayload {
  to_state?: unknown
  toState?: unknown
  run_status?: unknown
  runStatus?: unknown
  occasion?: unknown
  message?: unknown
  terminal_message?: unknown
  terminalMessage?: unknown
  terminal_reason?: unknown
  terminalReason?: unknown
  task_id?: unknown
  taskId?: unknown
  turn_id?: unknown
  turnId?: unknown
}

function asRecord(value: unknown): RawEventPayload | null {
  return value && typeof value === 'object' ? (value as RawEventPayload) : null
}

function asText(value: unknown): string | undefined {
  return typeof value === 'string' && value.length > 0 ? value : undefined
}

function firstText(...values: unknown[]): string | undefined {
  for (const value of values) {
    const text = asText(value)
    if (text) return text
  }
  return undefined
}

export interface MallowPetAgentFeed {
  /** 最近一次翻译出的真实事件；没有任何事件时为 null。 */
  event: Ref<MallowPetAgentEvent | null>
  /** 订阅全部相关事件，返回取消订阅函数（重复调用只退订一次）。 */
  subscribe(): () => void
}

export function useMallowPetAgentFeed(source: MallowPetEventSource): MallowPetAgentFeed {
  const event = ref<MallowPetAgentEvent | null>(null)
  /** 一个回合只放行一次终止事件；任何开始态事件都会重新上膛。 */
  let terminalArmed = true
  let lastTerminalKey: string | null = null

  function terminalKey(raw: RawEventPayload | null): string | null {
    if (!raw) return null
    return firstText(raw.turn_id, raw.turnId, raw.task_id, raw.taskId) ?? null
  }

  function emit(type: MallowPetAgentEventType, raw: RawEventPayload | null): void {
    if (type === 'agent-done' || type === 'agent-error') {
      if (!terminalArmed) return
      const key = terminalKey(raw)
      if (key !== null && key === lastTerminalKey) return
      terminalArmed = false
      lastTerminalKey = key
    } else {
      terminalArmed = true
    }
    const message = firstText(
      raw?.terminal_message,
      raw?.terminalMessage,
      raw?.message,
      raw?.terminal_reason,
      raw?.terminalReason,
    )
    const taskId = firstText(raw?.task_id, raw?.taskId)
    event.value = {
      type,
      ...(taskId ? { taskId } : {}),
      ...(message ? { message } : {}),
      at: new Date().toISOString(),
    }
  }

  function onStateChange(payload: unknown): void {
    const raw = asRecord(payload)
    if (!raw) return
    const state = firstText(raw.to_state, raw.toState)
    if (!state) return
    const type = STATE_CHANGE_MAP[state]
    if (!type) return
    emit(type, raw)
  }

  function onSessionsChanged(payload: unknown): void {
    const raw = asRecord(payload)
    if (!raw) return
    const occasion = asText(raw.occasion)
    if (occasion === 'turn_start') {
      emit('agent-working', raw)
      return
    }
    // 只有显式的回合边界才做终止判定：没有 occasion 的 sessions.changed 可能是会话
    // 改名之类的普通变更，判成「任务完成」等于凭空造一次完成。
    if (occasion !== 'turn_end') return
    const status = firstText(raw.run_status, raw.runStatus)
    emit(status === 'error' ? 'agent-error' : 'agent-done', raw)
  }

  function onTaskRunning(payload: unknown): void {
    emit('agent-working', asRecord(payload))
  }

  function onTaskGroupDone(payload: unknown): void {
    emit('agent-done', asRecord(payload))
  }

  function onTaskGroupFailed(payload: unknown): void {
    emit('agent-error', asRecord(payload))
  }

  function onToolUseStart(payload: unknown): void {
    emit('agent-working', asRecord(payload))
  }

  function subscribe(): () => void {
    const offs = [
      source.on('session.event.state_change', onStateChange),
      source.on('sessions.changed', onSessionsChanged),
      source.on('task.running', onTaskRunning),
      source.on('session.event.task_group.done', onTaskGroupDone),
      source.on('session.event.task_group.failed', onTaskGroupFailed),
      source.on('session.event.tool_use_start', onToolUseStart),
    ]
    let closed = false
    return () => {
      if (closed) return
      closed = true
      for (const off of offs) off()
    }
  }

  return { event, subscribe }
}
