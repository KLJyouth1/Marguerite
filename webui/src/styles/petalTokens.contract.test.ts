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
const chatView = read('../views/ChatView.vue')
const assistantMessage = read('../components/chat/AssistantMessage.vue')
const agentRunStore = read('../stores/agentRun.ts')
const settingsExtensions = read('../components/settings/SettingsExtensionsPanel.vue')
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

  it('keeps the pet off the shell: only AgentAvatar carries the agent identity', () => {
    // 旧桌宠（Teleport 到 body 的常驻动画层）与侧栏宠物卡片不再挂在外壳上；
    // 组件、/pet 页面与悬浮窗能力保留，只是不再出现在外壳视觉里。
    expect(appVue).not.toContain('<DesktopPet')
    expect(appVue).not.toContain('<SidebarPetModule')
    expect(appVue).not.toContain("from '@/components/pet/")
  })

  it('replaces the topbar and message avatar slots with still-mode avatars', () => {
    // 顶栏常驻位：受「设置 → 宠物 → 顶栏状态头像」控制（v-if），仍走 still。
    expect(appVue).toContain('v-if="topbarAvatarVisible"')
    expect(appVue).toContain('class="topbar-agent-avatar"')
    // 消息信息位：已落定回合 + 实时流式气泡
    expect(assistantMessage).toContain('class="msg-ai-avatar"')
    expect(chatView).toContain('class="msg-ai-avatar"')
    // 副位一律 still：一个实例的双缓冲就占 2 个 video，同屏只允许一个解码宿主。
    const still = appVue.match(/motion="still"/g) ?? []
    expect(still).toHaveLength(1)
    expect(assistantMessage).toContain('motion="still"')
    expect(chatView).toContain('motion="still"')
  })

  it('keeps the pet toggle meaningful without touching the sidebar video', () => {
    // 开关走共享 composable 的键与判据，设置面板不得另写一份字面量。
    expect(appVue).toContain('useTopbarAvatarPref()')
    expect(settingsExtensions).toContain('readTopbarAvatarPref()')
    expect(settingsExtensions).toContain('TOPBAR_AVATAR_PREF_KEY')
    expect(settingsExtensions).not.toContain("'pet.desktopEnabled'")
    // 侧栏主状态视频（核心视觉）不经过这个开关。
    expect(appVue).toContain('<AgentAvatar :state="agentAvatarState" size="xs" />')
  })

  it('lifts the run lifecycle into a shared store without leaking the live-turn fence', () => {
    expect(agentRunStore).toContain("defineStore('agentRun'")
    // ChatView 是合法写入方（它本来就有权访问 live-turn）。
    expect(chatView).toContain('agentRunStore.applyRunStatus(')
    expect(chatView).toContain('onUnmounted(() => agentRunStore.reset())')
    // store 本身不得 import live-turn 的内部模块（check-architecture 的 import fence）。
    expect(agentRunStore).not.toMatch(/from '@\/composables\/chat\//)
    expect(agentRunStore).not.toMatch(/from '@\/utils\/chat\//)
  })
})
