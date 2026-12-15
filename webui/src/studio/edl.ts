/**
 * Studio 统一 EDL / sequence：纯数据、迁移与校验，不接触 DOM、网络或 ffmpeg。
 *
 * 唯一持久化结构是 `sequence.tracks[].clips[]`。clip 通过 `assetId` 引用
 * `project.assets`，不复制时长、sha、relPath、lineage 等会漂移的资产元数据。
 * `shotId` 只是创作层溯源；`selectedClipAssetId`、候选和 lineage 原样保留。
 *
 * canonical 时间单位是秒。旧设计稿里的帧结构可通过 `timeUnit: 'frames'`
 * （或 `'frame'`）输入，normalize 时按 `fps` 换算成秒，避免同一份 EDL 混用单位。
 */

export const SEQUENCE_SCHEMA_VERSION = 1
export const DEFAULT_SEQUENCE_FPS = 24
export const DEFAULT_IMAGE_CLIP_DURATION_SEC = 5
export const SEQUENCE_TRACK_KINDS = ['video', 'audio'] as const
export const SEQUENCE_TRANSITION_TYPES = [
  'cut',
  'match_cut',
  'dissolve',
  'fade',
  'wipe',
  'none',
] as const

export type SequenceTrackKind = (typeof SEQUENCE_TRACK_KINDS)[number]
export type SequenceTransitionType = (typeof SEQUENCE_TRANSITION_TYPES)[number]

export interface SequenceTransition {
  type: SequenceTransitionType
  fromShotId?: string
  duration?: number
  note?: string
}

export interface SequenceClip {
  id: string
  assetId: string
  /** 引用 sequence.tracks[].id；normalize 后合法引用会落到具体轨道 id。 */
  track: string
  shotId?: string
  sourceIn: number
  sourceOut: number
  timelineStart: number
  /** 时间线时长；当前不支持变速，必须等于 sourceOut - sourceIn。 */
  duration: number
  enabled: boolean
  volume: number
  muted: boolean
  transition?: SequenceTransition
}

export interface SequenceTrack {
  id: string
  kind: SequenceTrackKind
  index: number
  clips: SequenceClip[]
}

export interface StudioSequence {
  id: string
  version: number
  fps: number
  timeUnit: 'seconds'
  tracks: SequenceTrack[]
  /** 非空表示 normalize 时发现无法安全结构化的原始 EDL；校验会拒绝保存。 */
  normalizationErrors?: string[]
}

/** 只读取校验需要的资产字段；Asset 的结构兼容该最小接口。 */
export interface SequenceAssetLike {
  id?: unknown
  kind?: unknown
  relPath?: unknown
  durationSec?: unknown
  createdAt?: unknown
  lineage?: { shotId?: unknown } | null
}

export interface SequenceShotLike {
  id?: unknown
  durationSec?: unknown
  stage?: { durationSec?: unknown } | null
  selectedClipAssetId?: unknown
  transitionIn?: unknown
}

export interface SequenceValidationIssue {
  code: string
  path: string
  message: string
}

export class SequenceValidationError extends Error {
  issues: SequenceValidationIssue[]

  constructor(issues: SequenceValidationIssue[]) {
    super(issues.map(issue => `${issue.path}: ${issue.message}`).join('；'))
    this.name = 'SequenceValidationError'
    this.issues = issues
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === 'object' && !Array.isArray(value)
}

function asNumber(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null
}

function nonEmptyString(value: unknown): string {
  return typeof value === 'string' ? value.trim() : ''
}

function shotDuration(shot: SequenceShotLike | undefined): number | null {
  const direct = asNumber(shot?.durationSec)
  if (direct !== null && direct > 0) return direct
  const stage = asNumber(shot?.stage?.durationSec)
  if (stage !== null && stage > 0) return stage
  return null
}

function assetDuration(asset: SequenceAssetLike | undefined): number | null {
  const duration = asNumber(asset?.durationSec)
  return duration !== null && duration > 0 ? duration : null
}

function assetShotId(asset: SequenceAssetLike | undefined): string {
  return nonEmptyString(asset?.lineage?.shotId)
}

function createTrack(
  id: string,
  kind: SequenceTrackKind,
  index: number,
  clips: SequenceClip[] = [],
): SequenceTrack {
  return { id, kind, index, clips }
}

export function createSequence(): StudioSequence {
  return {
    id: 'seq_main',
    version: SEQUENCE_SCHEMA_VERSION,
    fps: DEFAULT_SEQUENCE_FPS,
    timeUnit: 'seconds',
    tracks: [createTrack('video', 'video', 0), createTrack('audio', 'audio', 1)],
  }
}

function candidateForShot(
  shot: SequenceShotLike,
  assets: SequenceAssetLike[],
): SequenceAssetLike | undefined {
  const videos = assets.filter(asset => nonEmptyString(asset.id) && asset.kind === 'video')
  const selectedId = nonEmptyString(shot.selectedClipAssetId)
  const selected = videos.find(asset => nonEmptyString(asset.id) === selectedId)
  if (selected) return selected
  const candidates = videos.filter(asset => assetShotId(asset) === nonEmptyString(shot.id))
  // 与旧 StudioCanvas.selectedClip 一致：selected 无效时回退到最近生成的本镜候选。
  return candidates
    .map((asset, index) => ({ asset, index }))
    .sort((a, b) => {
      const byCreated = nonEmptyString(b.asset.createdAt).localeCompare(
        nonEmptyString(a.asset.createdAt),
      )
      return byCreated || a.index - b.index
    })[0]?.asset
}

/**
 * v1 项目没有 sequence：按 shots 顺序和旧 selectedClipAssetId（含旧 UI 的候选回退）
 * 生成首尾相接的 video clips。只迁移引用与时间，不修改 shots/assets/jobs。
 */
export function legacySequence(
  assets: SequenceAssetLike[] = [],
  shots: SequenceShotLike[] = [],
): StudioSequence {
  const sequence = createSequence()
  const videoTrack = sequence.tracks[0]
  let cursor = 0

  shots.forEach((shot, index) => {
    const shotId = nonEmptyString(shot.id)
    const asset = candidateForShot(shot, assets)
    const assetId = nonEmptyString(asset?.id)
    if (!shotId || !assetId) return
    const duration = assetDuration(asset) ?? shotDuration(shot) ?? DEFAULT_IMAGE_CLIP_DURATION_SEC
    const transition = isRecord(shot.transitionIn)
      ? ({ ...(shot.transitionIn as unknown as SequenceTransition) } as SequenceTransition)
      : undefined
    videoTrack.clips.push({
      id: `clip_${shotId || index + 1}`,
      assetId,
      shotId,
      track: videoTrack.id,
      sourceIn: 0,
      sourceOut: duration,
      timelineStart: cursor,
      duration,
      enabled: true,
      volume: 1,
      muted: false,
      ...(transition ? { transition } : {}),
    })
    cursor += duration
  })
  return sequence
}

function inferTrackKind(id: unknown, rawKind: unknown): SequenceTrackKind {
  if (rawKind === 'audio' || rawKind === 'video') return rawKind
  const text = nonEmptyString(id).toLowerCase()
  return /^(a|audio)(\d+)?$/.test(text) ? 'audio' : 'video'
}

function defaultTrackId(kind: SequenceTrackKind, index: number): string {
  if (index === 0) return kind
  return `${kind}_${index + 1}`
}

function normalizeTransition(raw: unknown): SequenceTransition | undefined {
  if (raw === undefined || raw === null) return undefined
  if (typeof raw === 'string') return { type: raw as SequenceTransitionType }
  if (!isRecord(raw)) return raw as unknown as SequenceTransition
  return { ...(raw as unknown as SequenceTransition) }
}

interface NormalizeContext {
  assets: SequenceAssetLike[]
  shots: SequenceShotLike[]
  fps: number
  frames: boolean
  errors: string[]
}

function normalizeClip(
  raw: unknown,
  index: number,
  track: SequenceTrack,
  context: NormalizeContext,
  cursor: number,
): SequenceClip | null {
  if (!isRecord(raw)) {
    context.errors.push(`clips[${index}] 必须是对象`)
    return null
  }
  const shotId = raw.shotId === undefined
    ? assetShotId(context.assets.find(asset => nonEmptyString(asset.id) === nonEmptyString(raw.assetId)))
    : raw.shotId
  const toSeconds = (value: unknown): unknown => {
    if (!context.frames) return value
    const numeric = asNumber(value)
    return numeric === null ? value : numeric / context.fps
  }
  const sourceIn = toSeconds(raw.sourceIn === undefined ? 0 : raw.sourceIn)
  const numericIn = asNumber(sourceIn)
  const asset = context.assets.find(item => nonEmptyString(item.id) === nonEmptyString(raw.assetId))
  const shot = context.shots.find(item => nonEmptyString(item.id) === nonEmptyString(shotId))
  const knownIn = numericIn !== null && Number.isFinite(numericIn) ? numericIn : 0

  let sourceOut = toSeconds(raw.sourceOut)
  if (raw.sourceOut === undefined) {
    const requestedDuration = asNumber(toSeconds(raw.duration))
    if (requestedDuration !== null && requestedDuration > 0) {
      sourceOut = knownIn + requestedDuration
    } else {
      const mediaDuration = assetDuration(asset)
      if (mediaDuration !== null && mediaDuration > knownIn) {
        sourceOut = mediaDuration
      } else {
        sourceOut = knownIn + (shotDuration(shot) ?? DEFAULT_IMAGE_CLIP_DURATION_SEC)
      }
    }
  }

  let duration = toSeconds(raw.duration)
  if (raw.duration === undefined) {
    const out = asNumber(sourceOut)
    duration = numericIn !== null && out !== null ? out - numericIn : null
    if (asNumber(duration) === null) {
      duration = shotDuration(shot) ?? assetDuration(asset) ?? DEFAULT_IMAGE_CLIP_DURATION_SEC
    }
  }

  const explicitStart = toSeconds(raw.timelineStart)
  const timelineStart = raw.timelineStart === undefined ? cursor : explicitStart
  return {
    ...(raw as unknown as SequenceClip),
    id: raw.id === undefined ? `clip_${track.id}_${index + 1}` : (raw.id as string),
    assetId: raw.assetId === undefined ? '' : (raw.assetId as string),
    shotId: shotId === undefined || shotId === '' ? undefined : (shotId as string),
    track: raw.track === undefined || raw.track === track.kind || raw.track === track.id
      || typeof raw.track === 'number'
      ? track.id
      : (raw.track as string),
    sourceIn: sourceIn as number,
    sourceOut: sourceOut as number,
    timelineStart: timelineStart as number,
    duration: duration as number,
    enabled: raw.enabled === undefined ? true : (raw.enabled as boolean),
    volume: raw.volume === undefined ? 1 : (raw.volume as number),
    muted: raw.muted === undefined ? false : (raw.muted as boolean),
    ...(normalizeTransition(raw.transition ?? raw.transitionIn)
      ? { transition: normalizeTransition(raw.transition ?? raw.transitionIn) }
      : {}),
  }
}

/**
 * 补齐旧 EDL 缺失字段；显式非法值（字符串、null、负数、重复 id）原样保留，
 * 交给 validateSequence 报错，绝不通过夹取/重编号把坏数据洗成“合法”。
 */
export function normalizeSequence(
  rawInput: unknown,
  assets: SequenceAssetLike[] = [],
  shots: SequenceShotLike[] = [],
  options: { migrateLegacy?: boolean } = {},
): StudioSequence {
  if (rawInput === undefined || rawInput === null) {
    return options.migrateLegacy === false ? createSequence() : legacySequence(assets, shots)
  }
  const inheritedErrors = isRecord(rawInput) && Array.isArray(rawInput.normalizationErrors)
    ? rawInput.normalizationErrors.filter((item): item is string => typeof item === 'string')
    : []
  if (!isRecord(rawInput)) {
    return {
      ...createSequence(),
      normalizationErrors: [`sequence 必须是对象，实际为 ${Array.isArray(rawInput) ? 'array' : typeof rawInput}`],
    }
  }

  const fps = rawInput.fps === undefined ? DEFAULT_SEQUENCE_FPS : rawInput.fps
  const numericFps = asNumber(fps)
  const conversionFps = numericFps !== null && numericFps > 0 ? numericFps : DEFAULT_SEQUENCE_FPS
  const rawUnit = rawInput.timeUnit ?? rawInput.unit
  const frames = rawUnit === 'frames' || rawUnit === 'frame'
  const context: NormalizeContext = {
    assets,
    shots,
    fps: conversionFps,
    frames,
    errors: [],
  }
  if (rawUnit !== undefined && rawUnit !== 'seconds' && rawUnit !== 'second'
    && rawUnit !== 'frames' && rawUnit !== 'frame') {
    context.errors.push(`不支持的时间单位：${String(rawUnit)}`)
  }
  const tracks: SequenceTrack[] = []
  const rawTracks = rawInput.tracks
  const hasNestedTracks = Array.isArray(rawTracks)
  if (rawTracks !== undefined && !hasNestedTracks) {
    context.errors.push('sequence.tracks 必须是数组')
  }

  if (hasNestedTracks) {
    rawTracks.forEach((rawTrack, trackIndex) => {
      if (!isRecord(rawTrack)) {
        context.errors.push(`sequence.tracks[${trackIndex}] 必须是对象`)
        return
      }
      const inferredKind = inferTrackKind(rawTrack.id, rawTrack.kind)
      const kind = rawTrack.kind === undefined
        ? inferredKind
        : rawTrack.kind as SequenceTrackKind
      const id = rawTrack.id === undefined
        ? defaultTrackId(inferredKind, trackIndex)
        : (rawTrack.id as string)
      const track = createTrack(id, kind, trackIndex)
      const clips = Array.isArray(rawTrack.clips) ? rawTrack.clips : []
      if (rawTrack.clips !== undefined && !Array.isArray(rawTrack.clips)) {
        context.errors.push(`sequence.tracks[${trackIndex}].clips 必须是数组`)
      }
      let cursor = 0
      clips.forEach((rawClip, clipIndex) => {
        const clip = normalizeClip(rawClip, clipIndex, track, context, cursor)
        if (clip) {
          const numericStart = asNumber(clip.timelineStart)
          const numericDuration = asNumber(clip.duration)
          if (numericStart !== null && numericDuration !== null && numericDuration >= 0) {
            cursor = numericStart + numericDuration
          }
          track.clips.push(clip)
        }
      })
      tracks.push(track)
    })
  }

  const flatClips = rawInput.clips
  if (flatClips !== undefined) {
    if (!Array.isArray(flatClips)) {
      context.errors.push('sequence.clips 必须是数组')
    } else {
      if (!tracks.length) {
        tracks.push(createTrack('video', 'video', 0), createTrack('audio', 'audio', 1))
      }
      const cursors = new Map<string, number>()
      flatClips.forEach((rawClip, clipIndex) => {
        if (!isRecord(rawClip)) {
          context.errors.push(`clips[${clipIndex}] 必须是对象`)
          return
        }
        const rawTrackRef = rawClip.track
        let track: SequenceTrack | undefined
        if (typeof rawTrackRef === 'number' && Number.isInteger(rawTrackRef)) {
          track = tracks[rawTrackRef]
        } else {
          const ref = nonEmptyString(rawTrackRef)
          track = tracks.find(item => String(item.id) === ref)
            || tracks.find(item => item.kind === ref && tracks.filter(other => other.kind === ref).length === 1)
          if (!track && (ref === '' || ref === 'video' || ref === 'v1')) {
            track = tracks.find(item => item.kind === 'video')
          } else if (!track && (ref === 'audio' || ref === 'a1')) {
            track = tracks.find(item => item.kind === 'audio')
          }
        }
        if (!track) {
          // 保留非法 track 字符串供校验；放入首个轨道只是为了不丢 clip。
          track = tracks.find(item => item.kind === 'video') || tracks[0]
        }
        if (!track) {
          track = createTrack('video', 'video', 0)
          tracks.push(track)
        }
        const cursor = cursors.get(track.id) ?? 0
        const clip = normalizeClip(rawClip, clipIndex, track, context, cursor)
        if (clip) {
          if (!nonEmptyString(rawTrackRef)) {
            // 缺省 track 已由 normalizeClip 落到默认 video。
          } else if (!tracks.some(item => String(item.id) === nonEmptyString(rawTrackRef))
            && rawTrackRef !== track.kind
            && rawTrackRef !== track.id) {
            clip.track = rawTrackRef as string
          }
          track.clips.push(clip)
          const start = asNumber(clip.timelineStart)
          const duration = asNumber(clip.duration)
          if (start !== null && duration !== null && duration >= 0) {
            cursors.set(track.id, start + duration)
          }
        }
      })
    }
  }

  if (!hasNestedTracks && flatClips === undefined && rawTracks === undefined) {
    // 只有 fps/id/version 的空壳视为旧 EDL 缺字段：按 v1 选片派生，
    // 而不是让一个 {} 使整个历史项目无法打开或保存。
    const legacy = legacySequence(assets, shots)
    tracks.push(...legacy.tracks)
  }

  const normalized: StudioSequence = {
    ...(rawInput as unknown as StudioSequence),
    id: rawInput.id === undefined ? 'seq_main' : (rawInput.id as string),
    version: (rawInput.version ?? rawInput.schemaVersion ?? SEQUENCE_SCHEMA_VERSION) as number,
    fps: fps as number,
    timeUnit: 'seconds',
    tracks,
    ...(context.errors.length ? { normalizationErrors: context.errors } : {}),
  }
  const allErrors = [...new Set([...inheritedErrors, ...context.errors])]
  if (allErrors.length) normalized.normalizationErrors = allErrors
  else delete normalized.normalizationErrors
  return normalized
}

export function sequenceClips(sequence: StudioSequence | null | undefined): SequenceClip[] {
  if (!sequence || !Array.isArray(sequence.tracks)) return []
  return sequence.tracks.flatMap(track => (Array.isArray(track.clips) ? track.clips : []))
}

/**
 * EDL → 旧 assemble items 的只读兼容投影。相同 shot 可出现多次（EDL 允许
 * 同一片段切成多段）；旧 `/assemble` 的“同镜一次”限制由该端点自行拒绝。
 */
export function sequenceToAssemblyItems(
  sequence: StudioSequence | null | undefined,
): { shotId: string; assetId: string }[] {
  return orderedSequenceClips(sequence)
    .filter(clip => clip.enabled && clip.shotId)
    .map(clip => ({ shotId: clip.shotId as string, assetId: clip.assetId }))
}

export function orderedSequenceClips(sequence: StudioSequence | null | undefined): SequenceClip[] {
  return sequenceClips(sequence)
    .map((clip, index) => ({ clip, index }))
    .sort((a, b) => {
      const startA = asNumber(a.clip.timelineStart) ?? 0
      const startB = asNumber(b.clip.timelineStart) ?? 0
      return startA - startB || a.index - b.index
    })
    .map(item => item.clip)
}

function issue(
  issues: SequenceValidationIssue[],
  code: string,
  path: string,
  message: string,
): void {
  issues.push({ code, path, message })
}

function resolveTrack(
  sequence: StudioSequence,
  ref: unknown,
): SequenceTrack | undefined {
  const tracks = Array.isArray(sequence.tracks) ? sequence.tracks : []
  const text = nonEmptyString(ref)
  const byId = tracks.find(track => String(track.id) === text)
  if (byId) return byId
  const byKind = tracks.filter(track => track.kind === text)
  return byKind.length === 1 ? byKind[0] : undefined
}

function validateClip(
  clip: SequenceClip,
  path: string,
  parentTrack: SequenceTrack,
  sequence: StudioSequence,
  assets: SequenceAssetLike[],
  shots: SequenceShotLike[],
  issues: SequenceValidationIssue[],
): void {
  if (!nonEmptyString(clip.id)) {
    issue(issues, 'CLIP_ID_REQUIRED', `${path}.id`, 'clip id 不能为空')
  }
  const assetId = nonEmptyString(clip.assetId)
  const asset = assets.find(item => nonEmptyString(item.id) === assetId)
  if (!assetId) {
    issue(issues, 'ASSET_REQUIRED', `${path}.assetId`, 'assetId 不能为空')
  } else if (!asset) {
    issue(issues, 'ASSET_UNKNOWN', `${path}.assetId`, `未知 asset/媒体缺失：${assetId}`)
  } else if (Object.prototype.hasOwnProperty.call(asset, 'relPath')
    && typeof asset.relPath === 'string'
    && !asset.relPath.trim()) {
    issue(issues, 'MEDIA_MISSING', `${path}.assetId`, `媒体路径缺失：${assetId}`)
  }

  const resolved = resolveTrack(sequence, clip.track)
  if (!resolved) {
    issue(issues, 'TRACK_INVALID', `${path}.track`, `非法轨道：${String(clip.track)}`)
  } else if (resolved.id !== parentTrack.id) {
    issue(issues, 'TRACK_MISMATCH', `${path}.track`, `clip.track=${String(clip.track)} 与所在轨道 ${String(parentTrack.id)} 不一致`)
  } else if (asset) {
    const kind = asset.kind
    if (resolved.kind === 'video' && kind !== 'video' && kind !== 'image') {
      issue(issues, 'TRACK_ASSET_KIND', `${path}.track`, `视频轨只能引用 video/image 资产，实际为 ${String(kind)}`)
    }
    if (resolved.kind === 'audio' && kind !== 'audio') {
      issue(issues, 'TRACK_ASSET_KIND', `${path}.track`, `音频轨只能引用 audio 资产，实际为 ${String(kind)}`)
    }
  }

  const shotId = nonEmptyString(clip.shotId)
  if (shotId && !shots.some(shot => nonEmptyString(shot.id) === shotId)) {
    issue(issues, 'SHOT_UNKNOWN', `${path}.shotId`, `指向不存在的镜头：${shotId}`)
  }

  const sourceIn = asNumber(clip.sourceIn)
  const sourceOut = asNumber(clip.sourceOut)
  const timelineStart = asNumber(clip.timelineStart)
  const duration = asNumber(clip.duration)
  if (sourceIn === null || sourceIn < 0) {
    issue(issues, 'SOURCE_IN_INVALID', `${path}.sourceIn`, 'sourceIn 必须是大于等于 0 的有限数字')
  }
  if (sourceOut === null || sourceOut <= 0) {
    issue(issues, 'SOURCE_OUT_INVALID', `${path}.sourceOut`, 'sourceOut 必须是大于 0 的有限数字')
  }
  if (sourceIn !== null && sourceOut !== null && sourceOut <= sourceIn) {
    issue(issues, 'SOURCE_RANGE_INVALID', `${path}.sourceOut`, `sourceOut 必须大于 sourceIn（当前 ${String(clip.sourceIn)} → ${String(clip.sourceOut)}）`)
  }
  const mediaDuration = assetDuration(asset)
  if (mediaDuration !== null) {
    const tolerance = 1e-6
    if (sourceOut !== null && sourceOut > mediaDuration + tolerance) {
      issue(issues, 'SOURCE_OUT_OF_BOUNDS', `${path}.sourceOut`, `sourceOut=${sourceOut} 超出媒体时长 ${mediaDuration}`)
    }
    if (sourceIn !== null && sourceIn >= mediaDuration) {
      issue(issues, 'SOURCE_OUT_OF_BOUNDS', `${path}.sourceIn`, `sourceIn=${sourceIn} 超出媒体时长 ${mediaDuration}`)
    }
  }
  if (timelineStart === null || timelineStart < 0) {
    issue(issues, 'TIMELINE_START_INVALID', `${path}.timelineStart`, 'timelineStart 必须是大于等于 0 的有限数字')
  }
  if (duration === null) {
    issue(issues, 'DURATION_INVALID', `${path}.duration`, 'duration 必须是有限数字')
  } else if (duration < 0) {
    issue(issues, 'DURATION_NEGATIVE', `${path}.duration`, `duration 不能为负：${duration}`)
  } else if (duration === 0) {
    issue(issues, 'DURATION_ZERO', `${path}.duration`, 'duration 必须大于 0')
  }
  if (sourceIn !== null && sourceOut !== null && duration !== null && duration >= 0) {
    const expected = sourceOut - sourceIn
    if (Math.abs(expected - duration) > 1e-5) {
      issue(issues, 'DURATION_MISMATCH', `${path}.duration`, `duration=${duration} 与 sourceOut-sourceIn=${expected} 不一致（当前不支持变速）`)
    }
  }
  if (typeof clip.enabled !== 'boolean') {
    issue(issues, 'ENABLED_INVALID', `${path}.enabled`, 'enabled 必须是布尔值')
  }
  if (typeof clip.muted !== 'boolean') {
    issue(issues, 'MUTED_INVALID', `${path}.muted`, 'muted 必须是布尔值')
  }
  const volume = asNumber(clip.volume)
  if (volume === null || volume < 0 || volume > 1) {
    issue(issues, 'VOLUME_INVALID', `${path}.volume`, 'volume 必须是 0..1 的有限数字')
  }
  if (clip.transition !== undefined && clip.transition !== null) {
    const transition = clip.transition as unknown
    const type = isRecord(transition) ? transition.type : transition
    if (typeof type !== 'string' || !SEQUENCE_TRANSITION_TYPES.includes(type as SequenceTransitionType)) {
      issue(issues, 'TRANSITION_INVALID', `${path}.transition`, `不支持的转场类型：${String(type)}`)
    }
    const transitionDuration = isRecord(transition) ? asNumber(transition.duration) : null
    if (isRecord(transition) && transition.duration !== undefined
      && (transitionDuration === null || transitionDuration < 0)) {
      issue(issues, 'TRANSITION_INVALID', `${path}.transition.duration`, '转场时长必须是大于等于 0 的有限数字')
    }
  }
}

/**
 * 校验 canonical/原始 sequence。第一个参数也可以是带 sequence/assets/shots 的项目，
 * 方便 store 与固定夹具直接调用。返回全部字段级问题，不抛异常。
 */
export function validateSequence(
  sequenceOrProject: unknown,
  assetsArgument: SequenceAssetLike[] = [],
  shotsArgument: SequenceShotLike[] = [],
): SequenceValidationIssue[] {
  const projectLike = isRecord(sequenceOrProject)
    && Array.isArray(sequenceOrProject.assets)
    && Array.isArray(sequenceOrProject.shots)
    ? sequenceOrProject
    : null
  const rawSequence = projectLike
    ? (projectLike.sequence === undefined ? projectLike.edl : projectLike.sequence)
    : sequenceOrProject
  const assets = projectLike && Array.isArray(projectLike.assets)
    ? projectLike.assets as SequenceAssetLike[]
    : assetsArgument
  const shots = projectLike && Array.isArray(projectLike.shots)
    ? projectLike.shots as SequenceShotLike[]
    : shotsArgument
  const sequence = normalizeSequence(rawSequence, assets, shots, {
    migrateLegacy: rawSequence === undefined || rawSequence === null,
  })
  const issues: SequenceValidationIssue[] = []
  for (const error of sequence.normalizationErrors || []) {
    issue(issues, 'NORMALIZATION_INVALID', 'sequence', error)
  }
  if (!nonEmptyString(sequence.id)) {
    issue(issues, 'SEQUENCE_ID_REQUIRED', 'sequence.id', 'sequence id 不能为空')
  }
  if (!Number.isInteger(sequence.version) || sequence.version < 1) {
    issue(issues, 'SEQUENCE_VERSION_INVALID', 'sequence.version', 'sequence version 必须是正整数')
  }
  const fps = asNumber(sequence.fps)
  if (fps === null || fps <= 0 || fps > 120) {
    issue(issues, 'FPS_INVALID', 'sequence.fps', 'fps 必须是 (0, 120] 内的有限数字')
  }
  if (!Array.isArray(sequence.tracks)) {
    issue(issues, 'TRACKS_INVALID', 'sequence.tracks', 'tracks 必须是数组')
    return issues
  }

  const trackIds = new Set<string>()
  const clipIds = new Set<string>()
  sequence.tracks.forEach((track, trackIndex) => {
    const trackPath = `sequence.tracks[${trackIndex}]`
    const trackId = nonEmptyString(track?.id)
    if (!trackId) {
      issue(issues, 'TRACK_ID_REQUIRED', `${trackPath}.id`, '轨道 id 不能为空')
    } else if (trackIds.has(trackId)) {
      issue(issues, 'TRACK_DUPLICATE', `${trackPath}.id`, `轨道 id 重复：${trackId}`)
    } else {
      trackIds.add(trackId)
    }
    if (track?.kind !== 'video' && track?.kind !== 'audio') {
      issue(issues, 'TRACK_KIND_INVALID', `${trackPath}.kind`, `轨道类型只能是 video/audio：${String(track?.kind)}`)
    }
    if (!Array.isArray(track?.clips)) {
      issue(issues, 'TRACK_CLIPS_INVALID', `${trackPath}.clips`, 'track.clips 必须是数组')
      return
    }
    const intervals: { start: number; end: number; clipId: string; path: string }[] = []
    track.clips.forEach((clip, clipIndex) => {
      const path = `${trackPath}.clips[${clipIndex}]`
      if (!isRecord(clip)) {
        issue(issues, 'CLIP_INVALID', path, 'clip 必须是对象')
        return
      }
      if (nonEmptyString(clip.id)) {
        if (clipIds.has(clip.id)) {
          issue(issues, 'CLIP_ID_DUPLICATE', `${path}.id`, `clip id 重复：${String(clip.id)}`)
        } else {
          clipIds.add(clip.id)
        }
      }
      validateClip(clip, path, track, sequence, assets, shots, issues)
      if (clip.enabled === false) return
      const start = asNumber(clip.timelineStart)
      const duration = asNumber(clip.duration)
      if (start !== null && duration !== null && duration > 0) {
        intervals.push({
          start,
          end: start + duration,
          clipId: String(clip.id || `#${clipIndex}`),
          path,
        })
      }
    })
    intervals.sort((a, b) => a.start - b.start || a.end - b.end)
    let active: typeof intervals = []
    for (const current of intervals) {
      active = active.filter(previous => previous.end > current.start + 1e-6)
      if (active.length) {
        const previous = active.reduce((longest, item) => item.end > longest.end ? item : longest)
        issue(
          issues,
          'CLIP_OVERLAP',
          `${current.path}.timelineStart`,
          `轨道 ${trackId || String(trackIndex)} 上 ${current.clipId} 与 ${previous.clipId} 重叠`,
        )
      }
      active.push(current)
    }
  })
  return issues
}

export function assertValidSequence(
  sequenceOrProject: unknown,
  assets: SequenceAssetLike[] = [],
  shots: SequenceShotLike[] = [],
): StudioSequence {
  const issues = validateSequence(sequenceOrProject, assets, shots)
  if (issues.length) throw new SequenceValidationError(issues)
  const projectLike = isRecord(sequenceOrProject)
    && Array.isArray(sequenceOrProject.assets)
    && Array.isArray(sequenceOrProject.shots)
  const raw = projectLike
    ? (sequenceOrProject.sequence ?? sequenceOrProject.edl)
    : sequenceOrProject
  const effectiveAssets = projectLike && Array.isArray(sequenceOrProject.assets)
    ? sequenceOrProject.assets as SequenceAssetLike[]
    : assets
  const effectiveShots = projectLike && Array.isArray(sequenceOrProject.shots)
    ? sequenceOrProject.shots as SequenceShotLike[]
    : shots
  return normalizeSequence(raw, effectiveAssets, effectiveShots)
}

/** 旧 selectedClipAssetId → EDL 的一次性显式入口；不改写候选或 lineage。 */
export function sequenceFromLegacyProject(project: {
  assets?: SequenceAssetLike[]
  shots?: SequenceShotLike[]
}): StudioSequence {
  return legacySequence(project.assets || [], project.shots || [])
}
