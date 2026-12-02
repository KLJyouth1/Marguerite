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
      <DollCompanion :state="dollState" :mode="mode" :size="96" />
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

    <!-- Level 3: what has been requested so far (honest: requested,
         never claimed as done — completion is reported by the host). -->
    <section
      v-if="tasksOpen"
      id="modes-task-list"
      class="modes__tasks"
      data-testid="mode-task-list"
      :aria-label="t('modesView.x74')"
    >
      <h2 class="modes__tasks-title">{{ t('modesView.x75') }}</h2>
      <ul v-if="requests.length" class="modes__tasks-list">
        <li v-for="req in requests" :key="req.id" class="modes__task" data-testid="mode-task">
          <span class="modes__task-dot" aria-hidden="true" />
          <span class="modes__task-label">{{ req.label }}</span>
          <span class="modes__task-state">{{ t('modesView.x76') }}</span>
        </li>
      </ul>
      <p v-else class="modes__tasks-empty">{{ t('modesView.x77') }}</p>
    </section>

    <main class="modes__body">
      <div
        v-if="mode === 'video' && generationNotice"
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
        v-if="mode === 'video'"
        ref="videoCanvasRef"
        :initial-nodes="savedProject?.nodes"
        :initial-links="savedProject?.links"
        :initial-character="savedProject?.character ?? undefined"
        @project-changed="onProjectChanged"
        @regenerate-requested="onVideoRegenerate"
        @request-generation="onVideoGeneration"
        @export-requested="onVideoExport"
      />
      <CodingWorkspace
        v-else-if="mode === 'coding'"
        @run-requested="onCodingRun"
        @project-switch="onCodingProjectSwitch"
      />
      <OfficeStudio
        v-else-if="mode === 'office'"
        @exported="onOfficeExport"
        @office-pack-requested="onOfficePack"
        @doc-type-change="onOfficeDocType"
      />
      <section v-else class="modes__home">
        <p>{{ t('modesView.x80') }}</p>
      </section>
      <!-- Skill Garden (P2 stage 1): embedded garden section, filtered by
           the current mode. Seeds are local + traceable; no backend calls. -->
      <SkillGarden :mode="mode" data-testid="modes-garden" />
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
          v-if="!isWorking"
          type="button"
          class="modes__composer-send"
          data-testid="composer-send"
          :aria-label="t('terminal.send')"
          :disabled="!composerText.trim()"
          @click="sendComposer"
        >
          ↑
        </button>
        <button
          v-else
          type="button"
          class="modes__composer-stop"
          data-testid="composer-stop"
          :aria-label="t('plugins.toggle.mcpStop')"
          @click="stopWorking"
        >
          ■
        </button>
      </div>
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
import { computed, onBeforeUnmount, ref, useTemplateRef } from 'vue'
import DollCompanion from './DollCompanion.vue'
import VideoCanvas, { type CanvasLink, type CharacterSheet, type VideoNode } from './VideoCanvas.vue'
import CodingWorkspace from './CodingWorkspace.vue'
import OfficeStudio from './OfficeStudio.vue'
import SkillGarden from './SkillGarden.vue'
import { isModeId, modeCssVars, type ModeId } from './tokens'
import { loadStoredProject, saveStoredProject } from './modesProjectStorage'
import type { DollState } from './DollCompanion.vue'
import { useCapabilityPacks } from '../../capabilities/packs/store'
import { useVideoGeneration, type VideoCanvasHandle, type VideoNodeKind } from './useVideoGeneration'
import { resolveVideoExport } from '../../composables/useVideoExportHonesty'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

/**
 * initialMode exists so the router can deep-link straight into a mode,
 * e.g. a `/modes/coding` route (or `?mode=coding`) rendering
 * `<ModesView initial-mode="coding" />`. Without it, every route entry
 * would always land on Video and the nav could not link to Coding/Office
 * directly. Invalid values fall back to 'video' at runtime.
 * 未传 initialMode 时（路由 /modes 无参数）恢复上次模式（见
 * loadStoredMode，A-11）；所以这里不给 'video' 默认值——给了默认值
 * 就分不清“路由显式要 video”还是“路由没给”，恢复逻辑永远走不到。
 */
const props = defineProps<{ initialMode?: ModeId }>()

const emit = defineEmits<{
  (e: 'composer-send', payload: { text: string; mode: ModeId }): void
  (e: 'composer-attach', payload: { mode: ModeId }): void
}>()

const modes: Array<{ id: ModeId; label: string }> = [
  { id: 'home', label: '主页' },
  { id: 'video', label: '视频' },
  { id: 'coding', label: '编程' },
  { id: 'office', label: '办公' },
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

/* ── Mode persistence (A-11, 2026-11-30 闭环审计）────────────── */
/** 上次切到的模式存在本机；路由显式给模式（/modes/coding）时路由优先，
 * 否则恢复上次模式；非法值回落 video。只读 localStorage，不上传。 */
const MODE_STORAGE_KEY = 'marguerite.modes.mode.v1'
function loadStoredMode(): ModeId | null {
  try {
    const raw = window.localStorage.getItem(MODE_STORAGE_KEY)
    return raw !== null && isModeId(raw) ? raw : null
  } catch (error) {
    // 本机存储不可读时回落到默认模式；记一条告警便于排查，不打断页面。
    console.warn('[F10] stored mode read failed', error)
    return null
  }
}
function saveStoredMode(next: ModeId): void {
  try {
    window.localStorage.setItem(MODE_STORAGE_KEY, next)
  } catch (error) {
    // 本机存储不可写时模式只留在内存里；记一条告警，不弹提示。
    console.warn('[F10] stored mode save failed', error)
  }
}

const mode = ref<ModeId>(
  props.initialMode !== undefined && isModeId(props.initialMode)
    ? props.initialMode
    : (loadStoredMode() ?? 'video'),
)
const dollState = ref<DollState>('idle')
const tasksOpen = ref(false)
const requests = ref<ModeRequest[]>([])
const messages = ref<ChatMessage[]>([])
const composerText = ref('')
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

function switchMode(next: ModeId): void {
  mode.value = next
  saveStoredMode(next)
  clearWorkTimers()
  /* A-01（2026-11-30 闭环审计）：切模式只换视觉与内容，不动娃娃状态。
   * 旧代码每次切模式都把娃娃置 working、900ms 后回 idle——没有任何真实
   * Agent 事件，违反“思考/工作/完成/出错只接真实 Agent 事件，绝不伪造”。 */
  dollState.value = 'idle'
}

function toggleTasks(): void {
  tasksOpen.value = !tasksOpen.value
}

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

function sendComposer(): void {
  const text = composerText.value.trim()
  if (!text || isWorking.value) return
  msgCounter += 1
  messages.value.push({ id: `msg-${msgCounter}`, role: 'user', text, time: nowTime() })
  composerText.value = ''
  emit('composer-send', { text, mode: mode.value })
  addRequest(`消息 · ${text.length > 18 ? `${text.slice(0, 18)}…` : text}`)
  /* A-02（2026-11-30 闭环审计）：旧代码无后端却演完整状态机
   * thinking→working→凭空追加一条 assistant 回复→done，是定时器
   * 驱动的假链路。未接后端时只追加用户消息 + 一条诚实提示，娃娃
   * 保持 idle，绝不伪造 thinking/working/done 与回复；等后端接线后
   * 再按真实事件驱动。 */
  composerNote.value = '未接后端：消息未发送。Composer 尚未接后端，这条消息只记在本地，未交给任何模型；娃娃不演思考 / 工作 / 完成。'
}

function stopWorking(): void {
  clearWorkTimers()
  dollState.value = 'idle'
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
  gap: 16px;
  padding: 16px 20px;
  background: color-mix(in srgb, var(--mode-bg) 78%, transparent);
  backdrop-filter: blur(20px) saturate(180%);
  -webkit-backdrop-filter: blur(20px) saturate(180%);
  mask-image: linear-gradient(to bottom, black 82%, transparent 100%);
  -webkit-mask-image: linear-gradient(to bottom, black 82%, transparent 100%);
}
.modes__title h1 {
  font-family: var(--font-display);
  font-size: 20px;
  margin: 0;
}
.modes__status {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  margin-top: 6px;
  padding: 4px 10px 4px 6px;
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
  animation: modes-breathe 2.4s ease-in-out infinite;
}
@keyframes modes-breathe {
  0%, 100% { opacity: 0.45; transform: scale(0.85); }
  50% { opacity: 1; transform: scale(1.15); }
}
.modes__status-caret {
  font-size: 10px;
  opacity: 0.7;
}
.modes__switch {
  margin-left: auto;
  display: flex;
  gap: 8px;
}
.modes__switch button {
  border: 1px solid var(--mode-muted);
  background: transparent;
  color: var(--mode-ink);
  border-radius: var(--radius-md);
  padding: 8px 14px;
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
.modes__home {
  padding: 48px 0;
  text-align: center;
  opacity: 0.8;
}
/* Generation failure banner (video-gen batch): shown only when the
   real chain failed — the canvas never pretends a request succeeded. */
.modes__gen-notice {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-bottom: 12px;
  padding: 10px 12px;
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
  padding: 4px 10px;
  cursor: pointer;
  font: inherit;
}

/* Request list (level 3): cards, not log lines. */
.modes__tasks {
  margin: 0 20px;
  padding: 12px 14px;
  border: 1px solid var(--mode-border);
  border-radius: var(--radius-lg);
  background: var(--mode-surface);
}
.modes__tasks-title {
  margin: 0 0 8px;
  font-size: 12px;
  font-weight: 600;
  color: var(--mode-muted);
}
.modes__tasks-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.modes__task {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
}
.modes__task-dot {
  width: 7px;
  height: 7px;
  flex-shrink: 0;
  border-radius: 999px;
  background: var(--mode-accent);
}
.modes__task-state {
  margin-left: auto;
  color: var(--mode-muted);
  font-size: 12px;
  white-space: nowrap;
}
.modes__tasks-empty {
  margin: 0;
  color: var(--mode-muted);
  font-size: 13px;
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
  padding: 10px 14px;
  font-size: 15px;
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
  gap: 8px;
  align-items: center;
  margin-top: 4px;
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
  gap: 8px;
  max-width: 760px;
  margin: 0 auto;
  padding: 6px 8px 6px 6px;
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
  font-size: 20px;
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
  font-size: 15px;
  line-height: 1.5;
  padding: 6px 4px;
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
  margin: 8px auto 0;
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
</style>
