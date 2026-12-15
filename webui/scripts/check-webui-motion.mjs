import { readFileSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { walkFiles } from './lib/fs-walk.mjs'
import { parseTokenDefinitions } from './lib/css-utils.mjs'

// Every control-UI surface must move with the shared motion vocabulary defined in
// src/assets/foundation.css: durations --dur-fast/base/enter/slow/pulse and easings
// --ease-standard/out/in/spring. Raw millisecond/second literals and the bare
// `ease`/`ease-in`/`ease-out`/`ease-in-out` keywords inside transition/animation
// declarations are violations — route them through the tokens so timing and feel
// stay consistent (and so "exits one tier faster" can be enforced in one place).
//
// Allowed: var(--token), cubic-bezier(...)/steps(...) custom curves, `linear`
// and `infinite` continuous loops (spinners/pulses keep their own cadence), the
// zero value (0s/0ms), and the token definitions in base.css. Any genuinely
// intentional one-off can opt out with a trailing `/* motion-allow: why */`.
//
// Since Task 1.4 the vocabulary itself is registered in
// brand/spec/motion-tokens.json (durations / easings / 位移幅度 / 缩放幅度 /
// 角色别名 / 层级). This guard therefore also asserts the registry ↔ token layer
// contract, so a new motion token cannot appear without being registered and a
// registered token cannot silently drift or disappear.
const root = fileURLToPath(new URL('..', import.meta.url))
const srcDir = join(root, 'src')
const repoRoot = fileURLToPath(new URL('../../', import.meta.url))
const REGISTRY_REL = 'brand/spec/motion-tokens.json'
// `--dur-*` / `--ease-*` / `--motion-*` are the motion namespace. Anything else
// (`--transition`, `--doll-breathe`, …) is a back-compat alias or a component
// local variable and is deliberately outside the namespace scan.
const MOTION_PREFIX = /^--(?:dur|ease|motion)-/

const customProp = /^\s*--[\w-]+\s*:/
const easingKeyword = /\b(?:ease-in-out|ease-in|ease-out|ease)\b/
// A time value; we exclude the literal zero (0s / 0ms / 0.0s) separately.
const durationLiteral = /\b\d*\.?\d+m?s\b/g
const isZero = (v) => /^0(?:\.0+)?m?s$/.test(v)

const files = walkFiles(srcDir, /\.(vue|css)$/)
const failures = []

// ── Registry contract (Task 1.4) ────────────────────────────────────────────
// Fail-closed: an unreadable registry must turn the contract RED, never quietly
// disable it (the same discipline check-webui-colors.mjs uses for its registry).
const registryFailures = []
const registered = new Map() // token name -> { group, definedIn, value|null }
let tokenLayerRel = ''
try {
  const registry = JSON.parse(readFileSync(join(repoRoot, REGISTRY_REL), 'utf8'))
  const groups = registry?.groups
  if (!groups || typeof groups !== 'object' || Object.keys(groups).length === 0) {
    throw new Error('registry has no `groups`')
  }
  tokenLayerRel = String(registry.authority?.tokenLayer ?? '')
  if (!tokenLayerRel) throw new Error('registry has no `authority.tokenLayer`')
  for (const [groupName, group] of Object.entries(groups)) {
    if (!group || typeof group !== 'object' || !Array.isArray(group.entries) || group.entries.length === 0) {
      registryFailures.push(`${REGISTRY_REL}: group ${groupName} must be an object with a non-empty entries array`)
      continue
    }
    for (const field of ['source', 'purpose']) {
      if (!String(group[field] ?? '').trim()) {
        registryFailures.push(`${REGISTRY_REL}: group ${groupName} has no \`${field}\``)
      }
    }
    const definedIn = String(group.definedIn ?? tokenLayerRel)
    for (const entry of group.entries) {
      const token = String(entry?.token ?? '')
      if (!token.startsWith('--')) {
        registryFailures.push(`${REGISTRY_REL}: group ${groupName} has an entry without a --token name`)
        continue
      }
      if (registered.has(token)) {
        registryFailures.push(`${REGISTRY_REL}: ${token} is registered twice`)
        continue
      }
      // `layer` owns its values in layers.css — only the name is registered there,
      // so a second copy of the z-index numbers can never appear in this registry.
      registered.set(token, {
        group: groupName,
        definedIn,
        value: entry?.css === undefined ? null : String(entry.css),
      })
    }
  }
} catch (err) {
  registryFailures.push(
    `cannot read ${REGISTRY_REL} (${err.message}) — a missing motion registry must never silently switch the token contract off`,
  )
}

if (registered.size > 0) {
  // 1. Every registered token must exist in the file that owns it, and (when a
  //    value is registered) match it character for character modulo whitespace.
  const byFile = new Map()
  for (const [token, meta] of registered) {
    if (!byFile.has(meta.definedIn)) byFile.set(meta.definedIn, [])
    byFile.get(meta.definedIn).push([token, meta])
  }
  for (const [rel, tokens] of byFile) {
    let text
    try {
      text = readFileSync(join(repoRoot, rel), 'utf8')
    } catch (err) {
      registryFailures.push(`${rel}: registered token file is unreadable (${err.message})`)
      continue
    }
    const declared = parseTokenDefinitions(text)
    for (const [token, meta] of tokens) {
      const bare = token.slice(2)
      if (!declared.has(bare)) {
        registryFailures.push(`${rel}: registered token ${token} is not defined there`)
        continue
      }
      if (meta.value !== null) {
        const actual = declared.get(bare).replace(/\s+/g, '')
        const expected = meta.value.replace(/\s+/g, '')
        if (actual !== expected) {
          registryFailures.push(
            `${rel}: ${token} is ${declared.get(bare)} but ${REGISTRY_REL} says ${meta.value}`,
          )
        }
      }
    }
  }

  // 2. No surface may define an unregistered motion token — that is a second
  //    motion vocabulary. Theme overrides of registered names stay allowed
  //    (they are the existing theme differentiation axis).
  for (const file of files) {
    const rel = relative(root, file).replace(/\\/g, '/')
    const text = readFileSync(file, 'utf8')
    const source = file.endsWith('.vue')
      ? [...text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => m[1]).join('\n')
      : text
    for (const bare of parseTokenDefinitions(source).keys()) {
      const token = `--${bare}`
      if (!MOTION_PREFIX.test(token)) continue
      if (!registered.has(token)) {
        registryFailures.push(
          `${rel}: ${token} is not registered in ${REGISTRY_REL} — a second motion vocabulary is not allowed`,
        )
      }
    }
  }
}

// In .vue files only <style> blocks carry CSS; script/template lines (timer
// durations, "1s tick" comments) must not be scanned as motion.
function styleLineSet(text, isVue) {
  if (!isVue) return null
  const inStyle = new Set()
  let active = false
  text.split('\n').forEach((line, i) => {
    if (!active && /<style[\s>]/.test(line)) { active = true; return }
    if (active && /<\/style>/.test(line)) { active = false; return }
    if (active) inStyle.add(i)
  })
  return inStyle
}

for (const file of files) {
  const rel = relative(root, file).replace(/\\/g, '/')
  const text = readFileSync(file, 'utf8')
  const lines = text.split('\n')
  const styleLines = styleLineSet(text, file.endsWith('.vue'))
  let inBlockComment = false
  lines.forEach((line, index) => {
    if (styleLines && !styleLines.has(index)) return
    // Explicit, reviewed opt-out (e.g. a spinner whose cadence is intentional).
    if (/motion-allow/.test(line)) return
    let code = line
    if (inBlockComment) {
      const end = code.indexOf('*/')
      if (end === -1) return
      code = code.slice(end + 2)
      inBlockComment = false
    }
    code = code.replace(/\/\*.*?\*\//g, '')
    const open = code.indexOf('/*')
    if (open !== -1) {
      inBlockComment = true
      code = code.slice(0, open)
    }
    // Token definitions are the source of the vocabulary — allowed to hold raw
    // values and bare curves.
    if (customProp.test(code)) return
    // Stagger delays are layout math (per-item offsets), not the motion-quality
    // vocabulary — `animation-delay`/`transition-delay` are out of scope.
    if (/(?:animation|transition)-delay\s*:/.test(code)) return
    // Strip the allowed forms so only raw literals can remain to be flagged.
    code = code
      .replace(/var\([^()]*\)/g, '')
      .replace(/cubic-bezier\([^()]*\)/g, '')
      .replace(/steps\([^()]*\)/g, '')
    // Continuous loops keep their own **curve** (a symmetric `ease-in-out` breathe
    // or a `linear` spinner is intentional and 46 such lines exist), but their
    // **period** is still a token: 2026-12-14 实测循环行上的裸时长为 0，所以这条
    // 收紧不改任何现有像素，只堵住「写个 infinite 就整行免检」这个洞。
    const isLoop = /\b(?:infinite|linear)\b/.test(code)

    const durations = [...code.matchAll(durationLiteral)]
      .map((m) => m[0])
      .filter((v) => !isZero(v))
    if (durations.length > 0) {
      failures.push(
        `${rel}:${index + 1}: raw duration ${durations.join(', ')}; use var(--dur-fast|base|enter|slow|pulse). ${line.trim()}`,
      )
    }
    if (!isLoop && easingKeyword.test(code)) {
      failures.push(
        `${rel}:${index + 1}: bare easing keyword; use var(--ease-standard|out|in|spring). ${line.trim()}`,
      )
    }
  })
}

if (registryFailures.length > 0) {
  console.error(
    `Motion registry contract violations (${REGISTRY_REL}):\n` + registryFailures.join('\n'),
  )
}
if (failures.length > 0) {
  console.error(
    `WebUI motion guard: ${failures.length} raw motion literal(s) — route through base.css motion tokens:\n` +
      failures.join('\n'),
  )
}
if (registryFailures.length > 0 || failures.length > 0) process.exit(1)

console.log(
  `WebUI motion guard passed (${registered.size} registered motion token(s) reconciled).`,
)
