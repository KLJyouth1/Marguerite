import { chromium } from '@playwright/test'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

// Runtime readings for the theme differentiation contract + the pet 24px rule.
//
// The static guard (check-theme-differentiation.mjs) proves the tokens are
// declared and distinct. This script proves they SURVIVE into the browser: it
// walks the 12 value themes, stamps each one, and reads back
//   - the five axis tokens from :root
//   - the computed value on a real card (padding / radius / border alpha /
//     box-shadow / animation-duration / line-height)
//   - accent fill coverage (4→6px grid, first opaque ancestor background)
//   - pet clearance: the pet rect ∪ its bubbles vs every clickable control
//
// Usage: node scripts/audit-theme-differentiation.mjs [--base http://127.0.0.1:18795]
// Output: docs/design/ui-audit-evidence/theme-differentiation.json + stdout table.
const root = fileURLToPath(new URL('..', import.meta.url))
const contract = JSON.parse(readFileSync(join(root, 'src', 'themes', 'differentiation.json'), 'utf8'))
const THEMES = Object.keys(contract.themes)

const arg = (name, fallback) => {
  const i = process.argv.indexOf(name)
  return i >= 0 && process.argv[i + 1] ? process.argv[i + 1] : fallback
}
const BASE = arg('--base', 'http://127.0.0.1:18795')
const ROUTES = arg('--routes', '/').split(',').filter(Boolean)
const GRID = Number(arg('--grid', '6'))
const [VW, VH] = arg('--viewport', '1440x900').split('x').map(Number)
const PET_AT = arg('--pet-at', '')

const browser = await chromium.launch()
const context = await browser.newContext({ viewport: { width: VW, height: VH }, deviceScaleFactor: 1 })
const page = await context.newPage()

await page.goto(BASE, { waitUntil: 'domcontentloaded' })
await page.evaluate((petAt) => {
  localStorage.setItem('marguerite-boot-orchestra-seen', '1')
  localStorage.setItem('pet.desktopEnabled', 'true')
  if (petAt) {
    const [x, y] = petAt.split(',').map(Number)
    localStorage.setItem('pet.desktop.position', JSON.stringify({ x, y }))
  }
}, PET_AT)

const readPage = (grid) => page.evaluate((step) => {
  const rootStyle = getComputedStyle(document.documentElement)
  const token = (name) => rootStyle.getPropertyValue(name).trim()

  const pick = ['.control-stat', '.control-card', '.control-panel']
    .map((sel) => [sel, document.querySelector(sel)])
    .find(([, el]) => Boolean(el))
  const card = pick ? getComputedStyle(pick[1]) : null
  const cardSelector = pick ? pick[0] : null
  const px = (v) => (v ? Number.parseFloat(v) : null)

  // Resolve accent hues by letting the browser compute color-mix() for us.
  const probe = document.createElement('span')
  probe.style.cssText = 'position:fixed;left:-9999px;top:-9999px'
  document.body.appendChild(probe)
  const resolveColor = (expr) => {
    probe.style.color = expr
    const value = getComputedStyle(probe).color
    const m = value.match(/rgba?\(([^)]+)\)/)
    if (!m) return null
    const [r, g, b, a = '1'] = m[1].split(',').map((s) => Number.parseFloat(s))
    return { r, g, b, a }
  }
  const accent = resolveColor('var(--accent)')
  const secondary = resolveColor('var(--accent-secondary)')

  const toHsl = ({ r, g, b }) => {
    const rn = r / 255; const gn = g / 255; const bn = b / 255
    const max = Math.max(rn, gn, bn); const min = Math.min(rn, gn, bn)
    const l = (max + min) / 2
    const d = max - min
    if (d === 0) return { h: 0, s: 0, l }
    const s = d / (1 - Math.abs(2 * l - 1))
    let h
    if (max === rn) h = ((gn - bn) / d) % 6
    else if (max === gn) h = (bn - rn) / d + 2
    else h = (rn - gn) / d + 4
    return { h: (h * 60 + 360) % 360, s, l }
  }
  const hues = [accent, secondary].filter(Boolean).map(toHsl).filter((c) => c.s > 0.15)
  const hueNear = (h) => hues.some((c) => {
    const diff = Math.abs(((h - c.h + 540) % 360) - 180)
    return diff <= 22
  })
  // 底色家族排除：宣纸/暖白纸面与「赭石/珊瑚」次强调色在色相上相邻，
  // 不排除的话整张纸都会被算成强调色（ink 实测 19.49% 的假读数）。
  const grounds = ['--bg', '--bg-surface', '--bg-surface-2', '--bg-elevated', '--bg-hover', '--card', '--sidebar-bg']
    .map((n) => {
      probe.style.color = `var(${n})`
      return getComputedStyle(probe).color
    })
    .map((c) => c.match(/rgba?\(([^)]+)\)/))
    .filter(Boolean)
    .map((m) => m[1].split(',').map(Number))
  const isGround = ({ r, g, b }) => grounds.some(([gr, gg, gb]) =>
    Math.hypot(r - gr, g - gg, b - gb) < 40)
  const isAccentFill = (rgb) => {
    if (!rgb || rgb.a < 0.5) return false
    if (isGround(rgb)) return false
    const hsl = toHsl(rgb)
    return hsl.s >= 0.4 && hsl.l >= 0.08 && hsl.l <= 0.9 && hueNear(hsl.h)
  }
  probe.remove()

  let hits = 0
  let total = 0
  for (let y = 0; y < window.innerHeight; y += step) {
    for (let x = 0; x < window.innerWidth; x += step) {
      const el = document.elementFromPoint(x + 1, y + 1)
      if (!el) continue
      total += 1
      let node = el
      let bg = null
      while (node && node !== document.documentElement) {
        const cs = getComputedStyle(node)
        const c = cs.backgroundColor
        const m = c.match(/rgba?\(([^)]+)\)/)
        const alpha = m ? Number.parseFloat(m[1].split(',')[3] ?? '1') : 1
        if (m && alpha > 0.5) { bg = m[1]; break }
        node = node.parentElement
      }
      if (!bg) continue
      const [r, g, b, a = '1'] = bg.split(',').map((s) => Number.parseFloat(s))
      if (isAccentFill({ r, g, b, a })) hits += 1
    }
  }

  const pet = document.querySelector('.desktop-pet')
  const petReport = (() => {
    if (!pet) return { present: false }
    const cs = getComputedStyle(pet)
    const visible = cs.display !== 'none' && cs.visibility !== 'hidden' && Number(cs.opacity) > 0.01
    const base = pet.getBoundingClientRect()
    const bubbles = Array.from(pet.querySelectorAll('.pet-bubble'))
      .map((b) => b.getBoundingClientRect())
      .filter((r) => r.width > 0 && r.height > 0)
    const rects = [base, ...bubbles].map((r) => ({
      left: Math.round(r.left), top: Math.round(r.top),
      right: Math.round(r.right), bottom: Math.round(r.bottom),
    }))
    const sel = 'button,a[href],input,select,textarea,summary,[role="button"],[role="link"],[role="menuitem"],[role="tab"],[role="switch"],[role="checkbox"],[role="radio"],[role="option"],[contenteditable="true"]'
    const gap = (a, b) => Math.max(b.left - a.right, a.left - b.right, b.top - a.bottom, a.top - b.bottom)
    let minGap = Infinity
    const violations = []
    const nearest = []
    for (const el of Array.from(document.querySelectorAll(sel))) {
      if (el.closest('.desktop-pet')) continue
      const r = el.getBoundingClientRect()
      if (r.width <= 0 || r.height <= 0) continue
      if (r.bottom <= 0 || r.right <= 0 || r.top >= window.innerHeight || r.left >= window.innerWidth) continue
      for (const p of rects) {
        const g = Math.round(gap(p, r))
        if (g < minGap) minGap = g
        if (g < 24) {
          violations.push({
            tag: el.tagName.toLowerCase(),
            text: (el.textContent ?? '').trim().slice(0, 28),
            gap: g,
          })
        }
      }
      const g = Math.min(...rects.map((p) => Math.round(gap(p, r))))
      nearest.push({ tag: el.tagName.toLowerCase(), text: (el.textContent ?? '').trim().slice(0, 24), gap: g })
    }
    nearest.sort((a, b) => a.gap - b.gap)
    if (!visible) {
      return {
        present: true,
        visible: false,
        parked: pet.classList.contains('is-parked'),
        bubbles: bubbles.length,
        nearest: nearest.slice(0, 3),
      }
    }
    return {
      present: true,
      visible: true,
      bubbles: bubbles.length,
      minGap: Number.isFinite(minGap) ? minGap : null,
      violations: violations.slice(0, 6),
      violationCount: violations.length,
    }
  })()

  return {
    theme: document.documentElement.getAttribute('data-theme'),
    tokens: {
      radius: ['--radius-control', '--radius-card', '--radius-panel', '--radius-modal'].map(token),
      density: ['--density-pad', '--density-gap', '--density-row', '--density-lh'].map(token),
      edge: [token('--edge-card-border'), token('--edge-card-shadow')],
      motion: ['--dur-fast', '--dur-base', '--dur-enter', '--ease-standard'].map(token),
      accentMax: token('--accent-area-max'),
    },
    card: card ? {
      present: true,
      selector: cardSelector,
      paddingTop: px(card.paddingTop),
      radius: px(card.borderTopLeftRadius),
      borderColor: card.borderTopColor,
      borderAlpha: (() => {
        const m = card.borderTopColor.match(/rgba?\(([^)]+)\)/)
        return m ? Number.parseFloat(m[1].split(',')[3] ?? '1') : null
      })(),
      shadow: card.boxShadow,
      animationDuration: card.animationDuration,
      lineHeight: px(card.lineHeight),
      fontSize: px(card.fontSize),
    } : { present: false },
    accentShare: total ? Number(((hits / total) * 100).toFixed(2)) : null,
    samples: total,
    pet: petReport,
  }
}, GRID)

const results = []
const only = arg('--only', '')
const themeList = only ? only.split(',').map((s) => s.trim()).filter(Boolean) : THEMES
for (const theme of themeList) {
  for (const route of ROUTES) {
    await page.evaluate((id) => localStorage.setItem('marguerite-theme', id), theme)
    await page.goto(BASE + route, { waitUntil: 'domcontentloaded' })
    await page.waitForFunction((id) => document.documentElement.getAttribute('data-theme') === id, theme, { timeout: 15000 })
      .catch(() => {})
    await page.waitForTimeout(2200)
    const data = await readPage(GRID)
    results.push({ route, ...data })
  }
}

await browser.close()

const evidenceDir = join(root, '..', 'docs', 'design', 'ui-audit-evidence')
mkdirSync(evidenceDir, { recursive: true })
const out = join(evidenceDir, 'theme-differentiation.json')
writeFileSync(out, JSON.stringify({ base: BASE, grid: GRID, results }, null, 2))

const pad = (v, n) => String(v).padEnd(n)
console.log(`base=${BASE} grid=${GRID}px`)
console.log(`${pad('theme', 17)}${pad('radius', 12)}${pad('pad', 5)}${pad('lh', 6)}${pad('borderA', 8)}${pad('shadow', 8)}${pad('anim', 8)}${pad('accent%', 9)}cap  pet`)
for (const r of results) {
  const card = r.card.present ? r.card : null
  const shadow = card ? (card.shadow === 'none' ? 'none' : 'yes') : '—'
  const pet = r.pet.present
    ? (r.pet.visible
      ? `visible gap=${r.pet.minGap}${r.pet.violationCount ? ` VIOL=${r.pet.violationCount}` : ''}`
      : `hidden${r.pet.parked ? ' parked' : ''}${r.pet.nearest?.[0] ? ` near=${r.pet.nearest[0].gap}px` : ''}`)
    : 'absent'
  console.log(
    pad(`${r.theme}${r.route === '/' ? '' : ` ${r.route}`}`, 17)
    + pad(card ? `${card.radius}px` : '—', 12)
    + pad(card ? card.paddingTop : '—', 5)
    + pad(card ? card.lineHeight : '—', 6)
    + pad(card ? card.borderAlpha : '—', 8)
    + pad(shadow, 8)
    + pad(card ? card.animationDuration : '—', 8)
    + pad(r.accentShare ?? '—', 9)
    + pad(r.tokens.accentMax, 4)
    + pet,
  )
}
console.log(`\nwrote ${out}`)

const violations = results.flatMap((r) => (r.pet.violations ?? []).map((v) => ({ theme: r.theme, route: r.route, ...v })))
if (violations.length > 0) {
  console.error(`\nPet 24px rule violations: ${violations.length}`)
  for (const v of violations) console.error(`  ${v.theme}${v.route}: <${v.tag}> "${v.text}" gap=${v.gap}px`)
  process.exitCode = 2
}
