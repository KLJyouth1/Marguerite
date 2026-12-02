/**
 * 结构化测试结果解析器（code-work-modes §3.3-③）。
 *
 * 输入：一段真实的测试命令输出文本（cargo test / pytest / vitest / jest /
 * mocha）。输出：结构化用例表（用例名 / 状态 / 耗时 / 失败原因）+ 汇总。
 *
 * 诚实边界（与 completion_gate / review.diff 同一条纪律）：
 * - 只解析真实输出，不生成、不补全、不猜测用例；
 * - 0 条用例被识别 → `unparsed: true`，绝不渲染成「通过」；
 * - 运行器自报的汇总行（`3 passed, 1 failed`）只做交叉核对：与解析计数
 *   不符时记进 parseNotes，不静默覆盖；
 * - 失败原因只取输出里该用例名下的真实文本（截断 400 字符），取不到就
 *   是 null，不编造。
 */

export type TestCaseStatus = 'passed' | 'failed' | 'skipped'

export interface TestCaseResult {
  /** 稳定键：`suite::name`（无 suite 时就是 name）。 */
  id: string
  name: string
  suite: string | null
  status: TestCaseStatus
  /** 单用例耗时（毫秒）；输出里没有时为 null。 */
  durationMs: number | null
  /** 该用例的失败文本（输出原文截断）；没有时为 null。 */
  failure: string | null
}

export type TestOutputFormat = 'cargo' | 'pytest' | 'vitest' | 'jest' | 'mocha' | null

export interface TestResultsSummary {
  format: TestOutputFormat
  cases: TestCaseResult[]
  passed: number
  failed: number
  skipped: number
  total: number
  /** 全局耗时（毫秒）；输出里没有时为 null。 */
  durationMs: number | null
  /** 没有识别出任何用例：调用方必须渲染成「未解析」，绝不能当成通过。 */
  unparsed: boolean
  parseNotes: string[]
  /** 运行器自报的汇总行原文（有才填），仅供交叉核对。 */
  runnerSummary: string | null
}

const MAX_FAILURE_CHARS = 400
const MAX_FAILURE_LINES = 6

function durationToMs(value: number, unit: string): number {
  return unit === 's' ? Math.round(value * 1000) : Math.round(value)
}

/** `1.23s` / `45ms` / `2m3s` → 毫秒；解析不到返回 null。 */
function parseDurationToken(token: string): number | null {
  const m = /^(\d+(?:\.\d+)?)\s*(ms|s|m)?$/.exec(token.trim())
  if (!m) return null
  const value = Number(m[1])
  if (m[2] === 'm') return Math.round(value * 60_000)
  if (m[2] === 's') return Math.round(value * 1000)
  return Math.round(value)
}

interface ParsedLine {
  name: string
  suite: string | null
  status: TestCaseStatus
  durationMs: number | null
}

/**
 * 逐行识别用例。同一行只按一种格式认；顺序是 cargo → pytest → vitest/jest →
 * mocha（行首标记互不重叠，误认概率低）。
 */
function matchCaseLine(line: string): ParsedLine | null {
  const trimmed = line.trim()
  if (!trimmed) return null

  // cargo test: `test path::to::case ... ok` / `FAILED` / `ignored`
  let m = /^test\s+(\S+)\s+\.\.\.\s+(ok|FAILED|ignored)\b/.exec(trimmed)
  if (m) {
    const full = m[1]
    const lastSep = full.lastIndexOf('::')
    return {
      name: lastSep >= 0 ? full.slice(lastSep + 2) : full,
      suite: lastSep >= 0 ? full.slice(0, lastSep) : null,
      status: m[2] === 'ok' ? 'passed' : m[2] === 'FAILED' ? 'failed' : 'skipped',
      durationMs: null,
    }
  }

  // pytest: `tests/test_x.py::test_y PASSED` / `FAILED` / `SKIPPED` / `ERROR`
  // （行尾常带 `[ 12%]` 进度，`[PASSED]` 方括号形态也认）
  m = /^(\S+?\.py::\S+?)\s+(?:\[)?(PASSED|FAILED|SKIPPED|ERROR|XFAIL|XPASS)(?:\])?(?:\s+\[\s*\d+%\])?\s*$/.exec(trimmed)
  if (m) {
    const full = m[1]
    const sep = full.lastIndexOf('::')
    const status = m[2]
    return {
      name: full.slice(sep + 2),
      suite: full.slice(0, sep),
      status: status === 'PASSED' || status === 'XFAIL' ? 'passed' : status === 'FAILED' || status === 'ERROR' || status === 'XPASS' ? 'failed' : 'skipped',
      durationMs: null,
    }
  }

  // vitest / jest: `✓ name (12ms)` / `× name (12ms)` / `↓ name` / `✕ name`
  // jest 也用 `✓`；失败常用 `✕` 或 `×`。
  m = /^([✓✔√×✕↓-])\s+(.+?)(?:\s+\(([\d.]+)\s*(ms|s)\))?\s*$/.exec(trimmed)
  if (m && m[2].length > 0 && m[2].length < 300) {
    const mark = m[1]
    const status: TestCaseStatus = mark === '✓' || mark === '✔' || mark === '√'
      ? 'passed'
      : mark === '↓' || mark === '-'
        ? 'skipped'
        : 'failed'
    return {
      name: m[2].trim(),
      suite: null,
      status,
      durationMs: m[3] !== undefined ? durationToMs(Number(m[3]), m[4]) : null,
    }
  }

  // mocha: `  ✓ name` / `  ✗ name` / `  - name (pending)`（行首两个以上空格）
  m = /^\s{2,}(✓|✗|×|-)\s+(.+?)(?:\s+\(([\d.]+)\s*(ms|s)\))?\s*$/.exec(line)
  if (m) {
    const mark = m[1]
    return {
      name: m[2].trim(),
      suite: null,
      status: mark === '✓' ? 'passed' : mark === '-' ? 'skipped' : 'failed',
      durationMs: m[3] !== undefined ? durationToMs(Number(m[3]), m[4]) : null,
    }
  }

  return null
}

/** 汇总行交叉核对：返回运行器自报的 (passed, failed, skipped) 或 null。 */
function matchRunnerSummary(line: string): { passed: number, failed: number, skipped: number } | null {
  const trimmed = line.trim()
  // cargo: `test result: ok. 12 passed; 0 failed; 3 ignored; ...`
  let m = /^test result:\s*\w+\.\s*(\d+)\s+passed;\s*(\d+)\s+failed;\s*(\d+)\s+ignored/.exec(trimmed)
  if (m) return { passed: Number(m[1]), failed: Number(m[2]), skipped: Number(m[3]) }
  // pytest: `=== 3 passed, 1 failed, 2 skipped in 2.34s ===`
  m = /^=+\s*(?:(\d+)\s+passed)?,?\s*(?:(\d+)\s+failed)?,?\s*(?:(\d+)\s+skipped)?,?\s*(?:(\d+)\s+error)?[^=]*in\s+([\d.]+)s\s*=+$/.exec(trimmed)
  if (m && (m[1] || m[2] || m[3] || m[4])) {
    return {
      passed: Number(m[1] || 0),
      failed: Number(m[2] || 0) + Number(m[4] || 0),
      skipped: Number(m[3] || 0),
    }
  }
  // vitest / jest: `Tests: 3 passed, 1 failed, 2 skipped, 6 total`
  m = /^Tests:\s*(?:(\d+)\s+passed)?,?\s*(?:(\d+)\s+failed)?,?\s*(?:(\d+)\s+skipped)?/i.exec(trimmed)
  if (m && (m[1] || m[2] || m[3])) {
    return { passed: Number(m[1] || 0), failed: Number(m[2] || 0), skipped: Number(m[3] || 0) }
  }
  // mocha: `  3 passing (1s)` / `  1 failing`
  m = /^(\d+)\s+passing\b/.exec(trimmed)
  if (m) return { passed: Number(m[1]), failed: 0, skipped: 0 }
  m = /^(\d+)\s+failing\b/.exec(trimmed)
  if (m) return { passed: 0, failed: Number(m[1]), skipped: 0 }
  return null
}

/** 全局耗时：`finished in 1.23s` / `in 2.34s` / `Duration  1.23s`。 */
function matchTotalDuration(line: string): number | null {
  const trimmed = line.trim()
  let m = /finished in\s+([\d.]+)\s*s\b/.exec(trimmed)
  if (m) return Math.round(Number(m[1]) * 1000)
  m = /in\s+([\d.]+)s\s*=+$/.exec(trimmed)
  if (m) return Math.round(Number(m[1]) * 1000)
  m = /^Duration\s+([\d.]+)\s*s\b/.exec(trimmed)
  if (m) return Math.round(Number(m[1]) * 1000)
  return null
}

/**
 * 失败详情：只取输出里以用例名锚定的真实文本。
 * cargo: `---- <name> stdout ----` 之后到下一个 `---- ` 或空行；
 * pytest: `___ <name> ___` 之后到下一个 `___ ` 或 `=== `。
 * 找不到锚点 → null（不编造）。
 */
function attachFailures(lines: string[], cases: TestCaseResult[]): void {
  for (const c of cases) {
    if (c.status !== 'failed') continue
    const shortName = c.name
    let start = -1
    for (let i = 0; i < lines.length; i++) {
      const t = lines[i].trim()
      if (
        t === `---- ${shortName} stdout ----`
        || t.startsWith(`---- ${shortName} `)
        || t === `___ ${shortName} ___`
        || (t.startsWith('___ ') && t.includes(shortName))
      ) {
        start = i + 1
        break
      }
    }
    if (start < 0) continue
    const collected: string[] = []
    for (let i = start; i < lines.length && collected.length < MAX_FAILURE_LINES; i++) {
      const t = lines[i]
      if (/^----\s/.test(t.trim()) || /^___\s/.test(t.trim()) || /^===+\s/.test(t.trim())) break
      if (t.trim()) collected.push(t)
    }
    const text = collected.join('\n').trim()
    if (text) c.failure = text.slice(0, MAX_FAILURE_CHARS)
  }
}

export function parseTestOutput(text: string): TestResultsSummary {
  const notes: string[] = []
  const lines = text.split('\n')
  const cases: TestCaseResult[] = []
  const seen = new Set<string>()
  let format: TestOutputFormat = null
  let runnerSummary: string | null = null
  let runnerCounts: { passed: number, failed: number, skipped: number } | null = null
  let durationMs: number | null = null

  if (!text.trim()) {
    return {
      format: null, cases: [], passed: 0, failed: 0, skipped: 0, total: 0,
      durationMs: null, unparsed: true, parseNotes: ['empty output'], runnerSummary: null,
    }
  }

  for (const line of lines) {
    const parsed = matchCaseLine(line)
    if (parsed) {
      if (format === null) {
        // 按首个命中的行首形态定格式（cargo 行含 `test ... ...`，pytest 含 `.py::`）。
        const t = line.trim()
        if (/^test\s+\S+\s+\.\.\./.test(t)) format = 'cargo'
        else if (/\.py::/.test(t)) format = 'pytest'
        else if (/^[✓✔√×✕↓-]/.test(t)) format = 'vitest'
        else format = 'mocha'
      }
      const id = parsed.suite ? `${parsed.suite}::${parsed.name}` : parsed.name
      if (seen.has(id)) {
        notes.push(`duplicate case skipped: ${id}`)
        continue
      }
      seen.add(id)
      cases.push({ id, ...parsed, failure: null })
      continue
    }
    const summary = matchRunnerSummary(line)
    if (summary && runnerSummary === null) {
      runnerSummary = line.trim()
      runnerCounts = summary
    }
    const total = matchTotalDuration(line)
    if (total !== null && durationMs === null) durationMs = total
  }

  attachFailures(lines, cases)

  const passed = cases.filter((c) => c.status === 'passed').length
  const failed = cases.filter((c) => c.status === 'failed').length
  const skipped = cases.filter((c) => c.status === 'skipped').length

  if (runnerCounts) {
    if (runnerCounts.passed !== passed || runnerCounts.failed !== failed || runnerCounts.skipped !== skipped) {
      notes.push(
        `runner summary (${runnerCounts.passed} passed, ${runnerCounts.failed} failed, ${runnerCounts.skipped} skipped) `
        + `differs from parsed cases (${passed} passed, ${failed} failed, ${skipped} skipped); showing parsed cases`,
      )
    }
  }
  if (cases.length === 0) {
    notes.push('no test cases recognized in output')
  }

  return {
    format,
    cases,
    passed,
    failed,
    skipped,
    total: cases.length,
    durationMs,
    unparsed: cases.length === 0,
    parseNotes: notes,
    runnerSummary,
  }
}
