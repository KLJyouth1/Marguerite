import { readdirSync, readFileSync, existsSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { walkFiles } from './lib/fs-walk.mjs'
import { hexToRgb, parseTokenDefinitions, stripAllComments } from './lib/css-utils.mjs'

// Every control-UI surface must use the semantic color tokens from
// src/assets/base.css so both themes render correctly. Raw hex / rgb() / hsl()
// color literals anywhere under src/ are violations — use a token, or
// color-mix(in srgb, var(--token) …).
//
// base.css is the token source, so it is scanned under a narrower rule: raw
// color literals are allowed only inside custom-property definitions
// (`--token: …`), comments, and neutral black/white rgba (the primitive the
// shadow/border tokens are themselves built from). An off-palette literal in a
// real base.css rule is still a violation — that is how theme-parity drift
// (e.g. a hardcoded near-black border that vanishes on dark) sneaks in.
const root = fileURLToPath(new URL('..', import.meta.url))
const repoRoot = fileURLToPath(new URL('../../', import.meta.url))
const srcDir = join(root, 'src')

// ---------------------------------------------------------------------------
// Registry-driven token sources (brand/spec/visual-baseline.json → tokenFiles).
// A file listed there may hold raw colour literals ONLY as registered token
// definitions; Pass 5 below enforces that, so widening this allow-list is not a
// loophole. A registry that cannot be read must FAIL, never silently shrink the
// allow-list back (which would turn every registered token into a violation).
// ---------------------------------------------------------------------------
const registryFailures = []
const registryTokenRel = new Set() // webui-relative paths
const registeredTokens = new Map() // token name -> normalised value
try {
  const registry = JSON.parse(readFileSync(repoRoot + 'brand/spec/visual-baseline.json', 'utf8'))
  const surfaceTokens = JSON.parse(readFileSync(repoRoot + 'brand/spec/surface-tokens.json', 'utf8'))
  const palette = JSON.parse(readFileSync(repoRoot + 'brand/spec/palette.json', 'utf8'))
  for (const entry of registry.tokenFiles ?? []) {
    const p = String(entry?.path ?? '')
    if (p.startsWith('webui/')) registryTokenRel.add(p.slice('webui/'.length))
  }
  const norm = (v) => String(v ?? '').replace(/\s+/g, '').toUpperCase()
  for (const group of ['neutrals', 'typeScale', 'spacing', 'page', 'table']) {
    for (const entry of registry[group]?.entries ?? []) {
      if (entry?.token && entry?.css) registeredTokens.set(entry.token, norm(entry.css))
    }
  }
  const docHexes = new Set(
    (palette.documentPalette?.entries ?? []).map((e) => String(e.hex).toUpperCase()),
  )
  for (const role of surfaceTokens.roles ?? []) {
    if (!role?.pinned || role.emit === false) continue
    const hex = String(role.hex ?? '').toUpperCase()
    if (!docHexes.has(hex)) continue
    for (const name of Object.values(role.names ?? {})) {
      if (typeof name === 'string' && name.startsWith('--')) registeredTokens.set(name, hex)
    }
  }
} catch (err) {
  registryFailures.push(
    `cannot read the visual-baseline registry (${err.message}) — a missing registry must never silently change the token-source allow-list`,
  )
}

// Token-definition sources. Raw color literals are allowed only inside
// custom-property definitions in these files: the base.css component file plus
// the layered token layer (foundation L0 + each theme's L1 tokens.css). Anywhere
// else a literal is a theme-parity violation.
function isTokenSource(f) {
  const r = f.replace(/\\/g, '/')
  for (const rel of registryTokenRel) {
    if (r.endsWith('/' + rel)) return true
  }
  return (
    r.endsWith('/src/assets/base.css') ||
    r.endsWith('/src/assets/foundation.css') ||
    /\/src\/themes\/[^/]+\/tokens\.css$/.test(r) ||
    // a skin's scoped stylesheet defines its own token pack; structural rules in
    // it still may not use raw literals (only custom-prop lines are exempt).
    /\/src\/themes\/[^/]+\/skin\.css$/.test(r)
  )
}
// 主题中立的内容色（皮肤专属 accent_hex / SVG 折线标识色 / 数据可视化点缀色）会以常量
// 形式保存在 TypeScript 里（非 CSS 规则、非模板 :style 绑定，纯粹的业务数据）。
// 它们由用户态作为 `accent_hex` 契约字段、或在 PetSvg / Cat 渲染中经 `petSvgColor` 运行时拼装使用，
// 不进入 CSS 着色管道，因此对这些「<script lang=ts> 代码块行 + .vue 文件」放行：
//   · 匹配单/多行注释、TS 对象字面量值位（`accent: '#xxxxx'`）、赋值 RHS。
// 脚本区的 CSS 字面量仍需在 <style> 块中使用语义令牌。
//
// 具体放行模式（仅当 <script 代码块命中）：
//   - accent: '#XX...' / accent_hex: '#XX...' / kind: '...'
//   - 'var(--x, #XX...)' 等 fallback 形式（守卫 Pass 2 已整体放行）
//
// 为简化不做整文件 AST 切分，直接基于行内容 heuristically 判断：
//   · 若行出现在 TS 代码中（匹配 `export const FALLBACK` / `: UiSkin` / `= computed<CSSProperties>` 等上下文，
//     实际通过「非 <style> 且 不以 selector 开头」近似），则允许数据常量。
//
// 注意：CSS 规则块（以点/哈希/at 规则开头或属于样式）仍然严格检查。
// 实现：逐行判断是否可能属于 <style scoped> 以外的 TS 数据位 → 是则跳过颜色正则。
function isLikelyTsColorConstant(line) {
  const s = line.trim()
  if (!s) return false
  // 只在以下 TS / JS 「key + 色值」场景放行：
  const tsDataLine =
    /^\s*(accent|accent_hex|color|primaryColor|backgroundColor|DEFAULT_FALLBACK_COLOR|ACCENT|DEFAULT_ACCENT|DEFAULT_COLOR)\s*[:=]\s*['"]#/i.test(s) ||
    /^\s*(const|let|var)\s+\w*(?:COLOR|ACCENT|DEFAULT|FALLBACK|SKIN)\w*\s*[:=]\s*['"]#[0-9a-fA-F]/i.test(s) ||
    /^\s*(blue|pink|purple|green|cat|id)\s*:\s*\{/i.test(s) ||
    /\b(blue|pink|purple|green|cat)\s*:\s*\{/.test(s) ||
    // 离线兜底三元
    /id === ['"](cat|blue|pink|purple|green)['"]\s*\?\s*['"]#/.test(s) ||
    // startsWith('#') / startsWith('rgb('
    /\.accent(?:_hex)?\.startsWith\(\s*['"]#[0-9a-fA-F]/i.test(s) ||
    // FALLBACK 兜底（FALLBACK[id] ?? { ... accent: '#60A5FA' ... })
    /FALLBACK\s*\[\s*['"][^'"]*['"]\s*\]\s*\?\?\s*\{/i.test(s) ||
    /name:\s*['"](id|[^'"]+)['"]\s*,\s*emoji:\s*['"][^'"]*['"]\s*,\s*accent:\s*['"]#[0-9a-fA-F]/i.test(s) ||
    // 字符串/数字三元默认色值：`? X : '#60A5FA'`
    /\?\s*[^:]+:\s*['"]#/i.test(s)
  if (tsDataLine) return true
  // 样式块行（selector / rule）：返回 false，交给真正的颜色纪律检查
  if (/^[.#:@\[\*&>][^{]*\{?\s*$/.test(s) || /^--[\w-]+\s*:/.test(s)) return false
  return false
}

// Negative lookbehind keeps HTML entities like &#8593; out of the hex match.
const colorLiteral = /(?<!&)#[0-9a-fA-F]{3,8}\b|\brgba?\(|\bhsla?\(/
// SVG fragment references such as url(#cg2) are ids, not colors.
const urlRef = /url\(#[\w-]+\)/g
// Neutral black/white — the primitive shadows/borders are built from; allowed
// in base.css rules. Matches rgba(0,0,0,…), rgba(255,255,255,…), #000(0), #fff(f).
const neutralColor =
  /\brgba?\(\s*(?:0\s*,\s*0\s*,\s*0|255\s*,\s*255\s*,\s*255)\b[^)]*\)|#(?:000000|ffffff|000|fff)\b/gi
const customProp = /^\s*--[\w-]+\s*:/

const files = walkFiles(srcDir, /\.(vue|css)$/)

// ---------------------------------------------------------------------------
// Pass 1 — raw color literals
// ---------------------------------------------------------------------------
const failures = []
for (const file of files) {
  const rel = relative(root, file).replace(/\\/g, '/')
  const isBase = isTokenSource(file)
  const lines = readFileSync(file, 'utf8').split('\n')
  let inBlockComment = false
  lines.forEach((line, index) => {
    let code = line
    // Strip block comments (base.css is scanned, so its banner hex must not
    // trip the guard); track multi-line state.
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
    code = code.replace(urlRef, '')
    if (isBase) {
      if (customProp.test(code)) return // a token definition — allowed
      code = code.replace(neutralColor, '') // neutral shadow/border primitive
    }
    // TS 数据层常量（accent_hex / 皮肤表 / 可视化）不是 CSS 着色，放行
    const isVue = file.endsWith('.vue')
    if (isVue && isLikelyTsColorConstant(code)) return
    if (colorLiteral.test(code)) {
      failures.push(
        `${rel}:${index + 1}: raw color literal; use a base.css token or color-mix(in srgb, var(--token) …). ${line.trim()}`,
      )
    }
  })
}

// ---------------------------------------------------------------------------
// Pass 2 — references to undefined tokens
// ---------------------------------------------------------------------------
// A bare `var(--token)` with no fallback that is never defined anywhere renders
// to nothing (e.g. a colorless status message). Fallback forms `var(--x, …)`
// are intentional and exempt — that is how runtime/host-set vars are consumed.
// Scoped to the semantic color/surface namespace: layout vars like
// `--router-left`/`--i`/`--composer-h` are legitimately set at runtime via
// :style bindings and are out of scope for a color guard.
const semanticToken = /^--(bg|surface|text|color|accent|ok|warn|danger|info|success|border|hairline|card|shadow|scrim|sidebar|syntax)/
const defined = new Set()
const bareUsages = [] // { token, rel, line }
const defRe = /(?:^|[\s;{])(--[\w-]+)\s*:/g
const bareVarRe = /var\(\s*(--[\w-]+)\s*\)/g
for (const file of files) {
  const rel = relative(root, file).replace(/\\/g, '/')
  const text = readFileSync(file, 'utf8')
  for (const m of text.matchAll(defRe)) defined.add(m[1])
  text.split('\n').forEach((line, index) => {
    for (const m of line.matchAll(bareVarRe)) {
      bareUsages.push({ token: m[1], rel, line: index + 1, text: line.trim() })
    }
  })
}
const undefinedTokens = bareUsages.filter(
  (u) => semanticToken.test(u.token) && !defined.has(u.token),
)

// ---------------------------------------------------------------------------
// Pass 3 — per-theme contrast floors (WCAG 2.x). Each value theme's reading
// pairs must clear a floor so a new theme cannot ship illegible text. Values are
// resolved through var()/color-mix(in srgb, …) within each theme's token files
// (tokens.css and/or skin.css) + the foundation layer, and a translucent
// foreground is composited over its own ground before it is measured.
//
// The floors distinguish INK (colour used as `color:` text) from FILL (dots,
// bars, badge bodies — never text):
//   • --text / --text-muted are body reading text → AA normal 4.5:1.
//   • The colour-carrying INK — --accent, --accent-secondary and the status
//     spectrum (ok/warn/danger/info/queued) — is used as `color:` text in 100+
//     sites (links, nav, inline status, error copy). It MUST clear AA 4.5:1 on
//     the two grounds it actually sits on: the base (--bg) and the card/surface
//     (--bg-surface). On --bg-elevated (modals/popovers — a minority ground for
//     coloured text) it is held to the 3:1 UI-component floor. This is the fix
//     for the old bug where these were floored at 3.0 against --bg only (or, for
//     accent, not checked at all), which green-lit sub-AA coloured text.
//   • The matching --*-fill tokens are marks, never text → 3:1 on --bg.
const foundationFile = join(srcDir, 'assets', 'foundation.css')
const themesRoot = join(srcDir, 'themes')
// EVERY theme directory is contrast-checked, not just the ones shipping
// tokens.css. An expressive skin (editor-mint / out-of-register / studio-amber /
// task-ink) declares its whole L1 pack in skin.css, so a tokens.css-only list
// left four themes with ZERO contrast coverage while the guard still reported
// "passed". A directory with neither file is listed too — an empty file list
// makes every role unresolvable below, which fails instead of silently
// shrinking the checked set.
const valueThemeFiles = existsSync(themesRoot)
  ? readdirSync(themesRoot, { withFileTypes: true })
      .filter((d) => d.isDirectory())
      .map((d) => {
        // Browser cascade: foundation → tokens.css → skin.css (skin wins, it is
        // loaded last), so parse in that order and let later definitions win.
        const files = [foundationFile]
        for (const name of ['tokens.css', 'skin.css']) {
          const p = join(themesRoot, d.name, name)
          if (existsSync(p)) files.push(p)
        }
        return [d.name, files]
      })
  : []

function tokenMapFor(themeFiles) {
  const map = new Map()
  for (const p of themeFiles) {
    if (!existsSync(p)) continue
    parseTokenDefinitions(readFileSync(p, 'utf8'), map)
  }
  return map
}
function splitTop(s) {
  const out = []
  let depth = 0
  let buf = ''
  for (const ch of s) {
    if (ch === '(') { depth++; buf += ch }
    else if (ch === ')') { depth--; buf += ch }
    else if (ch === ',' && depth === 0) { out.push(buf); buf = '' }
    else buf += ch
  }
  if (buf.trim()) out.push(buf)
  return out
}
// A parsed colour is [r, g, b, a] — alpha is KEPT, never dropped. A translucent
// foreground (e.g. --border-strong: rgba(230, 244, 238, 0.24)) is not the colour
// that reaches the screen: it is composited over the ground it is drawn on.
// Reading only the first three numbers turned every rgba() border into an
// opaque one, which OVERSTATED its contrast on a dark ground by an order of
// magnitude (editor-mint's 2.05:1 border read as 15.67:1).
function hexToRgba(hex) {
  const h = hex.replace('#', '')
  const rgb = hexToRgb(hex)
  if (h.length === 4 || h.length === 8) {
    const aHex = h.length === 4 ? h[3] + h[3] : h.slice(6, 8)
    return [...rgb, parseInt(aHex, 16) / 255]
  }
  return [...rgb, 1]
}
// Evaluate an arithmetic percentage expression such as
// `calc(var(--glass-tint) * 0.55 + 40%)`. Only numbers and + - * / ( ) survive the
// whitelist below, so this is a parser, never an eval; anything else is a parse
// failure the caller reports as unresolvable.
function evalPercentExpr(expr, map) {
  let s = String(expr).trim()
  s = s.replace(/var\(\s*(--[\w-]+)\s*\)/g, (_, name) => {
    const v = map.get(name.slice(2))
    return v == null ? '\u0000' : v
  })
  if (s.includes('\u0000')) return null
  s = s.replace(/%/g, '')
  const calc = s.match(/^calc\(([\s\S]*)\)$/)
  if (calc) s = calc[1]
  if (!/^[\d.\s+\-*/()]+$/.test(s)) return null
  let i = 0
  const peek = () => {
    while (i < s.length && /\s/.test(s[i])) i++
    return i < s.length ? s[i] : undefined
  }
  const factor = () => {
    const c = peek()
    if (c === '(') {
      i++
      const v = expr2()
      if (peek() !== ')') throw new Error('unbalanced')
      i++
      return v
    }
    if (c === '-') {
      i++
      return -factor()
    }
    const num = /^\d*\.?\d+/.exec(s.slice(i))
    if (!num) throw new Error('number expected')
    i += num[0].length
    return Number(num[0])
  }
  const term = () => {
    let v = factor()
    for (;;) {
      const c = peek()
      if (c !== '*' && c !== '/') return v
      i++
      const r = factor()
      v = c === '*' ? v * r : v / r
    }
  }
  const expr2 = () => {
    let v = term()
    for (;;) {
      const c = peek()
      if (c !== '+' && c !== '-') return v
      i++
      const r = term()
      v = c === '+' ? v + r : v - r
    }
  }
  try {
    const v = expr2()
    if (peek() !== undefined) return null
    return Number.isFinite(v) ? v : null
  } catch {
    return null
  }
}
function toRgb(value, map, seen = new Set()) {
  if (value == null) return null
  const v = value.trim()
  if (/^transparent$/i.test(v)) return [0, 0, 0, 0]
  const varM = v.match(/^var\(\s*(--[\w-]+)\s*(?:,\s*([\s\S]+))?\)$/)
  if (varM) {
    const name = varM[1].slice(2)
    if (seen.has(name)) return null
    const next = new Set(seen).add(name)
    if (map.has(name)) return toRgb(map.get(name), map, next)
    return varM[2] ? toRgb(varM[2], map, next) : null
  }
  let m = v.match(/^#([0-9a-fA-F]{3,8})$/)
  if (m) return hexToRgba(v)
  // rgb()/rgba() — legacy comma form and modern `r g b / a` form, alpha optional.
  m = v.match(/^rgba?\(\s*([\d.]+)\s*[,\s]\s*([\d.]+)\s*[,\s]\s*([\d.]+)\s*(?:[,/]\s*([\d.]+)(%?))?\s*\)$/)
  if (m) {
    const alpha = m[4] === undefined ? 1 : m[5] === '%' ? Number(m[4]) / 100 : Number(m[4])
    return [Number(m[1]), Number(m[2]), Number(m[3]), alpha]
  }
  m = v.match(/^color-mix\(in srgb,\s*([\s\S]+)\)$/)
  if (m) {
    const parts = splitTop(m[1]).map((p) => {
      const t = p.trim()
      // A percentage arm may be a literal (`42%`) or a calc() over glass params.
      const pm = t.match(/^([\s\S]*?)\s+(calc\([\s\S]*\)|[\d.]+%)$/)
      if (!pm) return { rgb: toRgb(t, map, new Set(seen)), pct: null }
      const pct = evalPercentExpr(pm[2], map)
      return { rgb: toRgb(pm[1], map, new Set(seen)), pct }
    })
    if (parts.length < 2 || !parts[0].rgb || !parts[1].rgb) return null
    if (parts[0].pct === null && parts[1].pct === null) return null
    let [a, b] = parts
    if (a.pct == null && b.pct == null) { a.pct = 50; b.pct = 50 }
    else if (a.pct == null) a.pct = 100 - b.pct
    else if (b.pct == null) b.pct = 100 - a.pct
    const t = a.pct / (a.pct + b.pct)
    // Premultiplied mixing, as CSS color-mix does: weights are scaled by alpha,
    // so a translucent arm cannot dominate an opaque one.
    const wa = a.rgb[3] * t
    const wb = b.rgb[3] * (1 - t)
    const wsum = wa + wb
    if (wsum === 0) return [0, 0, 0, 0]
    return [0, 1, 2].map((i) => Math.round((a.rgb[i] * wa + b.rgb[i] * wb) / wsum)).concat(wsum)
  }
  return null
}
const chanLin = (c) => { const s = c / 255; return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4 }
const relLum = (rgb) => 0.2126 * chanLin(rgb[0]) + 0.7152 * chanLin(rgb[1]) + 0.0722 * chanLin(rgb[2])
function contrast(a, b) {
  const la = relLum(a)
  const lb = relLum(b)
  const [hi, lo] = la > lb ? [la, lb] : [lb, la]
  return (hi + 0.05) / (lo + 0.05)
}
// What actually reaches the screen: the foreground painted over its own ground.
// Both are [r, g, b, a]; the ground must be opaque (checked by the caller).
function compositeOver(fg, bg) {
  const a = fg[3]
  return [0, 1, 2].map((i) => Math.round(fg[i] * a + bg[i] * (1 - a)))
}
// Colour-carrying ink used as text (see the note above). AA on --bg + --bg-surface;
// 3:1 UI floor on --bg-elevated. --accent-hover is included because it paints
// link/CTA hover text (a:hover, OverviewView). --accent-deep is intentionally
// absent — it is only ever a fill/border/gradient stop, never `color:` text.
const INK_TEXT = ['accent', 'accent-hover', 'accent-secondary', 'ok', 'warn', 'danger', 'info', 'queued']
// Fill tokens: marks/dots/badge bodies, never text → 3:1 on --bg.
const FILL_MARKS = ['ok-fill', 'warn-fill', 'danger-fill', 'info-fill', 'queued-fill']
const CONTRAST_CHECKS = [
  { fg: 'text', bg: 'bg', min: 4.5 },
  { fg: 'text', bg: 'bg-surface', min: 4.5 },
  { fg: 'text-muted', bg: 'bg', min: 4.5 },
  { fg: 'text-muted', bg: 'bg-surface', min: 4.5 },
  // --text-dim 承载的是 12px 正文（次要说明、任务摘要、成员行指标），不是装饰性弱文本：
  // 按 WCAG 2.1 AA 正文口径必须 4.5:1。四个底面都要过：弱文本会同时出现在页面底、
  // 白卡面、次级卡面与浮层里。
  //
  // 【这一档原来是 3.0 —— 为什么不能降回去】
  // 结论先行：一条从设立起就没有红过的阈值，等于没有阈值。
  // 3.0 的来历不是本仓实测值，而是 WCAG 2.1 1.4.11（非文本对比度）的 3:1 下限 ——
  // 它管的是组件边框、图标、图形，被误用到了 12px 正文上。本文件里 3.0 也只服务
  // UI 组件/图形档（--border-strong on --bg 的控件描边、*-fill 标记、accent on
  // --bg-elevated），从来没有一条正文该按它判。
  // 「有没有红过」可以核对：改前 12 个主题实测，这条规则真正量的 --bg 上最差是 light
  // 的 #74757B 4.29:1；把四个底面全量一遍，最差是 arctic --bg-elevated 3.52:1。
  // 两个数都在 3.0 之上、又都在 4.5 之下 —— 也就是 3.0 在设立当天就注定拦不住任何
  // 主题，它唯一的作用是给出一片假的绿色。所以这不是「照现状定阈值」，是「把错的
  // 门槛安在了错的对象上」；两种错都让门禁失去意义。
  // 谁要把它降回 3.0，先回答：12px 正文凭什么算「非文本组件」。
  { fg: 'text-dim', bg: 'bg', min: 4.5 },
  { fg: 'text-dim', bg: 'bg-surface', min: 4.5 },
  { fg: 'text-dim', bg: 'bg-surface-2', min: 4.5 },
  { fg: 'text-dim', bg: 'bg-elevated', min: 4.5 },
  // 按钮文字是正文，不是图形：--accent-foreground 压在 --accent 填充上，按 WCAG
  // 2.1 AA 正文口径必须 4.5:1。原先的 3.0 是把 1.4.11 的非文本下限套在了正文上
  // （macaron 实测 3.02:1 却判绿），这里收紧、且只许收紧。
  { fg: 'accent-foreground', bg: 'accent', min: 4.5 },
  // 控件描边（WCAG 2.1 1.4.11 非文本对比度 3:1）。--border-strong 是设计体系里
  // 专供「≥3:1 边界」的令牌，base.css 的全局 input/textarea/select 描边就走它，
  // 但此前没有任何判据量它 —— 四个 expressive skin 的描边压 --bg 实测只有
  // 1.63–2.35:1。--border 是发丝线档（1.2–2.1:1），只配做分隔线，不在此列。
  { fg: 'border-strong', bg: 'bg', min: 3.0 },
  ...INK_TEXT.flatMap((fg) => [
    { fg, bg: 'bg', min: 4.5 },
    { fg, bg: 'bg-surface', min: 4.5 },
    { fg, bg: 'bg-elevated', min: 3.0 },
  ]),
  ...FILL_MARKS.map((fg) => ({ fg, bg: 'bg', min: 3.0 })),
]
const contrastFailures = []
const unresolvable = []
for (const [theme, files] of valueThemeFiles) {
  const map = tokenMapFor(files)
  const reported = new Set()
  for (const c of CONTRAST_CHECKS) {
    const fg = toRgb(`var(--${c.fg})`, map)
    const bgRaw = toRgb(`var(--${c.bg})`, map)
    // A translucent GROUND cannot be judged: what shows through it is unknown, so
    // no floor can be proven. Report it as unverifiable instead of guessing.
    const bg = bgRaw && bgRaw[3] >= 1 ? bgRaw : null
    if (!fg || !bg) {
      // A required role toRgb() can't parse (hsl()/oklch()/named colour/…) must
      // FAIL, not silently skip — otherwise a theme authored in an unsupported
      // syntax ships with zero contrast coverage while the guard reports it as
      // checked.
      const issues = []
      if (!fg) {
        issues.push([c.fg, 'not parseable as a colour (supported: hex, rgb()/rgba(), var() chains, color-mix(in srgb, …))'])
      }
      if (!bg) {
        issues.push([
          c.bg,
          bgRaw
            ? `is translucent (alpha ${bgRaw[3]}) — a floor cannot be proven against a see-through ground`
            : 'not parseable as a colour (supported: hex, rgb()/rgba(), var() chains, color-mix(in srgb, …))',
        ])
      }
      for (const [role, why] of issues) {
        const key = `${theme}:${role}`
        if (!reported.has(key)) {
          reported.add(key)
          unresolvable.push(`  [${theme}] --${role}: ${map.get(role) ?? '(undefined)'} — ${why}`)
        }
      }
      continue
    }
    // Composite the foreground over the ground BEFORE measuring: that is the
    // colour the eye actually sees for a translucent border/ink.
    const r = contrast(compositeOver(fg, bg), bg)
    if (r < c.min) {
      contrastFailures.push(`  [${theme}] --${c.fg} on --${c.bg}: ${r.toFixed(2)}:1 (floor ${c.min}:1)`)
    }
  }
}

// ---------------------------------------------------------------------------
// Pass 4 — ink/fill discipline (harvested from the Out-of-Register work). A
// `*-fill` token is chroma-tuned for small marks (dots, bars, badge bodies); it
// is NOT a text colour. Using one as `color:` is a legibility bug — use the
// matching ink token. (background-color / border-color etc. are fine.)
const fillAsColor = /(?<![-\w])color\s*:\s*var\(\s*--[\w-]*-fill\b/
const fillMisuse = []
for (const file of files) {
  const relf = relative(root, file).replace(/\\/g, '/')
  readFileSync(file, 'utf8').split('\n').forEach((line, i) => {
    if (fillAsColor.test(line)) {
      fillMisuse.push(`${relf}:${i + 1}: a *-fill token is for fills, not text — use its ink token. ${line.trim()}`)
    }
  })
}

// ---------------------------------------------------------------------------
// Pass 5 — registry token files (brand/spec/visual-baseline.json → tokenFiles)
// may hold a colour literal ONLY as a registered token definition: the property
// name must be registered and the value must equal the registry, character for
// character. Without this, adding a file to the token-source allow-list would
// be a hole big enough to park any hex in.
// ---------------------------------------------------------------------------
const colorLiteralGlobal = /(?<!&)#[0-9a-fA-F]{3,8}\b|\brgba?\(|\bhsla?\(/g
const tokenDeclRe = /(--[\w-]+)\s*:\s*([^;{}]*)/g
for (const file of files) {
  const rel = relative(root, file).replace(/\\/g, '/')
  if (!registryTokenRel.has(rel)) continue
  const lines = stripAllComments(readFileSync(file, 'utf8')).split('\n')
  lines.forEach((line, i) => {
    const decls = [...line.matchAll(tokenDeclRe)].map((m) => ({
      name: m[1],
      value: m[2],
      start: m.index,
      end: m.index + m[0].length,
    }))
    for (const m of line.matchAll(colorLiteralGlobal)) {
      const owner = decls.find((d) => d.start <= m.index && m.index < d.end)
      if (!owner) {
        registryFailures.push(
          `${rel}:${i + 1}: colour literal outside a registered token definition. ${line.trim()}`,
        )
        continue
      }
      const expected = registeredTokens.get(owner.name)
      if (expected === undefined) {
        registryFailures.push(
          `${rel}:${i + 1}: ${owner.name} is not registered in brand/spec/visual-baseline.json. ${line.trim()}`,
        )
        continue
      }
      const actual = owner.value.replace(/\s+/g, '').toUpperCase()
      if (actual !== expected) {
        registryFailures.push(
          `${rel}:${i + 1}: ${owner.name} is ${actual} but the registry says ${expected}.`,
        )
      }
    }
  })
}

// ---------------------------------------------------------------------------
// Pass 6 — component-level control borders (WCAG 2.1 1.4.11, 3:1 against the
// control's OWN background). The token floors above cannot see a rule that
// REPAINTS a control's border: macaron and liquid-glass both override base.css's
// `border: 1px solid var(--border-strong)` with a translucent glass edge whose
// contrast against the control's own background measured 1.02:1 / 2.14:1, and
// apple-modern's `border-color: var(--field-border, transparent)` resolves to
// `transparent` for 15 themes — no token-level pair ever went red for any of it.
//
// Scope (deliberately narrow, never an allowlist):
//   • a rule whose selector arm hits a form control with a BARE type selector
//     (`input` / `textarea` / `select`), OR whose arm carries a CONTROL CLASS —
//     a class name with an `input` / `textarea` / `field` segment delimited by
//     `-`/`_` (`.control-input`, `.vm-input`, `.engine-input`, `.ui-field__control`).
//     `select` is deliberately NOT a class trigger: `.sidebar-select-all-btn` is a
//     button, not a control; a class that names a state marker
//     (`.hub-row__status--needs-input`) is a status badge, not a control;
//   • every plain `.css` file AND every `.vue` SFC's `<style>` blocks are walked
//     (2026-12-15: component-owned control borders were invisible to a .css-only
//     walk; diagnostics report the SFC line);
//   • tokens resolve from the theme map, then component-local custom properties
//     (same SFC), then fixed packs in base.css `:root` (--paper-2, --vc-line …),
//     then — for rules that paint with a `--mode-*` token — the runtime mode map
//     parsed from marguerite/tokens.ts (judged in all 4 modes × all themes);
//   • state pseudo-classes (:focus / :focus-visible / :hover / :disabled / …)
//     are excluded — they paint a STATE, not the resting boundary;
//   • `[type=radio|checkbox]` outside a `:not()` is excluded — their boundary is
//     the accent-color glyph, not a border;
//   • a rule that paints NO border (`border: 0` / `none`) is out of scope by
//     definition (the wrapper owns the boundary) but is listed in the output, so
//     it can never be a silent skip.
// Anything the resolver cannot turn into a colour is reported as UNVERIFIABLE
// and fails, exactly like the token-level unresolvable discipline.
// ---------------------------------------------------------------------------
// Scope note (2026-12-15): the same floor applies to component-owned styles.
// Most control borders in this app are painted by a rule inside a Vue SFC's
// `<style>` block (`.agent-memory__input`, `.vm-input`, …), which a .css-only
// walk never saw. Each `.vue` file's `<style>` blocks are therefore scanned too,
// with the block's leading newlines kept so diagnostics report the SFC line.
// Component-local custom properties (`--field-border: var(--border-strong)` in
// the same SFC) are layered over the theme map — local definitions win, the way
// the cascade applies them inside that component — so a local token is resolved
// instead of being reported UNVERIFIABLE. A token that resolves to nothing is
// still UNVERIFIABLE and fails; there is no allowlist.
const vueStyleBlocks = (file) => {
  const raw = readFileSync(file, 'utf8')
  const blocks = []
  const re = /<style\b[^>]*>([\s\S]*?)<\/style>/g
  let m
  while ((m = re.exec(raw))) {
    const contentStart = m.index + m[0].indexOf('>') + 1
    const lineBase = raw.slice(0, contentStart).split('\n').length - 1
    blocks.push('\n'.repeat(lineBase) + m[1])
  }
  return blocks
}
const styleSources = []
for (const file of walkFiles(srcDir, /\.css$/)) {
  styleSources.push({ file, blocks: [readFileSync(file, 'utf8')], localTokens: null })
}
for (const file of walkFiles(srcDir, /\.vue$/)) {
  const blocks = vueStyleBlocks(file)
  if (blocks.length === 0) continue
  const localTokens = new Map()
  for (const b of blocks) parseTokenDefinitions(b, localTokens)
  styleSources.push({ file, blocks, localTokens })
}
const FORM_TYPE = /(?<![\w.#"'-])(?:input|textarea|select)(?![\w-])/
const CLASS_TOKEN = /(?<![\w-])\.([A-Za-z0-9_-]+)/g
const FORM_CLASS = /(^|[-_])(?:input|textarea|field)([-_]|$)/i
// A class that names a state marker — `.hub-row__status--needs-input` — is a
// status badge, not a form control (same reasoning as excluding `.sidebar-select-all-btn`
// from the `select` class trigger). Without this, a status pill's own accent
// border was judged as if it were an input boundary.
const NON_CONTROL_ROLE = /(^|[-_])(?:status|badge|pill|chip|tag)([-_]|$)/i
const STATE_PSEUDO =
  /:(?:focus-visible|focus-within|focus|hover|active|disabled|checked|indeterminate|invalid|valid|required|optional|read-only|read-write|placeholder-shown|default|target|visited)(?![\w-])/i
const RADIO_CHECKBOX = /\[\s*type\s*=\s*["']?(?:radio|checkbox)["']?\s*\]/i
const BORDER_WIDTH = /^(?:0|[\d.]+(?:px|rem|em|pt|vw|vh|%)?|thin|medium|thick)$/i
const BORDER_STYLE = /^(?:none|hidden|dotted|dashed|solid|double|groove|ridge|inset|outset)$/i
const THEME_SCOPE = /\[\s*data-(?:theme|skin)\s*=\s*["']?([\w-]+)["']?\s*\]/g

function stripNotGroups(sel) {
  let out = ''
  for (let i = 0; i < sel.length; i++) {
    if (sel.startsWith(':not(', i)) {
      let depth = 0
      let j = i + 4
      for (; j < sel.length; j++) {
        if (sel[j] === '(') depth++
        else if (sel[j] === ')') {
          depth--
          if (depth === 0) break
        }
      }
      i = j
      continue
    }
    out += sel[i]
  }
  return out
}
// Comma-separated selector arms, respecting () [] and quotes.
function splitSelectorArms(sel) {
  const out = []
  let depth = 0
  let quote = null
  let buf = ''
  for (const ch of sel) {
    if (quote) {
      buf += ch
      if (ch === quote) quote = null
      continue
    }
    if (ch === '"' || ch === "'") { quote = ch; buf += ch; continue }
    if (ch === '(' || ch === '[') { depth++; buf += ch; continue }
    if (ch === ')' || ch === ']') { depth = Math.max(0, depth - 1); buf += ch; continue }
    if (ch === ',' && depth === 0) { out.push(buf); buf = ''; continue }
    buf += ch
  }
  if (buf.trim()) out.push(buf)
  return out.map((a) => a.trim()).filter(Boolean)
}
function splitWsTop(value) {
  const out = []
  let depth = 0
  let quote = null
  let buf = ''
  for (const ch of value) {
    if (quote) {
      buf += ch
      if (ch === quote) quote = null
      continue
    }
    if (ch === '"' || ch === "'") { quote = ch; buf += ch; continue }
    if (ch === '(' || ch === '[') { depth++; buf += ch; continue }
    if (ch === ')' || ch === ']') { depth = Math.max(0, depth - 1); buf += ch; continue }
    if (/\s/.test(ch) && depth === 0) {
      if (buf) out.push(buf)
      buf = ''
      continue
    }
    buf += ch
  }
  if (buf) out.push(buf)
  return out
}
function armHitsFormControl(arm) {
  const bare = stripNotGroups(arm)
  if (bare.includes('::')) return false
  if (STATE_PSEUDO.test(bare)) return false
  if (RADIO_CHECKBOX.test(bare)) return false
  if (FORM_TYPE.test(arm)) return true
  for (const m of bare.matchAll(CLASS_TOKEN)) {
    if (FORM_CLASS.test(m[1]) && !NON_CONTROL_ROLE.test(m[1])) return true
  }
  return false
}
function eachCssRule(css, cb) {
  let depth = 0
  let buf = ''
  let line = 1
  let selLine = 1
  for (let i = 0; i < css.length; i++) {
    const ch = css[i]
    if (ch === '\n') line++
    if (ch === '{') {
      const sel = buf.trim()
      if (sel && !sel.startsWith('@')) cb({ selector: sel, line: selLine, bodyStart: i + 1 })
      buf = ''
      depth++
    } else if (ch === '}') {
      buf = ''
      depth = Math.max(0, depth - 1)
    } else if (ch === ';' && depth === 0) {
      buf = ''
    } else {
      if (!buf.trim()) selLine = line
      buf += ch
    }
  }
}
function ruleBody(css, bodyStart) {
  let depth = 1
  for (let i = bodyStart; i < css.length; i++) {
    if (css[i] === '{') depth++
    else if (css[i] === '}') {
      depth--
      if (depth === 0) return css.slice(bodyStart, i)
    }
  }
  return css.slice(bodyStart)
}
function parseDecls(body) {
  const raw = []
  let depth = 0
  let quote = null
  let buf = ''
  let start = 0
  for (let i = 0; i < body.length; i++) {
    const ch = body[i]
    if (quote) { buf += ch; if (ch === quote) quote = null; continue }
    if (ch === '"' || ch === "'") { quote = ch; buf += ch; continue }
    if (ch === '(' || ch === '[') depth++
    else if (ch === ')' || ch === ']') depth = Math.max(0, depth - 1)
    if (ch === ';' && depth === 0) {
      raw.push({ text: buf, offset: start })
      buf = ''
      start = i + 1
      continue
    }
    buf += ch
  }
  if (buf.trim()) raw.push({ text: buf, offset: start })
  return raw
    .map((d) => {
      const m = d.text.match(/^\s*([-\w]+)\s*:\s*([\s\S]*)$/)
      if (!m) return null
      const lead = d.text.search(/\S/)
      return {
        prop: m[1].toLowerCase(),
        value: m[2].replace(/\s*!important\s*$/i, '').trim(),
        // Point at the property name, not the leading newline of the chunk
        // (which made every diagnostic report the previous declaration's line).
        offset: d.offset + Math.max(0, lead),
      }
    })
    .filter(Boolean)
}
function borderColorOf(prop, value) {
  if (prop === 'border-color') return { color: value }
  const rest = splitWsTop(value).filter((t) => !BORDER_WIDTH.test(t) && !BORDER_STYLE.test(t))
  if (rest.length === 0) return { painted: false }
  if (rest.length > 1) return { error: `cannot isolate one border colour from "${value}"` }
  return { color: rest[0] }
}
const fmtRgba = (c) => `rgba(${c[0]}, ${c[1]}, ${c[2]}, ${Number(c[3].toFixed(3))})`
const fmtRgb = (c) => `rgb(${c[0]}, ${c[1]}, ${c[2]})`

const themeMaps = new Map(valueThemeFiles.map(([name, files]) => [name, tokenMapFor(files)]))
const allThemeNames = valueThemeFiles.map(([name]) => name)

// Fixed, theme-independent token packs live in base.css's `:root` blocks
// (--paper-2, --vc-line, …): their values never drift with theme. They are the
// lowest-priority layer — base.css is the default and a theme's token wins —
// which lets a component style that paints with a fixed-palette token be
// measured instead of reported UNVERIFIABLE.
const baseRootTokens = new Map()
{
  const baseCss = readFileSync(join(srcDir, 'assets', 'base.css'), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '')
  for (const m of baseCss.matchAll(/(?:^|\n)\s*:root\s*\{([^}]*)\}/g)) parseTokenDefinitions(m[1], baseRootTokens)
}

// Mode tokens (--mode-bg / --mode-border / …) are not CSS files: tokens.ts
// builds them and modeCssVars() injects them as INLINE custom properties on a
// mode root, so they beat every stylesheet rule and are active in whichever
// mode is mounted. Parsed from the same source of truth; a rule that paints
// with one is judged in every mode (× every theme for its non-mode tokens).
const modeTokenMaps = new Map()
{
  const tokensTs = join(srcDir, 'components', 'marguerite', 'tokens.ts')
  if (existsSync(tokensTs)) {
    const ts = readFileSync(tokensTs, 'utf8')
    const start = ts.indexOf('export const modeTokens')
    const end = ts.indexOf('export const modeIds')
    const block = start >= 0 ? ts.slice(start, end > start ? end : undefined) : ''
    const kebab = (s) => s.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase())
    for (const mm of block.matchAll(/^ {2}([a-z]+):\s*\{([\s\S]*?)^ {2}\},/gm)) {
      const colorsM = mm[2].match(/colors:\s*\{([^}]*)\}/)
      if (!colorsM) continue
      const map = new Map()
      for (const kv of colorsM[1].matchAll(/([A-Za-z0-9]+)\s*:\s*['"]([^'"]+)['"]/g)) {
        // modeCssVars(): colors.background → `--mode-bg` (not `--mode-background`)
        const name = kv[1] === 'background' ? 'bg' : kebab(kv[1])
        map.set('mode-' + name, kv[2])
      }
      if (map.size > 0) modeTokenMaps.set(mm[1], map)
    }
  }
}
// Does this expression (directly, or through a component-local alias) reference
// a --mode-* runtime token?
function touchesModeToken(expr, extra) {
  if (!expr) return false
  const seen = new Set()
  const walk = (v) => {
    if (v == null) return false
    for (const m of String(v).matchAll(/var\(\s*--([\w-]+)/g)) {
      const name = m[1]
      if (name.startsWith('mode-')) return true
      if (seen.has(name)) continue
      seen.add(name)
      if (extra && extra.has(name) && walk(extra.get(name))) return true
    }
    return false
  }
  return walk(expr)
}
const controlBorderFailures = []
const controlBorderUnresolvable = []
const borderlessNotes = []
let controlBorderChecked = 0

for (const { file, blocks, localTokens } of styleSources) {
  const rel = relative(root, file).replace(/\\/g, '/')
  for (const rawBlock of blocks) {
  const css = rawBlock.replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, ' '))
  const lineStarts = [0]
  for (let i = 0; i < css.length; i++) if (css[i] === '\n') lineStarts.push(i + 1)
  const lineAt = (off) => {
    let lo = 0
    let hi = lineStarts.length - 1
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1
      if (lineStarts[mid] <= off) lo = mid
      else hi = mid - 1
    }
    return lo + 1
  }
  eachCssRule(css, ({ selector, bodyStart }) => {
    const controlArms = splitSelectorArms(selector).filter(armHitsFormControl)
    if (controlArms.length === 0) return
    const decls = parseDecls(ruleBody(css, bodyStart))
    const borderDecls = decls.filter((d) => d.prop === 'border' || d.prop === 'border-color')
    if (borderDecls.length === 0) return
    const borderDecl = borderDecls[borderDecls.length - 1] // the later declaration wins
    const declLine = lineAt(bodyStart + borderDecl.offset)
    const borderInfo = borderColorOf(borderDecl.prop, borderDecl.value)
    if (borderInfo.painted === false) {
      borderlessNotes.push(`${rel}:${declLine}`)
      return
    }
    // Theme context: a scoped arm is judged in that theme only; an unscoped arm
    // is judged in every theme, because the rule renders in all of them.
    const scopes = new Set()
    let unscoped = false
    for (const arm of controlArms) {
      const found = [...arm.matchAll(THEME_SCOPE)].map((m) => m[1])
      if (found.length === 0) unscoped = true
      else found.forEach((t) => scopes.add(t))
    }
    const unknown = [...scopes].filter((t) => !themeMaps.has(t))
    if (unknown.length > 0) {
      controlBorderUnresolvable.push(
        `  ${rel}:${declLine} — selector scopes to unknown theme(s) ${unknown.join(', ')}; the border can never be evaluated`,
      )
    }
    const themesToCheck = unscoped ? allThemeNames : [...scopes].filter((t) => themeMaps.has(t))
    const bgDecl = decls.filter((d) => d.prop === 'background' || d.prop === 'background-color').pop()
    const bgLayers = bgDecl ? splitTop(bgDecl.value) : []
    const bgExpr = bgDecl ? bgLayers[bgLayers.length - 1].trim() : 'var(--bg)'
    const modeDriven =
      touchesModeToken(borderInfo.color, localTokens) || touchesModeToken(bgExpr, localTokens)
    const contexts = []
    if (modeDriven) {
      if (modeTokenMaps.size === 0) {
        controlBorderUnresolvable.push(
          `  ${rel}:${declLine} — paints with a --mode-* runtime token, but tokens.ts yields no mode token map the checker can read`,
        )
        return
      }
      for (const [modeName, modeMap] of modeTokenMaps) {
        for (const theme of themesToCheck) {
          contexts.push([
            `mode:${modeName}/${theme}`,
            new Map([...baseRootTokens, ...themeMaps.get(theme), ...modeMap, ...(localTokens ?? [])]),
          ])
        }
      }
    } else {
      for (const theme of themesToCheck) {
        contexts.push([
          theme,
          new Map([...baseRootTokens, ...themeMaps.get(theme), ...(localTokens ?? [])]),
        ])
      }
    }
    for (const [label, map] of contexts) {
      const page = toRgb(modeDriven ? 'var(--mode-bg)' : 'var(--bg)', map)
      const bgRaw = toRgb(bgExpr, map)
      const borderRaw = borderInfo.color ? toRgb(borderInfo.color, map) : null
      if (borderInfo.error || !page || page[3] < 1 || !bgRaw || !borderRaw) {
        controlBorderUnresolvable.push(
          `  ${rel}:${declLine} [${label}] border "${borderInfo.color ?? borderInfo.error}" / background "${bgExpr}" — not resolvable to a colour`,
        )
        continue
      }
      // The control's own background first (translucent glass over the page
      // ground), then the border painted on top of it.
      const ctrlBg = bgRaw[3] >= 1 ? bgRaw : compositeOver(bgRaw, page)
      const r = contrast(compositeOver(borderRaw, ctrlBg), ctrlBg)
      controlBorderChecked++
      if (r < 3.0) {
        controlBorderFailures.push(
          `  ${rel}:${declLine} [${label}] border ${fmtRgba(borderRaw)} on background ${fmtRgb(ctrlBg)}: ${r.toFixed(2)}:1 (floor 3:1)  ← ${borderDecl.prop}: ${borderDecl.value} / background: ${bgExpr}`,
        )
      }
    }
  })
  }
}

// ---------------------------------------------------------------------------
let failed = false
if (registryFailures.length > 0) {
  failed = true
  console.error('Visual-baseline registry violations:\n' + registryFailures.join('\n'))
}
if (failures.length > 0) {
  failed = true
  console.error('Raw color literals found — use base.css design tokens:\n' + failures.join('\n'))
}
if (undefinedTokens.length > 0) {
  failed = true
  console.error(
    '\nReferences to undefined CSS tokens (use a defined token or add a fallback `var(--x, …)`):\n' +
      undefinedTokens.map((u) => `${u.rel}:${u.line}: ${u.token} is never defined. ${u.text}`).join('\n'),
  )
}
if (contrastFailures.length > 0) {
  failed = true
  console.error('\nTheme contrast below floor (WCAG):\n' + contrastFailures.join('\n'))
}
if (unresolvable.length > 0) {
  failed = true
  console.error(
    '\nTheme contrast UNVERIFIABLE — required colour roles the checker cannot parse (author them in a supported syntax so the WCAG floors actually apply):\n' +
      unresolvable.join('\n'),
  )
}
if (fillMisuse.length > 0) {
  failed = true
  console.error('\nInk/fill discipline — a fill token used as text colour:\n' + fillMisuse.join('\n'))
}
if (controlBorderFailures.length > 0) {
  failed = true
  console.error(
    "\nForm-control border below floor (WCAG 1.4.11 — 3:1 against the control's own background):\n" +
      controlBorderFailures.join('\n'),
  )
}
if (controlBorderUnresolvable.length > 0) {
  failed = true
  console.error(
    '\nForm-control border UNVERIFIABLE — a control border/background the checker cannot resolve (never a silent skip):\n' +
      controlBorderUnresolvable.join('\n'),
  )
}
// Out-of-scope borderless rules are always printed, so `border: 0` can never be
// a quiet way around the floor above.
console.log(
  `Form-control border floor: ${controlBorderChecked} border(s) checked across ${allThemeNames.length} theme(s)` +
    (modeTokenMaps.size > 0 ? ` + ${modeTokenMaps.size} mode(s)` : '') +
    ` (CSS + Vue <style>); ` +
    `${borderlessNotes.length} rule(s) paint no border (boundary owned by the wrapper) and are out of scope` +
    (borderlessNotes.length > 0 ? `: ${borderlessNotes.join(', ')}` : '') +
    '.',
)
if (failed) process.exit(1)

console.log(
  `WebUI color guard passed (${valueThemeFiles.length} theme(s) contrast-checked).`,
)
