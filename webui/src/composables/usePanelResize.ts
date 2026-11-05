// 右侧检查器宽度：拖拽 / 键盘微调 / clamp / 持久化。
//
// 规格 §2.2 收敛为固定区间 **300–420px、默认 340**（旧 280 / 55vw / 300 只作为
// 迁移值保留）。这里只放**纯逻辑 + 一份共享状态**：
//   · 纯函数（clamp / 解析 / 键盘步长）可独立单测，不依赖组件；
//   · 状态放在模块作用域：RightSidebar（面板本体）与 ChatView（会话列让位）
//     必须看到同一个宽度，否则拖宽面板而会话列不动。
//
// 为什么不再按视口比例封顶：并排 / 模态由 `chatColumnLayout` 用
// `shellSplitThreshold(当前面板宽)` 判定；模态面板由 CSS 按 `100vw - 48px`
// 收窄。宽度偏好本身不再因窗口变小而覆写。
import { computed, ref, type ComputedRef, type Ref } from 'vue'

const WIDTH_KEY = 'marguerite.layout.rightPanelWidth'
export const RIGHT_PANEL_WIDTH_KEY = WIDTH_KEY
export const RIGHT_PANEL_MIN_WIDTH = 300
export const RIGHT_PANEL_MAX_WIDTH = 420
export const RIGHT_PANEL_DEFAULT_WIDTH = 340
export const RIGHT_PANEL_KEYBOARD_STEP = 24

function clampWidth(value: number): number {
  if (!Number.isFinite(value)) return RIGHT_PANEL_DEFAULT_WIDTH
  return Math.min(
    RIGHT_PANEL_MAX_WIDTH,
    Math.max(RIGHT_PANEL_MIN_WIDTH, Math.round(value)),
  )
}

/** 固定上限 420px（保留函数名给既有调用方，避免第二套常量）。 */
export function rightPanelMaxWidth(): number {
  return RIGHT_PANEL_MAX_WIDTH
}

/** 把任意输入收敛到 [300, 420]；NaN / 无穷大回落到默认 340。 */
export function clampRightPanelWidth(value: number): number {
  return clampWidth(value)
}

/** localStorage 原始值 → 合法宽度（缺省 / 脏数据都回落到默认宽度）。 */
export function parseRightPanelWidth(raw: string | null): number {
  if (raw === null || raw.trim() === '') return RIGHT_PANEL_DEFAULT_WIDTH
  const parsed = Number(raw)
  return clampWidth(parsed)
}

function safeStorage(): Storage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage
  } catch {
    // 隐私模式 / 被禁用的存储：读写都静默跳过，宽度仍在本会话内生效。
    return null
  }
}

/** 读取持久化宽度。 */
export function readRightPanelWidth(): number {
  let raw: string | null = null
  try {
    raw = safeStorage()?.getItem(WIDTH_KEY) ?? null
  } catch {
    raw = null
  }
  return parseRightPanelWidth(raw)
}

/** 写入持久化宽度（失败不抛：宽度已在内存里生效，不该阻塞交互）。 */
export function persistRightPanelWidth(width: number): void {
  try {
    safeStorage()?.setItem(WIDTH_KEY, String(Math.round(width)))
  } catch {
    /* 忽略：持久化只是跨会话记忆 */
  }
}

/**
 * 键盘微调：分隔线左侧是会话列、右侧是面板。
 * ← 让分隔线左移 → 面板变宽；→ 反之。其它按键返回 null（交给浏览器）。
 */
export function widthAfterKey(width: number, key: string): number | null {
  if (key === 'ArrowLeft') return clampWidth(width + RIGHT_PANEL_KEYBOARD_STEP)
  if (key === 'ArrowRight') return clampWidth(width - RIGHT_PANEL_KEYBOARD_STEP)
  return null
}

/* ─── 共享状态（模块作用域单例，见文件头说明） ─── */
const width = ref(readRightPanelWidth())
const resizing = ref(false)
let dragOrigin: { startX: number; startWidth: number } | null = null

function onResizeMove(event: PointerEvent): void {
  if (!dragOrigin) return
  // 面板贴右侧：指针往左（clientX 变小）→ 面板变宽。
  const delta = dragOrigin.startX - event.clientX
  width.value = clampWidth(dragOrigin.startWidth + delta)
}

function endResize(): void {
  if (!dragOrigin) return
  dragOrigin = null
  resizing.value = false
  window.removeEventListener('pointermove', onResizeMove, { capture: true })
  // 松手才落盘：拖动过程中每帧写 localStorage 既慢又没必要。
  persistRightPanelWidth(width.value)
}

export interface PanelResizeApi {
  width: Ref<number>
  maxWidth: ComputedRef<number>
  resizing: Ref<boolean>
  startResize: (event: PointerEvent) => void
  onResizeKeydown: (event: KeyboardEvent) => void
  setWidth: (next: number) => void
}

/** 右侧检查器宽度控制器（RightSidebar 与 ChatView 共享同一份状态）。 */
export function usePanelResize(): PanelResizeApi {
  function setWidth(next: number): void {
    width.value = clampWidth(next)
    persistRightPanelWidth(width.value)
  }

  function startResize(event: PointerEvent): void {
    // 只认主键；右键/中键不进入拖拽（右键另有菜单语义）。
    if (event.button !== 0) return
    event.preventDefault()
    dragOrigin = { startX: event.clientX, startWidth: width.value }
    resizing.value = true
    window.addEventListener('pointermove', onResizeMove, { capture: true })
    window.addEventListener('pointerup', endResize, { once: true, capture: true })
    window.addEventListener('pointercancel', endResize, { once: true, capture: true })
  }

  function onResizeKeydown(event: KeyboardEvent): void {
    const next = widthAfterKey(width.value, event.key)
    if (next === null) return
    event.preventDefault()
    setWidth(next)
  }

  return {
    width,
    maxWidth: computed(() => RIGHT_PANEL_MAX_WIDTH),
    resizing,
    startResize,
    onResizeKeydown,
    setWidth,
  }
}
