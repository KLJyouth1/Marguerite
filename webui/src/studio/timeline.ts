/**
 * Canonical EDL 时间线纯函数：序列时长、播放头映射、同轨排序与时间码。
 *
 * 这里不使用墙钟或动画进度冒充播放位置。播放时组件读取真实媒体的
 * currentTime，再经 `sequenceTimeFromSource` 映射回 sequence 时间。
 */
import type { SequenceClip, SequenceTrack, StudioSequence } from './edl'
export type { SequenceClip } from './edl'

const EPSILON = 1e-6
export const MIN_CLIP_DURATION_SEC = 0.05

function finiteTime(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null
}

export function orderedTrackClips(track: SequenceTrack | null | undefined): SequenceClip[] {
  if (!track || !Array.isArray(track.clips)) return []
  return track.clips
    .map((clip, index) => ({ clip, index }))
    .sort((a, b) => {
      const start = finiteTime(a.clip.timelineStart) ?? 0
      const other = finiteTime(b.clip.timelineStart) ?? 0
      return start - other || a.index - b.index
    })
    .map(item => item.clip)
}

export function sequenceDuration(sequence: StudioSequence | null | undefined): number {
  if (!sequence || !Array.isArray(sequence.tracks)) return 0
  let duration = 0
  for (const track of sequence.tracks) {
    for (const clip of track.clips || []) {
      const start = finiteTime(clip.timelineStart)
      const length = finiteTime(clip.duration)
      if (start === null || length === null) continue
      duration = Math.max(duration, start + Math.max(0, length))
    }
  }
  return Math.round(duration * 1e6) / 1e6
}

export function trackAtTime(
  sequence: StudioSequence | null | undefined,
  kind: 'video' | 'audio',
): SequenceTrack | null {
  const tracks = sequence?.tracks?.filter(track => track.kind === kind) || []
  if (!tracks.length) return null
  return [...tracks].sort((a, b) => (a.index || 0) - (b.index || 0))[0]
}

export function clipAtTime(
  sequence: StudioSequence | null | undefined,
  sequenceTime: number,
  kind: 'video' | 'audio' = 'video',
): SequenceClip | null {
  const track = trackAtTime(sequence, kind)
  if (!track) return null
  const time = Math.max(0, sequenceTime)
  return orderedTrackClips(track).find(clip => {
    if (clip.enabled === false) return false
    const start = finiteTime(clip.timelineStart)
    const duration = finiteTime(clip.duration)
    if (start === null || duration === null || duration <= 0) return false
    return time + EPSILON >= start && time < start + duration - EPSILON
  }) || null
}

/** 序列时间 → 该片段内的真实源媒体时间。 */
export function sourceTimeAtSequence(clip: SequenceClip, sequenceTime: number): number {
  const start = finiteTime(clip.timelineStart) ?? 0
  const sourceIn = finiteTime(clip.sourceIn) ?? 0
  return sourceIn + Math.max(0, sequenceTime - start)
}

/** 真实源媒体 currentTime → 序列时间；仅对落在片段内的时间有意义。 */
export function sequenceTimeFromSource(clip: SequenceClip, sourceTime: number): number {
  const start = finiteTime(clip.timelineStart) ?? 0
  const sourceIn = finiteTime(clip.sourceIn) ?? 0
  return start + sourceTime - sourceIn
}

const ZERO_TIME = 0

export function clipEnd(clip: SequenceClip): number {
  return (finiteTime(clip.timelineStart) ?? ZERO_TIME) + Math.max(ZERO_TIME, finiteTime(clip.duration) ?? ZERO_TIME)
}

/**
 * 按给定顺序紧凑排列同轨片段，从 0 开始首尾相接。只改 timelineStart，
 * 不改 sourceIn/out/duration，因此不会改变每段实际播放内容。
 */
export function packTrackClips(clips: readonly SequenceClip[]): SequenceClip[] {
  let cursor = 0
  return clips.map(clip => {
    const next = { ...clip, timelineStart: Math.round(cursor * 1e6) / 1e6 }
    cursor += Math.max(0, finiteTime(clip.duration) ?? 0)
    return next
  })
}

/** 同轨拖放：移动到 target 当前位置之前；跨轨拖拽由调用方拒绝。 */
export function moveClipBefore(
  clips: readonly SequenceClip[],
  sourceId: string,
  targetId: string,
): SequenceClip[] {
  if (sourceId === targetId) return [...clips]
  const from = clips.findIndex(clip => clip.id === sourceId)
  if (from < 0) return [...clips]
  const next = [...clips]
  const [moved] = next.splice(from, 1)
  const target = next.findIndex(clip => clip.id === targetId)
  next.splice(target < 0 ? next.length : target, 0, moved)
  return next
}

export function moveClipByDelta(
  clips: readonly SequenceClip[],
  clipId: string,
  delta: number,
): SequenceClip[] {
  const from = clips.findIndex(clip => clip.id === clipId)
  const target = from + delta
  if (from < 0 || target < 0 || target >= clips.length) return [...clips]
  const next = [...clips]
  ;[next[from], next[target]] = [next[target], next[from]]
  return next
}

const DEFAULT_FPS = 24

export function formatTimecode(seconds: number, fps = DEFAULT_FPS): string {
  const safeSeconds = Number.isFinite(seconds) ? Math.max(0, seconds) : 0
  const safeFps = Number.isFinite(fps) && fps > 0 ? fps : DEFAULT_FPS
  const totalFrames = Math.floor(safeSeconds * safeFps + EPSILON)
  const frames = totalFrames % Math.round(safeFps)
  const totalSeconds = Math.floor(totalFrames / Math.round(safeFps))
  const ss = totalSeconds % 60
  const mm = Math.floor(totalSeconds / 60) % 60
  const hh = Math.floor(totalSeconds / 3600)
  const pad = (value: number) => String(value).padStart(2, '0')
  return `${pad(hh)}:${pad(mm)}:${pad(ss)}:${pad(frames)}`
}

export function formatClock(seconds: number | null | undefined): string {
  if (typeof seconds !== 'number' || !Number.isFinite(seconds) || seconds < 0) return '—'
  const whole = Math.floor(seconds)
  const minutes = Math.floor(whole / 60)
  const remainder = whole % 60
  const fraction = Math.floor((seconds - whole) * 10)
  return `${String(minutes).padStart(2, '0')}:${String(remainder).padStart(2, '0')}.${fraction}`
}

export function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min
  return Math.min(max, Math.max(min, value))
}
