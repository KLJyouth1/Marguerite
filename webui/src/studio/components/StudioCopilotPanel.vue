<template>
  <div class="copilot" data-testid="studio-copilot">
    <div ref="threadRef" class="copilot__thread">
      <div v-if="!messages.length" class="copilot__empty">
        <div class="copilot__empty-title">{{ t('studio.copilot.emptyTitle') }}</div>
        <p class="copilot__empty-hint">{{ t('studio.copilot.emptyHint') }}</p>
        <button
          v-for="example in examples"
          :key="example"
          type="button"
          class="copilot__example"
          @click="useExample(example)"
        >
          {{ example }}
        </button>
      </div>

      <section class="copilot__skills" :aria-label="t('studio.copilot.skillsTitle')">
        <button
          class="copilot__skills-toggle"
          type="button"
          data-testid="studio-skills-toggle"
          :aria-expanded="skillsOpen"
          aria-controls="studio-copilot-skills"
          @click="toggleSkills"
        >
          {{ t('studio.copilot.skillsTitle') }}
        </button>
        <div v-if="skillsOpen" id="studio-copilot-skills" class="copilot__skills-content">
          <input
            v-model="skillQuery"
            class="copilot__skill-search"
            type="search"
            data-testid="studio-skill-search"
            :placeholder="t('studio.copilot.skillSearchPlaceholder')"
          />
          <p v-if="skillsLoading" class="copilot__hint" data-testid="studio-skills-loading">
            {{ t('studio.copilot.skillsLoading') }}
          </p>
          <p v-else-if="skillsLoaded" class="copilot__hint" data-testid="studio-skill-insert-hint">
            {{ t('studio.copilot.skillInsertHint') }}
          </p>
          <p v-if="skillsError" class="copilot__error" role="alert" data-testid="studio-skills-error">
            {{ t('studio.copilot.skillsLoadFailed', { error: skillsError }) }}
            <button class="copilot__retry" type="button" data-testid="studio-skills-retry" @click="loadSkills">
              {{ t('studio.copilot.skillsRetry') }}
            </button>
          </p>
          <p v-else-if="skillsLoaded && !filteredSkills.length" class="copilot__hint">{{ t('studio.copilot.noSkills') }}</p>
          <div v-else-if="skillsLoaded" class="copilot__skill-list">
            <button
              v-for="skill in filteredSkills"
              :key="skill.name"
              class="copilot__skill"
              type="button"
              :data-testid="`studio-skill-${skill.name}`"
              :title="skill.description || skill.name"
              @click="insertSkill(skill)"
            >
              {{ skill.name }}
            </button>
          </div>
        </div>
      </section>

      <article
        v-for="message in messages"
        :key="message.id"
        class="copilot__message"
        :class="`is-${message.role}`"
      >
        <div class="copilot__meta">
          <span>{{ message.role === 'user' ? t('studio.copilot.you') : t('studio.copilot.assistant') }}</span>
          <span v-if="message.isLocal" class="copilot__badge">{{ t('studio.copilot.localTag') }}</span>
        </div>
        <p class="copilot__text">{{ message.text }}</p>
        <div v-if="message.chips?.length" class="copilot__chips">
          <button
            v-for="chip in message.chips"
            :key="chip.id"
            type="button"
            class="copilot__chip"
            @click="focusShot(chip.id)"
          >
            {{ chip.title }}
          </button>
        </div>
      </article>

      <p v-if="streaming" class="copilot__typing">{{ t('studio.copilot.sending') }}</p>
      <p v-if="historyError" class="copilot__error" role="alert" data-testid="studio-history-error">
        {{ t('studio.copilot.historyLoadFailed', { error: historyError }) }}
        <button class="copilot__retry" type="button" data-testid="studio-history-retry" @click="loadHistory">
          {{ t('studio.copilot.historyRetry') }}
        </button>
      </p>
      <p v-if="failed" class="copilot__error">{{ t('studio.copilot.failed', { error: failed }) }}</p>
    </div>

    <form class="copilot__composer" @submit.prevent="onSend">
      <textarea
        ref="composerRef"
        v-model="draft"
        class="copilot__input"
        rows="2"
        :placeholder="t('studio.copilot.placeholder')"
        :disabled="streaming || !project"
        @keydown="onComposerKeydown"
      />
      <div class="copilot__actions">
        <span class="copilot__hint">{{ t('studio.copilot.hint') }}</span>
        <button type="submit" class="copilot__send" :disabled="!canSend">
          {{ streaming ? t('studio.copilot.sending') : t('studio.copilot.send') }}
        </button>
      </div>
    </form>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRpcStore } from '@/stores/rpc'
import { useStudioStore } from '@/studio/store'
import { parseCanvasCommand } from '@/studio/copilot'
import { createClientMessageId, createClientRequestId } from '@/utils/chat/messageIdentity'
import { frameSessionKey } from '@/utils/chat/streamEvents'
import type { RpcEventHandler } from '@/lib/rpc'
import { localizedSkillDescription, normalizeSkill } from '@/composables/skills/useSkillsCatalog'
import type { Skill } from '@/types/skills'

type MessageStatus = 'done' | 'streaming'

interface CopilotChip {
  id: string
  title: string
}

interface CopilotMessage {
  id: string
  role: 'user' | 'assistant'
  text: string
  status: MessageStatus
  isLocal?: boolean
  chips?: CopilotChip[]
}

interface BufferedCopilotFrame {
  event: string
  payload: unknown
  meta?: unknown
}

interface ActiveCopilotTurn {
  sessionKey: string
  clientRequestId: string
  taskId: string
  turnId: string
  responseTaskId: string
  responseTurnId: string
  bound: boolean
  pending: BufferedCopilotFrame[]
}

const { t, locale } = useI18n()
const rpc = useRpcStore()
const store = useStudioStore()

const project = computed(() => store.project)
const sessionKey = computed(() => (project.value ? `studio.${project.value.id}` : ''))
const examples = computed(() => [
  t('studio.copilot.example1'),
  t('studio.copilot.example2'),
  t('studio.copilot.example3'),
])

const messages = ref<CopilotMessage[]>([])
const draft = ref('')
const streaming = ref(false)
const failed = ref('')
const historyError = ref('')
const skills = ref<Skill[]>([])
const skillsError = ref('')
const skillsLoaded = ref(false)
const skillsLoading = ref(false)
const skillsOpen = ref(false)
const skillQuery = ref('')
let historyGeneration = 0
let messageGeneration = 0
let skillsGeneration = 0
let activeTurn: ActiveCopilotTurn | null = null
const filteredSkills = computed(() => {
  const query = skillQuery.value.trim().toLowerCase()
  const visible = query
    ? skills.value.filter(skill =>
      skill.name.toLowerCase().includes(query) ||
      localizedSkillDescription(skill, locale.value).toLowerCase().includes(query) ||
      (skill.triggers || []).some(trigger => trigger.toLowerCase().includes(query)),
    )
    : skills.value
  return visible.slice(0, 8)
})
const threadRef = ref<HTMLElement | null>(null)
const composerRef = ref<HTMLTextAreaElement | null>(null)

const canSend = computed(() => !!project.value && !streaming.value && draft.value.trim().length > 0)

function asRecord(value: unknown): Record<string, unknown> | null {
  return value && typeof value === 'object' ? (value as Record<string, unknown>) : null
}

function frameIdentity(payload: unknown, meta?: unknown): { taskId: string; turnId: string } {
  const metaRecord = asRecord(meta)
  const record = asRecord(payload)
  const read = (snake: string, camel: string) => {
    for (const source of [metaRecord, record]) {
      const value = source?.[snake] ?? source?.[camel]
      if (typeof value === 'string' && value.trim()) return value.trim()
    }
    return ''
  }
  return {
    taskId: read('task_id', 'taskId'),
    turnId: read('turn_id', 'turnId'),
  }
}

function frameClientRequestId(payload: unknown, meta?: unknown): string {
  for (const source of [asRecord(meta), asRecord(payload)]) {
    const value = source?.client_request_id
      ?? source?.clientRequestId
      ?? source?.client_message_id
      ?? source?.clientMessageId
    if (typeof value === 'string' && value.trim()) return value.trim()
  }
  return ''
}

function matchesTurn(payload: unknown, meta: unknown, turn: ActiveCopilotTurn): boolean {
  if (!turn.bound) return true
  const identity = frameIdentity(payload, meta)
  if (turn.responseTaskId && identity.taskId && identity.taskId !== turn.responseTaskId) return false
  if (turn.responseTurnId && identity.turnId && identity.turnId !== turn.responseTurnId) return false
  if (identity.taskId && turn.taskId) return identity.taskId === turn.taskId
  if (identity.turnId && turn.turnId) return identity.turnId === turn.turnId
  return true
}

function appendAssistantDelta(text: string): void {
  if (!text) return
  const last = messages.value[messages.value.length - 1]
  if (last && last.role === 'assistant' && last.status === 'streaming' && !last.isLocal) {
    messages.value = [...messages.value.slice(0, -1), { ...last, text: last.text + text }]
    return
  }
  messages.value = [
    ...messages.value,
    { id: createClientMessageId(), role: 'assistant', text, status: 'streaming' },
  ]
}

function doneTextSnapshot(payload: unknown): string | null {
  const record = asRecord(payload)
  const usage = asRecord(record?.usage)
  for (const source of [record, usage]) {
    for (const key of ['text_snapshot', 'textSnapshot'] as const) {
      const value = source?.[key]
      if (typeof value === 'string') return value
    }
  }
  for (const source of [usage, record]) {
    if (typeof source?.text === 'string' && source.text) return source.text
  }
  return null
}

function settleAssistant(snapshot: string | null = null): void {
  let hadStreaming = false
  const next: CopilotMessage[] = []
  for (const message of messages.value) {
    if (message.status !== 'streaming') {
      next.push(message)
      continue
    }
    hadStreaming = true
    if (snapshot === null) next.push({ ...message, status: 'done' })
    else next.push({ ...message, text: snapshot, status: 'done' })
  }
  if (snapshot && !hadStreaming) {
    next.push({ id: createClientMessageId(), role: 'assistant', text: snapshot, status: 'done' })
  }
  messages.value = next
}

function handleStreamFrame(event: string, payload: unknown, meta: unknown, turn: ActiveCopilotTurn): void {
  if (activeTurn !== turn || !matchesTurn(payload, meta, turn)) return
  if (event === 'session.event.text_delta') {
    const record = asRecord(payload)
    appendAssistantDelta(typeof record?.text === 'string' ? record.text : '')
    return
  }
  activeTurn = null
  streaming.value = false
  settleAssistant(event === 'session.event.done' ? doneTextSnapshot(payload) : null)
  if (event === 'session.event.error') {
    const record = asRecord(payload)
    const raw = record?.message ?? record?.error
    failed.value = typeof raw === 'string' && raw.trim() ? raw.trim() : 'unknown error'
  }
}

function bindTurn(turn: ActiveCopilotTurn, response: unknown): void {
  if (activeTurn !== turn || sessionKey.value !== turn.sessionKey) return
  const identity = frameIdentity(response)
  turn.responseTaskId = identity.taskId
  turn.responseTurnId = identity.turnId
  turn.taskId = identity.taskId || identity.turnId
  turn.turnId = identity.turnId || identity.taskId
  turn.bound = true
  const pending = turn.pending
  turn.pending = []
  for (const frame of pending) handleStreamFrame(frame.event, frame.payload, frame.meta, turn)
}

function bufferFrame(turn: ActiveCopilotTurn, event: string, payload: unknown, meta: unknown): void {
  turn.pending.push({ event, payload, meta })
  const terminal = event === 'session.event.done' || event === 'session.event.error'
  if (terminal && turn.clientRequestId && frameClientRequestId(payload, meta) === turn.clientRequestId) {
    turn.pending = []
    handleStreamFrame(event, payload, meta, turn)
  }
}

const handlers: Array<[string, RpcEventHandler]> = [
  [
    'session.event.text_delta',
    (payload, meta) => {
      const turn = activeTurn
      if (!turn || !streaming.value || frameSessionKey(payload, meta) !== turn.sessionKey) return
      if (!turn.bound) {
        bufferFrame(turn, 'session.event.text_delta', payload, meta)
        return
      }
      handleStreamFrame('session.event.text_delta', payload, meta, turn)
    },
  ],
  [
    'session.event.done',
    (payload, meta) => {
      const turn = activeTurn
      if (!turn || frameSessionKey(payload, meta) !== turn.sessionKey) return
      if (!turn.bound) {
        bufferFrame(turn, 'session.event.done', payload, meta)
        return
      }
      handleStreamFrame('session.event.done', payload, meta, turn)
    },
  ],
  [
    'session.event.error',
    (payload, meta) => {
      const turn = activeTurn
      if (!turn || frameSessionKey(payload, meta) !== turn.sessionKey) return
      if (!turn.bound) {
        bufferFrame(turn, 'session.event.error', payload, meta)
        return
      }
      handleStreamFrame('session.event.error', payload, meta, turn)
    },
  ],
]

let unsubs: Array<() => void> = []

async function loadSkills(): Promise<void> {
  const generation = ++skillsGeneration
  skillsLoading.value = true
  try {
    const data = await rpc.call<{ skills?: Skill[]; ok?: boolean; degraded?: boolean; error?: unknown }>('skills.list')
    if (generation !== skillsGeneration) return
    if (data?.ok === false || data?.degraded === true || data?.error) {
      const raw = data.error
      throw new Error(typeof raw === 'string' && raw.trim() ? raw.trim() : 'skills catalog degraded')
    }
    skills.value = (Array.isArray(data?.skills) ? data.skills : [])
      .map(normalizeSkill)
      .filter(skill => skill.name.trim() && skill.enabled !== false && skill.eligible !== false)
      .filter(skill => !skill.status || skill.status === 'ready' || skill.status === 'not_declared')
    skillsError.value = ''
    skillsLoaded.value = true
  } catch (error) {
    if (generation !== skillsGeneration) return
    console.error('[studio-copilot] skills.list 加载失败', error)
    skills.value = []
    skillsError.value = error instanceof Error ? error.message : String(error ?? '')
  } finally {
    if (generation === skillsGeneration) skillsLoading.value = false
  }
}

function toggleSkills(): void {
  skillsOpen.value = !skillsOpen.value
  if (skillsOpen.value && !skillsLoaded.value && !skillsError.value && !skillsLoading.value) {
    void loadSkills()
  }
}

function insertSkill(skill: Skill): void {
  const description = localizedSkillDescription(skill, locale.value)
  const instruction = t('studio.copilot.useSkillInstruction', {
    name: skill.name,
    description: description ? `: ${description}` : '',
  })
  draft.value = draft.value.trimEnd()
    ? `${draft.value.trimEnd()}\n${instruction}\n`
    : `${instruction}\n`
  void nextTick(() => {
    composerRef.value?.focus()
    composerRef.value?.setSelectionRange(draft.value.length, draft.value.length)
  })
}

async function loadHistory(): Promise<void> {
  const generation = ++historyGeneration
  const messageVisit = messageGeneration
  const key = sessionKey.value
  const turnAtStart = activeTurn
  if (!key) {
    messages.value = []
    return
  }
  try {
    const data = await rpc.call<{ messages?: Array<Record<string, unknown>> }>('chat.history', {
      sessionKey: key,
      limit: 40,
      includeCanonical: true,
      includeSummaries: true,
    })
    if (generation !== historyGeneration || sessionKey.value !== key || messageVisit !== messageGeneration) return
    if (turnAtStart || activeTurn || streaming.value) return
    const rows = Array.isArray(data?.messages) ? data.messages : []
    historyError.value = ''
    messages.value = rows
      .map(row => {
        const text = typeof row.text === 'string' ? row.text : ''
        return {
          id: createClientMessageId(),
          role: row.role === 'user' ? ('user' as const) : ('assistant' as const),
          text,
          status: 'done' as MessageStatus,
        }
      })
      .filter(message => message.text !== '')
  } catch (error) {
    if (generation !== historyGeneration || sessionKey.value !== key || messageVisit !== messageGeneration) return
    if (turnAtStart || activeTurn || streaming.value) return
    console.error('[studio-copilot] chat.history 加载失败', error)
    historyError.value = error instanceof Error ? error.message : String(error ?? '')
  }
}

async function scrollThreadToBottom(): Promise<void> {
  await nextTick()
  const el = threadRef.value
  if (el) el.scrollTop = el.scrollHeight
}

function focusShot(id: string): void {
  const shot = store.project?.shots.find(item => item.id === id)
  if (shot) store.selectedShotId = shot.id
  void nextTick(() => {
    const el = document.querySelector<HTMLElement>(`[data-shot-id="${id}"]`)
    el?.scrollIntoView({ block: 'center', behavior: 'smooth' })
  })
}

function useExample(example: string): void {
  draft.value = example
  void onSend()
}

function runLocalPlan(text: string): boolean {
  const plan = parseCanvasCommand(text)
  if (!plan) return false
  const shots = store.createShotsFromBrief(plan.specs)
  if (!shots.length) {
    messages.value = [
      ...messages.value,
      {
        id: createClientMessageId(),
        role: 'assistant',
        text: t('studio.copilot.noProject'),
        status: 'done',
        isLocal: true,
      },
    ]
    return true
  }
  messages.value = [
    ...messages.value,
    {
      id: createClientMessageId(),
      role: 'assistant',
      text: t('studio.copilot.created', { count: shots.length }),
      status: 'done',
      isLocal: true,
      chips: shots.map(shot => ({ id: shot.id, title: shot.title })),
    },
  ]
  focusShot(shots[0].id)
  return true
}

async function onSend(): Promise<void> {
  const text = draft.value.trim()
  if (!text || streaming.value || !project.value) return
  draft.value = ''
  failed.value = ''
  messages.value = [
    ...messages.value,
    { id: createClientMessageId(), role: 'user', text, status: 'done' },
  ]
  messageGeneration += 1

  // 创建类指令走本地确定性路径：不依赖模型、不会把「说一句」变成只聊天。
  if (runLocalPlan(text)) {
    await scrollThreadToBottom()
    return
  }

  const key = sessionKey.value
  if (!key) return
  const clientRequestId = createClientRequestId()
  const turn: ActiveCopilotTurn = {
    sessionKey: key,
    clientRequestId,
    taskId: '',
    turnId: '',
    responseTaskId: '',
    responseTurnId: '',
    bound: false,
    pending: [],
  }
  activeTurn = turn
  streaming.value = true
  await scrollThreadToBottom()
  if (activeTurn !== turn || sessionKey.value !== key) return
  try {
    const response = await rpc.call<Record<string, unknown>>('chat.send', {
      sessionKey: key,
      message: text,
      clientRequestId,
      queueMode: 'followup',
    })
    bindTurn(turn, response)
  } catch (error) {
    if (activeTurn !== turn || sessionKey.value !== key) return
    activeTurn = null
    streaming.value = false
    settleAssistant()
    failed.value = error instanceof Error ? error.message : String(error ?? '')
    draft.value = text
  }
}

function onComposerKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Enter' || event.shiftKey || event.isComposing) return
  event.preventDefault()
  void onSend()
}

watch(
  () => project.value?.id,
  async () => {
    historyGeneration += 1
    messageGeneration += 1
    activeTurn = null
    messages.value = []
    streaming.value = false
    failed.value = ''
    historyError.value = ''
    await loadHistory()
    await scrollThreadToBottom()
  },
  { immediate: true },
)

watch([() => messages.value.length, streaming, failed], () => {
  void scrollThreadToBottom()
})

/** 供舞台调用：对话卡片展开时把焦点交给输入框；胶囊靠这两个只读状态提示「后台有新回复」。 */
defineExpose({
  focusComposer: () => composerRef.value?.focus(),
  streaming,
  messageCount: computed(() => messages.value.length),
})

onMounted(() => {
  unsubs = handlers.map(([event, handler]) => rpc.on(event, handler))
  void nextTick(() => composerRef.value?.focus())
})

onBeforeUnmount(() => {
  historyGeneration += 1
  messageGeneration += 1
  skillsGeneration += 1
  activeTurn = null
  unsubs.forEach(off => off())
  unsubs = []
})
</script>

<style scoped>
.copilot {
  display: flex;
  flex-direction: column;
  min-height: 0;
  height: 100%;
  background: var(--bg);
  color: var(--text);
}

.copilot__thread {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: var(--sp-4) var(--sp-4) var(--sp-2);
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}

.copilot__empty {
  margin: auto 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.copilot__empty-title {
  font-size: var(--fs-sm);
  font-weight: 650;
}

.copilot__empty-hint {
  margin: 0 0 var(--sp-2);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  line-height: 1.55;
}

.copilot__example {
  text-align: left;
  border: 1px solid var(--border);
  background: var(--bg-surface);
  color: var(--text);
  border-radius: var(--radius-sm);
  padding: 7px 9px;
  font-size: var(--fs-2xs);
  cursor: pointer;
}

.copilot__example:hover {
  border-color: var(--accent);
}

.copilot__message {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  max-width: 100%;
}

.copilot__message.is-user {
  align-items: flex-end;
}

.copilot__meta {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.copilot__badge {
  border: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
  color: var(--accent);
  border-radius: 999px;
  padding: 0 var(--sp-2);
  font-size: var(--fs-2xs);
}

.copilot__text {
  margin: 0;
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  border: 1px solid var(--border);
  font-size: var(--fs-2xs);
  line-height: 1.6;
  white-space: pre-wrap;
  word-break: break-word;
}

.copilot__message.is-user .copilot__text {
  background: color-mix(in srgb, var(--accent) 16%, var(--bg-surface));
  border-color: color-mix(in srgb, var(--accent) 35%, transparent);
}

.copilot__chips {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
}

.copilot__chip {
  border: 1px solid var(--border);
  background: transparent;
  color: var(--text);
  border-radius: 999px;
  padding: 3px 8px;
  font-size: var(--fs-2xs);
  cursor: pointer;
}

.copilot__chip:hover {
  border-color: var(--accent);
}

.copilot__typing,
.copilot__error {
  margin: 0;
  font-size: var(--fs-2xs);
  color: var(--text-muted);
}

.copilot__error {
  color: var(--danger);
}

.copilot__retry {
  margin-left: var(--sp-2);
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--accent);
  cursor: pointer;
  font: inherit;
  text-decoration: underline;
}
.copilot__skills {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding-bottom: var(--sp-3);
  border-bottom: 1px solid var(--border);
}
.copilot__skills-toggle {
  align-self: flex-start;
  padding: 3px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-2xs);
  cursor: pointer;
}
.copilot__skills-toggle:hover,
.copilot__skills-toggle[aria-expanded="true"] {
  border-color: var(--accent);
  color: var(--accent);
}
.copilot__skills-content {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.copilot__skill-search {
  width: 100%;
  box-sizing: border-box;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  color: var(--text);
  padding: var(--sp-2) var(--sp-2);
  font: inherit;
  font-size: var(--fs-2xs);
}
.copilot__skill-list {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
}
.copilot__skill {
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: transparent;
  color: var(--text);
  padding: 3px 8px;
  font-size: var(--fs-2xs);
  cursor: pointer;
}
.copilot__skill:hover {
  border-color: var(--accent);
  color: var(--accent);
}

.copilot__composer {
  border-top: 1px solid var(--border);
  padding: var(--sp-3) var(--sp-3) var(--sp-3);
  display: flex;
  flex-direction: column;
  gap: 7px;
}

.copilot__input {
  resize: none;
  width: 100%;
  border: 1px solid var(--border-strong);
  background: var(--bg-surface);
  color: var(--text);
  border-radius: var(--radius-sm);
  padding: var(--sp-2) var(--sp-3);
  font: inherit;
  font-size: var(--fs-2xs);
  line-height: 1.5;
}

.copilot__input:focus {
  outline: none;
  border-color: var(--accent);
}

.copilot__actions {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
}

.copilot__hint {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.copilot__send {
  border: none;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: var(--text);
  font-weight: 700;
  font-size: var(--fs-2xs);
  padding: var(--sp-2) var(--sp-3);
  cursor: pointer;
}

.copilot__send:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
</style>
