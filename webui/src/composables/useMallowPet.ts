// useMallowPet.ts — Mallow 桌宠的状态机与窗口行为（纯逻辑层，不依赖 Tauri）。
//
// 状态：staged，未推送，未在真实桌面跑过；Rust 侧见 gui/src-tauri/src/mallow_pet.rs（未编译）。
// 设计见 `mallow-pet-design-2026-11-30.md`。
//
// 诚实规则（全任务质量门，见 REVIEW.md §8）：
// - 娃娃只映射真实 Agent 事件。没有事件时就是待机（idle），绝不凭空
//   摆出 thinking / working / done；不知道的事件原样忽略，不抛错、不改状态。
// - done / celebrating 是真实事件到达后的短暂呈现（各 dwell 后回 idle），
//   不是“任务完成了”的伪造：dwell 只是表情停留，不是二次断言。
// - error 是粘性的：一直停到下一个真实事件或用户手动清除，不自动“好起来”。
// - 勿扰（DND）期间事件直接丢弃、不排队、不补发：勿扰结束不会凭空
//   补一个过期的 working 出来。
// - 本文件不调任何 Tauri 命令、不发任何网络请求。原生拖拽 / 窗口显隐
//   由组件层经 `window.__TAURI__` 探测后调用，失败即退回 JS 兜底。

import { computed, ref } from 'vue'
import type { ComputedRef, Ref } from 'vue'
import type { DollState } from '../components/marguerite/DollCompanion.vue'
import type { ModeId } from '../components/marguerite/tokens'

export const MALLOW_PET_STORAGE_KEY = 'marguerite.mallow-pet.prefs.v1'

export const MALLOW_PET_WINDOW_WIDTH = 168
export const MALLOW_PET_WINDOW_HEIGHT = 208
export const MALLOW_PET_SNAP_THRESHOLD_PX = 16
export const MALLOW_PET_EDGE_MARGIN_PX = 24
export const MALLOW_PET_DONE_DWELL_MS = 4000
export const MALLOW_PET_CELEBRATE_DWELL_MS = 3000

export const MALLOW_PET_MODES: readonly ModeId[] = ['video', 'coding', 'office', 'home']

export const MALLOW_PET_STATE_LABELS: Record<DollState, string> = {
  idle: '待机',
  listening: '倾听中',
  thinking: '思考中',
  working: '工作中',
  done: '已完成',
  error: '出错了',
  celebrating: '庆祝',
}

/** 宿主喂给桌宠的真实 Agent 事件。来源只能是主窗口 / 网关的真实任务流。 */
export type MallowPetAgentEventType =
  | 'agent-listening'
  | 'agent-thinking'
  | 'agent-working'
  | 'agent-done'
  | 'agent-error'
  | 'agent-celebrated'
  | 'agent-idle'

export interface MallowPetAgentEvent {
  type: MallowPetAgentEventType
  /** 触发事件的任务 id（有则透传展示，无则不编）。 */
  taskId?: string
  /** 真实错误 / 完成信息原文；无则不展示，不编造文案。 */
  message?: string
  /** 事件到达的 ISO 时间戳（宿主给，没有就用收到时的时间，不伪造）。 */
  at?: string
}

export interface MallowPetAgentEventOutcome {
  /** 事件是否被接受并改变（或确认）了娃娃状态。 */
  applied: boolean
  /** 未接受时的原因；接受时为 null。 */
  reason: string | null
  /** 接受后的娃娃状态；未接受时为应用前的状态。 */
  state: DollState
}

const EVENT_TO_STATE: Record<MallowPetAgentEventType, DollState> = {
  'agent-listening': 'listening',
  'agent-thinking': 'thinking',
  'agent-working': 'working',
  'agent-done': 'done',
  'agent-error': 'error',
  'agent-celebrated': 'celebrating',
  'agent-idle': 'idle',
}

export interface PetPosition {
  x: number
  y: number
}

export interface PetViewport {
  width: number
  height: number
}

export interface MallowPetPreferences {
  visible: boolean
  position: PetPosition | null
  mode: ModeId
  dnd: boolean
}

export const DEFAULT_MALLOW_PET_PREFERENCES: MallowPetPreferences = {
  visible: true,
  position: null,
  mode: 'home',
  dnd: false,
}

function isModeId(value: unknown): value is ModeId {
  return (
    typeof value === 'string' &&
    (MALLOW_PET_MODES as readonly string[]).includes(value)
  )
}

function isFinitePosition(value: unknown): value is PetPosition {
  if (typeof value !== 'object' || value === null) return false
  const p = value as { x?: unknown; y?: unknown }
  return typeof p.x === 'number' && Number.isFinite(p.x) && typeof p.y === 'number' && Number.isFinite(p.y)
}

/** 读偏好：localStorage 不可用 / JSON 损坏 / 字段非法时逐项回退默认值，绝不抛错。 */
export function loadMallowPetPreferences(
  storage: Pick<Storage, 'getItem'> | null | undefined = defaultStorage(),
): MallowPetPreferences {
  const fallback = { ...DEFAULT_MALLOW_PET_PREFERENCES }
  if (!storage) return fallback
  let raw: string | null = null
  try {
    raw = storage.getItem(MALLOW_PET_STORAGE_KEY)
  } catch {
    return fallback
  }
  if (raw === null) return fallback
  let parsed: unknown
  try {
    parsed = JSON.parse(raw)
  } catch {
    return fallback
  }
  if (typeof parsed !== 'object' || parsed === null) return fallback
  const p = parsed as Partial<MallowPetPreferences>
  return {
    visible: typeof p.visible === 'boolean' ? p.visible : fallback.visible,
    position: isFinitePosition(p.position) ? { x: p.position.x, y: p.position.y } : fallback.position,
    mode: isModeId(p.mode) ? p.mode : fallback.mode,
    dnd: typeof p.dnd === 'boolean' ? p.dnd : fallback.dnd,
  }
}

/** 写偏好：localStorage 不可用时静默跳过（桌宠仍能用，只是下次不记得偏好）。 */
export function saveMallowPetPreferences(
  prefs: MallowPetPreferences,
  storage: Pick<Storage, 'setItem'> | null | undefined = defaultStorage(),
): boolean {
  if (!storage) return false
  try {
    storage.setItem(MALLOW_PET_STORAGE_KEY, JSON.stringify(prefs))
    return true
  } catch {
    return false
  }
}

function defaultStorage(): Storage | null {
  try {
    if (typeof window !== 'undefined' && window.localStorage) return window.localStorage
  } catch {
    return null
  }
  return null
}

/** 缺省位置：屏幕（视口）右下角，避开边缘 24px；无视口信息时回退 (640, 480)。 */
export function defaultPetPosition(viewport: PetViewport | null | undefined): PetPosition {
  if (!viewport || viewport.width <= 0 || viewport.height <= 0) return { x: 640, y: 480 }
  return {
    x: Math.max(0, viewport.width - MALLOW_PET_WINDOW_WIDTH - MALLOW_PET_EDGE_MARGIN_PX),
    y: Math.max(0, viewport.height - MALLOW_PET_WINDOW_HEIGHT - MALLOW_PET_EDGE_MARGIN_PX),
  }
}

/** 把位置夹在视口内（窗口不许一半跑出屏幕）。纯函数，可无组件单测。 */
export function clampPetPosition(pos: PetPosition, viewport: PetViewport): PetPosition {
  return {
    x: Math.min(Math.max(0, pos.x), Math.max(0, viewport.width - MALLOW_PET_WINDOW_WIDTH)),
    y: Math.min(Math.max(0, pos.y), Math.max(0, viewport.height - MALLOW_PET_WINDOW_HEIGHT)),
  }
}

/** 贴边：离某条边 ≤16px 就吸过去。纯函数，可无组件单测。 */
export function snapPetPosition(pos: PetPosition, viewport: PetViewport): PetPosition {
  const clamped = clampPetPosition(pos, viewport)
  const maxX = Math.max(0, viewport.width - MALLOW_PET_WINDOW_WIDTH)
  const maxY = Math.max(0, viewport.height - MALLOW_PET_WINDOW_HEIGHT)
  let { x, y } = clamped
  if (x <= MALLOW_PET_SNAP_THRESHOLD_PX) x = 0
  else if (maxX - x <= MALLOW_PET_SNAP_THRESHOLD_PX) x = maxX
  if (y <= MALLOW_PET_SNAP_THRESHOLD_PX) y = 0
  else if (maxY - y <= MALLOW_PET_SNAP_THRESHOLD_PX) y = maxY
  return { x, y }
}

export interface UseMallowPetOptions {
  /** 初始模式（偏好里有则偏好优先，见组件层）。 */
  mode?: ModeId
  /** 初始位置（偏好里有则偏好优先）。 */
  position?: PetPosition | null
  /** 初始视口（用于缺省位置与贴边计算；无则用 window 尺寸）。 */
  viewport?: PetViewport | null
  /** 注入 storage，便于测试；默认 window.localStorage。 */
  storage?: Pick<Storage, 'getItem' | 'setItem'> | null
}

export interface UseMallowPet {
  dollState: Ref<DollState>
  mode: Ref<ModeId>
  visible: Ref<boolean>
  dnd: Ref<boolean>
  position: Ref<PetPosition>
  dragging: Ref<boolean>
  statusText: ComputedRef<string>
  /** 最近一次被接受的真实事件；DND 丢弃的事件不进这里。 */
  lastEvent: Ref<MallowPetAgentEvent | null>
  applyAgentEvent: (event: MallowPetAgentEvent | null | undefined) => MallowPetAgentEventOutcome
  clearError: () => boolean
  setMode: (mode: ModeId | unknown) => boolean
  setDnd: (dnd: boolean) => void
  hidePet: () => void
  restorePet: () => void
  persistPreferences: () => boolean
  beginDrag: (clientX: number, clientY: number) => boolean
  updateDrag: (clientX: number, clientY: number, viewport?: PetViewport | null) => PetPosition | null
  endDrag: (viewport?: PetViewport | null) => PetPosition
  dispose: () => void
}

function currentViewport(fallback: PetViewport | null | undefined): PetViewport {
  if (fallback && fallback.width > 0 && fallback.height > 0) return fallback
  if (typeof window !== 'undefined') {
    return { width: window.innerWidth, height: window.innerHeight }
  }
  return { width: 0, height: 0 }
}

export function useMallowPet(options: UseMallowPetOptions = {}): UseMallowPet {
  const storage = options.storage === undefined ? defaultStorage() : options.storage
  const saved = loadMallowPetPreferences(storage ?? undefined)

  const dollState = ref<DollState>('idle')
  // 模式优先级：宿主显式传入的 mode（主窗口当前模式）优先；不传时用
  // 桌宠自己记住的偏好（独立 pet 窗口 /mallow-pet 下生效）。
  const mode = ref<ModeId>(options.mode ?? saved.mode)
  const visible = ref<boolean>(saved.visible)
  const dnd = ref<boolean>(saved.dnd)
  const position = ref<PetPosition>(
    saved.position ?? options.position ?? defaultPetPosition(options.viewport),
  )
  const dragging = ref(false)
  const lastEvent = ref<MallowPetAgentEvent | null>(null)

  const statusText = computed(() => {
    const label = MALLOW_PET_STATE_LABELS[dollState.value]
    if (dnd.value) return `Mallow：${label}（勿扰中）`
    return `Mallow：${label}`
  })

  let dwellTimer: ReturnType<typeof setTimeout> | null = null
  let dragOffset: PetPosition | null = null

  function clearDwellTimer(): void {
    if (dwellTimer !== null) {
      clearTimeout(dwellTimer)
      dwellTimer = null
    }
  }

  /** 新事件到达即清掉旧的 dwell 计时；done/celebrating 到期回 idle。 */
  function armDwell(ms: number): void {
    clearDwellTimer()
    dwellTimer = setTimeout(() => {
      dwellTimer = null
      // 只有仍停在 dwell 状态时才回 idle：期间若来了新事件，计时器已被清掉，
      // 这里不会把新状态误写回 idle。
      if (dollState.value === 'done' || dollState.value === 'celebrating') {
        dollState.value = 'idle'
      }
    }, ms)
  }

  function persistPreferences(): boolean {
    return saveMallowPetPreferences(
      { visible: visible.value, position: { ...position.value }, mode: mode.value, dnd: dnd.value },
      storage ?? undefined,
    )
  }

  function applyAgentEvent(event: MallowPetAgentEvent | null | undefined): MallowPetAgentEventOutcome {
    if (!event || typeof event.type !== 'string' || !(event.type in EVENT_TO_STATE)) {
      return { applied: false, reason: 'unknown-event-ignored', state: dollState.value }
    }
    if (dnd.value) {
      return { applied: false, reason: 'do-not-disturb', state: dollState.value }
    }
    clearDwellTimer()
    const next = EVENT_TO_STATE[event.type as MallowPetAgentEventType]
    dollState.value = next
    lastEvent.value = { ...event }
    if (next === 'done') armDwell(MALLOW_PET_DONE_DWELL_MS)
    if (next === 'celebrating') armDwell(MALLOW_PET_CELEBRATE_DWELL_MS)
    return { applied: true, reason: null, state: next }
  }

  /** 用户手动清除 error 展示（点菜单“知道了”）。这只是清掉展示，
   *  不是“任务好了”：下一次真实事件来之前娃娃回到待机，不伪造完成。 */
  function clearError(): boolean {
    if (dollState.value !== 'error') return false
    clearDwellTimer()
    dollState.value = 'idle'
    return true
  }

  /** 非法模式直接拒绝、保持原模式，不抛错。 */
  function setMode(next: ModeId | unknown): boolean {
    if (!isModeId(next)) return false
    if (mode.value === next) return true
    mode.value = next
    persistPreferences()
    return true
  }

  function setDnd(next: boolean): void {
    dnd.value = next
    if (next) {
      // 进勿扰立即静止：清掉 dwell、回到待机；进行中的事件不补发。
      clearDwellTimer()
      dollState.value = 'idle'
    }
    persistPreferences()
  }

  function hidePet(): void {
    visible.value = false
    persistPreferences()
  }

  function restorePet(): void {
    visible.value = true
    persistPreferences()
  }

  /** JS 兜底拖拽（无 Tauri 时 / 原生拖拽失败时）。原生路径见组件层 tryNativeDrag。 */
  function beginDrag(clientX: number, clientY: number): boolean {
    if (!visible.value) return false
    dragging.value = true
    dragOffset = { x: clientX - position.value.x, y: clientY - position.value.y }
    return true
  }

  function updateDrag(clientX: number, clientY: number, viewport?: PetViewport | null): PetPosition | null {
    if (!dragging.value || !dragOffset) return null
    const vp = currentViewport(viewport ?? options.viewport)
    const next = snapPetPosition(
      { x: clientX - dragOffset.x, y: clientY - dragOffset.y },
      vp.width > 0 ? vp : { width: 1920, height: 1080 },
    )
    position.value = next
    return { ...next }
  }

  function endDrag(viewport?: PetViewport | null): PetPosition {
    dragging.value = false
    dragOffset = null
    const vp = currentViewport(viewport ?? options.viewport)
    if (vp.width > 0) position.value = snapPetPosition(position.value, vp)
    persistPreferences()
    return { ...position.value }
  }

  function dispose(): void {
    clearDwellTimer()
    dragging.value = false
    dragOffset = null
  }

  return {
    dollState,
    mode,
    visible,
    dnd,
    position,
    dragging,
    statusText,
    lastEvent,
    applyAgentEvent,
    clearError,
    setMode,
    setDnd,
    hidePet,
    restorePet,
    persistPreferences,
    beginDrag,
    updateDrag,
    endDrag,
    dispose,
  }
}
