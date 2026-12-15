// WCAG 对比度审计（逐主题 × 关键前景/背景组合）。
//
// 与 `check-webui-colors.mjs` 的分工：那个守卫管「不许出现裸色值」+ 判据是否达标，本脚本
// 管「已经用令牌了，但配出来的对比度够不够」，并把逐主题读数打成可读报告。两者不能互相
// 替代 —— 全用令牌也可能配出 2.1:1 的灰字压灰底。
//
// 覆盖：读取每个 `src/themes/<id>/` 的令牌来源（`tokens.css` 与/或 `skin.css`，与浏览器
// 层叠同序：foundation → tokens.css → skin.css）+ `src/assets/foundation.css` 的兜底，解析
// `--token: 值`（hex / rgb() / rgba() / var() 链 / color-mix(in srgb, …)），对下列组合算
// WCAG 2.x 对比度：
//   text/bg、text/bg-surface、text-muted/bg-surface、text-dim/{bg,bg-surface,bg-surface-2}、
//   accent/bg、accent-foreground/accent、danger/bg-surface、border-strong/bg
// 阈值：正文 4.5:1（WCAG AA 小字号），非文本/大字号 3.0:1。
//
// 两条与守卫同源的纪律（改这个脚本时不要退回去）：
//   1. 只写 skin.css 的 expressive skin 也在覆盖范围内 —— 早期版本只读 tokens.css，
//      4 个皮肤在报告里一律显示「缺令牌」，读起来像数据缺失，其实是零覆盖。
//   2. rgba() 的 alpha 不许丢：半透明前景（控件描边）必须先按 alpha 合成到该配对的
//      背景上再算对比度，否则会高估一个数量级（0.24 alpha 的浅描边压深底实测 2.05:1，
//      当成不透明读出来是 12.6:1）。
//
// 本脚本只量「令牌 × 底面」这一层。组件级的控件描边（规则自己重画了 border 的那类，
// 例如玻璃主题的半透明输入框边）由 `check-webui-colors.mjs` 的 Pass 6 负责 —— 那里
// 逐规则解析 border / background 并判 3:1；本报告不覆盖它，别把这里的全绿读成
// 「控件边界也都达标」。
//
// 用法：node scripts/audit-contrast.mjs [--out 路径]
// 退出码：有低于阈值的组合 → 1（可接 CI）；否则 0。

import { readdirSync, readFileSync, existsSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('..', import.meta.url))
const themesDir = join(root, 'src/themes')
const foundationPath = join(root, 'src/assets/foundation.css')

function stripCssComments(css) {
  return css.replace(/\/\*[\s\S]*?\*\//g, '')
}

/** Every custom-property definition in a css source, as Map(name → value). */
function parseTokenDefinitions(css, map = new Map()) {
  const re = /(?:^|[\s;{])--([\w-]+)\s*:\s*([^;{}]+)/g
  for (const m of stripCssComments(css).matchAll(re)) map.set(m[1], m[2].trim())
  return map
}

function hexToRgb(hex) {
  let h = hex.replace('#', '')
  if (h.length === 3 || h.length === 4) h = h.split('').map((c) => c + c).join('')
  return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16))
}

function hexToRgba(hex) {
  const h = hex.replace('#', '')
  const rgb = hexToRgb(hex)
  if (h.length === 4 || h.length === 8) {
    const aHex = h.length === 4 ? h[3] + h[3] : h.slice(6, 8)
    return [...rgb, parseInt(aHex, 16) / 255]
  }
  return [...rgb, 1]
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

/** Resolve a token expression to [r, g, b, a] — alpha kept, never dropped. */
function toRgba(value, map, seen = new Set()) {
  if (value == null) return null
  const v = String(value).trim()
  const varM = v.match(/^var\(\s*(--[\w-]+)\s*(?:,\s*([\s\S]+))?\)$/)
  if (varM) {
    const name = varM[1].slice(2)
    if (seen.has(name)) return null
    const next = new Set(seen).add(name)
    if (map.has(name)) return toRgba(map.get(name), map, next)
    return varM[2] ? toRgba(varM[2], map, next) : null
  }
  let m = v.match(/^#([0-9a-fA-F]{3,8})$/)
  if (m) return hexToRgba(v)
  m = v.match(/^rgba?\(\s*([\d.]+)\s*[,\s]\s*([\d.]+)\s*[,\s]\s*([\d.]+)\s*(?:[,/]\s*([\d.]+)(%?))?\s*\)$/)
  if (m) {
    const alpha = m[4] === undefined ? 1 : m[5] === '%' ? Number(m[4]) / 100 : Number(m[4])
    return [Number(m[1]), Number(m[2]), Number(m[3]), alpha]
  }
  m = v.match(/^color-mix\(in srgb,\s*([\s\S]+)\)$/)
  if (m) {
    const parts = splitTop(m[1]).map((p) => {
      const pm = p.trim().match(/^([\s\S]*?)\s+([\d.]+)%$/)
      return pm
        ? { rgb: toRgba(pm[1], map, new Set(seen)), pct: Number(pm[2]) }
        : { rgb: toRgba(p, map, new Set(seen)), pct: null }
    })
    if (parts.length < 2 || !parts[0].rgb || !parts[1].rgb) return null
    let [a, b] = parts
    if (a.pct == null && b.pct == null) { a.pct = 50; b.pct = 50 }
    else if (a.pct == null) a.pct = 100 - b.pct
    else if (b.pct == null) b.pct = 100 - a.pct
    const t = a.pct / (a.pct + b.pct)
    const wa = a.rgb[3] * t
    const wb = b.rgb[3] * (1 - t)
    const wsum = wa + wb
    if (wsum === 0) return [0, 0, 0, 0]
    return [0, 1, 2].map((i) => Math.round((a.rgb[i] * wa + b.rgb[i] * wb) / wsum)).concat(wsum)
  }
  return null
}

function luminance([r, g, b]) {
  const f = (v) => {
    const s = v / 255
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4
  }
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
}

function contrast(fg, bg) {
  const a = luminance(fg)
  const b = luminance(bg)
  const [hi, lo] = a > b ? [a, b] : [b, a]
  return (hi + 0.05) / (lo + 0.05)
}

/** What actually reaches the screen: the foreground painted over its own ground. */
function compositeOver(fg, bg) {
  const a = fg[3]
  return [0, 1, 2].map((i) => Math.round(fg[i] * a + bg[i] * (1 - a)))
}

const PAIRS = [
  ['text', 'bg', 4.5, '正文/底色'],
  ['text', 'bg-surface', 4.5, '正文/卡片'],
  ['text-muted', 'bg-surface', 4.5, '次要文字/卡片'],
  ['text-dim', 'bg-surface', 4.5, '弱化文字/卡片'],
  // 弱文本不只出现在白卡面上：页面底与次级卡面同样承载 12px 说明文字。
  // 这两组此前不在表里，于是 #74757B on #F7F7F8 (4.29:1) 一直是隐形的。
  ['text-dim', 'bg', 4.5, '弱化文字/底色'],
  ['text-dim', 'bg-surface-2', 4.5, '弱化文字/次级卡面'],
  ['accent', 'bg', 3.0, '强调色/底色（非文本）'],
  ['accent-foreground', 'accent', 4.5, '强调按钮文字'],
  ['danger', 'bg-surface', 4.5, '危险文字/卡片'],
  // 控件描边（WCAG 2.1 1.4.11 非文本对比度）。--border-strong 专供 ≥3:1 边界，
  // base.css 的全局 input/textarea/select 描边就走它。
  ['border-strong', 'bg', 3.0, '控件描边/底色（WCAG 1.4.11）'],
]

const foundation = existsSync(foundationPath)
  ? parseTokenDefinitions(readFileSync(foundationPath, 'utf8'))
  : new Map()
const themes = readdirSync(themesDir, { withFileTypes: true })
  .filter((d) => d.isDirectory())
  .map((d) => d.name)
  .sort()

if (themes.length === 0) {
  console.error('[FAIL] 未找到任何主题目录，无法验证对比度')
  process.exit(1)
}

const rows = []
let failures = 0
for (const theme of themes) {
  const map = new Map(foundation)
  for (const name of ['tokens.css', 'skin.css']) {
    const p = join(themesDir, theme, name)
    if (existsSync(p)) parseTokenDefinitions(readFileSync(p, 'utf8'), map)
  }
  for (const [fgKey, bgKey, min, label] of PAIRS) {
    const fg = toRgba(`var(--${fgKey})`, map)
    const bgRaw = toRgba(`var(--${bgKey})`, map)
    const bg = bgRaw && bgRaw[3] >= 1 ? bgRaw : null
    if (!fg || !bg) {
      const note = !fg || !bgRaw
        ? '缺令牌'
        : `背景半透明（alpha ${bgRaw[3]}），无法判定`
      rows.push({ theme, pair: `${fgKey}/${bgKey}`, label, ratio: null, min, ok: false, note })
      failures++
      continue
    }
    const ratio = contrast(compositeOver(fg, bg), bg)
    const ok = ratio >= min
    if (!ok) failures++
    rows.push({ theme, pair: `${fgKey}/${bgKey}`, label, ratio, min, ok, note: '' })
  }
}

const outIdx = process.argv.indexOf('--out')
const outPath = outIdx > -1 ? process.argv[outIdx + 1] : null

const lines = []
lines.push('# 对比度审计（WCAG 2.x）')
lines.push('')
lines.push(`- 生成时间：${new Date().toISOString()}`)
lines.push(`- 主题数：${themes.length}`)
lines.push(`- 组合数：${rows.length}`)
lines.push(`- 未达标：${failures}`)
lines.push('')
lines.push('| 主题 | 组合 | 语义 | 实测 | 门槛 | 结果 |')
lines.push('|---|---|---|---|---|---|')
for (const r of rows) {
  lines.push(
    `| ${r.theme} | ${r.pair} | ${r.label} | ${r.ratio === null ? '—' : r.ratio.toFixed(2)} | ${r.min} | ${r.ok ? 'PASS' : `FAIL${r.note ? `（${r.note}）` : ''}`} |`,
  )
}

const report = lines.join('\n')
if (outPath) writeFileSync(outPath, `${report}\n`, 'utf8')
console.log(report)
console.log('')
console.log(failures === 0
  ? `[PASS] ${themes.length} 个主题 / ${rows.length} 组组合全部达标`
  : `[FAIL] ${failures} 组未达标`)
process.exit(failures === 0 ? 0 : 1)
