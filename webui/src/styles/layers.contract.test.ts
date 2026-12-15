import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

import { describe, expect, it } from 'vitest'

// 应用级层级 token 的唯一真源在 layers.css；这里守住两件事：
// 1. 分层顺序（内容 < 辅助轨 < 工作台 < 桌宠 < 抽屉 < 弹窗 < Boot）不得被改乱；
// 2. 关键全局浮层必须引用 token，不能再写死数字（A4 会复用同一套 token）。
function loadCss(relativeUrl: string): string {
  return readFileSync(fileURLToPath(new URL(relativeUrl, import.meta.url)), 'utf8')
    .replace(/\r\n/g, '\n')
    .replace(/\/\*[\s\S]*?\*\//g, '')
}

function ruleBodies(css: string, selector: string): string[] {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  const pattern = new RegExp(`${escaped}\\s*\\{([\\s\\S]*?)\\}`, 'g')
  const bodies: string[] = []
  let match: RegExpExecArray | null
  while ((match = pattern.exec(css)) !== null) bodies.push(match[1])
  return bodies
}

function zIndexBodies(css: string, selector: string): string[] {
  return ruleBodies(css, selector).filter(body => /z-index\s*:/.test(body))
}

const layersCss = loadCss('./layers.css')
const baseCss = loadCss('../assets/base.css')
const bootCss = loadCss('../assets/boot.css')
const petCss = loadCss('../components/marguerite/MallowPetWindow.vue')
const settingsCss = loadCss('../components/settings/SettingsDialog.vue')
const modalShellCss = loadCss('../components/ModalShell.vue')
const confirmSource = readFileSync(fileURLToPath(new URL('../components/ConfirmModal.vue', import.meta.url)), 'utf8')
const toastCss = loadCss('../components/ToastHost.vue')
const contextCss = loadCss('../components/AppContextMenu.vue')
const bootOrchCss = loadCss('../components/boot/BootOrchestra.vue')
const paletteCss = loadCss('../components/CommandPalette.vue')
const quickOpenCss = loadCss('../components/FileQuickOpen.vue')
const provenanceCss = loadCss('../components/shell/ProvenanceDrawer.vue')
const chatSharedCss = loadCss('./chat-shared.css')
const controlCss = loadCss('./control-visual-system.css')
const attentionCss = loadCss('./attention-system.css')
const composeCss = loadCss('../components/channels/ChannelComposeSurface.vue')
const fileExplorerCss = loadCss('../components/chat/FileExplorerPanel.vue')
const workbenchMenuCss = loadCss('../components/workbench/WorkbenchAddMenu.vue')
const sidebarResizerCss = loadCss('../components/SidebarResizer.vue')
const contextBarCss = loadCss('../components/chat/ChatComposerContextBar.vue')
const chatViewCss = loadCss('../views/ChatView.vue')
const setupProviderCss = loadCss('../components/setup/SetupProviderPanel.vue')

function layerValue(name: string): number {
  const raw = layersCss.match(new RegExp(`--layer-${name}\\s*:\\s*(\\d+)`))?.[1] ?? ''
  return raw ? Number(raw) : Number.NaN
}

describe('layer token order', () => {
  it('keeps the canonical stacking order', () => {
    const order = ['content', 'aux', 'workbench', 'pet', 'drawer', 'modal', 'boot'] as const
    const values = order.map(layerValue)
    for (const [index, value] of values.entries()) {
      expect(Number.isNaN(value), `--layer-${order[index]} missing`).toBe(false)
      if (index > 0) expect(value).toBeGreaterThan(values[index - 1])
    }
  })

  it('keeps pet below drawers/modals and workbench below pet', () => {
    expect(layerValue('workbench')).toBeLessThan(layerValue('pet'))
    expect(layerValue('pet')).toBeLessThan(layerValue('drawer'))
    expect(layerValue('drawer')).toBeLessThan(layerValue('modal'))
    expect(layerValue('modal')).toBeLessThan(layerValue('boot'))
  })

  // A4 复用契约：模态抽屉 = 遮罩 + 面板；面板内浮层再高一层，但不越过弹窗。
  it('supports modal drawer + hamburger scrim ordering', () => {
    expect(layerValue('drawer-scrim')).toBeLessThan(layerValue('drawer'))
    expect(layerValue('drawer')).toBeLessThan(layerValue('drawer-menu'))
    expect(layerValue('drawer-menu')).toBeLessThan(layerValue('modal-scrim'))
    expect(layerValue('drawer')).toBeGreaterThan(layerValue('pet'))
  })
})

describe('app-level overlays reference layer tokens', () => {
  const surfaces = [
    ['base.css .sidebar', baseCss, '.sidebar', 'drawer'],
    ['base.css .sidebar-scrim', baseCss, '.sidebar-scrim', 'drawer-scrim'],
    ['base.css .mobile-tabbar', baseCss, '.mobile-tabbar', 'aux'],
    ['MallowPetWindow .pet-window', petCss, '.pet-window', 'pet'],
    ['MallowPetWindow .pet-menu', petCss, '.pet-menu', 'pet-menu'],
    ['SettingsDialog .settings-overlay', settingsCss, '.settings-overlay', 'modal'],
    ['ModalShell .modal-overlay', modalShellCss, '.modal-overlay', 'modal'],
    ['ModalShell .modal-shell--top', modalShellCss, '.modal-overlay.modal-shell--top', 'modal-top'],
    ['ToastHost .toast-host', toastCss, '.toast-host', 'toast'],
    ['AppContextMenu .ctx-menu', contextCss, '.ctx-menu', 'context-menu'],
    ['BootOrchestra .boot-orch', bootOrchCss, '.boot-orch', 'boot'],
    ['boot.css #mq-boot', bootCss, '#mq-boot', 'boot'],
    ['CommandPalette .cmdp-backdrop', paletteCss, '.cmdp-backdrop', 'modal-scrim'],
    ['FileQuickOpen .quick-open-backdrop', quickOpenCss, '.quick-open-backdrop', 'modal-scrim'],
    ['ProvenanceDrawer .prov-drawer', provenanceCss, '.prov-drawer', 'drawer'],
    ['chat-shared .deliv-overlay', chatSharedCss, '.deliv-overlay', 'drawer'],
    ['chat-shared .deliv-preview', chatSharedCss, '.deliv-preview', 'modal'],
    ['control-visual .sidebar-row-menu', controlCss, '.sidebar-row-menu', 'drawer-menu'],
    ['attention-system .attn-rail', attentionCss, '.attn-rail', 'aux'],
    ['ChannelComposeSurface .chc', composeCss, '.chc', 'modal'],
    ['FileExplorerPanel .fx-menu', fileExplorerCss, '.fx-menu', 'context-menu'],
    ['FileExplorerPanel .fx-dialog__backdrop', fileExplorerCss, '.fx-dialog__backdrop', 'modal'],
    ['WorkbenchAddMenu .wam--rail', workbenchMenuCss, '.wam--rail', 'workbench'],
    ['WorkbenchAddMenu .wam__menu--floating', workbenchMenuCss, '.wam__menu--floating', 'context-menu'],
    ['SidebarResizer .sidebar-resizer', sidebarResizerCss, '.sidebar-resizer', 'drawer-menu'],
    ['base.css .sidebar-more-popover', baseCss, '.sidebar-more-popover', 'drawer-menu'],
    ['base.css .sidebar-project-info-popover', baseCss, '.sidebar-project-info-popover', 'drawer-menu'],
    ['ChatComposerContextBar .ccc-remote-backdrop', contextBarCss, '.ccc-remote-backdrop', 'modal'],
    ['ChatView .aie-overlay', chatViewCss, '.aie-overlay', 'modal'],
    ['SetupProviderPanel .setup-provider-modal-overlay', setupProviderCss, '.setup-provider-modal-overlay', 'modal-top'],
  ] as const

  it('keeps ConfirmModal explicitly above view modals', () => {
    // SY-1（2026-12-03）：确认层改用独立 --layer-confirm，须仍高于视图弹窗(modal)
    // 与同用 modal-top 的编辑抽屉(modal-top)，否则破坏性确认被晚挂载抽屉盖住。
    expect(confirmSource).toContain('layer="confirm"')
    expect(layerValue('confirm')).toBeGreaterThan(layerValue('modal-top'))
    expect(layerValue('modal-top')).toBeGreaterThan(layerValue('modal'))
    expect(modalShellCss).toMatch(/modal-shell--confirm[\s\S]*?var\(--layer-confirm\)/)
  })

  it.each(surfaces)('%s uses var(--layer-*)', (_label, css, selector, token) => {
    const bodies = zIndexBodies(css, selector)
    expect(bodies.length, `missing z-index rule ${selector}`).toBeGreaterThan(0)
    for (const body of bodies) {
      expect(body).toMatch(new RegExp(`z-index\\s*:\\s*var\\(--layer-${token}\\)`))
      expect(body).not.toMatch(/z-index\s*:\s*\d+/)
    }
  })
})
