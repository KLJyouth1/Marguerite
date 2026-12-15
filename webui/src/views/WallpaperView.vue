<template>
  <div class="control-stage wall-stage">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('wallpaper.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('wallpaper.subtitle') }}</p>
      </div>
      <div class="control-stage__actions">
        <button class="btn btn--ghost" @click="clearWallpaper">
          <Icon name="x" :size="16" /><span>{{ t('wallpaper.clear') }}</span>
        </button>
        <button class="btn btn--primary" :disabled="!currentBg" @click="immersive = true">
          <Icon name="expand" :size="16" /><span>{{ t('wallpaper.immersivePreview') }}</span>
        </button>
      </div>
    </header>

    <section v-if="note" class="wall-note">{{ note }}</section>

    <section class="wall-card">
      <div class="wall-card__title">{{ t('wallpaper.presetsTitle') }}</div>
      <div class="wall-grid">
        <button v-for="p in presets" :key="p.id" class="wall-tile" :style="{ background: styleOf(p.css) }" @click="applyPreset(p)">
          <span class="wall-tile__label">{{ presetLabel(p) }}</span>
          <span v-if="activeId === p.id" class="wall-tile__badge">{{ t('wallpaper.inUse') }}</span>
        </button>
      </div>
    </section>

    <section class="wall-card">
      <div class="wall-card__title">{{ t('wallpaper.localTitle') }}</div>
      <p class="wall-card__hint">{{ t('wallpaper.localHint') }}</p>
      <div class="wall-row">
        <label class="btn btn--ghost wall-file">
          <Icon name="image" :size="16" /><span>{{ t('wallpaper.pickImage') }}</span>
          <input type="file" accept="image/*" class="wall-file__input" @change="onImagePick" />
        </label>
        <label class="btn btn--ghost wall-file">
          <Icon name="video" :size="16" /><span>{{ t('wallpaper.pickVideo') }}</span>
          <input type="file" accept="video/mp4,video/webm" class="wall-file__input" @change="onVideoPick" />
        </label>
      </div>
      <p v-if="localInfo" class="wall-card__hint">{{ localInfo }}</p>
    </section>

    <section class="wall-card">
      <div class="wall-card__title">{{ t('wallpaper.immersiveTitle') }}</div>
      <p class="wall-card__hint">{{ t('wallpaper.immersiveHint') }}</p>
      <div class="wall-row">
        <button class="btn btn--ghost" :disabled="!localWallpaper" @click="applyToBody(localWallpaper)">
          <Icon name="monitor" :size="16" /><span>{{ t('wallpaper.applyBackground') }}</span>
        </button>
      </div>
    </section>

    <section class="wall-card">
      <div class="wall-card__title">{{ t('wallpaper.veilTitle') }}</div>
      <p class="wall-card__hint">{{ t('wallpaper.veilHint') }}</p>
      <div class="wall-row wall-veil">
        <input
          v-model.number="veil"
          class="wall-veil__range"
          type="range"
          :min="VEIL_MIN"
          :max="VEIL_MAX"
          step="1"
          :aria-label="t('wallpaper.veilAria')"
          @input="onVeilInput"
        />
        <span class="wall-veil__value">{{ veil }}%</span>
        <span v-if="guardApplied" class="wall-veil__guard">{{ t('wallpaper.veilGuard', { alpha: appliedAlpha }) }}</span>
      </div>
    </section>

    <div v-if="immersive" class="wall-immersive" @click="immersive = false">
      <video v-if="videoUrl" :src="videoUrl" class="wall-immersive__media" autoplay muted loop playsinline></video>
      <img v-else-if="currentBg" :src="currentBg" class="wall-immersive__media" :alt="t('wallpaper.previewAlt')" />
      <span class="wall-immersive__exit">{{ t('wallpaper.exitImmersive') }}</span>
    </div>
  </div>
</template>

<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import {
  WALLPAPER_PANEL_ALPHA_MAX,
  WALLPAPER_PANEL_ALPHA_MIN,
  WALLPAPER_PRESETS,
  applyWallpaperGuarded,
  applyWallpaperVeil,
  clearStoredWallpaper,
  clearWallpaperFromBody,
  clampPanelAlpha,
  isGradient,
  persistImage,
  persistPreset,
  persistWallpaperVeil,
  readStoredWallpaper,
  readWallpaperVeil,
  resolveStoredCss,
  type WallpaperPreset,
} from '@/utils/wallpaper'

type Preset = WallpaperPreset
// 预设库 / 持久化 / 冷启动恢复统一在 `utils/wallpaper.ts`（App.vue 也用它），
// 避免「壁纸页能恢复、其它入口不能」的两套逻辑。
const presets = WALLPAPER_PRESETS
const { t, te } = useI18n()

/** 预设名走 locale 键；新增预设未补键时回落到内置中文标签。 */
function presetLabel(preset: Preset): string {
  const key = `wallpaper.presets.${preset.id}`
  return te(key) ? t(key) : preset.label
}

/** 遮罩滑块量程（与 store 的守卫量程同源） */
const VEIL_MIN = WALLPAPER_PANEL_ALPHA_MIN
const VEIL_MAX = WALLPAPER_PANEL_ALPHA_MAX

const activeId = ref('')
const note = ref('')
const localInfo = ref('')
const localWallpaper = ref('')
const videoUrl = ref('')
const currentBg = ref('')
const immersive = ref(false)
const veil = ref(readWallpaperVeil())
const appliedAlpha = ref(veil.value)
const guardApplied = ref(false)

/**
 * 应用壁纸 = 背景 + 对比度守卫后的面板遮罩。
 * 守卫只对图片壁纸生效（渐变壁纸的色值来自主题令牌，对比度天然成立）。
 */
async function applyToBody(bg: string): Promise<void> {
  currentBg.value = bg
  const result = await applyWallpaperGuarded(bg, veil.value)
  appliedAlpha.value = result.applied
  guardApplied.value = result.guard > 0 && result.applied > clampPanelAlpha(veil.value)
}

/** 拖动滑块：即时生效并持久化（不重算壁纸选择，避免重复写 localStorage） */
function onVeilInput(): void {
  veil.value = clampPanelAlpha(veil.value)
  persistWallpaperVeil(veil.value)
  if (currentBg.value) {
    void applyToBody(currentBg.value)
  } else {
    // 没有壁纸时也要记住强度：CSS 变量先写好，等用户选壁纸即按该强度呈现。
    applyWallpaperVeil(veil.value)
  }
}

/// 缩略图用的 `background` 简写。
/// 预设里既有渐变（直接可用）也有图片路径（必须包 `url()`，否则整条声明非法、格子空白）。
function styleOf(css: string): string {
  return isGradient(css) ? css : `url("${css}") center / cover no-repeat`
}

function applyPreset(p: Preset, opts: { silent?: boolean } = {}): void {
  activeId.value = p.id
  localWallpaper.value = p.css
  releaseVideoUrl()
  applyToBody(p.css)
  persistPreset(p.id)
  if (!opts.silent) note.value = t('wallpaper.note.presetApplied', { label: presetLabel(p) })
}

function clearWallpaper(): void {
  activeId.value = ''
  localWallpaper.value = ''
  releaseVideoUrl()
  currentBg.value = ''
  clearWallpaperFromBody()
  clearStoredWallpaper()
  note.value = t('wallpaper.note.cleared')
}

// 视频壁纸用 blob URL 承载；切预设/选图/清空/离开页面都必须显式 revoke，
// 否则浏览器会一直持有整段视频的内存（反复挑视频时最明显）。
function releaseVideoUrl(): void {
  if (!videoUrl.value) return
  try { URL.revokeObjectURL(videoUrl.value) } catch (err) {
    console.warn('[wallpaper] 释放视频 blob URL 失败，可能残留整段视频内存', err)
  }
  videoUrl.value = ''
}

function onImagePick(e: Event): void {
  const input = e.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  const reader = new FileReader()
  reader.onload = () => {
    const dataUrl = String(reader.result ?? '')
    releaseVideoUrl()
    localWallpaper.value = dataUrl
    applyToBody(dataUrl)
    const persisted = persistImage(dataUrl)
    localInfo.value = t(persisted
      ? 'wallpaper.note.imagePickedPersisted'
      : 'wallpaper.note.imagePickedSession', {
      file: file.name,
      kb: Math.round(file.size / 1024),
    })
    note.value = t('wallpaper.note.imageApplied')
  }
  reader.onerror = () => {
    localInfo.value = ''
    note.value = t('wallpaper.note.imageReadFailed', { file: file.name })
  }
  reader.readAsDataURL(file)
  input.value = ''
}

function onVideoPick(e: Event): void {
  const input = e.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  releaseVideoUrl()
  const url = URL.createObjectURL(file)
  videoUrl.value = url
  localWallpaper.value = url
  activeId.value = ''
  localInfo.value = t('wallpaper.note.videoPicked', {
    file: file.name,
    kb: Math.round(file.size / 1024),
  })
  note.value = t('wallpaper.note.videoLoaded')
  input.value = ''
}

onMounted(() => {
  // 先把遮罩强度写到 CSS 变量：即使没有壁纸，面板默认值也与用户选择一致。
  applyWallpaperVeil(veil.value)
  const stored = readStoredWallpaper()
  if (!stored) return
  const css = resolveStoredCss(stored)
  if (!css) {
    // 预设已下线（改版）：清掉脏数据，避免每次进来都空转。
    clearStoredWallpaper()
    return
  }
  if (stored.type === 'preset') {
    const preset = presets.find(p => p.id === stored.id)
    if (preset) {
      // 静默恢复：只还原背景与「使用中」徽标，不弹「已应用」提示。
      applyPreset(preset, { silent: true })
      localInfo.value = t('wallpaper.note.presetRestored', { label: presetLabel(preset) })
      return
    }
  }
  localWallpaper.value = css
  localInfo.value = t('wallpaper.note.imageRestored')
  applyToBody(css)
})

onUnmounted(() => {
  releaseVideoUrl()
})
</script>

<style scoped>
.wall-stage { padding: 24px 28px; max-width: 1100px; margin: 0 auto; }
.wall-note { margin: var(--sp-3) 0; padding: var(--sp-3) var(--sp-4); background: color-mix(in srgb, var(--accent) 10%, var(--card)); border: 1px solid color-mix(in srgb, var(--accent) 25%, transparent); border-radius: var(--radius-sm); color: var(--accent); font-size: var(--fs-xs); }
.wall-card { margin-top: var(--sp-4); padding: var(--sp-4); background: var(--card); border: 1px solid var(--hairline); border-radius: var(--radius-md); }
.wall-card__title { font-size: var(--fs-xs); font-weight: 600; margin-bottom: var(--sp-2); }
.wall-card__hint { font-size: var(--fs-2xs); color: var(--text-dim); margin: var(--sp-2) 0 0; }
.wall-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(170px, 1fr)); gap: var(--sp-3); }
.wall-tile { position: relative; height: 96px; border-radius: var(--radius-md); border: 1px solid var(--hairline); cursor: pointer; overflow: hidden; transition: transform var(--dur-fast), border-color var(--dur-fast); }
.wall-tile:hover { transform: translateY(-2px); border-color: var(--accent); }
.wall-tile__label { position: absolute; left: 8px; bottom: 8px; font-size: var(--fs-2xs); color: var(--text); background: color-mix(in srgb, var(--bg) 60%, transparent); padding: 2px 8px; border-radius: 999px; }
.wall-tile__badge { position: absolute; top: 6px; right: 6px; font-size: var(--fs-2xs); padding: 2px 7px; border-radius: 999px; background: color-mix(in srgb, var(--accent) 20%, var(--bg)); color: var(--accent); }
.wall-row { display: flex; gap: var(--sp-3); flex-wrap: wrap; align-items: center; margin-top: var(--sp-2); }
.wall-veil__range { flex: 1 1 220px; min-width: 160px; accent-color: var(--accent); }
.wall-veil__value { font-family: var(--font-mono); font-size: var(--fs-xs); color: var(--text); min-width: 40px; }
.wall-veil__guard { font-size: var(--fs-2xs); color: var(--warn); }
.wall-file { position: relative; cursor: pointer; }
.wall-file__input { position: absolute; inset: 0; opacity: 0; cursor: pointer; }
.wall-immersive { position: fixed; inset: 0; z-index: var(--layer-modal-top); background: var(--bg); display: flex; align-items: center; justify-content: center; cursor: zoom-out; }
.wall-immersive__media { max-width: 100%; max-height: 100%; object-fit: contain; }
.wall-immersive__exit { position: absolute; bottom: 18px; left: 50%; transform: translateX(-50%); font-size: var(--fs-xs); color: var(--text-dim); background: color-mix(in srgb, var(--bg) 70%, transparent); padding: var(--sp-1) var(--sp-3); border-radius: 999px; }
</style>