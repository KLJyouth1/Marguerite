/**
 * 制片台数据模型与英文提示词编译器（纯函数，无副作用）。
 *
 * 为什么编译在前端：虚拟场务面板要**边拖边看**提示词的实时变化，
 * 往返后端做编译会有 200ms 以上的延迟，拖滑块像卡住。
 * 服务端只做存储与校验（`pyengine/src/opensquilla/gateway/studio.py`），
 * 不重复实现一套编译器 —— 单一实现，避免两边规则漂移。
 */

import {
  createSequence,
  normalizeSequence,
  type StudioSequence,
} from './edl'

export * from './edl'

/**
 * v2 新增 `sequence`（EDL）；v1 的 shots/selectedClipAssetId 仍保留并可无损读入。
 * 未知字段继续随项目 JSON 原样保留，避免 normalize 抹掉后端/其他任务的扩展。
 */
export const SCHEMA_VERSION = 2

/** 时长/帧率/快门角的取值范围（STAGE_RANGES 用）。 */
const DURATION_SEC_MIN = 1
const DURATION_SEC_MAX = 30
const FPS_MIN = 1
const FPS_MAX = 60
const SHUTTER_DEG_MIN = 45
const SHUTTER_DEG_MAX = 360
/** 默认舞台参数：机位高度（米）与快门角（度）。 */
const DEFAULT_CAMERA_HEIGHT_M = 1.5
const DEFAULT_SHUTTER_DEG = 180
/** 新建镜头的默认时长（秒）。 */
const DEFAULT_SHOT_DURATION_SEC = 5
/** 上游平台默认出片时长（秒）：stage 默认时长取它；超过它上游可能截短，需警告。 */
const PLATFORM_DEFAULT_DURATION_SEC = 10
/** 生成任务的初始尝试次数。 */
const INITIAL_JOB_ATTEMPTS = 0

export type CameraMove = 'static' | 'push_in' | 'pull_out' | 'pan' | 'tilt' | 'orbit' | 'handheld'
export type Dof = 'deep' | 'medium' | 'shallow'
export type Facing = 'away' | 'three_quarter' | 'toward'
export type FocusTarget = 'eyes' | 'hands' | 'background' | 'object'
export type KeyHardness = 'soft' | 'medium' | 'hard'
export type BlockingPosition = 'left_third' | 'center' | 'right_third'

export interface BlockingItem {
  actor: string
  position: BlockingPosition
  facing: Facing
  distanceM: number
  action?: string
}

/** 虚拟场务：全部是**结构化数值/枚举**，不允许塞自然语言句子。 */
export interface StageParams {
  cameraHeightM: number
  cameraDistanceM: number
  cameraPitchDeg: number
  cameraYawDeg: number
  cameraMove: CameraMove
  moveIntensity: number
  focalLengthMm: number
  apertureF: number
  dof: Dof
  focusTarget: FocusTarget
  keyAzimuthDeg: number
  keyElevationDeg: number
  keyHardness: KeyHardness
  keyColorK: number
  fillStops: number
  practicalLights: string[]
  atmosphere: string
  blocking: BlockingItem[]
  aspectRatio: '16:9'
  fps: number
  durationSec: number
  shutterDeg: number
  colorGrade: string
  negative: string
}

export interface PromptVersion {
  id: string
  version: number
  text: string
  lang: string
  params: StageParams
  note?: string
  compiledAt: string
}

export type ShotStatus = 'draft' | 'prompted' | 'generating' | 'generated' | 'failed'

export interface SpecRef {
  specId?: string
  specVersion?: string
  shotId?: string
  segment?: string
  lockId?: string
  bibleHash?: string
  timecode?: { in_s?: number; out_s?: number; duration_s?: number }
}

export interface StoryboardRow {
  index?: number
  shot_id?: string
  duration_s?: number
  shot_size?: string
  angle?: string
  lens_mm_ff?: number
  camera_move?: string
  subject?: string
  background?: string
  gaze?: string
  emotion?: string
  prompt_short?: string
  thumb_required?: boolean
}

export interface CapabilityClause {
  id: string
  text: string
  capability: string
}

export interface CapabilityRow {
  requirement: string
  capability: string
  why: string
  generation_handling: string
  post_fix: string
}

export interface SpecEnvelope {
  specId?: string
  specVersion?: string
  createdAt?: string
  status?: string
  path?: string
  sha256?: string
  importedAt?: string
  contract?: Record<string, unknown>
  runtimeEnvelope?: Record<string, unknown>
  capabilityMatrix?: CapabilityRow[]
  capabilityVocabulary?: Record<string, string>
  negativeConstraints?: string[]
  identityPolicy?: Record<string, unknown>
  bible?: { project_id?: string; bible_hash?: string; characters?: unknown[] }
  deliveryPrompt?: { mode?: string; note?: string; text?: string }
  floorProjection?: Record<string, unknown>
  panelAdapters?: Record<string, unknown>
  acceptancePlan?: {
    tool?: string
    command?: string
    rule?: string
    hard_checks?: Record<string, unknown>[]
    segment_checks?: Record<string, unknown>[]
  }
  postFixPlan?: Record<string, unknown>[]
  provenance?: Record<string, string>
  reviewKit?: { declared?: string; resolved?: string; found?: boolean; command?: string }
}

export type ContinuityStatus = 'legacy' | 'declared'
export type TransitionType = 'cut' | 'match_cut' | 'dissolve' | 'fade' | 'wipe' | 'none'
export type FirstFrameMode = 'none' | 'explicit' | 'previous_last'

export interface TransitionIn {
  type: TransitionType
  fromShotId?: string
  note?: string
}

/** 四轨声音计划；没有的轨显式写 none。 */
export interface AudioPlan {
  ambience?: string | string[] | Record<string, unknown>
  dialogue?: string | string[] | Record<string, unknown>
  music?: string | string[] | Record<string, unknown>
  sfx?: string | string[] | Record<string, unknown>
}

export type AudioTrack = 'ambience' | 'dialogue' | 'music' | 'sfx'

/** 独立音轨：计划可先落，ready 必须绑定真实音频资产（role=audio）。 */
export interface AudioStem {
  id: string
  track: AudioTrack
  status: 'planned' | 'ready'
  assetId?: string
  note?: string
}

export interface ContinuityCharacter {
  id: string
  name?: string
  identityAnchors?: string[]
  wardrobe?: string
  referenceAssetIds?: string[]
}

export interface PropState {
  shotId: string
  state: string
}

export interface PropCustody {
  shotId: string
  holder: string
}

export interface ContinuityProp {
  id: string
  name?: string
  referenceAssetIds?: string[]
  states?: PropState[]
  custody?: PropCustody[]
}

export interface ContinuityLocation {
  id: string
  name?: string
  referenceAssetIds?: string[]
}

export interface ContinuityBlock {
  version?: number
  characters?: ContinuityCharacter[]
  props?: ContinuityProp[]
  locations?: ContinuityLocation[]
}

export type QualityStatus = 'unchecked' | 'pass' | 'fail'

export interface QualityCheck {
  status: QualityStatus
  note?: string
}

export interface ShotQuality {
  checks: Record<string, QualityCheck>
  note?: string
  updatedAt?: string
}

export interface QualityCheckDef {
  id: string
  /** i18n key under studio.quality.checks */
  labelKey: string
  /** 直接写进 negative prompt 的英文约束。 */
  negative: string
}

export const QUALITY_CHECKS: QualityCheckDef[] = [
  {
    id: 'identity',
    labelKey: 'identity',
    negative: 'consistent face identity from the reference, no face morphing, no age shift',
  },
  {
    id: 'mole',
    labelKey: 'mole',
    negative: 'moles and beauty marks only at the anchored positions, natural scale, no extra, enlarged or duplicated marks',
  },
  {
    id: 'hands',
    labelKey: 'hands',
    negative: 'two hands per person, five fingers each, no extra hands, no detached fingers, no fused limbs',
  },
  {
    id: 'props',
    labelKey: 'props',
    negative: 'exactly one scripted envelope or letter; one wax seal only when the script calls for it; no duplicates or extra loose paper',
  },
  {
    id: 'physics',
    labelKey: 'physics',
    negative: 'umbrellas gripped by a visible hand, one continuous shaft, never floating; rain and fabric obey gravity',
  },
  {
    id: 'continuity',
    labelKey: 'continuity',
    negative: 'wardrobe, hair, props and location match the previous shot; no sudden costume changes',
  },
]

/**
 * 镜头级重试预算（工单 #38 前端面 / 审计缺口 §4·§10）。
 *
 * 上限是导演对本镜「最多抽几次 / 出几条候选 / 花多少钱」的意图声明，随整份
 * 项目 JSON 往返落库。后端 `budget_of/evaluate_retry` 会消费这些键；实际能否
 * 重试以 `/budget` gate 和 retry 端点的 409 为准，本地提示不是第二道拦截。
 */
export interface ShotBudget {
  /** 本镜允许的最大生成尝试数（含重试）。 */
  maxAttempts?: number
  /** 本镜允许保留的最大候选成片数。 */
  maxCandidates?: number
  /** 本镜允许的最大成本（美元）；无成本台账时不可判定。 */
  maxCostUsd?: number
}

export interface Shot {
  id: string
  sceneId: string
  index: number
  title: string
  durationSec: number
  /** 镜头内容，原样进提示词；非英文会被标记（不偷偷机翻）。 */
  action: string
  dialogue: string
  audioNote: string
  /** 本镜所在地点；必须指向项目 continuity.locations 的 id。 */
  locationId?: string
  /** 进入本镜的转场；match_cut 才允许沿用上一镜末帧。 */
  transitionIn?: TransitionIn
  /** 首帧来源策略：none / explicit / previous_last。 */
  firstFrameMode?: FirstFrameMode
  /** 本镜出现的人物 id（指向 continuity.characters）。 */
  characters?: string[]
  /** 本镜出现的道具 id（指向 continuity.props）。 */
  props?: string[]
  /** 四轨声音计划；没有的轨显式写 none。 */
  audioPlan?: AudioPlan
  /** 本镜的独立音轨；非 none 的声音计划至少有一条。 */
  audioStems?: AudioStem[]
  /** 创作要求（人看的）：本镜必须成立的表达。 */
  intent?: string
  /** 画布上的逐镜注释；与 intent 分开，避免把导演批注写进生成提示词。 */
  note?: string
  /** 逐镜质检状态：痣/手/道具/物理/连续性；未填即未检查。 */
  quality?: ShotQuality
  /** 只能后期补的项（4K / 手持颗粒 / 调色 / 声音…）。 */
  postOnly?: string[]
  /** 模型确实能做的项。 */
  modelCanDo?: string[]
  stage: StageParams
  promptVersions: PromptVersion[]
  activePromptVersionId?: string
  firstFrameAssetId?: string
  /** 导演为本镜选定的成片（studio v1 新增字段）；未选即缺省，不补默认值。 */
  selectedClipAssetId?: string
  currentJobId?: string
  status: ShotStatus
  /** 规格原生 `shot_plan`（锁契约，原样保留；staged 只是它的投影）。 */
  plan?: Record<string, unknown>
  /** 每个 stage 字段的来源：spec / inferred / default。 */
  stageSources?: Record<string, string>
  /** 镜头级重试预算（后端 budget_of/evaluate_retry 消费）。 */
  budget?: ShotBudget
  /** 本镜声明的参考资产 id（角色/场景/风格图）；多图进 provider 请求待后端接线。 */
  referenceAssetIds?: string[]
  storyboard?: StoryboardRow
  capabilityClauses?: CapabilityClause[]
  specRef?: SpecRef
}

export interface Scene {
  id: string
  index: number
  slug: string
  location: string
  timeOfDay: string
  synopsis: string
  shotIds: string[]
}

export interface AssetLineage {
  shotId?: string
  jobId?: string
  promptVersionId?: string
  firstFrameAssetId?: string
  provider?: string
  model?: string
  params?: Record<string, unknown>
  sourceUrl?: string
  /** 裁切/抽帧产物的父资产（不覆盖原片）。 */
  parentAssetId?: string
  sourceAssetId?: string
  atSec?: number
  disposition?: { action: string; fromSec?: number; toSec?: number; at?: string }
  /** 序列渲染血缘；edlHash 对应规范化 EDL，renderHash 还包含源 SHA/输出参数。 */
  renderJobId?: string
  edlHash?: string
  renderHash?: string
  shotIds?: string[]
  sourceAssetIds?: string[]
  clipIds?: string[]
  outputProfile?: Record<string, unknown>
}

export interface RenderJob {
  id: string
  kind: 'sequence_render'
  status: 'queued' | 'running' | 'succeeded' | 'failed' | 'interrupted'
  progress: number
  attempts: number
  assetId?: string | null
  artifactId?: string | null
  edlHash: string
  renderHash: string
  expectedDurationSec: number
  durationToleranceSec: number
  durationToleranceReason: string
  shotIds: string[]
  sourceAssetIds: string[]
  clipIds: string[]
  durationSec?: number | null
  bytes?: number | null
  sha256?: string | null
  errorCode?: string | null
  errorMessage?: string | null
  ffmpeg?: { returnCode: number; timeoutSec: number; profile: Record<string, unknown> } | null
  createdAt: string
  updatedAt: string
}

export interface RenderResponse {
  ok: boolean
  renderJob: RenderJob
  job: RenderJob
  asset: Asset | null
  edlHash: string
  durationSec?: number | null
  shotIds: string[]
  sourceAssetIds: string[]
}

export type AssetRole =
  | 'character'
  | 'prop'
  | 'location'
  | 'wardrobe'
  | 'reference'
  | 'frame'
  | 'clip'
  | 'audio'

export interface Asset {
  id: string
  kind: 'video' | 'image' | 'audio' | 'other'
  /** 资产在连续性契约中的角色；旧资产缺省即未声明。 */
  role?: AssetRole
  /** 角色/道具/地点实体 id（指向 project.continuity）。 */
  subjectId?: string
  /** 可选的连续性实体 id，用于把参考资产挂到同一契约。 */
  continuityId?: string
  name: string
  relPath: string
  bytes: number
  sha256: string
  width?: number | null
  height?: number | null
  durationSec?: number | null
  probe?: { probed?: boolean; reason?: string }
  /** 只有真实 ffmpeg/ffprobe 成功回写的成片才是 ready；旧资产缺省沿用原语义。 */
  status?: 'ready' | 'unverified'
  createdAt: string
  origin: 'generation' | 'upload' | 'trim' | 'frame' | 'assembly' | 'render'
  tags: string[]
  text: string
  lineage: AssetLineage
  /** 审片结论（量具实测，不是人工印象）。 */
  review?: AssetReview
  /** 时长不符时的处置（accept / crop / rerun）与派生资产。 */
  disposition?: AssetDisposition
}

export interface JobLogEntry {
  at: string
  message: string
}

/** 后端逐任务成本记录；unknown 时 usd=0 仅表示未记到价，不是已知免费。 */
export interface GenerationJobCost {
  usd?: number | null
  usdIfCharged?: number | null
  basis?: string
  pricePerSecondUsd?: number | null
  priceSource?: string
  tier?: string
  billingOnFailure?: string
  charged?: boolean
  seconds?: number | null
  secondsBasis?: string
  provider?: string
  model?: string
  note?: string
  pricedAs?: string
}

export interface GenerationJob {
  id: string
  shotId: string
  promptVersionId: string
  parentJobId?: string
  prompt: string
  status: 'queued' | 'running' | 'succeeded' | 'failed' | 'interrupted'
  progress: number
  attempts: number
  upstreamTaskId?: string
  artifactId?: string
  elapsedSec?: number | null
  errorCode?: string
  errorMessage?: string
  createdAt: string
  updatedAt: string
  log: JobLogEntry[]
  /** 图生视频：本任务提交时用的首帧（assetId）。没解析到图就为空，不假装有。 */
  firstFrameAssetId?: string | null
  /** 实际请求（provider URL / model / body），用于在任务卡片上如实展示参数。 */
  request?: { url?: string; model?: string; body?: Record<string, unknown> } | null
  /** 后端成本台账；旧任务或提交前失败可能缺省。 */
  cost?: GenerationJobCost | null
  /** 后端 evaluate_retry 的提交时快照与显式覆盖标记。 */
  budgetGate?: Record<string, unknown> | null
  budgetOverride?: boolean
  failureLabel?: string
  workflowRunId?: string
}

export interface ReviewCheck {
  id?: string
  metric?: string
  actual?: unknown
  expected?: unknown
  status?: string
  note?: string | null
}

export interface ReviewPromptCheck {
  id?: string
  requirement?: string
  capability?: string
  actual?: unknown
  expected?: unknown
  status?: string
  postFix?: string | null
}

export interface ReviewCameraShot {
  shotId?: string
  class?: string
  jitterRmsPx?: number
  maxStepPx?: number
  driftPx?: number
  scalePct?: number
  rotationDeg?: number
  trusted?: boolean
  reason?: string | null
}

export interface AssetReview {
  runId?: string
  status?: 'running' | 'succeeded' | 'failed'
  startedAt?: string
  finishedAt?: string
  error?: string
  toolVersion?: string
  verdict?: {
    code?: string
    reason?: string
    hard_fail?: string[]
    segment_fail?: string[]
    prompt_fail?: string[]
  }
  counts?: Record<string, number>
  failures?: string[]
  unverified?: string[]
  manualQueue?: number
  technical?: ReviewCheck[]
  promptChecks?: ReviewPromptCheck[]
  segments?: { shotId?: string; window?: number[]; checks?: ReviewCheck[] }[]
  camera?: { cutCount?: number; cuts?: unknown[]; shots?: ReviewCameraShot[] }
  probe?: { durationSec?: number | null; width?: number | null; height?: number | null; fps?: number | null; frameCount?: number | null }
  duration?: { specSec?: number | null; actualSec?: number | null; deltaSec?: number | null; mismatch?: boolean }
  detectionLimits?: string[]
  runDir?: string
  specPath?: string
  specSha256?: string
  /** 审片用的 spec 形态：整片 / 单镜投影（窗口 0–本段时长）。 */
  specMode?: 'full_spec' | 'shot_projection' | string
  sourceSpecPath?: string
  sourceSpecSha256?: string
  reviewSpecPath?: string
  projection?: {
    mode?: string
    shotId?: string
    durationSec?: number
    file?: string
    excludedFilmLevel?: string[]
  } | null
  artifacts?: { reportJson?: string; reportMd?: string; framesCsv?: string; contactSheet?: string }
  evidenceLine?: string
}

export interface AssetDisposition {
  action: 'accept' | 'crop' | 'rerun'
  at?: string
  targetSec?: number
  derivedAssetId?: string
  specDurationSec?: number | null
  sourceDurationSec?: number | null
  deltaSec?: number | null
  reason?: string
  shotId?: string
  promptVersionId?: string
}

export interface CapabilityEvidence {
  id?: string
  requirement?: string
  capability?: string
  status?: string
  actual?: unknown
  expected?: unknown
  postFix?: string | null
  evidenceLine?: string
  verdict?: string
  assetId?: string
  shotId?: string
  runId?: string
  runDir?: string
  at?: string
}

export interface CanvasNode {
  id: string
  kind: 'shot' | 'asset' | 'note'
  refId: string
  x: number
  y: number
  w: number
  h: number
  z?: number
}

export interface CanvasState {
  nodes: CanvasNode[]
  viewport: { x: number; y: number; zoom: number }
}

export type WorkflowKind =
  | 'script'
  | 'shot'
  | 'prompt'
  | 'continuity'
  | 'sound'
  | 'generate'
  | 'asset'
  | 'review'
  | 'canvas'
export type WorkflowStatus = 'idle' | 'ready' | 'running' | 'done' | 'failed'

export interface WorkflowNode {
  id: string
  kind: WorkflowKind
  shotId?: string
  status: WorkflowStatus
  lastRunAt?: string
  error?: string
}

export interface WorkflowEdge {
  from: string
  to: string
}

export const WORKFLOW_KINDS: WorkflowKind[] = [
  'script',
  'shot',
  'prompt',
  'continuity',
  'sound',
  'generate',
  'asset',
  'review',
  'canvas',
]

export interface StudioProject {
  schemaVersion: number
  id: string
  title: string
  revision: number
  createdAt: string
  updatedAt: string
  brief: {
    logline: string
    genre: string
    style: string
    aspectRatio: '16:9'
    language: string
  }
  scenes: Scene[]
  shots: Shot[]
  assets: Asset[]
  jobs: GenerationJob[]
  /** canonical EDL 的 ffmpeg 渲染任务；旧项目缺省为空。 */
  renderJobs?: RenderJob[]
  /** v2 执行/成片层；旧项目在 normalize 时由 shots + selectedClipAssetId 派生。 */
  sequence: StudioSequence
  canvas: CanvasState
  workflow: { nodes: WorkflowNode[]; edges: WorkflowEdge[] }
  /** 人物/道具/地点/状态连续性契约；旧项目缺省即 legacy。 */
  continuity?: ContinuityBlock
  continuityStatus?: ContinuityStatus
  /** 导入的 `marguerite.production.spec/v1` 快照（含出处与 sha256）。 */
  spec?: SpecEnvelope
  /** 量具跑出来的「要求 vs 能力」实测证据（按 requirement id 保留最新一条）。 */
  capabilityEvidence?: CapabilityEvidence[]
  /** 显式预算覆盖的前端审计记录；操作者由用户声明，不冒充认证身份。 */
  budgetOverrides?: Array<Record<string, unknown>>
}

export interface VideoLimits {
  aspectRatio: string
  nativeSize: string
  clipSeconds: number
  durationAdvisory: boolean
  aspectAdvisory: boolean
  note: string
}

export interface VideoQuota {
  plan: string
  usedPct: number
  resetLabel: string
  extraLeft: string
  checkedAt: number | null
  source: string
}

export interface VideoCapabilities {
  available: boolean
  reason?: string
  providerId?: string
  model?: string
  baseUrl?: string
  endpoint?: string
  reachable?: boolean
  accountOk?: boolean
  missingKey?: boolean
  keyEnv?: string
  keySource?: string
  limits: VideoLimits
  quota: VideoQuota | null
  quotaError: string
}

// --------------------------------------------------------------------------- //
// 默认值 / 工厂
// --------------------------------------------------------------------------- //

export const STAGE_RANGES = {
  cameraHeightM: [0.3, 3.5],
  cameraDistanceM: [0.2, 12],
  blockingDistanceM: [0.1, 12],
  cameraPitchDeg: [-45, 45],
  cameraYawDeg: [-180, 180],
  moveIntensity: [0, 1],
  focalLengthMm: [14, 200],
  apertureF: [1.4, 16],
  fillStops: [0, 4],
  keyAzimuthDeg: [-180, 180],
  keyElevationDeg: [0, 90],
  keyColorK: [2000, 10000],
  durationSec: [DURATION_SEC_MIN, DURATION_SEC_MAX],
  fps: [FPS_MIN, FPS_MAX],
  shutterDeg: [SHUTTER_DEG_MIN, SHUTTER_DEG_MAX],
} as const

export function uid(prefix: string): string {
  return `${prefix}_${Math.random().toString(16).slice(2, 12)}`
}

export function defaultStage(): StageParams {
  return {
    cameraHeightM: DEFAULT_CAMERA_HEIGHT_M,
    cameraDistanceM: 2.2,
    cameraPitchDeg: 0,
    cameraYawDeg: 0,
    cameraMove: 'static',
    moveIntensity: 0.4,
    focalLengthMm: 50,
    apertureF: 2.8,
    dof: 'medium',
    focusTarget: 'eyes',
    keyAzimuthDeg: -40,
    keyElevationDeg: 25,
    keyHardness: 'soft',
    keyColorK: 4300,
    fillStops: 1.5,
    practicalLights: [],
    atmosphere: '',
    blocking: [],
    aspectRatio: '16:9',
    fps: 24,
    durationSec: PLATFORM_DEFAULT_DURATION_SEC,
    shutterDeg: DEFAULT_SHUTTER_DEG,
    colorGrade: '',
    negative: '',
  }
}

export function createScene(index: number): Scene {
  return {
    id: uid('sc'),
    index,
    slug: `scene-${index}`,
    location: '',
    timeOfDay: '',
    synopsis: '',
    shotIds: [],
  }
}

export function createShot(sceneId: string, index: number, durationSec = DEFAULT_SHOT_DURATION_SEC): Shot {
  return {
    id: uid('sh'),
    sceneId,
    index,
    title: `镜头 ${index}`,
    durationSec,
    action: '',
    dialogue: '',
    audioNote: '',
    intent: '',
    postOnly: [],
    modelCanDo: [],
    stage: { ...defaultStage(), durationSec },
    promptVersions: [],
    status: 'draft',
  }
}

export function createProject(title = '未命名制片项目'): StudioProject {
  const scene = createScene(1)
  const shot = createShot(scene.id, 1)
  scene.shotIds = [shot.id]
  const ts = new Date().toISOString()
  return {
    schemaVersion: SCHEMA_VERSION,
    id: uid('st'),
    title,
    revision: 0,
    createdAt: ts,
    updatedAt: ts,
    brief: { logline: '', genre: '', style: '', aspectRatio: '16:9', language: 'en' },
    scenes: [scene],
    shots: [shot],
    assets: [],
    jobs: [],
    sequence: createSequence(),
    canvas: { nodes: [], viewport: { x: 0, y: 0, zoom: 1 } },
    workflow: { nodes: [], edges: [] },
  }
}

// --------------------------------------------------------------------------- //
// 落盘数据归一化（后端 / 旧版本项目 → 当前 schema）
// --------------------------------------------------------------------------- //

/**
 * 为什么必须在入口归一化，而不是让每个面板各自兜底：
 * 后端只做存储与校验（`pyengine/.../studio.py`），导入的规格与旧版本项目会把
 * `stage` 写成**部分字段**（实测 `st_df4c53a5d6 / sh_p1` 只有 7/24 个字段）。
 * 提示词编译器 `compilePrompt` 直接读 `stage.blocking.length`，一个缺字段的
 * 历史项目就能把整个 /studio 打成错误边界——所有面板一起消失，连切换项目都做不到。
 * 在数据入口补默认值，界面层才允许继续假设"字段齐全"。
 */
const CAMERA_MOVES: readonly CameraMove[] = ['static', 'push_in', 'pull_out', 'pan', 'tilt', 'orbit', 'handheld']
const DOFS: readonly Dof[] = ['deep', 'medium', 'shallow']
const FOCUS_TARGETS: readonly FocusTarget[] = ['eyes', 'hands', 'background', 'object']
const KEY_HARDNESSES: readonly KeyHardness[] = ['soft', 'medium', 'hard']
const BLOCKING_POSITIONS: readonly BlockingPosition[] = ['left_third', 'center', 'right_third']
const FACINGS: readonly Facing[] = ['away', 'three_quarter', 'toward']
const SHOT_STATUSES: readonly ShotStatus[] = ['draft', 'prompted', 'generating', 'generated', 'failed']
const JOB_STATUSES = ['queued', 'running', 'succeeded', 'failed', 'interrupted'] as const

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

function pickEnum<T extends string>(value: unknown, allowed: readonly T[], fallback: T): T {
  return typeof value === 'string' && (allowed as readonly string[]).includes(value) ? (value as T) : fallback
}

function pickString(value: unknown, fallback = ''): string {
  return typeof value === 'string' ? value : fallback
}

function stringList(value: unknown): string[] {
  return Array.isArray(value) ? value.filter((item): item is string => typeof item === 'string') : []
}

function pickRange(value: unknown, key: keyof typeof STAGE_RANGES, fallback: number): number {
  if (typeof value !== 'number' || !Number.isFinite(value)) return fallback
  const [min, max] = STAGE_RANGES[key]
  return Math.min(max, Math.max(min, value))
}

function normalizeBlockingItem(raw: unknown): BlockingItem | null {
  if (!isRecord(raw)) return null
  return {
    actor: pickString(raw.actor, 'subject') || 'subject',
    position: pickEnum(raw.position, BLOCKING_POSITIONS, 'center'),
    facing: pickEnum(raw.facing, FACINGS, 'away'),
    distanceM: pickRange(raw.distanceM, 'blockingDistanceM', 1.5),
    action: pickString(raw.action),
  }
}

/** 场务：缺字段补默认、枚举越界回落、数值夹到滑块量程。 */
export function normalizeStage(raw: unknown): StageParams {
  const base = defaultStage()
  const src = isRecord(raw) ? raw : {}
  const blocking = Array.isArray(src.blocking)
    ? src.blocking.map(normalizeBlockingItem).filter((item): item is BlockingItem => item !== null)
    : []
  return {
    cameraHeightM: pickRange(src.cameraHeightM, 'cameraHeightM', base.cameraHeightM),
    cameraDistanceM: pickRange(src.cameraDistanceM, 'cameraDistanceM', base.cameraDistanceM),
    cameraPitchDeg: pickRange(src.cameraPitchDeg, 'cameraPitchDeg', base.cameraPitchDeg),
    cameraYawDeg: pickRange(src.cameraYawDeg, 'cameraYawDeg', base.cameraYawDeg),
    cameraMove: pickEnum(src.cameraMove, CAMERA_MOVES, base.cameraMove),
    moveIntensity: pickRange(src.moveIntensity, 'moveIntensity', base.moveIntensity),
    focalLengthMm: pickRange(src.focalLengthMm, 'focalLengthMm', base.focalLengthMm),
    apertureF: pickRange(src.apertureF, 'apertureF', base.apertureF),
    dof: pickEnum(src.dof, DOFS, base.dof),
    focusTarget: pickEnum(src.focusTarget, FOCUS_TARGETS, base.focusTarget),
    keyAzimuthDeg: pickRange(src.keyAzimuthDeg, 'keyAzimuthDeg', base.keyAzimuthDeg),
    keyElevationDeg: pickRange(src.keyElevationDeg, 'keyElevationDeg', base.keyElevationDeg),
    keyHardness: pickEnum(src.keyHardness, KEY_HARDNESSES, base.keyHardness),
    keyColorK: pickRange(src.keyColorK, 'keyColorK', base.keyColorK),
    fillStops: pickRange(src.fillStops, 'fillStops', base.fillStops),
    practicalLights: stringList(src.practicalLights),
    atmosphere: pickString(src.atmosphere),
    blocking,
    aspectRatio: '16:9',
    fps: pickRange(src.fps, 'fps', base.fps),
    durationSec: pickRange(src.durationSec, 'durationSec', base.durationSec),
    shutterDeg: pickRange(src.shutterDeg, 'shutterDeg', base.shutterDeg),
    colorGrade: pickString(src.colorGrade),
    negative: pickString(src.negative),
  }
}

function normalizePromptVersion(raw: unknown, index: number): PromptVersion | null {
  if (!isRecord(raw)) return null
  return {
    id: pickString(raw.id) || `pv_${index + 1}`,
    version: typeof raw.version === 'number' && Number.isFinite(raw.version) ? raw.version : index + 1,
    text: pickString(raw.text),
    lang: pickString(raw.lang, 'en') || 'en',
    params: normalizeStage(raw.params),
    note: typeof raw.note === 'string' ? raw.note : undefined,
    compiledAt: pickString(raw.compiledAt),
  }
}

function normalizeQuality(raw: unknown): ShotQuality | undefined {
  if (!isRecord(raw)) return undefined
  const source = isRecord(raw.checks) ? raw.checks : {}
  const checks: Record<string, QualityCheck> = {}
  for (const [id, value] of Object.entries(source)) {
    if (!isRecord(value)) continue
    checks[id] = {
      status: pickEnum(value.status, ['unchecked', 'pass', 'fail'] as const, 'unchecked'),
      ...(typeof value.note === 'string' && value.note.trim() ? { note: value.note } : {}),
    }
  }
  return {
    checks,
    ...(typeof raw.note === 'string' && raw.note.trim() ? { note: raw.note } : {}),
    ...(typeof raw.updatedAt === 'string' ? { updatedAt: raw.updatedAt } : {}),
  }
}

function normalizeBudget(raw: unknown): ShotBudget | undefined {
  if (!isRecord(raw)) return undefined
  const positive = (value: unknown): number | undefined =>
    typeof value === 'number' && Number.isFinite(value) && value > 0 ? value : undefined
  const budget: ShotBudget = {}
  const maxAttempts = positive(raw.maxAttempts)
  const maxCandidates = positive(raw.maxCandidates)
  const maxCostUsd = positive(raw.maxCostUsd)
  if (maxAttempts !== undefined) budget.maxAttempts = maxAttempts
  if (maxCandidates !== undefined) budget.maxCandidates = maxCandidates
  if (maxCostUsd !== undefined) budget.maxCostUsd = maxCostUsd
  return Object.keys(budget).length ? budget : undefined
}

function normalizeShot(raw: unknown, index: number): Shot | null {
  if (!isRecord(raw)) return null
  const durationSec =
    typeof raw.durationSec === 'number' && Number.isFinite(raw.durationSec) ? raw.durationSec : 5
  return {
    ...(raw as unknown as Shot),
    id: pickString(raw.id) || `sh_${index + 1}`,
    sceneId: pickString(raw.sceneId),
    index: typeof raw.index === 'number' && Number.isFinite(raw.index) ? raw.index : index + 1,
    title: pickString(raw.title, `镜头 ${index + 1}`),
    durationSec,
    action: pickString(raw.action),
    dialogue: pickString(raw.dialogue),
    audioNote: pickString(raw.audioNote),
    intent: pickString(raw.intent),
    note: pickString(raw.note),
    quality: normalizeQuality(raw.quality),
    postOnly: stringList(raw.postOnly),
    modelCanDo: stringList(raw.modelCanDo),
    stage: normalizeStage(raw.stage),
    budget: normalizeBudget(raw.budget),
    referenceAssetIds: stringList(raw.referenceAssetIds),
    promptVersions: Array.isArray(raw.promptVersions)
      ? raw.promptVersions
          .map((item, i) => normalizePromptVersion(item, i))
          .filter((item): item is PromptVersion => item !== null)
      : [],
    status: pickEnum(raw.status, SHOT_STATUSES, 'draft'),
  }
}

function normalizeScene(raw: unknown, index: number): Scene | null {
  if (!isRecord(raw)) return null
  return {
    ...(raw as unknown as Scene),
    id: pickString(raw.id) || `sc_${index + 1}`,
    index: typeof raw.index === 'number' && Number.isFinite(raw.index) ? raw.index : index + 1,
    slug: pickString(raw.slug, `scene-${index + 1}`),
    location: pickString(raw.location),
    timeOfDay: pickString(raw.timeOfDay),
    synopsis: pickString(raw.synopsis),
    shotIds: stringList(raw.shotIds),
  }
}

function normalizeAsset(raw: unknown, index: number): Asset | null {
  if (!isRecord(raw)) return null
  return {
    ...(raw as unknown as Asset),
    id: pickString(raw.id) || `as_${index + 1}`,
    kind: pickEnum(raw.kind, ['video', 'image', 'audio', 'other'] as const, 'other'),
    name: pickString(raw.name, `asset ${index + 1}`),
    relPath: pickString(raw.relPath),
    bytes: typeof raw.bytes === 'number' && Number.isFinite(raw.bytes) ? raw.bytes : 0,
    sha256: pickString(raw.sha256),
    createdAt: pickString(raw.createdAt),
    origin: pickEnum(raw.origin, ['generation', 'upload', 'trim', 'frame', 'assembly', 'render'] as const, 'upload'),
    status: raw.status === 'ready' || raw.status === 'unverified' ? raw.status : undefined,
    tags: stringList(raw.tags),
    text: pickString(raw.text),
    lineage: isRecord(raw.lineage) ? (raw.lineage as AssetLineage) : {},
  }
}

function normalizeJob(raw: unknown, index: number): GenerationJob | null {
  if (!isRecord(raw)) return null
  return {
    ...(raw as unknown as GenerationJob),
    id: pickString(raw.id) || `job_${index + 1}`,
    shotId: pickString(raw.shotId),
    promptVersionId: pickString(raw.promptVersionId),
    prompt: pickString(raw.prompt),
    status: pickEnum(raw.status, JOB_STATUSES, 'queued'),
    progress: typeof raw.progress === 'number' && Number.isFinite(raw.progress) ? raw.progress : 0,
    attempts: typeof raw.attempts === 'number' && Number.isFinite(raw.attempts) ? raw.attempts : INITIAL_JOB_ATTEMPTS,
    createdAt: pickString(raw.createdAt),
    updatedAt: pickString(raw.updatedAt),
    log: Array.isArray(raw.log)
      ? raw.log.filter(isRecord).map(item => ({ at: pickString(item.at), message: pickString(item.message) }))
      : [],
  }
}

function normalizeCanvasNode(raw: unknown): CanvasNode | null {
  if (!isRecord(raw)) return null
  const num = (value: unknown, fallback: number) =>
    typeof value === 'number' && Number.isFinite(value) ? value : fallback
  return {
    id: pickString(raw.id),
    kind: pickEnum(raw.kind, ['shot', 'asset', 'note'] as const, 'note'),
    refId: pickString(raw.refId),
    x: num(raw.x, 0),
    y: num(raw.y, 0),
    w: num(raw.w, 200),
    h: num(raw.h, 120),
    z: typeof raw.z === 'number' ? raw.z : undefined,
  }
}

function normalizeEdge(raw: unknown): WorkflowEdge | null {
  if (!isRecord(raw) || typeof raw.from !== 'string' || typeof raw.to !== 'string') return null
  return { from: raw.from, to: raw.to }
}

function normalizeWorkflowNode(raw: unknown): WorkflowNode | null {
  if (!isRecord(raw)) return null
  return {
    id: pickString(raw.id),
    kind: pickEnum(raw.kind, WORKFLOW_KINDS, 'shot'),
    shotId: typeof raw.shotId === 'string' ? raw.shotId : undefined,
    status: pickEnum(raw.status, ['idle', 'ready', 'running', 'done', 'failed'] as const, 'idle'),
    lastRunAt: typeof raw.lastRunAt === 'string' ? raw.lastRunAt : undefined,
    error: typeof raw.error === 'string' ? raw.error : undefined,
  }
}

/**
 * 项目级归一化：所有入口（打开 / 新建 / 导入规格 / 验收样例）共用。
 * 保留后端带来的未知字段（spec、capabilityEvidence…），只补齐界面依赖的结构。
 */
export function normalizeProject(raw: unknown): StudioProject {
  const src = isRecord(raw) ? raw : {}
  const base = createProject(pickString(src.title, '未命名制片项目'))
  const scenes = Array.isArray(src.scenes)
    ? src.scenes.map((item, i) => normalizeScene(item, i)).filter((item): item is Scene => item !== null)
    : []
  const shots = Array.isArray(src.shots)
    ? src.shots.map((item, i) => normalizeShot(item, i)).filter((item): item is Shot => item !== null)
    : []
  const canvas = isRecord(src.canvas) ? src.canvas : {}
  const viewport = isRecord(canvas.viewport) ? canvas.viewport : {}
  const num = (value: unknown, fallback: number) =>
    typeof value === 'number' && Number.isFinite(value) ? value : fallback
  const brief = isRecord(src.brief) ? src.brief : {}
  const workflow = isRecord(src.workflow) ? src.workflow : {}
  const assets = Array.isArray(src.assets)
    ? src.assets.map((item, i) => normalizeAsset(item, i)).filter((item): item is Asset => item !== null)
    : []
  const jobs = Array.isArray(src.jobs)
    ? src.jobs.map((item, i) => normalizeJob(item, i)).filter((item): item is GenerationJob => item !== null)
    : []
  // `edl` 是读取兼容别名，不是第二份可写真相；返回前移除，避免旧副本与 sequence 漂移。
  const source = { ...src }
  delete source.edl
  const rawSequence = src.sequence === undefined ? src.edl : src.sequence
  const sequence = normalizeSequence(rawSequence, assets, shots)
  return {
    ...(source as unknown as StudioProject),
    schemaVersion: SCHEMA_VERSION,
    id: pickString(src.id) || base.id,
    title: pickString(src.title, base.title) || base.title,
    revision: typeof src.revision === 'number' && Number.isFinite(src.revision) ? src.revision : 0,
    createdAt: pickString(src.createdAt, base.createdAt),
    updatedAt: pickString(src.updatedAt, base.updatedAt),
    brief: {
      logline: pickString(brief.logline),
      genre: pickString(brief.genre),
      style: pickString(brief.style),
      aspectRatio: '16:9',
      language: pickString(brief.language, 'en') || 'en',
    },
    scenes,
    shots,
    assets,
    jobs,
    sequence,
    canvas: {
      nodes: Array.isArray(canvas.nodes)
        ? canvas.nodes.map(normalizeCanvasNode).filter((item): item is CanvasNode => item !== null)
        : [],
      viewport: { x: num(viewport.x, 0), y: num(viewport.y, 0), zoom: num(viewport.zoom, 1) || 1 },
    },
    workflow: {
      nodes: Array.isArray(workflow.nodes)
        ? workflow.nodes.map(normalizeWorkflowNode).filter((item): item is WorkflowNode => item !== null)
        : [],
      edges: Array.isArray(workflow.edges)
        ? workflow.edges.map(normalizeEdge).filter((item): item is WorkflowEdge => item !== null)
        : [],
    },
  }
}

// --------------------------------------------------------------------------- //
// 提示词编译器
// --------------------------------------------------------------------------- //

export interface PromptBlock {
  id: 'base' | 'shot' | 'light' | 'depth' | 'action' | 'constraints' | 'delivery'
  label: string
  text: string
}

export interface CompiledPrompt {
  text: string
  blocks: PromptBlock[]
  warnings: string[]
}

const FRAMING_BY_FOCAL: [number, string][] = [
  [24, 'wide shot'],
  [35, 'medium wide shot'],
  [50, 'medium shot'],
  [85, 'medium close-up'],
  [135, 'close-up'],
  [Infinity, 'extreme close-up'],
]

const MOVE_TEXT: Record<CameraMove, string> = {
  static: 'locked-off static camera',
  push_in: 'slow steady push-in',
  pull_out: 'slow pull-out',
  pan: 'smooth horizontal pan',
  tilt: 'smooth vertical tilt',
  orbit: 'slow orbit around the subject',
  handheld: 'handheld camera with gentle natural shake',
}

const FACING_TEXT: Record<Facing, string> = {
  away: 'facing away from camera',
  three_quarter: 'three-quarter to camera',
  toward: 'facing the camera',
}

const POSITION_TEXT: Record<BlockingPosition, string> = {
  left_third: 'left third of frame',
  center: 'center frame',
  right_third: 'right third of frame',
}

const FOCUS_TEXT: Record<FocusTarget, string> = {
  eyes: 'eyes and eyelashes',
  hands: 'hands',
  background: 'background',
  object: 'the foreground object',
}

const DOF_TEXT: Record<Dof, string> = {
  deep: 'deep focus',
  medium: 'moderate depth of field',
  shallow: 'shallow depth of field with creamy falloff',
}

function fmtDeg(value: number, axis: 'azimuth' | 'elevation'): string {
  if (axis === 'azimuth') {
    const side = value === 0 ? 'straight-on' : value < 0 ? 'camera-left' : 'camera-right'
    return `${Math.abs(Math.round(value))}° ${side}`
  }
  return `${Math.round(value)}° elevation`
}

function heightWord(meters: number): string {
  if (meters <= 1.0) return 'low angle'
  if (meters >= 2.0) return 'high angle'
  return 'eye level'
}

export function framingFor(stage: StageParams): string {
  if (stage.cameraDistanceM <= 0.8) return 'extreme close-up'
  const hit = FRAMING_BY_FOCAL.find(([mm]) => stage.focalLengthMm <= mm)
  return hit ? hit[1] : 'close-up'
}

/** 把镜头 + 场务编译成英文提示词。**只写模型能执行的指令**。 */
export function compilePrompt(
  project: Pick<StudioProject, 'brief'> & { continuity?: ContinuityBlock },
  shot: Pick<
    Shot,
    | 'title'
    | 'action'
    | 'intent'
    | 'note'
    | 'characters'
    | 'props'
    | 'postOnly'
    | 'modelCanDo'
    | 'durationSec'
  > &
    Partial<Pick<Shot, 'dialogue' | 'audioNote'>>,
  stage: StageParams,
): CompiledPrompt {
  const warnings: string[] = []
  const framing = framingFor(stage)
  const baseBits = [
    project.brief.style?.trim(),
    shot.intent?.trim(),
    project.brief.logline?.trim(),
  ].filter(Boolean)
  const base = baseBits.length
    ? baseBits.join('. ') + '.'
    : 'Cinematic live-action footage, photoreal, natural color.'

  const framingLine = [
    `${framing}`,
    `${Math.round(stage.focalLengthMm)}mm lens`,
    `f/${stage.apertureF}`,
    `${DOF_TEXT[stage.dof]}`,
    `focus on ${FOCUS_TEXT[stage.focusTarget]}`,
  ].join(', ')

  const cameraLine = [
    `${heightWord(stage.cameraHeightM)} from ${stage.cameraHeightM.toFixed(2)} m height`,
    `${stage.cameraDistanceM.toFixed(2)} m from the subject`,
    stage.cameraPitchDeg === 0
      ? 'level horizon'
      : `${stage.cameraPitchDeg > 0 ? 'tilted up' : 'tilted down'} ${Math.abs(Math.round(stage.cameraPitchDeg))}°`,
    MOVE_TEXT[stage.cameraMove],
    stage.cameraMove === 'static' ? '' : `movement intensity ${Math.round(stage.moveIntensity * 100)}%`,
  ]
    .filter(Boolean)
    .join('; ')

  const blockingLine = stage.blocking.length
    ? stage.blocking
        .map((item) =>
          [
            item.actor || 'subject',
            `at ${POSITION_TEXT[item.position]}`,
            item.facing ? FACING_TEXT[item.facing] : '',
            item.distanceM ? `${item.distanceM.toFixed(1)} m from camera` : '',
            item.action || '',
          ]
            .filter(Boolean)
            .join(', '),
        )
        .join(' | ')
    : ''

  const ratio = `1:${Math.pow(2, stage.fillStops).toFixed(1)}`
  const lightLine = [
    `${stage.keyHardness} key light from ${fmtDeg(stage.keyAzimuthDeg, 'azimuth')} at ${fmtDeg(stage.keyElevationDeg, 'elevation')}`,
    `${Math.round(stage.keyColorK)}K`,
    `key-to-fill ratio ${ratio}`,
    stage.practicalLights.length ? `practicals: ${stage.practicalLights.join(', ')}` : '',
    stage.atmosphere || '',
  ]
    .filter(Boolean)
    .join(', ')

  const actionParts = [shot.action?.trim(), blockingLine].filter(Boolean)
  let action = actionParts.join('. ')
  if (shot.dialogue?.trim()) {
    const d = shot.dialogue.trim()
    if (/无口型|无对白|no dialogue|no lip/i.test(d)) {
      action += '. No dialogue. No lip movement, mouth stays closed and silent'
    } else {
      action += `. Dialogue (verbal only): ${d}`
      warnings.push('本镜有对白文本：视频模型不生成可靠口型/声音，建议后期配音')
    }
  }

  const constraints: string[] = []
  if (stage.negative?.trim()) constraints.push(stage.negative.trim())
  constraints.push('no on-screen text, no watermark, no extra limbs, no morphing faces')

  // Character rules are conditional on the cast. The old version injected a
  // left-eye mole into every shot with a person, which can *create* a mole on a
  // character who never had one. Anchors from the continuity bible win.
  const sceneText = `${shot.action || ''} ${shot.note || ''} ${shot.intent || ''}`
  const cast = (shot.characters || [])
    .map(id => project.continuity?.characters?.find(character => character.id === id))
    .filter((character): character is ContinuityCharacter => Boolean(character))
  const castAnchors = cast
    .flatMap(character => character.identityAnchors || [])
    .map(anchor => anchor.trim())
    .filter(Boolean)
  const hasCast = Boolean(shot.characters?.length)
  if (hasCast) {
    constraints.push('consistent face identity from the reference, no face morphing, no age shift')
    const handAction = /hand|finger|grip|holds?|holding|passes?|slips?|lifts?|raises?|tears?|unfolds?|拿|握|递|举|撕|展开|手/i.test(sceneText)
    constraints.push(
      handAction
        ? 'only the hands required by the action are visible; each visible hand belongs to a visible person with a connected wrist and sleeve, exactly two hands per visible person with five fingers each, no extra, detached or duplicated hands'
        : 'hands stay out of frame unless the action needs them; any visible hand belongs to a visible person with a connected wrist and sleeve, exactly two hands per visible person with five fingers each, no extra, detached or duplicated hands',
    )
    if (castAnchors.length) {
      constraints.push(`character anchors (must match exactly): ${castAnchors.join('; ')}`)
      const moleAnchors = castAnchors.filter(anchor => /mole|beauty mark|痣/i.test(anchor))
      constraints.push(
        moleAnchors.length
          ? `moles/beauty marks only at the anchored positions (${moleAnchors.join('; ')}), exactly one small flat mark at each position, roughly 1-2 mm and the same size in every frame, no extra, enlarged, darkened or duplicated marks`
          : 'no moles, beauty marks, scars or freckles unless explicitly listed in the character anchors',
      )
    } else {
      constraints.push('no added moles, beauty marks, scars or freckles beyond the reference')
    }
  } else {
    constraints.push('no human hands, arms or extra limbs in frame')
  }

  const propNames = (shot.props || []).map((id) => {
    const prop = project.continuity?.props?.find(item => item.id === id)
    return `${id} ${prop?.name || ''}`
  })
  const propText = propNames.join(' ')
  const hasLetter = /envelope|letter|missive|note|seal|信|纸条|纸片|蜡封|封/i.test(`${propText} ${sceneText}`)
  const waxNegated = /no (red )?wax|without (a )?wax|无蜡封|不要蜡封|没有蜡封/i.test(sceneText)
  const hasWaxSeal = !waxNegated && /wax|蜡封|火漆|蜡信|anchor seal/i.test(`${propText} ${sceneText}`)
  const tornPaperOnly = /torn paper|paper pieces|碎片|torn pieces/i.test(sceneText)
    && !/tears? the|unfolds?|opens?|reads?/i.test(sceneText)
  if (hasLetter && tornPaperOnly) {
    constraints.push(
      'only loose torn paper pieces and at most one broken wax seal, exactly as the action describes; no intact or duplicate envelope, no extra loose paper',
    )
  } else if (hasLetter) {
    constraints.push(
      `exactly one envelope/letter in frame, held by a visible hand or resting on a surface; ${hasWaxSeal ? 'one red wax seal only, exactly as scripted' : 'no wax seal'}; no duplicate envelopes, no extra letters, no additional loose paper`,
    )
  } else {
    constraints.push('no unscripted envelopes, letters, notes or loose paper; no duplicates')
  }

  const hasUmbrella = propNames.some(name => /umbrella|parasol|伞/i.test(name))
    || /umbrella|parasol|雨伞|伞/i.test(sceneText)
  if (hasUmbrella) {
    constraints.push(
      'exactly one umbrella named in the action, held by one visible hand of the person using it, hand and sleeve connected, canopy attached to a continuous shaft, never floating, self-supporting or duplicated; rain and fabric obey gravity',
    )
  } else {
    constraints.push('no umbrellas, parasols or floating canopy in frame; no floating props')
  }
  if (shot.note?.trim()) {
    constraints.push(`director annotation (must hold): ${shot.note.trim()}`)
  }
  if (shot.postOnly?.length) {
    constraints.push(
      `post-production only (do not attempt in-camera): ${shot.postOnly.join(', ')}`,
    )
  }

  const delivery = [
    `16:9 widescreen`,
    `1280x720`,
    `${Math.round(stage.fps)} fps`,
    `${stage.durationSec || shot.durationSec} s`,
    `${Math.round(stage.shutterDeg)}° shutter`,
    stage.colorGrade?.trim(),
  ]
    .filter(Boolean)
    .join(', ')

  if (stage.durationSec > PLATFORM_DEFAULT_DURATION_SEC) {
    warnings.push('时长超过 10s：上游按平台默认时长出片，实际可能更短')
  }
  if (/[^\x00-\x7F]/.test(shot.action || '')) {
    warnings.push('镜头描述含非英文文本，会原样带入提示词（未自动翻译）')
  }
  if (shot.postOnly?.length) {
    warnings.push(`已把 ${shot.postOnly.length} 项标为「后期补」，未写进生成指令`)
  }

  const blocks: PromptBlock[] = ([
    { id: 'base', label: '基调 / 风格', text: base },
    { id: 'shot', label: '景别 / 机位', text: `${framingLine}. ${cameraLine}.` },
    { id: 'light', label: '光位 / 光比', text: lightLine ? `${lightLine}.` : '' },
    { id: 'depth', label: '景深 / 焦点', text: `${DOF_TEXT[stage.dof]}, focus on ${FOCUS_TEXT[stage.focusTarget]}.` },
    { id: 'action', label: '动作 / 站位', text: action ? `${action}.` : '' },
    { id: 'constraints', label: '禁止项', text: constraints.join(', ') + '.' },
    { id: 'delivery', label: '交付规格', text: delivery + '.' },
  ] as PromptBlock[]).filter(block => block.text.trim())

  return { text: blocks.map(block => block.text).join('\n'), blocks, warnings }
}

// --------------------------------------------------------------------------- //
// 画布 / 工作流
// --------------------------------------------------------------------------- //

export const CARD_W = 240
export const CARD_H = 150

/** 镜头按场次排成网格；已有坐标的节点不动（用户手工排布优先）。 */
export function layoutShotNodes(project: StudioProject): CanvasNode[] {
  const existing = new Map<string, CanvasNode>()
  for (const node of project.canvas?.nodes || []) {
    if (node.kind === 'shot') existing.set(node.refId, node)
  }
  const out: CanvasNode[] = []
  let col = 0
  let row = 0
  for (const shot of project.shots) {
    const known = existing.get(shot.id)
    if (known) {
      out.push(known)
    } else {
      out.push({
        id: uid('cn'),
        kind: 'shot',
        refId: shot.id,
        x: 40 + col * (CARD_W + 40),
        y: 40 + row * (CARD_H + 90),
        w: CARD_W,
        h: CARD_H,
        z: out.length + 1,
      })
    }
    col += 1
    if (col >= 3) {
      col = 0
      row += 1
    }
  }
  const assets = (project.canvas?.nodes || []).filter(node => node.kind !== 'shot')
  return [...out, ...assets]
}

export function workflowNodeId(shotId: string, kind: WorkflowKind): string {
  return `wf_${shotId}_${kind}`
}

export function workflowNodesFor(project: StudioProject, shotId: string): WorkflowNode[] {
  return WORKFLOW_KINDS.map(kind => workflowNodeFor(project, shotId, kind))
}

/** 单个阶段节点：优先用后端已落库的节点（保留状态/错误），否则按镜头派生出确定 id。 */
export function workflowNodeFor(
  project: StudioProject,
  shotId: string,
  kind: WorkflowKind,
): WorkflowNode {
  const shot = project.shots.find(item => item.id === shotId)
  const persisted = (project.workflow?.nodes || []).find(
    node => node.shotId === shotId && node.kind === kind,
  )
  if (persisted) return persisted
  let status: WorkflowStatus = 'idle'
  if (kind === 'script' && shot?.action) status = 'ready'
  if (kind === 'shot' && shot) status = 'ready'
  if (kind === 'prompt' && shot?.promptVersions?.length) status = 'done'
  if (kind === 'continuity' && shot?.locationId && shot.firstFrameMode) {
    status = shot.index > 1 && !shot.transitionIn ? 'ready' : 'done'
  }
  if (kind === 'sound' && shot?.audioPlan) {
    const planned = Object.values(shot.audioPlan).some(value => value !== 'none')
    const stems = shot.audioStems || []
    status = planned
      ? stems.length && stems.every(stem => stem.status === 'ready')
        ? 'done'
        : 'ready'
      : 'done'
  }
  if (kind === 'generate' && shot?.status === 'generating') status = 'running'
  if (kind === 'asset' && shot?.status === 'generated') status = 'done'
  if (kind === 'review') {
    const clip = project.assets.find(asset => asset.id === shot?.selectedClipAssetId)
    if (clip?.review?.status === 'succeeded') status = 'done'
    else if (clip) status = 'ready'
  }
  return { id: workflowNodeId(shotId, kind), kind, shotId, status }
}

/** 只返回两端都属于该镜头的边，坏引用不会把界面画成断线。 */
export function workflowEdgesFor(project: StudioProject, shotId: string): WorkflowEdge[] {
  const byId = new Map(workflowNodesFor(project, shotId).map(node => [node.id, node]))
  const seen = new Set<string>()
  const edges: WorkflowEdge[] = []
  for (const edge of project.workflow?.edges || []) {
    if (!byId.has(edge.from) || !byId.has(edge.to)) continue
    const key = `${edge.from}>${edge.to}`
    if (seen.has(key)) continue
    seen.add(key)
    edges.push(edge)
  }
  return edges
}

/** 阶段只能从上游连到下游，天然阻止环；返回 -1 表示未知阶段。 */
export function workflowStageIndex(kind: WorkflowKind): number {
  return WORKFLOW_KINDS.indexOf(kind)
}

export function latestJob(project: StudioProject, shotId: string): GenerationJob | null {
  const jobs = project.jobs.filter(job => job.shotId === shotId)
  return jobs.length ? jobs[jobs.length - 1] : null
}

// --------------------------------------------------------------------------- //
// 场务参数 → 规格 shot_plan 回写
// --------------------------------------------------------------------------- //
//
// 导入的规格以 `shot.plan.locks` 为锁契约；场务面板改的是 `shot.stage`。
// 保存前把可映射的字段写回 plan，避免「界面一套、锁契约另一套」。
// 只写面板真正控制的字段，不臆造其它。

function planMoveKind(move: CameraMove): string {
  switch (move) {
    case 'push_in':
    case 'pull_out':
      return 'dolly'
    case 'handheld':
      return 'handheld'
    case 'orbit':
      return 'orbit'
    case 'pan':
      return 'pan'
    case 'tilt':
      return 'tilt'
    default:
      return 'static'
  }
}

function subjectX(position?: BlockingPosition): number {
  if (position === 'left_third') return 0.3
  if (position === 'right_third') return 0.7
  return 0.5
}

export function applyStageToShotPlan(shot: Shot): Record<string, unknown> | undefined {
  if (!shot.plan) return undefined
  const next = JSON.parse(JSON.stringify(shot.plan)) as Record<string, any>
  const locks = next.locks
  if (!locks || !locks.S) return next
  const s = locks.S
  s.lens = { ...(s.lens || {}), lens_mm: shot.stage.focalLengthMm, dof: shot.stage.dof }
  s.camera_move = {
    ...(s.camera_move || {}),
    kind: planMoveKind(shot.stage.cameraMove),
    amplitude: shot.stage.moveIntensity,
  }
  s.duration_s = shot.stage.durationSec
  s.fps = shot.stage.fps
  s.aspect = '16:9'
  s.angle =
    shot.stage.cameraHeightM <= 1 ? 'low' : shot.stage.cameraHeightM >= 2 ? 'high' : 'eye'
  s.subject_placement = {
    ...(s.subject_placement || {}),
    x: subjectX(shot.stage.blocking[0]?.position),
  }
  return next
}

/** 参数来源统计：让界面能说清「哪些是规格给的、哪些是默认值」。 */
export function stageSourceSummary(shot: Shot): { spec: number; inferred: number; fallback: number } {
  const values = Object.values(shot.stageSources || {})
  return {
    spec: values.filter(value => value === 'spec').length,
    inferred: values.filter(value => value === 'inferred').length,
    fallback: values.filter(value => value === 'default').length,
  }
}

export function capabilityBadgeClass(capability: string): string {
  if (capability === 'SUPPORTED_FIXED') return 'cap--supported'
  if (capability === 'PARTIAL_FIXED') return 'cap--partial'
  if (capability === 'TEXT_ONLY') return 'cap--text'
  if (capability === 'TEXT_ONLY_HIGH_RISK') return 'cap--risk'
  if (capability === 'UNSUPPORTED') return 'cap--unsupported'
  if (capability === 'POST_ONLY') return 'cap--post'
  return 'cap--text'
}

export function activePrompt(shot: Shot): PromptVersion | null {
  const versions = shot.promptVersions || []
  if (!versions.length) return null
  return versions.find(v => v.id === shot.activePromptVersionId) || versions[versions.length - 1]
}

/**
 * 同源媒体请求不会自动带 Authorization，而 `/api/studio/media/**` 受网关
 * token 保护。这里只把当前会话 token 作为 query 传给同源地址；token 不写进
 * 项目数据，也不会被带到外部域名。
 */
function mediaAuthQuery(): string {
  try {
    const token = sessionStorage.getItem('marguerite.wsToken') || ''
    return token ? `?token=${encodeURIComponent(token)}` : ''
  } catch (error) {
    // F10：同源媒体地址仍可生成（无 token 时由网关 401 明示），但读失败要留痕。
    console.warn('[F10] studio media token unavailable', error)
    return ''
  }
}

export function assetUrl(projectId: string, assetId: string): string {
  return `/api/studio/media/${encodeURIComponent(projectId)}/${encodeURIComponent(assetId)}${mediaAuthQuery()}`
}

/** 审片报告 / 证据帧的同源地址（产物落在项目 review 目录）。 */
export function reviewFileUrl(
  projectId: string,
  assetId: string,
  runDir: string,
  file: string,
): string {
  return `/api/studio/reviews/${encodeURIComponent(projectId)}/${encodeURIComponent(assetId)}/${runDir}/${file}${mediaAuthQuery()}`
}

/** 规格时长 vs 产物时长：差多少就照实说，不四舍五入成「差不多」。 */
export function assetDurationCheck(
  project: StudioProject,
  asset: Asset,
): { specSec: number; actualSec: number; deltaSec: number; mismatch: boolean } | null {
  if (asset.kind !== 'video' || !asset.durationSec) return null
  const shot = project.shots.find(item => item.id === asset.lineage?.shotId)
  const specSec = Number(shot?.stage?.durationSec || 0)
  if (!specSec) return null
  const actualSec = Math.round(Number(asset.durationSec) * 100) / 100
  const deltaSec = Math.round((actualSec - specSec) * 100) / 100
  return { specSec, actualSec, deltaSec, mismatch: Math.abs(deltaSec) > 0.05 }
}

export function signedSeconds(value: number): string {
  const rounded = Math.round(value * 10) / 10
  return `${rounded > 0 ? '+' : ''}${rounded} s`
}

export function formatBytes(bytes: number): string {
  if (!bytes) return '0 B'
  const units = ['B', 'KB', 'MB', 'GB']
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit += 1
  }
  return `${value.toFixed(value >= 10 || unit === 0 ? 0 : 1)} ${units[unit]}`
}

// --------------------------------------------------------------------------- //
// 工单 #38 前端面：重试预算 / 候选对比 / 首尾帧参考 / 版本回滚 / 资产卡
// 全部是从真实项目 JSON 派生的纯函数——后端无新端点时，界面据此显示真值与诚实边界，
// 绝不伪造候选、成本、引用或拦截。
// --------------------------------------------------------------------------- //

/** 本镜的全部生成任务（数组顺序即时间顺序，真实血缘）。 */
export function shotJobs(project: StudioProject, shotId: string): GenerationJob[] {
  return project.jobs.filter(job => job.shotId === shotId)
}

/**
 * 本镜候选成片：血缘指回本镜的视频资产。多次生成/重试自然沉淀为多候选；
 * 排除 `origin: 'frame'`（抽帧产物是图片，不是成片）。
 */
export function shotCandidates(project: StudioProject, shotId: string): Asset[] {
  return project.assets.filter(
    asset => asset.kind === 'video' && asset.lineage?.shotId === shotId && asset.origin !== 'frame',
  )
}

/**
 * 本镜已发生的尝试次数。审计 §4 说明「每次重试是一个新 job」，
 * 所以镜头级尝试数 = 该镜 job 数；无 job 时回落到 0，不猜。
 */
export function shotAttemptCount(project: StudioProject, shotId: string): number {
  return shotJobs(project, shotId).length
}

/** 审片结论排序：PASS 最优，未审片垫底；用于候选对比视图默认排序。 */
const VERDICT_RANK: Record<string, number> = { PASS: 0, RETRY: 2, FAIL: 3 }
export function verdictRank(asset: Asset): number {
  const code = asset.review?.verdict?.code
  if (code && code in VERDICT_RANK) return VERDICT_RANK[code]
  if (asset.review?.status === 'succeeded') return 1 // 审完但结论码不在已知集：中间档
  return 4 // 未审片 / 审片中 / 审片失败
}

export type BudgetStatus = 'unset' | 'ok' | 'warn' | 'exceeded'

export interface BudgetUsage {
  attempts: number
  candidates: number
  /** 后端逐任务台账合计；unknown/缺失记录不会被当作已知 $0。 */
  costUsd: number | null
  /** 已存在 cost 记录的合计（unknown 记录按后端 usd=0 汇总），仅供解释口径。 */
  recordedCostUsd: number | null
  costUnknown: boolean
  costReason: string
  jobsWithoutCostRecord: number
  maxAttempts?: number
  maxCandidates?: number
  maxCostUsd?: number
  overAttempts: boolean
  overCandidates: boolean
  /** 只有成本已知且达到上限才为 true；不可判定不等于未超。 */
  overCost: boolean
  costKnown: boolean
  status: BudgetStatus
}

function capFlag(value: number, cap?: number): { over: boolean; warn: boolean } {
  if (cap === undefined) return { over: false, warn: false }
  if (value >= cap) return { over: true, warn: false }
  return { over: false, warn: value >= cap - 1 }
}

/**
 * 项目快照中的镜头用量（兼容旧调用）。后端 `/budget` 返回的 gate 是重试前的
 * 有效裁决，面板应优先使用它；这里的 capFlag 只是本地快照提示，不是拦截依据。
 */
export function budgetUsage(project: StudioProject, shot: Shot): BudgetUsage {
  const jobs = shotJobs(project, shot.id)
  const attempts = jobs.length
  const candidates = shotCandidates(project, shot.id).length
  const budget = shot.budget || {}
  const a = capFlag(attempts, budget.maxAttempts)
  const c = capFlag(candidates, budget.maxCandidates)
  const costRows = jobs.map(job => job.cost).filter((cost): cost is GenerationJobCost => Boolean(cost && typeof cost === 'object'))
  const missing = jobs.length - costRows.length
  const unpriced = costRows.some(cost => !cost.basis || cost.basis === 'unknown')
  const localUnsettled = costRows.some(cost => cost.priceSource === 'local_free')
  const recorded = costRows.reduce((sum, cost) => {
    const value = typeof cost.usd === 'number' && Number.isFinite(cost.usd) ? cost.usd : 0
    return sum + value
  }, 0)
  const complete = missing === 0 && !unpriced && !localUnsettled && costRows.length === jobs.length
  const costKnown = jobs.length === 0 || complete
  const costUnknown = jobs.length > 0 && !complete
  const costReason = missing > 0
    ? 'usage_unreported'
    : unpriced
      ? 'unpriced'
      : localUnsettled
        ? 'local_free_unsettled'
        : costRows.length === 0 && jobs.length > 0
          ? 'usage_unreported'
          : ''
  const costUsd = costKnown ? recorded : recorded > 0 ? recorded : null
  const overCost = costUsd !== null && budget.maxCostUsd !== undefined && costUsd >= budget.maxCostUsd
  const costWarn = !overCost && costUsd !== null && budget.maxCostUsd !== undefined
    && budget.maxCostUsd - costUsd <= Math.max(0.01, budget.maxCostUsd * 0.1)
  const capsSet =
    budget.maxAttempts !== undefined ||
    budget.maxCandidates !== undefined ||
    budget.maxCostUsd !== undefined
  const exceeded = a.over || c.over || overCost
  const warn = !exceeded && (a.warn || c.warn || costWarn)
  const status: BudgetStatus = !capsSet ? 'unset' : exceeded ? 'exceeded' : warn ? 'warn' : 'ok'
  return {
    attempts,
    candidates,
    costUsd,
    recordedCostUsd: costRows.length ? recorded : null,
    costUnknown,
    costReason,
    jobsWithoutCostRecord: missing,
    maxAttempts: budget.maxAttempts,
    maxCandidates: budget.maxCandidates,
    maxCostUsd: budget.maxCostUsd,
    overAttempts: a.over,
    overCandidates: c.over,
    overCost,
    costKnown,
    status,
  }
}

export interface PromptVersionUsage {
  jobs: number
  candidates: number
  /** 该版本候选的审片结论码（来自真实 asset.review.verdict，供回滚参考历史表现）。 */
  verdicts: string[]
}

/** 某提示词版本关联的真实生成足迹：任务数 / 候选数 / 候选审片结论。 */
export function promptVersionUsage(project: StudioProject, versionId: string): PromptVersionUsage {
  const jobs = project.jobs.filter(job => job.promptVersionId === versionId)
  const assets = project.assets.filter(
    asset => asset.kind === 'video' && asset.lineage?.promptVersionId === versionId,
  )
  const verdicts = Array.from(
    new Set(
      assets
        .map(asset => asset.review?.verdict?.code)
        .filter((code): code is string => Boolean(code)),
    ),
  )
  return { jobs: jobs.length, candidates: assets.length, verdicts }
}

export type AssetCardKind = 'character' | 'location' | 'prop' | 'style'

export interface AssetCard {
  kind: AssetCardKind
  id: string
  name: string
  referenceAssetIds: string[]
  /** 有多少镜头引用了该实体：角色/道具进 shot.characters/props、地点进 shot.locationId、风格进每条提示词。 */
  referenceCount: number
  anchors?: string[]
  /** 风格卡无结构化资产，仅取项目简报文本 → 界面须标注派生来源。 */
  derived?: boolean
}

/**
 * 从连续性契约 + 项目简报派生资产卡（审计 §8：当前无独立风格卡/跨项目库）。
 * 引用计数全部从真实镜头字段算出，不编造跨项目复用数据。
 */
export function deriveAssetCards(project: StudioProject): AssetCard[] {
  const cards: AssetCard[] = []
  const continuity = project.continuity
  for (const character of continuity?.characters || []) {
    cards.push({
      kind: 'character',
      id: character.id,
      name: character.name || character.id,
      referenceAssetIds: character.referenceAssetIds || [],
      referenceCount: project.shots.filter(shot => (shot.characters || []).includes(character.id))
        .length,
      anchors: character.identityAnchors || [],
    })
  }
  for (const location of continuity?.locations || []) {
    cards.push({
      kind: 'location',
      id: location.id,
      name: location.name || location.id,
      referenceAssetIds: location.referenceAssetIds || [],
      referenceCount: project.shots.filter(shot => shot.locationId === location.id).length,
    })
  }
  for (const prop of continuity?.props || []) {
    cards.push({
      kind: 'prop',
      id: prop.id,
      name: prop.name || prop.id,
      referenceAssetIds: prop.referenceAssetIds || [],
      referenceCount: project.shots.filter(shot => (shot.props || []).includes(prop.id)).length,
    })
  }
  // 风格：brief.style 会进每一条编译后的提示词（见 compilePrompt baseBits），
  // 但项目里没有「结构化风格卡资产」——所以这张卡是派生的，引用数取镜头总数并显式标 derived。
  const style = project.brief?.style?.trim()
  cards.push({
    kind: 'style',
    id: 'style:project',
    name: style || '',
    referenceAssetIds: [],
    referenceCount: style ? project.shots.length : 0,
    derived: true,
  })
  return cards
}
