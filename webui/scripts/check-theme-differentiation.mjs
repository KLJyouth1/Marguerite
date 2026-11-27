import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parseTokenDefinitions } from './lib/css-utils.mjs'

// Theme differentiation contract (2026-11-12).
//
// The complaint this guard exists for: "各种主题的样式我没看见什么变化" — with
// twelve themes sharing one geometry, changing the palette alone reads as no
// change at all. differentiation.json is the single value table; every value
// theme must declare those axes in its tokens.css and match it exactly, so the
// difference is a contract, not a taste.
//
// What is checked (all five axes, per theme):
//   1. radius   — --radius-control/card/panel/modal equal the table's rung
//   2. density  — --density-pad/gap/row/lh equal one of the five tiers
//   3. edge     — --edge-card-border/--edge-card-shadow match line|shadow|flat
//   4. motion   — --dur-fast/base/enter + --ease-standard equal a preset
//   5. accent   — --accent-area-max equals the table's cap
// Plus coverage (no value theme may silently skip the contract) and spread
// (the table must actually differentiate: enough distinct rungs per axis, and
// no two themes identical across all five).
const root = fileURLToPath(new URL('..', import.meta.url))
const themesDir = join(root, 'src', 'themes')

const contract = JSON.parse(readFileSync(join(themesDir, 'differentiation.json'), 'utf8'))
const foundation = parseTokenDefinitions(readFileSync(join(root, 'src', 'assets', 'foundation.css'), 'utf8'))

const failures = []
const rows = []

const norm = (v) => String(v).replace(/\s+/g, '').toLowerCase()

/** Resolve var(--radius-*) chains against foundation's ladder (terminal uses
 *  `var(--radius-none)` rather than the literal 0). */
function resolveValue(raw, defs, seen = new Set()) {
  if (raw == null) return null
  const value = String(raw).trim()
  const m = value.match(/^var\(\s*--([\w-]+)\s*\)$/)
  if (!m) return value
  const name = m[1]
  if (seen.has(name)) return value
  seen.add(name)
  const next = defs.get(name) ?? foundation.get(name)
  return next == null ? value : resolveValue(next, defs, seen)
}

function num(raw, defs) {
  const value = resolveValue(raw, defs)
  if (value == null) return null
  const m = String(value).match(/-?\d*\.?\d+/)
  return m ? Number(m[0]) : null
}

const themeDirs = readdirSync(themesDir, { withFileTypes: true })
  .filter((e) => e.isDirectory() && existsSync(join(themesDir, e.name, 'tokens.css')))
  .map((e) => e.name)
  .sort()

const tableIds = Object.keys(contract.themes).sort()
for (const id of themeDirs) {
  if (!tableIds.includes(id)) {
    failures.push(
      `theme "${id}" has a tokens.css but is missing from src/themes/differentiation.json — every value theme must declare its five differentiation axes`,
    )
  }
}
for (const id of tableIds) {
  if (!themeDirs.includes(id)) {
    failures.push(`differentiation.json lists "${id}" but src/themes/${id}/tokens.css does not exist`)
  }
}

for (const id of tableIds) {
  const file = join(themesDir, id, 'tokens.css')
  if (!existsSync(file)) continue
  const rel = relative(root, file).replace(/\\/g, '/')
  const defs = parseTokenDefinitions(readFileSync(file, 'utf8'))
  const spec = contract.themes[id]
  const missing = (name) => {
    failures.push(`${rel}: missing theme-differentiation token --${name} (see differentiation.json → ${id})`)
  }

  // 1. Radius rung
  const radiusTokens = ['radius-control', 'radius-card', 'radius-panel', 'radius-modal']
  const radius = radiusTokens.map((name) => {
    if (defs.get(name) == null) { missing(name); return null }
    return num(defs.get(name), defs)
  })
  radius.forEach((value, i) => {
    if (value != null && value !== spec.radius[i]) {
      failures.push(
        `${rel}: --${radiusTokens[i]} is ${value}px but differentiation.json says ${spec.radius[i]}px (theme "${id}")`,
      )
    }
  })

  // 2. Density tier — all four tokens must match one tier exactly
  const tier = contract.axes.density.tiers[spec.density]
  if (!tier) {
    failures.push(`differentiation.json: theme "${id}" names unknown density tier "${spec.density}"`)
  } else {
    const densityTokens = ['density-pad', 'density-gap', 'density-row', 'density-lh']
    densityTokens.forEach((name, i) => {
      if (defs.get(name) == null) { missing(name); return }
      const value = num(defs.get(name), defs)
      if (value != null && Math.abs(value - tier[i]) > 1e-6) {
        failures.push(
          `${rel}: --${name} is ${value} but density tier "${spec.density}" says ${tier[i]}`,
        )
      }
    })
  }

  // 3. Edge strategy
  const edgeBorder = defs.get('edge-card-border')
  const edgeShadow = defs.get('edge-card-shadow')
  if (edgeBorder == null) missing('edge-card-border')
  if (edgeShadow == null) missing('edge-card-shadow')
  if (edgeBorder != null && edgeShadow != null) {
    const expected = {
      line: { border: 'var(--border)', shadow: 'none' },
      shadow: { border: 'transparent', shadow: 'var(--elev-1)' },
      flat: { border: 'transparent', shadow: 'none' },
    }[spec.edge]
    if (!expected) {
      failures.push(`differentiation.json: theme "${id}" names unknown edge strategy "${spec.edge}"`)
    } else if (norm(edgeBorder) !== norm(expected.border) || norm(edgeShadow) !== norm(expected.shadow)) {
      failures.push(
        `${rel}: edge strategy "${spec.edge}" needs --edge-card-border:${expected.border} / --edge-card-shadow:${expected.shadow}, got ${edgeBorder} / ${edgeShadow}`,
      )
    }
  }

  // 4. Motion preset
  const preset = contract.axes.motion.presets[spec.motion]
  if (!preset) {
    failures.push(`differentiation.json: theme "${id}" names unknown motion preset "${spec.motion}"`)
  } else {
    const motionTokens = ['dur-fast', 'dur-base', 'dur-enter']
    motionTokens.forEach((name, i) => {
      if (defs.get(name) == null) { missing(name); return }
      const value = num(defs.get(name), defs)
      if (value != null && value !== preset[i]) {
        failures.push(`${rel}: --${name} is ${value}ms but motion preset "${spec.motion}" says ${preset[i]}ms`)
      }
    })
    const ease = defs.get('ease-standard')
    if (ease == null) missing('ease-standard')
    else if (norm(ease) !== norm(preset[3])) {
      failures.push(`${rel}: --ease-standard is "${ease}" but motion preset "${spec.motion}" says "${preset[3]}"`)
    }
  }

  // 5. Accent-area cap
  const cap = defs.get('accent-area-max')
  if (cap == null) missing('accent-area-max')
  else if (Number(cap) !== spec['accent-area-max']) {
    failures.push(
      `${rel}: --accent-area-max is ${cap} but differentiation.json says ${spec['accent-area-max']}`,
    )
  }

  rows.push({
    id,
    radius: radius.join('/'),
    density: spec.density,
    edge: spec.edge,
    motion: spec.motion,
    cap: spec['accent-area-max'],
  })
}

// Spread: the table must actually differentiate, not just be well-formed.
const uniq = (key) => new Set(rows.map((r) => r[key])).size
const signatures = new Set(rows.map((r) => [r.radius, r.density, r.edge, r.motion].join('|')))
const caps = rows.map((r) => r.cap)

if (rows.length > 0) {
  if (uniq('radius') < 6) failures.push(`only ${uniq('radius')} distinct radius rungs — need ≥ 6 across the value themes`)
  if (uniq('density') < 4) failures.push(`only ${uniq('density')} density tiers used — need ≥ 4`)
  if (uniq('edge') < 2) failures.push(`only ${uniq('edge')} edge strategies used — need ≥ 2`)
  if (uniq('motion') < 4) failures.push(`only ${uniq('motion')} motion presets used — need ≥ 4`)
  if (Math.max(...caps) - Math.min(...caps) < 3) failures.push('accent-area caps differ by < 3 points — the cap is not a real distinguishing axis')
  if (signatures.size !== rows.length) {
    const seen = new Map()
    for (const r of rows) {
      const sig = [r.radius, r.density, r.edge, r.motion].join('|')
      if (seen.has(sig)) failures.push(`themes "${seen.get(sig)}" and "${r.id}" have an identical differentiation signature (${sig})`)
      else seen.set(sig, r.id)
    }
  }
}

// 消费侧：令牌"声明了但没人用"等于隐形开关。密度轴 2026-11-15 之前四枚令牌
// 里只有 --density-row 有一个消费者，主题换档时页面不动 —— 静态守卫只校验取值，
// 所以当时也没红。这里补一条：四枚令牌必须各自在共享样式层（src/assets、
// src/styles）里至少被 var() 读一次；只允许出现在主题 tokens.css 里不算数。
const consumerDirs = ['assets', 'styles'].map((d) => join(root, 'src', d))
const consumerSources = []
const walk = (dir) => {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name)
    if (entry.isDirectory()) walk(full)
    else if (entry.name.endsWith('.css')) consumerSources.push(readFileSync(full, 'utf8'))
  }
}
consumerDirs.filter(existsSync).forEach(walk)
const consumerText = consumerSources.join('\n')
for (const name of contract.axes.density.tokens) {
  const uses = consumerText.match(new RegExp(`var\\(\\s*${name}\\s*\\)`, 'g')) ?? []
  if (uses.length === 0) {
    failures.push(`${name} is declared by every theme but never consumed by a shared stylesheet (src/assets, src/styles) — 隐形开关`)
  }
}

if (failures.length) {
  console.error('Theme differentiation check failed:\n' + failures.join('\n'))
  process.exit(1)
}

const pad = (v, n) => String(v).padEnd(n)
console.log(`Theme differentiation check passed (${rows.length} themes, ${signatures.size} distinct signatures).`)
console.log('')
console.log(`${pad('theme', 18)}${pad('radius c/card/panel/modal', 28)}${pad('density', 14)}${pad('edge', 8)}${pad('motion', 9)}accent-max`)
for (const r of rows) {
  console.log(`${pad(r.id, 18)}${pad(r.radius, 28)}${pad(r.density, 14)}${pad(r.edge, 8)}${pad(r.motion, 9)}${r.cap}%`)
}
