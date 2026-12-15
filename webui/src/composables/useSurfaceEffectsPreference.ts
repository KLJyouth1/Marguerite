import { computed, readonly, ref } from 'vue'

export const SURFACE_EFFECTS_STORAGE_KEY = 'marguerite.surfaceEffects'
export type SurfaceEffectsMode = 'full' | 'reduced'

function storage(): Storage | null {
  try {
    return globalThis.localStorage ?? null
  } catch (error) {
    console.warn('读取本地存储失败，偏好回落到默认值：', error)
    return null
  }
}

function readStoredMode(): SurfaceEffectsMode {
  try {
    return storage()?.getItem(SURFACE_EFFECTS_STORAGE_KEY) === 'reduced' ? 'reduced' : 'full'
  } catch (error) {
    console.warn('读取表面效果偏好失败，回落到 full：', error)
    return 'full'
  }
}

const mode = ref<SurfaceEffectsMode>(readStoredMode())
const reduced = computed(() => mode.value === 'reduced')

function applyRootAttribute(next: SurfaceEffectsMode): void {
  if (typeof document === 'undefined') return
  document.documentElement.setAttribute('data-surface-effects', next)
}

applyRootAttribute(mode.value)

function setMode(next: SurfaceEffectsMode): void {
  if (next !== 'full' && next !== 'reduced') return
  mode.value = next
  applyRootAttribute(next)
  try {
    storage()?.setItem(SURFACE_EFFECTS_STORAGE_KEY, next)
  } catch (error) {
    // Restricted browser contexts still keep the preference for this page.
    console.warn('写入表面效果偏好失败，本次会话内仍保持新偏好：', error)
  }
}

function setReduced(next: boolean): void {
  setMode(next ? 'reduced' : 'full')
}

export function useSurfaceEffectsPreference() {
  return {
    mode: readonly(mode),
    reduced: readonly(reduced),
    setMode,
    setReduced,
  }
}
