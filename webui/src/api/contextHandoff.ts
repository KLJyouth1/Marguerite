// 会话上下文交接包（`context.handoff`，core/src/gateway/methods.rs 分派 →
// core/src/context/handoff.rs build_and_store）。
//
// 从指定会话抽取「必须带走」的上下文（goal / next_step / failed_attempts /
// decisions…）产包落盘到 config_dir()/handoff/。这是写型动作：连接失效时
// 立即失败（queue:false），不在失效连接上排队重放。
// 失败是 resolve 形态 `{ ok:false, session, error }`（如 EmptySession），
// 调用方必须显式判别 ok。注意顶层 failed_attempts 是条数（number），
// pack.failed_attempts 才是明细数组。
import { useRpcStore } from '@/stores/rpc'

export interface HandoffItem {
  text: string
  /** plan / user / assistant / summary */
  source: string
  /** 如 session:12 / plan:step-1 */
  evidence: string
}

export interface HandoffFailedAttempt {
  attempt: string
  why: string
  evidence: string
}

export interface HandoffSourceStats {
  entries_scanned: number
  chars_in: number
  chars_out: number
  dropped_entries: number
}

export interface HandoffPack {
  schema: number
  session: string
  project_path: string | null
  created_at_ms: number
  source_digest: string
  goal: string
  completed: HandoffItem[]
  todo: HandoffItem[]
  decisions: HandoffItem[]
  files: string[]
  failed_attempts: HandoffFailedAttempt[]
  next_step: string
  must_carry: string[]
  discardable: string[]
  source_gaps: string[]
  source_stats: HandoffSourceStats
  workspace?: Record<string, unknown> | null
}

export interface ContextHandoffResult {
  ok: boolean
  session: string
  /** 失败时后端给出的人话原因（EmptySession / MissingGoal …）。 */
  error?: string
  path?: string
  goal?: string
  next_step?: string
  /** 失败尝试条数（明细在 pack.failed_attempts）。 */
  failed_attempts?: number
  pack?: HandoffPack
}

export function buildContextHandoff(sessionKey: string): Promise<ContextHandoffResult> {
  const rpc = useRpcStore()
  return rpc.call<ContextHandoffResult>('context.handoff', { sessionKey }, { queue: false })
}