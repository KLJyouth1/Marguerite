// 瓣光系统 token 接入的「并存不改名」契约。
//
// P0 的硬要求有两条，且都容易被一次「顺手重构」破坏：
//   ① 新 token 只能**新增**：所有 `--mv-*` 之外的自定义属性名都算覆盖既有令牌；
//   ② 不触发 `design/tokens.json` 的三端同步门禁：那是一次独立评审的派生步骤，
//      本层不得把新原语塞进那份 SSOT。
// 另外把 `main.ts` 的加载顺序与外壳的三个接入点钉住，保证「可运行、可回退」
// （回退 = 删掉两行 import，而不是在十几处组件里找残留）。
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

import { describe, expect, it } from 'vitest'

const read = (relative: string) =>
  readFileSync(fileURLToPath(new URL(relative, import.meta.url)), 'utf8')

const tokensCss = read('./tokens-petal.css')
const shellCss = read('./petal-shell.css')
const mainTs = read('../main.ts')
const appVue = read('../App.vue')
const colorGuard = read('../../scripts/check-webui-colors.mjs')

describe('petal token layer is additive', () => {
  it('declares only --mv-* custom properties (never overrides an existing token)', () => {
    const declared = [...tokensCss.matchAll(/^\s*(--[\w-]+)\s*:/gm)].map((m) => m[1])
    expect(declared.length).toBeGreaterThan(40)
    const foreign = declared.filter((name) => !name.startsWith('--mv-'))
    expect(foreign, 'non --mv-* token definitions would override the existing ladder').toEqual([])
  })

  it('ships the primitives the shell and the avatar consume', () => {
    for (const token of [
      '--mv-ink-000',
      '--mv-chan-accent',
      '--mv-r-pill',
      '--mv-dur-fade',
      '--mv-dur-breath',
      '--mv-avatar-size-xs',
      '--mv-sigil-size',
      '--mv-mode-tone',
    ]) {
      expect(tokensCss).toContain(`${token}:`)
    }
  })

  it('keeps the design/tokens.json SSOT out of scope', () => {
    // 只以 --mv-* 并存：既不改名也不登记，三端同步门禁不受影响。
    // 注释里提到该文件是说明「不做什么」，因此先剥掉注释再看代码。
    const code = tokensCss.replace(/\/\*[\s\S]*?\*\//g, '')
    expect(code).not.toContain('tokens.json')
    expect(colorGuard).toContain("'/src/styles/tokens-petal.css'")
  })

  it('is loaded after base.css so it stacks instead of replacing', () => {
    const base = mainTs.indexOf("import './assets/base.css'")
    const petal = mainTs.indexOf("import './styles/tokens-petal.css'")
    const shell = mainTs.indexOf("import './styles/petal-shell.css'")
    expect(base).toBeGreaterThan(-1)
    expect(petal).toBeGreaterThan(base)
    expect(shell).toBeGreaterThan(petal)
  })

  it('never hardcodes colours in the shell layer', () => {
    const withoutComments = shellCss.replace(/\/\*[\s\S]*?\*\//g, '')
    expect(withoutComments).not.toMatch(/#[0-9a-fA-F]{3,8}\b/)
    expect(withoutComments).not.toMatch(/\brgba?\(/)
  })
})

describe('petal shell wiring', () => {
  it('drives the mode data attributes from the shared active mode', () => {
    expect(appVue).toContain(':data-mv-mode="mvMode"')
    expect(appVue).toContain(':data-mv-intensity="mvIntensity"')
    expect(appVue).toContain('modeSigilKeyFor(activeMode.value?.kind')
  })

  it('mounts the five-mode sigil in the topbar and the avatar in the sidebar footer', () => {
    expect(appVue).toContain('<ModeSigil class="topbar-sigil" />')
    expect(appVue).toContain('<AgentAvatar :state="agentAvatarState" size="xs" />')
    expect(shellCss).toContain('.sidebar-agent-status {')
  })
})
