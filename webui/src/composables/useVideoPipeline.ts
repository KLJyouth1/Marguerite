/**
 * useVideoPipeline.ts — Marguerite 视频管线：调性 → 分镜 → 生成。
 *
 * 设计见 `docs/design/video-pipeline-design-2026-11-30.md`。
 *
 * 一句话：调性先定、分镜先确认、再生成。抽卡的根源是“没有确认就生成”。
 *
 * 三段式向导（VideoCanvas 新建 / 重做项目时走一遍）：
 * 1. 定调性：只出文字，不出画面。Agent 输出 3 个调性方向（文字说明），
 *    用户选定一个后才进第二段；选定结果写入项目简报（可导出进 AGENTS.md）。
 * 2. 定分镜：逐镜头写清时长、画面、对应卖点、声音；用户逐镜头确认 /
 *    改一处，确认后才进第三段。
 * 3. 生成与多版本对比：按确认过的分镜生成；每次修改保留原版，新版并排对比。
 *
 * 诚实边界：
 * - 本模块是**工作流状态机**，不生成任何视频。`packs.execute` RPC 在
 *   core 未实现，真实生成一次没跑过；生成段状态恒为 `not-wired`，
 *   `requestGenerate()` 直接返回未接线原因，不调任何后端、不写任何
 *   provider 的名字进代码。
 * - 接单模板四项（拍什么 / 给谁看 / 用在哪里 / 哪些内容必须保留）缺
 *   一项不让进生成；后续生成不得违背“必须保留”项。
 * - 音效只记在分镜表里（混音预设 −14 LUFS / −1 dBTP 真峰值，两行音效法），
 *   不事后补；本模块不产出任何音频。
 *
 * 纯逻辑层，不依赖 Tauri、不发网络请求，可无组件单测。
 */
import { computed, ref } from 'vue'
import type { ComputedRef, Ref } from 'vue'

/** 接单模板：新建项目必填四项，缺一项不让进生成。 */
export interface VideoIntake {
  /** 拍什么 */
  subject: string
  /** 给谁看 */
  audience: string
  /** 用在哪里 */
  placement: string
  /** 哪些内容必须保留 */
  mustKeep: string[]
}

export function isIntakeComplete(intake: VideoIntake): boolean {
  return (
    intake.subject.trim() !== '' &&
    intake.audience.trim() !== '' &&
    intake.placement.trim() !== '' &&
    intake.mustKeep.length > 0 &&
    intake.mustKeep.every((item) => item.trim() !== '')
  )
}

export function missingIntakeFields(intake: VideoIntake): string[] {
  const missing: string[] = []
  if (intake.subject.trim() === '') missing.push('拍什么')
  if (intake.audience.trim() === '') missing.push('给谁看')
  if (intake.placement.trim() === '') missing.push('用在哪里')
  if (intake.mustKeep.length === 0 || intake.mustKeep.some((item) => item.trim() === '')) {
    missing.push('哪些内容必须保留')
  }
  return missing
}

/** 调性方向：只写文字说明，不出画面。方向名按产品现想，不抄例子。 */
export interface ToneDirection {
  id: string
  name: string
  description: string
}

/** 分镜表的一镜：时长、画面、对应卖点、声音。 */
export interface StoryboardShot {
  id: string
  /** 时长（秒），须 > 0。 */
  durationSec: number
  frame: string
  sellingPoint: string
  sound: string
  confirmed: boolean
}

export type VideoPipelinePhase = 'intake' | 'tone' | 'storyboard' | 'generate'

/** 剪辑工程：同一项目多个版本，共享素材，分别调整节奏与剪辑。 */
export interface VideoCut {
  id: string
  name: string
  /** 横版 / 竖版 / 短版等。 */
  format: string
}

export const VIDEO_CUTS: readonly VideoCut[] = [
  { id: 'full', name: '完整版', format: '横版' },
  { id: 'short-15', name: '15 秒短版', format: '竖版' },
  { id: 'horizontal', name: '横版', format: '横版' },
  { id: 'vertical', name: '竖版', format: '竖版' },
]

/** 音效混音预设（第 3 轮结论，写进分镜表，不事后补）。 */
export const VIDEO_MIX_PRESET = '混音预设：四轨，−14 LUFS / −1 dBTP 真峰值'

export interface VideoVersion {
  id: string
  label: string
  /** 该版基于哪一版改的；首版为 null。修改只改明确点，不整条重做。 */
  basedOn: string | null
  createdAt: string
}

export interface UseVideoPipeline {
  phase: Ref<VideoPipelinePhase>
  intake: Ref<VideoIntake>
  tones: Ref<ToneDirection[]>
  selectedToneId: Ref<string | null>
  shots: Ref<StoryboardShot[]>
  cutId: Ref<string>
  versions: Ref<VideoVersion[]>
  /** 生成段永远未接线：见诚实边界。 */
  generateState: ComputedRef<'not-wired'>
  canEnterTone: ComputedRef<boolean>
  canEnterStoryboard: ComputedRef<boolean>
  canEnterGenerate: ComputedRef<boolean>
  totalDurationSec: ComputedRef<number>
  setIntake: (intake: VideoIntake) => boolean
  proposeTones: (tones: ToneDirection[]) => boolean
  selectTone: (toneId: string) => boolean
  addShot: (shot: Omit<StoryboardShot, 'id' | 'confirmed'>) => StoryboardShot | null
  confirmShot: (shotId: string) => boolean
  editShot: (shotId: string, patch: Partial<Omit<StoryboardShot, 'id' | 'confirmed'>>) => boolean
  selectCut: (cutId: string) => boolean
  /** 请求生成：未接线，永远返回失败原因，不调后端。 */
  requestGenerate: () => { ok: false; reason: string }
  /** 新版：保留原版，基于指定版建新版（并排对比用）。 */
  createVersion: (label: string, basedOn: string | null) => VideoVersion | null
  /** 导出项目简报文本：调性 + 接单四项 + 分镜表，宿主写入项目 AGENTS.md。 */
  exportBrief: () => string
}

let shotSeq = 0
let versionSeq = 0

export function useVideoPipeline(initial?: Partial<VideoIntake>): UseVideoPipeline {
  const phase = ref<VideoPipelinePhase>('intake')
  const intake = ref<VideoIntake>({
    subject: initial?.subject ?? '',
    audience: initial?.audience ?? '',
    placement: initial?.placement ?? '',
    mustKeep: initial?.mustKeep ?? [],
  })
  const tones = ref<ToneDirection[]>([])
  const selectedToneId = ref<string | null>(null)
  const shots = ref<StoryboardShot[]>([])
  const cutId = ref<string>('full')
  const versions = ref<VideoVersion[]>([])

  const generateState = computed<'not-wired'>(() => 'not-wired')
  const canEnterTone = computed(() => isIntakeComplete(intake.value))
  const canEnterStoryboard = computed(
    () => canEnterTone.value && tones.value.length === 3 && selectedToneId.value !== null,
  )
  const canEnterGenerate = computed(
    () =>
      canEnterStoryboard.value &&
      shots.value.length > 0 &&
      shots.value.every((s) => s.confirmed),
  )
  const totalDurationSec = computed(() =>
    shots.value.reduce((sum, s) => sum + s.durationSec, 0),
  )

  function setIntake(next: VideoIntake): boolean {
    intake.value = {
      subject: next.subject,
      audience: next.audience,
      placement: next.placement,
      mustKeep: [...next.mustKeep],
    }
    if (isIntakeComplete(intake.value)) phase.value = 'tone'
    return isIntakeComplete(intake.value)
  }

  function proposeTones(next: ToneDirection[]): boolean {
    // 恰好 3 个调性方向（设计稿 §2 第一段），且 id 不重复。
    if (next.length !== 3) return false
    const ids = new Set(next.map((t) => t.id))
    if (ids.size !== 3) return false
    if (next.some((t) => t.name.trim() === '' || t.description.trim() === '')) return false
    tones.value = next.map((t) => ({ ...t }))
    selectedToneId.value = null
    return true
  }

  function selectTone(toneId: string): boolean {
    if (!tones.value.some((t) => t.id === toneId)) return false
    selectedToneId.value = toneId
    phase.value = 'storyboard'
    return true
  }

  function addShot(shot: Omit<StoryboardShot, 'id' | 'confirmed'>): StoryboardShot | null {
    if (shot.durationSec <= 0) return null
    if (shot.frame.trim() === '' || shot.sellingPoint.trim() === '') return null
    const created: StoryboardShot = {
      id: `shot-${Date.now()}-${(shotSeq += 1)}`,
      durationSec: shot.durationSec,
      frame: shot.frame,
      sellingPoint: shot.sellingPoint,
      sound: shot.sound,
      confirmed: false,
    }
    shots.value = [...shots.value, created]
    return created
  }

  function confirmShot(shotId: string): boolean {
    const found = shots.value.find((s) => s.id === shotId)
    if (!found) return false
    shots.value = shots.value.map((s) => (s.id === shotId ? { ...s, confirmed: true } : s))
    if (shots.value.every((s) => s.confirmed)) phase.value = 'generate'
    return true
  }

  function editShot(
    shotId: string,
    patch: Partial<Omit<StoryboardShot, 'id' | 'confirmed'>>,
  ): boolean {
    const found = shots.value.find((s) => s.id === shotId)
    if (!found) return false
    if (patch.durationSec !== undefined && patch.durationSec <= 0) return false
    // 改一处即回到未确认：改过的镜头必须重新确认才进生成。
    shots.value = shots.value.map((s) =>
      s.id === shotId ? { ...s, ...patch, confirmed: false } : s,
    )
    phase.value = 'storyboard'
    return true
  }

  function selectCut(nextCutId: string): boolean {
    if (!VIDEO_CUTS.some((c) => c.id === nextCutId)) return false
    cutId.value = nextCutId
    return true
  }

  function requestGenerate(): { ok: false; reason: string } {
    return {
      ok: false,
      reason:
        '视频生成未接线：packs.execute RPC 在 core 未实现，真实生成一次没跑过。分镜已确认，可等生成接线后再提交。',
    }
  }

  function createVersion(label: string, basedOn: string | null): VideoVersion | null {
    if (label.trim() === '') return null
    if (basedOn !== null && !versions.value.some((v) => v.id === basedOn)) return null
    const created: VideoVersion = {
      id: `ver-${Date.now()}-${(versionSeq += 1)}`,
      label,
      basedOn,
      createdAt: new Date().toISOString(),
    }
    versions.value = [...versions.value, created]
    return created
  }

  function exportBrief(): string {
    const tone = tones.value.find((t) => t.id === selectedToneId.value)
    const lines = [
      '# 视频项目简报（调性 → 分镜）',
      '',
      `拍什么：${intake.value.subject || '（未填）'}`,
      `给谁看：${intake.value.audience || '（未填）'}`,
      `用在哪里：${intake.value.placement || '（未填）'}`,
      `必须保留：${intake.value.mustKeep.length ? intake.value.mustKeep.join('、') : '（未填）'}`,
      '',
      `调性：${tone ? `${tone.name}——${tone.description}` : '（未选定）'}`,
      '',
      '## 分镜表',
      VIDEO_MIX_PRESET,
    ]
    if (!shots.value.length) {
      lines.push('（暂无分镜）')
    }
    shots.value.forEach((s, i) => {
      lines.push(
        `${i + 1}. ${s.durationSec} 秒｜画面：${s.frame}｜卖点：${s.sellingPoint}｜声音：${s.sound || '（未填）'}｜${s.confirmed ? '已确认' : '待确认'}`,
      )
    })
    return lines.join('\n')
  }

  return {
    phase,
    intake,
    tones,
    selectedToneId,
    shots,
    cutId,
    versions,
    generateState,
    canEnterTone,
    canEnterStoryboard,
    canEnterGenerate,
    totalDurationSec,
    setIntake,
    proposeTones,
    selectTone,
    addShot,
    confirmShot,
    editShot,
    selectCut,
    requestGenerate,
    createVersion,
    exportBrief,
  }
}
