/**
 * 审查门：review.diff 维度的完成门禁（code-work-modes §3.3-④）。
 *
 * 规则（与后端门禁同源）：`review.diff` 的确定性规则命中里，error 级别 =
 * 验证失败 → 阻断标记完成；warn / info 不阻断。对照后端
 * `core/src/governance/completion_gate.rs` 检查 1（:765）：
 * verification attempted 且未全部通过 → `blocked_by` 追加
 * `BlockReason::VerificationFailed`（"声称的产物未通过核验"）。
 *
 * 诚实边界（2026-12-02 核实）：
 * - 这只是门禁的**审查维**：完整门禁还查产物非空、时间压力、敷衍话术
 *   （completion_gate.rs 检查 2–4），只在 Rust 内 `check_completion`
 *   里跑；桥上没有 `completion.*` RPC（methods.rs 0 命中），前端调不
 *   到后端门禁。本函数不声称跑过后端门禁，也不代替它。
 * - 输入必须是真实的 review.diff 报告；没有报告时调用方不得构造
 *   「通过」结论（ReviewReportView 只在 report 存在时才渲染门禁区）。
 * - 纯函数，无 RPC、无持久化，结论随报告变化而变化。
 */

export interface ReviewGateIssue {
  severity: 'error' | 'warn' | 'info'
  file: string
  line: number
  rule: string
}

/** 与后端 `BlockReason::VerificationFailed` 对应的阻断码。 */
export const REVIEW_GATE_BLOCK_VERIFICATION_FAILED = 'verification_failed'

export interface ReviewGateVerdict {
  /** 审查维是否放行（无 error 命中）。 */
  allowed: boolean
  /** 阻断码（与后端 BlockReason 同义），放行时为空。 */
  blockedBy: string[]
  errorCount: number
  warnCount: number
  infoCount: number
  /** 给人看的阻断/提示文案（不含任何编造的数字）。 */
  warnings: string[]
}

export function evaluateReviewGate(issues: ReviewGateIssue[]): ReviewGateVerdict {
  const errorCount = issues.filter((i) => i.severity === 'error').length
  const warnCount = issues.filter((i) => i.severity === 'warn').length
  const infoCount = issues.filter((i) => i.severity === 'info').length
  if (errorCount > 0) {
    return {
      allowed: false,
      blockedBy: [REVIEW_GATE_BLOCK_VERIFICATION_FAILED],
      errorCount,
      warnCount,
      infoCount,
      warnings: [`${errorCount} 条 error 命中：声称的产物未通过核验`],
    }
  }
  return {
    allowed: true,
    blockedBy: [],
    errorCount,
    warnCount,
    infoCount,
    warnings: [],
  }
}
