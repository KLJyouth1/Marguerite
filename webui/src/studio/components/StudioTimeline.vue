<script setup lang="ts">
/**
 * 底部 canonical EDL 时间线。所有片段位置、入出点、启用、音量与删除都写入
 * store.project.sequence；高频裁剪走 preview + end gesture，松手才安排保存。
 */
import { computed, nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import { assetUrl, formatBytes as formatAssetBytes, type Asset } from '../model'
import { useStudioStore } from '../store'
import {
  MIN_CLIP_DURATION_SEC,
  clamp,
  clipEnd,
  formatClock,
  formatTimecode,
  orderedTrackClips,
  sequenceDuration,
  type SequenceClip,
} from '../timeline'
import StudioMediaPool from './StudioMediaPool.vue'
import StudioSequencePreview from './StudioSequencePreview.vue'
import { translateTimeline } from '../timelineI18n'

const ZERO_TIME = 0
const END_EPSILON_SEC = 0.01

const emit = defineEmits<{
  exportManifest: []
  previewAsset: [asset: Asset]
}>()

const { t: globalT, locale } = useI18n()
const store = useStudioStore()
const tl = (key: string, params: Record<string, unknown> = {}) => {
  if (key.startsWith('studio.canvas.')) return globalT(key, params as Record<string, unknown> & { named?: string })
  return translateTimeline(locale.value, key, params)
}
const sequenceTime = ref(0)
const playing = ref(false)
const showPool = ref(true)
const showInspector = ref(true)
const timelineScroll = ref<HTMLElement | null>(null)
const draggingClip = ref('')
const dropTarget = ref('')
const trimGesture = ref<'in' | 'out' | null>(null)
const renderDetailsOpen = ref(false)
const conflictCompareOpen = ref(false)
const mediaErrors = ref<Record<string, string>>({})
const previewError = ref('')
const lastExportSummary = ref('')
let trimPointerId: number | null = null

watch(() => store.project?.id, () => {
  playing.value = false
  sequenceTime.value = 0
  previewError.value = ''
  lastExportSummary.value = ''
})

const project = computed(() => store.project)
const sequence = computed(() => project.value?.sequence || null)
const videoTrack = computed(() => sequence.value?.tracks.find(track => track.kind === 'video') || null)
const audioTrack = computed(() => sequence.value?.tracks.find(track => track.kind === 'audio') || null)
const videoClips = computed(() => orderedTrackClips(videoTrack.value || undefined))
const audioClips = computed(() => orderedTrackClips(audioTrack.value || undefined))
const duration = computed(() => Math.max(store.timelineDuration, sequenceTime.value + 0.01, 1))
const fps = computed(() => sequence.value?.fps || 24)
const selectedClip = computed(() => store.selectedClip)
const selectedAsset = computed(() => project.value?.assets.find(asset => asset.id === selectedClip.value?.assetId) || null)
const canUndo = computed(() => store.sequenceUndoStack.length >= 2)
const canRedo = computed(() => store.sequenceRedoStack.length > 0)
const exporting = computed(() => store.renderState === 'queued' || store.renderState === 'running')
const renderTerminal = computed(() => ['failed', 'unknown', 'succeeded'].includes(store.renderState))
const scale = computed(() => {
  const width = Math.max(640, timelineScroll.value?.clientWidth || 900)
  return Math.max(48, Math.min(150, (width - 80) / Math.max(duration.value, 10)))
})
const rulerTicks = computed(() => {
  const step = duration.value > 120 ? 10 : duration.value > 45 ? 5 : 1
  const ticks: number[] = []
  for (let time = 0; time <= duration.value + step; time += step) ticks.push(time)
  return ticks
})
const conflictDraftText = computed(() => {
  const draft = store.conflictDraft
  if (!draft) return ''
  const clips = draft.sequence.tracks.flatMap(track => track.clips).length
  return tl('studio.timeline.conflictDraftSummary', {
    revision: draft.revision,
    clips,
    duration: formatClock(sequenceDuration(draft.sequence)),
  })
})
const conflictDiff = computed(() => {
  const draft = store.conflictDraft
  if (!draft || !store.project) return []
  const signature = (project: NonNullable<typeof store.project>) => new Map(
    project.sequence.tracks.flatMap(track => track.clips).map(clip => [clip.id, JSON.stringify([
      clip.assetId, clip.timelineStart, clip.sourceIn, clip.sourceOut,
      clip.enabled, clip.muted, clip.volume,
    ])]),
  )
  const local = signature(draft)
  const server = signature(store.project)
  const ids = [...new Set([...local.keys(), ...server.keys()])]
  return ids.filter(id => local.get(id) !== server.get(id)).map(id => ({
    id,
    local: local.has(id) ? 'draft' : 'missing',
    server: server.has(id) ? 'server' : 'missing',
  }))
})
const currentRenderAsset = computed(() => project.value?.assets.find(asset => asset.id === store.renderAssetId) || null)
const exportEdlSummary = computed(() => videoClips.value.filter(clip => clip.enabled).map(clip => ({
  id: clip.id,
  assetId: clip.assetId,
  start: clip.timelineStart,
  sourceIn: clip.sourceIn,
  sourceOut: clip.sourceOut,
  duration: clip.duration,
  muted: clip.muted,
  enabled: clip.enabled,
})))

function assetFor(clip: SequenceClip): Asset | undefined {
  return project.value?.assets.find(asset => asset.id === clip.assetId)
}

function clipTitle(clip: SequenceClip): string {
  return assetFor(clip)?.name || clip.assetId || tl('studio.timeline.mediaMissing')
}

function clipWidth(clip: SequenceClip): string {
  return `${Math.max(28, clip.duration * scale.value)}px`
}

function selectClip(clip: SequenceClip, event?: MouseEvent) {
  event?.stopPropagation()
  store.selectSequenceClip(clip.id)
  if (event?.altKey) seekTo(clip.timelineStart)
}

function seekTo(time: number) {
  sequenceTime.value = clamp(time, ZERO_TIME, store.timelineDuration)
  previewError.value = ''
  // 播放中拖动标尺：预览器监听 sequenceTime 并重新定位/继续播放，不能只移动标线。
}

function togglePlay() {
  if (!store.timelineDuration) return
  if (sequenceTime.value >= store.timelineDuration - END_EPSILON_SEC) sequenceTime.value = 0
  playing.value = !playing.value
}

function stopPlaybackAtEnd() {
  playing.value = false
  sequenceTime.value = store.timelineDuration
}

function stepFrame(delta: number) {
  seekTo(sequenceTime.value + delta / fps.value)
}

function jumpClip(direction: number) {
  const clips = videoClips.value
  if (!clips.length) return
  if (direction < 0) {
    const previous = [...clips].reverse().find(clip => clip.timelineStart < sequenceTime.value - 0.05)
    seekTo(previous?.timelineStart || 0)
  } else {
    const next = clips.find(clip => clip.timelineStart > sequenceTime.value + 0.05)
    seekTo(next ? clipEnd(next) : store.timelineDuration)
  }
}

function onRulerPointerDown(event: PointerEvent) {
  if (event.button !== 0) return
  const ruler = event.currentTarget as HTMLElement
  const rect = ruler.getBoundingClientRect()
  const update = (clientX: number) => {
    const x = clientX - rect.left
    seekTo(x / scale.value)
  }
  update(event.clientX)
  ruler.setPointerCapture?.(event.pointerId)
  const move = (moveEvent: PointerEvent) => update(moveEvent.clientX)
  const up = () => {
    ruler.removeEventListener('pointermove', move)
    ruler.removeEventListener('pointerup', up)
    ruler.removeEventListener('pointercancel', up)
  }
  ruler.addEventListener('pointermove', move)
  ruler.addEventListener('pointerup', up)
  ruler.addEventListener('pointercancel', up)
}

function onClipDragStart(event: DragEvent, clip: SequenceClip) {
  draggingClip.value = clip.id
  if (event.dataTransfer) {
    event.dataTransfer.effectAllowed = 'move'
    event.dataTransfer.setData('text/plain', clip.id)
  }
  store.selectSequenceClip(clip.id)
}

function onClipDrop(event: DragEvent, target: SequenceClip) {
  event.preventDefault()
  const sourceId = draggingClip.value || event.dataTransfer?.getData('text/plain') || ''
  if (sourceId && sourceId !== target.id) {
    const kind = audioClips.value.some(clip => clip.id === target.id) ? 'audio' : 'video'
    store.reorderSequenceClip(sourceId, target.id, kind)
  }
  draggingClip.value = ''
  dropTarget.value = ''
}

function changeIn(value: number) {
  const clip = selectedClip.value
  if (!clip) return
  const maxIn = clip.sourceOut - MIN_CLIP_DURATION_SEC
  const sourceIn = clamp(value, 0, maxIn)
  store.updateSequenceClip(clip.id, { sourceIn })
}

function changeOut(value: number) {
  const clip = selectedClip.value
  if (!clip) return
  const asset = assetFor(clip)
  const upper = asset?.durationSec && asset.durationSec > 0 ? asset.durationSec : Math.max(value, clip.sourceOut)
  const sourceOut = clamp(value, clip.sourceIn + MIN_CLIP_DURATION_SEC, upper)
  store.updateSequenceClip(clip.id, { sourceOut })
}

function changeVolume(event: Event) {
  const clip = selectedClip.value
  if (!clip) return
  const volume = Number((event.target as HTMLInputElement).value)
  store.updateSequenceClip(clip.id, { volume }, { preview: true })
}

function endVolumeGesture() {
  store.endSequenceGesture()
}

function toggleEnabled(clip: SequenceClip) {
  store.updateSequenceClip(clip.id, { enabled: !clip.enabled })
}

function toggleMuted(clip: SequenceClip) {
  store.updateSequenceClip(clip.id, { muted: !clip.muted })
}

function removeClip(clip: SequenceClip) {
  store.deleteSequenceClip(clip.id)
  if (store.selectedClipId === clip.id) store.selectedClipId = ''
}

function startTrim(event: PointerEvent, clip: SequenceClip, edge: 'in' | 'out') {
  event.preventDefault()
  event.stopPropagation()
  store.selectSequenceClip(clip.id)
  trimGesture.value = edge
  trimPointerId = event.pointerId
  ;(event.currentTarget as HTMLElement).setPointerCapture?.(event.pointerId)
  const startX = event.clientX
  const originalIn = clip.sourceIn
  const originalOut = clip.sourceOut
  const asset = assetFor(clip)
  const mediaDuration = asset?.durationSec && asset.durationSec > 0 ? asset.durationSec : originalOut
  const onMove = (moveEvent: PointerEvent) => {
    const delta = (moveEvent.clientX - startX) / scale.value
    if (edge === 'in') {
      const sourceIn = clamp(originalIn + delta, 0, originalOut - MIN_CLIP_DURATION_SEC)
      store.updateSequenceClip(clip.id, { sourceIn }, { preview: true })
    } else {
      const sourceOut = clamp(originalOut + delta, originalIn + MIN_CLIP_DURATION_SEC, mediaDuration)
      store.updateSequenceClip(clip.id, { sourceOut }, { preview: true })
    }
  }
  const finish = () => {
    if (trimPointerId !== null) {
      try { (event.currentTarget as HTMLElement).releasePointerCapture?.(trimPointerId) } catch (error) { console.warn('[studio] releasePointerCapture failed', error) }
    }
    trimPointerId = null
    trimGesture.value = null
    store.endSequenceGesture()
    window.removeEventListener('pointermove', onMove)
    window.removeEventListener('pointerup', finish)
    window.removeEventListener('pointercancel', finish)
  }
  window.addEventListener('pointermove', onMove)
  window.addEventListener('pointerup', finish)
  window.addEventListener('pointercancel', finish)
}

function onKeydown(event: KeyboardEvent) {
  const target = event.target as HTMLElement | null
  if (target?.isContentEditable) return
  const meta = event.ctrlKey || event.metaKey
  const isTextField = target && ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName)
  // 输入框保留原生文本撤销/方向键；只有保存快捷键继续作用于 EDL。
  if (isTextField && !(meta && event.key.toLowerCase() === 's')) return
  if (meta && event.key.toLowerCase() === 'z') {
    event.preventDefault()
    if (event.shiftKey) store.redoSequenceEdit()
    else store.undoSequenceEdit()
    return
  }
  if (meta && event.key.toLowerCase() === 'y') {
    event.preventDefault()
    store.redoSequenceEdit()
    return
  }
  if (meta && event.key.toLowerCase() === 's') {
    event.preventDefault()
    void store.saveSequence()
    return
  }
  switch (event.key) {
    case ' ':
      event.preventDefault()
      togglePlay()
      break
    case 'ArrowLeft':
      event.preventDefault()
      if (event.altKey) jumpClip(-1)
      else stepFrame(event.shiftKey ? -10 : -1)
      break
    case 'ArrowRight':
      event.preventDefault()
      if (event.altKey) jumpClip(1)
      else stepFrame(event.shiftKey ? 10 : 1)
      break
    case 'ArrowUp':
    case 'ArrowDown': {
      event.preventDefault()
      const clips = videoClips.value
      const index = clips.findIndex(clip => clip.id === store.selectedClipId)
      const next = clamp(index + (event.key === 'ArrowUp' ? -1 : 1), 0, clips.length - 1)
      if (clips[next]) store.selectSequenceClip(clips[next].id)
      break
    }
    case 'Delete':
    case 'Backspace':
      if (store.selectedClipId) {
        event.preventDefault()
        if (selectedClip.value) removeClip(selectedClip.value)
      }
      break
    case 'Home':
      event.preventDefault()
      seekTo(0)
      break
    case 'End':
      event.preventDefault()
      seekTo(store.timelineDuration)
      break
  }
}

async function exportSequence() {
  previewError.value = ''
  lastExportSummary.value = JSON.stringify(exportEdlSummary.value)
  const asset = await store.renderSequence()
  if (asset) {
    renderDetailsOpen.value = true
    await nextTick()
  }
}

function playRenderedAsset() {
  if (!currentRenderAsset.value || !project.value) return
  emit('previewAsset', currentRenderAsset.value)
}

function onMediaReady(asset: Asset, decoded: number) {
  importAssetDuration(asset, decoded)
}

function importAssetDuration(asset: Asset, decoded: number) {
  if (asset.durationSec && asset.durationSec > 0) return
  asset.durationSec = decoded
}

function onPreviewError(message: string) {
  previewError.value = message
}

function formatBytes(value: number | null): string {
  return typeof value === 'number' ? formatAssetBytes(value) : '—'
}
</script>

<template>
  <section class="timeline" data-testid="studio-timeline" @keydown="onKeydown">
    <div class="timeline__transport">
      <button type="button" class="tl-btn" data-testid="studio-timeline-play" :aria-label="playing ? tl('studio.timeline.pause') : tl('studio.timeline.play')" @click="togglePlay">
        <Icon :name="playing ? 'pause' : 'play'" :size="14" />
      </button>
      <button type="button" class="tl-btn" :aria-label="tl('studio.timeline.previousClip')" @click="jumpClip(-1)"><Icon name="skipBack" :size="14" /></button>
      <button type="button" class="tl-btn" :aria-label="tl('studio.timeline.nextClip')" @click="jumpClip(1)"><Icon name="skipForward" :size="14" /></button>
      <span class="timeline__timecode" data-testid="studio-timeline-timecode">
        {{ formatTimecode(sequenceTime, fps) }} / {{ formatTimecode(store.timelineDuration, fps) }}
      </span>
      <button type="button" class="tl-btn" :disabled="!canUndo" data-testid="studio-timeline-undo" :aria-label="tl('studio.timeline.undo')" :title="tl('studio.timeline.undo')" @click="store.undoSequenceEdit()">↶</button>
      <button type="button" class="tl-btn" :disabled="!canRedo" data-testid="studio-timeline-redo" :aria-label="tl('studio.timeline.redo')" :title="tl('studio.timeline.redo')" @click="store.redoSequenceEdit()">↷</button>
      <button type="button" class="tl-btn" data-testid="studio-timeline-save" :disabled="store.saveState === 'saving' || store.saveState === 'conflict'" @click="store.saveSequence()">
        {{ tl('studio.timeline.save') }}
      </button>
      <span class="timeline__save" :class="`is-${store.saveState}`" data-testid="studio-timeline-save-state">
        {{ tl(`studio.timeline.save${store.saveState[0].toUpperCase()}${store.saveState.slice(1)}`) }}
        <template v-if="store.conflictRevision !== null">· r{{ store.conflictRevision }}</template>
      </span>
      <span class="timeline__spacer" />
      <button type="button" class="tl-btn" :class="{ 'is-active': showPool }" @click="showPool = !showPool">{{ tl('studio.timeline.mediaPool') }}</button>
      <button type="button" class="tl-btn" :class="{ 'is-active': showInspector }" @click="showInspector = !showInspector">{{ tl('studio.timeline.inspector') }}</button>
      <button type="button" class="tl-btn" data-testid="studio-timeline-manifest" @click="emit('exportManifest')">{{ tl('studio.canvas.assemblyExport') }}</button>
      <button
        type="button"
        class="tl-btn tl-btn--primary"
        data-testid="studio-timeline-export"
        :disabled="!videoClips.some(clip => clip.enabled) || exporting || store.saveState === 'conflict'"
        @click="exportSequence"
      >
        {{ exporting ? tl('studio.timeline.rendering') : tl('studio.timeline.renderSequence') }}
      </button>
    </div>

    <div v-if="store.saveState === 'conflict'" class="timeline__conflict" role="alert" data-testid="studio-timeline-conflict">
      <strong>{{ tl('studio.timeline.conflictTitle') }}</strong>
      <span>{{ store.saveError }}</span>
      <span v-if="conflictDraftText">{{ conflictDraftText }}</span>
      <button type="button" class="tl-btn" :aria-expanded="conflictCompareOpen" data-testid="studio-timeline-compare" @click="conflictCompareOpen = !conflictCompareOpen">{{ tl('studio.timeline.compare') }}</button>
      <button type="button" class="tl-btn" data-testid="studio-timeline-conflict-copy" @click="store.exportConflictDraft()">{{ tl('studio.timeline.copyConflict') }}</button>
      <ul v-if="conflictCompareOpen" class="timeline__conflict-diff" data-testid="studio-timeline-conflict-diff">
        <li v-for="row in conflictDiff" :key="row.id">
          <code>{{ row.id }}</code> · {{ row['local'] }} ↔ {{ row.server }}
        </li>
        <li v-if="!conflictDiff.length">{{ tl('studio.timeline.conflictNoClipDiff') }}</li>
      </ul>
    </div>

    <div class="timeline__body">
      <StudioMediaPool v-if="showPool" class="timeline__pool" @preview="emit('previewAsset', $event)" />

      <div class="timeline__center">
        <div class="timeline__preview-row">
          <StudioSequencePreview
            class="timeline__preview"
            :sequence-time="sequenceTime"
            :playing="playing"
            @timeupdate="sequenceTime = $event"
            @ended="stopPlaybackAtEnd"
            @error="onPreviewError"
            @media-ready="onMediaReady"
          />
          <aside v-if="showInspector" class="clip-inspector" data-testid="studio-clip-inspector">
            <template v-if="selectedClip">
              <header class="clip-inspector__head">
                <strong>{{ tl('studio.timeline.clipSettings') }}</strong>
                <span>{{ selectedClip.id }}</span>
              </header>
              <label class="clip-field">
                <span>{{ tl('studio.timeline.sourceIn') }}</span>
                <input
                  type="number"
                  min="0"
                  step="0.01"
                  :value="selectedClip.sourceIn"
                  data-testid="studio-clip-in"
                  @change="changeIn(Number(($event.target as HTMLInputElement).value))"
                />
              </label>
              <label class="clip-field">
                <span>{{ tl('studio.timeline.sourceOut') }}</span>
                <input
                  type="number"
                  min="0.05"
                  step="0.01"
                  :value="selectedClip.sourceOut"
                  data-testid="studio-clip-out"
                  @change="changeOut(Number(($event.target as HTMLInputElement).value))"
                />
              </label>
              <label class="clip-field">
                <span>{{ tl('studio.timeline.duration') }}</span>
                <output data-testid="studio-clip-duration">{{ selectedClip.duration.toFixed(3) }}s</output>
              </label>
              <label class="clip-field">
                <span>{{ tl('studio.timeline.volume') }}</span>
                <input
                  type="range"
                  min="0"
                  max="1"
                  step="0.01"
                  :value="selectedClip.volume"
                  data-testid="studio-clip-volume"
                  @input="changeVolume"
                  @change="endVolumeGesture"
                  @pointerup="endVolumeGesture"
                />
                <output>{{ Math.round(selectedClip.volume * 100) }}%</output>
              </label>
              <div class="clip-inspector__buttons">
                <button type="button" class="tl-btn" :aria-pressed="selectedClip.enabled" data-testid="studio-clip-enabled" @click="toggleEnabled(selectedClip)">
                  {{ selectedClip.enabled ? tl('studio.timeline.enabled') : tl('studio.timeline.disabled') }}
                </button>
                <button type="button" class="tl-btn" :aria-pressed="selectedClip.muted" data-testid="studio-clip-muted" @click="toggleMuted(selectedClip)">
                  {{ selectedClip.muted ? tl('studio.timeline.unmute') : tl('studio.timeline.mute') }}
                </button>
                <button type="button" class="tl-btn tl-btn--danger" data-testid="studio-clip-delete" @click="removeClip(selectedClip)">
                  {{ tl('studio.timeline.delete') }}
                </button>
              </div>
              <div class="clip-inspector__buttons">
                <button type="button" class="tl-btn" :disabled="videoClips.indexOf(selectedClip) <= 0" @click="store.moveSequenceClip(selectedClip.id, -1)">← {{ tl('studio.timeline.moveEarlier') }}</button>
                <button type="button" class="tl-btn" :disabled="videoClips.indexOf(selectedClip) < 0 || videoClips.indexOf(selectedClip) >= videoClips.length - 1" @click="store.moveSequenceClip(selectedClip.id, 1)">{{ tl('studio.timeline.moveLater') }} →</button>
              </div>
              <p v-if="selectedAsset" class="clip-inspector__meta">
                {{ selectedAsset.name }} · {{ selectedAsset.durationSec ? formatClock(selectedAsset.durationSec) : tl('studio.timeline.durationUnknown') }}
              </p>
            </template>
            <p v-else class="clip-inspector__empty">{{ tl('studio.timeline.selectClipHint') }}</p>
          </aside>
        </div>

        <div ref="timelineScroll" class="timeline__scroll" data-testid="studio-timeline-scroll">
          <div class="timeline__ruler-row">
            <span class="timeline__track-label">{{ tl('studio.timeline.sequence') }}</span>
            <div class="timeline__ruler" data-testid="studio-timeline-ruler" @pointerdown="onRulerPointerDown">
              <span
                v-for="tick in rulerTicks"
                :key="tick"
                class="timeline__tick"
                :style="{ left: `${tick * scale}px` }"
              >{{ formatClock(tick) }}</span>
              <span class="timeline__playhead" :style="{ left: `${sequenceTime * scale}px` }" data-testid="studio-timeline-playhead" />
            </div>
          </div>

          <div v-for="track in [videoTrack, audioTrack]" :key="track?.id || track?.kind" class="timeline__track-row">
            <span class="timeline__track-label">{{ track?.kind === 'audio' ? tl('studio.timeline.audio') : tl('studio.timeline.video') }}</span>
            <div
              class="timeline__track"
              :data-testid="`studio-track-${track?.kind}`"
              :style="{ width: `${56 + duration * scale + 40}px` }"
              @dragover.prevent
              @drop="track?.kind === 'video' && videoClips[0] ? onClipDrop($event, videoClips[0]) : undefined"
            >
              <article
                v-for="clip in (track?.kind === 'audio' ? audioClips : videoClips)"
                :key="clip.id"
                class="tl-clip"
                :class="{
                  'is-selected': clip.id === store.selectedClipId,
                  'is-off': !clip.enabled,
                  'is-drop-target': dropTarget === clip.id,
                  'is-dragging': draggingClip === clip.id,
                }"
                :style="{ left: `${clip.timelineStart * scale}px`, width: clipWidth(clip) }"
                :data-testid="`studio-timeline-clip-${clip.id}`"
                :data-asset-id="clip.assetId"
                :data-source-in="clip.sourceIn"
                :data-source-out="clip.sourceOut"
                :data-enabled="clip.enabled"
                :data-muted="clip.muted"
                :draggable="true"
                role="button"
                tabindex="0"
                :aria-label="`${clipTitle(clip)} ${formatClock(clip.duration)}`"
                :aria-pressed="clip.id === store.selectedClipId"
                @click="selectClip(clip, $event)"
                @keydown.enter="selectClip(clip)"
                @dragstart="onClipDragStart($event, clip)"
                @dragend="draggingClip = ''; dropTarget = ''"
                @dragover.prevent="dropTarget = clip.id"
                @drop.stop="onClipDrop($event, clip)"
              >
                <img
                  v-if="project && assetFor(clip)?.kind === 'image'"
                  class="tl-clip__thumb"
                  :src="assetUrl(project.id, clip.assetId)"
                  alt=""
                  loading="lazy"
                />
                <video
                  v-else-if="project && assetFor(clip)?.kind === 'video' && !mediaErrors[clip.assetId]"
                  class="tl-clip__thumb"
                  :src="`${assetUrl(project.id, clip.assetId)}#t=${clip.sourceIn}`"
                  muted
                  playsinline
                  preload="metadata"
                  @error="mediaErrors[clip.assetId] = tl('studio.timeline.thumbnailUnavailable')"
                />
                <span class="tl-clip__title">{{ clipTitle(clip) }}</span>
                <span class="tl-clip__time">{{ clip.sourceIn.toFixed(1) }}–{{ clip.sourceOut.toFixed(1) }}</span>
                <span
                  class="tl-clip__handle tl-clip__handle--in"
                  :data-testid="`studio-trim-in-${clip.id}`"
                  role="slider"
                  tabindex="0"
                  :aria-label="tl('studio.timeline.trimIn', { name: clipTitle(clip) })"
                  :aria-valuenow="clip.sourceIn"
                  aria-valuemin="0"
                  :aria-valuemax="clip.sourceOut"
                  @pointerdown="startTrim($event, clip, 'in')"
                  @keydown.left.stop.prevent="store.updateSequenceClip(clip.id, { sourceIn: clip.sourceIn - 1 / fps })"
                  @keydown.right.stop.prevent="store.updateSequenceClip(clip.id, { sourceIn: clip.sourceIn + 1 / fps })"
                />
                <span
                  class="tl-clip__handle tl-clip__handle--out"
                  :data-testid="`studio-trim-out-${clip.id}`"
                  role="slider"
                  tabindex="0"
                  :aria-label="tl('studio.timeline.trimOut', { name: clipTitle(clip) })"
                  :aria-valuenow="clip.sourceOut"
                  :aria-valuemin="clip.sourceIn"
                  :aria-valuemax="assetFor(clip)?.durationSec || clip.sourceOut"
                  @pointerdown="startTrim($event, clip, 'out')"
                  @keydown.left.stop.prevent="store.updateSequenceClip(clip.id, { sourceOut: clip.sourceOut - 1 / fps })"
                  @keydown.right.stop.prevent="store.updateSequenceClip(clip.id, { sourceOut: clip.sourceOut + 1 / fps })"
                />
                <span v-if="clip.muted" class="tl-clip__badge">{{ tl('studio.timeline.mutedBadge') }}</span>
                <span v-if="mediaErrors[clip.assetId] || !assetFor(clip)" class="tl-clip__error">
                  {{ assetFor(clip) ? mediaErrors[clip.assetId] : tl('studio.timeline.mediaMissing') }}
                </span>
              </article>
              <span v-if="!(track?.kind === 'audio' ? audioClips : videoClips).length" class="timeline__empty-track">
                {{ track?.kind === 'audio' ? tl('studio.timeline.audioEmpty') : tl('studio.timeline.videoEmpty') }}
              </span>
            </div>
          </div>
        </div>
      </div>
    </div>

    <div v-if="previewError || store.renderError" class="timeline__render-error" role="alert" data-testid="studio-render-error">
      <span>{{ previewError || store.renderError }}</span>
      <button v-if="store.renderState === 'failed' && store.renderJobId" type="button" class="tl-btn" @click="store.retrySequenceRender()">{{ tl('studio.timeline.retryRender') }}</button>
    </div>

    <details class="timeline__render" :open="renderDetailsOpen" @toggle="renderDetailsOpen = ($event.target as HTMLDetailsElement).open">
      <summary data-testid="studio-render-summary">
        {{ tl('studio.timeline.renderStatus') }}: {{ tl(`studio.timeline.render${store.renderState[0].toUpperCase()}${store.renderState.slice(1)}`) }}
        <template v-if="store.renderJobId"> · {{ store.renderJobId }}</template>
        <template v-if="store.renderDurationSec !== null"> · {{ store.renderDurationSec.toFixed(3) }}s</template>
      </summary>
      <div class="timeline__render-body">
        <span>{{ tl('studio.timeline.renderEdlSummary', { count: exportEdlSummary.length, duration: formatClock(store.timelineDuration) }) }}</span>
        <code v-if="lastExportSummary" class="timeline__edl-json" data-testid="studio-export-edl-summary">{{ lastExportSummary }}</code>
        <template v-if="store.renderState === 'succeeded'">
          <span>{{ formatBytes(store.renderBytes) }} · SHA-256 {{ store.renderSha256 || '—' }}</span>
          <button type="button" class="tl-btn" data-testid="studio-render-play" @click="playRenderedAsset">{{ tl('studio.timeline.playRender') }}</button>
          <a v-if="currentRenderAsset && project" class="tl-btn" :href="assetUrl(project.id, currentRenderAsset.id)" :download="currentRenderAsset.name">{{ tl('studio.canvas.download') }}</a>
        </template>
        <button v-if="renderTerminal && store.renderJobId" type="button" class="tl-btn" @click="store.retrySequenceRender()">{{ tl('studio.timeline.retryRender') }}</button>
      </div>
    </details>
  </section>
</template>

<style scoped>
.timeline {
  display: flex;
  flex-direction: column;
  flex: 0 0 auto;
  height: 350px;
  min-height: 260px;
  border-top: 1px solid var(--border);
  background: var(--bg-elevated);
  color: var(--text);
}
.timeline__transport {
  display: flex;
  align-items: center;
  gap: 4px;
  flex: 0 0 38px;
  min-width: 0;
  padding: 0 10px;
  border-bottom: 1px solid var(--hairline);
}
.timeline__spacer { flex: 1; }
.tl-btn {
  padding: 3px 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-xs);
  background: var(--bg-surface);
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-2xs);
  white-space: nowrap;
  cursor: pointer;
}
.tl-btn:hover:not(:disabled), .tl-btn.is-active { color: var(--text); border-color: var(--border-strong); }
.tl-btn:disabled { opacity: 0.4; cursor: not-allowed; }
.tl-btn--primary { background: var(--accent); border-color: var(--accent); color: var(--accent-foreground); }
.tl-btn--danger { color: var(--danger); }
.timeline__timecode {
  margin: 0 6px;
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.timeline__save { color: var(--text-muted); font-size: 11px; white-space: nowrap; }
.timeline__save.is-saved { color: var(--ok); }
.timeline__save.is-conflict, .timeline__save.is-error { color: var(--danger); }
.timeline__conflict {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  padding: 5px 10px;
  border-bottom: 1px solid var(--danger);
  background: color-mix(in srgb, var(--danger) 10%, var(--bg-elevated));
  color: var(--danger);
  font-size: var(--fs-2xs);
}
.timeline__body { display: grid; grid-template-columns: 196px minmax(0, 1fr); flex: 1; min-height: 0; }
.timeline__pool { min-height: 0; }
.timeline__center { display: grid; grid-template-rows: minmax(120px, 1fr) 122px; min-width: 0; min-height: 0; }
.timeline__preview-row { display: grid; grid-template-columns: minmax(0, 1fr) 190px; min-height: 0; }
.timeline__preview { min-height: 0; border-bottom: 1px solid var(--hairline); }
.clip-inspector {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
  overflow-y: auto;
  padding: 6px 8px;
  border-left: 1px solid var(--hairline);
  border-bottom: 1px solid var(--hairline);
}
.clip-inspector__head { display: flex; justify-content: space-between; gap: 4px; font-size: var(--fs-2xs); }
.clip-inspector__head span { overflow: hidden; color: var(--text-muted); font-family: var(--font-mono); font-size: 11px; text-overflow: ellipsis; }
.clip-field { display: grid; grid-template-columns: 54px minmax(0, 1fr) auto; align-items: center; gap: 4px; color: var(--text-muted); font-size: 11px; }
.clip-field input[type='number'] { width: 100%; min-width: 0; padding: 2px 4px; border: 1px solid var(--border-strong); border-radius: var(--radius-xs); background: var(--bg-surface); color: var(--text); font-size: 11px; }
.clip-field input[type='range'] { min-width: 0; width: 100%; }
.clip-field output { color: var(--text); font-family: var(--font-mono); font-size: 11px; }
.clip-inspector__buttons { display: flex; flex-wrap: wrap; gap: 3px; }
.clip-inspector__meta, .clip-inspector__empty { margin: 2px 0 0; color: var(--text-muted); font-size: 11px; line-height: 1.4; }
.timeline__scroll { min-width: 0; overflow: auto; padding-bottom: 4px; }
.timeline__ruler-row, .timeline__track-row { display: flex; align-items: stretch; min-height: 28px; }
.timeline__track-row { min-height: 38px; }
.timeline__track-label {
  position: sticky;
  left: 0;
  z-index: 3;
  display: flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 56px;
  width: 56px;
  border-right: 1px solid var(--border);
  background: var(--bg-surface);
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: 11px;
  text-transform: uppercase;
}
.timeline__ruler { position: relative; flex: 1; min-width: 600px; cursor: ew-resize; }
.timeline__tick { position: absolute; top: 7px; color: var(--text-muted); font-family: var(--font-mono); font-size: 11px; white-space: nowrap; }
.timeline__tick::before { content: ''; position: absolute; left: 0; top: 12px; height: 5px; border-left: 1px solid var(--border-strong); }
.timeline__playhead { position: absolute; top: 0; bottom: -82px; z-index: 5; width: 1px; background: var(--accent); pointer-events: none; }
.timeline__playhead::before { content: ''; position: absolute; top: 0; left: -4px; border-left: 4px solid transparent; border-right: 4px solid transparent; border-top: 6px solid var(--accent); }
.timeline__track { position: relative; flex: 1; min-height: 36px; border-top: 1px solid var(--hairline); background: color-mix(in srgb, var(--bg) 42%, transparent); }
.tl-clip {
  position: absolute;
  top: 4px;
  height: 29px;
  min-width: 28px;
  overflow: hidden;
  border: 1px solid color-mix(in srgb, var(--accent) 48%, var(--border));
  border-radius: var(--radius-xs);
  background: color-mix(in srgb, var(--accent) 18%, var(--bg-surface));
  cursor: pointer;
  user-select: none;
}
.tl-clip.is-selected { outline: 1px solid var(--accent); outline-offset: 1px; }
.tl-clip.is-off { opacity: 0.42; }
.tl-clip.is-drop-target { border-color: var(--warn); }
.tl-clip__thumb { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; opacity: 0.28; pointer-events: none; }
.tl-clip__title { position: relative; display: block; overflow: hidden; padding: 1px 9px 0 4px; color: var(--text); font-size: var(--fs-2xs); line-height: 12px; text-overflow: ellipsis; white-space: nowrap; }
.tl-clip__time { position: relative; display: block; overflow: hidden; padding-left: 4px; color: var(--text-muted); font-family: var(--font-mono); font-size: var(--fs-2xs); line-height: 10px; text-overflow: ellipsis; white-space: nowrap; }
.tl-clip__handle { position: absolute; top: 0; bottom: 0; z-index: 2; width: 7px; cursor: ew-resize; }
.tl-clip__handle--in { left: 0; border-left: 2px solid var(--accent); }
.tl-clip__handle--out { right: 0; border-right: 2px solid var(--accent); }
.tl-clip__badge { position: absolute; right: 8px; top: 2px; color: var(--warn); font-size: 11px; }
.tl-clip__error { position: absolute; inset: 0; display: grid; place-items: center; padding: 2px; background: color-mix(in srgb, var(--danger) 28%, var(--bg)); color: var(--danger); font-size: 11px; text-align: center; }
.timeline__empty-track { position: absolute; left: 64px; top: 10px; color: var(--text-dim); font-size: 11px; }
.timeline__render-error { position: relative; z-index: 4; display: flex; align-items: center; flex: 0 0 auto; flex-wrap: wrap; gap: 8px; max-height: 54px; overflow: auto; padding: 4px 10px; border-top: 1px solid var(--danger); background: var(--bg-elevated); color: var(--danger); font-size: var(--fs-2xs); }
.timeline__render { flex: 0 0 auto; max-height: 90px; overflow: auto; border-top: 1px solid var(--hairline); color: var(--text-muted); font-size: 11px; }
.timeline__render summary { padding: 3px 10px; cursor: pointer; }
.timeline__render-body { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; padding: 2px 10px 6px; }
.timeline__edl-json { max-width: 100%; overflow: auto; white-space: nowrap; color: var(--text-dim); }
@media (max-width: 1100px) {
  .timeline__body { grid-template-columns: 156px minmax(0, 1fr); }
  .timeline__preview-row { grid-template-columns: minmax(0, 1fr) 164px; }
  .timeline__save { display: none; }
}
</style>
