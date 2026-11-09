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
// 已知边界（诚实声明，不假装能判断）：
//   · 只比较「相对 base 变更过的测试文件」；未变更文件不可能下降，故不逐字节重算。
//   · Rust 测试与生产代码常在同一文件，生产代码里的 assert! 也会被计入；
//     文件级计数下降仍会被抓，但无法区分「删了生产断言」与「删了测试断言」。
//   · it.each / test.each 的数据驱动用例不展开，按 1 个模板调用计。
//   · 文件重命名若被 git 识别为 R，会按旧内容 vs 新内容比较；识别失败的
//     D + A 会按删除处理（可被 allowlist 豁免，但豁免必须写理由与批准人）。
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

function analyzeText(lang, text) {
  if (lang === 'ts') {
    return {
      assertions: countMatches(text, /\bexpect\s*\(/g),
      cases: countMatches(text, /\b(?:it|test)(?:\.(?:only|skip|todo|concurrent))?\s*\(/g),
      ignored: 0,
      skipped: countMatches(text, /\b(?:it|test|describe)\.skip\s*\(|\bxit\s*\(|\bxtest\s*\(/g),
      weak: countWeak(text),
    }
  }
  if (lang === 'py') {
    return {
      assertions: countMatches(text, /^\s*assert\b/gm),
      cases: countMatches(text, /^\s*(?:async\s+)?def\s+test_\w+\s*\(/gm),
      ignored: 0,
      skipped: countMatches(text, /^\s*@pytest\.mark\.skip(?:if|else)?\b/gm) + countMatches(text, /\bpytest\.skip\s*\(/g),
      weak: {},
    }
  }
  if (lang === 'rust') {
    return {
      assertions: countMatches(text, /\b(?:assert|assert_eq|assert_ne|debug_assert|debug_assert_eq|debug_assert_ne)!\s*\(/g),
      cases: countMatches(text, /#\[(?:(?:tokio|async_std)::)?test\]/g),
      ignored: countMatches(text, /#\[ignore(?:\s*=\s*"[^"]*"|\s*\])/g),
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

function compareCounts({ rel, lang, baseText, workText, isNewFile, allow }) {
  const before = analyzeText(lang, baseText)
  const after = analyzeText(lang, workText)
  const violations = []

  for (const metric of ['assertions', 'cases']) {
    const delta = after[metric] - before[metric]
    if (delta < 0 && !isAllowed(allow, rel, metric)) {
      violations.push({
        path: rel, metric, before: before[metric], after: after[metric], amount: -delta,
        detail: `${metric} ${before[metric]} → ${after[metric]} (${delta})`,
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
  if (!isNewFile) {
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
  return { before, after, violations }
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
  console.log(`[base] ${base} vs 当前工作树`)

  let diffOut = ''
  try {
    diffOut = git(root, ['-c', 'core.quotepath=false', 'diff', '--name-status', '-M', '--no-ext-diff', base, '--', ...SCAN_ROOTS])
  } catch (e) {
    console.error(`[FAIL] git diff 失败: ${e.message}`)
    return 2
  }
  const rows = parseNameStatus(diffOut)

  let untracked = []
  try {
    untracked = git(root, ['ls-files', '--others', '--exclude-standard', '--', ...SCAN_ROOTS])
      .split('\n').filter(Boolean)
  } catch { /* 未跟踪清单拿不到不影响 tracked 比较 */ }

  const violations = []
  const newFileNotes = []
  let compared = 0
  let newFiles = 0
  let removed = 0

  // 批量读取 base 内容：Windows 上每个 `git show` 都是一次进程启动（~1s），
  // 几十个变更文件串行会把门禁拖到 50s。改用 ls-tree + cat-file --batch 两次进程。
  const basePaths = rows.filter((r) => r.status !== 'A').map((r) => r.oldPath || r.path)
  const baseContents = loadBaseContents(root, base, basePaths)

  for (const row of rows) {
    if (row.status === 'A') continue
    if (row.status === 'D') {
      const rel = row.path
      const baseText = baseContents.get(rel) || ''
      const lang = isTestFile(rel, baseText)
      if (!lang) continue
      const before = analyzeText(lang, baseText)
      const after = analyzeText(lang, '')
      removed++
      compared++
      for (const metric of ['assertions', 'cases']) {
        if (after[metric] - before[metric] < 0 && !isAllowed(allow, rel, metric)) {
          violations.push({
            path: rel, metric, before: before[metric], after: after[metric],
            amount: before[metric] - after[metric],
            detail: `${metric} ${before[metric]} → 0 (文件被删除)`,
          })
        }
      }
      for (const metric of ['ignored', 'skipped']) {
        if (after[metric] - before[metric] > 0 && !isAllowed(allow, rel, metric)) {
          violations.push({ path: rel, metric, before: before[metric], after: after[metric], detail: `${metric} 新增` })
        }
      }
      continue
    }
    const rel = row.path
    if (!langs.has(rel)) continue // 非测试文件或不在扫描根
    const { lang } = langs.get(rel)
    const oldRel = row.oldPath || rel
    const baseText = baseContents.get(oldRel) || ''
    const workText = readText(path.join(root, rel))
    compared++
    const { violations: v } = compareCounts({ rel, lang, baseText, workText, isNewFile: false, allow })
    violations.push(...v)
  }

  // 未跟踪的新测试文件：没有 base 可对比，因此断言数「下降」不成立，
  // #[ignore]/skip 只作 [INFO] 报告（新文件的忽略不算「把测试改弱」）。
  // 依据：把新文件里的 ignore 判成 FAIL 会误伤全新子系统，且它相比「不存在」
  // 并不构成弱化；真正的弱化发生在一个已有文件里（走上面对比路径）。
  for (const rel of untracked) {
    if (!langs.has(rel)) continue
    const { lang, text } = langs.get(rel)
    newFiles++
    const a = analyzeText(lang, text)
    for (const metric of ['ignored', 'skipped']) {
      if (a[metric] > 0) {
        newFileNotes.push({ path: rel, detail: `新增测试文件含 ${metric === 'ignored' ? '#[ignore]' : 'skip'} × ${a[metric]}` })
      }
    }
  }

  console.log(`[change] 变更测试文件 ${compared} 个（删除 ${removed}），未跟踪新测试文件 ${newFiles} 个`)
  for (const n of newFileNotes) console.log(`[INFO] ${n.path}: ${n.detail}（新文件无基线，仅报告）`)

  const violationGroups = splitDebt(violations, loadDebt(DEBT_BASELINE))
  if (opts.printBaseline) {
    const entries = []
    for (const g of [...violationGroups.existing, ...violationGroups.fresh]) {
      entries.push({ path: g.path, metric: g.metric, count: g.amount })
    }
    console.log(JSON.stringify({
      _note: '存量弱化债务基线（不是批准豁免）。只许减少：修好一条后同步收紧 count。新增违规走 assertion-weakening-allowlist.json。',
      base_ref: base,
      captured_at: new Date().toISOString().slice(0, 10),
      entries,
    }, null, 2))
    return 0
  }

  for (const g of violationGroups.existing) {
    console.log(`[DEBT] ${g.path} [${g.metric}] 当前 ${g.amount} <= 基线 ${g.allowed}（存量债务，只许减少）`)
    for (const d of g.details) console.log(`[DEBT]     ${d.detail}`)
  }
  for (const g of violationGroups.fresh) {
    console.error(`[FAIL] ${g.path} [${g.metric}] 当前 ${g.amount}${g.allowed !== undefined ? ` > 基线 ${g.allowed}` : '（基线无此条目）'}`)
    for (const d of g.details) console.error(`[FAIL]     ${d.detail}`)
  }
  for (const r of violationGroups.reduced) {
    const [p, m] = r.key.split('\u0000')
    console.log(`[INFO] 债务已减少/消失: ${p} [${m}]（基线 ${r.allowed}，可收紧 assertion-weakening-baseline.json）`)
  }

  if (violationGroups.fresh.length > 0) {
    console.error(`[FAIL] 断言强度守卫发现 ${violationGroups.fresh.length} 组新增弱化（放行需在 scripts/assertion-weakening-allowlist.json 写 path + metric + reason + approved_by）`)
    return 1
  }
  console.log(`[PASS] 无新增断言/用例减少、无新增 #[ignore]/skip/弱断言（比较 ${compared} 个变更测试文件；存量债务 ${violationGroups.existing.length} 组，只许减少）`)
  return 0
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
