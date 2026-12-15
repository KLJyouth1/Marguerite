import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'

const webuiRoot = fileURLToPath(new URL('../..', import.meta.url))
const themesRoot = resolve(webuiRoot, 'src/themes')

function read(path: string): string {
  return readFileSync(resolve(webuiRoot, path), 'utf8')
}

function definitions(path: string): Map<string, string> {
  const css = read(path).replace(/\/\*[\s\S]*?\*\//g, '')
  const tokens = new Map<string, string>()
  const re = /(?:^|[\s;{])--([\w-]+)\s*:\s*([^;{}]+)/g
  for (const match of css.matchAll(re)) tokens.set(match[1], match[2].trim())
  return tokens
}

const NEW_DERIVED_ROLES = [
  'accent-soft',
  'ok-surface',
  'warn-surface',
  'danger-surface',
  'info-surface',
  'field-border',
  'shell-glass-bg',
  'shell-meta-bg',
  'shell-solid-bg',
  'shell-bg',
  'shell-backdrop',
] as const

describe('S1 semantic token contract', () => {
  it('documents every new shared role and defines its foundation fallback', () => {
    const contract = JSON.parse(read('src/themes/contract.json')) as {
      required: string[]
      derivedOptional: string[]
    }
    const foundation = definitions('src/assets/foundation.css')

    expect(contract.required).toContain('queued')
    for (const role of NEW_DERIVED_ROLES) {
      expect(contract.derivedOptional, role).toContain(role)
      expect(foundation.has(role), role).toBe(true)
    }
  })

  it('gives light and dark explicit field, shell and status-surface tokens', () => {
    for (const id of ['light', 'dark']) {
      const tokens = definitions(`src/themes/${id}/tokens.css`)
      for (const role of [
        'field-border',
        'shell-glass-bg',
        'shell-meta-bg',
        'shell-solid-bg',
        ...['ok', 'warn', 'danger', 'info'].map((tone) => `${tone}-surface`),
      ]) {
        expect(tokens.has(role), `${id}: --${role}`).toBe(true)
      }
    }
  })

  it('keeps shell text-layer alpha at or above 82% and meta alpha at or above 92%', () => {
    const percentage = (value: string): number => {
      const match = value.match(/(\d+(?:\.\d+)?)%/)
      expect(match, value).not.toBeNull()
      return Number(match?.[1])
    }

    for (const id of ['light', 'dark']) {
      const tokens = definitions(`src/themes/${id}/tokens.css`)
      expect(percentage(tokens.get('shell-glass-bg') ?? '')).toBeGreaterThanOrEqual(82)
      expect(percentage(tokens.get('shell-meta-bg') ?? '')).toBeGreaterThanOrEqual(92)
    }
  })

  it('keeps light/dark radius values identical to differentiation.json and msg hierarchy legal', () => {
    const differentiation = JSON.parse(read('src/themes/differentiation.json')) as {
      themes: Record<string, { radius: number[]; radiusMsg: number }>
      axes: { 'message-cards'?: never }
    }
    const foundation = definitions('src/assets/foundation.css')
    const resolveLength = (raw: string): number => {
      const direct = raw.match(/^(\d+(?:\.\d+)?)px$/)
      if (direct) return Number(direct[1])
      const alias = raw.match(/^var\(--([\w-]+)\)$/)
      if (!alias) throw new Error(`Unsupported radius value: ${raw}`)
      return resolveLength(foundation.get(alias[1]) ?? '')
    }

    for (const id of ['light', 'dark']) {
      const tokens = definitions(`src/themes/${id}/tokens.css`)
      const spec = differentiation.themes[id]
      const actual = ['radius-control', 'radius-card', 'radius-panel', 'radius-modal']
        .map((role) => resolveLength(tokens.get(role) ?? ''))
      const msg = resolveLength(tokens.get('radius-msg') ?? '')

      expect(actual, `${id} radius`).toEqual(spec.radius)
      expect(msg, `${id} radiusMsg`).toBe(spec.radiusMsg)
      expect(msg).toBeGreaterThanOrEqual(spec.radius[0])
      expect(msg).toBeLessThanOrEqual(Math.min(18, spec.radius[1]))
    }
  })

  it('uses neutral queued ink in light and dark, and keeps dark fill aliased to its ink', () => {
    for (const id of ['light', 'dark']) {
      const tokens = definitions(`src/themes/${id}/tokens.css`)
      expect(tokens.get('queued')).toBe('var(--text-dim)')
    }
    // e2e/theme.spec.ts 的 P0 契约要求 dark 下除 warn 外 fill 必须别名同通道 ink，
    // 因此 dark 的 queued-fill 走 var(--queued)；light 的 fill 与 ok/danger/info 同理
    // 是手调的中性边界色，不受该契约约束。
    expect(definitions('src/themes/dark/tokens.css').get('queued-fill')).toBe('var(--queued)')
    expect(definitions('src/themes/light/tokens.css').get('queued-fill')).toBe('var(--border-strong)')

    const vapor = read('src/themes/vapor/tokens.css')
    expect(vapor).toContain('--queued:')
  })

  it('defines all three solid-shell fallback paths and consumes them in the shared sidebar', () => {
    const foundation = read('src/assets/foundation.css')
    const base = read('src/assets/base.css')
    const sidebar = base.match(/\.sidebar\s*\{([\s\S]*?)\}/)?.[1] ?? ''

    expect(foundation).toContain("html[data-surface-effects='reduced']")
    expect(foundation).toMatch(/@media\s*\(prefers-reduced-transparency:\s*reduce\)/)
    expect(foundation).toMatch(/@supports\s+not\s+\(\(backdrop-filter:\s*blur\(1px\)\)\s*or\s*\(-webkit-backdrop-filter:\s*blur\(1px\)\)\)/)
    expect(sidebar).toContain('background: var(--shell-bg')
    expect(sidebar).toContain('backdrop-filter: var(--shell-backdrop')
  })

  it('preserves stable theme ids and legacy aliases', () => {
    const registry = read('src/themes/registry.ts')
    expect(registry).toContain('nord: \'arctic\'')
    expect(registry).toContain('phosphor: \'crt-green\'')
    expect(readFileSync(resolve(themesRoot, 'light/manifest.ts'), 'utf8')).toContain("id: 'light'")
    expect(readFileSync(resolve(themesRoot, 'dark/manifest.ts'), 'utf8')).toContain("id: 'dark'")
  })
})
