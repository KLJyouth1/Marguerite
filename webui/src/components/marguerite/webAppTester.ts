/**
 * webAppTester.ts — WebAppTester.vue 的纯逻辑（类型 + 结果映射/汇总）。
 *
 * 单独成模块的原因：`<script setup>` 里不能有 ES 模块值导出，而
 * summarizeResults / mapRunnerResults 需要被无组件单测。
 *
 * 诚实规则（与 WebAppTester.vue 一致）：
 * - 只数已映射的断言；未跑/待跑的断言单独计数，绝不并入通过；
 * - runner 返回的未知 id 丢弃、非法状态降为 `not-run`、重复 id 取第一项。
 */
export type WebAppAssertionKind =
  | 'navigation'
  | 'element'
  | 'console'
  | 'network'
  | 'custom'

export interface WebAppAssertion {
  id: string
  label: string
  kind: WebAppAssertionKind
  expected?: string
}

export type AssertionResultStatus =
  | 'pending'
  | 'passed'
  | 'failed'
  | 'skipped'
  | 'not-run'

export interface AssertionResult {
  id: string
  status: AssertionResultStatus
  actual?: string
  message?: string
}

export interface WebAppTestReport {
  ranAt: string
  passed: number
  failed: number
  skipped: number
  notRun: number
}

export type WebAppTestRunState = 'idle' | 'running' | 'done' | 'not-wired' | 'error'

/**
 * 测试执行器：宿主注入的真实执行函数。未注入 = 未接线。
 * 返回的每项结果按断言 id 校验（见 mapRunnerResults）。
 */
export type WebAppTestRunner = (
  assertions: WebAppAssertion[],
  targetUrl: string | null,
) => Promise<AssertionResult[]>

export function assertionStatusLabel(status: AssertionResultStatus): string {
  switch (status) {
    case 'pending':
      return '待跑'
    case 'passed':
      return '通过'
    case 'failed':
      return '失败'
    case 'skipped':
      return '跳过'
    case 'not-run':
      return '未跑'
  }
}

/**
 * 汇总结果：只数已映射的断言；未跑的断言单独计数，绝不并入通过。
 */
export function summarizeResults(
  assertions: WebAppAssertion[],
  mapped: Map<string, AssertionResult>,
): WebAppTestReport {
  let passed = 0
  let failed = 0
  let skipped = 0
  let notRun = 0
  for (const assertion of assertions) {
    const result = mapped.get(assertion.id)
    if (!result || result.status === 'not-run') notRun += 1
    else if (result.status === 'passed') passed += 1
    else if (result.status === 'failed') failed += 1
    else if (result.status === 'skipped') skipped += 1
    else notRun += 1 // pending 也算未跑完，不计入通过
  }
  return { ranAt: new Date().toISOString(), passed, failed, skipped, notRun }
}

/**
 * 校验 runner 返回的未知 payload：只保留断言清单里有的 id、状态合法
 * 的项；非法状态降为 `not-run`；未知 id 丢弃；重复 id 取第一项。
 */
export function mapRunnerResults(
  assertions: WebAppAssertion[],
  raw: unknown,
): Map<string, AssertionResult> {
  const known = new Set(assertions.map((a) => a.id))
  const mapped = new Map<string, AssertionResult>()
  if (!Array.isArray(raw)) return mapped
  const valid: AssertionResultStatus[] = ['pending', 'passed', 'failed', 'skipped', 'not-run']
  for (const entry of raw) {
    if (typeof entry !== 'object' || entry === null || Array.isArray(entry)) continue
    const record = entry as Record<string, unknown>
    if (typeof record.id !== 'string' || !known.has(record.id)) continue
    if (mapped.has(record.id)) continue
    const status =
      typeof record.status === 'string' &&
      (valid as string[]).includes(record.status)
        ? (record.status as AssertionResultStatus)
        : 'not-run'
    mapped.set(record.id, {
      id: record.id,
      status,
      actual: typeof record.actual === 'string' ? record.actual : undefined,
      message: typeof record.message === 'string' ? record.message : undefined,
    })
  }
  return mapped
}
