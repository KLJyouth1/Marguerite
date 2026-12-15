/**
 * 外壳里的「智能体此刻在做什么」—— 只读映射，**不新造业务状态**。
 *
 * 状态视频是仪表，不是动画装饰：它必须由真实事件驱动。外壳可见的真实信号有三类：
 *
 *   ① 全局审批计数 `approvalCount`            → waiting （PlanGate / 审批卡挂起）
 *   ② RPC 连接态 `rpc.state`                  → thinking（握手中）/ error（已断开）
 *   ③ 当前会话这一轮 run 的 phase（store 镜像）→ thinking / working / waiting / error / done
 *
 * ③ 来自 `stores/agentRun.ts`：ChatView 把已经算好的 `ChatRunStatusState` 写进共享
 * store，外壳只读。之前头像缺 `working` / `done` 就是因为 run 生命周期只在 ChatView
 * 里；现在仍然是同一份真实状态，只是多了一条只读通道。
 *
 * 优先级（从高到低）：待人工确认 > 连接断开 > 进行中的 run > 握手中 > 待机。
 * 理由：需要人裁决的事永远先喊；断线比「上一个 run 的结论」更该被看见。
 */
import { computed } from 'vue'
import { useAppStore } from '@/stores/app'
import { useRpcStore } from '@/stores/rpc'
import { useAgentRunStore, type AgentRunPhase } from '@/stores/agentRun'
import type { AgentAvatarState } from '@/components/agent/avatarStates'

export interface AgentAvatarStateSource {
  approvalCount: () => number
  connection: () => 'disconnected' | 'connecting' | 'connected'
  /** 当前会话这一轮 run 的 phase；未接会话时恒为 idle。 */
  runPhase?: () => AgentRunPhase
}

/** 纯函数（可单测）：把真实信号折算成状态视频的六个状态之一。 */
export function deriveAgentAvatarState(source: AgentAvatarStateSource): AgentAvatarState {
  if (source.approvalCount() > 0) return 'waiting'

  const connection = source.connection()
  if (connection === 'disconnected') return 'error'

  const runPhase = source.runPhase?.() ?? 'idle'
  if (runPhase !== 'idle') return runPhase

  if (connection === 'connecting') return 'thinking'
  return 'idle'
}

export function useAgentAvatarState() {
  const appStore = useAppStore()
  const rpcStore = useRpcStore()
  const agentRun = useAgentRunStore()

  const state = computed<AgentAvatarState>(() =>
    deriveAgentAvatarState({
      approvalCount: () => appStore.approvalCount,
      connection: () => rpcStore.state,
      runPhase: () => agentRun.phase,
    }),
  )

  return { state }
}
