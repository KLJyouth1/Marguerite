/**
 * 智能体当前这一轮 run 的共享状态（外壳状态视频的 `working` / `done` 来源）。
 *
 * 为什么要有这个 store
 * --------------------
 * run 生命周期原本只活在 `views/ChatView.vue` 自己的 live-turn 里（`isStreaming` +
 * `runStatus`），外壳（App.vue 的顶栏 / 侧栏）根本读不到，所以头像只能显示
 * idle / thinking / waiting / error 四态。为了补上 `working` / `done` 又不发明假状态，
 * 这里把 ChatView **已经算好**的 `ChatRunStatusState` 上提成一份只读镜像：
 *
 *   ChatView（有权访问 live-turn）  ──applyRunStatus──▶  agentRun store  ──▶  外壳头像
 *
 * ⚠️ 边界：本文件**不得** import live-turn 的内部模块（useChatTurnLog / turnParity /
 * foldTurn 这一组）—— `scripts/check-architecture.mjs` 的 live-turn import fence
 * 明令它们只能在 `src/composables/chat/` 或 `views/ChatView.vue` 里出现。
 * 所以写入方是 ChatView（合法层），本 store 只接受一个已经归一化的状态字符串。
 * 这样既拿到了真实信号，又没把 live-turn 的 reducer 泄漏到外壳。
 *
 * 状态映射（全部来自真实事件，无一处是 UI 自己编的）：
 *   queued            → thinking   已入队、尚未跑起来
 *   running           → working    run.step.started … run.finished
 *   approval_pending  → waiting    PlanGate / 审批卡挂起
 *   failed | timeout  → error      run 失败 / 超时
 *   cancelled | interrupted → idle 用户主动停：不是故障，不喊 error
 *   idle（此前在跑）  → done       结束后 4s 内亮一次，然后自动落回 idle
 */
import { ref } from 'vue'
import { defineStore } from 'pinia'
import type { ChatRunStatusState } from '@/types/chat'

/** 外壳头像是「仪表」，只认这六个态（与 AgentAvatar 的六态一一对应）。 */
export type AgentRunPhase = 'idle' | 'thinking' | 'working' | 'waiting' | 'done' | 'error'

/** `done` 的展示窗口：结束后 4s 内亮一次，然后自动落回 idle。 */
export const AGENT_RUN_DONE_DECAY_MS = 4000

/** 仍在进行中的 phase —— 用来判断「从跑到停」的那个边沿。 */
export function isLiveRunPhase(phase: AgentRunPhase): boolean {
  return phase === 'thinking' || phase === 'working' || phase === 'waiting'
}

/**
 * 纯函数：`runStatus.status` + 上一个 phase → 下一个 phase。
 *
 * 之所以要看 prev：`idle` 既可能是「从来没跑过」，也可能是「刚跑完」。
 * 只有后者才算 `done`；而 `error` 一旦成立就保持到下一轮 run 开始，
 * 否则一次失败会被下一帧 idle 抹掉，等于对用户撒谎。
 */
export function nextAgentRunPhase(prev: AgentRunPhase, status: ChatRunStatusState): AgentRunPhase {
  switch (status) {
    case 'queued':
      return 'thinking'
    case 'running':
      return 'working'
    case 'approval_pending':
      return 'waiting'
    case 'failed':
    case 'timeout':
      return 'error'
    case 'cancelled':
    case 'interrupted':
      return 'idle'
    case 'idle':
    default:
      if (isLiveRunPhase(prev)) return 'done'
      return prev === 'error' ? 'error' : 'idle'
  }
}

export const useAgentRunStore = defineStore('agentRun', () => {
  const phase = ref<AgentRunPhase>('idle')
  /** 最近一次写入方（诊断用：目前只有 chat）。 */
  const source = ref<'chat' | null>(null)
  let decayTimer: ReturnType<typeof setTimeout> | null = null

  function clearDecay() {
    if (decayTimer !== null) {
      clearTimeout(decayTimer)
      decayTimer = null
    }
  }

  /** 写入一次真实 run 状态。重复写入同一 phase 不会重置 `done` 的退役计时。 */
  function applyRunStatus(status: ChatRunStatusState, from: 'chat' = 'chat') {
    const next = nextAgentRunPhase(phase.value, status)
    source.value = from
    if (next === phase.value) return
    // 已在 `done` 展示窗口内时，重复的 idle 是同一事实的再播报，不该提前熄灭亮环。
    if (phase.value === 'done' && next === 'idle') return
    clearDecay()
    phase.value = next
    if (next === 'done') {
      decayTimer = setTimeout(() => {
        decayTimer = null
        if (phase.value === 'done') phase.value = 'idle'
      }, AGENT_RUN_DONE_DECAY_MS)
    }
  }

  /** 离开会话 / 判不出会话时回到 idle：外壳不保留上一个会话的结论。 */
  function reset() {
    clearDecay()
    phase.value = 'idle'
    source.value = null
  }

  return { phase, source, applyRunStatus, reset }
})
