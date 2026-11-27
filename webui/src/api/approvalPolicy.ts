// 审批策略观测面（`guard.approval.policy`，core/src/guard/approval_policy.rs）。
//
// 纯只读：无参返回整张规则表（三层 tool/args/unattended × 三等级 allow/ask/deny）
// 与无人值守白名单开关；带 { tool, args?, unattended? } 时额外返回该次裁决的
// evaluation（level/hit/rule/layer/reason），回答「这条为什么被拦/没拦」。
// 序列化口径：ApprovalRule 为 snake_case（unattended_only），ArgMatch 以 kind
// 标签区分（value_glob / value_in / truthy / multi / destructive_command /
// path_outside_workspace），等级小写、层 snake_case。
import { useRpcStore } from '@/stores/rpc'

export type ApprovalLevel = 'allow' | 'ask' | 'deny'
export type ApprovalRuleLayer = 'tool' | 'args' | 'unattended'

export interface ApprovalArgMatch {
  kind: string
  keys?: string[]
  pattern?: string
  values?: string[]
}

export interface ApprovalRule {
  id: string
  layer: ApprovalRuleLayer
  tool: string
  arg?: ApprovalArgMatch
  level: ApprovalLevel
  reason: string
  unattended_only: boolean
}

export interface ApprovalEvaluation {
  level: ApprovalLevel
  hit: boolean
  rule?: string
  layer?: ApprovalRuleLayer
  reason: string
}

export interface ApprovalPolicyStatus {
  ok: boolean
  unattendedAllowlist?: boolean
  levels?: ApprovalLevel[]
  layers?: ApprovalRuleLayer[]
  ruleCount?: number
  rules?: ApprovalRule[]
  evaluation?: ApprovalEvaluation
  error?: string
}

export interface ApprovalProbe {
  tool: string
  /** JSON 字符串或对象；后端两种都认。 */
  args?: string
  unattended?: boolean
}

export function fetchApprovalPolicyStatus(probe?: ApprovalProbe): Promise<ApprovalPolicyStatus> {
  const rpc = useRpcStore()
  const params: Record<string, unknown> = {}
  if (probe?.tool) {
    params.tool = probe.tool
    if (probe.args) params.args = probe.args
    if (probe.unattended) params.unattended = true
  }
  return rpc.call<ApprovalPolicyStatus>('guard.approval.policy', params)
}