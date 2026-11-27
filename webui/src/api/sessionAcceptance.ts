// 会话验收统计（`session.acceptance.stats`，core/src/gateway/sessions.rs）。
//
// acceptedUnverified = 被标记「已验收」但未经真实验证的会话数。
// 后端钉死 countsAsCompletion=false：这些条目绝不计入完成率 ——
// 界面必须把这条口径一并呈现，否则数字会被误读成「已完成」。
import { useRpcStore } from '@/stores/rpc'

export interface SessionAcceptanceStats {
  ok: boolean
  acceptedUnverified?: number
  countsAsCompletion?: boolean
  error?: string
}

export function fetchSessionAcceptanceStats(): Promise<SessionAcceptanceStats> {
  const rpc = useRpcStore()
  return rpc.call<SessionAcceptanceStats>('session.acceptance.stats', {})
}