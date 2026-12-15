/**
 * 制片台状态：项目、选中项、保存、生成任务轮询、资产检索。
 *
 * 设计取舍：
 * - **编辑立即生效、保存防抖**（600ms），`baseRevision` 做乐观锁；冲突时拉最新并提示，
 *   不静默覆盖别人的改动。
 * - 生成任务是后端的持久对象；这里只轮询，不维护第二份真相。
 * - 资产检索走后端内容索引（不是文件名过滤），前端不做本地兜底假搜索。
 */
import { computed, ref, watch } from 'vue'
import { defineStore } from 'pinia'
import i18n, { t } from '@/i18n'
import {
  studioApi,
  StudioApiError,
  isRetryableStudioError,
  type StudioRenderResponse,
} from './api'
import {
  budgetResponseStatus,
  emptyOperations,
  normalizeBudgetGate,
  normalizeBudgetResponse,
  normalizeMetricsResponse,
  deriveCostDisplay,
  type OperationsState,
  type StudioBudgetGate,
  type WorkflowRunRequest,
  type WorkflowRunResponse,
} from './operations'
import { buildAcceptanceCase } from './seed'
import {
  activePrompt,
  applyStageToShotPlan,
  compilePrompt,
  createProject as buildProject,
  createScene,
  createShot,
  defaultStage,
  latestJob,
  layoutShotNodes,
  normalizeProject,
  normalizeSequence,
  sequenceClips,
  validateSequence,
  type Asset,
  type CanvasNode,
  type Shot,
  type ShotBudget,
  type StudioProject,
  type VideoCapabilities,
  type WorkflowEdge,
  type WorkflowKind,
  WORKFLOW_KINDS,
  workflowEdgesFor,
  workflowNodeFor,
  workflowStageIndex,
} from './model'
import {
  moveClipBefore,
  moveClipByDelta,
  orderedTrackClips,
  packTrackClips,
  sequenceDuration,
} from './timeline'
import { translateTimeline } from './timelineI18n'
import { translateOperations } from './operationsI18n'

const SAVE_DEBOUNCE_MS = 600
const BOOT_TICK_MS = 1000
const POLL_INTERVAL_MS = 2000
/** 审片轮询间隔（ms）。 */
const REVIEW_POLL_INTERVAL_MS = 3000
/** 序列渲染没有服务端百分比进度，轮询只推进真实状态，不伪造进度条。 */
const RENDER_POLL_INTERVAL_MS = 1500
const RENDER_POLL_MAX_TICKS = 1200
/** 指标/预算是低频账本读数；仅在任务成本抽屉可见且页面可见时轮询。 */
const OPERATIONS_POLL_INTERVAL_MS = 5000
const SEQUENCE_HISTORY_LIMIT = 80
/**
 * 侧车冷启动预算：打包环境首次拉起 Python 侧车要解压/导入依赖，实测 5–15s；
 * 给足 120s，超时才把「未就绪」当成真失败。期间页面显示「正在启动」而不是红字。
 */
const BOOT_TIMEOUT_MS = 120_000
const BOOT_BACKOFF_MS = [800, 1200, 1800, 2500, 3000]

/**
 * 制片台错误文案：按机器可读归因给出下一步。
 *
 * 把所有 501 都说成「侧车未运行」会误导排障：现场可能是
 * 纯 Rust 托管（端点未实现）/ 401（令牌失效）/ 502（侧车超时）三种完全不同的故障。
 */
function studioErrorText(error: unknown): string {
  if (!(error instanceof StudioApiError)) {
    return error instanceof Error ? error.message : String(error)
  }
  // 预算 409 的 message 就是后端 evaluate_retry 的同一原因，不能换成通用 HTTP 文案。
  if (error.backendCode === 'RETRY_BUDGET_EXCEEDED' && error.message) return error.message
  switch (error.code) {
    case 'endpoint_unsupported':
      return t('studio.errors.endpointUnsupported')
    case 'unauthorized':
      return t('studio.errors.unauthorized')
    case 'sidecar_unreachable':
      return t('studio.errors.sidecarUnreachable')
    case 'gateway_unreachable':
      return t('studio.errors.gatewayUnreachable')
    case 'http':
      // 400/422 校验响应的 message/errors 是定位 EDL 问题的关键，不能只显示状态码。
      if ((error.status === 400 || error.status === 422) && error.message) return error.message
      return t('studio.errors.http', { status: error.status })
    default:
      return error.message
  }
}

export type SaveState = 'idle' | 'saving' | 'saved' | 'conflict' | 'error'

function timelineText(key: string, params: Record<string, unknown> = {}): string {
  return translateTimeline(String(i18n.global.locale.value), key, params)
}

const ZERO_TIME = 0

export const useStudioStore = defineStore('studio', () => {
  const project = ref<StudioProject | null>(null)
  const projectList = ref<{ id: string; title: string; revision: number }[]>([])
  const capabilities = ref<VideoCapabilities | null>(null)
  const capabilitiesError = ref('')
  const loading = ref(false)
  const loadError = ref('')
  /** idle → starting（等侧车）→ ready / failed。UI 用它区分「启动中」与「真失败」。 */
  const bootPhase = ref<'idle' | 'starting' | 'ready' | 'failed'>('idle')
  const bootElapsedSec = ref(0)
  const notice = ref('')
  const importWarnings = ref<string[]>([])

  const selectedShotId = ref('')
  const selectedAssetId = ref('')

  const saveState = ref<SaveState>('idle')
  const saveError = ref('')
  /** 409 响应中的服务端当前 revision；供后续比较/显式恢复，不冒充本地基线。 */
  const conflictRevision = ref<number | null>(null)
  /** 冲突前的本地快照；拉取服务端版本时保留，避免未保存修改无处找回。 */
  const conflictDraft = ref<StudioProject | null>(null)
  const generating = ref(false)

  const operations = ref<OperationsState>(emptyOperations())
  const operationsError = ref('')
  const operationsLoading = ref(false)
  const operationsPanelVisible = ref(false)
  const operationsPageVisible = ref(true)
  const inspectorTab = ref('stage')
  const workflowRun = ref<WorkflowRunResponse | null>(null)
  const workflowRunError = ref('')
  const retryRejection = ref<{
    jobId: string
    message: string
    gate: StudioBudgetGate | null
  } | null>(null)
  const retryAuditError = ref('')

  const selectedClipId = ref('')
  const renderState = ref<'idle' | 'queued' | 'running' | 'succeeded' | 'failed' | 'unknown'>('idle')
  const renderJobId = ref('')
  const renderError = ref('')
  const renderAssetId = ref('')
  const renderAttempts = ref(0)
  const renderDurationSec = ref<number | null>(null)
  const renderBytes = ref<number | null>(null)
  const renderSha256 = ref('')
  let renderPollTimer: ReturnType<typeof setTimeout> | null = null
  let renderPollRequest = 0
  let renderPollTicks = 0
  let renderPollProjectId = ''
  let renderPolling = false
  let resolveRenderTerminal: (() => void) | null = null
  const sequenceUndoStack = ref<string[]>([])
  const sequenceRedoStack = ref<string[]>([])
  let sequenceHistoryProjectId = ''
  let sequenceHistoryReady = false

  const searchQuery = ref('')
  const searchResults = ref<{ asset: Asset; score: number; matchedFields: string[] }[]>([])
  const searching = ref(false)
  const searchError = ref('')

  let saveTimer: ReturnType<typeof setTimeout> | null = null
  let pollTimer: ReturnType<typeof setInterval> | null = null
  let reviewTimer: ReturnType<typeof setInterval> | null = null
  let bootTimer: ReturnType<typeof setInterval> | null = null
  /** 每次 boot 自增；旧循环发现令牌变了就退出，避免重试/切项目时两个循环抢写。 */
  let bootToken = 0
  let reviewTargetId = ''
  let baseRevision = 0
  let pendingRevision: number | null = null
  let projectGeneration = 0
  let saveRequest = 0
  let editVersion = 0
  let sequenceGestureActive = false
  let pollInFlight = false
  let pollRequest = 0
  let operationsTimer: ReturnType<typeof setInterval> | null = null
  let operationsInFlight = false
  let operationsRequest = 0
  let deferredGenerationRefresh = false

  const selectedShot = computed<Shot | null>(
    () => project.value?.shots.find(shot => shot.id === selectedShotId.value) || null,
  )

  const selectedAsset = computed<Asset | null>(
    () => project.value?.assets.find(asset => asset.id === selectedAssetId.value) || null,
  )
  const timelineDuration = computed(() => sequenceDuration(project.value?.sequence))
  const selectedClip = computed(() => {
    const clips = sequenceClips(project.value?.sequence)
    return clips.find(clip => clip.id === selectedClipId.value) || null
  })

  const selectedPrompt = computed(() => (selectedShot.value ? activePrompt(selectedShot.value) : null))

  const compiled = computed(() => {
    if (!project.value || !selectedShot.value) return null
    return compilePrompt(
      project.value,
      selectedShot.value,
      selectedShot.value.stage || defaultStage(),
    )
  })

  const activeJobs = computed(
    () =>
      (project.value?.jobs || []).filter(
        job => job.status === 'queued' || job.status === 'running',
      ),
  )

  const shotJob = computed(() =>
    project.value && selectedShot.value ? latestJob(project.value, selectedShot.value.id) : null,
  )

  const operationsStatus = computed(() =>
    budgetResponseStatus(operations.value.gate, operations.value.circuit),
  )

  watch(selectedShotId, (next, previous) => {
    if (next === previous || !operationsPanelVisible.value) return
    // 旧 shot 的 /budget 响应即使晚回也不能写到新 shot 上。
    invalidateOperationsRequests()
    startOperationsPolling()
  })

  function setNotice(message: string) {
    notice.value = message
  }

  // -- 读取 ---------------------------------------------------------------
  async function loadCapabilities() {
    capabilitiesError.value = ''
    try {
      const response = await studioApi.capabilities()
      capabilities.value = response.video
    } catch (error) {
      capabilities.value = null
      capabilitiesError.value = studioErrorText(error)
    }
  }

  async function loadProjectList() {
    try {
      const response = await studioApi.listProjects()
      projectList.value = response.projects
    } catch {
      projectList.value = []
    }
  }

  function sleep(ms: number): Promise<void> {
    return new Promise(resolve => setTimeout(resolve, ms))
  }

  function stopBootClock() {
    if (bootTimer) {
      clearInterval(bootTimer)
      bootTimer = null
    }
  }

  /**
   * 首次进入 /studio 时侧车可能还在冷启动：网关先回 501/502，几秒后才注册路由。
   * 过去这里只试一次，于是「打开早了」会永久停在「当前部署不支持制片台接口」。
   * 现在对可重试的启动期错误做退避重试，直到 ready 或 120s 超时。
   */
  async function boot() {
    const token = ++bootToken
    stopBootClock()
    loading.value = true
    loadError.value = ''
    bootPhase.value = 'starting'
    bootElapsedSec.value = 0
    const startedAt = Date.now()
    bootTimer = setInterval(() => {
      if (bootToken === token) bootElapsedSec.value = Math.floor((Date.now() - startedAt) / BOOT_TICK_MS)
    }, BOOT_TICK_MS)
    let attempt = 0
    try {
      for (;;) {
        if (bootToken !== token) return
        try {
          await Promise.all([loadCapabilities(), loadProjectList()])
          if (projectList.value.length) {
            await openProject(projectList.value[0].id)
          } else {
            await createProject()
          }
          if (bootToken !== token) return
          bootPhase.value = 'ready'
          loadError.value = ''
          return
        } catch (error) {
          if (bootToken !== token) return
          const retryable = isRetryableStudioError(error)
          if (!retryable || Date.now() - startedAt >= BOOT_TIMEOUT_MS) {
            loadError.value = studioErrorText(error)
            bootPhase.value = 'failed'
            return
          }
          const delay = BOOT_BACKOFF_MS[Math.min(attempt, BOOT_BACKOFF_MS.length - 1)]
          attempt += 1
          await sleep(delay)
        }
      }
    } finally {
      if (bootToken === token) {
        loading.value = false
        stopBootClock()
      }
    }
  }

  function resetProjectRequests(): number {
    projectGeneration += 1
    saveRequest += 1
    pollRequest += 1
    pollInFlight = false
    deferredGenerationRefresh = false
    pendingRevision = null
    sequenceGestureActive = false
    selectedClipId.value = ''
    resetSequenceHistory('')
    stopRenderPolling()
    renderState.value = 'idle'
    renderJobId.value = ''
    renderError.value = ''
    renderAssetId.value = ''
    renderAttempts.value = 0
    renderDurationSec.value = null
    renderBytes.value = null
    renderSha256.value = ''
    conflictRevision.value = null
    conflictDraft.value = null
    generating.value = false
    searchQuery.value = ''
    searchResults.value = []
    searching.value = false
    searchError.value = ''
    stopOperationsPolling()
    operationsRequest += 1
    operationsInFlight = false
    operationsLoading.value = false
    operations.value = emptyOperations()
    operationsError.value = ''
    retryRejection.value = null
    retryAuditError.value = ''
    workflowRun.value = null
    workflowRunError.value = ''
    if (saveTimer) {
      clearTimeout(saveTimer)
      saveTimer = null
    }
    stopPolling()
    return projectGeneration
  }

  function isCurrentProject(generation: number, id: string): boolean {
    return generation === projectGeneration && project.value?.id === id
  }

  async function openProject(id: string) {
    const generation = resetProjectRequests()
    const response = await studioApi.getProject(id)
    if (generation !== projectGeneration) return false
    // 历史项目 / 导入规格可能只带部分 stage 字段；不归一化会让 compilePrompt 抛错、
    // 整页落进错误边界（实测 st_df4c53a5d6）。所有入口统一走 normalizeProject。
    project.value = normalizeProject(response.project)
    baseRevision = response.project.revision
    saveState.value = 'idle'
    saveError.value = ''
    conflictRevision.value = null
    conflictDraft.value = null
    selectedAssetId.value = ''
    selectedShotId.value = project.value.shots[0]?.id || ''
    ensureCanvas()
    if (operationsPanelVisible.value) startOperationsPolling()
    return true
  }

  async function createProject(title = t('studio.notice.defaultProjectName')) {
    const generation = resetProjectRequests()
    const response = await studioApi.createProject(title)
    if (generation !== projectGeneration) return null
    project.value = normalizeProject({ ...buildProject(title), ...response.project })
    baseRevision = response.project.revision
    projectList.value = [{ id: response.project.id, title: response.project.title, revision: baseRevision }, ...projectList.value]
    selectedShotId.value = project.value.shots[0]?.id || ''
    saveState.value = 'saved'
    if (operationsPanelVisible.value) startOperationsPolling()
    return project.value
  }

  async function createAcceptanceProject() {
    const generation = resetProjectRequests()
    const response = await studioApi.createProject('10s 渡轮短片（验收）')
    if (generation !== projectGeneration) return null
    const seeded = buildAcceptanceCase()
    const next: StudioProject = {
      ...response.project,
      brief: { ...response.project.brief, ...(seeded.brief as StudioProject['brief']) },
      scenes: seeded.scenes,
      shots: seeded.shots,
    }
    next.canvas = { nodes: [], viewport: { x: 0, y: 0, zoom: 1 } }
    project.value = normalizeProject(next)
    baseRevision = response.project.revision
    selectedShotId.value = seeded.shots[0].id
    ensureCanvas()
    await save()
    return project.value
  }

  async function importSpec(path: string) {
    const generation = resetProjectRequests()
    importWarnings.value = []
    const response = await studioApi.importSpec(path)
    if (generation !== projectGeneration) return null
    project.value = normalizeProject(response.project)
    baseRevision = response.project.revision
    selectedShotId.value = project.value.shots[0]?.id || ''
    selectedAssetId.value = ''
    importWarnings.value = response.warnings
    saveState.value = 'saved'
    ensureCanvas()
    await loadProjectList()
    setNotice(t('studio.notice.specImported', { id: response.project.spec?.specId || path }))
    return response.project
  }

  // -- 编辑 + 防抖保存 -----------------------------------------------------
  function ensureCanvas() {
    const data = project.value
    if (!data) return
    const shotNodes = (data.canvas?.nodes || []).filter(node => node.kind === 'shot')
    if (shotNodes.length !== data.shots.length) {
      // layoutShotNodes 已保留非 shot 节点（model.ts:1057），此处再拼 assetNodes 会让资产翻倍。
      data.canvas = {
        nodes: layoutShotNodes(data),
        viewport: data.canvas?.viewport || { x: 0, y: 0, zoom: 1 },
      }
    }
  }

  /**
   * 高频拖动入口：只改本地 EDL、递增草稿版本，不安排 PUT。
   * Task12 的时间线在 pointermove 中调用；pointerup 后调用 endSequenceGesture()。
   */
  function sequenceSnapshot(sequence: StudioProject['sequence']): string {
    return JSON.stringify({
      tracks: sequence.tracks.map(track => ({
        id: track.id,
        kind: track.kind,
        index: track.index,
        clips: track.clips,
      })),
    })
  }

  function resetSequenceHistory(projectId: string) {
    sequenceHistoryProjectId = projectId
    sequenceUndoStack.value = []
    sequenceRedoStack.value = []
    sequenceHistoryReady = false
  }

  function ensureSequenceHistory() {
    const data = project.value
    if (!data) return
    if (sequenceHistoryProjectId !== data.id) resetSequenceHistory(data.id)
    if (!sequenceHistoryReady) {
      sequenceUndoStack.value = [sequenceSnapshot(data.sequence)]
      sequenceHistoryReady = true
    }
  }

  function previewSequenceMutation(mutator: (sequence: StudioProject['sequence']) => void) {
    if (!project.value || saveState.value === 'conflict') return
    ensureSequenceHistory()
    // 标记为较新的本地编辑，但不安排 debounce；若旧 PUT 此时返回，
    // save() 的 version 分支会保留当前草稿，而不是用响应覆盖拖动中的值。
    sequenceGestureActive = true
    editVersion += 1
    mutator(project.value.sequence)
  }

  /** 手势结束才压栈一次；连续 pointermove 不会产生几十条撤销记录。 */
  function endSequenceGesture(label?: string) {
    if (!project.value) return
    if (sequenceGestureActive) {
      const snapshot = sequenceSnapshot(project.value.sequence)
      if (sequenceUndoStack.value[sequenceUndoStack.value.length - 1] !== snapshot) {
        sequenceUndoStack.value.push(snapshot)
        if (sequenceUndoStack.value.length > SEQUENCE_HISTORY_LIMIT) {
          sequenceUndoStack.value.shift()
        }
        sequenceRedoStack.value = []
      }
    }
    sequenceGestureActive = false
    void label
    touch()
  }

  function commitSequenceMutation(mutator: (sequence: StudioProject['sequence']) => void) {
    if (!project.value || saveState.value === 'conflict') return false
    ensureSequenceHistory()
    const before = sequenceSnapshot(project.value.sequence)
    mutator(project.value.sequence)
    const after = sequenceSnapshot(project.value.sequence)
    if (before === after) return false
    sequenceUndoStack.value.push(after)
    if (sequenceUndoStack.value.length > SEQUENCE_HISTORY_LIMIT) sequenceUndoStack.value.shift()
    sequenceRedoStack.value = []
    touch()
    return true
  }

  function restoreSequenceSnapshot(snapshot: string) {
    const data = project.value
    if (!data || saveState.value === 'conflict') return false
    try {
      const parsed = JSON.parse(snapshot) as StudioProject['sequence']
      if (!Array.isArray(parsed.tracks)) return false
      data.sequence.tracks = parsed.tracks
      return true
    } catch (error) {
      console.error('[studio] sequence snapshot parse failed', error)
      return false
    }
  }

  function undoSequenceEdit(): boolean {
    if (!project.value || saveState.value === 'conflict') return false
    ensureSequenceHistory()
    if (sequenceUndoStack.value.length < 2) return false
    const current = sequenceSnapshot(project.value.sequence)
    sequenceUndoStack.value.pop()
    const previous = sequenceUndoStack.value[sequenceUndoStack.value.length - 1] as string
    sequenceRedoStack.value.push(current)
    if (!restoreSequenceSnapshot(previous)) return false
    touch()
    return true
  }

  function redoSequenceEdit(): boolean {
    if (!project.value || saveState.value === 'conflict') return false
    ensureSequenceHistory()
    const next = sequenceRedoStack.value.pop()
    if (!next) return false
    const current = sequenceSnapshot(project.value.sequence)
    sequenceUndoStack.value.push(current)
    if (!restoreSequenceSnapshot(next)) return false
    touch()
    return true
  }

  function selectSequenceClip(clipId: string) {
    selectedClipId.value = clipId
    const clip = selectedClip.value
    if (clip?.shotId) selectedShotId.value = clip.shotId
    if (clip?.assetId) selectedAssetId.value = clip.assetId
  }

  function reorderSequenceClip(clipId: string, targetId: string, kind: 'video' | 'audio' = 'video') {
    const track = project.value?.sequence.tracks.find(item => item.kind === kind)
    if (!track || !track.clips.some(clip => clip.id === clipId)) return false
    const ordered = orderedTrackClips(track)
    const moved = moveClipBefore(ordered, clipId, targetId)
    const packed = packTrackClips(moved)
    return commitSequenceMutation(sequence => {
      const targetTrack = sequence.tracks.find(item => item.id === track.id)
      if (targetTrack) targetTrack.clips = packed
    })
  }

  function moveSequenceClip(clipId: string, delta: number) {
    const track = project.value?.sequence.tracks.find(item => item.clips.some(clip => clip.id === clipId))
    if (!track) return false
    const ordered = orderedTrackClips(track)
    const moved = moveClipByDelta(ordered, clipId, delta)
    const packed = packTrackClips(moved)
    return commitSequenceMutation(sequence => {
      const targetTrack = sequence.tracks.find(item => item.id === track.id)
      if (targetTrack) targetTrack.clips = packed
    })
  }

  function updateSequenceClip(
    clipId: string,
    patch: Partial<Pick<StudioProject['sequence']['tracks'][number]['clips'][number],
      'sourceIn' | 'sourceOut' | 'duration' | 'enabled' | 'muted' | 'volume' | 'timelineStart'
    >>,
    options: { preview?: boolean; endGesture?: boolean } = {},
  ) {
    const apply = (sequence: StudioProject['sequence']) => {
      const clip = sequenceClips(sequence).find(item => item.id === clipId)
      if (!clip) return
      Object.assign(clip, patch)
      if (patch.sourceIn !== undefined || patch.sourceOut !== undefined) {
        clip.duration = Math.max(ZERO_TIME, clip.sourceOut - clip.sourceIn)
      }
    }
    if (options.preview) {
      previewSequenceMutation(apply)
      if (options.endGesture) endSequenceGesture()
      return true
    }
    return commitSequenceMutation(apply)
  }

  function deleteSequenceClip(clipId: string): boolean {
    return commitSequenceMutation(sequence => {
      for (const track of sequence.tracks) {
        const index = track.clips.findIndex(clip => clip.id === clipId)
        if (index < 0) continue
        track.clips.splice(index, 1)
        track.clips = packTrackClips(orderedTrackClips(track))
      }
    })
  }

  function addAssetToSequence(
    assetId: string,
    kind: 'video' | 'audio',
    decodedDurationSec?: number,
  ): string | null {
    const data = project.value
    const asset = data?.assets.find(item => item.id === assetId)
    if (!data || !asset || !['video', 'image', 'audio'].includes(asset.kind)) return null
    if (kind === 'video' && asset.kind === 'audio') return null
    if (kind === 'audio' && asset.kind !== 'audio') return null
    const track = data.sequence.tracks.find(item => item.kind === kind)
    if (!track) return null
    const id = `clip_${Date.now().toString(36)}_${Math.random().toString(16).slice(2, 7)}`
    const probedDuration = asset.durationSec && asset.durationSec > 0
      ? asset.durationSec
      : decodedDurationSec && decodedDurationSec > 0 && Number.isFinite(decodedDurationSec)
        ? decodedDurationSec
        : null
    // 视频/音频时长未知时不能用 5s 冒充；图片没有时间维度，沿用明确的静帧默认值。
    const duration = asset.kind === 'image' ? 5 : probedDuration
    if (duration === null) return null
    const start = sequenceDuration({ ...data.sequence, tracks: [track] })
    let added = false
    const changed = commitSequenceMutation(sequence => {
      const targetTrack = sequence.tracks.find(item => item.id === track.id)
      if (!targetTrack) return
      targetTrack.clips.push({
        id,
        assetId,
        ...(asset.lineage?.shotId ? { shotId: asset.lineage.shotId } : {}),
        track: targetTrack.id,
        sourceIn: 0,
        sourceOut: duration,
        timelineStart: start,
        duration,
        enabled: true,
        volume: 1,
        muted: kind === 'video' && asset.kind === 'image',
      })
      targetTrack.clips = packTrackClips(orderedTrackClips(targetTrack))
      added = true
    })
    if (!changed) return null
    selectSequenceClip(id)
    return added ? id : null
  }

  /** 显式保存当前 sequence；冲突态也必须先由用户比较/合并，不能直接覆盖。 */
  async function saveSequence(): Promise<boolean> {
    return save()
  }

  function touch() {
    if (!project.value) return
    editVersion += 1
    if (saveState.value === 'conflict') {
      // 冲突后必须由用户显式比较/决定覆盖或另存；普通防抖编辑不得自动重发。
      if (saveTimer) {
        clearTimeout(saveTimer)
        saveTimer = null
      }
      return
    }
    saveState.value = 'idle'
    saveError.value = ''
    if (saveTimer) clearTimeout(saveTimer)
    saveTimer = setTimeout(() => {
      saveTimer = null
      void save()
    }, SAVE_DEBOUNCE_MS)
  }

  async function save(): Promise<boolean> {
    const data = project.value
    if (!data) return false
    if (pendingRevision !== null) return false
    if (saveState.value === 'conflict') return false
    if (saveTimer) {
      clearTimeout(saveTimer)
      saveTimer = null
    }
    const request = ++saveRequest
    const generation = projectGeneration
    const version = editVersion
    const sequenceIssues = validateSequence(data)
    if (sequenceIssues.length) {
      pendingRevision = null
      saveState.value = 'error'
      saveError.value = sequenceIssues
        .slice(0, 3)
        .map(issue => `${issue.code} ${issue.path}: ${issue.message}`)
        .join('；')
      return false
    }
    pendingRevision = data.revision
    conflictRevision.value = null
    conflictDraft.value = null
    saveState.value = 'saving'
    // 场务改动回写到规格 shot_plan（锁契约同步），再落盘。
    for (const shot of data.shots) {
      const nextPlan = applyStageToShotPlan(shot)
      if (nextPlan) shot.plan = nextPlan
    }
    try {
      // 发送 canonical 副本：不带前端兼容/临时字段，也不把 baseRevision 写进项目正文。
      const payload: StudioProject = {
        ...data,
        sequence: normalizeSequence(data.sequence, data.assets, data.shots),
      }
      delete (payload as StudioProject & { edl?: unknown }).edl
      delete (payload as StudioProject & { baseRevision?: unknown }).baseRevision
      const response = await studioApi.saveProject(payload, baseRevision)
      if (request !== saveRequest || generation !== projectGeneration || project.value?.id !== data.id) {
        return false
      }
      pendingRevision = null
      // 选片/处置等专用端点会在 PUT 之外推进 revision 并触发整项目刷新。
      // 若刷新已把 baseRevision 推得更高，这份较旧的 PUT 响应既不能降低基线，
      // 也不能用旧快照覆盖刚落地的新状态（实测会把已选 clip 弹回上一版）。
      if (response.project.revision < baseRevision) {
        if (version !== editVersion) {
          saveState.value = 'idle'
          void save()
        } else {
          saveState.value = 'saved'
        }
        return true
      }
      baseRevision = response.project.revision
      if (version !== editVersion) {
        project.value.revision = response.project.revision
        baseRevision = response.project.revision
        saveState.value = 'idle'
        // 拖动尚未结束：只推进 revision，不用旧响应替换本地草稿，也不发高频 PUT。
        if (!sequenceGestureActive) void save()
        return true
      }
      project.value = normalizeProject(response.project)
      baseRevision = response.project.revision
      saveState.value = 'saved'
      if (deferredGenerationRefresh) {
        deferredGenerationRefresh = false
        void refreshProject()
      }
      return true
    } catch (error) {
      if (request !== saveRequest || generation !== projectGeneration || project.value?.id !== data.id) {
        return false
      }
      pendingRevision = null
      if (error instanceof StudioApiError && error.status === 409) {
        // 先保留本地草稿再拉服务端版本；openProject 会清 conflict 标记，因此最后恢复。
        // project 是 Vue reactive proxy，happy-dom/部分浏览器的 structuredClone
        // 不能直接克隆 proxy；持久化数据本身是 JSON，先序列化再快照。
        const draft = normalizeProject(JSON.parse(JSON.stringify(data)))
        const currentRevision = error.currentRevision
        let reloadError = ''
        try {
          await openProject(data.id)
        } catch (reloadCause) {
          console.error('[studio] reload after conflict failed', reloadCause)
          reloadError = studioErrorText(reloadCause)
        }
        if (project.value?.id === data.id) {
          conflictDraft.value = draft
          conflictRevision.value = currentRevision
          saveState.value = 'conflict'
          const conflictText = currentRevision === null
            ? t('studio.notice.projectConflict')
            : `${t('studio.notice.projectConflict')} (revision ${currentRevision})`
          saveError.value = reloadError ? `${conflictText}；读取服务端版本失败：${reloadError}` : conflictText
        }
      } else {
        saveState.value = 'error'
        const body = error instanceof StudioApiError && error.body && typeof error.body === 'object'
          ? error.body as { errors?: unknown }
          : null
        const details = Array.isArray(body?.errors)
          ? body.errors.filter((item): item is string => typeof item === 'string').slice(0, 3)
          : []
        saveError.value = details.length
          ? `${studioErrorText(error)}：${details.join('；')}`
          : studioErrorText(error)
      }
      return false
    }
  }

  // -- 剧本 / 镜头 ---------------------------------------------------------
  function addScene() {
    const data = project.value
    if (!data) return
    const scene = createScene(data.scenes.length + 1)
    data.scenes.push(scene)
    const shot = createShot(scene.id, data.shots.length + 1)
    scene.shotIds = [shot.id]
    data.shots.push(shot)
    selectedShotId.value = shot.id
    ensureCanvas()
    touch()
  }

  function addShot(sceneId: string) {
    const data = project.value
    if (!data) return
    const scene = data.scenes.find(item => item.id === sceneId)
    if (!scene) return
    const shot = createShot(sceneId, data.shots.length + 1)
    data.shots.push(shot)
    scene.shotIds.push(shot.id)
    selectedShotId.value = shot.id
    ensureCanvas()
    touch()
  }

  /**
   * 画布 AI 面板的「说一句 → 节点长出来」落点。
   * 只做真实的项目写入：新镜头进 scenes.shotIds + shots，重建画布节点，交给既有防抖保存。
   * 不伪造占位资产，也不假装已生成。
   */
  function createShotsFromBrief(
    specs: { title: string; action?: string }[],
    sceneId?: string,
  ): Shot[] {
    const data = project.value
    if (!data || !specs.length) return []
    const selectedSceneId = data.shots.find(shot => shot.id === selectedShotId.value)?.sceneId
    let scene =
      (sceneId ? data.scenes.find(item => item.id === sceneId) : undefined) ||
      (selectedSceneId ? data.scenes.find(item => item.id === selectedSceneId) : undefined) ||
      data.scenes[0]
    if (!scene) {
      scene = createScene(data.scenes.length + 1)
      data.scenes.push(scene)
    }
    const created: Shot[] = []
    for (const spec of specs.slice(0, 20)) {
      const shot = createShot(scene.id, data.shots.length + 1)
      const title = spec.title.trim()
      const action = (spec.action ?? spec.title).trim()
      shot.title = title.slice(0, 80) || shot.title
      shot.action = action
      data.shots.push(shot)
      scene.shotIds.push(shot.id)
      created.push(shot)
    }
    if (created.length) {
      selectedShotId.value = created[0].id
      ensureCanvas()
      touch()
    }
    return created
  }

  function patchShot(shotId: string, patch: Partial<Shot>) {
    const shot = project.value?.shots.find(item => item.id === shotId)
    if (!shot) return
    Object.assign(shot, patch)
    touch()
  }

  function patchStage(shotId: string, patch: Record<string, unknown>) {
    const shot = project.value?.shots.find(item => item.id === shotId)
    if (!shot) return
    shot.stage = { ...shot.stage, ...patch } as Shot['stage']
    shot.status = shot.promptVersions.length ? shot.status : 'draft'
    touch()
  }

  // -- 工单 #38 前端面：重试预算 / 参考声明 / 版本回滚 ----------------------
  /** 设定/清除本镜重试预算上限；后端 budget_of/evaluate_retry 会消费这些字段。 */
  function setShotBudget(shotId: string, budget: ShotBudget) {
    patchShot(shotId, { budget } as Partial<Shot>)
  }

  /** 声明本镜参考资产（角色/场景/风格图）。多图进 provider 请求待后端接线。 */
  function setShotReferences(shotId: string, ids: string[]) {
    patchShot(shotId, { referenceAssetIds: ids } as Partial<Shot>)
  }

  /**
   * 回滚提示词：把镜头 activePromptVersionId 指回历史版本并立即落盘。
   * 后端无「激活旧版本」端点，但 activePromptVersionId 是整份项目 PUT 里被校验并保留的
   * 字段（studio.py validate_project），所以这条是真实的可逆动作——生成时会取
   * activePrompt(shot) 的文本，指回旧版即让旧提示词重新「算数」。
   */
  async function activatePromptVersion(shotId: string, versionId: string): Promise<boolean> {
    const data = project.value
    const shot = data?.shots.find(item => item.id === shotId)
    if (!data || !shot) return false
    const version = shot.promptVersions.find(item => item.id === versionId)
    if (!version) return false
    shot.activePromptVersionId = version.id
    if (shot.status === 'draft') shot.status = 'prompted'
    touch()
    const ok = await save()
    if (ok) setNotice(t('studio.notice.promptSaved', { version: version.version }))
    return ok
  }

  /**
   * 恢复镜头配置：把某个提示词版本保存的 stage 快照写回 shot.stage，并激活该版本。
   * 版本快照即保存那一刻的虚拟场务参数（PromptVersion.params），所以这是真实可逆的编辑。
   */
  async function rollbackShotStage(shotId: string, versionId: string): Promise<boolean> {
    const data = project.value
    const shot = data?.shots.find(item => item.id === shotId)
    if (!data || !shot) return false
    const version = shot.promptVersions.find(item => item.id === versionId)
    if (!version || !version.params) return false
    shot.stage = { ...version.params }
    shot.activePromptVersionId = version.id
    touch()
    const ok = await save()
    if (ok) setNotice(t('studio.notice.promptSaved', { version: version.version }))
    return ok
  }

  // -- 流程编排 -----------------------------------------------------------
  /** 保证全部阶段节点都落库，返回该镜头的确定性节点表。 */
  function ensureWorkflowNodes(shotId: string): { kind: WorkflowKind; id: string }[] {
    const data = project.value
    if (!data) return []
    if (!data.workflow) data.workflow = { nodes: [], edges: [] }
    for (const kind of WORKFLOW_KINDS) {
      const exists = data.workflow.nodes.some(
        node => node.shotId === shotId && node.kind === kind,
      )
      if (!exists) data.workflow.nodes.push(workflowNodeFor(data, shotId, kind))
    }
    return WORKFLOW_KINDS.map(kind => ({
      kind,
      id: workflowNodeFor(data, shotId, kind).id,
    }))
  }

  /** 标准链路：剧本 → 镜头 → 提示词 → 连续性 → 声音 → 生成 → 资产 → 审片 → 画布。 */
  function planWorkflow(scope: 'shot' | 'all' = 'shot') {
    const data = project.value
    if (!data) return 0
    const shotIds = scope === 'all' ? data.shots.map(shot => shot.id) : [selectedShotId.value]
    const targets = shotIds.filter(Boolean)
    if (!targets.length) return 0
    data.workflow ||= { nodes: [], edges: [] }
    const targetNodeIds = new Set<string>()
    for (const shotId of targets) {
      for (const node of ensureWorkflowNodes(shotId)) targetNodeIds.add(node.id)
    }
    // 重新规划只替换目标镜头的边，其他镜头的手工连线保持不动。
    data.workflow.edges = (data.workflow.edges || []).filter(
      edge => !targetNodeIds.has(edge.from) && !targetNodeIds.has(edge.to),
    )
    let added = 0
    for (const shotId of targets) {
      const nodes = ensureWorkflowNodes(shotId)
      for (let index = 1; index < nodes.length; index += 1) {
        data.workflow.edges.push({ from: nodes[index - 1].id, to: nodes[index].id })
        added += 1
      }
    }
    touch()
    setNotice(
      t('studio.workflow.planDone', {
        shots: targets.length,
        edges: added,
      }),
    )
    return added
  }

  function connectWorkflow(from: string, to: string): boolean {
    const data = project.value
    if (!data || !from || !to || from === to) return false
    data.workflow ||= { nodes: [], edges: [] }
    if (data.workflow.edges.some(edge => edge.from === from && edge.to === to)) {
      setNotice(t('studio.workflow.edgeExists'))
      return false
    }
    const fromNode = data.workflow.nodes.find(node => node.id === from)
    const toNode = data.workflow.nodes.find(node => node.id === to)
    if (!fromNode || !toNode) return false
    if (!fromNode.shotId || fromNode.shotId !== toNode.shotId) {
      setNotice(t('studio.workflow.crossShot'))
      return false
    }
    if (workflowStageIndex(fromNode.kind) >= workflowStageIndex(toNode.kind)) {
      // 固定阶段顺序同时也是无环约束：只允许上游指向下游。
      setNotice(t('studio.workflow.forwardOnly'))
      return false
    }
    data.workflow.edges.push({ from, to })
    touch()
    setNotice(t('studio.workflow.edgeAdded'))
    return true
  }

  function disconnectWorkflow(from: string, to: string) {
    const data = project.value
    if (!data?.workflow) return
    data.workflow.edges = data.workflow.edges.filter(
      edge => !(edge.from === from && edge.to === to),
    )
    touch()
  }

  function clearWorkflow(shotId = selectedShotId.value) {
    const data = project.value
    if (!data?.workflow || !shotId) return
    const nodeIds = new Set(ensureWorkflowNodes(shotId).map(node => node.id))
    data.workflow.edges = data.workflow.edges.filter(
      edge => !nodeIds.has(edge.from) && !nodeIds.has(edge.to),
    )
    touch()
    setNotice(t('studio.workflow.cleared'))
  }

  function workflowEdges(shotId = selectedShotId.value): WorkflowEdge[] {
    return project.value && shotId ? workflowEdgesFor(project.value, shotId) : []
  }

  // -- 指标 / 成本 / 预算 / workflow run -----------------------------------
  function stopOperationsPolling() {
    if (operationsTimer) {
      clearInterval(operationsTimer)
      operationsTimer = null
    }
  }

  function startOperationsPolling() {
    stopOperationsPolling()
    if (!operationsPanelVisible.value || !operationsPageVisible.value || !project.value) return
    void refreshOperations()
    operationsTimer = setInterval(() => {
      void refreshOperations()
    }, OPERATIONS_POLL_INTERVAL_MS)
  }

  function setOperationsPanelVisible(visible: boolean) {
    operationsPanelVisible.value = visible
    if (visible) startOperationsPolling()
    else stopOperationsPolling()
  }

  function setOperationsPageVisible(visible: boolean) {
    operationsPageVisible.value = visible
    if (visible) startOperationsPolling()
    else {
      stopOperationsPolling()
      invalidateOperationsRequests()
    }
  }

  /** 镜头切换/预算面板重新可见时作废旧请求，避免旧 shot 的 gate 回写。 */
  function invalidateOperationsRequests() {
    operationsRequest += 1
    operationsInFlight = false
  }

  /**
   * 两个端点并行读取；任一失败都保留上一次真实值并显示错误，不用本地估算覆盖。
   * 请求带 project generation + request id，切项目/旧响应回写不会污染新项目。
   */
  async function refreshOperations(): Promise<boolean> {
    const data = project.value
    if (!data || operationsInFlight) return false
    const generation = projectGeneration
    const request = ++operationsRequest
    operationsInFlight = true
    operationsLoading.value = true
    operationsError.value = ''
    const shotId = selectedShotId.value
    try {
      const [metricsResult, budgetResult] = await Promise.allSettled([
        studioApi.getMetrics(data.id),
        studioApi.getBudget(data.id, shotId),
      ])
      if (
        request !== operationsRequest
        || generation !== projectGeneration
        || !isCurrentProject(generation, data.id)
      ) return false
      const previous = operations.value
      const next = emptyOperations()
      let costBasis: string[] = []
      let costTotalJobs: number | null = null
      let costLocalFreeJobs = 0
      if (metricsResult.status === 'fulfilled') {
        const normalized = normalizeMetricsResponse(metricsResult.value)
        next.metrics = normalized.metrics
        next.cost = normalized.cost
        next.costDisplay = normalized.costDisplay
        next.tokenUsage = normalized.tokenUsage
        next.notes = normalized.notes
        next.budget = normalized.budget
        costBasis = normalized.metrics?.generationCost.basis || []
        costTotalJobs = normalized.metrics?.jobs.total ?? null
        costLocalFreeJobs = data.jobs.filter(job => job.cost?.priceSource === 'local_free').length
      } else {
        operationsError.value = studioErrorText(metricsResult.reason)
      }
      if (budgetResult.status === 'fulfilled') {
        const normalized = normalizeBudgetResponse(budgetResult.value)
        next.budget = normalized.budget ?? next.budget
        next.gate = normalized.gate
        next.circuit = normalized.circuit
        next.ledger = normalized.ledger
        next.providerError = normalized.providerError
        next.shotId = normalized.shotId || shotId
        if (normalized.cost) {
          next.cost = normalized.cost
          next.costDisplay = deriveCostDisplay({
            spentUsd: normalized.cost.spentUsd,
            jobsWithoutCostRecord: normalized.cost.jobsWithoutCostRecord,
            basis: costBasis,
            totalJobs: costTotalJobs,
            localFreeJobs: costLocalFreeJobs,
            hasReport: true,
          })
        }
      } else {
        const message = studioErrorText(budgetResult.reason)
        operationsError.value = operationsError.value
          ? `${operationsError.value}；${message}`
          : message
      }
      if (metricsResult.status === 'rejected') {
        next.metrics = previous.metrics
        next.tokenUsage = previous.tokenUsage
        next.notes = previous.notes
        costBasis = previous.costDisplay.basis
        costTotalJobs = previous.metrics?.jobs.total ?? null
        costLocalFreeJobs = data.jobs.filter(job => job.cost?.priceSource === 'local_free').length
        if (!next.cost) {
          next.cost = previous.cost
          next.costDisplay = previous.costDisplay
        }
      }
      if (budgetResult.status === 'rejected') {
        next.budget = next.budget ?? previous.budget
        next.gate = previous.gate
        next.circuit = previous.circuit
        next.ledger = previous.ledger
        next.shotId = previous.shotId
      }
      operations.value = next
      return metricsResult.status === 'fulfilled' && budgetResult.status === 'fulfilled'
    } finally {
      if (request === operationsRequest) {
        operationsInFlight = false
        operationsLoading.value = false
      }
    }
  }

  async function startWorkflowRun(shotId = selectedShotId.value): Promise<WorkflowRunResponse | null> {
    const data = project.value
    if (!data) return null
    const payload: WorkflowRunRequest = shotId ? { shots: [shotId] } : {}
    workflowRunError.value = ''
    try {
      const response = await studioApi.runWorkflow(data.id, payload)
      workflowRun.value = response
      setNotice(translateOperations(
        String(i18n.global.locale.value),
        'workflowAccepted',
        { id: response.runId, status: response.status },
      ))
      return response
    } catch (error) {
      workflowRunError.value = studioErrorText(error)
      setNotice(workflowRunError.value)
      return null
    }
  }

  // -- 提示词 / 生成 -------------------------------------------------------
  async function savePromptVersion(note = '', textOverride?: string) {
    const data = project.value
    const shot = selectedShot.value
    const result = compiled.value
    if (!data || !shot || !result) return false
    const generation = projectGeneration
    try {
      const response = await studioApi.savePrompt(data.id, shot.id, {
        text: (textOverride || '').trim() || result.text,
        params: shot.stage,
        note,
        lang: 'en',
      })
      if (!isCurrentProject(generation, data.id)) return false
      project.value = normalizeProject(response.project)
      baseRevision = response.project.revision
      saveState.value = 'saved'
      setNotice(t('studio.notice.promptSaved', { version: response.version.version }))
      return true
    } catch (error) {
      if (!isCurrentProject(generation, data.id)) return false
      saveError.value = studioErrorText(error)
      return false
    }
  }

  async function generate(shotId = selectedShotId.value) {
    const data = project.value
    const shot = data?.shots.find(item => item.id === shotId)
    if (!data || !shot) return false
    // 能力门禁：没有可用的视频 provider 时后端仍会收下 job，于是同屏出现
    // 「Submitted generation job …」与「Generation unavailable」（2026-11-17 真机复现，
    // 审计 P0-3）。提交前先拦，并复用能力横幅的同一句原因，避免两个真相源。
    const cap = capabilities.value
    if (cap && !cap.available) {
      setNotice(t('studio.view.generationUnavailable'))
      return false
    }
    const version = activePrompt(shot)
    if (!version) {
      setNotice(t('studio.notice.promptRequired'))
      return false
    }
    generating.value = true
    const generation = projectGeneration
    try {
      const response = await studioApi.createJob(data.id, shot.id, version.id)
      if (!isCurrentProject(generation, data.id)) return false
      const index = data.jobs.findIndex(job => job.id === response.job.id)
      if (index >= 0) data.jobs[index] = response.job
      else data.jobs.push(response.job)
      shot.currentJobId = response.job.id
      shot.status = 'generating'
      startPolling()
      setNotice(t('studio.notice.jobSubmitted', { id: response.job.id }))
      return true
    } catch (error) {
      if (!isCurrentProject(generation, data.id)) return false
      console.warn('[F10] swallowed error at webui/src/studio/store.ts:337', error)
      setNotice(studioErrorText(error))
      return false
    } finally {
      if (generation === projectGeneration) generating.value = false
    }
  }

  async function retry(
    jobId: string,
    options: { force?: boolean; operator?: string } = {},
  ): Promise<boolean> {
    let data = project.value
    if (!data) return false
    const generation = projectGeneration
    const editVersionAtStart = editVersion
    const force = options.force === true
    const operator = (options.operator || '').trim()
    if (force && !operator) {
      retryAuditError.value = translateOperations(
        String(i18n.global.locale.value), 'operatorRequired',
      )
      operationsPanelVisible.value = true
      return false
    }
    retryAuditError.value = ''
    try {
      // 普通重试不带 force；只有用户在拒绝面板明确确认后才进入 force 分支。
      const response = await studioApi.retryJob(jobId, data.id, force ? { force: true } : {})
      if (!isCurrentProject(generation, data.id)) return false
      const index = data.jobs.findIndex(job => job.id === response.job.id)
      if (index >= 0) data.jobs[index] = response.job
      else data.jobs.push(response.job)
      const shot = data.shots.find(item => item.id === response.job.shotId)
      if (shot) {
        shot.currentJobId = response.job.id
        shot.status = 'generating'
      }
      if (force) {
        const gate = retryRejection.value?.gate
          || normalizeBudgetGate(response.job.budgetGate)
          || operations.value.gate
        if (!gate) {
          // 没有拒绝快照就不能宣称审计完整；任务已由后端接受，必须如实提示补记失败。
          retryAuditError.value = translateOperations(
            String(i18n.global.locale.value), 'auditGateMissing',
          )
        } else if (editVersion !== editVersionAtStart || sequenceGestureActive) {
          retryAuditError.value = translateOperations(
            String(i18n.global.locale.value), 'auditSaveFailed',
          )
        } else {
          try {
            // retry 端点已在锁内推进 revision；先读回最新项目，避免用旧 baseRevision
            // 把审计 PUT 打成 409，或用重试前快照覆盖服务端刚创建的 job。
            const fresh = await studioApi.getProject(data.id)
            if (!isCurrentProject(generation, data.id)) return false
            const refreshed = normalizeProject(fresh.project)
            project.value = refreshed
            baseRevision = fresh.project.revision
            data = refreshed
            const snapshot = JSON.parse(JSON.stringify(gate)) as StudioBudgetGate
            data.budgetOverrides = [
              ...(Array.isArray(data.budgetOverrides) ? data.budgetOverrides : []),
              {
                jobId,
                newJobId: response.job.id,
                operator,
                operatorSource: 'declared-local',
                at: new Date().toISOString(),
                gate: snapshot.raw,
                budget: snapshot.budget?.raw ?? null,
                revision: data.revision,
              },
            ]
            const saved = await save()
            if (!saved) {
              retryAuditError.value = translateOperations(
                String(i18n.global.locale.value), 'auditSaveFailed',
              )
            }
          } catch {
            retryAuditError.value = translateOperations(
              String(i18n.global.locale.value), 'auditSaveFailed',
            )
          }
        }
      }
      retryRejection.value = null
      startPolling()
      void refreshOperations()
      setNotice(t('studio.notice.retryQueued'))
      return true
    } catch (error) {
      if (!isCurrentProject(generation, data.id)) return false
      console.warn('[F10] retry failed', error)
      const gate = error instanceof StudioApiError ? normalizeBudgetGate(error.budgetGate) : null
      const message = studioErrorText(error)
      if (error instanceof StudioApiError && error.backendCode === 'RETRY_BUDGET_EXCEEDED') {
        retryRejection.value = { jobId, message, gate }
        operationsPanelVisible.value = true
      }
      setNotice(message)
      return false
    }
  }

  function stopGenerationPolling() {
    if (pollTimer) {
      clearInterval(pollTimer)
      pollTimer = null
    }
  }

  function stopPolling() {
    stopGenerationPolling()
    stopReviewPolling()
  }

  function startPolling() {
    stopGenerationPolling()
    pollTimer = setInterval(() => {
      void pollOnce()
    }, POLL_INTERVAL_MS)
  }

  async function pollOnce() {
    const data = project.value
    if (!data || pollInFlight) return
    const generation = projectGeneration
    const request = ++pollRequest
    const version = editVersion
    const running = activeJobs.value
    if (!running.length) {
      stopGenerationPolling()
      return
    }
    pollInFlight = true
    try {
      let changed = false
      for (const job of running) {
        try {
          const response = await studioApi.getJob(job.id, data.id)
          if (request !== pollRequest || !isCurrentProject(generation, data.id)) return
          const index = data.jobs.findIndex(item => item.id === job.id)
          if (index >= 0) {
            const current = data.jobs[index]
            if (current.status === 'succeeded' || current.status === 'failed' || current.status === 'interrupted') continue
            data.jobs[index] = response.job
            changed = true
          }
        } catch {
          if (request !== pollRequest || !isCurrentProject(generation, data.id)) return
          console.warn('[F10] swallowed error at webui/src/studio/store.ts:396')
          // 单次查询失败不打断其它任务
        }
      }
      if (request !== pollRequest || !isCurrentProject(generation, data.id) || !changed) return
      const finished = data.jobs.some(
        job =>
          (job.status === 'succeeded' || job.status === 'failed' || job.status === 'interrupted') &&
          running.some(active => active.id === job.id),
      )
      if (!finished) return
      if (version !== editVersion) {
        deferredGenerationRefresh = true
        return
      }
      // 任务终态会改写资产/事件链，重新拉一次整份项目（单一真相在后端）
      try {
        const fresh = await studioApi.getProject(data.id)
        if (request !== pollRequest || !isCurrentProject(generation, data.id)) return
        if (version !== editVersion) {
          deferredGenerationRefresh = true
          return
        }
        project.value = normalizeProject(fresh.project)
        baseRevision = fresh.project.revision
      } catch {
        if (request !== pollRequest || !isCurrentProject(generation, data.id)) return
        console.warn('[F10] swallowed error at webui/src/studio/store.ts:412')
        /* 保持现状 */
      }
      if (!activeJobs.value.length) stopGenerationPolling()
    } finally {
      if (request === pollRequest) pollInFlight = false
    }
  }

  // -- 审片 / 处置 / 首帧 --------------------------------------------------
  async function refreshProject() {
    const data = project.value
    if (!data) return
    const generation = projectGeneration
    const version = editVersion
    const fresh = await studioApi.getProject(data.id)
    if (!isCurrentProject(generation, data.id)) return
    if (version !== editVersion) {
      deferredGenerationRefresh = true
      return
    }
    project.value = normalizeProject(fresh.project)
    baseRevision = fresh.project.revision
  }

  function stopReviewPolling() {
    if (reviewTimer) {
      clearInterval(reviewTimer)
      reviewTimer = null
    }
    reviewTargetId = ''
  }

  function startReviewPolling(assetId: string) {
    reviewTargetId = assetId
    if (reviewTimer) return
    reviewTimer = setInterval(() => {
      void pollReview()
    }, REVIEW_POLL_INTERVAL_MS)
  }

  async function pollReview() {
    const data = project.value
    if (!data) return
    const generation = projectGeneration
    try {
      const fresh = await studioApi.getProject(data.id)
      if (!isCurrentProject(generation, data.id)) return
      const before = data.assets.find(item => item.id === reviewTargetId)?.review
      const after = fresh.project.assets.find(item => item.id === reviewTargetId)?.review
      const changed =
        (after?.status || '') !== (before?.status || '') ||
        (after?.finishedAt || '') !== (before?.finishedAt || '')
      if (changed) {
        project.value = normalizeProject(fresh.project)
        baseRevision = fresh.project.revision
        if (after?.status === 'succeeded') {
          setNotice(
            t('studio.notice.reviewDone', { verdict: after.verdict?.code || t('studio.notice.verdictFallback') }),
          )
        }
        if (after?.status === 'failed') {
          setNotice(after.error || t('studio.notice.reviewFailed'))
        }
      }
      if ((after?.status || '') !== 'running') stopReviewPolling()
    } catch {
      console.warn('[F10] swallowed error at webui/src/studio/store.ts:467')
      // 单次查询失败不终止轮询
    }
  }

  async function runReview(assetId = selectedAssetId.value) {
    const data = project.value
    if (!data || !assetId) return false
    const generation = projectGeneration
    try {
      await studioApi.startReview(data.id, assetId, data.spec?.path || '')
      if (!isCurrentProject(generation, data.id)) return false
      const asset = data.assets.find(item => item.id === assetId)
      if (asset) asset.review = { ...(asset.review || {}), status: 'running' }
      startReviewPolling(assetId)
      setNotice(t('studio.notice.reviewStarted'))
      return true
    } catch (error) {
      if (!isCurrentProject(generation, data.id)) return false
      console.warn('[F10] swallowed error at webui/src/studio/store.ts:482', error)
      setNotice(studioErrorText(error))
      return false
    }
  }

  /**
   * 当前启用的视频 EDL clips，按时间线顺序返回。Task11 可直接消费同一结构；
   * 现有画布 assemble 仍保留自己的临时排序，不在本任务改写其 UI 行为。
   */
  function enabledSequenceClips() {
    return sequenceClips(project.value?.sequence)
      .filter(clip => clip.enabled && clip.track)
      .slice()
      .sort((a, b) => a.timelineStart - b.timelineStart)
  }

  /** 真实 MP4 拼接：顺序与选段由画布决定，后端 ffmpeg 落盘后刷新资产库。 */
  async function renderAssembly(items: { shotId: string; assetId: string }[]): Promise<Asset | null> {
    const data = project.value
    if (!data || !items.length) return null
    const generation = projectGeneration
    try {
      const response = await studioApi.assemble(data.id, items)
      if (!isCurrentProject(generation, data.id)) return null
      await refreshProject()
      if (!isCurrentProject(generation, data.id)) return null
      const fresh = project.value?.assets.find(asset => asset.id === response.asset.id)
      setNotice(t('studio.notice.assemblyDone', { id: response.asset.id }))
      return fresh || response.asset
    } catch (error) {
      if (!isCurrentProject(generation, data.id)) return null
      console.warn('[F10] swallowed error at webui/src/studio/store.ts renderAssembly', error)
      setNotice(studioErrorText(error))
      return null
    }
  }

  async function importProjectAsset(
    path: string,
    kind: 'video' | 'image' | 'audio',
  ): Promise<Asset | null> {
    const data = project.value
    if (!data || !path.trim()) return null
    // 导入端点会独立推进 revision；先把本地 EDL 落盘，再刷新，避免整项目回读覆盖草稿。
    if (!(await saveSequence())) return null
    const generation = projectGeneration
    try {
      const response = await studioApi.importAsset(data.id, path.trim(), kind)
      if (!isCurrentProject(generation, data.id)) return null
      await refreshProject()
      return response.asset
    } catch (error) {
      if (isCurrentProject(generation, data.id)) renderError.value = studioErrorText(error)
      return null
    }
  }

  function stopRenderPolling() {
    renderPollRequest += 1
    if (renderPollTimer) {
      clearTimeout(renderPollTimer)
      renderPollTimer = null
    }
    renderPolling = false
    resolveRenderTerminal?.()
    resolveRenderTerminal = null
  }

  function waitForRenderTerminal(): Promise<void> {
    if (['succeeded', 'failed', 'unknown'].includes(renderState.value)) return Promise.resolve()
    return new Promise(resolve => { resolveRenderTerminal = resolve })
  }

  function applyRenderResponse(response: StudioRenderResponse, projectId: string): boolean {
    const data = project.value
    if (!data || data.id !== projectId) return false
    const job = response.renderJob || response.job
    if (!job) {
      renderState.value = 'unknown'
      renderError.value = timelineText('studio.timeline.renderJobMissing')
      return true
    }
    renderJobId.value = job.id
    renderAttempts.value = Number(job.attempts) || ZERO_TIME
    renderDurationSec.value = typeof job.durationSec === 'number'
      ? job.durationSec
      : (typeof response.durationSec === 'number' ? response.durationSec : null)
    renderBytes.value = typeof job.bytes === 'number' ? job.bytes : null
    renderSha256.value = typeof job.sha256 === 'string' ? job.sha256 : ''
    if (job.status === 'queued' || job.status === 'running') {
      renderState.value = job.status
      renderError.value = ''
      return false
    }
    resolveRenderTerminal?.()
    resolveRenderTerminal = null
    if (job.status === 'failed' || job.status === 'interrupted') {
      renderState.value = 'failed'
      renderError.value = [job.errorCode, job.errorMessage].filter(Boolean).join(' · ')
        || timelineText('studio.timeline.renderFailedUnknown')
      return true
    }
    if (job.status === 'succeeded') {
      const asset = response.asset
      const assetId = asset?.id || job.assetId || ''
      // 只有后端回读为 ready 的真实资产才可播放；job 状态本身不是媒体存在的证据。
      if (!asset || asset.status !== 'ready' || !assetId) {
        renderState.value = 'unknown'
        renderError.value = timelineText('studio.timeline.renderAssetNotReady')
        return true
      }
      if (!data.assets.some(item => item.id === asset.id)) data.assets.push(asset)
      renderAssetId.value = asset.id
      renderDurationSec.value = typeof asset.durationSec === 'number'
        ? asset.durationSec
        : renderDurationSec.value
      renderBytes.value = asset.bytes ?? renderBytes.value
      renderSha256.value = asset.sha256 || renderSha256.value
      renderState.value = 'succeeded'
      renderError.value = ''
      selectedAssetId.value = asset.id
      setNotice(t('studio.notice.sequenceRenderDone', { id: asset.id }))
      return true
    }
    renderState.value = 'unknown'
    renderError.value = timelineText('studio.timeline.renderUnknownStatus', { status: String(job.status) })
    return true
  }

  async function pollRender(projectId = renderPollProjectId, renderId = renderJobId.value) {
    if (!projectId || !renderId || renderPolling) return
    const request = ++renderPollRequest
    const generation = projectGeneration
    renderPolling = true
    try {
      while (request === renderPollRequest && generation === projectGeneration) {
        if (renderPollTicks >= RENDER_POLL_MAX_TICKS) {
          renderState.value = 'unknown'
          renderError.value = timelineText('studio.timeline.renderPollTimeout')
          stopRenderPolling()
          return
        }
        renderPollTicks += 1
        try {
          const response = await studioApi.getRender(projectId, renderId)
          if (request !== renderPollRequest || generation !== projectGeneration) return
          const terminal = applyRenderResponse(response, projectId)
          if (terminal) {
            stopRenderPolling()
            return
          }
        } catch (error) {
          if (request !== renderPollRequest || generation !== projectGeneration) return
          // 单次轮询失败不等于 ffmpeg 失败；持续重试到预算上限，并把原因显示出来。
          renderError.value = studioErrorText(error)
        }
        await new Promise<void>(resolve => {
          renderPollTimer = setTimeout(resolve, RENDER_POLL_INTERVAL_MS)
        })
      }
    } finally {
      if (request === renderPollRequest) renderPolling = false
    }
  }

  function beginRenderPolling(projectId: string, renderId: string) {
    stopRenderPolling()
    renderPollProjectId = projectId
    renderPollTicks = 0
    renderPolling = false
    void pollRender(projectId, renderId)
  }

  async function renderSequence(): Promise<Asset | null> {
    const data = project.value
    if (!data) return null
    const generation = projectGeneration
    const editVersionAtStart = editVersion
    renderError.value = ''
    renderAssetId.value = ''
    const saved = await saveSequence()
    if (!saved || !isCurrentProject(generation, data.id)) {
      if (!renderError.value) renderError.value = saveError.value || timelineText('studio.timeline.renderSaveFirst')
      renderState.value = 'failed'
      return null
    }
    // save() 成功后会用服务端响应替换 project；必须重新读取，不能拿保存前的
    // 旧 data/revision 提交渲染，否则可能乐观锁冲突或导出旧 EDL。
    const current = project.value
    if (!current || current.id !== data.id) return null
    if (editVersion !== editVersionAtStart || sequenceGestureActive) {
      renderState.value = 'failed'
      renderError.value = timelineText('studio.timeline.renderEditedDuringSave')
      return null
    }
    const sequence = normalizeSequence(current.sequence, current.assets, current.shots)
    const issues = validateSequence(sequence, current.assets, current.shots)
    if (issues.length) {
      renderState.value = 'failed'
      renderError.value = issues.slice(0, 3).map(item => item.message).join('；')
      return null
    }
    renderState.value = 'queued'
    renderJobId.value = ''
    try {
      const response = await studioApi.renderSequence(current.id, {
        sequence,
        baseRevision: current.revision,
      })
      if (!isCurrentProject(generation, current.id)) return null
      const terminal = applyRenderResponse(response, current.id)
      if (!terminal && renderJobId.value) {
        beginRenderPolling(current.id, renderJobId.value)
        await waitForRenderTerminal()
      }
      if (!isCurrentProject(generation, current.id)) return null
      const finalState: string = renderState.value
      const latestAssets = project.value?.assets || current.assets
      return finalState === 'succeeded'
        ? latestAssets.find(asset => asset.id === renderAssetId.value) || null
        : null
    } catch (error) {
      if (!isCurrentProject(generation, data.id)) return null
      renderState.value = 'failed'
      renderError.value = studioErrorText(error)
      if (error instanceof StudioApiError && error.status === 409) {
        conflictRevision.value = error.currentRevision
        saveState.value = 'conflict'
        conflictDraft.value = normalizeProject(JSON.parse(JSON.stringify(data)))
      }
      return null
    }
  }

  async function retrySequenceRender(): Promise<boolean> {
    const data = project.value
    const renderId = renderJobId.value
    if (!data || !renderId || renderState.value === 'queued' || renderState.value === 'running') {
      return false
    }
    renderError.value = ''
    try {
      const response = await studioApi.retryRender(data.id, renderId)
      const terminal = applyRenderResponse(response, data.id)
      if (!terminal) beginRenderPolling(data.id, renderId)
      return true
    } catch (error) {
      renderState.value = 'failed'
      renderError.value = studioErrorText(error)
      return false
    }
  }

  /**
   * 冲突时保留本地草稿。当前没有“跨项目复制媒体文件”端点，不能新建一个
   * 引用旧 projectId 媒体的空壳项目，因此导出完整 JSON 快照由用户显式留存。
   */
  function exportConflictDraft(): string | null {
    const draft = conflictDraft.value
    if (!draft || typeof document === 'undefined') return null
    const blob = new Blob([JSON.stringify(draft, null, 2)], { type: 'application/json' })
    const url = URL.createObjectURL(blob)
    const anchor = document.createElement('a')
    anchor.href = url
    anchor.download = `${draft.id}-revision-${draft.revision}-conflict.json`
    anchor.click()
    URL.revokeObjectURL(url)
    setNotice(timelineText('studio.timeline.conflictDraftExported', { name: anchor.download }))
    return anchor.download
  }

  /** 选定/清除某镜成片；成功后就地刷新项目（后端已 bump revision）。 */
  async function selectClip(shotId: string, assetId: string | null) {
    const data = project.value
    if (!data || !shotId) return false
    const generation = projectGeneration
    try {
      await studioApi.selectClip(data.id, shotId, assetId)
      if (!isCurrentProject(generation, data.id)) return false
      await refreshProject()
      if (!isCurrentProject(generation, data.id)) return false
      setNotice(assetId ? t('studio.notice.clipSelected') : t('studio.notice.clipCleared'))
      return true
    } catch (error) {
      if (!isCurrentProject(generation, data.id)) return false
      console.warn('[F10] swallowed error at webui/src/studio/store.ts:497', error)
      setNotice(studioErrorText(error))
      return false
    }
  }

  async function disposeAsset(
    assetId: string,
    action: 'accept' | 'crop' | 'rerun',
    targetSec?: number,
  ) {
    const data = project.value
    if (!data) return null
    const generation = projectGeneration
    try {
      const response = await studioApi.disposeAsset(data.id, assetId, { action, targetSec })
      if (!isCurrentProject(generation, data.id)) return null
      await refreshProject()
      if (!isCurrentProject(generation, data.id)) return null
      if (response.requiresGeneration && response.shotId) {
        setNotice(t('studio.notice.disposeRegenerate'))
        await generate(response.shotId)
      } else if (action === 'crop') {
        const derived = response.derived
        setNotice(
          t('studio.notice.cropped', {
            seconds: targetSec ?? response.asset.disposition?.targetSec,
            id: derived?.id || '',
          }),
        )
      } else {
        setNotice(action === 'accept' ? t('studio.notice.accepted') : t('studio.notice.disposed'))
      }
      return response
    } catch (error) {
      if (!isCurrentProject(generation, data.id)) return null
      console.warn('[F10] swallowed error at webui/src/studio/store.ts:528', error)
      setNotice(studioErrorText(error))
      return null
    }
  }

  async function extractFrame(
    assetId: string,
    shotId = selectedShotId.value,
    atSec: number | 'end' = 'end',
  ) {
    const data = project.value
    if (!data || !assetId || !shotId) return null
    const generation = projectGeneration
    try {
      const response = await studioApi.extractFrame(data.id, assetId, { shotId, atSec })
      if (!isCurrentProject(generation, data.id)) return null
      await refreshProject()
      if (!isCurrentProject(generation, data.id)) return null
      setNotice(t('studio.notice.firstFrameReady', { id: response.asset.id }))
      return response.asset
    } catch (error) {
      if (!isCurrentProject(generation, data.id)) return null
      console.warn('[F10] swallowed error at webui/src/studio/store.ts:546', error)
      setNotice(studioErrorText(error))
      return null
    }
  }

  // -- 画布接线：首帧 -----------------------------------------------------
  /**
   * 把一份素材接到目标镜头的首帧。图直接指定（不多出一份资产）；
   * 视频先抽末帧再落成图片资产 —— 两条路都是后端已有的真实操作，前端不自己拼字段。
   */
  async function wireFirstFrame(sourceAssetId: string, shotId: string) {
    const data = project.value
    const asset = data?.assets.find(item => item.id === sourceAssetId)
    if (!data || !asset || !shotId) return false
    if (asset.kind !== 'image' && asset.kind !== 'video') return false
    if (asset.kind !== 'image') return Boolean(await extractFrame(asset.id, shotId, 'end'))
    const generation = projectGeneration
    try {
      await studioApi.setFirstFrame(data.id, asset.id, shotId)
      if (!isCurrentProject(generation, data.id)) return false
      await refreshProject()
      if (!isCurrentProject(generation, data.id)) return false
      setNotice(t('studio.notice.firstFrameReady', { id: asset.id }))
      return true
    } catch (error) {
      if (!isCurrentProject(generation, data.id)) return false
      console.warn('[studio] 设置首帧失败', error)
      setNotice(studioErrorText(error))
      return false
    }
  }

  async function unlinkFirstFrame(shotId: string) {
    const data = project.value
    const shot = data?.shots.find(item => item.id === shotId)
    if (!data || !shot?.firstFrameAssetId) return false
    const generation = projectGeneration
    try {
      await studioApi.clearFirstFrame(data.id, shot.firstFrameAssetId, shotId)
      if (!isCurrentProject(generation, data.id)) return false
      await refreshProject()
      if (!isCurrentProject(generation, data.id)) return false
      setNotice(t('studio.notice.firstFrameUnlinked'))
      return true
    } catch (error) {
      if (!isCurrentProject(generation, data.id)) return false
      console.warn('[studio] 解除首帧失败', error)
      setNotice(studioErrorText(error))
      return false
    }
  }

  // -- 资产检索 -----------------------------------------------------------
  async function runSearch(query: string) {
    const data = project.value
    const generation = projectGeneration
    searchQuery.value = query
    if (!data) return
    searching.value = true
    searchError.value = ''
    try {
      const response = await studioApi.searchAssets(data.id, query)
      if (!isCurrentProject(generation, data.id)) return
      searchResults.value = response.items
    } catch (error) {
      if (!isCurrentProject(generation, data.id)) return
      searchResults.value = []
      // 检索失败 ≠ 没有资产：记下错误，界面据此区分「空库」与「检索不可用」，不把失败伪装成空。
      searchError.value = error instanceof Error ? error.message : String(error)
      setNotice(searchError.value)
    } finally {
      if (generation === projectGeneration) searching.value = false
    }
  }

  // -- 画布 ---------------------------------------------------------------
  function moveNode(nodeId: string, x: number, y: number) {
    const node = project.value?.canvas.nodes.find(item => item.id === nodeId)
    if (!node) return
    node.x = Math.round(x)
    node.y = Math.round(y)
    touch()
  }

  function setViewport(
    patch: { x?: number; y?: number; zoom?: number },
    options: { markDirty?: boolean } = {},
  ) {
    const data = project.value
    if (!data) return
    data.canvas.viewport = { ...data.canvas.viewport, ...patch }
    // 首屏自动取景只改变本机观察位置，不是项目内容编辑。若也递增 editVersion，
    // 会推迟选片后的 refreshProject，并安排一份旧快照 PUT 覆盖专用端点的新状态。
    if (options.markDirty !== false) touch()
  }

  function addNodeToCanvas(kind: CanvasNode['kind'], refId: string, x: number, y: number) {
    const data = project.value
    if (!data) return
    if (data.canvas.nodes.some(node => node.kind === kind && node.refId === refId)) {
      setNotice(t('studio.notice.alreadyOnCanvas'))
      return
    }
    data.canvas.nodes.push({
      id: `cn_${Math.random().toString(16).slice(2, 12)}`,
      kind,
      refId,
      x: Math.round(x),
      y: Math.round(y),
      w: 220,
      h: 140,
      z: data.canvas.nodes.length + 1,
    })
    touch()
  }

  function resetCanvas() {
    const data = project.value
    if (!data) return
    data.canvas.nodes = layoutShotNodes(data)
    touch()
  }

  return {
    project,
    projectList,
    capabilities,
    capabilitiesError,
    loading,
    bootPhase,
    bootElapsedSec,
    loadError,
    notice,
    importWarnings,
    selectedShotId,
    selectedAssetId,
    selectedClipId,
    selectedClip,
    timelineDuration,
    renderState,
    renderJobId,
    renderError,
    renderAssetId,
    renderAttempts,
    renderDurationSec,
    renderBytes,
    renderSha256,
    sequenceUndoStack,
    sequenceRedoStack,
    saveState,
    saveError,
    conflictRevision,
    conflictDraft,
    generating,
    searchQuery,
    searchResults,
    searching,
    searchError,
    selectedShot,
    selectedAsset,
    selectedPrompt,
    compiled,
    activeJobs,
    shotJob,
    boot,
    openProject,
    createProject,
    createAcceptanceProject,
    importSpec,
    loadCapabilities,
    savePromptVersion,
    generate,
    retry,
    pollOnce,
    startPolling,
    stopPolling,
    runSearch,
    runReview,
    selectClip,
    renderAssembly,
    disposeAsset,
    extractFrame,
    wireFirstFrame,
    unlinkFirstFrame,
    refreshProject,
    pollReview,
    patchShot,
    patchStage,
    setShotBudget,
    setShotReferences,
    operations,
    operationsStatus,
    operationsError,
    operationsLoading,
    operationsPanelVisible,
    operationsPageVisible,
    inspectorTab,
    workflowRun,
    workflowRunError,
    retryRejection,
    retryAuditError,
    refreshOperations,
    invalidateOperationsRequests,
    setOperationsPanelVisible,
    setOperationsPageVisible,
    startWorkflowRun,
    activatePromptVersion,
    rollbackShotStage,
    planWorkflow,
    connectWorkflow,
    disconnectWorkflow,
    clearWorkflow,
    workflowEdges,
    markDirty: touch,
    addScene,
    addShot,
    createShotsFromBrief,
    moveNode,
    setViewport,
    previewSequenceMutation,
    endSequenceGesture,
    commitSequenceMutation,
    undoSequenceEdit,
    redoSequenceEdit,
    selectSequenceClip,
    reorderSequenceClip,
    moveSequenceClip,
    updateSequenceClip,
    deleteSequenceClip,
    addAssetToSequence,
    saveSequence,
    importProjectAsset,
    renderSequence,
    retrySequenceRender,
    stopRenderPolling,
    exportConflictDraft,
    enabledSequenceClips,
    addNodeToCanvas,
    resetCanvas,
    save,
  }
})
