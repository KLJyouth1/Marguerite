// =============================================================================
// check-silent-failures.mjs — 静默失败棘轮守卫
// -----------------------------------------------------------------------------
// 目标：新增代码里“捕获后既不提示也不上报”的模式必须在 CI 被看见。
//
// 判据（只扫前端 TS/Vue/JS）：
//   1. 空 catch 块 / 只含注释的 catch 块 / 块内既无 toast、无日志、无 throw、
//      无错误状态赋值；
//   2. `.catch(() => {})` / `.catch(() => undefined)` / `.catch(() => null)`
//      这类“吞掉 Promise 拒绝”的写法（导航类的 router.push/replace 除外）。
//
// 历史存量用 `scripts/silent-failures-baseline.json` 作为棘轮基线：基线内的旧账
// 不拦，新增一处就红。这样既不会因为一次性清理 200 处旧债而让门禁恒红，也不会
// 让新代码继续制造“点了没反应”。
//
// 用法：
//   node scripts/check-silent-failures.mjs                 # 按基线检查（CI/本地）
//   node scripts/check-silent-failures.mjs --write-baseline # 重新生成基线（仅人工）
//   node scripts/check-silent-failures.mjs --self-test      # 自测检测器
//
// 退出码：0 = 无新增；1 = 有新增；2 = 脚本/参数错误。
// =============================================================================
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { dirname, extname, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const ROOT = resolve(here, '..')
const SCAN_DIR = resolve(ROOT, 'webui', 'src')
const BASELINE_PATH = resolve(here, 'silent-failures-baseline.json')
const CHARTER_PATH = resolve(ROOT, 'docs', 'persona', 'master-charter.yaml')
const SCRIPT_REL = relative(ROOT, fileURLToPath(import.meta.url)).replace(/\\/g, '/')
const EXT = new Set(['.vue', '.ts', '.tsx', '.js', '.mjs'])
const SKIP_DIRS = new Set(['node_modules', 'dist', 'locales', 'assets'])
const TEST_FILE_RE = /\.(test|spec)\.[^.]+$/
// 用户明确划定的本轮边界（pet / 桌面悬浮窗）不归本守卫管：这些目录有独立负责人，
// 扫描它们只会让守卫因为别人的并发改动变红，而不是拦住本轮的“静默失败”。
const OUT_OF_SCOPE_RE =
  /^webui\/src\/components\/pet\/|^webui\/src\/views\/(?:Pet|PetOverlay|TaskOverlay|ConversationFloat)View\.vue$/

// 块内出现任一信号即视为“已提示或已上报”，不再算静默。
// 注意：注释不算信号 —— `catch { /* 静默 */ }` 正是要抓的写法。
const SURFACED_RE = new RegExp(
  [
    String.raw`pushToast\s*\(`,
    String.raw`failWithToast\s*\(`,
    String.raw`showToast\s*\(`,
    String.raw`notify\w*\s*\(`,
    String.raw`\btoast`,
    String.raw`console\s*\.\s*(?:error|warn|log)\s*\(`,
    String.raw`\bthrow\s`,
    String.raw`\breject\s*\(`,
    String.raw`\bemit\s*\(`,
    String.raw`\blog\s*\(`,
    String.raw`\bonError\s*\(`,
    String.raw`\b(?:error|err|notice|status|failed|loadState|searchError|hybridError|pagesError|compsError|detailError|copyError|swarmLoadError|swarmSaveError|behaviorError|profileError|projectNote|importNotice|kbError)\s*(?:\.value)?\s*=`,
    String.raw`\.value\s*=`,
    String.raw`\.setState\s*\(`,
    String.raw`return\s+Promise\.reject`,
  ].join('|'),
)

const CATCH_HEAD_RE = /\bcatch\s*(?:\(\s*[^)]*\))?\s*\{/g
const PROMISE_CATCH_RE =
  /\.catch\(\s*(?:\(\s*[^)]*\)|[A-Za-z_$][\w$]*)\s*=>\s*\{\s*(?:(?:\/\/[^\n]*\n)|(?:\/\*[\s\S]*?\*\/))*\s*\}/g
const PROMISE_CATCH_SHORTHAND_RE =
  /\.catch\(\s*(?:\(\s*[^)]*\)|[A-Za-z_$][\w$]*)\s*=>\s*(?:undefined|null)\s*\)/g
const NAVIGATION_RE = /\b(?:router\.(?:push|replace)|history\.(?:pushState|replaceState))\s*\(/

function walk(dir, out = []) {
  for (const ent of readdirSync(dir, { withFileTypes: true })) {
    const full = resolve(dir, ent.name)
    if (ent.isDirectory()) {
      if (SKIP_DIRS.has(ent.name)) continue
      walk(full, out)
      continue
    }
    if (!EXT.has(extname(ent.name)) || TEST_FILE_RE.test(ent.name)) continue
    out.push(full)
  }
  return out
}

/** 从 `open`（指向 `{`）处提取配平块内容；跳过字符串与注释。 */
function extractBlock(text, open) {
  let depth = 0
  let i = open
  let inLineComment = false
  let inBlockComment = false
  let quote = ''
  for (; i < text.length; i += 1) {
    const ch = text[i]
    const next = text[i + 1]
    if (inLineComment) {
      if (ch === '\n') inLineComment = false
      continue
    }
    if (inBlockComment) {
      if (ch === '*' && next === '/') {
        inBlockComment = false
        i += 1
      }
      continue
    }
    if (quote) {
      if (ch === '\\') {
        i += 1
        continue
      }
      if (ch === quote) quote = ''
      continue
    }
    if (ch === '/' && next === '/') {
      inLineComment = true
      i += 1
      continue
    }
    if (ch === '/' && next === '*') {
      inBlockComment = true
      i += 1
      continue
    }
    if (ch === '"' || ch === "'" || ch === '`') {
      quote = ch
      continue
    }
    if (ch === '{') depth += 1
    else if (ch === '}') {
      depth -= 1
      if (depth === 0) return text.slice(open + 1, i)
    }
  }
  return null
}

function stripComments(block) {
  return block
    .replace(/\/\*[\s\S]*?\*\//g, ' ')
    .replace(/\/\/[^\n]*/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
}

function lineOf(text, index) {
  return text.slice(0, index).split('\n').length
}

function normalizeSnippet(block) {
  return stripComments(block).slice(0, 120)
}

function scanFile(file, text) {
  const rel = relative(ROOT, file).replace(/\\/g, '/')
  if (OUT_OF_SCOPE_RE.test(rel)) return []
  const hits = []
  let m

  CATCH_HEAD_RE.lastIndex = 0
  while ((m = CATCH_HEAD_RE.exec(text)) !== null) {
    const open = text.indexOf('{', m.index)
    const block = extractBlock(text, open)
    if (block === null) continue
    const code = stripComments(block)
    if (!code) {
      hits.push({
        file: rel,
        line: lineOf(text, m.index),
        rule: 'empty-catch',
        snippet: normalizeSnippet(block) || '(empty)',
      })
      continue
    }
    if (!SURFACED_RE.test(code)) {
      hits.push({
        file: rel,
        line: lineOf(text, m.index),
        rule: 'silent-catch',
        snippet: normalizeSnippet(block),
      })
    }
  }

  for (const [re, rule] of [
    [PROMISE_CATCH_RE, 'silent-promise-catch'],
    [PROMISE_CATCH_SHORTHAND_RE, 'silent-promise-catch'],
  ]) {
    re.lastIndex = 0
    while ((m = re.exec(text)) !== null) {
      const lineStart = text.lastIndexOf('\n', m.index) + 1
      const lineEnd = text.indexOf('\n', m.index)
      const lineText = text.slice(lineStart, lineEnd === -1 ? text.length : lineEnd)
      if (NAVIGATION_RE.test(lineText)) continue
      hits.push({
        file: rel,
        line: lineOf(text, m.index),
        rule,
        snippet: m[0].replace(/\s+/g, ' '),
      })
    }
  }
  return hits
}

function keyOf(hit) {
  return JSON.stringify([hit.file, hit.rule, hit.snippet])
}

function loadBaseline() {
  if (!existsSync(BASELINE_PATH)) return new Map()
  const data = JSON.parse(readFileSync(BASELINE_PATH, 'utf8'))
  const map = new Map()
  for (const entry of data.entries || []) {
    map.set(JSON.stringify([entry.file, entry.rule, entry.snippet]), Number(entry.count) || 1)
  }
  return map
}

function requireF10Binding() {
  try {
    if (!existsSync(CHARTER_PATH)) throw new Error(`charter missing: ${CHARTER_PATH}`)
    const charter = readFileSync(CHARTER_PATH, 'utf8')
    const match = charter.match(/(?:^|\n)  - id: "F10"\n([\s\S]*?)(?=\n  - id: "[^"]+"|\nacceptance_taste:)/)
    if (!match) throw new Error('forbidden.F10 block missing')
    const block = match[1]
    const field = (name) => block.match(new RegExp(`^      ${name}: "([^"]+)"`, 'm'))?.[1]
    if (field('level') !== 'hard_gate') throw new Error('F10 enforcement.level must be hard_gate')
    if (field('event_tag') !== 'F10') throw new Error('F10 enforcement.event_tag must be F10')
    if (field('script') !== SCRIPT_REL) {
      throw new Error(`F10 enforcement.script=${field('script') || '(missing)'}; actual=${SCRIPT_REL}`)
    }
    console.log(`[F10] charter binding OK — docs/persona/master-charter.yaml -> ${SCRIPT_REL}`)
  } catch (error) {
    console.error(`[F10] charter binding FAIL — ${error instanceof Error ? error.message : String(error)}`)
    process.exit(2)
  }
}

function collect() {
  const files = walk(SCAN_DIR)
  const hits = []
  for (const file of files) {
    let text
    try {
      text = readFileSync(file, 'utf8')
    } catch {
      continue
    }
    hits.push(...scanFile(file, text))
  }
  return { files, hits }
}

function writeBaseline(hits) {
  const counts = new Map()
  for (const hit of hits) {
    const key = keyOf(hit)
    counts.set(key, (counts.get(key) || 0) + 1)
  }
  const entries = [...counts.entries()]
    .map(([key, count]) => {
      const [file, rule, snippet] = JSON.parse(key)
      return { file, rule, snippet, count }
    })
    .sort((a, b) => a.file.localeCompare(b.file) || a.rule.localeCompare(b.rule) || a.snippet.localeCompare(b.snippet))
  const payload = {
    version: 1,
    note: 'Baseline of pre-existing silent catches. New occurrences fail the guard; regenerate only after fixing or consciously accepting debt.',
    generatedAt: new Date().toISOString(),
    entries,
  }
  writeFileSync(BASELINE_PATH, JSON.stringify(payload, null, 2) + '\n', 'utf8')
  console.log(`[F10][silent-failures] baseline written: ${entries.length} entries -> ${relative(ROOT, BASELINE_PATH)}`)
}

function selfTest() {
  const cases = [
    ['try { f() } catch { }', true],
    ['try { f() } catch (e) { /* 静默 */ }', true],
    ['try { f() } catch (e) { console.warn(e) }', false],
    ['try { f() } catch (e) { pushToast(String(e), { tone: "danger" }) }', false],
    ['try { f() } catch (e) { error.value = String(e) }', false],
    ['try { f() } catch (e) { throw e }', false],
    ['promise.catch(() => {})', true],
    ['promise.catch(() => undefined)', true],
    ['router.push("/x").catch(() => {})', false],
    ['try { f() } catch (e) { console.error("x", e); pushToast("failed") }', false],
  ]
  let failed = 0
  for (const [src, expectSilent] of cases) {
    const hits = scanFile('selftest.ts', src)
    const silent = hits.length > 0
    if (silent !== expectSilent) {
      failed += 1
      console.error(`[F10][silent-failures][self-test] expected silent=${expectSilent} got ${silent}: ${src}`)
    }
  }
  if (failed) {
    console.error(`[F10][silent-failures][self-test] ${failed} case(s) failed`)
    process.exit(1)
  }
  console.log(`[F10][silent-failures][self-test] ${cases.length} cases passed`)
}

const args = process.argv.slice(2)
requireF10Binding()
if (args.includes('--self-test')) {
  selfTest()
  process.exit(0)
}

if (!existsSync(SCAN_DIR)) {
  console.error(`[F10][silent-failures] scan dir missing: ${SCAN_DIR}`)
  process.exit(2)
}

const { files, hits } = collect()
const fileCount = files.length
if (args.includes('--write-baseline')) {
  writeBaseline(hits)
  process.exit(0)
}

const baseline = loadBaseline()
const seen = new Map()
const newHits = []
for (const hit of hits) {
  const key = keyOf(hit)
  const used = (seen.get(key) || 0) + 1
  seen.set(key, used)
  if (used > (baseline.get(key) || 0)) newHits.push(hit)
}

const debt = [...baseline.values()].reduce((a, b) => a + b, 0)
if (newHits.length === 0) {
  console.log(
    `[F10][silent-failures] OK — scanned ${fileCount} files; ${hits.length} existing silent catch(es) are in the baseline (${debt} recorded), 0 new.`,
  )
  process.exit(0)
}

console.error(
  `[F10][silent-failures] FAIL — scanned ${fileCount} files; ${newHits.length} NEW silent failure pattern(s) not in baseline:`,
)
for (const hit of newHits.slice(0, 50)) {
  console.error(`  [F10] ${hit.file}:${hit.line}  [${hit.rule}]  ${hit.snippet}`)
}
if (newHits.length > 50) console.error(`  ... ${newHits.length - 50} more`)
console.error('')
console.error('[F10][silent-failures] 用户触发的失败必须冒泡成 toast / 内联错误；后台任务至少 console.error/warn + 状态位。')
console.error('[F10][silent-failures] 如确属可忽略的探测，请在块内写明上报方式，或人工更新基线。')
process.exit(1)
