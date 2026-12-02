import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

import { describe, expect, it } from 'vitest'

// The pet surface is `position: fixed` at an explicit app-level z-index and is
// reachable from a shell route (/pet), so any app-level overlay that sits below
// it gets danced on: the pet floats over the panel and eats pointer events.
// settings-modal.spec.ts reproduced this on /settings — the Save button
// received the click 27 times and nothing happened.
//
// jsdom cannot stack real layers, so this pins the declarations instead. Read
// from disk (not `?raw`) and strip comments first: the guarded rules carry
// prose that quotes z-index values, which would otherwise satisfy the match
// even after the declaration is removed.
function loadCss(relativeUrl: string): string {
  return readFileSync(fileURLToPath(new URL(relativeUrl, import.meta.url)), 'utf8')
    .replace(/\r\n/g, '\n')
    .replace(/\/\*[\s\S]*?\*\//g, '')
}

function ruleBody(css: string, selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  const match = css.match(new RegExp(`^${escaped}\\s*\\{([\\s\\S]*?)\\}`, 'm'))
  return match ? match[1] : ''
}

// z-index 现在统一引用 styles/layers.css 的 token；测试解析 token 的实际数值，
// 既守住「显式层级」，也防止浮层绕过 token 写死数字。
const layersCss = loadCss('../../styles/layers.css')

function layerValue(name: string): number {
  const raw = layersCss.match(new RegExp(`--layer-${name}\\s*:\\s*(\\d+)`))?.[1] ?? ''
  return raw ? Number(raw) : Number.NaN
}

function zIndex(css: string, selector: string): number {
  const match = ruleBody(css, selector).match(/z-index\s*:\s*(?:var\(--layer-([a-z-]+)\)|(\d+))/)
  if (!match) return Number.NaN
  return match[2] ? Number(match[2]) : layerValue(match[1])
}

// 鲸鱼娘桌宠已删除（Mallow 独占）；层级契约跟着指向存活的桌宠外壳组件。
const petCss = loadCss('../marguerite/MallowPetWindow.vue')
const settingsCss = loadCss('./SettingsDialog.vue')
const logsCss = loadCss('../../views/LogsView.vue')

describe('app overlay layering contract', () => {
  const petZ = zIndex(petCss, '.pet-window')

  it('keeps the desktop pet layer explicit', () => {
    expect(Number.isNaN(petZ), '.pet-window needs an explicit z-index').toBe(false)
  })

  it('renders the settings modal above the desktop pet', () => {
    const overlayZ = zIndex(settingsCss, '.settings-overlay')
    expect(Number.isNaN(overlayZ), '.settings-overlay needs an explicit z-index').toBe(false)
    expect(overlayZ).toBeGreaterThan(petZ)
    // Shared modal band (ConfirmModal uses modal-top, view modals use modal);
    // anything below the view drawers would also fall under toasts and lose
    // its modality.
    expect(overlayZ).toBeGreaterThanOrEqual(layerValue('modal'))
  })

  it('renders the log detail drawer above the desktop pet', () => {
    const drawerZ = zIndex(logsCss, '.lg-detail-overlay')
    expect(Number.isNaN(drawerZ), '.lg-detail-overlay needs an explicit z-index').toBe(false)
    expect(drawerZ).toBeGreaterThan(petZ)
  })
})
