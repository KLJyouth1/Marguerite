/**
 * Unified hover affordance layer — `v-tip`.
 *
 * ## Why this exists (measured gap, not taste)
 *
 * Competitor audit on 2026-11-01 (screenshots in
 * `artifacts/competitive-ui-2026-11-01/`):
 *   · Trae's right icon rail waits ~400 ms, then pops a dark pill to the LEFT of
 *     the icon (observed: 「文件」「任务」).
 *   · WorkBuddy teaches its command surface with an inline 「/ 快速唤起技能」 hint.
 *   · Qoder, likewise, only unfolds a control's label on hover.
 *
 * Marguerite instead relies on native `title=` everywhere: ~1 s delay before the
 * OS tooltip appears, unstyleable, unreachable from the keyboard, and visually
 * out of step with the dark console. That is the gap this layer closes.
 *
 * ## Design rules (deliberately small)
 *
 * - One singleton `div.app-tip` on `document.body` — no Vue component, no
 *   `App.vue` structure change, no per-anchor DOM cost.
 * - Hover shows after 420 ms; keyboard `focusin` shows immediately (a tooltip
 *   that never appears for keyboard users is an accessibility bug, not a delay).
 * - Escape / scroll (capture) / pointerdown / mouseleave / focusout hide at once.
 * - Content is a string or `{ text, placement }`; empty values render nothing.
 * - Geometry comes from `@/composables/ui/tipPlacement` so the flip/clamp rules
 *   are unit-tested without a browser.
 * - Motion touches only `opacity` + `translateY(2px)`, using the shared
 *   `--dur-fast` / `--ease-standard` vocabulary; `prefers-reduced-motion` drops
 *   the displacement and keeps the fade.
 */

import type { ObjectDirective } from 'vue'

import { placeTip, type TipPlacementSide } from '@/composables/ui/tipPlacement'

export const TIP_SHOW_DELAY_MS = 420

const TIP_NODE_ID = 'app-tip'
const TIP_NODE_CLASS = 'app-tip'
const TIP_STYLE_ID = 'app-tip-style'
const RUNTIME_KEY = '__margueriteTipLayer__'

/** `v-tip="'Copy'"` or `v-tip="{ text: 'Copy', placement: 'left' }"`. */
export interface TipValue {
  text: string
  placement?: TipPlacementSide
}

export type TipBindingValue = string | TipValue

interface TipState {
  text: string
  preferred: TipPlacementSide
  timer: ReturnType<typeof setTimeout> | null
}

interface TipHandlers {
  enter: () => void
  leave: () => void
  focusIn: () => void
  focusOut: () => void
}

interface TipRuntime {
  node: HTMLDivElement
  active: HTMLElement | null
  bindings: WeakMap<HTMLElement, TipState>
  handlers: WeakMap<HTMLElement, TipHandlers>
  /** 当前胶囊停留期间跟踪锚点位移的 rAF id（布局重排后重新贴靠）。 */
  frame: number | null
  /** 上一次定位使用的锚点矩形，用于判断是否发生了布局位移。 */
  anchorRect: { x: number; y: number; width: number; height: number } | null
}

// 颜色/圆角/字号/间距全部走既有 token（check-webui-colors 的纪律），动效只碰
// opacity 与 translateY(2px)，时长/缓动只用 --dur-fast / --ease-standard。
const TIP_STYLE = `
.app-tip {
  position: fixed;
  top: 0;
  left: 0;
  z-index: var(--layer-tip);
  max-width: 240px;
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: var(--bg-elevated);
  color: var(--text);
  font-size: var(--fs-xs);
  line-height: 1.35;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  pointer-events: none;
  opacity: 0;
  transform: translateY(2px);
  transition:
    opacity var(--dur-fast) var(--ease-standard),
    transform var(--dur-fast) var(--ease-standard);
  will-change: opacity, transform;
}
.app-tip[data-visible='true'] {
  opacity: 1;
  transform: translateY(0);
}
@media (prefers-reduced-motion: reduce) {
  .app-tip {
    transform: none;
    transition: opacity var(--dur-fast) var(--ease-standard);
  }
  .app-tip[data-visible='true'] {
    transform: none;
  }
}
`

function getRuntime(): TipRuntime | null {
  const g = globalThis as unknown as Record<string, unknown>
  return (g[RUNTIME_KEY] as TipRuntime | undefined) ?? null
}

/**
 * Appends the singleton tip node (once) and the document-level dismissers.
 * Idempotent across HMR re-evaluations: the runtime lives on `globalThis`, so a
 * re-imported module reuses the same node instead of stacking a second pill.
 */
export function installTipLayer(): void {
  if (typeof document === 'undefined' || !document.body) return

  const existing = getRuntime()
  if (existing) {
    // A test reset (or a host that rewrote <body>) can detach the node; put the
    // same instance back rather than creating a duplicate.
    if (!existing.node.isConnected) {
      existing.node.textContent = ''
      existing.node.dataset.visible = 'false'
      document.body.appendChild(existing.node)
    }
    return
  }

  if (!document.getElementById(TIP_STYLE_ID)) {
    const style = document.createElement('style')
    style.id = TIP_STYLE_ID
    style.textContent = TIP_STYLE
    document.head.appendChild(style)
  }

  const node = document.createElement('div')
  node.id = TIP_NODE_ID
  node.className = TIP_NODE_CLASS
  node.setAttribute('role', 'tooltip')
  node.dataset.visible = 'false'
  node.dataset.placement = 'top'
  document.body.appendChild(node)

  const runtime: TipRuntime = {
    node,
    active: null,
    bindings: new WeakMap(),
    handlers: new WeakMap(),
    frame: null,
    anchorRect: null,
  }
  ;(globalThis as unknown as Record<string, unknown>)[RUNTIME_KEY] = runtime

  // Capture-phase listeners: a scroll inside any nested pane, or a pointerdown
  // that starts an interaction elsewhere, must dismiss the pill immediately.
  document.addEventListener('keydown', onKeydown, true)
  document.addEventListener('scroll', onDismiss, true)
  document.addEventListener('pointerdown', onDismiss, true)
  window.addEventListener('resize', onResize)
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape') dismissActive()
}

function onDismiss(): void {
  dismissActive()
}

function onResize(): void {
  const runtime = getRuntime()
  if (!runtime || !runtime.active) return
  const state = runtime.bindings.get(runtime.active)
  if (state) positionTip(runtime, runtime.active, state)
}

/** Appends our id to `aria-describedby` without clobbering an existing value. */
function syncDescribedBy(el: HTMLElement, attached: boolean): void {
  const existing = el.getAttribute('aria-describedby')
  const ids = existing ? existing.split(/\s+/).filter(Boolean) : []
  if (attached) {
    if (!ids.includes(TIP_NODE_ID)) {
      el.setAttribute('aria-describedby', [...ids, TIP_NODE_ID].join(' '))
    }
    return
  }
  if (!existing) return
  const next = ids.filter((id) => id !== TIP_NODE_ID)
  if (next.length > 0) el.setAttribute('aria-describedby', next.join(' '))
  else el.removeAttribute('aria-describedby')
}

/**
 * Mirrors the hint into `data-tip` so the text stays observable/assertable even
 * when the pill itself is not rendered (SSR, tests, no pointer). It is NOT a
 * replacement for `aria-describedby`: assistive tech reads the latter.
 */
function syncDataTip(el: HTMLElement, text: string): void {
  if (text) el.dataset.tip = text
  else delete el.dataset.tip
}

function rectEquals(
  a: NonNullable<TipRuntime['anchorRect']>,
  b: { left: number; top: number; width: number; height: number },
): boolean {
  return Math.abs(a.x - b.left) < 0.5
    && Math.abs(a.y - b.top) < 0.5
    && Math.abs(a.width - b.width) < 0.5
    && Math.abs(a.height - b.height) < 0.5
}

/**
 * 胶囊可见期间持续跟踪锚点：composer/工具栏这类表面会在悬停后继续重排
 * （状态带出现、折叠区展开、窗口缩放），只按 420 ms 时的旧矩形定位，
 * 胶囊就会停在按钮"曾经"的位置（实测偏出约一个按钮宽）。这里用 rAF
 * 逐帧比对锚点矩形，一旦位移就重新贴靠，不重放淡入避免闪烁。
 */
function trackAnchor(runtime: TipRuntime, el: HTMLElement, state: TipState): void {
  if (typeof requestAnimationFrame !== 'function') return
  if (runtime.active !== el || runtime.frame != null) return
  runtime.frame = requestAnimationFrame(function follow() {
    runtime.frame = null
    if (runtime.active !== el) return
    const rect = el.getBoundingClientRect()
    const previous = runtime.anchorRect
    if (!previous || !rectEquals(previous, rect)) {
      positionTip(runtime, el, state, false)
      return
    }
    trackAnchor(runtime, el, state)
  })
}

function stopTracking(runtime: TipRuntime): void {
  if (runtime.frame != null && typeof cancelAnimationFrame === 'function') {
    cancelAnimationFrame(runtime.frame)
  }
  runtime.frame = null
  runtime.anchorRect = null
}

function positionTip(
  runtime: TipRuntime,
  el: HTMLElement,
  state: TipState,
  reveal = true,
): void {
  const node = runtime.node
  node.textContent = state.text

  // Measure the real pill (text length changes its width); it is only hidden by
  // opacity, so offsetWidth/Height are valid here.
  const anchorRect = el.getBoundingClientRect()
  const result = placeTip({
    anchor: {
      x: anchorRect.left,
      y: anchorRect.top,
      width: anchorRect.width,
      height: anchorRect.height,
    },
    tip: { width: node.offsetWidth, height: node.offsetHeight },
    viewport: { width: window.innerWidth, height: window.innerHeight },
    preferred: state.preferred,
  })

  node.style.left = `${result.x}px`
  node.style.top = `${result.y}px`
  node.dataset.placement = result.placement
  runtime.anchorRect = {
    x: anchorRect.left,
    y: anchorRect.top,
    width: anchorRect.width,
    height: anchorRect.height,
  }
  trackAnchor(runtime, el, state)
  if (!reveal) return
  node.dataset.visible = 'false'
  // Force a reflow so the opacity/translate transition actually runs instead of
  // being coalesced into the same paint as the "hidden" state.
  void node.offsetWidth
  node.dataset.visible = 'true'
}

function showTip(el: HTMLElement): void {
  const runtime = getRuntime()
  if (!runtime) return
  const state = runtime.bindings.get(el)
  if (!state || state.text.length === 0) {
    dismissActive()
    return
  }
  if (runtime.active && runtime.active !== el) dismissActive()
  runtime.active = el
  syncDescribedBy(el, true)
  positionTip(runtime, el, state)
}

function dismissActive(): void {
  const runtime = getRuntime()
  if (!runtime) return
  stopTracking(runtime)
  if (runtime.active) syncDescribedBy(runtime.active, false)
  runtime.active = null
  runtime.node.dataset.visible = 'false'
}

function clearTimer(state: TipState | undefined): void {
  if (state?.timer) {
    clearTimeout(state.timer)
    state.timer = null
  }
}

function normalize(value: TipBindingValue | null | undefined): {
  text: string
  preferred: TipPlacementSide
} {
  if (typeof value === 'string') return { text: value.trim(), preferred: 'top' }
  if (value && typeof value === 'object' && typeof value.text === 'string') {
    return { text: value.text.trim(), preferred: value.placement ?? 'top' }
  }
  return { text: '', preferred: 'top' }
}

export const vTip: ObjectDirective<HTMLElement, TipBindingValue | null | undefined> = {
  created(el, binding) {
    installTipLayer()
    const runtime = getRuntime()
    if (!runtime) return

    const value = normalize(binding.value)
    const state: TipState = { text: value.text, preferred: value.preferred, timer: null }
    runtime.bindings.set(el, state)
    if (state.text) {
      syncDescribedBy(el, true)
      syncDataTip(el, state.text)
    }

    const enter = () => {
      const current = runtime.bindings.get(el)
      if (!current || current.text.length === 0) return
      clearTimer(current)
      current.timer = setTimeout(() => {
        current.timer = null
        showTip(el)
      }, TIP_SHOW_DELAY_MS)
    }
    const leave = () => {
      clearTimer(runtime.bindings.get(el))
      if (runtime.active === el) dismissActive()
    }
    const focusIn = () => {
      clearTimer(runtime.bindings.get(el))
      showTip(el)
    }
    const focusOut = () => {
      clearTimer(runtime.bindings.get(el))
      if (runtime.active === el) dismissActive()
    }

    runtime.handlers.set(el, { enter, leave, focusIn, focusOut })
    el.addEventListener('mouseenter', enter)
    el.addEventListener('mouseleave', leave)
    el.addEventListener('focusin', focusIn)
    el.addEventListener('focusout', focusOut)
  },

  // Vue applies the vnode's props AFTER the `created` hook, so wiring
  // `aria-describedby` there gets overwritten by the host's own attributes on
  // first mount. `mounted` is the first point where the DOM is final.
  mounted(el) {
    const runtime = getRuntime()
    const state = runtime?.bindings.get(el)
    if (state?.text) {
      syncDescribedBy(el, true)
      syncDataTip(el, state.text)
    }
  },

  updated(el, binding) {
    const runtime = getRuntime()
    const state = runtime?.bindings.get(el)
    if (!runtime || !state) return

    const value = normalize(binding.value)
    state.text = value.text
    state.preferred = value.preferred
    syncDataTip(el, state.text)

    if (state.text) {
      syncDescribedBy(el, true)
    } else {
      clearTimer(state)
      syncDescribedBy(el, false)
      if (runtime.active === el) dismissActive()
      return
    }
    if (runtime.active === el) positionTip(runtime, el, state)
  },

  beforeUnmount(el) {
    const runtime = getRuntime()
    if (!runtime) return

    clearTimer(runtime.bindings.get(el))
    const handlers = runtime.handlers.get(el)
    if (handlers) {
      el.removeEventListener('mouseenter', handlers.enter)
      el.removeEventListener('mouseleave', handlers.leave)
      el.removeEventListener('focusin', handlers.focusIn)
      el.removeEventListener('focusout', handlers.focusOut)
    }
    runtime.handlers.delete(el)
    runtime.bindings.delete(el)
    syncDataTip(el, '')

    if (runtime.active === el) {
      dismissActive()
    } else {
      syncDescribedBy(el, false)
    }
  },
}
