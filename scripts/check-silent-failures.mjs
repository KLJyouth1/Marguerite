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
// 不拦，新增一处就红；**修好一处但基线没同步收紧也红**（棘轮只许往回走）。
// 这样既不会因为一次性清理 200 处旧债而让门禁恒红，也不会让新代码继续制造「点了没反应」，
// 更不会出现「修了一处、基线仍记 405 条」这种在门禁眼里完全合规的「半修」。
//
// 用法：
//   node scripts/check-silent-failures.mjs                 # 按基线检查（CI/本地）
//   node scripts/check-silent-failures.mjs --write-baseline # 收紧基线（只许减少，不许新增条目/计数）
//   node scripts/check-silent-failures.mjs --tighten        # 只收紧已修好的条目（有无关新债时也能用）
//   node scripts/check-silent-failures.mjs --self-test      # 自测检测器
//
// `--write-baseline` 与 `--tighten` 的区别：前者在「存在新增/增长」时整体拒绝（不允许一条
// 命令把红刷绿）；后者只把「已修好」的条目不写回，新增/增长的条目保持原样（仍判红）。
// 前者用于「债务只减不增」的干净收敛，后者用于「别人的新债还挂着、我这边确实修好了」。
//
// 退出码：0 = 无新增且基线已收紧；1 = 有新增 / 有已修复但基线未收紧；2 = 脚本/参数错误。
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
  const readErrors = []
  for (const file of files) {
    let text
    try {
      text = readFileSync(file, 'utf8')
    } catch (error) {
      readErrors.push({ file, error })
      continue
    }
    hits.push(...scanFile(file, text))
  }
  return { files, hits, readErrors }
}

function persist(counts, note) {
  const entries = [...counts.entries()]
    .map(([key, count]) => {
      const [file, rule, snippet] = JSON.parse(key)
      return { file, rule, snippet, count }
    })
    .sort((a, b) => a.file.localeCompare(b.file) || a.rule.localeCompare(b.rule) || a.snippet.localeCompare(b.snippet))
  const payload = {
    version: 1,
    note,
    generatedAt: new Date().toISOString(),
    entries,
  }
  writeFileSync(BASELINE_PATH, JSON.stringify(payload, null, 2) + '\n', 'utf8')
  const total = entries.reduce((sum, entry) => sum + entry.count, 0)
  console.log(`[F10][silent-failures] baseline tightened: ${entries.length} entries / ${total} hits -> ${relative(ROOT, BASELINE_PATH)}`)
}

function countHits(hits) {
  const counts = new Map()
  for (const hit of hits) {
    const key = keyOf(hit)
    counts.set(key, (counts.get(key) || 0) + 1)
  }
  return counts
}

function writeBaseline(hits) {
  const counts = countHits(hits)
  // 只许减少：基线条目可以消失、计数可以变小，但不允许新增条目或把计数调大。
  // 真需要接受新债时，必须人工改 JSON 并在评审里解释 —— 不能靠一条命令把红刷成绿。
  if (existsSync(BASELINE_PATH)) {
    const previous = loadBaseline()
    const grown = []
    for (const [key, count] of counts.entries()) {
      const before = previous.get(key) || 0
      if (count > before) grown.push({ key: JSON.parse(key), before, after: count })
    }
    if (grown.length > 0) {
      console.error(
        `[F10][silent-failures] REFUSE — --write-baseline 只允许收紧，检测到 ${grown.length} 条新增/增长：`,
      )
      for (const { key, before, after } of grown.slice(0, 30)) {
        console.error(`  [F10] ${key[0]}:${key[1]}  ${before} -> ${after}  ${key[2]}`)
      }
      if (grown.length > 30) console.error(`  ... ${grown.length - 30} more`)
      console.error('[F10][silent-failures] 新债请人工处理：修掉，或人工改基线并在评审里写明理由。')
      console.error('[F10][silent-failures] 只想收紧已修好的条目（不动新债）→ 用 --tighten。')
      process.exit(1)
    }
  }
  persist(
    counts,
    'Baseline of pre-existing silent catches. Only shrinks: fix a hit and re-run --write-baseline to tighten. New occurrences fail the guard.',
  )
}

/**
 * 只收紧已修好的条目：逐 key 取 min(基线, 现实)，新增/增长的 key 原样保留（继续判红）。
 * 存在的意义：别人的新债还挂着时，`--write-baseline` 会整体拒绝，导致「我确实修好了」
 * 也无法收紧棘轮 —— 那样 C 项就退化成永远收紧不了。--tighten 把两件事解耦：
 * 能收紧的收紧，收不紧的保持红。
 */
function tightenBaseline(hits) {
  const counts = countHits(hits)
  const previous = loadBaseline()
  const next = new Map(previous)
  let tightened = 0
  let dropped = 0
  for (const [key, before] of previous.entries()) {
    const now = counts.get(key) || 0
    if (now < before) {
      tightened += 1
      if (now === 0) {
        next.delete(key)
        dropped += 1
      } else {
        next.set(key, now)
      }
    }
  }
  const stillOver = [...counts.entries()].filter(([key, now]) => now > (previous.get(key) || 0)).length
  persist(
    next,
    'Baseline of pre-existing silent catches. Only shrinks: fixed hits are tightened away; new occurrences fail the guard.',
  )
  console.log(
    `[F10][silent-failures] --tighten: ${tightened} key(s) tightened (${dropped} fully fixed and removed)`,
  )
  if (stillOver > 0) {
    console.error(
      `[F10][silent-failures] 仍有 ${stillOver} 个 key 高于基线（新增/增长），未写入基线 —— 该门禁仍会判红。`,
    )
    process.exit(1)
  }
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
  console.log('SCANNED=0')
  process.exit(2)
}

const { files, hits, readErrors } = collect()
const fileCount = files.length
console.log(`SCANNED=${fileCount}`)
if (fileCount === 0) {
  console.error('[FAIL] 扫描面为 0：webui/src 下没有枚举到任何前端文件')
  process.exit(1)
}
if (readErrors.length > 0) {
  console.error(`[F10][silent-failures] ERROR — ${readErrors.length} file(s) could not be read; refusing to treat unscanned files as verified:`)
  for (const { file, error } of readErrors) {
    console.error(`  ${file}: ${error instanceof Error ? error.message : String(error)}`)
  }
  process.exit(2)
}
if (args.includes('--write-baseline')) {
  writeBaseline(hits)
  process.exit(0)
}
if (args.includes('--tighten')) {
  tightenBaseline(hits)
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

// 棘轮的反方向：基线记了 N 条、现在只剩 M 条（M < N）说明确实修了，但基线没同步收紧。
// 不收紧就等于允许「只修一处、剩 404 条继续留在基线」——那半修在门禁眼里完全合规，
// 所以这里也判红，要求跑 --write-baseline（只允许减少）。
const loosened = []
for (const [key, recorded] of baseline.entries()) {
  const now = seen.get(key) || 0
  if (now < recorded) loosened.push({ key: JSON.parse(key), recorded, now })
}

if (newHits.length === 0 && loosened.length === 0) {
  console.log(
    `[F10][silent-failures] OK — scanned ${fileCount} files; ${hits.length} existing silent catch(es) are in the baseline (${debt} recorded), 0 new, 0 already-fixed.`,
  )
  process.exit(0)
}

if (newHits.length > 0) {
  console.error(
    `[F10][silent-failures] FAIL — scanned ${fileCount} files; ${newHits.length} NEW silent failure pattern(s) not in baseline:`,
  )
  for (const hit of newHits.slice(0, 50)) {
    console.error(`  [F10] ${hit.file}:${hit.line}  [${hit.rule}]  ${hit.snippet}`)
  }
  if (newHits.length > 50) console.error(`  ... ${newHits.length - 50} more`)
  console.error('')
}

if (loosened.length > 0) {
  const fixed = loosened.reduce((a, b) => a + (b.recorded - b.now), 0)
  console.error(
    `[F10][silent-failures] FAIL — ${loosened.length} baseline entr(ies) are looser than reality (${fixed} hit(s) already fixed but the ratchet was not tightened):`,
  )
  for (const { key, recorded, now } of loosened.slice(0, 30)) {
    console.error(`  [F10] ${key[0]}:${key[1]}  baseline ${recorded} -> now ${now}  ${key[2]}`)
  }
  if (loosened.length > 30) console.error(`  ... ${loosened.length - 30} more`)
  console.error('[F10][silent-failures] 跑 `node scripts/check-silent-failures.mjs --tighten` 收紧基线（只允许减少；有新债挂着时也能用）。')
  console.error('')
}

console.error('[F10][silent-failures] 用户触发的失败必须冒泡成 toast / 内联错误；后台任务至少 console.error/warn + 状态位。')
console.error('[F10][silent-failures] 如确属可忽略的探测，请在块内写明上报方式，或人工更新基线。')
process.exit(1)
