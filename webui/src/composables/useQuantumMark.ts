import { useMotionPreference } from '@/composables/useMotionPreference'
import { computed, onScopeDispose, ref } from 'vue'
import { getManifest } from '@/themes/registry'
import { staticAssetUrl } from '@/utils/staticAsset'

/**
 * 对话思考态量子标的落地参数（LOGO.md §3）。
 *
 * 三条硬规则：
 * 1. 主题必须与底色匹配（深底 dark / 浅底 light），不用 CSS filter 反色；
 * 2. `prefers-reduced-motion` 下不跑 canvas，用官方静态帧（保留品牌识别）；
 * 3. 静态帧走 `public/brand/quantum/`，不截动画中间帧。
 *
 * 「减少动效 / 低性能模式」由 `useMotionPreference` 提供产品开关（写入
 * `html[data-motion='reduced']`）；这里同时跟随应用开关与 OS 的 reduced-motion。
 */
export type QuantumMarkTheme = 'light' | 'dark'

function readGround(): QuantumMarkTheme {
  if (typeof document === 'undefined') return 'light'
  const id = document.documentElement.getAttribute('data-theme') || ''
  if (id === 'dark') return 'dark'
  if (id === 'light') return 'light'
  const scheme = getManifest(id)?.capabilities.colorScheme
  if (scheme === 'dark') return 'dark'
  if (scheme === 'light') return 'light'
  return window.matchMedia?.('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'
}

function readOsReducedMotion(): boolean {
  if (typeof window === 'undefined' || !window.matchMedia) return false
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches
}

export function useQuantumMark() {
  const motionPreference = useMotionPreference()
  const theme = ref<QuantumMarkTheme>(readGround())
  const osReduced = ref(readOsReducedMotion())
  const reduced = computed(() => motionPreference.reduced.value || osReduced.value)

  const mq = typeof window !== 'undefined' && window.matchMedia
    ? window.matchMedia('(prefers-reduced-motion: reduce)')
    : null
  const onMq = (event: MediaQueryListEvent) => { osReduced.value = event.matches }
  mq?.addEventListener?.('change', onMq)

  // 主题切换写的是 <html data-theme>，用 MutationObserver 跟随，不引 store 依赖。
  let observer: MutationObserver | null = null
  if (typeof document !== 'undefined' && typeof MutationObserver !== 'undefined') {
    observer = new MutationObserver(() => { theme.value = readGround() })
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] })
  }

  onScopeDispose(() => {
    mq?.removeEventListener?.('change', onMq)
    observer?.disconnect()
  })

  const staticUrl = computed(() =>
    staticAssetUrl(`brand/quantum/quantum-micro-${theme.value}-24.png`))

  return { theme, reduced, staticUrl }
}
