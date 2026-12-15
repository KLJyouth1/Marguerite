import { computed, readonly, ref } from 'vue'

/**
 * 应用级「减少动效 / 低性能模式」偏好。
 *
 * 与 OS 的 `prefers-reduced-motion: reduce` 是两条独立的触发源，效果同一套：
 *  - CSS：`base.css` 的 `html[data-motion='reduced']` kill-switch 停掉过渡 / 动画 / 滚动；
 *  - JS：canvas 粒子、量子标、3D 场景等通过 `isMotionReduced()` 同时读属性与 OS 偏好。
 *
 * 默认 `full`；只认 `'reduced'` / `'full'` 两个值，未知持久化值回落 `full`，不猜。
 */
export const MOTION_STORAGE_KEY = 'marguerite.motionMode'
export const MOTION_ATTRIBUTE = 'data-motion'
export type MotionMode = 'full' | 'reduced'

function storage(): Storage | null {
  try {
    return globalThis.localStorage ?? null
  } catch (error) {
    console.warn('读取本地存储失败，动效偏好回落到默认值：', error)
    return null
  }
}

function readStoredMode(): MotionMode {
  try {
    return storage()?.getItem(MOTION_STORAGE_KEY) === 'reduced' ? 'reduced' : 'full'
  } catch (error) {
    console.warn('读取动效偏好失败，回落到 full：', error)
    return 'full'
  }
}

const mode = ref<MotionMode>(readStoredMode())
const reduced = computed(() => mode.value === 'reduced')

function applyRootAttribute(next: MotionMode): void {
  if (typeof document === 'undefined') return
  document.documentElement.setAttribute(MOTION_ATTRIBUTE, next === 'reduced' ? 'reduced' : 'full')
}

applyRootAttribute(mode.value)

/**
 * 当前是否应停止非必要动效：应用内开关优先，其次跟随 OS 偏好。
 * 给 JS 驱动的动画（canvas / WebGL / 循环计时器）在启动时读取。
 */
export function isMotionReduced(): boolean {
  if (typeof document !== 'undefined' && document.documentElement.getAttribute(MOTION_ATTRIBUTE) === 'reduced') {
    return true
  }
  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    try {
      return window.matchMedia('(prefers-reduced-motion: reduce)').matches
    } catch (error) {
      console.warn('读取系统动效偏好失败，按未开启处理：', error)
      return false
    }
  }
  return false
}

function setMode(next: MotionMode): void {
  if (next !== 'full' && next !== 'reduced') return
  mode.value = next
  applyRootAttribute(next)
  try {
    storage()?.setItem(MOTION_STORAGE_KEY, next)
  } catch (error) {
    console.warn('写入动效偏好失败，本次会话内仍保持新偏好：', error)
  }
}

function setReduced(next: boolean): void {
  setMode(next ? 'reduced' : 'full')
}

export function useMotionPreference() {
  return {
    mode: readonly(mode),
    reduced: readonly(reduced),
    setMode,
    setReduced,
  }
}
