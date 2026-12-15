<script setup lang="ts">
/**
 * 序列媒体池：只列项目真实 assets。缩略图/时长来自真实图片或媒体元数据；
 * 后端当前只有“按宿主机绝对路径导入”端点，因此这里不伪造 multipart 上传。
 */
import { computed, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { assetUrl, formatBytes, type Asset } from '../model'
import { useStudioStore } from '../store'
import { formatClock } from '../timeline'
import { translateTimeline } from '../timelineI18n'

const emit = defineEmits<{
  preview: [asset: Asset]
}>()

const { locale } = useI18n()
const store = useStudioStore()
const tl = (key: string, params: Record<string, unknown> = {}) => translateTimeline(locale.value, key, params)
const filter = ref<'all' | 'video' | 'image' | 'audio'>('all')
const importPath = ref('')
const importKind = ref<'video' | 'image' | 'audio'>('video')
const importing = ref(false)
const importError = ref('')
const decodedDurations = reactive<Record<string, number>>({})
const failures = reactive<Record<string, string>>({})

const assets = computed(() => {
  const list = store.project?.assets || []
  return list.filter(asset => {
    if (!['video', 'image', 'audio'].includes(asset.kind)) return false
    return filter.value === 'all' || asset.kind === filter.value
  })
})

function url(asset: Asset): string {
  return store.project ? assetUrl(store.project.id, asset.id) : ''
}

function duration(asset: Asset): number | null {
  const value = decodedDurations[asset.id] ?? asset.durationSec
  return typeof value === 'number' && Number.isFinite(value) && value > 0 ? value : null
}

function resolution(asset: Asset): string {
  if (asset.kind === 'audio') return tl('studio.timeline.audio')
  if (asset.width && asset.height) return `${asset.width}×${asset.height}`
  return tl('studio.timeline.resolutionUnknown')
}

function onMetadata(asset: Asset, event: Event) {
  const media = event.currentTarget as HTMLMediaElement
  if (Number.isFinite(media.duration) && media.duration > 0) {
    decodedDurations[asset.id] = media.duration
  }
  delete failures[asset.id]
}

async function describeDecodeFailure(asset: Asset): Promise<string> {
  if (!store.project) return tl('studio.timeline.mediaDecodeFailed')
  if (!asset.relPath?.trim()) return tl('studio.timeline.mediaMissing')
  try {
    const response = await fetch(url(asset), { method: 'HEAD' })
    if (response.status === 401 || response.status === 403) {
      return tl('studio.timeline.mediaUnauthorized')
    }
    if (response.status === 404) return tl('studio.timeline.mediaMissing')
  } catch (error) {
    // HEAD 不可用时保留解码错误，不把网络失败误报成文件缺失。
    console.warn('[studio] media HEAD probe failed', error)
  }
  return tl('studio.timeline.mediaDecodeFailed')
}

async function onMediaError(asset: Asset) {
  failures[asset.id] = await describeDecodeFailure(asset)
}

function add(asset: Asset) {
  importError.value = ''
  const kind = asset.kind === 'audio' ? 'audio' : 'video'
  const clipId = store.addAssetToSequence(asset.id, kind, duration(asset) ?? undefined)
  if (!clipId && asset.kind !== 'image' && duration(asset) === null) {
    importError.value = tl('studio.timeline.durationRequired')
  }
}

async function importFromPath() {
  if (!importPath.value.trim() || importing.value) return
  importing.value = true
  importError.value = ''
  try {
    const asset = await store.importProjectAsset(importPath.value, importKind.value)
    if (asset) importPath.value = ''
    else importError.value = store.renderError || tl('studio.timeline.importFailed')
  } finally {
    importing.value = false
  }
}
</script>

<template>
  <aside class="media-pool" data-testid="studio-media-pool" :aria-label="tl('studio.timeline.mediaPool')">
    <header class="media-pool__head">
      <strong>{{ tl('studio.timeline.mediaPool') }}</strong>
      <span class="media-pool__count">{{ assets.length }}</span>
    </header>

    <div class="media-pool__filters" role="group" :aria-label="tl('studio.timeline.mediaFilter')">
      <button
        v-for="kind in (['all', 'video', 'image', 'audio'] as const)"
        :key="kind"
        type="button"
        class="media-filter"
        :class="{ 'is-active': filter === kind }"
        :aria-pressed="filter === kind"
        @click="filter = kind"
      >
        {{ tl(`studio.timeline.filter${kind[0].toUpperCase()}${kind.slice(1)}`) }}
      </button>
    </div>

    <div class="media-pool__list">
      <article
        v-for="asset in assets"
        :key="asset.id"
        class="media-card"
        :class="{ 'is-failed': failures[asset.id] }"
        :data-testid="`studio-media-${asset.id}`"
      >
        <button
          type="button"
          class="media-card__preview"
          :title="tl('studio.timeline.previewAsset')"
          :aria-label="tl('studio.timeline.previewNamed', { name: asset.name })"
          @click="emit('preview', asset)"
        >
          <img
            v-if="asset.kind === 'image' && !failures[asset.id]"
            :src="url(asset)"
            :alt="asset.name"
            loading="lazy"
            @error="onMediaError(asset)"
          />
          <video
            v-else-if="asset.kind === 'video' && !failures[asset.id]"
            :src="`${url(asset)}#t=0.1`"
            muted
            playsinline
            preload="metadata"
            @loadedmetadata="onMetadata(asset, $event)"
            @error="onMediaError(asset)"
          />
          <span v-else class="media-card__kind">{{ asset.kind === 'audio' ? '♪' : '!' }}</span>
          <span class="media-card__duration">{{ duration(asset) === null ? '—' : formatClock(duration(asset)) }}</span>
        </button>
        <div class="media-card__body">
          <span class="media-card__name" :title="asset.name">{{ asset.name }}</span>
          <span class="media-card__meta">{{ resolution(asset) }} · {{ formatBytes(asset.bytes || 0) }}</span>
          <span v-if="failures[asset.id]" class="media-card__error" role="alert">{{ failures[asset.id] }}</span>
        </div>
        <button
          type="button"
          class="media-card__add"
          :data-testid="`studio-add-media-${asset.id}`"
          :title="asset.kind === 'audio' ? tl('studio.timeline.addAudio') : tl('studio.timeline.addVideo')"
          :aria-label="tl('studio.timeline.addNamed', { name: asset.name })"
          @click="add(asset)"
        >
          +
        </button>
      </article>
      <p v-if="!assets.length" class="media-pool__empty">{{ tl('studio.timeline.mediaEmpty') }}</p>
    </div>

    <details class="media-import" data-testid="studio-media-import">
      <summary class="media-import__summary">{{ tl('studio.timeline.importExisting') }}</summary>
      <form @submit.prevent="importFromPath">
      <label class="media-import__label" for="studio-media-path">{{ tl('studio.timeline.importPath') }}</label>
      <input
        id="studio-media-path"
        v-model="importPath"
        class="media-import__path"
        :placeholder="tl('studio.timeline.importPathPlaceholder')"
        spellcheck="false"
        data-testid="studio-media-import-path"
      />
      <div class="media-import__row">
        <select v-model="importKind" :aria-label="tl('studio.timeline.importKind')">
          <option value="video">{{ tl('studio.timeline.filterVideo') }}</option>
          <option value="image">{{ tl('studio.timeline.filterImage') }}</option>
          <option value="audio">{{ tl('studio.timeline.filterAudio') }}</option>
        </select>
        <button type="submit" class="media-import__submit" :disabled="importing || !importPath.trim()">
          {{ importing ? tl('studio.timeline.importing') : tl('studio.timeline.importAction') }}
        </button>
      </div>
      <p class="media-import__hint">{{ tl('studio.timeline.importPathHint') }}</p>
      <p v-if="importError" class="media-import__error" role="alert">{{ importError }}</p>
      </form>
    </details>
  </aside>
</template>

<style scoped>
.media-pool {
  display: flex;
  flex-direction: column;
  min-height: 0;
  border-right: 1px solid var(--hairline);
  background: var(--bg-surface);
}
.media-pool__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: 7px 10px 4px;
  color: var(--text);
  font-size: var(--fs-xs);
}
.media-pool__count {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
}
.media-pool__filters {
  display: flex;
  gap: 3px;
  padding: 0 8px 6px;
}
.media-filter {
  flex: 1;
  padding: 3px 2px;
  border: 1px solid transparent;
  border-radius: var(--radius-xs);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-2xs);
  cursor: pointer;
}
.media-filter.is-active {
  border-color: var(--border-strong);
  background: color-mix(in srgb, var(--accent) 12%, var(--bg-elevated));
  color: var(--text);
}
.media-pool__list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 0 8px 6px;
}
.media-card {
  display: grid;
  grid-template-columns: 72px minmax(0, 1fr) 24px;
  align-items: center;
  gap: 6px;
  padding: 4px 0;
  border-bottom: 1px solid var(--hairline);
}
.media-card__preview {
  position: relative;
  width: 72px;
  height: 42px;
  padding: 0;
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: var(--radius-xs);
  background: var(--bg);
  cursor: pointer;
}
.media-card__preview img,
.media-card__preview video {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}
.media-card__duration {
  position: absolute;
  right: 2px;
  bottom: 1px;
  padding: 0 2px;
  border-radius: var(--radius-xs);
  background: color-mix(in srgb, var(--bg) 78%, transparent);
  color: var(--text);
  font-family: var(--font-mono);
  font-size: 11px;
}
.media-card__kind {
  display: grid;
  place-items: center;
  height: 100%;
  color: var(--text-muted);
}
.media-card__body {
  display: flex;
  flex-direction: column;
  min-width: 0;
  gap: 2px;
}
.media-card__name {
  overflow: hidden;
  color: var(--text);
  font-size: var(--fs-2xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.media-card__meta {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: 11px;
}
.media-card__error {
  color: var(--danger);
  font-size: 11px;
  line-height: 1.3;
}
.media-card__add {
  width: 22px;
  height: 22px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-xs);
  background: var(--bg-elevated);
  color: var(--text);
  cursor: pointer;
}
.media-card.is-failed .media-card__preview {
  border-color: color-mix(in srgb, var(--danger) 55%, var(--border));
}
.media-pool__empty {
  margin: 12px 4px;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  line-height: 1.5;
}
.media-import {
  flex: 0 0 auto;
  padding: 6px 8px 8px;
  border-top: 1px solid var(--hairline);
}
.media-import__summary {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  cursor: pointer;
}
.media-import[open] .media-import__summary {
  margin-bottom: 5px;
  color: var(--text);
}
.media-import__label {
  display: block;
  margin-bottom: 3px;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}
.media-import__path,
.media-import__row select {
  width: 100%;
  min-width: 0;
  padding: 3px 5px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-xs);
  background: var(--bg-elevated);
  color: var(--text);
  font: inherit;
  font-size: var(--fs-2xs);
}
.media-import__row {
  display: grid;
  grid-template-columns: 1fr auto;
  gap: 4px;
  margin-top: 4px;
}
.media-import__submit {
  padding: 3px 8px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-xs);
  background: var(--bg-elevated);
  color: var(--text);
  font-size: var(--fs-2xs);
  cursor: pointer;
}
.media-import__submit:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
.media-import__hint,
.media-import__error {
  display: -webkit-box;
  margin: 4px 0 0;
  overflow: hidden;
  font-size: var(--fs-2xs);
  line-height: 1.35;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}
.media-import__hint {
  color: var(--text-dim);
}
.media-import__error {
  color: var(--danger);
}
</style>
