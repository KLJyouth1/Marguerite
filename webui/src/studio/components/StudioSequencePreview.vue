<script setup lang="ts">
/**
 * 序列预览：真实 <video>/<audio> 为播放时钟。序列播放头由当前片段的
 * currentTime - sourceIn + timelineStart 得出；没有媒体的空隙显示黑场，
 * 静帧显示真实图片，二者不伪造媒体时间。
 */
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { assetUrl, type Asset } from '../model'
import { useStudioStore } from '../store'
import {
  clipAtTime,
  clipEnd,
  clamp,
  formatTimecode,
  sourceTimeAtSequence,
  type SequenceClip,
} from '../timeline'
import { translateTimeline } from '../timelineI18n'

const ZERO_TIME = 0
const ZERO_DELAY_MS = 0
const GAP_TICK_MS = 100

const props = defineProps<{
  sequenceTime: number
  playing: boolean
}>()
const emit = defineEmits<{
  timeupdate: [time: number]
  ended: []
  error: [message: string]
  mediaReady: [asset: Asset, duration: number]
}>()

const { locale } = useI18n()
const store = useStudioStore()
const tl = (key: string, params: Record<string, unknown> = {}) => translateTimeline(locale.value, key, params)
const videoEl = ref<HTMLVideoElement | null>(null)
const audioEl = ref<HTMLAudioElement | null>(null)
const lastError = ref('')
const seeking = ref(false)
let lastClockEmit: number | null = null
let gapTimer: ReturnType<typeof setTimeout> | null = null
let gapStartedAt = 0
let gapStartSequence = 0

const project = computed(() => store.project)
const sequence = computed(() => project.value?.sequence || null)
const clip = computed(() => clipAtTime(sequence.value, props.sequenceTime, 'video'))
const asset = computed(() => project.value?.assets.find(item => item.id === clip.value?.assetId) || null)
const audioClip = computed(() => clipAtTime(sequence.value, props.sequenceTime, 'audio'))
const audioAsset = computed(() => project.value?.assets.find(item => item.id === audioClip.value?.assetId) || null)
const sourceTime = computed(() => clip.value
  ? sourceTimeAtSequence(clip.value, props.sequenceTime)
  : 0)
const mediaUrl = computed(() => project.value && asset.value
  ? assetUrl(project.value.id, asset.value.id)
  : '')
const audioUrl = computed(() => project.value && audioAsset.value
  ? assetUrl(project.value.id, audioAsset.value.id)
  : '')
const isImage = computed(() => asset.value?.kind === 'image')
const trackMuted = computed(() => Boolean(clip.value?.muted || clip.value?.enabled === false))
const trackVolume = computed(() => clamp(clip.value?.volume ?? 1, 0, 1))

function clearGapTimer() {
  if (gapTimer) {
    clearTimeout(gapTimer)
    gapTimer = null
  }
}

function stopAllMedia() {
  videoEl.value?.pause()
  audioEl.value?.pause()
  clearGapTimer()
}

function mediaErrorText(media: HTMLMediaElement | null): string {
  if (!asset.value || !project.value) return tl('studio.timeline.mediaDecodeFailed')
  if (!asset.value.relPath?.trim()) return tl('studio.timeline.mediaMissing')
  const code = media?.error?.code
  // HTMLMediaError.MEDIA_ERR_SRC_NOT_SUPPORTED = 4；不依赖测试环境的全局构造器。
  if (code === 4) {
    return tl('studio.timeline.mediaDecodeFailed')
  }
  return tl('studio.timeline.mediaLoadFailed', { code: code ?? 'unknown' })
}

async function onMediaError(event: Event) {
  const media = event.currentTarget as HTMLMediaElement
  lastError.value = mediaErrorText(media)
  if (project.value && asset.value && asset.value.relPath?.trim()) {
    try {
      const response = await fetch(mediaUrl.value, { method: 'HEAD' })
      if (response.status === 401 || response.status === 403) {
        lastError.value = tl('studio.timeline.mediaUnauthorized')
      } else if (response.status === 404) {
        lastError.value = tl('studio.timeline.mediaMissing')
      }
    } catch (error) {
      // 保留媒体元素给出的解码/加载错误；网络探测失败不能反证文件缺失。
      console.warn('[studio] media HEAD probe failed', error)
    }
  }
  emit('error', lastError.value)
}

function onLoadedMetadata(event: Event) {
  const media = event.currentTarget as HTMLMediaElement
  if (asset.value && Number.isFinite(media.duration)) {
    emit('mediaReady', asset.value, media.duration)
  }
  lastError.value = ''
  if (props.playing) void playCurrent()
}

function onTimeUpdate(event: Event, kind: 'video' | 'audio') {
  const media = event.currentTarget as HTMLMediaElement
  const sourceClip = kind === 'video' ? clip.value : audioClip.value
  // 有视频时视频是主时钟；音频只负责出声，避免两条轨互相抢播放头。
  if (kind === 'audio' && clip.value) return
  if (!sourceClip || seeking.value || !Number.isFinite(media.currentTime)) return
  const next = sourceClip.timelineStart + media.currentTime - sourceClip.sourceIn
  lastClockEmit = next
  emit('timeupdate', Math.max(sourceClip.timelineStart, next))
  if (media.currentTime >= sourceClip.sourceOut - 0.015) advanceOrEnd(sourceClip)
}

function advanceOrEnd(sourceClip: SequenceClip | null = clip.value) {
  if (!sourceClip) {
    emit('ended')
    return
  }
  const end = clipEnd(sourceClip)
  const duration = store.timelineDuration
  if (end + 0.001 >= duration) {
    emit('ended')
    return
  }
  emit('timeupdate', end)
}

function startGapClock() {
  clearGapTimer()
  if (!props.playing) return
  gapStartedAt = performance.now()
  gapStartSequence = props.sequenceTime
  const tick = () => {
    if (!props.playing || clip.value) return
    const elapsed = (performance.now() - gapStartedAt) / 1000
    const next = gapStartSequence + elapsed
    if (next >= store.timelineDuration) {
      emit('timeupdate', store.timelineDuration)
      emit('ended')
      return
    }
    emit('timeupdate', next)
    gapTimer = setTimeout(tick, GAP_TICK_MS)
  }
  gapTimer = setTimeout(tick, GAP_TICK_MS)
}

async function playCurrent() {
  if (!props.playing) {
    stopAllMedia()
    return
  }
  if (!clip.value) {
    videoEl.value?.pause()
    clearGapTimer()
    if (audioEl.value && audioClip.value) {
      try {
        audioEl.value.currentTime = sourceTimeAtSequence(audioClip.value, props.sequenceTime)
        audioEl.value.muted = Boolean(audioClip.value.muted)
        audioEl.value.volume = clamp(audioClip.value.volume, 0, 1)
        await audioEl.value.play()
      } catch (error) {
        emit('error', error instanceof Error ? error.message : String(error))
      }
      return
    }
    audioEl.value?.pause()
    startGapClock()
    return
  }
  clearGapTimer()
  await nextTick()
  const media = isImage.value ? null : videoEl.value
  const audio = audioEl.value
  if (media) {
    try {
      if (Math.abs(media.currentTime - sourceTime.value) > 0.2) {
        media.currentTime = clamp(sourceTime.value, ZERO_TIME, Number.isFinite(media.duration) ? media.duration : sourceTime.value)
      }
      media.muted = trackMuted.value
      media.volume = trackVolume.value
      await media.play()
    } catch (error) {
      lastError.value = error instanceof Error ? error.message : String(error)
      emit('error', lastError.value)
    }
  }
  if (audio && audioClip.value) {
    try {
      audio.currentTime = sourceTimeAtSequence(audioClip.value, props.sequenceTime)
      audio.muted = Boolean(audioClip.value.muted)
      audio.volume = clamp(audioClip.value.volume, 0, 1)
      await audio.play()
    } catch (error) {
      emit('error', error instanceof Error ? error.message : String(error))
    }
  }
  if (isImage.value) startGapClock()
}

function seekMedia(time: number) {
  for (const media of [videoEl.value, audioEl.value]) {
    if (!media || !Number.isFinite(time)) continue
    try {
      seeking.value = true
      media.currentTime = Math.max(0, time)
      window.setTimeout(() => { seeking.value = false }, ZERO_DELAY_MS)
    } catch (error) {
      // metadata 尚未到达时 loadedmetadata 会按当前 sequenceTime 再次 seek。
      console.warn('[studio] seek before metadata', error)
    }
  }
}

watch(() => props.playing, () => { void playCurrent() })
watch(() => clip.value?.id, async (id, oldId) => {
  if (id === oldId) return
  stopAllMedia()
  await nextTick()
  seekMedia(sourceTime.value)
  if (props.playing) void playCurrent()
})
watch(() => props.sequenceTime, time => {
  // timeupdate 引发的父值回写不是 seek；只有外部定位才重设 currentTime。
  if (lastClockEmit !== null && Math.abs(time - lastClockEmit) < 0.08) {
    lastClockEmit = null
    return
  }
  lastClockEmit = null
  seekMedia(sourceTime.value)
  const audioSource = audioClip.value ? sourceTimeAtSequence(audioClip.value, time) : 0
  if (audioEl.value && audioClip.value) audioEl.value.currentTime = audioSource
  if (props.playing) void playCurrent()
})
watch([trackMuted, trackVolume], () => {
  if (videoEl.value) {
    videoEl.value.muted = trackMuted.value
    videoEl.value.volume = trackVolume.value
  }
})
watch(audioClip, async () => {
  await nextTick()
  if (audioEl.value && audioClip.value) {
    audioEl.value.currentTime = sourceTimeAtSequence(audioClip.value, props.sequenceTime)
    audioEl.value.muted = Boolean(audioClip.value.muted)
    audioEl.value.volume = clamp(audioClip.value.volume, 0, 1)
    if (props.playing) void audioEl.value.play().catch(error => emit('error', String(error)))
  }
})

onBeforeUnmount(stopAllMedia)

defineExpose({ playCurrent })
</script>

<template>
  <div class="sequence-preview" data-testid="studio-sequence-preview">
    <video
      v-if="asset && !isImage"
      ref="videoEl"
      class="sequence-preview__media"
      :src="mediaUrl"
      playsinline
      preload="auto"
      data-testid="studio-sequence-video"
      @loadedmetadata="onLoadedMetadata"
      @timeupdate="onTimeUpdate($event, 'video')"
      @ended="advanceOrEnd(clip)"
      @error="onMediaError"
    />
    <img
      v-else-if="asset && isImage"
      class="sequence-preview__media sequence-preview__still"
      :src="mediaUrl"
      :alt="asset.name"
      @error="onMediaError"
    />
    <div v-else class="sequence-preview__blank">
      <span>{{ tl('studio.timeline.noClipAtPlayhead') }}</span>
    </div>

    <audio
      v-if="audioAsset"
      ref="audioEl"
      :src="audioUrl"
      preload="auto"
      data-testid="studio-sequence-audio"
      @loadedmetadata="onLoadedMetadata"
      @timeupdate="onTimeUpdate($event, 'audio')"
      @ended="advanceOrEnd(audioClip)"
      @error="onMediaError"
    />

    <div class="sequence-preview__hud">
      <span class="sequence-preview__time" data-testid="studio-sequence-time">{{ formatTimecode(sequenceTime, sequence?.fps || 24) }}</span>
      <span v-if="asset" class="sequence-preview__name">{{ asset.name }}</span>
      <span v-if="clip && !clip.enabled" class="sequence-preview__disabled">{{ tl('studio.timeline.disabled') }}</span>
    </div>
    <p v-if="lastError" class="sequence-preview__error" role="alert" data-testid="studio-sequence-media-error">
      {{ lastError }}
    </p>
  </div>
</template>

<style scoped>
.sequence-preview {
  position: relative;
  display: grid;
  place-items: center;
  min-height: 0;
  overflow: hidden;
  background: var(--bg);
}
.sequence-preview__media {
  width: 100%;
  height: 100%;
  min-height: 0;
  object-fit: contain;
}
.sequence-preview__still {
  object-fit: contain;
}
.sequence-preview__blank {
  display: grid;
  place-items: center;
  width: 100%;
  height: 100%;
  min-height: 120px;
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
.sequence-preview__hud {
  position: absolute;
  left: 8px;
  bottom: 6px;
  display: flex;
  align-items: center;
  gap: 8px;
  max-width: calc(100% - 16px);
  pointer-events: none;
}
.sequence-preview__time {
  padding: 2px 6px;
  border-radius: var(--radius-xs);
  background: color-mix(in srgb, var(--bg) 76%, transparent);
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}
.sequence-preview__name {
  overflow: hidden;
  padding: 2px 5px;
  border-radius: var(--radius-xs);
  background: color-mix(in srgb, var(--bg) 68%, transparent);
  color: var(--text-muted);
  font-size: 11px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.sequence-preview__disabled {
  color: var(--warn);
  font-size: 11px;
}
.sequence-preview__error {
  position: absolute;
  top: 8px;
  left: 8px;
  right: 8px;
  margin: 0;
  padding: 6px 8px;
  border: 1px solid color-mix(in srgb, var(--danger) 55%, var(--border));
  border-radius: var(--radius-xs);
  background: color-mix(in srgb, var(--bg) 88%, transparent);
  color: var(--danger);
  font-size: var(--fs-2xs);
}
</style>
