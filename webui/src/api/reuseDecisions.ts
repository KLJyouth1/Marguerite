// 复用决策审计（`code.reuse.decisions`，core/src/codeintel/gateway.rs）。
//
// use_skill 前置检查的裁决记录：reuse / new / blocked，含豁免理由
// （none / search_empty / catalog_empty / user_request）与检索证据。
// 失败是 resolve 形态 `{ items:[], count:0, error }`，调用方必须显式判别。
import { useRpcStore } from '@/stores/rpc'

const DEFAULT_REUSE_DECISION_LIMIT = 20

export interface ReuseDecisionAudit {
  id: number
  skill: string
  decision: 'reuse' | 'new' | 'blocked' | string
  exemption: 'none' | 'search_empty' | 'catalog_empty' | 'user_request' | string
  reason: string
  query: string
  keywords: string[]
  hitCount: number
  topHits: string[]
  /** epoch 秒。 */
  createdAt: number
}

export interface ReuseDecisionReport {
  items: ReuseDecisionAudit[]
  count: number
  error?: string
}

export function fetchReuseDecisions(limit = DEFAULT_REUSE_DECISION_LIMIT): Promise<ReuseDecisionReport> {
  const rpc = useRpcStore()
  return rpc.call<ReuseDecisionReport>('code.reuse.decisions', { limit })
}