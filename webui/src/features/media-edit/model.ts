/**
 * 对话式剪辑的纯数据模型（只做投影，不造状态）。
 *
 * 数据源是后端 `media.edit.state` 返回的项目文件：计划、分段、版本、渲染耗时、
 * 产物 SHA 全部由真实 ffmpeg 跑出来。这里不推断「大概剪成了什么样」。
 */

export interface MediaEditCanvas {
  width: number
  height: number
}

export interface MediaEditShotAnalysis {
  state: 'detected' | 'unavailable' | string
  cutsS: number[]
  shotCount: number
  method: string
  note: string
}

export interface MediaEditSpeech {
  state: 'detected' | 'undetected' | 'absent' | 'unavailable' | string
  method: string
  reason: string
}

export interface MediaEditMaterial {
  path: string
  name: string
  durationS: number
  width: number
  height: number
  fps: number | null
  videoCodec: string
  hasAudio: boolean
  audioStreams: number
  audioCodec: string | null
  shots: MediaEditShotAnalysis
  speech: MediaEditSpeech
}

export interface MediaEditPlanSegment {
  id: string
  order: number
  materialIndex: number
  source: string
  sourceInS: number
  sourceOutS: number
  durationS: number
  speed: number
  volume: number
  timelineStartS: number
  timelineEndS: number
  rationale: string
}

export interface MediaEditOverlay {
  mode: 'none' | 'srt' | 'user' | string
  path: string | null
  volume: number | null
  looped: boolean | null
  note: string
}

export interface MediaEditDegradation {
  capability: string
  state: string
  reason: string
}

export interface MediaEditPlan {
  planId: string
  intent: string
  targetDurationS: number
  actualDurationS: number
  canvas: MediaEditCanvas
  fps: number
  crf: number
  segments: MediaEditPlanSegment[]
  subtitles: MediaEditOverlay
  music: MediaEditOverlay
  originalAudio: 'keep' | 'mute' | string
  degradations: MediaEditDegradation[]
  notes: string[]
  createdAt: string
}

export interface MediaEditOutput {
  path: string
  bytes: number
  durationS: number | null
  sha256: string
  present?: boolean
}

export interface MediaEditSegmentRender {
  id: string
  specHash: string
  file: string
  sha256: string
  durationS: number
  renderedMs: number
  reused: boolean
}

export interface MediaEditSegmentTiming {
  id: string
  ms: number
  reused: boolean
}

export interface MediaEditFullControl {
  segmentRenderMs: MediaEditSegmentTiming[]
  concatMs: number
  totalMs: number
}

export interface MediaEditRenderStats {
  mode: 'full' | 'segment' | 'reuse' | string
  segmentRenderMs: MediaEditSegmentTiming[]
  concatMs: number
  musicBedMs: number
  totalMs: number
  fullControlMs: number | null
  fullControlDetail: MediaEditFullControl | null
  fullControlError: string | null
  savedMs: number | null
  savedRatio: number | null
}

export interface MediaEditVersion {
  version: number
  createdAt: string
  parentVersion: number | null
  action: 'initial' | 'revise' | 'rollback' | string
  instruction: string
  plan: MediaEditPlan
  segments: MediaEditSegmentRender[]
  output: MediaEditOutput
  render: MediaEditRenderStats
  changedSegments: string[]
  reusedSegments: string[]
}

export interface MediaEditProject {
  schemaVersion: number
  projectId: string
  sessionKey: string
  workspace: string
  createdAt: string
  updatedAt: string
  intent: string
  materials: MediaEditMaterial[]
  plan: MediaEditPlan
  currentVersion: number
  versions: MediaEditVersion[]
  draft: boolean
}

export interface MediaEditCapability {
  available: boolean
  reason?: string
  method?: string
  input?: string
}

export interface MediaEditCapabilities {
  speechDetection?: MediaEditCapability
  autoMusicMatch?: MediaEditCapability
  shotDetection?: MediaEditCapability
  subtitleBurn?: MediaEditCapability
  segmentRerender?: MediaEditCapability
}

export interface MediaEditStateResponse {
  ok?: boolean
  project?: MediaEditProject | null
  capabilities?: MediaEditCapabilities
  error?: string
  code?: string
}

export interface MediaEditRollbackResponse {
  ok?: boolean
  project?: MediaEditProject
  error?: string
  code?: string
}

export interface TimelineCell {
  segment: MediaEditPlanSegment
  /** 该段在时间线里的宽度百分比（按真实时长占比） */
  widthPct: number
}

export function buildTimeline(plan: MediaEditPlan | null | undefined): TimelineCell[] {
  if (!plan || plan.segments.length === 0) return []
  const total = plan.segments.reduce((sum, seg) => sum + Math.max(0, seg.durationS), 0)
  if (total <= 0) return []
  return plan.segments.map(segment => ({
    segment,
    widthPct: Math.max(0.5, (Math.max(0, segment.durationS) / total) * 100),
  }))
}

export function formatSeconds(value: number | null | undefined): string {
  if (value === null || value === undefined) return '—'
  const seconds = Number(value)
  if (!Number.isFinite(seconds) || seconds < 0) return '—'
  const whole = Math.floor(seconds)
  const millis = Math.round((seconds - whole) * 1000)
  const m = Math.floor(whole / 60)
  const s = whole % 60
  const base = `${m}:${String(s).padStart(2, '0')}`
  return millis > 0 ? `${base}.${String(millis).padStart(3, '0')}` : base
}

export function formatDuration(value: number | null | undefined): string {
  if (value === null || value === undefined) return '—'
  const seconds = Number(value)
  if (!Number.isFinite(seconds) || seconds < 0) return '—'
  if (seconds < 60) return `${seconds.toFixed(1)}s`
  const m = Math.floor(seconds / 60)
  const s = Math.round(seconds - m * 60)
  return `${m}m${String(s).padStart(2, '0')}s`
}

export function formatBytes(value: number | null | undefined): string {
  if (value === null || value === undefined) return '—'
  const bytes = Number(value)
  if (!Number.isFinite(bytes) || bytes < 0) return '—'
  if (bytes < 1024) return `${Math.round(bytes)} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
}

export function formatMs(value: number | null | undefined): string {
  if (value === null || value === undefined) return '—'
  const ms = Number(value)
  if (!Number.isFinite(ms) || ms < 0) return '—'
  return ms < 1000 ? `${Math.round(ms)}ms` : `${(ms / 1000).toFixed(2)}s`
}

export function formatPercent(value: number | null | undefined): string {
  if (value === null || value === undefined) return '—'
  const ratio = Number(value)
  if (!Number.isFinite(ratio)) return '—'
  return `${(ratio * 100).toFixed(1)}%`
}

export function shortSha(value: string | null | undefined): string {
  const raw = String(value || '').trim()
  return raw ? raw.slice(0, 10) : '—'
}

export function materialLabel(index: number): string {
  return `M${index + 1}`
}

export function versionActionKey(action: string): string {
  if (action === 'initial') return 'chat.mediaEdit.actionInitial'
  if (action === 'revise') return 'chat.mediaEdit.actionRevise'
  if (action === 'rollback') return 'chat.mediaEdit.actionRollback'
  return 'chat.mediaEdit.actionUnknown'
}

export function findArtifactByPath<T extends { path?: string }>(
  artifacts: T[] | undefined,
  path: string | null | undefined,
): T | null {
  const target = String(path || '').trim()
  if (!target) return null
  const normalized = target.replace(/\\/g, '/').toLowerCase()
  for (const artifact of artifacts ?? []) {
    const candidate = String(artifact.path || '').trim().replace(/\\/g, '/').toLowerCase()
    if (candidate && candidate === normalized) return artifact
  }
  return null
}

/** 引用模板：把段的时间范围写进输入框，用户再补一句怎么改。 */
export function segmentReferenceText(segment: MediaEditPlanSegment, ordinal: number): string {
  return `第 ${ordinal} 段（${formatSeconds(segment.timelineStartS)}–${formatSeconds(segment.timelineEndS)}，${segment.id}）需要改：`
}

/** 把用户在同一段上的常见意图落成可执行补丁（只用于快捷按钮，不替代对话）。 */
export function quickPatchFor(segment: MediaEditPlanSegment, kind: 'shorter' | 'slower' | 'swap'): string {
  if (kind === 'shorter') {
    const next = Math.max(0.5, Math.min(segment.durationS, segment.durationS - 1))
    return `把 ${segment.id} 缩短到 ${next.toFixed(1)} 秒`
  }
  if (kind === 'slower') {
    return `把 ${segment.id} 放慢到 0.8×`
  }
  return `把 ${segment.id} 换成下一份素材的同长度镜头`
}
