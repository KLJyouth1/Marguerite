/**
 * 制片台状态：项目、选中项、保存、生成任务轮询、资产检索。
 *
 * 设计取舍：
 * - **编辑立即生效、保存防抖**（600ms），`baseRevision` 做乐观锁；冲突时拉最新并提示，
 *   不静默覆盖别人的改动。
 * - 生成任务是后端的持久对象；这里只轮询，不维护第二份真相。
 * - 资产检索走后端内容索引（不是文件名过滤），前端不做本地兜底假搜索。
 */
import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import { t } from '@/i18n'
import { studioApi, StudioApiError, isRetryableStudioError } from './api'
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
  type Asset,
  type CanvasNode,
  type Shot,
  type StudioProject,
  type VideoCapabilities,
  type WorkflowEdge,
  type WorkflowKind,
  WORKFLOW_KINDS,
  workflowEdgesFor,
  workflowNodeFor,
  workflowStageIndex,
} from './model'

const SAVE_DEBOUNCE_MS = 600
const BOOT_TICK_MS = 1000
const POLL_INTERVAL_MS = 2000
/** 审片轮询间隔（ms）。 */
const REVIEW_POLL_INTERVAL_MS = 3000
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
      return t('studio.errors.http', { status: error.status })
    default:
      return error.message
  }
}

export type SaveState = 'idle' | 'saving' | 'saved' | 'conflict' | 'error'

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
  const generating = ref(false)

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
  let pollInFlight = false
  let pollRequest = 0
  let deferredGenerationRefresh = false

  const selectedShot = computed<Shot | null>(
    () => project.value?.shots.find(shot => shot.id === selectedShotId.value) || null,
  )

  const selectedAsset = computed<Asset | null>(
    () => project.value?.assets.find(asset => asset.id === selectedAssetId.value) || null,
  )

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
    generating.value = false
    searchQuery.value = ''
    searchResults.value = []
    searching.value = false
    searchError.value = ''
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
    selectedAssetId.value = ''
    selectedShotId.value = project.value.shots[0]?.id || ''
    ensureCanvas()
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

  function touch() {
    if (!project.value) return
    editVersion += 1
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
    if (saveTimer) {
      clearTimeout(saveTimer)
      saveTimer = null
    }
    const request = ++saveRequest
    const generation = projectGeneration
    const version = editVersion
    pendingRevision = data.revision
    saveState.value = 'saving'
    // 场务改动回写到规格 shot_plan（锁契约同步），再落盘。
    for (const shot of data.shots) {
      const nextPlan = applyStageToShotPlan(shot)
      if (nextPlan) shot.plan = nextPlan
    }
    try {
      const response = await studioApi.saveProject(data, baseRevision)
      if (request !== saveRequest || generation !== projectGeneration || project.value?.id !== data.id) {
        return false
      }
      pendingRevision = null
      baseRevision = response.project.revision
      if (version !== editVersion) {
        project.value.revision = response.project.revision
        saveState.value = 'idle'
        void save()
        return true
      }
      project.value = normalizeProject(response.project)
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
        const reloaded = await openProject(data.id)
        if (reloaded && project.value?.id === data.id) {
          saveState.value = 'conflict'
          saveError.value = t('studio.notice.projectConflict')
        }
      } else {
        saveState.value = 'error'
        saveError.value = studioErrorText(error)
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
      project.value = response.project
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

  async function retry(jobId: string) {
    const data = project.value
    if (!data) return
    const generation = projectGeneration
    try {
      const response = await studioApi.retryJob(jobId, data.id)
      if (!isCurrentProject(generation, data.id)) return
      const index = data.jobs.findIndex(job => job.id === response.job.id)
      if (index >= 0) data.jobs[index] = response.job
      else data.jobs.push(response.job)
      const shot = data.shots.find(item => item.id === response.job.shotId)
      if (shot) {
        shot.currentJobId = response.job.id
        shot.status = 'generating'
      }
      startPolling()
      setNotice(t('studio.notice.retryQueued'))
    } catch (error) {
      if (!isCurrentProject(generation, data.id)) return
      console.warn('[F10] swallowed error at webui/src/studio/store.ts:360', error)
      setNotice(studioErrorText(error))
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

  function setViewport(patch: { x?: number; y?: number; zoom?: number }) {
    const data = project.value
    if (!data) return
    data.canvas.viewport = { ...data.canvas.viewport, ...patch }
    touch()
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
    saveState,
    saveError,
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
    addNodeToCanvas,
    resetCanvas,
    save,
  }
})
