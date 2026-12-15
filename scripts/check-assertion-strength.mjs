#!/usr/bin/env node
// SPDX-License-Identifier: MIT
// =============================================================================
// check-assertion-strength.mjs — 断言强度守卫
// -----------------------------------------------------------------------------
// 目的：让「不许把测试改弱以过测」成为可执行的机械判据，而不是口号。
//
// 对比 base 分支与当前工作树，对每个变更过的测试文件统计：
//   · 断言数：expect( / assert!( / assert_eq!( / assert_ne!( / Python assert
//   · 用例数：it( / test( / def test_ / #[test] / #[tokio::test]
//   · 跳过数：#[ignore] / it.skip / test.skip / describe.skip / xit /
//             @pytest.mark.skip / pytest.skip(
//   · 弱断言：expect.anything() / .toBeDefined() / .toBeTruthy() / .toBeFalsy()
//
// 判定（任一成立即 FAIL，除非在 scripts/assertion-weakening-allowlist.json
// 里有一条 path + metric 匹配、且 reason / approved_by 都非空的登记）：
//   · 断言数下降
//   · 用例数下降
//   · #[ignore] 新增
//   · skip 新增
//   · 已有测试文件里的弱断言新增
//
// 归因模式（谁算「本次改动」）：
//   · 严格模式：base 是 HEAD 的祖先（正常分支 / CI PR）时，`git diff <base>` 里的
//     改动全部可归因于本分支，因此 base → 工作树全量比较，全部阻断。
//   · 分叉归因模式：base 与 HEAD 已分叉（互相不包含）时，`git diff <base>` 会同时
//     混入「我们没碰过的历史提交」和「工作树里真正的未提交改动」，旧实现把前者也
//     当成本次违规 → 闸在分叉期间常红、抓不到任何真问题（等于失效）。此模式拆成两桶：
//       blocking = 工作树 vs HEAD  → 本次未提交改动，必须阻断；
//       stock    = 共同祖先 vs HEAD → 已提交的历史存量，逐条 [STOCK] 列出但**不阻断**，
//                  且不得写进 assertion-weakening-baseline.json 洗白。
//     分叉期间的「新增」定义就是「工作树里尚未提交的改动」：一旦提交，归属无法与
//     上游独有提交区分，只能落到 stock 桶（这是诚实边界，不是放行口子——stock 桶
//     每条都打印文件与断言原文，合并/变基后会自动转为可阻断的严格模式比较）。
//
// 已知边界（诚实声明，不假装能判断）：
//   · 只比较「相对 base 变更过的测试文件」；未变更文件不可能下降，故不逐字节重算。
//   · 跨文件搬迁（测试从 A 移到 B）：被 git 识别为 R 时按旧内容 vs 新内容比较；
//     **未暂存的搬迁**（A 记 D + B 未跟踪）在 git 眼里就是「删除 + 新增」，旧实现
//     一律按「A 断言归零」判红。现按行多重集 Dice 相似度 ≥ 0.8（或同名且 ≥ 0.5，
//     覆盖「工作树版本相对 HEAD 已分叉」的情况）把 D 与未跟踪文件配回重命名，
//     配对之后**仍然走同一套 diffViolations**：纯搬迁放行，搬迁的同时
//     删断言 / 加 skip / 改弱断言照旧判红；配不上的一律按删除处理。
//   · stock 桶只做归属隔离，不做豁免：它不读 allowlist 之外的任何放行机制。
//   · Rust 测试与生产代码常在同一文件，生产代码里的 assert! 也会被计入；
//     文件级计数下降仍会被抓，但无法区分「删了生产断言」与「删了测试断言」。
//   · it.each / test.each 的数据驱动用例不展开，按 1 个模板调用计。
//   · 不做语义判断：把 expect(a).toBe(b) 改成 expect(a).toEqual(b) 不算弱化。
//
// 用法：
//   node scripts/check-assertion-strength.mjs
//   node scripts/check-assertion-strength.mjs --base origin/master
//   node scripts/check-assertion-strength.mjs --self-check
// =============================================================================
import fs from 'node:fs'
import path from 'node:path'
import { execFileSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

const HERE = path.dirname(fileURLToPath(import.meta.url))
const ROOT = path.resolve(HERE, '..')
const ALLOWLIST = path.join(HERE, 'assertion-weakening-allowlist.json')
const DEBT_BASELINE = path.join(HERE, 'assertion-weakening-baseline.json')
const DEFAULT_BASE = process.env.MARGUERITE_BASE_REF || 'origin/master'

// 扫描根：只扫真实测试所在地，避开 third_party（本机 15 万文件）。
const SCAN_ROOTS = [
  'webui/src',
  'workbench/frontend',
  'workbench/backend',
  'pyengine/tests',
  'core/src',
  'core/tests',
  'tui/src',
  'gui/src-tauri',
]
const EXCLUDE_DIRS = new Set([
  'node_modules', 'third_party', 'dist', 'target',
  '.git', '__pycache__', '.venv', 'venv',
])

const TS_TEST_RE = /\.(test|spec)\.(ts|tsx|js|jsx|mjs|cjs)$/
const PY_TEST_RE = /^(test_.*|.*_test)\.py$/
const WEAK_RULES = [
  { id: 'expect.anything()', re: /\bexpect\.anything\s*\(/g },
  { id: '.toBeDefined()', re: /\.toBeDefined\s*\(/g },
  { id: '.toBeTruthy()', re: /\.toBeTruthy\s*\(/g },
  { id: '.toBeFalsy()', re: /\.toBeFalsy\s*\(/g },
]

function parseArgs(argv) {
  const opts = { base: DEFAULT_BASE, selfCheck: false, printBaseline: false, root: ROOT }
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i]
    if (a === '--self-check') opts.selfCheck = true
    else if (a === '--print-baseline') opts.printBaseline = true
    else if (a === '--base') opts.base = argv[++i]
    else if (a === '--root') opts.root = path.resolve(argv[++i])
    else if (a === '-h' || a === '--help') {
      console.log('用法: node scripts/check-assertion-strength.mjs [--base <ref>] [--print-baseline] [--self-check]')
      process.exit(0)
    } else {
      console.error(`[FAIL] 未知参数: ${a}`)
      process.exit(2)
    }
  }
  return opts
}

function walk(dir, relBase, out) {
  let entries
  try { entries = fs.readdirSync(dir, { withFileTypes: true }) } catch { return }
  for (const ent of entries) {
    if (EXCLUDE_DIRS.has(ent.name)) continue
    const abs = path.join(dir, ent.name)
    const rel = `${relBase}/${ent.name}`
    if (ent.isDirectory()) walk(abs, rel, out)
    else if (ent.isFile()) out.push(rel)
  }
}

function collectFiles(root) {
  const files = []
  for (const r of SCAN_ROOTS) {
    const abs = path.join(root, r)
    if (fs.existsSync(abs)) walk(abs, r, files)
  }
  return files
}

function isTestFile(rel, text) {
  const name = path.basename(rel)
  if (TS_TEST_RE.test(name)) return 'ts'
  if (PY_TEST_RE.test(name) && (rel.startsWith('pyengine/tests/') || rel.startsWith('workbench/backend/'))) return 'py'
  if (name.endsWith('.rs') && (text.includes('#[test]') || text.includes('#[tokio::test]')
    || text.includes('#[async_std::test]') || text.includes('#[cfg(test)]'))) return 'rust'
  return null
}

function countMatches(text, re) {
  const m = text.match(re)
  return m ? m.length : 0
}

function countWeak(text) {
  const out = {}
  for (const r of WEAK_RULES) out[r.id] = countMatches(text, r.re)
  return out
}

// 统计前剥掉注释与字符串字面量：注释里写一个 `#[ignore]` 不是真实 ignore，
// 字符串里写 skip / expect.anything 也不算。剥除只影响计数，不改变文件内容。
// 换行数原样保留，避免 Python 的行首锚点（^\s*assert）因拼接而失效。
function newlinesIn(src, start, end) {
  let n = 0
  for (let i = start; i < end; i++) if (src[i] === '\n') n++
  return n ? '\n'.repeat(n) : ''
}

function rustStringEnd(src, i) {
  let j = i + 1
  while (j < src.length) {
    if (src[j] === '\\') { j += 2; continue }
    if (src[j] === '"') return j + 1
    j++
  }
  return src.length
}

// Rust 原始字符串：r"…" / r#"…"# / r##"…"##，允许 b/c 前缀。
function rustRawStringEnd(src, i) {
  let j = i
  if (src[j] === 'b' || src[j] === 'c') j++
  if (src[j] !== 'r') return -1
  j++
  let hashes = 0
  while (src[j] === '#') { hashes++; j++ }
  if (src[j] !== '"') return -1
  j++
  const closer = `"${'#'.repeat(hashes)}`
  const end = src.indexOf(closer, j)
  return end < 0 ? src.length : end + closer.length
}

// 只吃严格闭合的单字符字面量；`'a` 这类生命周期没有闭合引号，返回 -1 当代码保留。
function rustCharEnd(src, i) {
  let j = i + 1
  if (j >= src.length) return -1
  if (src[j] === '\\') {
    j++
    if (src[j] === 'x') {
      j++
      let k = 0
      while (k < 2 && /[0-9a-fA-F]/.test(src[j] || '')) { j++; k++ }
    } else if (src[j] === 'u') {
      j++
      if (src[j] === '{') {
        while (j < src.length && src[j] !== '}') j++
        if (j < src.length) j++
      }
    } else {
      j++
    }
  } else {
    const cp = src.codePointAt(j)
    if (cp === undefined) return -1
    j += cp > 0xffff ? 2 : 1
  }
  return src[j] === "'" ? j + 1 : -1
}

function stripRust(src) {
  let out = ''
  let i = 0
  while (i < src.length) {
    const c = src[i]
    if (c === '/' && src[i + 1] === '/') {
      let j = src.indexOf('\n', i)
      if (j < 0) j = src.length
      out += newlinesIn(src, i, j)
      i = j
      continue
    }
    if (c === '/' && src[i + 1] === '*') {
      let depth = 1
      let j = i + 2
      while (j < src.length && depth > 0) {
        if (src[j] === '/' && src[j + 1] === '*') { depth++; j += 2; continue }
        if (src[j] === '*' && src[j + 1] === '/') { depth--; j += 2; continue }
        j++
      }
      out += ` ${newlinesIn(src, i, j)}`
      i = j
      continue
    }
    const rawEnd = rustRawStringEnd(src, i)
    if (rawEnd > 0) {
      out += `""${newlinesIn(src, i, rawEnd)}`
      i = rawEnd
      continue
    }
    if (c === '"') {
      const end = rustStringEnd(src, i)
      out += `""${newlinesIn(src, i, end)}`
      i = end
      continue
    }
    if ((c === 'b' || c === 'c') && src[i + 1] === '"') {
      const end = rustStringEnd(src, i + 1)
      out += `""${newlinesIn(src, i, end)}`
      i = end
      continue
    }
    if (c === "'") {
      const end = rustCharEnd(src, i)
      if (end > 0) {
        out += `''${newlinesIn(src, i, end)}`
        i = end
        continue
      }
    }
    out += c
    i++
  }
  return out
}

function stripJsString(src, i) {
  const quote = src[i]
  let j = i + 1
  while (j < src.length) {
    if (src[j] === '\\') { j += 2; continue }
    if (src[j] === quote) return j + 1
    j++
  }
  return src.length
}

// 模板串的普通文本剥掉，但 `${...}` 里是真实代码，递归保留（否则可能漏数）。
function stripJsTemplate(src, i) {
  let code = ''
  let j = i + 1
  while (j < src.length) {
    const c = src[j]
    if (c === '\\') { j += 2; continue }
    if (c === '`') return { end: j + 1, code }
    if (c === '$' && src[j + 1] === '{') {
      let depth = 1
      let k = j + 2
      while (k < src.length && depth > 0) {
        if (src[k] === '{') depth++
        else if (src[k] === '}') depth--
        k++
      }
      code += ` ${stripJs(src.slice(j + 2, k - 1))} `
      j = k
      continue
    }
    j++
  }
  return { end: src.length, code }
}

function stripJs(src) {
  let out = ''
  let i = 0
  while (i < src.length) {
    const c = src[i]
    if (c === '/' && src[i + 1] === '/') {
      let j = src.indexOf('\n', i)
      if (j < 0) j = src.length
      out += newlinesIn(src, i, j)
      i = j
      continue
    }
    if (c === '/' && src[i + 1] === '*') {
      let j = src.indexOf('*/', i + 2)
      j = j < 0 ? src.length : j + 2
      out += ` ${newlinesIn(src, i, j)}`
      i = j
      continue
    }
    if (c === '"' || c === "'") {
      const end = stripJsString(src, i)
      out += `""${newlinesIn(src, i, end)}`
      i = end
      continue
    }
    if (c === '`') {
      const t = stripJsTemplate(src, i)
      out += `""${t.code}${newlinesIn(src, i, t.end)}`
      i = t.end
      continue
    }
    out += c
    i++
  }
  return out
}

const PY_STRING_START_RE = /^([rRbBuUfF]{0,2})("""|'''|"|')/

function stripPy(src) {
  let out = ''
  let i = 0
  while (i < src.length) {
    const c = src[i]
    if (c === '#') {
      let j = src.indexOf('\n', i)
      if (j < 0) j = src.length
      out += newlinesIn(src, i, j)
      i = j
      continue
    }
    const m = PY_STRING_START_RE.exec(src.slice(i, i + 5))
    const prev = i > 0 ? src[i - 1] : ''
    if (m && !/[A-Za-z0-9_]/.test(prev)) {
      const delim = m[2]
      let j = i + m[0].length
      if (delim.length === 3) {
        const end = src.indexOf(delim, j)
        j = end < 0 ? src.length : end + delim.length
      } else {
        while (j < src.length) {
          if (src[j] === '\\') { j += 2; continue }
          if (src[j] === delim) { j++; break }
          j++
        }
      }
      out += `""${newlinesIn(src, i, j)}`
      i = j
      continue
    }
    out += c
    i++
  }
  return out
}

function stripNonCode(lang, text) {
  if (lang === 'rust') return stripRust(text)
  if (lang === 'ts') return stripJs(text)
  if (lang === 'py') return stripPy(text)
  return text
}

function analyzeText(lang, text) {
  const code = stripNonCode(lang, text)
  if (lang === 'ts') {
    return {
      assertions: countMatches(code, /\bexpect\s*\(/g),
      cases: countMatches(code, /\b(?:it|test)(?:\.(?:only|skip|todo|concurrent))?\s*\(/g),
      ignored: 0,
      skipped: countMatches(code, /\b(?:it|test|describe)\.skip\s*\(|\bxit\s*\(|\bxtest\s*\(/g),
      weak: countWeak(code),
    }
  }
  if (lang === 'py') {
    return {
      assertions: countMatches(code, /^\s*assert\b/gm),
      cases: countMatches(code, /^\s*(?:async\s+)?def\s+test_\w+\s*\(/gm),
      ignored: 0,
      skipped: countMatches(code, /^\s*@pytest\.mark\.skip(?:if|else)?\b/gm) + countMatches(code, /\bpytest\.skip\s*\(/g),
      weak: {},
    }
  }
  if (lang === 'rust') {
    return {
      assertions: countMatches(code, /\b(?:assert|assert_eq|assert_ne|debug_assert|debug_assert_eq|debug_assert_ne)!\s*\(/g),
      cases: countMatches(code, /#\[(?:(?:tokio|async_std)::)?test\]/g),
      ignored: countMatches(code, /#\[ignore(?:\s*=\s*"[^"]*"|\s*\])/g),
      skipped: 0,
      weak: {},
    }
  }
  throw new Error(`unknown language: ${lang}`)
}

function readText(file) {
  try { return fs.readFileSync(file, 'utf8') } catch { return '' }
}

function sum(values) {
  return values.reduce((a, b) => a + b, 0)
}

function weakSum(weak) {
  return sum(Object.values(weak || {}))
}

// allowlist：path 支持 * / ** 通配；reason 与 approved_by 都非空才生效。
function globToRegex(glob) {
  let out = ''
  for (let i = 0; i < glob.length; i++) {
    const c = glob[i]
    if (c === '*') {
      if (glob[i + 1] === '*') { out += '.*'; i++ }
      else out += '[^/]*'
    } else if ('\\^$.|?+()[]{}'.includes(c)) out += `\\${c}`
    else out += c
  }
  return new RegExp(`^${out}$`)
}

function loadAllowlist(file) {
  if (!fs.existsSync(file)) return { entries: [], warnings: [] }
  let data
  try { data = JSON.parse(fs.readFileSync(file, 'utf8')) } catch (e) {
    return { entries: [], warnings: [`allowlist JSON 无法解析: ${e.message}`] }
  }
  const entries = Array.isArray(data.entries) ? data.entries : []
  const warnings = []
  for (const e of entries) {
    if (!e || typeof e.path !== 'string' || !e.path.trim()) {
      warnings.push(`allowlist 条目缺 path: ${JSON.stringify(e)}`)
    } else if (typeof e.reason !== 'string' || !e.reason.trim()) {
      warnings.push(`allowlist 条目 ${e.path} 缺 reason（不生效）`)
    } else if (typeof e.approved_by !== 'string' || !e.approved_by.trim()) {
      warnings.push(`allowlist 条目 ${e.path} 缺 approved_by（不生效）`)
    }
  }
  return { entries, warnings }
}

function isAllowed(allow, pathRel, metric) {
  return allow.entries.some((e) => {
    if (!e || typeof e.path !== 'string' || !e.path.trim()) return false
    if (typeof e.reason !== 'string' || !e.reason.trim()) return false
    if (typeof e.approved_by !== 'string' || !e.approved_by.trim()) return false
    if (e.metric && e.metric !== metric) return false
    return globToRegex(e.path.replaceAll('\\', '/')).test(pathRel)
  })
}

// 纯函数：给定一对「前后指标」，产出弱化违规列表。自检与两条比较路径共用，
// 保证「工作树比较」与「提交对比较」用的是同一套判据，不会各算一套。
function diffViolations({ rel, before, after, isNewFile, allow, deleted = false }) {
  const violations = []
  const suffix = deleted ? ' (文件被删除)' : ''

  for (const metric of ['assertions', 'cases']) {
    const delta = after[metric] - before[metric]
    if (delta < 0 && !isAllowed(allow, rel, metric)) {
      violations.push({
        path: rel, metric, before: before[metric], after: after[metric], amount: -delta,
        detail: `${metric} ${before[metric]} → ${after[metric]} (${delta})${suffix}`,
      })
    }
  }
  for (const metric of ['ignored', 'skipped']) {
    const delta = after[metric] - before[metric]
    if (delta > 0 && !isAllowed(allow, rel, metric)) {
      violations.push({
        path: rel, metric, before: before[metric], after: after[metric], amount: delta,
        detail: `${metric === 'ignored' ? '#[ignore]' : 'skip'} ${before[metric]} → ${after[metric]} (+${delta})`,
      })
    }
  }
  // 新增文件里的弱断言不追溯（新建测试常先写存在性断言）；
  // 已有文件里弱断言变多才是「把强断言改弱」的证据。
  if (!isNewFile && !deleted) {
    for (const rule of WEAK_RULES) {
      const delta = (after.weak[rule.id] || 0) - (before.weak[rule.id] || 0)
      if (delta > 0 && !isAllowed(allow, rel, 'weak_assertion')) {
        violations.push({
          path: rel, metric: 'weak_assertion', before: before.weak[rule.id] || 0,
          after: after.weak[rule.id] || 0, amount: delta,
          detail: `弱断言 ${rule.id} ${before.weak[rule.id] || 0} → ${after.weak[rule.id] || 0} (+${delta})`,
        })
      }
    }
  }
  return violations
}

// ---------------------------------------------------------------------------
// 未暂存搬迁的归因（2026-12-13）。
//
// git 只有在重命名被暂存后才认得出来；「旧路径记 D + 新路径未跟踪」在 `git diff`
// 里就是「删除 + 新增」，旧实现因此把搬迁判成「断言归零」，逼着人要么暂存、要么
// 给每个被搬的文件写一条永久豁免。这里把 D 与未跟踪文件按内容相似度配回重命名，
// 配对之后**仍然走同一套 diffViolations** —— 搬迁本身不掩盖任何弱化。
// ---------------------------------------------------------------------------

/** 行多重集的 Dice 系数：去首尾空白后逐行比对，重复行按多重集计。 */
function lineSimilarity(a, b) {
  const left = a.split('\n').map((line) => line.trim()).filter(Boolean)
  const right = b.split('\n').map((line) => line.trim()).filter(Boolean)
  if (left.length === 0 && right.length === 0) return 1
  if (left.length === 0 || right.length === 0) return 0
  const pool = new Map()
  for (const line of left) pool.set(line, (pool.get(line) ?? 0) + 1)
  let common = 0
  for (const line of right) {
    const left = pool.get(line) ?? 0
    if (left > 0) {
      common++
      pool.set(line, left - 1)
    }
  }
  return (2 * common) / (left.length + right.length)
}

/**
 * 配对阈值：git 的重命名检测默认 50%，这里取更严的 0.8 ——
 * 宁可把「删了又另写一个相似文件」判成删除（可被豁免），也不把无关文件错配成搬迁。
 *
 * 第二条判据：同名 + 相似度 ≥ 0.5（git 的默认值）。它覆盖「工作树里的文件相对 HEAD
 * 已经分叉很多、但确实是原样搬走」的情况 —— 搬迁前的内容只存在于工作树，删除后
 * 守卫拿不到，只能拿 HEAD 版本比，纯内容阈值会误判成删除。同名是强信号，
 * 且配对之后照样逐项比较断言/用例/跳过数，所以不会掩盖弱化。
 */
const RENAME_SIMILARITY_THRESHOLD = 0.8
const RENAME_BASENAME_THRESHOLD = 0.5

/** 贪心配对：每个被删文件取相似度最高的合格未跟踪文件，一个未跟踪文件只被用一次。 */
function pairUnstagedRenames({
  deleted,
  untracked,
  threshold = RENAME_SIMILARITY_THRESHOLD,
  basenameThreshold = RENAME_BASENAME_THRESHOLD,
}) {
  const pairs = []
  const taken = new Set()
  for (const d of deleted) {
    let best = null
    for (const u of untracked) {
      if (taken.has(u.path)) continue
      const score = lineSimilarity(d.text, u.text)
      const sameBasename = path.basename(d.path) === path.basename(u.path)
      if (score < threshold && !(sameBasename && score >= basenameThreshold)) continue
      if (!best || score > best.score) best = { path: u.path, text: u.text, score }
    }
    if (best) {
      taken.add(best.path)
      pairs.push({ from: d.path, to: best.path, text: best.text, score: best.score })
    }
  }
  return pairs
}

/**
 * 纯函数：给定「被删的受跟踪测试文件」与「未跟踪文件」，产出这一批的违规与计数。
 * 自检与正式路径共用，保证判据只有一套。
 */
function unstagedMoveOutcome({ deleted, untracked, allow, threshold = RENAME_SIMILARITY_THRESHOLD }) {
  const pairs = pairUnstagedRenames({ deleted, untracked, threshold })
  const byFrom = new Map(pairs.map((pair) => [pair.from, pair]))
  const violations = []
  const moves = []
  const unpaired = []
  let compared = 0
  let removed = 0
  for (const d of deleted) {
    const pair = byFrom.get(d.path)
    const lang = isTestFile(d.path, d.text) || (pair ? isTestFile(pair.to, pair.text) : null)
    if (!lang) continue
    compared++
    if (pair) {
      const before = analyzeText(lang, d.text)
      const after = analyzeText(lang, pair.text)
      violations.push(...diffViolations({ rel: pair.to, before, after, isNewFile: false, allow, deleted: false }))
      moves.push({ from: d.path, to: pair.to, score: pair.score })
    } else {
      const before = analyzeText(lang, d.text)
      const after = analyzeText(lang, '')
      violations.push(...diffViolations({ rel: d.path, before, after, isNewFile: false, allow, deleted: true }))
      unpaired.push(d.path)
      removed++
    }
  }
  return { violations, moves, unpaired, compared, removed, pairedPaths: new Set(pairs.map((pair) => pair.to)) }
}

function compareCounts({ rel, lang, baseText, workText, isNewFile, allow }) {
  const before = analyzeText(lang, baseText)
  const after = analyzeText(lang, workText)
  return { before, after, violations: diffViolations({ rel, before, after, isNewFile, allow }) }
}

function loadDebt(file) {
  if (!fs.existsSync(file)) return new Map()
  try {
    const data = JSON.parse(fs.readFileSync(file, 'utf8'))
    const out = new Map()
    for (const e of data.entries || []) {
      if (!e || typeof e.path !== 'string' || typeof e.metric !== 'string') continue
      if (!Number.isInteger(e.count) || e.count <= 0) continue
      out.set(`${e.path}\u0000${e.metric}`, e.count)
    }
    return out
  } catch {
    console.warn(`[WARN] 存量债务基线无法解析: ${file}`)
    return new Map()
  }
}

// 把违规按 path+metric 汇总，再与存量债务基线比较：
//   · 当前量 <= 基线量 → 存量债务（不阻断，但逐条打印）
//   · 当前量 >  基线量 → 新增/扩大 → FAIL
// 债务基线不是批准豁免（批准走 allowlist），只是首次接管时的现状快照，
// 因此它只能减少：修好一条后应同步收紧 JSON。
function splitDebt(violations, debt) {
  const groups = new Map()
  for (const v of violations) {
    const key = `${v.path}\u0000${v.metric}`
    const g = groups.get(key) || { path: v.path, metric: v.metric, amount: 0, details: [] }
    g.amount += v.amount || 0
    g.details.push(v)
    groups.set(key, g)
  }
  const fresh = []
  const existing = []
  for (const [key, g] of groups) {
    const allowed = debt.get(key)
    if (allowed !== undefined && g.amount <= allowed) existing.push({ ...g, allowed })
    else fresh.push({ ...g, allowed })
  }
  const reduced = []
  for (const [key, allowed] of debt) {
    if (!groups.has(key)) reduced.push({ key, allowed })
  }
  return { fresh, existing, reduced }
}

function git(cwd, args) {
  return execFileSync('git', args, {
    cwd, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024,
    stdio: ['ignore', 'pipe', 'pipe'],
  })
}

function resolveBase(root, requested) {
  try { git(root, ['rev-parse', '--verify', `${requested}^{commit}`]); return requested } catch { /* 回退 */ }
  try { git(root, ['rev-parse', '--verify', 'HEAD^{commit}']); return 'HEAD' } catch {
    return null
  }
}

function parseNameStatus(out) {
  const rows = []
  for (const line of out.split('\n')) {
    if (!line.trim()) continue
    const parts = line.split('\t')
    const status = parts[0]
    if (status.startsWith('R') || status.startsWith('C')) {
      rows.push({ status: status[0], oldPath: parts[1], path: parts[2] })
    } else {
      rows.push({ status: status[0], path: parts[1] })
    }
  }
  return rows
}

function runCheck(opts) {
  const root = opts.root
  const allow = loadAllowlist(ALLOWLIST)
  for (const w of allow.warnings) console.warn(`[WARN] ${w}`)

  const files = collectFiles(root)
  const langs = new Map()
  for (const rel of files) {
    const text = readText(path.join(root, rel))
    const lang = isTestFile(rel, text)
    if (lang) langs.set(rel, { lang, text })
  }

  const totals = { ts: { files: 0, assertions: 0, cases: 0 }, py: { files: 0, assertions: 0, cases: 0 }, rust: { files: 0, assertions: 0, cases: 0 } }
  for (const { lang, text } of langs.values()) {
    const a = analyzeText(lang, text)
    totals[lang].files++
    totals[lang].assertions += a.assertions
    totals[lang].cases += a.cases
  }
  console.log(`[scan] 测试文件: TS ${totals.ts.files} / Python ${totals.py.files} / Rust ${totals.rust.files}`)
  console.log(`[scan] 断言: TS ${totals.ts.assertions} / Python ${totals.py.assertions} / Rust ${totals.rust.assertions}`)
  console.log(`[scan] 用例: TS ${totals.ts.cases} / Python ${totals.py.cases} / Rust ${totals.rust.cases}`)
  console.log(`SCANNED=${files.length}`)

  if (langs.size === 0) {
    console.error('[FAIL] 一个测试文件都没扫到：扫描根或判据失效（拒绝静默通过）')
    return 2
  }

  const base = resolveBase(root, opts.base)
  if (!base) {
    console.error(`[FAIL] 无法解析 base 分支 ${opts.base}，也没有可用的 HEAD`)
    return 2
  }
  if (base !== opts.base) console.warn(`[WARN] base ${opts.base} 不可用，回退到 ${base}`)

  const scopes = planScopes(root, base)
  if (!scopes) {
    console.error(`[FAIL] base ${base} 与 HEAD 既非祖先关系、也找不到共同祖先：无法归因，拒绝比较`)
    return 2
  }
  const splitMode = scopes.length > 1

  let untracked = []
  try {
    untracked = git(root, ['ls-files', '--others', '--exclude-standard', '--', ...SCAN_ROOTS])
      .split('\n').filter(Boolean)
  } catch { /* 未跟踪清单拿不到不影响 tracked 比较 */ }

  const debt = loadDebt(DEBT_BASELINE)
  const results = []
  for (const scope of scopes) {
    const r = compareScope({ root, fromRef: scope.fromRef, toRef: scope.toRef, allow, untrackedPaths: untracked })
    if (r.error) return 2
    results.push({ ...scope, ...r })
  }

  // 配成「未暂存搬迁」的未跟踪文件有基线可对比，不再按「新文件」只报 INFO。
  const pairedNewPaths = new Set()
  for (const res of results) {
    for (const p of res.pairedNewPaths ?? []) pairedNewPaths.add(p)
    for (const m of res.moves ?? []) {
      console.log(`[rename] ${m.from} → ${m.to}（未暂存搬迁，相似度 ${m.score.toFixed(2)}；按旧内容 vs 新内容比较）`)
    }
  }

  // 未跟踪的新测试文件：没有 base 可对比，因此断言数「下降」不成立，
  // #[ignore]/skip 只作 [INFO] 报告（新文件的忽略不算「把测试改弱」）。
  // 依据：把新文件里的 ignore 判成 FAIL 会误伤全新子系统，且它相比「不存在」
  // 并不构成弱化；真正的弱化发生在一个已有文件里（走上面对比路径）。
  const newFileNotes = []
  let newFiles = 0
  for (const rel of untracked) {
    if (!langs.has(rel) || pairedNewPaths.has(rel)) continue
    const { lang, text } = langs.get(rel)
    newFiles++
    const a = analyzeText(lang, text)
    for (const metric of ['ignored', 'skipped']) {
      if (a[metric] > 0) {
        newFileNotes.push({ path: rel, detail: `新增测试文件含 ${metric === 'ignored' ? '#[ignore]' : 'skip'} × ${a[metric]}` })
      }
    }
  }

  console.log(`[change] 未跟踪新测试文件 ${newFiles} 个`)
  for (const n of newFileNotes) console.log(`[INFO] ${n.path}: ${n.detail}（新文件无基线，仅报告）`)
  for (const res of results) {
    console.log(`[${res.blocking ? 'blocking' : 'stock'}] ${res.fromRef} → ${res.toRef || '工作树'}：比较 ${res.compared} 个测试文件（删除 ${res.removed}，未暂存搬迁 ${res.moves?.length ?? 0}）`)
  }

  // 谁能用存量债务基线抵消：
  //   · 严格模式：沿用旧语义，base→工作树 域与基线同域，可用债务抵消；
  //   · 分叉归因模式：blocking 桶是「工作树 vs HEAD」这个新域，基线是
  //     base→工作树 域的快照，套过来会静默吃掉本次真实新增（等于放宽阈值），
  //     所以 blocking 桶喂空基线 → 一律阻断；债务基线只作用于 stock 桶做标注。
  const grouped = results.map((res) => ({
    ...res,
    groups: splitDebt(res.violations, res.blocking && splitMode ? new Map() : debt),
  }))

  if (opts.printBaseline) {
    const source = grouped.find((g) => !g.blocking) || grouped[0]
    const entries = []
    for (const g of [...source.groups.existing, ...source.groups.fresh]) {
      entries.push({ path: g.path, metric: g.metric, count: g.amount })
    }
    console.log(JSON.stringify({
      _note: '存量弱化债务基线（不是批准豁免）。只许减少：修好一条后同步收紧 count。新增违规走 assertion-weakening-allowlist.json。',
      base_ref: source.fromRef,
      domain: source.blocking ? `${source.fromRef}→工作树` : `${source.fromRef}→HEAD（分叉归因的 stock 域）`,
      captured_at: new Date().toISOString().slice(0, 10),
      entries,
    }, null, 2))
    return 0
  }

  let blockingGroups = 0
  let stockGroups = 0
  let blockingCompared = 0

  for (const res of grouped) {
    if (res.blocking) {
      blockingCompared += res.compared
      for (const g of res.groups.existing) {
        console.log(`[DEBT] ${g.path} [${g.metric}] 当前 ${g.amount} <= 基线 ${g.allowed}（存量债务，只许减少）`)
        for (const d of g.details) console.log(`[DEBT]     ${d.detail}`)
      }
      for (const g of res.groups.fresh) {
        blockingGroups++
        console.error(`[FAIL] ${g.path} [${g.metric}] 当前 ${g.amount}${g.allowed !== undefined ? ` > 基线 ${g.allowed}` : '（本次未提交改动引入，基线无此条目）'}`)
        for (const d of g.details) console.error(`[FAIL]     ${d.detail}`)
      }
      continue
    }
    for (const g of [...res.groups.existing, ...res.groups.fresh]) {
      stockGroups++
      const relation = g.allowed === undefined
        ? '（基线无此条目）'
        : (g.amount > g.allowed ? ` > 基线 ${g.allowed}` : ` <= 基线 ${g.allowed}`)
      console.log(`[STOCK] ${g.path} [${g.metric}] 当前 ${g.amount}${relation}（已提交历史，只列不阻断）`)
      for (const d of g.details) console.log(`[STOCK]     ${d.detail}`)
    }
  }

  if (!splitMode) {
    for (const r of grouped[0].groups.reduced) {
      const [p, m] = r.key.split('\u0000')
      console.log(`[INFO] 债务已减少/消失: ${p} [${m}]（基线 ${r.allowed}，可收紧 assertion-weakening-baseline.json）`)
    }
  }

  if (blockingGroups > 0) {
    console.error(`[FAIL] 断言强度守卫：本次改动引入 ${blockingGroups} 组弱化（放行需在 scripts/assertion-weakening-allowlist.json 写 path + metric + reason + approved_by）`)
    return 1
  }
  const stockNote = stockGroups > 0
    ? `；已提交历史存量 ${stockGroups} 组（[STOCK] 逐条列出、只列不阻断，也不得写进基线洗白）`
    : ''
  console.log(`[PASS] 本次改动无断言/用例减少、无新增 #[ignore]/skip/弱断言（比较 ${blockingCompared} 个本次变更测试文件${stockNote}）`)
  return 0
}

// 归因计划：决定「本次改动」用什么口径衡量。
//   · base 是 HEAD 的祖先 → 严格模式，一条 scope：base→工作树，全部阻断；
//   · 分叉 → 两条 scope：工作树 vs HEAD（阻断）+ 共同祖先 vs HEAD（stock，只列）。
function planScopes(root, base) {
  if (isAncestor(root, base, 'HEAD')) {
    console.log(`[mode] 严格模式：${base} 是 HEAD 的祖先，${base} → 工作树全量比较（全部阻断）`)
    return [{ blocking: true, fromRef: base, toRef: null }]
  }
  const mb = mergeBaseOf(root, base, 'HEAD')
  if (!mb) return null
  let ahead = 0
  let behind = 0
  try {
    const [left, right] = git(root, ['rev-list', '--left-right', '--count', `${base}...HEAD`]).trim().split(/\s+/)
    behind = Number(left)
    ahead = Number(right)
  } catch { /* 计数失败不影响归因结论 */ }
  console.log(`[mode] 分叉归因模式：${base} 与 HEAD 已分叉，共同祖先 ${mb.slice(0, 7)}（HEAD 领先 ${ahead} / 落后 ${behind}）`)
  console.log('[mode]   blocking = 工作树 vs HEAD（本次未提交改动，必须阻断）')
  console.log('[mode]   stock    = 共同祖先 vs HEAD（已提交历史，逐条列出、不阻断、不入基线）')
  return [
    { blocking: true, fromRef: 'HEAD', toRef: null },
    { blocking: false, fromRef: mb, toRef: 'HEAD' },
  ]
}

function isAncestor(root, maybeAncestor, descendant) {
  try {
    git(root, ['merge-base', '--is-ancestor', maybeAncestor, descendant])
    return true
  } catch {
    return false
  }
}

function mergeBaseOf(root, a, b) {
  try {
    const out = git(root, ['merge-base', a, b]).trim()
    return out || null
  } catch {
    return null
  }
}

// 对一对比较对象（fromRef → toRef，toRef 为 null 表示工作树）统计测试文件指标变化。
// 两条路径共用 diffViolations，判据完全一致，不会出现「工作树一套、提交对另一套」。
function compareScope({ root, fromRef, toRef, allow, untrackedPaths = [] }) {
  let rows
  try {
    const args = ['-c', 'core.quotepath=false', 'diff', '--name-status', '-M', '--no-ext-diff', fromRef]
    if (toRef) args.push(toRef)
    args.push('--', ...SCAN_ROOTS)
    rows = parseNameStatus(git(root, args))
  } catch (e) {
    console.error(`[FAIL] git diff 失败（${fromRef} → ${toRef || '工作树'}）: ${e.message}`)
    return { error: true }
  }

  // 批量读取 from 侧内容：Windows 上每个 `git show` 都是一次进程启动（~1s），
  // 几十个变更文件串行会把门禁拖到 50s。改用 ls-tree + cat-file --batch 两次进程。
  const fromPaths = rows.filter((r) => r.status !== 'A').map((r) => r.oldPath || r.path)
  const fromContents = loadBaseContents(root, fromRef, fromPaths)
  const toContents = toRef
    ? loadBaseContents(root, toRef, rows.filter((r) => r.status !== 'D').map((r) => r.path))
    : null

  const violations = []
  let compared = 0
  let removed = 0
  const moves = []
  const pairedNewPaths = new Set()

  // 工作树比较：被删的受跟踪测试文件先尝试与未跟踪文件配成「未暂存搬迁」，
  // 配对后按旧内容 vs 新内容比较（判据与 git 识别出的 R 完全一致）。
  const deletedHandledOutsideLoop = !toRef
  if (deletedHandledOutsideLoop) {
    const deletedRows = rows.filter((r) => r.status === 'D')
    if (deletedRows.length > 0) {
      const deleted = deletedRows.map((r) => ({ path: r.path, text: fromContents.get(r.path) || '' }))
      const untracked = untrackedPaths.map((p) => ({ path: p, text: readText(path.join(root, p)) }))
      const outcome = unstagedMoveOutcome({ deleted, untracked, allow })
      violations.push(...outcome.violations)
      compared += outcome.compared
      removed += outcome.removed
      for (const move of outcome.moves) {
        moves.push(move)
        pairedNewPaths.add(move.to)
      }
    }
  }

  for (const row of rows) {
    if (row.status === 'A') continue // 新增文件无基线可退，不追溯
    if (row.status === 'D' && deletedHandledOutsideLoop) continue // 已由搬迁归因处理
    const rel = row.path
    const oldRel = row.oldPath || rel
    const fromText = fromContents.get(oldRel) || ''
    const toText = row.status === 'D'
      ? ''
      : (toContents ? (toContents.get(rel) || '') : readText(path.join(root, rel)))
    // 语言判定同时看前后两侧：整块测试被删掉的文件也要能识别成「测试文件」，
    // 否则删光测试模块反而逃出比较（旧实现只看工作树侧，是盲区）。
    const lang = isTestFile(rel, toText) || isTestFile(rel, fromText)
    if (!lang) continue
    compared++
    if (row.status === 'D') removed++
    const before = analyzeText(lang, fromText)
    const after = analyzeText(lang, toText)
    violations.push(...diffViolations({ rel, before, after, isNewFile: false, allow, deleted: row.status === 'D' }))
  }
  return { violations, compared, removed, error: false, moves, pairedNewPaths }
}

function loadBaseContents(root, base, relPaths) {
  const out = new Map()
  const wanted = [...new Set(relPaths)]
  if (wanted.length === 0) return out

  let tree
  try {
    tree = git(root, ['-c', 'core.quotepath=false', 'ls-tree', '-r', '--full-tree', base])
  } catch {
    return out
  }
  const hashByPath = new Map()
  for (const line of tree.split('\n')) {
    if (!line) continue
    const tab = line.indexOf('\t')
    if (tab < 0) continue
    const meta = line.slice(0, tab).split(' ')
    hashByPath.set(line.slice(tab + 1), meta[2])
  }
  const req = wanted.map((p) => ({ p, hash: hashByPath.get(p) })).filter((x) => x.hash)
  if (req.length === 0) return out

  try {
    const input = `${req.map((x) => x.hash).join('\n')}\n`
    const buf = execFileSync('git', ['cat-file', '--batch'], {
      cwd: root, input, maxBuffer: 512 * 1024 * 1024,
    })
    let off = 0
    for (const x of req) {
      const nl = buf.indexOf(10, off)
      if (nl < 0) { out.set(x.p, ''); continue }
      const header = buf.subarray(off, nl).toString('utf8').split(' ')
      off = nl + 1
      if (header.length < 3) { out.set(x.p, ''); continue }
      const size = Number(header[2])
      out.set(x.p, buf.subarray(off, off + size).toString('utf8'))
      off += size + 1
    }
  } catch {
    // 回退：逐个 git show（慢但只在 cat-file 不可用时发生）
    for (const p of wanted) {
      try { out.set(p, git(root, ['show', `${base}:${p}`])) } catch { out.set(p, '') }
    }
  }
  return out
}

// ---------------------------------------------------------------------------
// 自检：不依赖 git，用临时样例驱动与真实模式完全相同的比较函数。
// ---------------------------------------------------------------------------
function selfCheck() {
  const cases = []

  const tsBase = "import { it, expect } from 'vitest'\nit('adds', () => { expect(add(1, 2)).toBe(3); expect(add(0, 0)).toBe(0) })\n"
  const tsWeakened = "import { it, expect } from 'vitest'\nit('adds', () => { expect(add(1, 2)).toBe(3) })\n"
  const tsWeakMatcher = "import { it, expect } from 'vitest'\nit('adds', () => { expect(add(1, 2)).toBe(3); expect(add(0, 0)).toBeDefined() })\n"
  const tsQuoteBase = 'it("quotes", () => { expect(a).toBe("x"); expect(b).toEqual(`y`); expect(c).toThrow("z") })\n'
  const tsQuoteWeakened = 'it("quotes", () => { expect(a).toBe("x") })\n'
  const rsBase = "#[test]\nfn a() { assert_eq!(add(1, 2), 3); }\n#[test]\nfn b() { assert!(true); }\n"
  const rsIgnored = "#[test]\nfn a() { assert_eq!(add(1, 2), 3); }\n#[test]\n#[ignore]\nfn b() { assert!(true); }\n"
  const tsSkip = "it('a', () => {}); it('b', () => {});\n"

  const allowEmpty = { entries: [], warnings: [] }
  const allowIncomplete = {
    entries: [{ path: '*', metric: 'assertions', reason: '', approved_by: '' }],
    warnings: [],
  }
  const allowComplete = {
    entries: [{ path: 'sample.test.ts', metric: 'assertions', reason: '用例迁移到参数化表，断言总数不变但本文件下调', approved_by: 'reviewer' }],
    warnings: [],
  }
  const tsQuoteResult = compareCounts({ rel: 'sample.test.ts', lang: 'ts', baseText: tsQuoteBase, workText: tsQuoteWeakened, isNewFile: false, allow: allowEmpty })

  cases.push({
    name: '删除一条 expect（已有测试文件）',
    got: compareCounts({ rel: 'sample.test.ts', lang: 'ts', baseText: tsBase, workText: tsWeakened, isNewFile: false, allow: allowEmpty }).violations.length,
    wantFail: true,
  })
  cases.push({
    name: '双引号/模板串/toThrow 中断言减少',
    got: tsQuoteResult.violations.some((v) => v.metric === 'assertions' && v.before === 3 && v.after === 1) ? 1 : 0,
    detail: `assertions ${tsQuoteResult.before.assertions} → ${tsQuoteResult.after.assertions}`,
    wantFail: true,
  })
  cases.push({
    name: '把强断言改成 .toBeDefined()',
    got: compareCounts({ rel: 'sample.test.ts', lang: 'ts', baseText: tsBase, workText: tsWeakMatcher, isNewFile: false, allow: allowEmpty }).violations.some((v) => v.metric === 'weak_assertion') ? 1 : 0,
    wantFail: true,
  })
  cases.push({
    name: '新增 #[ignore]',
    got: compareCounts({ rel: 'sample.rs', lang: 'rust', baseText: rsBase, workText: rsIgnored, isNewFile: false, allow: allowEmpty }).violations.some((v) => v.metric === 'ignored') ? 1 : 0,
    wantFail: true,
  })
  cases.push({
    name: '新增 it.skip',
    got: (() => {
      const before = analyzeText('ts', tsSkip).cases
      const after = analyzeText('ts', tsSkip.replace("it('a'", "it.skip('a'")).skipped
      return after > 0 && before >= 2 ? 1 : 0
    })(),
    wantFail: true,
  })
  cases.push({
    name: 'allowlist 缺 reason/approved_by（不得放行）',
    got: compareCounts({ rel: 'sample.test.ts', lang: 'ts', baseText: tsBase, workText: tsWeakened, isNewFile: false, allow: allowIncomplete }).violations.length,
    wantFail: true,
  })
  cases.push({
    name: 'allowlist 理由与批准人齐全（可放行）',
    got: compareCounts({ rel: 'sample.test.ts', lang: 'ts', baseText: tsBase, workText: tsWeakened, isNewFile: false, allow: allowComplete }).violations.length,
    wantFail: false,
  })
  cases.push({
    name: '只增加断言（合规）',
    got: compareCounts({ rel: 'sample.test.ts', lang: 'ts', baseText: tsBase, workText: `${tsBase}it('extra', () => { expect(1).toBe(1) })\n`, isNewFile: false, allow: allowEmpty }).violations.length,
    wantFail: false,
  })

  // 未暂存搬迁归因（2026-12-13）：纯搬迁放行；搬迁的同时删断言照旧判红；
  // 配不上相似未跟踪文件的删除照旧按删除判红。
  const tsMoveBase = [
    "import { it, expect } from 'vitest'",
    "import Thing from './Thing.vue'",
    "it('renders', () => {",
    '  expect(a).toBe(1)',
    '  expect(b).toBe(2)',
    '  expect(c).toBe(3)',
    '})',
  ].join('\n')
  const tsMoveClean = tsMoveBase.replace("from './Thing.vue'", "from '../turn/Thing.vue'")
  const tsMoveWeakened = tsMoveBase.replace('  expect(c).toBe(3)\n', '')
  const moveClean = unstagedMoveOutcome({
    deleted: [{ path: 'src/a/old.test.ts', text: tsMoveBase }],
    untracked: [{ path: 'src/b/new.test.ts', text: tsMoveClean }],
    allow: allowEmpty,
  })
  cases.push({
    name: '未暂存搬迁（只改 import 行）放行',
    got: moveClean.violations.length + (moveClean.moves.length === 1 ? 0 : 1),
    detail: `配对 ${moveClean.moves.length} 个，相似度 ${moveClean.moves[0]?.score.toFixed(2)}`,
    wantFail: false,
  })
  const moveWeakened = unstagedMoveOutcome({
    deleted: [{ path: 'src/a/old.test.ts', text: tsMoveBase }],
    untracked: [{ path: 'src/b/new.test.ts', text: tsMoveWeakened }],
    allow: allowEmpty,
  })
  cases.push({
    name: '搬迁的同时删断言仍判红',
    got: moveWeakened.violations.length + (moveWeakened.moves.length === 1 ? 0 : 1),
    detail: `配对 ${moveWeakened.moves.length} 个，违规 ${moveWeakened.violations.length} 条`,
    wantFail: true,
  })
  const orphanDelete = unstagedMoveOutcome({
    deleted: [{ path: 'src/a/old.test.ts', text: tsMoveBase }],
    untracked: [{ path: 'src/b/unrelated.test.ts', text: "it('x', () => { expect(1).toBe(1) })\n" }],
    allow: allowEmpty,
  })
  cases.push({
    name: '删除且没有相似未跟踪文件仍判红',
    got: orphanDelete.violations.length + (orphanDelete.unpaired.length === 1 ? 0 : 1),
    detail: `未配对 ${orphanDelete.unpaired.length} 个`,
    wantFail: true,
  })

  // 第二条配对判据：同名 + 相似度 0.5–0.8（工作树版本相对 HEAD 已分叉）。
  const sharedFiller = Array.from({ length: 10 }, (_, i) => `// 共享行 ${i}`).join('\n')
  const addedFiller = Array.from({ length: 10 }, (_, i) => `// 搬迁后新增行 ${i}`).join('\n')
  const tsDivergedBase = `${tsMoveBase}\n${sharedFiller}\n`
  const tsDivergedMoved = `${tsMoveBase.replace("from './Thing.vue'", "from '../turn/Thing.vue'")}\n${sharedFiller}\n${addedFiller}\n`
  const divergedClean = unstagedMoveOutcome({
    deleted: [{ path: 'src/a/old.test.ts', text: tsDivergedBase }],
    untracked: [{ path: 'src/b/old.test.ts', text: tsDivergedMoved }],
    allow: allowEmpty,
  })
  cases.push({
    name: '同名且内容已分叉（相似度 0.5–0.8）按搬迁归因',
    got: divergedClean.violations.length + (divergedClean.moves.length === 1 ? 0 : 1),
    detail: `配对 ${divergedClean.moves.length} 个，相似度 ${divergedClean.moves[0]?.score.toFixed(2)}`,
    wantFail: false,
  })
  const divergedWeakened = unstagedMoveOutcome({
    deleted: [{ path: 'src/a/old.test.ts', text: tsDivergedBase }],
    untracked: [{ path: 'src/b/old.test.ts', text: tsDivergedMoved.replace('  expect(c).toBe(3)\n', '') }],
    allow: allowEmpty,
  })
  cases.push({
    name: '同名分叉搬迁同时删断言仍判红',
    got: divergedWeakened.violations.length + (divergedWeakened.moves.length === 1 ? 0 : 1),
    detail: `配对 ${divergedWeakened.moves.length} 个，违规 ${divergedWeakened.violations.length} 条`,
    wantFail: true,
  })
  const divergedRenamed = unstagedMoveOutcome({
    deleted: [{ path: 'src/a/old.test.ts', text: tsDivergedBase }],
    untracked: [{ path: 'src/b/renamed.test.ts', text: tsDivergedMoved }],
    allow: allowEmpty,
  })
  cases.push({
    name: '不同名且相似度不足不配对，仍按删除判红',
    got: divergedRenamed.violations.length + (divergedRenamed.unpaired.length === 1 ? 0 : 1),
    detail: `未配对 ${divergedRenamed.unpaired.length} 个`,
    wantFail: true,
  })

  let bad = 0
  for (const c of cases) {
    const actualFail = c.got > 0
    const ok = actualFail === c.wantFail
    if (!ok) bad++
    console.log(`[SELF-CHECK] ${ok ? 'PASS' : 'FAIL'} ${c.name}: ${c.detail ? `${c.detail}; ` : ''}simulated_exit=${actualFail ? 1 : 0} (expected ${c.wantFail ? 1 : 0})`)
  }
  if (bad > 0) {
    console.error(`[FAIL] 断言强度守卫自检失败：${bad}/${cases.length} 个样例不符合预期`)
    return 1
  }
  console.log(`[PASS] 断言强度守卫自检 ${cases.length}/${cases.length}：删断言/改弱断言/新增 ignore/skip 均被拦，合规样例放行`)
  return 0
}

const opts = parseArgs(process.argv.slice(2))
process.exit(opts.selfCheck ? selfCheck() : runCheck(opts))
