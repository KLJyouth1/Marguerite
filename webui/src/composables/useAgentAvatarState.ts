/**
 * 外壳里的「智能体此刻在做什么」—— 只读映射，**不新造业务状态**。
 *
 * 状态视频是仪表，不是动画装饰：它必须由真实事件驱动。当前 App 外壳全局可见的
 * 真实信号只有三个（都已在 store 里），所以本组合只映射这三个：
 *
 *   approvalCount > 0        → waiting  （PlanGate / 审批卡挂起）
 *   rpc.state === 'connecting' → thinking （已发出连接/请求，尚未就绪）
 *   rpc.state !== 'connected'  → error    （连接断开）
 *   其余                      → idle     （已连接、无进行中的全局 run）
 *
 * `working` / `done` 需要 run 生命周期（run.step.started → run.finished），
 * 那是**会话级状态**，目前只存在于 `views/ChatView.vue` 的 live-turn 里，没有
 * 提升为全局 store。按仓库纪律（live-turn 内部细节不外泄，见 check-architecture
 * 的 import fence），本轮**不**为头像发明一个全局 run 广播：外壳保持 idle/waiting/
 * thinking/error 四态，会话内头像位接入 working/done 留到 live-turn 上提之后。
 */
import { computed } from 'vue'
import { useAppStore } from '@/stores/app'
import { useRpcStore } from '@/stores/rpc'
import type { AgentAvatarState } from '@/components/agent/avatarStates'

export interface AgentAvatarStateSource {
  approvalCount: () => number
  connection: () => 'disconnected' | 'connecting' | 'connected'
}

/** 纯函数（可单测）：把真实信号折算成状态视频的六个状态之一。 */
export function deriveAgentAvatarState(source: AgentAvatarStateSource): AgentAvatarState {
  if (source.approvalCount() > 0) return 'waiting'
  const connection = source.connection()
  if (connection === 'connecting') return 'thinking'
  if (connection !== 'connected') return 'error'
  return 'idle'
}

export function useAgentAvatarState() {
  const appStore = useAppStore()
  const rpcStore = useRpcStore()

  const state = computed<AgentAvatarState>(() =>
    deriveAgentAvatarState({
      approvalCount: () => appStore.approvalCount,
      connection: () => rpcStore.state,
    }),
  )

  return { state }
}
