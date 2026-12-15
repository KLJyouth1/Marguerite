<script setup lang="ts">
/**
 * Studio: director desk / canvas / workflow / assets / script / virtual stage in one.
 *
 * Chain: script -> storyboard -> stage params -> English prompt -> generation job ->
 * asset ingest -> canvas arrangement. State truth lives in the backend (project JSON
 * + jobs); this view only presents and edits.
 */
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { RouterLink, useRoute, useRouter } from 'vue-router'
import Icon from '@/components/Icon.vue'
import ContentSearchPanel from '@/components/ContentSearchPanel.vue'
import EmptyState from '@/components/EmptyState.vue'
import StudioScriptPanel from '@/studio/components/StudioScriptPanel.vue'
import StudioCanvas from '@/studio/components/StudioCanvas.vue'
import StudioStagePanel from '@/studio/components/StudioStagePanel.vue'
import StudioPromptPanel from '@/studio/components/StudioPromptPanel.vue'
import StudioAssetLibrary from '@/studio/components/StudioAssetLibrary.vue'
import StudioBreakdownPanel from '@/studio/components/StudioBreakdownPanel.vue'
import StudioWorkflowPanel from '@/studio/components/StudioWorkflowPanel.vue'
import StudioContinuityPanel from '@/studio/components/StudioContinuityPanel.vue'
import StudioQualityPanel from '@/studio/components/StudioQualityPanel.vue'
import StudioSpecPanel from '@/studio/components/StudioSpecPanel.vue'
import StudioCopilotPanel from '@/studio/components/StudioCopilotPanel.vue'
import ReferenceFramePanel from '@/studio/components/ReferenceFramePanel.vue'
import ShotBudgetPanel from '@/studio/components/ShotBudgetPanel.vue'
import CandidateComparePanel from '@/studio/components/CandidateComparePanel.vue'
import VersionRollbackPanel from '@/studio/components/VersionRollbackPanel.vue'
import AssetCardsPanel from '@/studio/components/AssetCardsPanel.vue'
import StudioOperationsPanel from '@/studio/components/StudioOperationsPanel.vue'
import { useStudioStore } from '@/studio/store'
import '@/studio/studio-stage.css'
import { reviewFileUrl } from '@/studio/model'
import { translateOperations } from '@/studio/operationsI18n'
import { useActiveProject } from '@/composables/useActiveProject'
import type { IconName } from '@/utils/icons'
import {
  defaultPanelOpen,
  readPanelChoice,
  savePanelChoice,
  uniqueMessages,
  type PanelChoice,
} from '@/studio/panel-default'

const { t, locale } = useI18n()
const opT = (key: string, params: Record<string, unknown> = {}) =>
  translateOperations(locale.value, key, params)
const store = useStudioStore()
const route = useRoute()
const router = useRouter()
const { setActiveProject, clearActiveProject } = useActiveProject()
const tab = computed({
  get: () => store.inspectorTab as 'stage' | 'prompt' | 'spec' | 'quality' | 'refs' | 'budget' | 'compare' | 'versions' | 'cards',
  set: value => { store.inspectorTab = value },
})
/**
 * 舞台规则（2026-11-25 画布优先）：
 * - 落台第一眼只有画布：不默认展开任何工具面板，对话以底部胶囊候着。
 * - 灵动岛里的六件工具（剧本 / 工作流 / 连续性 / 拉片 / 资产 / 参数）互斥，同一时刻只开一件；
 *   再点一次当前工具即收起，画布随时能回到满幅。
 * - AI 对话独立于工具：点开胶囊才浮成对话卡片，不与工具面板抢同一块位置。
 * 对话卡片是否随项目自动展开是纯函数规则，见 `studio/panel-default.ts`。
 */
type Tool = 'script' | 'workflow' | 'continuity' | 'breakdown' | 'assets' | 'inspect'
const activeTool = ref<Tool | null>(null)

/** 左侧悬浮板承载的三件工具；其余工具走底表或右侧参数面板。 */
function leftToolOf(tool: Tool | null): 'script' | 'workflow' | 'continuity' | null {
  return tool === 'script' || tool === 'workflow' || tool === 'continuity' ? tool : null
}
const leftPane = computed(() => leftToolOf(activeTool.value))
const leftPaneLabel = computed(() => {
  if (leftPane.value === 'workflow') return 'studio.workflow.title'
  if (leftPane.value === 'continuity') return 'studio.continuityPanel.title'
  return 'studio.script.title'
})
const sheet = computed<'assets' | 'breakdown' | null>(() =>
  activeTool.value === 'assets' || activeTool.value === 'breakdown' ? activeTool.value : null,
)
const inspectorOpen = computed(() => activeTool.value === 'inspect')

/**
 * 灵动岛条目：`group` 为真表示从这里起另起一组（创作链路 / 素材解读 / 参数）。
 * 六枚全部图标+文字常驻（工单 B·3 补议）：纯图标让用户逐个悬停猜语义，
 * 「拉片 / 资产」这两个曾「找不到」的入口只是最先遭殃的；宽度自适应、不截断，
 * 极端窄档由胶囊自身横向滚动兜底。
 */
const islandTools: ReadonlyArray<{
  tool: Tool
  icon: IconName
  label: string
  testId: string
  group?: boolean
}> = [
  { tool: 'script', icon: 'fileText', label: 'studio.view.toolScript', testId: 'studio-island-script' },
  { tool: 'workflow', icon: 'gitBranch', label: 'studio.view.toolWorkflow', testId: 'studio-island-workflow' },
  { tool: 'continuity', icon: 'listChecks', label: 'studio.view.toolContinuity', testId: 'studio-island-continuity' },
  { tool: 'breakdown', icon: 'listTree', label: 'studio.view.breakdownTitle', testId: 'studio-island-breakdown', group: true },
  { tool: 'assets', icon: 'image', label: 'studio.view.toolAssets', testId: 'studio-island-assets' },
  { tool: 'inspect', icon: 'settings', label: 'studio.view.toolInspector', testId: 'studio-toggle-inspector', group: true },
]

function toggleTool(tool: Tool) {
  activeTool.value = activeTool.value === tool ? null : tool
}

/** 画布上的模块芯片、拉片表格的跳转都落到参数面板对应的标签页。 */
function openInspector(tabChoice: typeof tab.value = tab.value) {
  tab.value = tabChoice
  store.setOperationsPanelVisible(false)
  activeTool.value = 'inspect'
}

function closeSheet() {
  activeTool.value = null
}

/** 任务/成本是独立的右侧停靠抽屉；与镜头检查器互斥，避免两块右板重叠。 */
const operationsOpen = computed({
  get: () => store.operationsPanelVisible,
  set: (open: boolean) => {
    if (open) activeTool.value = null
    store.setOperationsPanelVisible(open)
  },
})

function toggleOperations() {
  operationsOpen.value = !operationsOpen.value
}

function onOperationsVisibility() {
  store.setOperationsPageVisible(document.visibilityState !== 'hidden')
}

const panelOpen = ref(false)
const panelChoice = ref<PanelChoice | null>(readPanelChoice())
watch(
  () => [panelChoice.value, Boolean(store.project)] as const,
  () => {
    panelOpen.value = defaultPanelOpen({
      choice: panelChoice.value,
      hasProject: Boolean(store.project),
    })
  },
  { immediate: true },
)

/** AI 对话卡片手动开合的唯一入口：先记下用户的选择，再落到展开状态。 */
function setPanelOpen(open: boolean) {
  panelChoice.value = open ? 'open' : 'closed'
  savePanelChoice(panelChoice.value)
  panelOpen.value = open
}

function toggleCopilot() {
  setPanelOpen(!panelOpen.value)
}

/** 卡片只在第一次点开时才挂载（省掉一次历史与技能请求）；之后保持挂载，草稿与消息不丢。 */
const aiMounted = ref(panelOpen.value)
const copilotRef = ref<InstanceType<typeof StudioCopilotPanel> | null>(null)
const askButton = ref<HTMLButtonElement | null>(null)
/** 卡片收着时后台跑完了一轮回复：胶囊上点一个提醒点，展开即清。 */
const aiUnread = ref(false)

watch(panelOpen, async open => {
  if (open) {
    aiMounted.value = true
    aiUnread.value = false
    await nextTick()
    copilotRef.value?.focusComposer?.()
    return
  }
  await nextTick()
  askButton.value?.focus()
})

watch(
  () => copilotRef.value?.streaming ?? false,
  (streaming, wasStreaming) => {
    if (!streaming && wasStreaming && !panelOpen.value) aiUnread.value = true
  },
)

/** 卡片内按 Esc 收回胶囊；输入法组字中的 Esc 不算。 */
function onAiKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape' || event.isComposing) return
  event.stopPropagation()
  toggleCopilot()
}

function inspectBreakdownShot(payload: { shotId: string }) {
  store.selectedShotId = payload.shotId
  openInspector('stage')
}

/** Canvas module chips open the inspector that owns that stage. */
function onCanvasModule(payload: { shotId: string; kind: string }) {
  if (['script', 'shot', 'continuity', 'sound'].includes(payload.kind)) openInspector('stage')
  else if (['prompt', 'generate', 'asset', 'canvas'].includes(payload.kind)) openInspector('prompt')
  else if (payload.kind === 'review') openInspector('quality')
  else if (payload.kind === 'spec') openInspector('spec')
  else openInspector('stage')
}
const creating = ref(false)
/** 统一内容检索覆盖层（与 /artifacts、画布共用同一组件与同一索引）。 */
const searchOpen = ref(false)
/** 起手引导第 4 步（拼接）需要展开画布内的 production bar，走画布暴露的方法。 */
const canvasRef = ref<InstanceType<typeof StudioCanvas> | null>(null)

/** 空画布起手四步：前三步直达既有工具位，第四步展开拼接清单（与画布 emits 联合一致）。 */
function onGuideStep(step: 'script' | 'workflow' | 'prompt' | 'assemble') {
  if (step === 'script') activeTool.value = 'script'
  else if (step === 'workflow') activeTool.value = 'workflow'
  else if (step === 'prompt') openInspector('prompt')
  else canvasRef.value?.openAssembly?.()
}
const SPEC_PATH_STORAGE_KEY = 'marguerite.studio.lastSpecPath'
/** 规格路径默认必须为空：写死调试用临时目录，换台机器点「导入规格」必然失败。 */
function readLastSpecPath(): string {
  try {
    return localStorage.getItem(SPEC_PATH_STORAGE_KEY) || ''
  } catch {
    console.warn('[F10] swallowed error at webui/src/views/StudioView.vue:39')
    return ''
  }
}
const specPath = ref(readLastSpecPath())
const importing = ref(false)

const video = computed(() => store.capabilities)
const quota = computed(() => video.value?.quota || null)

/**
 * S-2（2026-12-03）：「生成不可用」徽标必须可点开解释，不能是死文本。
 * reason 为空串时如实回落到能力接口报错 / 「能力信息未知」，绝不编造原因；
 * 弹层里给「刷新」与「设置 → 模型服务」（/settings/provider，既有分区）出口。
 */
const genStatusOpen = ref(false)
const genStatusRef = ref<HTMLElement | null>(null)
const genStatusReason = computed(() => {
  if (video.value?.available) return t('studio.view.generationReady')
  return video.value?.reason || store.capabilitiesError || t('studio.view.capabilityUnknown')
})
function onGenStatusDocClick(event: MouseEvent): void {
  if (!genStatusRef.value?.contains(event.target as Node)) genStatusOpen.value = false
}
function onGenStatusKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape') genStatusOpen.value = false
}
watch(genStatusOpen, open => {
  if (open) {
    document.addEventListener('click', onGenStatusDocClick, true)
    document.addEventListener('keydown', onGenStatusKeydown)
  } else {
    document.removeEventListener('click', onGenStatusDocClick, true)
    document.removeEventListener('keydown', onGenStatusKeydown)
  }
})

/** 「一条 10s 含三镜」这类高风险项：挂上量具实测证据，并链到审片报告。 */
const highRiskEvidence = computed(() => {
  const items = store.project?.capabilityEvidence || []
  return (
    items.find(item => item.id === 'P10_three_shots') ||
    items.find(item => item.capability === 'TEXT_ONLY_HIGH_RISK') ||
    null
  )
})

const highRiskUrl = computed(() => {
  const item = highRiskEvidence.value
  if (!store.project || !item?.assetId || !item.runDir) return ''
  return reviewFileUrl(store.project.id, item.assetId, item.runDir, 'report.md')
})

/** 冷启动等待：loading 期间不能只显示三栏空壳，也不能把 501 当成终局错误。 */
const booting = computed(() => !store.project && store.bootPhase === 'starting')

/** 启动报错去重：项目接口与能力接口常因同一个原因失败，文案相同时只留一条。 */
const bootErrors = computed(() =>
  booting.value ? [] : uniqueMessages([store.loadError, store.capabilitiesError]),
)
/** 项目接口报错：新建、载入案例、导入规格都要走它，此时置灰并说明原因。 */
const apiUnavailable = computed(() => !booting.value && Boolean(store.loadError))
/** 空态自己会显示报错；那时顶部不再重复一条。 */
const showTopError = computed(
  () => bootErrors.value.length > 0 && (Boolean(store.project) || store.loading),
)
/**
 * 顶栏下方只留一条堆栈提示（工单 B·1）：错误 / 导入警告 / 操作通知合并渲染，
 * 不再叠三条横带。错误是实时状态、不可关；警告与通知可一键清。
 */
const hasAlerts = computed(
  () => showTopError.value || Boolean(store.notice) || store.importWarnings.length > 0,
)
const hasDismissibleAlerts = computed(
  () => Boolean(store.notice) || store.importWarnings.length > 0,
)
function dismissAlerts() {
  store.notice = ''
  store.importWarnings = []
}
const errorDescribedBy = computed(() => (showTopError.value ? 'studio-error' : undefined))
const unavailableTitle = computed(() =>
  apiUnavailable.value ? t('studio.view.apiUnavailableHint') : undefined,
)

const quotaText = computed(() => {
  if (!video.value) return t('studio.view.capabilityUnknown')
  if (quota.value) {
    const checked = quota.value.checkedAt
      ? new Date(quota.value.checkedAt * 1000).toLocaleTimeString('zh-CN', { hour12: false })
      : '—'
    return t('studio.view.quotaUsed', {
      pct: quota.value.usedPct,
      reset: quota.value.resetLabel || t('studio.view.quotaResetUnknown'),
      checked,
    })
  }
  return video.value.quotaError || t('studio.view.quotaUnavailable')
})

const saveLabel = computed(() => {
  switch (store.saveState) {
    case 'saving':
      return t('studio.view.saveSaving')
    case 'saved':
      return t('studio.view.saveSaved')
    case 'conflict':
      return t('studio.view.saveConflict')
    case 'error':
      return t('studio.view.saveError')
    default:
      return t('studio.view.saveDirty')
  }
})

const projectLinkError = ref('')
const projectLinkAssetError = ref(false)
const projectLinkMessage = computed(() => projectLinkAssetError.value
  ? t('studio.view.projectAssetFailed', { project: route.query.project, asset: route.query.asset })
  : t('studio.view.projectLinkFailed', { project: route.query.project }))
const projectLinkLoading = ref(false)

async function openProjectLink() {
  const projectId = typeof route.query.project === 'string' ? route.query.project : ''
  if (!projectId || projectLinkLoading.value) return
  projectLinkLoading.value = true
  projectLinkError.value = ''
  projectLinkAssetError.value = false
  try {
    const opened = store.project?.id === projectId ? true : await store.openProject(projectId)
    if (!opened) throw new Error('Project link did not open the requested project')
    if (store.project?.id !== projectId) throw new Error('Project link opened a different project')
    const assetId = typeof route.query.asset === 'string' ? route.query.asset : ''
    if (assetId) {
      if (!store.project.assets.some(asset => asset.id === assetId)) {
        projectLinkAssetError.value = true
        throw new Error('Linked asset does not belong to the requested project')
      }
      store.selectedAssetId = assetId
    }
  } catch (error) {
    projectLinkError.value = error instanceof Error ? error.message : String(error)
    console.error('[studio] explicit project link failed', projectId, error)
  } finally {
    projectLinkLoading.value = false
  }
}

/**
 * M-3（2026-12-03）：rail CTA 推 /studio?new=1。已在 /studio 时路由复用、
 * onMounted 不重跑，只靠挂载期处理会让 CTA 变成空操作，还留下脏 URL
 * 让下次刷新凭空建空项目。所以 ?new=1 的消费必须同时覆盖挂载与 query 变化。
 * 消费后（无论成败）replace 清掉 flag：成功防刷新重复建；失败已有 notice
 * 说明原因，用户可显式点「新建项目」重试，不该留脏 URL 替用户做决定。
 */
const newFlagBusy = ref(false)
async function consumeNewFlag(): Promise<void> {
  if (route.query.new !== '1' || newFlagBusy.value) return
  newFlagBusy.value = true
  try {
    await store.createProject()
  } catch (error) {
    store.notice = error instanceof Error ? error.message : String(error)
  } finally {
    newFlagBusy.value = false
  }
  if (route.query.new !== undefined) {
    const query = { ...route.query }
    delete query.new
    void router.replace({ query })
  }
}

watch(
  () => route.query.new,
  value => {
    if (value === '1') void consumeNewFlag()
  },
)

onMounted(async () => {
  document.addEventListener('visibilitychange', onOperationsVisibility)
  onOperationsVisibility()
  await store.boot()
  await consumeNewFlag()
  const projectId = typeof route.query.project === 'string' ? route.query.project : ''
  if (projectId) await openProjectLink()
})

onBeforeUnmount(() => {
  store.stopPolling()
  store.setOperationsPanelVisible(false)
  clearActiveProject('studio')
  document.removeEventListener('visibilitychange', onOperationsVisibility)
  document.removeEventListener('click', onGenStatusDocClick, true)
  document.removeEventListener('keydown', onGenStatusKeydown)
})

// 底栏的「当前项目」以真正打开的项目为准。
watch(
  () => store.project?.title,
  title => {
    if (title) setActiveProject({ label: title, path: '', source: 'studio' })
  },
  { immediate: true },
)

async function seedCase() {
  creating.value = true
  try {
    await store.createAcceptanceProject()
  } finally {
    creating.value = false
  }
}

async function switchProject(event: Event) {
  const id = (event.target as HTMLSelectElement).value
  if (id) await store.openProject(id)
}

async function importSpec() {
  const path = specPath.value.trim()
  if (!path) return
  importing.value = true
  try {
    await store.importSpec(path)
    // 只有成功导入才记住路径：手滑打错的路径不该下次还留在输入框里。
    try {
      localStorage.setItem(SPEC_PATH_STORAGE_KEY, path)
    } catch {
      console.warn('[F10] swallowed error at webui/src/views/StudioView.vue:164')
      /* 隐私模式：记不住也不影响本次导入 */
    }
  } catch (error) {
    store.notice = error instanceof Error ? error.message : String(error)
  } finally {
    importing.value = false
  }
}

/** 空/错态的唯一出口：重新拉一次（网关恢复后立即可用）。 */
async function retryBoot() {
  await store.boot()
}
</script>

<template>
  <div class="control-stage studio-view">
    <header class="studio-toolbar">
      <div class="studio-toolbar__identity">
        <span class="studio-toolbar__name">{{ store.project?.title || t('studio.view.title') }}</span>
        <span v-if="store.project" class="studio-save" :class="`is-${store.saveState}`">{{ saveLabel }}</span>
        <!-- S-2：徽标是可点开的解释入口（disclosure），不再是纯 StaticText。
             弹层展示真实 reason（空串时诚实回落）+ 刷新 + 设置→模型服务。 -->
        <div ref="genStatusRef" class="studio-genstatus">
          <button
            class="studio-toolbar__status"
            :class="video?.available ? 'is-ok' : 'is-warn'"
            type="button"
            data-testid="studio-generation-status"
            aria-controls="studio-genstatus-pop"
            :aria-expanded="genStatusOpen"
            :title="genStatusReason"
            @click="genStatusOpen = !genStatusOpen"
          >
            <span class="studio-toolbar__dot" />
            {{ video?.available ? t('studio.view.generationReady') : t('studio.view.generationUnavailable') }}
          </button>
          <div
            v-if="genStatusOpen"
            id="studio-genstatus-pop"
            class="studio-genstatus__pop"
            data-testid="studio-generation-status-pop"
          >
            <p class="studio-genstatus__reason">{{ genStatusReason }}</p>
            <div class="studio-genstatus__actions">
              <button
                class="btn btn--ghost btn--sm"
                type="button"
                data-testid="studio-generation-refresh"
                @click="store.loadCapabilities()"
              >
                {{ t('studio.view.refresh') }}
              </button>
              <RouterLink
                class="btn btn--ghost btn--sm"
                to="/settings/provider"
                data-testid="studio-generation-settings"
                @click="genStatusOpen = false"
              >
                {{ t('settings.rail.provider') }}
              </RouterLink>
            </div>
          </div>
        </div>
      </div>
      <div class="studio-toolbar__actions">
        <button
          class="btn btn--ghost btn--sm studio-operations-toggle"
          :class="{ 'has-alert': store.operationsStatus === 'exceeded' || store.retryRejection }"
          type="button"
          data-testid="studio-operations-toggle"
          :aria-expanded="operationsOpen"
          aria-controls="studio-operations-drawer"
          @click="toggleOperations"
        >
          <Icon name="listChecks" :size="14" />
          <span>{{ opT('tab') }}</span>
          <b v-if="store.activeJobs.length" class="studio-operations-count">{{ store.activeJobs.length }}</b>
        </button>
        <button
          class="studio-icon-btn"
          type="button"
          data-testid="studio-content-search"
          :aria-label="t('contentSearch.open')"
          :title="t('contentSearch.open')"
          @click="searchOpen = true"
        >
          <Icon name="search" :size="15" />
        </button>
        <select
          v-if="store.projectList.length"
          class="studio-select"
          :value="store.project?.id"
          :aria-label="t('studio.view.title')"
          @change="switchProject"
        >
          <option v-for="item in store.projectList" :key="item.id" :value="item.id">
            {{ item.title }}
          </option>
        </select>
        <button
          class="btn btn--ghost btn--sm"
          type="button"
          :disabled="apiUnavailable"
          :title="unavailableTitle"
          :aria-describedby="errorDescribedBy"
          @click="store.createProject()"
        >
          {{ t('studio.view.newProject') }}
        </button>
        <details class="studio-more">
          <summary class="btn btn--ghost btn--sm" data-testid="studio-more">
            {{ t('studio.view.more') }}
          </summary>
          <div class="studio-more__menu">
            <button
              class="studio-more__item"
              type="button"
              :disabled="creating || apiUnavailable"
              :title="unavailableTitle"
              :aria-describedby="errorDescribedBy"
              @click="seedCase"
            >
              {{ creating ? t('studio.view.loading') : t('studio.view.loadCase') }}
            </button>
            <p class="studio-more__label">{{ t('studio.view.specPathLabel') }}</p>
            <div class="studio-spec-import">
              <input
                v-model="specPath"
                class="studio-spec-path"
                :placeholder="t('studio.view.specPathPlaceholder')"
                :title="t('studio.view.specPathHint')"
                spellcheck="false"
              />
              <button
                class="btn btn--ghost btn--sm"
                type="button"
                data-testid="studio-import-spec"
                :disabled="importing || !specPath.trim() || apiUnavailable"
                :title="apiUnavailable ? unavailableTitle : (!specPath.trim() ? t('studio.view.specPathHint') : undefined)"
                :aria-describedby="errorDescribedBy"
                @click="importSpec"
              >
                {{ importing ? t('studio.view.importing') : t('studio.view.importSpec') }}
              </button>
            </div>
          </div>
        </details>
      </div>
    </header>

    <ContentSearchPanel
      v-if="searchOpen"
      :open="searchOpen"
      :preset-project="store.project?.id || ''"
      @close="searchOpen = false"
    />

    <!-- 一条可关闭的堆栈提示取代原来的三条横带（notice / 警告 / 顶部报错）。
         错误块保留 id 与 testid（aria-describedby 与 e2e 依赖它）；警告、通知可关。 -->
    <div v-if="hasAlerts" class="studio-alerts" data-testid="studio-alerts">
      <div
        v-if="showTopError"
        id="studio-error"
        class="studio-alerts__error"
        role="alert"
        data-testid="studio-error"
      >
        <p v-for="message in bootErrors" :key="message">{{ message }}</p>
      </div>
      <ul v-if="store.importWarnings.length" class="studio-alerts__warnings" data-testid="studio-warnings">
        <li v-for="warning in store.importWarnings" :key="warning">{{ warning }}</li>
      </ul>
      <p v-if="store.notice" class="studio-alerts__notice">{{ store.notice }}</p>
      <button
        v-if="hasDismissibleAlerts"
        class="studio-alerts__close"
        type="button"
        data-testid="studio-alerts-dismiss"
        :aria-label="t('studio.canvas.close')"
        :title="t('studio.canvas.close')"
        @click="dismissAlerts"
      >
        <Icon name="x" :size="13" />
      </button>
    </div>

    <div
      v-if="projectLinkError"
      class="studio-project-link-error"
      role="alert"
      data-testid="studio-project-link-error"
    >
      <span>{{ projectLinkMessage }}</span>
      <span>{{ projectLinkError }}</span>
      <button
        class="btn btn--ghost btn--sm"
        type="button"
        data-testid="studio-project-link-retry"
        :disabled="projectLinkLoading"
        @click="openProjectLink"
      >
        {{ t('studio.view.projectLinkRetry') }}
      </button>
    </div>

    <!-- 侧车冷启动：显示「正在启动」而不是把 501 钉成「部署不支持」。 -->
    <div v-if="booting" class="studio-boot" data-testid="studio-boot">
      <span class="studio-boot__spinner" aria-hidden="true" />
      <div class="studio-boot__copy">
        <b>{{ t('studio.boot.starting') }}</b>
        <p>{{ t('studio.boot.waiting', { seconds: store.bootElapsedSec }) }}</p>
      </div>
    </div>

    <!-- 项目拿不到时不能只留三栏空壳：给一个可操作的出口（重试 / 新建），否则用户看到的
         是「一排空白面板 + 顶部一行红字」，连换项目都做不到。报错只在这里说一次；
         接口不可用时「新建」置灰并说明原因，另给出到引擎状态页的真实入口。 -->
    <EmptyState
      v-if="!store.project && !store.loading && !booting"
      class="studio-empty"
      icon="play"
      :title="t('studio.view.emptyTitle')"
      :description="bootErrors.length ? bootErrors.join(' ') : t('studio.view.emptyHint')"
      :action-label="t('studio.view.emptyRetry')"
      test-id="studio-empty"
      @action="retryBoot"
    >
      <button
        class="btn btn--ghost btn--sm"
        type="button"
        :disabled="apiUnavailable"
        :title="unavailableTitle"
        @click="store.createProject()"
      >
        {{ t('studio.view.newProject') }}
      </button>
      <RouterLink v-if="apiUnavailable" class="btn btn--ghost btn--sm" :to="{ name: 'engine' }">
        {{ t('studio.view.engineStatusLink') }}
      </RouterLink>
    </EmptyState>

    <div
      v-else
      class="studio-body studio-stage"
      :class="{ 'is-copilot-open': panelOpen }"
    >
      <!-- 画布铺满整个工作区；工具与对话都浮在它上面，不占栅格。
           画布内部自带「分镜带 + 生产条」两条常驻带，浮层一律让位（见 --studio-footer-h）。 -->
      <div class="studio-stage__canvas">
        <StudioCanvas ref="canvasRef" @module="onCanvasModule" @guide="onGuideStep" />
      </div>

      <!-- 灵动岛：六件制片工具全部「图标+文字」常驻，互斥开合；停在画布顶部中央。 -->
      <div class="studio-island" role="toolbar" :aria-label="t('studio.view.islandLabel')">
        <template v-for="item in islandTools" :key="item.tool">
          <span v-if="item.group" class="studio-island__sep" aria-hidden="true" />
          <button
            class="studio-island__btn"
            type="button"
            :data-testid="item.testId"
            :class="{ 'is-active': activeTool === item.tool }"
            :aria-pressed="activeTool === item.tool"
            :aria-label="t(item.label)"
            :title="t(item.label)"
            @click="toggleTool(item.tool)"
          >
            <Icon :name="item.icon" :size="15" />
            <span class="studio-island__label">{{ t(item.label) }}</span>
          </button>
        </template>
      </div>

      <!-- 左侧悬浮板：剧本 / 工作流 / 连续性共用，同一时刻只有一件。 -->
      <aside
        v-if="leftPane"
        class="studio-float studio-float--left"
        :aria-label="t(leftPaneLabel)"
      >
        <header class="studio-float__head">
          <span class="studio-float__title">{{ t(leftPaneLabel) }}</span>
          <button
            class="studio-icon-btn"
            type="button"
            :aria-label="t('studio.view.closeInspector')"
            :title="t('studio.view.closeInspector')"
            @click="activeTool = null"
          >
            <Icon name="x" :size="15" />
          </button>
        </header>
        <div class="studio-float__body">
          <StudioScriptPanel v-if="leftPane === 'script'" />
          <StudioWorkflowPanel v-else-if="leftPane === 'workflow'" @inspect="onCanvasModule" />
          <StudioContinuityPanel v-else />
        </div>
      </aside>

      <!-- 右侧悬浮板：只承载选中镜头的参数（舞台 / 提示词 / 规格 / 质检）。 -->
      <aside
        v-if="inspectorOpen"
        class="studio-float studio-float--right"
        :aria-label="t('studio.view.inspector')"
      >
        <header class="studio-float__head">
          <span class="studio-float__title">{{ t('studio.view.inspector') }}</span>
          <span v-if="store.selectedShot" class="studio-float__hint" data-testid="studio-inspector-shot">
            S{{ store.selectedShot.index }}
          </span>
          <button
            class="studio-icon-btn"
            type="button"
            data-testid="studio-close-inspector"
            :aria-label="t('studio.view.closeInspector')"
            :title="t('studio.view.closeInspector')"
            @click="activeTool = null"
          >
            <Icon name="x" :size="15" />
          </button>
        </header>
      <div class="tabs">
          <button
            class="tabs__btn"
            :class="{ 'is-active': tab === 'stage' }"
            type="button"
            data-testid="studio-tab-stage"
            @click="tab = 'stage'"
          >
            {{ t('studio.view.tabStage') }}
          </button>
          <button
            class="tabs__btn"
            :class="{ 'is-active': tab === 'prompt' }"
            type="button"
            data-testid="studio-tab-prompt"
            @click="tab = 'prompt'"
          >
            {{ t('studio.view.tabPrompt') }}
          </button>
          <button
            class="tabs__btn"
            :class="{ 'is-active': tab === 'spec' }"
            type="button"
            data-testid="studio-tab-spec"
            @click="tab = 'spec'"
          >
            {{ t('studio.view.tabSpec') }}
          </button>
          <button
            class="tabs__btn"
            :class="{ 'is-active': tab === 'quality' }"
            type="button"
            data-testid="studio-tab-quality"
            @click="tab = 'quality'"
          >
            {{ t('studio.view.tabQuality') }}
          </button>
          <button
            class="tabs__btn"
            :class="{ 'is-active': tab === 'refs' }"
            type="button"
            data-testid="studio-tab-refs"
            @click="tab = 'refs'"
          >
            {{ t('studio.refs.title') }}
          </button>
          <button
            class="tabs__btn"
            :class="{ 'is-active': tab === 'budget' }"
            type="button"
            data-testid="studio-tab-budget"
            @click="openInspector('budget')"
          >
            {{ t('studio.budget.title') }}
          </button>
          <button
            class="tabs__btn"
            :class="{ 'is-active': tab === 'compare' }"
            type="button"
            data-testid="studio-tab-compare"
            @click="tab = 'compare'"
          >
            {{ t('studio.candidates.title') }}
          </button>
          <button
            class="tabs__btn"
            :class="{ 'is-active': tab === 'versions' }"
            type="button"
            data-testid="studio-tab-versions"
            @click="tab = 'versions'"
          >
            {{ t('studio.versions.title') }}
          </button>
          <button
            class="tabs__btn"
            :class="{ 'is-active': tab === 'cards' }"
            type="button"
            data-testid="studio-tab-cards"
            @click="tab = 'cards'"
          >
            {{ t('studio.cards.title') }}
          </button>
        </div>
        <div class="inspector">
          <StudioStagePanel v-show="tab === 'stage'" />
          <StudioPromptPanel v-show="tab === 'prompt'" />
          <StudioSpecPanel v-show="tab === 'spec'" />
          <StudioQualityPanel v-show="tab === 'quality'" />
          <ReferenceFramePanel v-show="tab === 'refs'" />
          <ShotBudgetPanel v-show="tab === 'budget'" :active="inspectorOpen && tab === 'budget'" />
          <CandidateComparePanel v-show="tab === 'compare'" />
          <VersionRollbackPanel v-show="tab === 'versions'" />
          <AssetCardsPanel v-show="tab === 'cards'" />
        </div>
        <!-- 能力区降级（工单 B·5 / 任务 2）：生成态的权威真源在顶部 toolbar，
             这里收成一行「档位·交付·配额」摘要，其余细节（就绪态、advisory、证据、
             密钥来源、失败原因、刷新）全部进展开层，信息一条不少。 -->
        <section class="cap" :class="{ 'is-down': !video?.available }">
          <span class="cap__dot" :class="video?.available ? 'is-ok' : 'is-warn'" aria-hidden="true" />
          <span class="cap__summary" :title="quotaText">
            <span class="cap__who">
              {{ video?.providerId || t('studio.view.noProfile') }}
              <template v-if="video?.model">· {{ video.model }}</template>
            </span>
            <span class="cap__sep" aria-hidden="true">·</span>
            <span class="cap__delivery">{{ t('studio.view.delivery', {
              aspectRatio: video?.limits.aspectRatio || '16:9',
              size: video?.limits.nativeSize || '1280x720',
              seconds: video?.limits.clipSeconds || 10,
            }) }}</span>
            <template v-if="quota">
              <span class="cap__sep" aria-hidden="true">·</span>
              <span class="cap__pct">{{ quota.usedPct }}%</span>
            </template>
          </span>
          <details class="cap__more">
            <summary :aria-label="t('studio.view.more')" :title="t('studio.view.more')">
              <span aria-hidden="true">⋯</span>
            </summary>
            <div class="cap__grid">
              <span class="cap__pill" :class="video?.available ? 'ok' : 'warn'">
                {{ video?.available ? t('studio.view.generationReady') : t('studio.view.generationUnavailable') }}
              </span>
              <span class="cap__advisory" :title="t('studio.view.advisoryTitle')">{{ t('studio.view.advisory') }}</span>
              <span class="cap__quota">{{ quotaText }}</span>
              <a
                v-if="highRiskEvidence"
                class="cap__evidence"
                :href="highRiskUrl || undefined"
                target="_blank"
                rel="noreferrer"
              >
                {{ highRiskEvidence.id }} ·
                HIGH_RISK ·
                {{ highRiskEvidence.evidenceLine || t('studio.view.evidenceMeasured', { status: highRiskEvidence.status }) }}
                <template v-if="highRiskUrl">· {{ t('studio.view.reviewReport') }}</template>
              </a>
              <span v-if="video?.keySource" class="cap__key">
                {{ t('studio.view.keySource', { source: video.keySource }) }}
              </span>
              <span v-if="!video?.available && video?.reason" class="cap__why">{{ video.reason }}</span>
              <button class="mini" type="button" @click="store.loadCapabilities()">{{ t('studio.view.refresh') }}</button>
            </div>
          </details>
        </section>
      </aside>

      <!-- Task13 任务/成本停靠抽屉：仅打开时请求 metrics/budget，不参与 EDL 高频保存。 -->
      <aside
        v-if="operationsOpen"
        id="studio-operations-drawer"
        class="studio-float studio-float--operations"
        :aria-label="opT('title')"
        data-testid="studio-operations-drawer"
      >
        <StudioOperationsPanel @close="operationsOpen = false" />
      </aside>

      <!-- AI 对话胶囊：默认形态，浮在画布底部居中、成片条之上；点开才浮成对话卡片。 -->
      <button
        v-if="!panelOpen"
        ref="askButton"
        class="studio-ask"
        type="button"
        data-testid="studio-toggle-copilot"
        aria-controls="studio-ai-card"
        :aria-expanded="false"
        :aria-label="t('studio.view.askOpen')"
        :title="t('studio.view.askOpen')"
        @click="toggleCopilot"
      >
        <Icon name="sparkles" :size="15" class="studio-ask__icon" />
        <span class="studio-ask__text">{{ t('studio.view.askCapsule') }}</span>
        <span v-if="aiUnread" class="studio-ask__dot" :title="t('studio.view.askUnread')" />
        <span class="studio-ask__send" aria-hidden="true">
          <Icon name="arrowUp" :size="14" />
        </span>
      </button>

      <!-- AI 对话卡片：从胶囊的位置浮起，收起即回到胶囊；挂载后不卸载，草稿与消息不丢。 -->
      <Transition name="studio-pop">
        <section
          v-if="aiMounted"
          v-show="panelOpen"
          id="studio-ai-card"
          class="studio-ai"
          :aria-hidden="!panelOpen"
          data-testid="studio-ai-card"
          @keydown="onAiKeydown"
        >
          <header class="studio-ai__head">
            <span class="studio-ai__title">
              <Icon name="sparkles" :size="14" />
              {{ t('studio.copilot.title') }}
            </span>
            <button
              class="studio-icon-btn"
              type="button"
              data-testid="studio-toggle-copilot"
              aria-controls="studio-ai-card"
              :aria-expanded="true"
              :aria-label="t('studio.view.askCollapse')"
              :title="t('studio.view.askCollapse')"
              @click="toggleCopilot"
            >
              <Icon name="chevronDown" :size="15" />
            </button>
          </header>
          <StudioCopilotPanel ref="copilotRef" class="studio-ai__body" />
        </section>
      </Transition>
      <!-- 资产底表：不再单独占一页，也不再把画布往下挤。 -->
      <section v-if="sheet === 'assets'" class="studio-sheet studio-sheet--assets" data-testid="studio-assets-sheet">
        <header class="studio-sheet__head">
          <span class="studio-sheet__title">{{ t('studio.assets.title') }}</span>
          <button
            class="studio-icon-btn"
            type="button"
            :aria-label="t('studio.canvas.close')"
            :title="t('studio.canvas.close')"
            @click="closeSheet"
          >
            <Icon name="x" :size="15" />
          </button>
        </header>
        <StudioAssetLibrary class="studio-assets" />
      </section>

      <!-- 拉片底表：逐镜解构，不新增页面、不改后端；只读现有 project truth。 -->
      <section v-if="sheet === 'breakdown'" class="studio-sheet studio-sheet--breakdown" data-testid="studio-breakdown-sheet">
        <header class="studio-sheet__head">
          <span class="studio-sheet__title">{{ t('studio.view.breakdownHeading') }}</span>
          <button
            class="studio-icon-btn"
            type="button"
            :aria-label="t('studio.canvas.close')"
            :title="t('studio.canvas.close')"
            @click="closeSheet"
          >
            <Icon name="x" :size="15" />
          </button>
        </header>
        <StudioBreakdownPanel @inspect="inspectBreakdownShot" />
      </section>
    </div>
  </div>
</template>

<style scoped>
/* 制片台自己不再留一圈内边距：外层 `.content--stage` 已被 studio-stage.css 抹平，
   这里再收 12px 就等于把画布又缩了一圈。工具栏自带横向内边距即可。 */
.studio-view {
  display: flex;
  flex-direction: column;
  gap: 0;
  height: 100%;
  min-height: 0;
  padding: 0;
  box-sizing: border-box;
}
.studio-toolbar {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex-wrap: nowrap;
  min-height: 34px;
  padding: var(--sp-1) var(--sp-3);
  border-bottom: 1px solid var(--hairline);
  flex: 0 0 auto;
}
.studio-toolbar__identity {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: 1 1 auto;
  min-width: 0;
}
.studio-toolbar__name {
  max-width: 34ch;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text);
  font-size: var(--fs-sm);
  font-weight: 700;
}
.studio-toolbar__status {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 2px var(--sp-2);
  border: 0;
  border-radius: var(--radius-pill);
  font-family: inherit;
  font-size: var(--fs-2xs);
  white-space: nowrap;
  cursor: pointer;
}
.studio-toolbar__status:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: 2px;
}
/* S-2：徽标弹层。应用级浮层，z 只引用 layers.css token，不写裸数字。 */
.studio-genstatus {
  position: relative;
  display: inline-flex;
  min-width: 0;
}
.studio-genstatus__pop {
  position: absolute;
  top: calc(100% + 6px);
  left: 0;
  z-index: var(--layer-context-menu);
  width: min(320px, calc(100vw - 48px));
  padding: var(--sp-3);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  box-shadow: var(--shadow-lg);
}
.studio-genstatus__reason {
  margin: 0 0 var(--sp-2);
  color: var(--text);
  font-size: var(--fs-2xs);
  line-height: 1.6;
  word-break: break-word;
}
.studio-genstatus__actions {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
}
.studio-toolbar__status.is-ok {
  color: var(--ok);
  background: color-mix(in srgb, var(--ok) 12%, transparent);
}
.studio-toolbar__status.is-warn {
  color: var(--warn);
  background: color-mix(in srgb, var(--warn) 14%, transparent);
}
.studio-toolbar__dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: currentColor;
}
.studio-toolbar__actions {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  flex: 0 0 auto;
  justify-content: flex-end;
  flex-wrap: nowrap;
}
.studio-more {
  position: relative;
}
.studio-more > summary {
  list-style: none;
  cursor: pointer;
}
.studio-more > summary::-webkit-details-marker {
  display: none;
}
.studio-more__menu {
  position: absolute;
  top: calc(100% + 6px);
  right: 0;
  z-index: 30;
  width: min(390px, calc(100vw - 48px));
  padding: var(--sp-3);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  box-shadow: var(--shadow-lg);
}
.studio-more__item {
  width: 100%;
  min-height: 32px;
  padding: 0 var(--sp-2);
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: var(--fs-xs);
  text-align: left;
  cursor: pointer;
}
.studio-more__item:hover {
  background: color-mix(in srgb, var(--accent) 10%, transparent);
}
.studio-more__label {
  margin: var(--sp-2) 0 var(--sp-1);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  font-weight: 600;
}
.studio-icon-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 30px;
  height: 30px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  color: var(--text-muted);
  cursor: pointer;
}
.studio-icon-btn:hover {
  color: var(--text);
  border-color: var(--accent);
}
.studio-icon-btn.is-active {
  color: var(--text);
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  border-color: color-mix(in srgb, var(--accent) 45%, transparent);
}
.studio-select {
  max-width: 200px;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text);
  font-size: var(--fs-xs);
  padding: var(--sp-1) var(--sp-2);
}
.studio-spec-import {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  width: 100%;
  min-width: 0;
}
.studio-spec-path {
  flex: 1;
  min-width: 0;
  width: auto;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text);
  font-size: var(--fs-2xs);
  padding: var(--sp-1) var(--sp-2);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}
/* 顶栏下方的唯一堆栈提示：错误（左）+ 警告（中）+ 通知（中）+ 关闭（右）。 */
.studio-alerts {
  display: flex;
  align-items: flex-start;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding: var(--sp-1) var(--sp-3);
  border-bottom: 1px solid var(--hairline);
  background: var(--bg-surface);
  font-size: var(--fs-2xs);
  line-height: 1.6;
}
.studio-alerts__error {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  color: var(--danger);
}
.studio-alerts__error p {
  margin: 0;
}
.studio-alerts__warnings {
  display: flex;
  flex-direction: column;
  gap: 2px;
  list-style: none;
  color: var(--warn);
}
.studio-alerts__notice {
  margin: 0;
  color: var(--text);
}
.studio-alerts__close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 auto;
  width: 22px;
  height: 22px;
  margin-left: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
}
.studio-alerts__close:hover {
  color: var(--text);
  border-color: var(--border-strong);
}
.studio-save {
  font-size: var(--fs-2xs);
  color: var(--text-dim);
  white-space: nowrap;
}
.studio-save.is-error,
.studio-save.is-conflict {
  color: var(--danger);
}
.studio-save.is-saved {
  color: var(--ok);
}
/* 能力区：一行摘要（状态点 + provider·model · 交付 · 配额%），其余细节进展开层。
   生成态的权威状态只读 toolbar 那一处；这里的点只做就地呼应，展开层保留全部信息。 */
.cap {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: 0 0 auto;
  padding: var(--sp-1) var(--sp-2);
  border-top: 1px solid var(--border);
  background: var(--bg-surface);
  font-size: var(--fs-2xs);
  color: var(--text-muted);
}
.cap__dot {
  flex: 0 0 auto;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--text-dim);
}
.cap__dot.is-ok {
  background: var(--ok);
}
.cap__dot.is-warn {
  background: var(--warn);
}
.cap__summary {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  flex: 1;
  min-width: 0;
  white-space: nowrap;
  color: var(--text-muted);
}
.cap__who {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  color: var(--text);
  font-weight: 600;
}
.cap__delivery {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}
.cap__sep,
.cap__pct {
  flex: 0 0 auto;
}
.cap__pct {
  font-variant-numeric: tabular-nums;
  color: var(--text);
}
.cap__more {
  flex: 0 0 auto;
}
.cap__more > summary {
  list-style: none;
  cursor: pointer;
  padding: 1px var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  line-height: 1.4;
}
.cap__more > summary::-webkit-details-marker {
  display: none;
}
.cap__more > summary:hover {
  color: var(--text);
  border-color: var(--accent);
}
.cap__grid {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding: var(--sp-2) 0 2px;
}
.cap__pill {
  padding: 2px var(--sp-2);
  border-radius: var(--radius-pill);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: 0.02em;
}
.cap__pill.ok {
  color: var(--ok);
  background: color-mix(in srgb, var(--ok) 14%, transparent);
}
.cap__pill.warn {
  color: var(--warn);
  background: color-mix(in srgb, var(--warn) 16%, transparent);
}
.cap__advisory {
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  border: 1px dashed color-mix(in srgb, var(--warn) 55%, transparent);
  color: var(--warn);
  font-size: var(--fs-2xs);
}
.cap__quota {
  font-variant-numeric: tabular-nums;
  color: var(--text);
}
.cap__evidence {
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  border: 1px solid color-mix(in srgb, var(--warn) 55%, transparent);
  color: var(--warn);
  font-size: var(--fs-2xs);
  text-decoration: none;
}
.cap__evidence:hover {
  background: color-mix(in srgb, var(--warn) 12%, transparent);
}
.cap__key {
  color: var(--text-dim);
  font-size: var(--fs-2xs);
}
.cap__why {
  color: var(--danger);
}
/* 深链失败条：独立于堆栈提示（带重试按钮，见 data-testid="studio-project-link-error"）。 */
.studio-project-link-error {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
  border-bottom: 1px solid var(--hairline);
  background: color-mix(in srgb, var(--danger) 12%, transparent);
  color: var(--danger);
  font-size: var(--fs-2xs);
}
.studio-project-link-error .btn {
  margin-left: auto;
}
.studio-boot {
  flex: 1;
  min-height: 240px;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--sp-4);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-surface);
}
.studio-boot__spinner {
  width: 22px;
  height: 22px;
  border-radius: 50%;
  border: 2px solid color-mix(in srgb, var(--accent) 25%, transparent);
  border-top-color: var(--accent);
  animation: studio-spin var(--dur-slow) linear infinite;
}
.studio-boot__copy b {
  display: block;
  font-size: var(--fs-sm);
}
.studio-boot__copy p {
  margin: var(--sp-1) 0 0;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}
@keyframes studio-spin {
  to {
    transform: rotate(360deg);
  }
}
/* 画布即工作区：不再用 grid 切出左右列。左侧脚本、右侧 AI/参数都改为
   浮层（backdrop blur），画布始终拿满整个 .studio-body。
   --studio-footer-h：画布底部常驻带的实测高度，自下而上是
     序列时间线（350px，含传输条/预览/轨道/渲染摘要）
     → 分镜带（1px 上边框 + 8 + 88 frame + 8 = 105px，仅有镜头时在场）
   时间线高度真源在 StudioTimeline.vue；分镜带数值真源在
   StudioStoryboardStrip.vue。窄屏由媒体池/检查器折叠按钮让出横向空间。 */
.studio-body {
  position: relative;
  flex: 1;
  min-height: 0;
  overflow: hidden;
  /* 画布直接铺到工作区边缘，不再套一层圆角卡片（圆角会把画布四角裁掉）。 */
  border-radius: 0;
  --studio-footer-h: 350px;
}
.studio-body:has(.storyboard) {
  --studio-footer-h: 455px;
}
.studio-stage__canvas {
  position: absolute;
  inset: 0;
}
.studio-stage__canvas :deep(.studio-canvas) {
  height: 100%;
  min-height: 0;
  border: 0;
  border-radius: 0;
}

/* 悬浮侧板 / 底表 / 对话卡片共用一层：半透明、细边、深阴影，明确「浮在画布上」。 */
.studio-float,
.studio-sheet,
.studio-ai {
  position: absolute;
  z-index: 7;
  display: flex;
  flex-direction: column;
  min-height: 0;
  overflow: hidden;
  border: 1px solid color-mix(in srgb, var(--border-strong) 82%, transparent);
  border-radius: var(--radius-lg);
  background: color-mix(in srgb, var(--bg-elevated) 82%, transparent);
  box-shadow: 0 18px 48px color-mix(in srgb, var(--bg) 62%, transparent);
  -webkit-backdrop-filter: blur(22px) saturate(1.2);
  backdrop-filter: blur(22px) saturate(1.2);
}
/* 悬浮板下沿让开画布底部常驻带（分镜带 + 生产条，见 --studio-footer-h），
   留 8px 间隙；宽度按「工具开着一侧、对话卡片停在中间」时 1440 宽仍留得出画布来定。 */
.studio-float--left {
  top: 52px;
  left: 12px;
  bottom: calc(var(--studio-footer-h) + var(--sp-2));
  width: 296px;
}
.studio-float--right {
  top: 52px;
  right: 12px;
  bottom: calc(var(--studio-footer-h) + var(--sp-2));
  width: 372px;
}
.studio-float--operations {
  top: 52px;
  right: 12px;
  bottom: calc(var(--studio-footer-h) + var(--sp-2));
  width: min(420px, calc(100vw - 24px));
}
.studio-operations-toggle.has-alert {
  color: var(--danger);
  border-color: color-mix(in srgb, var(--danger) 42%, var(--border));
}
.studio-operations-count {
  min-width: 16px;
  padding: 0 4px;
  border-radius: var(--radius-pill);
  color: var(--text);
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  font-size: 11px;
  text-align: center;
}
.studio-float__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: 0 0 auto;
  padding: 7px 8px 7px var(--sp-3);
  border-bottom: 1px solid var(--hairline);
}
.studio-float__title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--fs-xs);
  font-weight: 700;
}
.studio-float__body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  display: flex;
  flex-direction: column;
}
.studio-float__body > :deep(*) {
  flex: 1;
  min-height: 0;
}
.studio-float__body :deep(.script),
.studio-float__body :deep(.flow) {
  border: 0;
  border-radius: 0;
  background: transparent;
}

/* 灵动岛：六件工具全部「图标+文字」常驻（工单 B·3），悬在画布顶部中央。
   宽度自适应、词条不截断；极端窄档由胶囊自身横向滚动兜底，不出现「Codi…」式裁切。 */
.studio-island {
  position: absolute;
  top: 8px;
  left: 50%;
  z-index: 10;
  display: flex;
  align-items: center;
  gap: 2px;
  max-width: calc(100% - 24px);
  padding: var(--sp-1);
  border: 1px solid color-mix(in srgb, var(--border-strong) 85%, transparent);
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--bg-elevated) 80%, transparent);
  box-shadow: 0 10px 30px color-mix(in srgb, var(--bg) 45%, transparent);
  transform: translateX(-50%);
  overflow-x: auto;
  scrollbar-width: none;
  -webkit-backdrop-filter: blur(18px) saturate(1.2);
  backdrop-filter: blur(18px) saturate(1.2);
}
.studio-island::-webkit-scrollbar {
  display: none;
}
.studio-island__btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: var(--sp-2);
  flex: 0 0 auto;
  height: 30px;
  padding: 0 11px 0 9px;
  border: 0;
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-2xs);
  white-space: nowrap;
  cursor: pointer;
  transition: background var(--dur-fast) var(--ease-standard), color var(--dur-fast) var(--ease-standard);
}
.studio-island__btn:hover {
  color: var(--text);
  background: color-mix(in srgb, var(--text) 9%, transparent);
}
.studio-island__btn.is-active {
  color: var(--accent-foreground);
  background: var(--accent);
}
.studio-island__label {
  display: inline;
}
.studio-island__sep {
  width: 1px;
  height: 16px;
  margin: 0 3px;
  background: color-mix(in srgb, var(--border) 80%, transparent);
}

/* AI 对话胶囊：画布底部居中的默认形态。看起来就是一枚输入框（占位文案 + 发送键），
   点一下才浮成对话卡片 —— 它不再占一列，也不把画布挤窄。
   层序（LibTV 借鉴，自下而上）：生产条 → 分镜带 → 胶囊，间隙固定 8px；
   生产条展开片段清单时胶囊整体上浮，绝不压在清单上。 */
.studio-ask {
  position: absolute;
  left: 50%;
  bottom: calc(var(--studio-footer-h) + var(--sp-2));
  z-index: 9;
  display: inline-flex;
  align-items: center;
  gap: var(--sp-2);
  width: clamp(240px, 32vw, 440px);
  max-width: calc(100% - 24px);
  height: 40px;
  padding: 0 var(--sp-2) 0 var(--sp-4);
  border: 1px solid color-mix(in srgb, var(--border-strong) 85%, transparent);
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--bg-elevated) 80%, transparent);
  box-shadow: 0 10px 30px color-mix(in srgb, var(--bg) 45%, transparent);
  color: var(--accent);
  font: inherit;
  font-size: var(--fs-xs);
  cursor: pointer;
  transform: translateX(-50%);
  -webkit-backdrop-filter: blur(18px) saturate(1.2);
  backdrop-filter: blur(18px) saturate(1.2);
  transition: left var(--dur-base) var(--ease-out), bottom var(--dur-base) var(--ease-out),
    border-color var(--dur-fast) var(--ease-standard);
}
.studio-ask:hover,
.studio-ask:focus-visible {
  border-color: var(--accent);
}
.studio-ask__icon {
  flex: 0 0 auto;
}
.studio-ask__text {
  flex: 1;
  min-width: 0;
  color: var(--text-dim);
  text-align: left;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.studio-ask__send {
  flex: 0 0 auto;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border-radius: 50%;
  background: var(--accent);
  color: var(--accent-foreground);
}
.studio-ask__dot {
  flex: 0 0 auto;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--accent);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 24%, transparent);
}

/* AI 对话卡片：从胶囊的位置浮起，与悬浮板共用同一层材质。
   下沿同样让开底部常驻带；max-height 保证顶部不被灵动岛裁走（岛占 top 8 + ~40 + 16 间隙）。 */
.studio-ai {
  position: absolute;
  left: 50%;
  bottom: calc(var(--studio-footer-h) + var(--sp-2));
  z-index: 11;
  display: flex;
  flex-direction: column;
  width: min(420px, calc(100% - 24px));
  height: min(60vh, 560px);
  max-height: calc(100% - var(--studio-footer-h) - 64px);
  overflow: hidden;
  transform: translateX(-50%);
}
.studio-ai__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: 0 0 auto;
  padding: var(--sp-2) var(--sp-2) var(--sp-2) var(--sp-3);
  border-bottom: 1px solid var(--hairline);
}
.studio-ai__title {
  flex: 1;
  display: inline-flex;
  align-items: center;
  gap: var(--sp-2);
  min-width: 0;
  color: var(--text);
  font-size: var(--fs-xs);
  font-weight: 700;
}
.studio-ai__body {
  flex: 1;
  min-height: 0;
}
.studio-ai :deep(.copilot) {
  background: transparent;
}
.studio-ai.studio-pop-enter-active,
.studio-ai.studio-pop-leave-active {
  transition: opacity var(--dur-base) var(--ease-out), transform var(--dur-base) var(--ease-out), left var(--dur-base) var(--ease-out);
}
.studio-pop-enter-from,
.studio-pop-leave-to {
  opacity: 0;
  transform: translateX(-50%) translateY(10px) scale(0.98);
}

/* 底表：资产与拉片都不再占独立页面，而是从画布底部升起。
   下沿停在常驻带（生产条 + 分镜带）之上 8px（见 --studio-footer-h），互不遮挡。 */
.studio-sheet {
  left: 12px;
  right: 12px;
  bottom: calc(var(--studio-footer-h) + var(--sp-2));
  z-index: 8;
}
.studio-sheet--assets {
  height: clamp(228px, 30vh, 304px);
}
/* 拉片表高度随镜头数走：一镜时不留大片空白，镜数多时封顶并内部滚动。 */
.studio-sheet--breakdown {
  left: 4%;
  right: 4%;
  height: auto;
  max-height: min(56vh, 520px);
}
.studio-sheet--breakdown :deep(.breakdown) {
  /* 底表用 max-height 封顶；子级必须是可收缩的 flex 项，否则镜数多时
     表格会被 `overflow:hidden` 直接裁掉且滚不动。 */
  height: auto;
  min-height: 0;
  flex: 1 1 auto;
  overflow: hidden;
}
.studio-sheet__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: 0 0 auto;
  padding: var(--sp-2) var(--sp-2) var(--sp-2) var(--sp-3);
  border-bottom: 1px solid var(--hairline);
}
.studio-sheet__title {
  flex: 1;
  font-size: var(--fs-xs);
  font-weight: 700;
}
.studio-sheet--assets .studio-assets {
  flex: 1;
  min-height: 0;
  height: auto;
}
.studio-sheet--assets :deep(.assets) {
  height: 100%;
  min-height: 0;
  border: 0;
  border-radius: 0;
  background: transparent;
}
.studio-sheet--assets :deep(.assets__title) {
  display: none;
}
.studio-empty {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
}
.studio-assets {
  flex: none;
}
.tabs {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  flex: 0 0 auto;
  padding: var(--sp-1) var(--sp-2);
  border-bottom: 1px solid var(--border);
  overflow-x: auto;
}
/* 四个标签一行放完、不折行：窄一档语言（英文）放不下时横向滚动，不把面板撑高。 */
.tabs__btn {
  flex: 0 0 auto;
  padding: var(--sp-1) var(--sp-2);
  font-size: var(--fs-2xs);
  color: var(--text-dim);
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--radius-pill);
  white-space: nowrap;
  cursor: pointer;
}
.tabs__btn.is-active {
  color: var(--text);
  background: var(--bg-elevated);
  border-color: var(--border);
}
.studio-float__hint {
  flex: 0 0 auto;
  padding: 1px var(--sp-2);
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--text) 9%, transparent);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}
.inspector {
  flex: 1;
  min-height: 0;
  overflow: auto;
}
/* 能力条里的「刷新」：`.mini` 只在画布组件内有样式，这里自己给一枚小胶囊。 */
.cap .mini {
  min-height: 24px;
  padding: 2px var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: var(--bg-elevated);
  color: var(--text);
  font: inherit;
  font-size: var(--fs-2xs);
  cursor: pointer;
}
.cap .mini:hover {
  border-color: var(--accent);
}

/* 对话胶囊 / 卡片停在「没被面板占用的那片画布」的中心：
   左侧工具开着就右移半个板位，参数面板开着就左移半个板位，任何组合都不压面板。 */
.studio-ai {
  transition: left var(--dur-base) var(--ease-out);
}
.studio-stage:has(.studio-float--left) .studio-ask,
.studio-stage:has(.studio-float--left) .studio-ai {
  left: calc(50% + 160px);
}
.studio-stage:has(.studio-float--right) .studio-ask,
.studio-stage:has(.studio-float--right) .studio-ai {
  left: calc(50% - 198px);
}
/* 底表与对话卡片同时打开时并排：底表让出右侧一列，卡片贴右停靠。
   不改的话两张浮层会上下叠在同一块画布上，下面的拉片表会被卡片整片盖住。 */
@media (min-width: 1100px) {
  .studio-stage.is-copilot-open:has(.studio-sheet) .studio-sheet {
    right: 396px;
  }
  .studio-stage.is-copilot-open:has(.studio-sheet) .studio-ai {
    left: auto;
    right: 12px;
    transform: none;
    width: 372px;
    height: min(60vh, 520px);
  }
}
@media (max-width: 1099.98px) {
  .studio-float--left { width: 272px; }
  .studio-float--right { width: 336px; }
  .studio-stage:has(.studio-float--left) .studio-ask,
  .studio-stage:has(.studio-float--left) .studio-ai {
    left: calc(50% + 148px);
  }
  .studio-stage:has(.studio-float--right) .studio-ask,
  .studio-stage:has(.studio-float--right) .studio-ai {
    left: calc(50% - 180px);
  }
  /* 灵动岛六枚全标签，窄一档靠胶囊内横向滚动收口，不截断词条。 */
}
@media (max-width: 1099.98px) {
  .studio-float--left,
  .studio-float--right {
    top: 52px;
    left: 8px;
    right: 8px;
    bottom: calc(var(--studio-footer-h) + var(--sp-2));
    width: auto;
  }
  .studio-float--right { z-index: 9; }
  .studio-sheet--breakdown { left: 8px; right: 8px; }
  .studio-ai {
    left: 8px;
    right: 8px;
    bottom: calc(var(--studio-footer-h) + var(--sp-2));
    width: auto;
    transform: none;
  }
  /* 面板在这个宽度下满幅覆盖，对话不再做「避开面板」的偏移。 */
  .studio-stage:has(.studio-float--left) .studio-ask,
  .studio-stage:has(.studio-float--left) .studio-ai,
  .studio-stage:has(.studio-float--right) .studio-ask,
  .studio-stage:has(.studio-float--right) .studio-ai {
    left: 8px;
  }
  .studio-pop-enter-from,
  .studio-pop-leave-to {
    transform: translateY(10px) scale(0.98);
  }
}
@media (max-width: 768px) {
  /* 灵动岛落到常驻带（生产条 + 分镜带）之上；胶囊、卡片与底表再叠高一层，
     48 = 岛高 ~40 + 间隙 8（数值随 .studio-island 的 30px 按钮 + 8px 内边距带）。 */
  .studio-island {
    top: auto;
    bottom: calc(var(--studio-footer-h) + var(--sp-2));
  }
  .studio-ask,
  .studio-ai {
    bottom: calc(var(--studio-footer-h) + 56px);
  }
  .studio-sheet--assets,
  .studio-sheet--breakdown {
    left: 8px;
    right: 8px;
    bottom: calc(var(--studio-footer-h) + 56px);
  }
}
</style>


