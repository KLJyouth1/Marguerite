// 基线分支审查（`review.baseBranch`，core/src/review/base_branch.rs）。
//
// 审「相对基线分支实际会合入的改动」：merge-base..WORKTREE。
// 失败是 resolve 形态 `{ ok:false, code, error, issues:[] }`，调用方必须显式
// 判别 ok，不能把失败当成「没有问题」。base 审查不承诺补丁（fix_patch 恒空）。
import { useRpcStore } from '@/stores/rpc'

export interface BaseBranchIssue {
  id: string
  file: string
  line: number
  severity: 'error' | 'warn' | 'info' | string
  rule: string
  message: string
  suggestion: string
  fix_patch: string
}

export interface BaseBranchStats {
  files_changed: number
  additions: number
  deletions: number
  issues: number
  skipped: number
}

export interface ReviewBaseBranchResult {
  ok: boolean
  /** INVALID_REQUEST / NOT_FOUND / INTERNAL（失败时）。 */
  code?: string
  error?: string
  base?: string
  comparison?: string
  mergeBase?: string
  head?: string
  session?: string | null
  reviewedRange?: { from: string; to: string }
  stats?: BaseBranchStats
  issues?: BaseBranchIssue[]
  notes?: string[]
}

export interface ReviewBaseBranchParams {
  base: string
  session?: string
  workspace?: string
}

export function reviewBaseBranch(params: ReviewBaseBranchParams): Promise<ReviewBaseBranchResult> {
  const rpc = useRpcStore()
  const payload: Record<string, unknown> = { base: params.base }
  if (params.session) payload.session = params.session
  if (params.workspace) payload.workspace = params.workspace
  return rpc.call<ReviewBaseBranchResult>('review.baseBranch', payload)
}