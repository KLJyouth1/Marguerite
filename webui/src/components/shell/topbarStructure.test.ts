// @vitest-environment node
/**
 * Regression guard for the topbar child count that caused the title-bar outage.
 *
 * `.topbar--chat` is a GRID whose four columns were declared for exactly four
 * children. Adding an extra in-flow child made `.topbar-right` auto-place onto
 * an implicit second row, which dropped the window controls below the bar where
 * the chat banner covered them — the `/chat`-only disappearance QA reported.
 *
 * This asserts the source-level invariant directly: the `<header class="topbar">`
 * block must expose exactly four in-flow element children, and any topbar-level
 * addition must be absolutely positioned or gated so it cannot take a grid cell.
 *
 * Geometry still needs a real window; this only locks the structural cause.
 */
import { describe, it, expect } from 'vitest'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { parse as parseSfc, compileTemplate } from '@vue/compiler-sfc'

// Parse the real component with Vue's own compiler, so the assertion runs against
// App.vue's actual AST (comment removal, attribute quoting and nesting included)
// rather than a hand-rolled tag scanner or a fixture that could drift.
const source = readFileSync(resolve(process.cwd(), 'src/App.vue'), 'utf8')
const { descriptor } = parseSfc(source)
const template = descriptor.template!.content

// `compileTemplate` walks the template into a program AST (the bare template
// parser exposes none). Pass only the template block, otherwise the AST is
// wrapped in a synthetic <template> root.
const { ast } = compileTemplate({
  source: template,
  filename: 'App.vue',
  id: 'app-topbar-guard',
})

interface AstNode {
  type: number
  tag: string
  children?: AstNode[]
  /** v-if nodes (type 9) carry branches; each branch is type 10. */
  branches?: AstNode[]
  condition?: { content?: string }
  loc?: { source?: string }
}

/** Depth-first search for the first `<header>` in the template AST. */
function findTag(node: AstNode, tag: string): AstNode | null {
  if (node.type === 1 && node.tag === tag) return node
  for (const child of node.children ?? []) {
    const hit: AstNode | null = findTag(child, tag)
    if (hit) return hit
  }
  return null
}

/**
 * `v-if`-gated elements compile to a type-9 IF node whose element lives in a
 * type-10 branch, so a pure `node.type === 1` filter silently drops them. That
 * was how the ModeBadge gate (`v-if="!isCompactTopbar"`) disappeared from the
 * child list. Expand the branch so the non-compact structure stays asserted.
 */
function nodeTags(node: AstNode): string[] {
  if (node.type === 1) return [node.tag]
  if (node.type === 9) {
    return (node.branches ?? []).flatMap(branch => (branch.children ?? []).flatMap(nodeTags))
  }
  return []
}

function allTags(node: AstNode): string[] {
  const out = node.type === 1 ? [node.tag] : []
  for (const child of node.children ?? []) out.push(...allTags(child))
  if (node.type === 9) {
    for (const branch of node.branches ?? []) out.push(...allTags(branch))
  }
  return out
}

function topbarChildren(): string[] {
  const header = findTag(ast as unknown as AstNode, 'header')
  if (!header) throw new Error('no <header> in App.vue template')
  return (header.children ?? [])
    .filter(node =>
      node.type === 1
      // The absolutely-positioned drag region is also a v-if node and must stay
      // out of the grid-participant list (CSS keeps it out of flow).
      || (node.type === 9 && !/topbar-drag-region/.test(node.loc?.source ?? '')),
    )
    .flatMap(nodeTags)
}

/** Find a v-if node anywhere under `root` whose branch condition matches. */
function findIfByCondition(root: AstNode, condition: string): AstNode | null {
  if (root.type === 9 && (root.branches ?? []).some(branch => branch.condition?.content === condition)) {
    return root
  }
  for (const child of root.children ?? []) {
    const hit = findIfByCondition(child, condition)
    if (hit) return hit
  }
  for (const branch of root.branches ?? []) {
    for (const child of branch.children ?? []) {
      const hit = findIfByCondition(child, condition)
      if (hit) return hit
    }
  }
  return null
}

const scopedCss = descriptor.styles[0]?.content ?? ''
const baseCss = readFileSync(resolve(process.cwd(), 'src/assets/base.css'), 'utf8')

describe('topbar structure', () => {
  it('exposes the four non-compact grid participants in declared column order', () => {
    // `.topbar--chat` declares `auto minmax(0,1fr) auto auto` — four columns for
    // four participants in the non-compact branch. A fifth grid-participating
    // child makes `.topbar-right` auto-place onto an implicit second row, which
    // is what pushed the window controls out of the bar on `/chat`.
    //
    // Compact (≤820) intentionally drops the standalone ModeBadge from the grid
    // and renders it inside the overflow menu instead, so that branch has three
    // participants; the fourth column simply collapses there.
    const children = topbarChildren()
    expect(children).toContain('TitleBarControls')
    expect(children.filter(tag => tag !== 'TitleBarControls')).toEqual([
      'div',      // .topbar-left
      'div',      // #app-route-header (Chat teleport target)
      'ModeBadge', // non-compact only; compact copy lives in the overflow menu
      'div',      // .topbar-right (app cluster)
    ])
  })

  it('gates the standalone ModeBadge to the non-compact branch', () => {
    expect(template).toMatch(/<ModeBadge\s+v-if="!isCompactTopbar"\s*\/>/)
  })

  it('renders the ModeBadge inside the compact topbar overflow menu', () => {
    const header = findTag(ast as unknown as AstNode, 'header')
    expect(header).not.toBeNull()
    const compactBranch = findIfByCondition(header!, '_ctx.isCompactTopbar')
    expect(compactBranch, 'compact topbar branch must exist').toBeTruthy()
    expect(allTags(compactBranch!)).toContain('ModeBadge')
  })

  it('marks the desktop-shell class so the app cluster can reserve room', () => {
    expect(template).toContain("'topbar--desktop-shell': isDesktopShell")
  })

  it('keeps the v-if drag region out of the grid flow', () => {
    expect(template).toContain('class="topbar-drag-region"')
    // Out of flow: takes no grid cell regardless of how wide the route actions get.
    expect(scopedCss).toMatch(/\.topbar-drag-region\s*\{[^}]*position:\s*absolute/)
    // …but always keeps real draggable pixels even when the band is squeezed.
    expect(scopedCss).toMatch(/\.topbar-drag-region\s*\{[^}]*min-width:\s*48px/)
  })

  it('pins the window controls to the corner, outside the app cluster', () => {
    // Direct <header> child (not nested in .topbar-right, which is a grid item)
    // and absolutely positioned so it can never wrap below the bar.
    expect(template).toMatch(/<TitleBarControls \/>[\s\S]{0,80}<\/header>/)
    const controlsCss = readFileSync(
      resolve(process.cwd(), 'src/components/shell/TitleBarControls.vue'),
      'utf8',
    )
    expect(controlsCss).toMatch(/\.title-bar-controls\s*\{[^}]*position:\s*absolute/)
    expect(controlsCss).toMatch(/\.title-bar-controls\s*\{[^}]*z-index:\s*21/)
  })

  it('exposes the 52/48/40 topbar tiers and drives chat height from the shell variable', () => {
    expect(baseCss).toMatch(/\.topbar--full\s*\{\s*--shell-topbar-h:\s*52px/)
    expect(baseCss).toMatch(/\.topbar--compact\s*\{\s*--shell-topbar-h:\s*48px/)
    expect(baseCss).toMatch(/\.topbar--ultra\s*\{\s*--shell-topbar-h:\s*40px/)
    expect(baseCss).toMatch(/\.topbar--chat\s*\{[^}]*height:\s*var\(--shell-topbar-h, 52px\)/)
  })

  it('stacks the topbar and its menus on layer tokens (no bare 20/60)', () => {
    expect(baseCss).toMatch(/\.topbar\s*\{[^}]*z-index:\s*var\(--layer-aux\)/)
    expect(baseCss).not.toMatch(/z-index:\s*20\s*;/)
    expect(baseCss).not.toMatch(/z-index:\s*60\s*;/)
  })
})