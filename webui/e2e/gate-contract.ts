/**
 * P0-0 验证收尾契约 —— e2e 三态门禁的下限钉死在这里。
 *
 * P0-0 承诺的读数，任何一轮 e2e 收尾都必须满足：
 *   - SUMMARY PASS ≥ 98：这是承诺下限。现行棘轮基线在 `scripts/verify.sh` 的
 *     `WEBUI_E2E_BASELINE`（只允许高于本下限，不允许悄悄回落）。
 *   - SUMMARY FAILED = 0：零失败；UNVERIFIED（跑完却没有任何 expect 步骤）
 *     由三态门禁（`scripts/webui_e2e_summary.py`）单独判红。
 *   - SUMMARY SKIPPED ≤ 2：「按设计跳过」的条数上限，与 `scripts/verify.sh`
 *     的 `WEBUI_E2E_MAX_SKIP` 默认值一致。
 *
 * 跳过永远不计入 PASS；读不出 SUMMARY 行本身就是 exit 2（读不出 ≠ 通过）。
 */

/** P0-0 承诺的 e2e 通过数下限（棘轮基线只许 ≥ 它）。 */
export const P0_MIN_PASS = 98

/** P0-0 承诺的「按设计跳过」上限。 */
export const P0_MAX_SKIP = 2

/** P0-0 承诺的失败上限（零容忍）。 */
export const P0_MAX_FAILED = 0

/** e2e 自起隔离网关的约定端口（与 `scripts/verify.sh` 的 `WEBUI_E2E_PORT` 默认值一致）。 */
export const P0_GATEWAY_PORT = 18877

/** 三态汇报器 `SUMMARY` 行的读数（UNVERIFIED 由门禁另行判红，不进本契约）。 */
export interface E2eSummaryCounts {
  pass: number
  failed: number
  skipped: number
}

/** 判定结果：`ok=false` 时 `violations` 逐条列出红在哪。 */
export interface P0ContractVerdict {
  ok: boolean
  violations: string[]
}

/** 纯函数：按 P0-0 契约判一轮 e2e 三态读数。 */
export function evaluateP0Contract(counts: E2eSummaryCounts): P0ContractVerdict {
  const violations: string[] = []
  if (counts.pass < P0_MIN_PASS) {
    violations.push(`PASS=${counts.pass} 低于 P0-0 下限 ${P0_MIN_PASS}`)
  }
  if (counts.failed > P0_MAX_FAILED) {
    violations.push(`FAILED=${counts.failed} 高于 P0-0 上限 ${P0_MAX_FAILED}`)
  }
  if (counts.skipped > P0_MAX_SKIP) {
    violations.push(`SKIPPED=${counts.skipped} 高于 P0-0 上限 ${P0_MAX_SKIP}`)
  }
  return { ok: violations.length === 0, violations }
}
