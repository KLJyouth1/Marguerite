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
import { useStudioStore } from '@/studio/store'
import '@/studio/studio-stage.css'
import { reviewFileUrl } from '@/studio/model'
import { useActiveProject } from '@/composables/useActiveProject'
import type { IconName } from '@/utils/icons'
import {
  defaultPanelOpen,
  readPanelChoice,
  savePanelChoice,
  uniqueMessages,
  type PanelChoice,
} from '@/studio/panel-default'

const { t } = useI18n()
const store = useStudioStore()
const route = useRoute()
const router = useRouter()
const { setActiveProject, clearActiveProject } = useActiveProject()
const tab = ref<'stage' | 'prompt' | 'spec' | 'quality'>('stage')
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
 * `labeled` 为真的两件（拉片 / 资产）常驻文字标签 —— 它们是用户「找不到」的两个入口，
 * 其余四件默认只留图标，点开时才展开自己的标签，画布右上角因此不会被一排文字占满。
 */
const islandTools: ReadonlyArray<{
  tool: Tool
  icon: IconName
  label: string
  testId: string
  group?: boolean
  labeled?: boolean
}> = [
  { tool: 'script', icon: 'fileText', label: 'studio.view.toolScript', testId: 'studio-island-script' },
  { tool: 'workflow', icon: 'gitBranch', label: 'studio.view.toolWorkflow', testId: 'studio-island-workflow' },
  { tool: 'continuity', icon: 'listChecks', label: 'studio.view.toolContinuity', testId: 'studio-island-continuity' },
  { tool: 'breakdown', icon: 'listTree', label: 'studio.view.breakdownTitle', testId: 'studio-island-breakdown', group: true, labeled: true },
  { tool: 'assets', icon: 'image', label: 'studio.view.toolAssets', testId: 'studio-island-assets', labeled: true },
  { tool: 'inspect', icon: 'settings', label: 'studio.view.toolInspector', testId: 'studio-toggle-inspector', group: true },
]

function toggleTool(tool: Tool) {
  activeTool.value = activeTool.value === tool ? null : tool
}

/** 画布上的模块芯片、拉片表格的跳转都落到参数面板对应的标签页。 */
function openInspector(tabChoice: typeof tab.value = tab.value) {
  tab.value = tabChoice
  activeTool.value = 'inspect'
}

function closeSheet() {
  activeTool.value = null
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

onMounted(async () => {
  await store.boot()
  // The MegVideo rail CTA lands here with ?new=1: create one fresh project and
  // strip the flag so a later refresh does not create a second empty project.
  if (route.query.new === '1') {
    try {
      await store.createProject()
    } catch (error) {
      store.notice = error instanceof Error ? error.message : String(error)
    }
    const query = { ...route.query }
    delete query.new
    void router.replace({ query })
  }
  const projectId = typeof route.query.project === 'string' ? route.query.project : ''
  if (projectId) await openProjectLink()
})

onBeforeUnmount(() => {
  store.stopPolling()
  clearActiveProject('studio')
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
        <span
          class="studio-toolbar__status"
          :class="video?.available ? 'is-ok' : 'is-warn'"
          :title="video?.reason || undefined"
        >
          <span class="studio-toolbar__dot" />
          {{ video?.available ? t('studio.view.generationReady') : t('studio.view.generationUnavailable') }}
        </span>
      </div>
      <div class="studio-toolbar__actions">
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

    <p v-if="store.notice" class="studio-notice" @click="store.notice = ''">{{ store.notice }}</p>
    <ul v-if="store.importWarnings.length" class="studio-warnings">
      <li v-for="warning in store.importWarnings" :key="warning">{{ warning }}</li>
    </ul>
    <!-- 项目接口与能力接口的报错合在一处；文案相同时只留一条（见 bootErrors）。 -->
    <div
      v-if="showTopError"
      id="studio-error"
      class="studio-error"
      role="alert"
      data-testid="studio-error"
    >
      <p v-for="message in bootErrors" :key="message">{{ message }}</p>
    </div>

    <div
      v-if="projectLinkError"
      class="studio-error studio-project-link-error"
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
      <!-- 画布铺满整个工作区；工具与对话都浮在它上面，不占栅格。 -->
      <div class="studio-stage__canvas">
        <StudioCanvas @module="onCanvasModule" />
      </div>

      <!-- 灵动岛：六件制片工具带文字标签收进一枚胶囊，互斥开合；停在画布顶部中央。 -->
      <div class="studio-island" role="toolbar" :aria-label="t('studio.view.islandLabel')">
        <template v-for="item in islandTools" :key="item.tool">
          <span v-if="item.group" class="studio-island__sep" aria-hidden="true" />
          <button
            class="studio-island__btn"
            type="button"
            :data-testid="item.testId"
            :class="{ 'is-active': activeTool === item.tool, 'is-labeled': item.labeled }"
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
        </div>
        <div class="inspector">
          <StudioStagePanel v-show="tab === 'stage'" />
          <StudioPromptPanel v-show="tab === 'prompt'" />
          <StudioSpecPanel v-show="tab === 'spec'" />
          <StudioQualityPanel v-show="tab === 'quality'" />
        </div>
        <section class="cap" :class="{ 'is-down': !video?.available }">
        <span class="cap__pill" :class="video?.available ? 'ok' : 'warn'">
          {{ video?.available ? t('studio.view.generationReady') : t('studio.view.generationUnavailable') }}
        </span>
        <span class="cap__item">
          {{ video?.providerId || t('studio.view.noProfile') }}
          <template v-if="video?.model">· {{ video.model }}</template>
        </span>
        <span class="cap__item">
          {{ t('studio.view.delivery', {
            aspectRatio: video?.limits.aspectRatio || '16:9',
            size: video?.limits.nativeSize || '1280x720',
            seconds: video?.limits.clipSeconds || 10,
          }) }}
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
      </section>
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
  padding: 4px 12px;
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
  gap: 5px;
  padding: 2px var(--sp-2);
  border-radius: var(--radius-pill);
  font-size: var(--fs-2xs);
  white-space: nowrap;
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
.studio-warnings {
  margin: 0;
  padding: var(--sp-1) var(--sp-2) var(--sp-1) var(--sp-5);
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--warn) 12%, transparent);
  color: var(--warn);
  font-size: var(--fs-2xs);
  line-height: 1.6;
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
.cap {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding: var(--sp-1) var(--sp-2);
  border-top: 1px solid var(--border);
  background: var(--bg-surface);
  font-size: var(--fs-2xs);
  color: var(--text-muted);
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
  font-size: 11px;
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
  font-size: 11px;
  text-decoration: none;
}
.cap__evidence:hover {
  background: color-mix(in srgb, var(--warn) 12%, transparent);
}
.cap__key {
  color: var(--text-dim);
  font-size: 11px;
}
.cap__why {
  color: var(--danger);
}
.cap .mini {
  margin-left: auto;
}
.studio-notice {
  margin: 0;
  padding: 6px 10px;
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--accent) 12%, transparent);
  color: var(--text);
  font-size: 11px;
  cursor: pointer;
}
.studio-error {
  margin: 0;
  padding: 6px 10px;
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--danger) 12%, transparent);
  color: var(--danger);
  font-size: 11px;
}
.studio-error p {
  margin: 0;
}
.studio-error p + p {
  margin-top: var(--sp-1);
}
.studio-project-link-error {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-2);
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
  gap: 14px;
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
  margin: 4px 0 0;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}
@keyframes studio-spin {
  to {
    transform: rotate(360deg);
  }
}
/* 画布即工作区：不再用 grid 切出左右列。左侧脚本、右侧 AI/参数都改为
   浮层（backdrop blur），画布始终拿满整个 .studio-body。 */
.studio-body {
  position: relative;
  flex: 1;
  min-height: 0;
  overflow: hidden;
  /* 画布直接铺到工作区边缘，不再套一层圆角卡片（圆角会把画布四角裁掉）。 */
  border-radius: 0;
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
/* 画布内部原有的「剧本 rail」与左侧悬浮脚本重复，收掉它把纵向空间还给节点。 */
.studio-stage__canvas :deep(.script-rail) {
  display: none;
}
/* 画布工具条改为浮在画布顶部：标签在左，模式/缩放工具在右，中间留白给灵动岛。 */
.studio-stage__canvas :deep(.studio-canvas__bar) {
  position: absolute;
  top: 8px;
  left: 8px;
  right: 8px;
  z-index: 4;
  padding: 0;
  border-bottom: 0;
  background: transparent;
  pointer-events: none;
}
.studio-stage__canvas :deep(.mode-switch) {
  pointer-events: auto;
  background: color-mix(in srgb, var(--bg-elevated) 76%, transparent);
  backdrop-filter: blur(14px) saturate(1.15);
}
.studio-stage__canvas :deep(.studio-canvas__label) {
  padding: 5px 10px;
  border: 1px solid color-mix(in srgb, var(--border) 78%, transparent);
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--bg-elevated) 76%, transparent);
  backdrop-filter: blur(14px) saturate(1.15);
  pointer-events: auto;
  font-size: var(--fs-2xs);
}
.studio-stage__canvas :deep(.studio-canvas__hint) {
  display: none;
}
.studio-stage__canvas :deep(.studio-canvas__tools) {
  padding: 4px 6px;
  border: 1px solid color-mix(in srgb, var(--border) 78%, transparent);
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--bg-elevated) 76%, transparent);
  backdrop-filter: blur(14px) saturate(1.15);
  pointer-events: auto;
}
.studio-stage__canvas :deep(.studio-canvas__empty) {
  left: 24px;
  top: 58px;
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
/* 悬浮板下沿让出画布自己的成片条（约 34px），不再被它压住一截。
   宽度按「工具开着一侧、对话卡片停在中间」时 1440 宽仍留得出画布来定。 */
.studio-float--left {
  top: 52px;
  left: 12px;
  bottom: 52px;
  width: 296px;
}
.studio-float--right {
  top: 52px;
  right: 12px;
  bottom: 52px;
  width: 372px;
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

/* 灵动岛：六件工具带文字标签收进一枚胶囊，悬在画布顶部中央。
   标签让人一眼认得出「拉片」「资产」在哪，不必逐个悬停试探。 */
.studio-island {
  position: absolute;
  top: 8px;
  left: 50%;
  z-index: 10;
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 4px;
  border: 1px solid color-mix(in srgb, var(--border-strong) 85%, transparent);
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--bg-elevated) 80%, transparent);
  box-shadow: 0 10px 30px color-mix(in srgb, var(--bg) 45%, transparent);
  transform: translateX(-50%);
  -webkit-backdrop-filter: blur(18px) saturate(1.2);
  backdrop-filter: blur(18px) saturate(1.2);
}
.studio-island__btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  width: 32px;
  height: 30px;
  padding: 0;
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
/* 默认只留图标；点开时才展开自己的标签，画布顶部不会被六个词条长期占满。
   拉片与资产例外（`is-labeled`）：它们是「找不到」的两个入口，文字常驻。 */
.studio-island__label {
  display: none;
}
.studio-island__btn.is-labeled,
.studio-island__btn.is-active {
  width: auto;
  padding: 0 11px 0 9px;
}
.studio-island__btn.is-labeled .studio-island__label,
.studio-island__btn.is-active .studio-island__label {
  display: inline;
}
.studio-island__sep {
  width: 1px;
  height: 16px;
  margin: 0 3px;
  background: color-mix(in srgb, var(--border) 80%, transparent);
}

/* AI 对话胶囊：画布底部居中的默认形态。看起来就是一枚输入框（占位文案 + 发送键），
   点一下才浮成对话卡片 —— 它不再占一列，也不把画布挤窄。 */
.studio-ask {
  position: absolute;
  left: 50%;
  bottom: 48px;
  z-index: 9;
  display: inline-flex;
  align-items: center;
  gap: 8px;
  width: clamp(240px, 32vw, 440px);
  max-width: calc(100% - 24px);
  height: 40px;
  padding: 0 8px 0 14px;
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
  transition: left var(--dur-base) var(--ease-out), border-color var(--dur-fast) var(--ease-standard);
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

/* AI 对话卡片：从胶囊的位置浮起，与悬浮板共用同一层材质。 */
.studio-ai {
  position: absolute;
  left: 50%;
  bottom: 48px;
  z-index: 11;
  display: flex;
  flex-direction: column;
  width: min(420px, calc(100% - 24px));
  height: min(60vh, 560px);
  min-height: 320px;
  overflow: hidden;
  transform: translateX(-50%);
}
.studio-ai__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: 0 0 auto;
  padding: 6px 8px 6px var(--sp-3);
  border-bottom: 1px solid var(--hairline);
}
.studio-ai__title {
  flex: 1;
  display: inline-flex;
  align-items: center;
  gap: 6px;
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
   下沿停在成片条与对话胶囊之上（36px 胶囊 + 12px 间距 + 44px 余量），三者互不遮挡。 */
.studio-sheet {
  left: 12px;
  right: 12px;
  bottom: 92px;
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
  padding: 6px 8px 6px var(--sp-3);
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
  padding: 4px 6px;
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
  /* 窄一档的图标胶囊沿用默认规则：只有当前工具与「拉片 / 资产」展开文字。 */
}
@media (max-width: 1099.98px) {
  .studio-float--left,
  .studio-float--right {
    top: 52px;
    left: 8px;
    right: 8px;
    bottom: 52px;
    width: auto;
  }
  .studio-float--right { z-index: 9; }
  .studio-sheet--breakdown { left: 8px; right: 8px; }
  .studio-ai {
    left: 8px;
    right: 8px;
    bottom: 52px;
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
  .studio-island {
    top: auto;
    bottom: 8px;
  }
  /* 灵动岛落到画布底部后，胶囊、卡片与底表都整体上移让位。 */
  .studio-ask,
  .studio-ai { bottom: 56px; }
  .studio-sheet--assets,
  .studio-sheet--breakdown {
    left: 8px;
    right: 8px;
    bottom: 100px;
  }
}
</style>


