/**
 * 应用级层级 token 的 TS 出口（供内联样式 / 测试 / 后续 A4 复用）。
 *
 * 数值不在这里重复定义：CSS 变量定义在 `styles/layers.css`，本文件只导出
 * `var(--layer-*)` 字符串，保证 CSS 与 TS 永远只有一个真源。
 *
 * 使用方式：
 *   import { LAYER } from '@/styles/layers'
 *   style="{ zIndex: LAYER.pet }"   // => z-index: var(--layer-pet)
 *
 * 分层顺序见 `layers.css` 顶部注释表：content < aux < workbench < pet <
 * drawer < modal < boot。
 */
export const LAYER = {
  content: 'var(--layer-content)',
  aux: 'var(--layer-aux)',
  workbench: 'var(--layer-workbench)',
  pet: 'var(--layer-pet)',
  petMenu: 'var(--layer-pet-menu)',
  drawerScrim: 'var(--layer-drawer-scrim)',
  drawer: 'var(--layer-drawer)',
  drawerMenu: 'var(--layer-drawer-menu)',
  modalScrim: 'var(--layer-modal-scrim)',
  modal: 'var(--layer-modal)',
  modalTop: 'var(--layer-modal-top)',
  toast: 'var(--layer-toast)',
  contextMenu: 'var(--layer-context-menu)',
  tip: 'var(--layer-tip)',
  boot: 'var(--layer-boot)',
} as const

export type LayerName = keyof typeof LAYER
