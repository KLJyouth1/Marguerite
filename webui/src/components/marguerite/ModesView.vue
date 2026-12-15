<!-- ModesView.vue — Marguerite mode switcher, three-way merge 2026-11-30.
     Merged from (all on top of the pushed 137-line baseline, commit 71878a1b):
       A batch (A6 persistence): VideoCanvas project save/restore via
           localStorage key `marguerite.modes.project.v1` (modesProjectStorage).
       Design batch (muse.ai ref): scrim header, one status line + 4-level
           progressive disclosure, pill Composer, bubbles, 2.4s breathing.
       Video-gen batch: real generation chain via useVideoGeneration +
           useCapabilityPacks().run('image-design'), honest
           "生成服务未就绪" banner — never presents a request as done.
     Behaviour changes carried over from the design batch (see MERGE-REPORT):
       CodingWorkspace Run/Test and OfficeStudio .docx/.pptx go through an
       approval card first (child-side); the host handlers below only record
       the request. The repo's existing ModesView.test.ts (11 tests) must be
       updated together with this merge (its regenerate test assumes the old
       doll-only timing).
     Canvas contract this file assumes (satisfied by merged VideoCanvas.vue):
       VideoCanvas accepts initialNodes/initialLinks, emits
       project-changed, and exposes nodes + markNodeGenerating/markNodeReady/
       markNodeFailed. The CANVAS_API_MISSING guard below is retained as a
       safety net and no longer triggers with the merged canvas. -->
<template>
  <div class="modes" :data-mode="mode" :style="cssVars">
    <header class="modes__header">
      <DollCompanion :state="dollState" :mode="mode" :size="96" video />
      <div class="modes__title">
        <h1>{{ t('modesView.x72') }}</h1>
        <!-- Level 1/2 of progressive disclosure: one status line is the
             only status outlet. Click it to expand the request list. -->
        <button
          type="button"
          class="modes__status"
          :class="{ 'is-working': isWorking }"
          data-testid="modes-status"
          :aria-expanded="tasksOpen"
          aria-controls="modes-task-list"
          @click="toggleTasks"
        >
          <span class="modes__status-dot" :class="{ 'is-working': isWorking }" aria-hidden="true" />
          <span class="modes__status-text">{{ statusText }}</span>
          <span class="modes__status-caret" aria-hidden="true">{{ tasksOpen ? '▴' : '▾' }}</span>
        </button>
      </div>
      <!-- P0-6：模型切换入口。清单来自 relay/status 白名单；上游未配置时
           选项为"未开放"且禁用，不列假模型、不硬编码任何 key/base_url。 -->
      <div class="modes__model-picker" data-testid="modes-model-picker">
        <label class="modes__model-label" for="modes-model-select">{{ t('modesView.modelLabel') }}</label>
        <select
          id="modes-model-select"
          data-testid="modes-model-select"
          class="modes__model-select"
          :value="selectedModelId"
          :disabled="modelCatalogStatus !== 'available'"
          :aria-label="t('modesView.modelLabel')"
          @change="onModelChange"
        >
          <option value="">{{ modelCatalogStatus === 'available' ? t('modesView.modelAuto') : t('modesView.modelUnavailable') }}</option>
          <option v-for="m in modelAllowedModels" :key="m" :value="m">{{ m }}</option>
        </select>
        <span
          v-if="catalogModels.length"
          class="modes__model-catalog"
          data-testid="modes-model-catalog"
        >{{ t('modesView.modelCatalogCount', { n: catalogModels.length }) }}</span>
        <span
          class="modes__model-state"
          :class="`is-${modelCatalogStatus}`"
          data-testid="modes-model-state"
        >{{ modelStateText }}</span>
      </div>
      <nav class="modes__switch" :aria-label="t('modesView.x73')">
        <button
          v-for="m in modes"
          :key="m.id"
          type="button"
          :class="{ 'is-active': mode === m.id }"
          :aria-pressed="mode === m.id"
          :data-testid="`mode-switch-${m.id}`"
          @click="switchMode(m.id)"
        >
          {{ m.label }}
        </button>
      </nav>
    </header>

    <!-- 四个模式各有**一套主区骨架**（Task 1.3.1）：栏数、主操作位置、首屏主对象
         两两不同，见 .trae/specs/redesign-desktop-app-web-2026-12-13/design/mode-skeletons.md。
         骨架只管布局，内容与事件仍由本页持有并通过具名插槽注入；整个骨架包在
         KeepAlive 里 —— 失活模式离开 DOM（既有「非当前模式的工作区不存在」断言继续成立），
         但实例被缓存，子工作区不重挂载、不重跑 onMounted 副作用（Task 1.3.3）。 -->
    <main ref="bodyRef" class="modes__body">
      <KeepAlive>
        <VideoShell v-if="mode === 'video'" key="video">
          <template #stage>
            <div
              v-if="generationNotice"
              class="modes__gen-notice"
              data-testid="video-gen-notice"
              role="status"
            >
              <strong>{{ t('modesView.x78') }}</strong>
              <span>{{ generationNotice.message }}</span>
              <code>{{ generationNotice.code }}</code>
              <button type="button" data-testid="video-gen-notice-dismiss" @click="dismissGenerationNotice">
{{ t('modesView.x79') }}
              </button>
            </div>
            <VideoCanvas
              ref="videoCanvasRef"
              :initial-nodes="savedProject?.nodes"
              :initial-links="savedProject?.links"
              :initial-character="savedProject?.character ?? undefined"
              @project-changed="onProjectChanged"
              @regenerate-requested="onVideoRegenerate"
              @request-generation="onVideoGeneration"
              @export-requested="onVideoExport"
            />
          </template>
          <template #rail>
            <h3>{{ t('modesView.shellVideoAside') }}</h3>
            <p>{{ t('modesView.shellVideoAsideBody') }}</p>
            <SkillGarden :mode="mode" data-testid="modes-garden" />
          </template>
          <template #actions>
            <div class="modes__toolbar modes__toolbar--video">
              <span class="modes__toolbar-label">{{ t('modesView.shellVideoTool') }}</span>
              <span class="modes__toolbar-meta">{{ modeLabel }}</span>
            </div>
            <ModeRequests :requests="requests" :open="tasksOpen" />
          </template>
        </VideoShell>

        <CodingShell v-else-if="mode === 'coding'" key="coding">
          <template #command>
            <div class="modes__toolbar modes__toolbar--coding">
              <span class="modes__toolbar-label">{{ t('modesView.shellCodingTool') }}</span>
              <span class="modes__toolbar-meta">{{ modeLabel }}</span>
            </div>
          </template>
          <template #queue>
            <ModeRequests :requests="requests" :open="tasksOpen" />
          </template>
          <template #main>
            <CodingWorkspace
              @run-requested="onCodingRun"
              @project-switch="onCodingProjectSwitch"
            />
          </template>
          <template #panel>
            <h3>{{ t('modesView.shellCodingAside') }}</h3>
            <p>{{ t('modesView.shellCodingAsideBody') }}</p>
            <SkillGarden :mode="mode" data-testid="modes-garden" />
          </template>
        </CodingShell>

        <OfficeShell v-else-if="mode === 'office'" key="office">
          <template #pagehead>
            <div class="modes__toolbar modes__toolbar--office">
              <span class="modes__toolbar-label">{{ t('modesView.shellOfficeTool') }}</span>
              <span class="modes__toolbar-meta">{{ modeLabel }}</span>
            </div>
          </template>
          <template #document>
            <OfficeStudio
              @exported="onOfficeExport"
              @office-pack-requested="onOfficePack"
              @doc-type-change="onOfficeDocType"
            />
          </template>
          <template #foot>
            <span>{{ t('modesView.shellOfficeFoot') }}</span>
            <ModeRequests :requests="requests" :open="tasksOpen" />
            <SkillGarden :mode="mode" data-testid="modes-garden" />
          </template>
        </OfficeShell>

        <HomeShell v-else key="home">
          <template #intro>
            <p>{{ t('modesView.x80') }}</p>
          </template>
          <template #grid>
            <button
              v-for="m in modes"
              :key="m.id"
              type="button"
              class="modes__card"
              :data-testid="`mode-card-${m.id}`"
              :aria-pressed="mode === m.id"
              @click="switchMode(m.id)"
            >
              <span class="modes__card-label">{{ m.label }}</span>
              <span class="modes__card-hint">{{ m.hint }}</span>
            </button>
          </template>
          <template #garden>
            <ModeRequests :requests="requests" :open="tasksOpen" />
            <SkillGarden :mode="mode" data-testid="modes-garden" />
          </template>
        </HomeShell>
      </KeepAlive>
    </main>

    <!-- Conversation: bubbles, no avatars on rows (ref #1). -->
    <section
      v-if="messages.length"
      class="modes__chat"
      data-testid="modes-chat"
      :aria-label="t('taskBall.conversation.title')"
    >
      <div
        v-for="msg in messages"
        :key="msg.id"
        class="msg"
        :class="`msg--${msg.role}`"
        :data-testid="`msg-${msg.role}`"
      >
        <div class="msg__bubble">{{ msg.text }}</div>
        <div class="msg__meta">
          <span class="msg__time">{{ msg.time }}</span>
          <button
            v-if="msg.role === 'assistant'"
            type="button"
            class="msg__action"
            data-testid="msg-copy"
            @click="copyMessage(msg.id)"
          >
            {{ copiedId === msg.id ? t('settings.memoryImport.copiedPrompt') : t('contextMenu.copy') }}
          </button>
        </div>
      </div>
    </section>

    <!-- Composer: one pill — + / input / send disc (ref #3). -->
    <footer class="modes__composer-wrap">
      <div class="modes__composer" data-testid="composer">
        <button
          type="button"
          class="modes__composer-attach"
          data-testid="composer-attach"
          :aria-label="t('modesView.x81')"
          @click="onAttach"
        >
          +
        </button>
        <textarea
          v-model="composerText"
          class="modes__composer-input"
          data-testid="composer-input"
          rows="1"
          :aria-label="t('modesView.x82')"
          placeholder=""
          @keydown.enter.exact.prevent="sendComposer"
        />
        <button
          v-if="isWorking"
          type="button"
          class="modes__composer-stop"
          data-testid="composer-stop"
          :aria-label="t('plugins.toggle.mcpStop')"
          @click="stopWorking"
        >
          ■
        </button>
        <button
          type="button"
          class="modes__composer-send"
          :data-testid="isWorking ? 'composer-queue-send' : 'composer-send'"
          :aria-label="t('terminal.send')"
          :disabled="!composerText.trim()"
          @click="sendComposer"
        >
          ↑
        </button>
      </div>
      <!-- 排队输入：模型工作中提交的文字留在**当前模式**的队列里，回到该模式仍可见。 -->
      <ul v-if="activeInput.queue.length" class="modes__queue" data-testid="composer-queue">
        <li
          v-for="(queued, index) in activeInput.queue"
          :key="index"
          class="modes__queue-item"
          data-testid="composer-queue-item"
        >
          {{ queued }}
        </li>
      </ul>
      <p v-if="attachNote" class="modes__composer-note" data-testid="composer-attach-note" role="status">
        {{ attachNote }}
      </p>
      <p v-if="composerNote" class="modes__composer-note" data-testid="composer-note" role="status">
        {{ composerNote }}
      </p>
    </footer>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onActivated, onBeforeUnmount, onDeactivated, onMounted, reactive, ref, useTemplateRef, watch } from 'vue'
import DollCompanion from './DollCompanion.vue'
import VideoCanvas, { type CanvasLink, type CharacterSheet, type VideoNode } from './VideoCanvas.vue'
import CodingWorkspace from './CodingWorkspace.vue'
import OfficeStudio from './OfficeStudio.vue'
import SkillGarden from './SkillGarden.vue'
import ModeRequests from './ModeRequests.vue'
import VideoShell from './shells/VideoShell.vue'
import CodingShell from './shells/CodingShell.vue'
import OfficeShell from './shells/OfficeShell.vue'
import HomeShell from './shells/HomeShell.vue'
import {
  captureViewport,
  createModeInputStates,
  createModeShellViewports,
  findScrollContainer,
  restoreViewport,
} from './modeShellState'
import { isModeId, modeCssVars, type ModeId } from './tokens'
import { loadStoredProject, saveStoredProject } from './modesProjectStorage'
import type { DollState } from './DollCompanion.vue'
import { useCapabilityPacks } from '../../capabilities/packs/store'
import { useWorkspaceModeStore } from '../../stores/workspaceMode'
import { useVideoGeneration, type VideoCanvasHandle, type VideoNodeKind } from './useVideoGeneration'
import { resolveVideoExport } from '../../composables/useVideoExportHonesty'
import { useComposerBridge } from '../../composables/chat/useComposerBridge'
import { useRelayModelCatalog } from '../../composables/chat/useRelayModelCatalog'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

/* P0-8：三模式统一的模型通道桥接。能力探测走 rpcStore.isConnected +
 * supportsMethod('chat.send')：桌面在线同源网关声明支持才真发；否则诚实空态。
 * relay 云主干待 T04 配置上游 key/预算/反代后接入，本批不写死失败地址。 */
const composerBridge = useComposerBridge()

/* P0-6：模型切换入口白名单数据源。relay/status 未配置（本批未部署反代）
 * 时 status='unavailable'，UI 诚实显示"未开放"，不列任何假模型。
 * 注意：composable 返回的是普通对象，其 Ref 属性在模板中不会自动解包；
 * 这里显式提升为顶层 ref，模板绑定才会按值比较 / 迭代。 */
const modelCatalog = useRelayModelCatalog()
const modelCatalogStatus = modelCatalog.status
const modelAllowedModels = modelCatalog.allowedModels
const catalogModels = modelCatalog.catalogModels
const selectedModelId = modelCatalog.selectedModel

/** 模型入口状态文案：available=白名单已加载；其他一律诚实"未开放/探测中"。 */
const modelStateText = computed(() => {
  switch (modelCatalog.status.value) {
    case 'available': return t('modesView.modelStateReady')
    case 'loading': return t('modesView.modelStateLoading')
    default: return t('modesView.modelStateClosed')
  }
})

/** 选择模型：只接受白名单内的 id（catalog 内部已校验），随后下一次 composer
 * 请求走所选模型（dispatchToModel 读 selectedModelId）。 */
function onModelChange(event: Event): void {
  const value = (event.target as HTMLSelectElement)?.value ?? ''
  modelCatalog.selectModel(value)
}

/**
 * initialMode exists so the router can deep-link straight into a mode,
 * e.g. a `/modes/coding` route (or `?mode=coding`) rendering
 * `<ModesView initial-mode="coding" />`. Without it, every route entry
 * would always land on Video and the nav could not link to Coding/Office
 * directly. Invalid values fall back to 'video' at runtime.
 * 未传 initialMode 时（路由 /modes 无参数）恢复上次模式（由
 * useWorkspaceModeStore 读同一持久化键，A-11/A-08）；所以这里不给
 * 'video' 默认值——给了默认值就分不清“路由显式要 video”还是“路由没给”，
 * 恢复逻辑永远走不到。
 */
const props = defineProps<{ initialMode?: ModeId }>()

const emit = defineEmits<{
  (e: 'composer-send', payload: { text: string; mode: ModeId }): void
  (e: 'composer-attach', payload: { mode: ModeId }): void
}>()

const modes: Array<{ id: ModeId; label: string; hint: string }> = [
  { id: 'home', label: '主页', hint: '模式中枢' },
  { id: 'video', label: '视频', hint: '镜头画布' },
  { id: 'coding', label: '编程', hint: '三栏工程台' },
  { id: 'office', label: '办公', hint: '文档页' },
]

interface ChatMessage {
  id: string
  role: 'user' | 'assistant'
  text: string
  time: string
}

interface ModeRequest {
  id: string
  label: string
  at: string
}

/* ── Mode persistence (A-11 → M-1, 2026-12-03）────────────── */
/** 模式的单一真源是 useWorkspaceModeStore（A-08）：它读写
 * marguerite.modes.mode.v1（含旧键一次性迁移、非法值回落 video），
 * 壳层切换器与本页共用同一份状态。本页不再直接读写 localStorage，
 * 避免出现第二个写者；只读存储、不上传的语义不变。 */
const workspaceMode = useWorkspaceModeStore()

const mode = ref<ModeId>(
  props.initialMode !== undefined && isModeId(props.initialMode)
    ? props.initialMode
    : workspaceMode.mode,
)
// 路由显式给模式时路由优先：把深链同步进 store，壳层切换器与内容一致
// （App.vue 的 syncFromPath 对 /modes/<mode> 做同样的事；这里兜住
// 无路由对账的挂载时序，例如独立挂载 / 测试）。
if (mode.value !== workspaceMode.mode) workspaceMode.setMode(mode.value)
const dollState = ref<DollState>('idle')
const tasksOpen = ref(false)
const requests = ref<ModeRequest[]>([])
const messages = ref<ChatMessage[]>([])
/* 按模式隔离的输入态（Task 1.3.3）：草稿与排队输入跟着工作区走，回到某个模式时
   看到的是那个模式自己留下的输入；输出（messages / requests）仍是四模式共用的
   唯一状态出口。视口同理：切换离开前记下滚动位置，回来再恢复。 */
const inputStates = reactive(createModeInputStates())
const viewports = createModeShellViewports()
const bodyRef = ref<HTMLElement | null>(null)
const activeInput = computed(() => inputStates[mode.value])
const composerText = computed({
  get: () => activeInput.value.draft,
  set: (value: string) => {
    activeInput.value.draft = value
  },
})
const attachNote = ref('')
const composerNote = ref('')
const copiedId = ref<string | null>(null)

const cssVars = computed(() => modeCssVars(mode.value))

const isWorking = computed(() => dollState.value === 'working' || dollState.value === 'thinking')

const modeLabel = computed(() => modes.find((m) => m.id === mode.value)?.label ?? '')

const statusText = computed(() => {
  const last = requests.value[requests.value.length - 1]
  switch (dollState.value) {
    case 'working':
      return last ? `正在工作中 · ${last.label}` : 'Mallow 正在工作中…'
    case 'thinking':
      return 'Mallow 正在思考…'
    case 'listening':
      return '正在倾听…'
    case 'done':
      return '完成了'
    case 'error':
      return '遇到了一点问题'
    case 'celebrating':
      return '太棒了！'
    default:
      return `${modeLabel.value}模式就绪`
  }
})

let reqCounter = 0
let msgCounter = 0
let workTimers: number[] = []

function nowTime(): string {
  return new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
}

function addRequest(label: string): void {
  reqCounter += 1
  requests.value.push({ id: `req-${reqCounter}`, label, at: nowTime() })
}

function clearWorkTimers(): void {
  for (const t of workTimers) clearTimeout(t)
  workTimers = []
}

/** Idle step shared by the generation handlers (video-gen used a
 *  separate timer; merged onto workTimers so switchMode / stopWorking
 *  cancel it like every other pending doll transition). */
function scheduleIdle(ms = 1500): void {
  workTimers.push(
    window.setTimeout(() => {
      dollState.value = 'idle'
    }, ms),
  )
}

/* ── Video project persistence (A6, minimal honest step) ───── */
/** Restored once at setup; passed to VideoCanvas as initialNodes /
 *  initialLinks / initialCharacter. Null (absent / malformed / wrong
 *  shape) means the canvas falls back to its seed project. Storage is
 *  localStorage only — no cloud sync, no file-level persistence (later
 *  item). A-07: the character sheet (three turnarounds + lock) rides in
 *  the same payload, so a refresh no longer loses the reference card. */
const savedProject = loadStoredProject()

/** Debounced write: VideoCanvas emits on every mutation (including drag
 *  moves), so the write waits var(--dur-enter) of quiet. A pending write is flushed
 *  synchronously on unmount instead of being dropped. */
let pendingProject: { nodes: VideoNode[]; links: CanvasLink[]; character?: CharacterSheet } | null = null
let saveTimer: number | null = null
function flushProjectSave(): void {
  if (saveTimer) {
    window.clearTimeout(saveTimer)
    saveTimer = null
  }
  if (pendingProject) {
    saveStoredProject(pendingProject.nodes, pendingProject.links, pendingProject.character)
    pendingProject = null
  }
}
function onProjectChanged(project: { nodes: VideoNode[]; links: CanvasLink[]; character?: CharacterSheet }): void {
  pendingProject = project
  if (saveTimer) window.clearTimeout(saveTimer)
  saveTimer = window.setTimeout(flushProjectSave, 300)
}
onBeforeUnmount(flushProjectSave)

/** 只换视觉与内容，不动娃娃状态（A-01）；持久化交给 store 单一写者。 */
function applyMode(next: ModeId): void {
  if (mode.value === next) return
  mode.value = next
  clearWorkTimers()
  dollState.value = 'idle'
}

function switchMode(next: ModeId): void {
  mode.value = next
  // store.setMode 写同一持久化键并让壳层切换器/rail 跟随（M-1）。
  workspaceMode.setMode(next)
  clearWorkTimers()
  /* A-01（2026-11-30 闭环审计）：切模式只换视觉与内容，不动娃娃状态。
   * 旧代码每次切模式都把娃娃置 working、900ms 后回 idle——没有任何真实
   * Agent 事件，违反“思考/工作/完成/出错只接真实 Agent 事件，绝不伪造”。 */
  dollState.value = 'idle'
}

/* M-1（2026-12-03）：模式切换后内容必须跟随，无需重载。
 * 两个外部真源都要订阅：
 * 1) store.mode —— 壳层切换器 setMode / 路由对账 syncFromPath 改它；
 * 2) props.initialMode —— /modes/:mode? 是 keepAlive 路由，深链切换
 *    （/modes/coding → /modes/home）复用同一组件实例，setup 不重跑，
 *    只改 prop；不 watch 就会停在旧模式（localStorage 已写 home、
 *    页面仍是 Coding 的根因）。prop 变为 undefined（/modes 无参数）
 *    不是显式请求，保持当前模式。 */
watch(
  () => workspaceMode.mode,
  next => {
    applyMode(next)
  },
)
watch(
  () => props.initialMode,
  next => {
    if (next === undefined || !isModeId(next)) return
    applyMode(next)
    workspaceMode.setMode(next)
  },
)

function toggleTasks(): void {
  tasksOpen.value = !tasksOpen.value
}

/* 视口随模式保存/恢复（Task 1.3.3）：flush:'pre' 保证在 DOM 换掉之前记下
   上一个模式的滚动位置，回来后再写回同一个滚动容器。 */
watch(
  mode,
  (next, previous) => {
    captureViewport(bodyRef.value, viewports[previous])
    void nextTick(() => {
      restoreViewport(bodyRef.value, viewports[next])
      attachViewportTracker()
    })
  },
  { flush: 'pre' },
)

/* 滚动跟踪：记录始终跟随用户最新的滚动位置。
   失活（路由切走）时 DOM 已被移出文档，容器会被 clamp 成 0 —— 那时的 scroll 事件
   必须忽略，否则会把好端端的记录冲成 0。 */
let trackedContainer: HTMLElement | null = null
let viewportActive = true

function onTrackedScroll(): void {
  if (!viewportActive || !trackedContainer) return
  const record = viewports[mode.value]
  record.container = trackedContainer
  record.top = trackedContainer.scrollTop
  record.left = trackedContainer.scrollLeft
}

function attachViewportTracker(): void {
  const container = findScrollContainer(bodyRef.value)
  if (container === trackedContainer) return
  trackedContainer?.removeEventListener('scroll', onTrackedScroll)
  trackedContainer = container
  trackedContainer?.addEventListener('scroll', onTrackedScroll, { passive: true })
}

/* 路由级 keepAlive：切到别的会话（/chat?session=…）再回到 /modes 时模式可能没变，
   上面的 watch 不会触发，所以视口要靠 activated/deactivated 这一对钩子存取。
   路由的 contentScrollBehavior 会在**下一帧**把 #content 滚回 0（fresh nav），
   因此恢复必须排在那之后 —— 先立即写一次，再在下一帧补写一次。 */
function applyStoredViewport(): void {
  restoreViewport(bodyRef.value, viewports[mode.value])
}

onMounted(() => {
  attachViewportTracker()
})

onDeactivated(() => {
  viewportActive = false
})
onActivated(() => {
  viewportActive = true
  attachViewportTracker()
  applyStoredViewport()
  void nextTick(applyStoredViewport)
  if (typeof requestAnimationFrame === 'function') requestAnimationFrame(applyStoredViewport)
})

onBeforeUnmount(() => {
  trackedContainer?.removeEventListener('scroll', onTrackedScroll)
  trackedContainer = null
})

/* ── Real video generation (video-gen batch) ── */

const videoCanvasRef = useTemplateRef<VideoCanvasHandle>('videoCanvasRef')

/**
 * 真实生成链路：VideoCanvas 事件 → useCapabilityPacks().run('image-design')
 * → 成功调 canvas.markNodeReady，失败调 canvas.markNodeFailed 并显示
 * 「生成服务未就绪」横幅。绝不伪造已生成：后端未接线时 run() 返回
 * PACK_NOT_WIRED / PACK_RPC_PENDING，节点标 failed，横幅写清原因。
 */
const videoGen = useVideoGeneration({
  canvas: () => videoCanvasRef.value,
  runner: () => useCapabilityPacks(),
})

/** 失败横幅（videoGen.notice 的同一引用；成功时为 null）。 */
const generationNotice = videoGen.notice

function dismissGenerationNotice(): void {
  videoGen.dismissNotice()
}

/**
 * Canvas 兼容护栏：useVideoGeneration 假定画布暴露 nodes 与
 * markNodeGenerating/markNodeReady/markNodeFailed（见 useVideoGeneration
 * 的 VideoCanvasHandle）。设计版 / A 批版画布缺其中几项时，
 * requestGeneration / regenerateNode 会在 try 覆盖不到的位置抛错；
 * 这里接住它，娃娃置 error 并出横幅写清缺什么，绝不让娃娃卡在 working，
 * 也绝不把这次失败说成一次生成。画布三方合并落地后此分支不再触发。
 */
function reportCanvasApiMissing(error: unknown): void {
  const detail = error instanceof Error ? error.message : String(error)
  generationNotice.value = {
    code: 'CANVAS_API_MISSING',
    message: `画布未暴露生成接口（缺 markNodeGenerating / nodes 等）：请先合并且升级 VideoCanvas 再生成。底层错误：${detail}。未生成任何内容。`,
    nodeId: '',
    at: Date.now(),
  }
  dollState.value = 'error'
  scheduleIdle()
}

/* ── Child events → one status outlet + request list ── */

/**
 * 视频生成：设计版的请求记录（addRequest）+ 真实生成链路。
 * 娃娃状态由生成结果决定：ready → done；ignored（画布不在 / 在途重复）
 * → idle；其余失败 → error（横幅已写清原因）。
 */
async function onVideoGeneration(payload: {
  nodeId: string
  kind: VideoNodeKind
  prompt: string
}): Promise<void> {
  addRequest(`视频 · 生成 ${payload.kind}（${payload.nodeId}）`)
  clearWorkTimers()
  dollState.value = 'working'
  try {
    const outcome = await videoGen.requestGeneration(payload)
    dollState.value = outcome === 'ready' ? 'done' : outcome === 'ignored' ? 'idle' : 'error'
  } catch (error: unknown) {
    reportCanvasApiMissing(error)
    return
  }
  scheduleIdle()
}

async function onVideoRegenerate(payload: { nodeId: string }): Promise<void> {
  addRequest(`视频 · 重新生成一镜（${payload.nodeId}）`)
  clearWorkTimers()
  dollState.value = 'working'
  try {
    const outcome = await videoGen.regenerateNode(payload.nodeId)
    dollState.value = outcome === 'ready' ? 'done' : outcome === 'ignored' ? 'idle' : 'error'
  } catch (error: unknown) {
    reportCanvasApiMissing(error)
    return
  }
  scheduleIdle()
}

function onVideoExport(payload: { readyShotIds: string[] }): void {
  const outcome = resolveVideoExport(videoCanvasRef.value, payload.readyShotIds)
  addRequest(`视频 · 导出 ${payload.readyShotIds.length} 个就绪镜头`)
  if (outcome.notice) generationNotice.value = { ...outcome.notice, nodeId: '', at: Date.now() }
  dollState.value = outcome.dollState === 'error' ? 'error' : 'idle'
}

function onCodingRun(payload: { kind: 'run' | 'test'; projectId: string }): void {
  addRequest(`编程 · 请求${payload.kind === 'run' ? '运行' : '测试'}（${payload.projectId}）`)
  /* A-03（2026-11-30 闭环审计）：旧 onWorking() 在 1200ms 后无条件闪
   * done——与真实运行结果无关，一次失败的测试也会闪“完成了”。
   * Run/Test 的娃娃状态必须等真实结果回调（成功→done，失败→error，
   * 无后端→保持 idle 并出诚实横幅）。本层未接后端（CodingWorkspace 的
   * Run/Test 按钮已禁用并标“未接通”），这里只记请求，不动娃娃状态；
   * 接线后再按真实结果驱动。onWorking 已删除。 */
}

function onCodingProjectSwitch(payload: { id: string }): void {
  addRequest(`编程 · 切换到项目 ${payload.id}`)
}

function onOfficeExport(payload: { format: string; filename: string }): void {
  addRequest(`办公 · 已导出 ${payload.filename}`)
  dollState.value = 'done'
  workTimers.push(window.setTimeout(() => { dollState.value = 'idle' }, 1500))
}

function onOfficePack(format: 'docx' | 'pptx'): void {
  // A5 已把 office-docs 接线（见 MERGE-REPORT §4）；文案不再写“未接线”。
  addRequest(`办公 · 请求导出 .${format}（office-docs）`)
}

function onOfficeDocType(docType: string): void {
  addRequest(`办公 · 切换到 ${docType}`)
}

/* ── Composer ── */

/** 真正把一条文字交给模型通道（消息气泡 + 请求台账 + ComposerBridge）。 */
async function dispatchComposer(text: string, modeId: ModeId): Promise<void> {
  msgCounter += 1
  messages.value.push({ id: `msg-${msgCounter}`, role: 'user', text, time: nowTime() })
  emit('composer-send', { text, mode: modeId })
  addRequest(`消息 · ${text.length > 18 ? `${text.slice(0, 18)}…` : text}`)

  /* P0-8：经 ComposerBridge 真发。有通道（桌面在线同源网关 chat.send）
   * 才把消息交给模型；无通道保持 A-02 诚实空态——只记本地、不演状态机、
   * 不伪造 assistant 回复。relay 云主干待 T04 配置后由 bridge 内部接入。 */
  const result = await composerBridge.dispatchToModel(text, modeId, selectedModelId.value || undefined)
  if (result.sent) {
    // 真发送：只呈现网关确实返回的回执摘要，绝不自行生成回复内容。
    composerNote.value = t('modesView.bridgeSent', { channel: result.channel })
    if (result.receipt) {
      addRequest(`${t('modesView.bridgeReceipt')} ${result.receipt}`)
    }
  } else {
    composerNote.value = t('modesView.bridgeOffline')
  }
}

/** 排队输入冲刷（Task 1.3.3）：某模式回到 idle 时把它队列里的文字按顺序各发一次。
 *  `splice` 一次取走整队，重入由 flushing 集合挡住 —— 任何一条都只会被发一次。 */
const flushingModes = new Set<ModeId>()
let suppressQueueFlush = false

async function flushQueue(modeId: ModeId): Promise<void> {
  if (flushingModes.has(modeId)) return
  const state = inputStates[modeId]
  if (!state.queue.length) return
  flushingModes.add(modeId)
  try {
    const queued = state.queue.splice(0, state.queue.length)
    for (const text of queued) {
      await dispatchComposer(text, modeId)
    }
  } finally {
    flushingModes.delete(modeId)
  }
}

watch(isWorking, (working, wasWorking) => {
  if (working || !wasWorking || suppressQueueFlush) return
  void flushQueue(mode.value)
})

async function sendComposer(): Promise<void> {
  const state = activeInput.value
  const text = state.draft.trim()
  if (!text) return
  state.draft = ''
  if (isWorking.value) {
    // 模型还在工作：不静默丢弃，排队；该模式回到 idle 时按顺序发出。
    state.queue.push(text)
    return
  }
  await dispatchComposer(text, mode.value)
}

function stopWorking(): void {
  clearWorkTimers()
  // 显式停止不是「完成」：队列原样留着，回到该模式仍可见、可继续冲刷。
  suppressQueueFlush = true
  dollState.value = 'idle'
  void nextTick(() => {
    suppressQueueFlush = false
  })
}

function onAttach(): void {
  attachNote.value = '附件尚未接线 —— 本层不上传文件。'
  emit('composer-attach', { mode: mode.value })
}

function copyMessage(id: string): void {
  const msg = messages.value.find((m) => m.id === id)
  if (!msg) return
  const clipboard = (navigator as Navigator & { clipboard?: Clipboard }).clipboard
  if (clipboard?.writeText) {
    clipboard.writeText(msg.text).then(
      () => { copiedId.value = id },
      () => { copiedId.value = null },
    )
  }
}

defineExpose({
  mode,
  dollState,
  tasksOpen,
  requests,
  messages,
  composerText,
  isWorking,
  statusText,
  switchMode,
  toggleTasks,
  sendComposer,
  stopWorking,
})
</script>

<style scoped>
.modes {
  min-height: 100%;
  background: var(--mode-bg);
  color: var(--mode-ink);
  font-family: var(--font-body);
  /* Mode switch: background + accent cross-fade, never a snap (ref §5.2). */
  transition: background-color var(--dur-base) var(--ease-out), color var(--dur-base) var(--ease-out);
}
/* Scrim header (ref #5): frosted, translucent, no solid bar, no
   divider line — content fades underneath instead of hitting a rule. */
.modes__header {
  position: sticky;
  top: 0;
  z-index: 10;
  display: flex;
  align-items: center;
  gap: var(--sp-4);
  padding: 16px 20px;
  background: color-mix(in srgb, var(--mode-bg) 78%, transparent);
  backdrop-filter: blur(20px) saturate(180%);
  -webkit-backdrop-filter: blur(20px) saturate(180%);
  mask-image: linear-gradient(to bottom, black 82%, transparent 100%);
  -webkit-mask-image: linear-gradient(to bottom, black 82%, transparent 100%);
}
.modes__title h1 {
  font-family: var(--font-display);
  font-size: var(--fs-lg);
  margin: 0;
}
.modes__status {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-2);
  margin-top: var(--sp-2);
  padding: var(--sp-1) var(--sp-3) var(--sp-1) var(--sp-2);
  border: 1px solid transparent;
  border-radius: 999px;
  background: transparent;
  color: var(--mode-muted);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
}
.modes__status:hover {
  border-color: var(--mode-border);
}
.modes__status.is-working {
  color: var(--mode-accent);
  background: var(--mode-accent-soft);
}
.modes__status-dot {
  width: 8px;
  height: 8px;
  flex-shrink: 0;
  border-radius: 999px;
  background: var(--mode-muted);
}
.modes__status-dot.is-working {
  background: var(--mode-accent);
  animation: modes-breathe var(--dur-ambient-2400) ease-in-out infinite;
}
@keyframes modes-breathe {
  0%, 100% { opacity: 0.45; transform: scale(0.85); }
  50% { opacity: 1; transform: scale(1.15); }
}
.modes__status-caret {
  font-size: 11px;
  opacity: 0.7;
}
/* P0-6 模型切换入口：作为 header flex item，不插入 topbar--chat grid 的
   in-flow 子元素（那个坑会换行溢出）。紧凑内联，状态徽标跟随可用态。 */
.modes__model-picker {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-1) var(--sp-2);
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-md);
  background: var(--mode-surface);
  font-size: 12px;
}
.modes__model-label { color: var(--mode-muted); white-space: nowrap; }
.modes__model-select {
  max-width: 180px;
  padding: 2px 6px;
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-sm);
  background: var(--mode-surface-raised);
  color: var(--mode-ink);
  font: inherit;
}
.modes__model-select:disabled { opacity: 0.6; cursor: not-allowed; }
.modes__model-catalog { white-space: nowrap; opacity: 0.6; font-size: 11px; color: var(--mode-muted); }
.modes__model-state { white-space: nowrap; opacity: 0.75; }
.modes__model-state.is-available { color: var(--mode-success); }
.modes__model-state.is-unavailable { color: var(--mode-muted); }
.modes__switch {
  margin-left: auto;
  display: flex;
  gap: var(--sp-2);
}
.modes__switch button {
  border: 1px solid var(--mode-muted);
  background: transparent;
  color: var(--mode-ink);
  border-radius: var(--radius-md);
  padding: var(--sp-2) var(--sp-4);
  cursor: pointer;
  font: inherit;
  transition: background-color var(--dur-base) var(--ease-out), border-color var(--dur-base) var(--ease-out), color var(--dur-base) var(--ease-out);
}
.modes__switch button.is-active {
  background: var(--mode-accent);
  color: var(--mode-bg);
  border-color: var(--mode-accent);
}
.modes__body {
  padding: 16px 20px;
}
/* 骨架布局本身在 shells/*.vue；这里只保留被注入各骨架区域的控件条与模式卡外观。 */
.modes__toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-3);
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--radius-md);
  font-size: var(--fs-xs);
}
.modes__toolbar-label { font-weight: 700; letter-spacing: 0.06em; }
.modes__toolbar-meta { opacity: 0.7; }
.modes__toolbar--video {
  background: var(--mode-accent-soft);
  border: 1px solid var(--mode-accent);
  border-radius: var(--radius-pill);
}
.modes__toolbar--coding {
  background: var(--mode-surface-raised);
  border-left: 4px solid var(--mode-accent);
  font-family: var(--font-mono);
}
.modes__toolbar--office {
  background: var(--mode-surface-raised);
  border-bottom: 1px solid var(--mode-border);
}
.modes__card {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: var(--sp-2);
  padding: var(--sp-4);
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-lg);
  background: var(--mode-surface);
  color: var(--mode-ink);
  font: inherit;
  text-align: left;
  cursor: pointer;
  transition: background-color var(--motion-micro), border-color var(--motion-micro), color var(--motion-micro);
}
.modes__card:hover {
  border-color: var(--mode-accent);
  background: var(--mode-accent-soft);
}
.modes__card[aria-pressed='true'] {
  border-color: var(--mode-accent);
}
.modes__card-label {
  font-size: var(--fs-md);
  font-weight: 600;
}
.modes__card-hint {
  font-size: var(--fs-xs);
  color: var(--mode-muted);
}
.modes__queue {
  list-style: none;
  max-width: 760px;
  margin: var(--sp-2) auto 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}
.modes__queue-item {
  padding: var(--sp-1) var(--sp-3);
  border: 1px dashed var(--mode-border);
  border-radius: var(--radius-sm);
  background: var(--mode-surface);
  color: var(--mode-muted);
  font-size: var(--fs-xs);
}
/* Generation failure banner (video-gen batch): shown only when the
   real chain failed — the canvas never pretends a request succeeded. */
.modes__gen-notice {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-2);
  margin-bottom: var(--sp-3);
  padding: var(--sp-3) var(--sp-3);
  border: 1px solid var(--danger-ink);
  border-radius: var(--radius-md);
  background: var(--danger-wash);
  font-size: 13px;
}
.modes__gen-notice code {
  font-family: monospace;
  font-size: 12px;
  opacity: 0.8;
}
.modes__gen-notice button {
  margin-left: auto;
  border: 1px solid var(--mode-muted);
  background: transparent;
  color: var(--mode-ink);
  border-radius: var(--radius-sm);
  padding: var(--sp-1) var(--sp-3);
  cursor: pointer;
  font: inherit;
}

/* Chat bubbles (ref #1): asymmetric corners, no avatars on rows,
   timestamp + actions only on hover / focus. */
.modes__chat {
  display: flex;
  flex-direction: column;
  gap: 20px;
  padding: 8px 20px 16px;
}
.msg {
  display: flex;
  flex-direction: column;
  max-width: 72%;
}
.msg--user {
  align-self: flex-end;
  align-items: flex-end;
}
.msg--assistant {
  align-self: flex-start;
  align-items: flex-start;
}
.msg__bubble {
  padding: var(--sp-3) var(--sp-4);
  font-size: var(--fs-md);
  line-height: 1.6;
  word-break: break-word;
}
.msg--user .msg__bubble {
  background: var(--mode-user-bubble);
  color: var(--mode-user-bubble-text);
  border-radius: var(--mode-bubble-radius) var(--mode-bubble-radius) var(--mode-bubble-tail) var(--mode-bubble-radius);
}
.msg--assistant .msg__bubble {
  background: var(--mode-assistant-bubble);
  color: var(--mode-assistant-bubble-text);
  border-radius: var(--mode-bubble-radius) var(--mode-bubble-radius) var(--mode-bubble-radius) var(--mode-bubble-tail);
}
.msg__meta {
  display: flex;
  gap: var(--sp-2);
  align-items: center;
  margin-top: var(--sp-1);
  opacity: 0;
  transition: opacity var(--dur-fast) var(--ease-out);
}
.msg:hover .msg__meta,
.msg:focus-within .msg__meta {
  opacity: 1;
}
.msg__time {
  font-size: 11px;
  color: var(--mode-muted);
}
.msg__action {
  background: none;
  border: none;
  padding: 0;
  color: var(--mode-muted);
  font: inherit;
  font-size: 11px;
  cursor: pointer;
}
.msg__action:hover {
  color: var(--mode-accent);
}

/* Composer (ref #3): one frosted pill, floating with a fixed gap
   from the bottom edge — never glued to it. */
.modes__composer-wrap {
  position: sticky;
  bottom: 0;
  z-index: 10;
  padding: 8px 20px 16px;
}
.modes__composer {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  max-width: 760px;
  margin: 0 auto;
  padding: var(--sp-2) var(--sp-2) var(--sp-2) var(--sp-2);
  border: 1px solid var(--mode-border);
  border-radius: 999px;
  background: color-mix(in srgb, var(--mode-surface) 72%, transparent);
  backdrop-filter: blur(20px) saturate(180%);
  -webkit-backdrop-filter: blur(20px) saturate(180%);
  box-shadow: 0 2px 8px var(--pet-hairline-8);
}
.modes__composer-attach {
  flex-shrink: 0;
  width: 32px;
  height: 32px;
  border: none;
  border-radius: 999px;
  background: transparent;
  color: var(--mode-muted);
  font-size: var(--fs-lg);
  line-height: 1;
  cursor: pointer;
}
.modes__composer-attach:hover {
  color: var(--mode-accent);
  background: var(--mode-accent-soft);
}
.modes__composer-input {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  resize: none;
  background: transparent;
  color: var(--mode-ink);
  font: inherit;
  font-size: var(--fs-md);
  line-height: 1.5;
  padding: var(--sp-2) var(--sp-1);
}
.modes__composer-send {
  flex-shrink: 0;
  width: 32px;
  height: 32px;
  border: none;
  border-radius: 999px;
  background: var(--mode-accent);
  color: var(--mode-bg);
  font-size: 16px;
  line-height: 1;
  cursor: pointer;
}
.modes__composer-send:disabled {
  opacity: 0.4;
  cursor: default;
}
/* Round = send, square = stop (ref #3 — shape semantics). */
.modes__composer-stop {
  flex-shrink: 0;
  width: 32px;
  height: 32px;
  border: none;
  border-radius: var(--radius-sm);
  background: var(--mode-accent);
  color: var(--mode-bg);
  font-size: 12px;
  line-height: 1;
  cursor: pointer;
}
.modes__composer-note {
  max-width: 760px;
  margin: var(--sp-2) auto 0;
  text-align: center;
  font-size: 12px;
  color: var(--mode-muted);
}

@media (prefers-reduced-motion: reduce) {
  .modes__status-dot.is-working {
    animation: none;
    opacity: 1;
  }
  .modes,
  .modes__switch button {
    transition: none;
  }
}

/* 390 实测：头部四个 flex 项（娃娃 / 标题 / 模型入口 / 模式切换）排成一行时宽 655px，
   模式切换整组落在视口外、模型入口右缘也被裁。这一档改成两列三行栅格：娃娃占左侧
   两行，标题与模型入口上下排在右侧，模式切换独占最后一行并均分宽度；头部底部的
   渐隐遮罩同时关掉，否则最后一行会被遮罩吃掉一截。 */
@media (max-width: 480px) {
  .modes__header {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-areas:
      'doll title'
      'doll picker'
      'switch switch';
    column-gap: var(--sp-4);
    row-gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-4);
    mask-image: none;
    -webkit-mask-image: none;
  }
  .modes__header > .doll {
    grid-area: doll;
    align-self: center;
    /* 状态视频层是 position:absolute; inset:0；娃娃自己的盒子不定位、不占位时视频会漂到
       头部中央压住模型入口，这一档把它钉回自己的 96px 盒子里。 */
    position: relative;
    width: 96px;
    height: 96px;
  }
  .modes__title {
    grid-area: title;
    min-width: 0;
  }
  .modes__model-picker {
    grid-area: picker;
    min-width: 0;
  }
  /* 文字标签与 select 的 aria-label 同文，这一档让位给 select 本身，
     否则「Not available」在 214px 的格子里被裁成半句。 */
  .modes__model-label {
    display: none;
  }
  .modes__model-select {
    flex: 1 1 auto;
    max-width: none;
    min-width: 0;
  }
  .modes__switch {
    grid-area: switch;
    margin-left: 0;
  }
  .modes__switch button {
    flex: 1 1 auto;
  }
}
</style>
