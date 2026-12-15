<template>
  <!-- WP-C：居中对话浮窗（Tauri 独立窗口 720×560，有边框、可缩放、不置顶）。
       两种形态，由 URL 决定（`?session=<key>`）：
         · 有 session → 该会话的最小对话视图（历史 + 流式增量 + 输入框，提交走 chat.send）；
         · 无 session → 「新建任务」表单（标题 + 一句话需求），提交走 taskBall.createTask，
           成功后原地切到新会话（不改地址栏以外的东西）。
       刻意保持最小：这里不是第二个 ChatView，不渲染审批卡/产物/工具时间线。
       需要深度操作时用户会去主窗口 —— 浮窗的价值是「不用切窗口就能补一句话」。 -->
  <div class="conv-float" :data-mode="sessionKey ? 'conversation' : 'create'">
    <header class="conv-float__head">
      <span class="conv-float__title" :title="sessionKey || undefined">{{ headerTitle }}</span>
      <button
        type="button"
        class="conv-float__close"
        data-testid="conv-float-close"
        :title="t('common.close')"
        :aria-label="t('common.close')"
        @click="onClose"
      >
        <Icon name="x" :size="14" />
      </button>
    </header>

    <!-- ① 新建任务 -->
    <form
      v-if="!sessionKey"
      class="conv-float__form"
      data-testid="conv-float-create"
      @submit.prevent="onCreateTask"
    >
      <label class="conv-float__field">
        <span class="conv-float__label">{{ t('taskBall.form.title') }}</span>
        <input
          v-model="newTitle"
          class="conv-float__input"
          data-testid="conv-float-title"
          type="text"
          :placeholder="t('taskBall.form.title')"
        />
      </label>
      <label class="conv-float__field">
        <span class="conv-float__label">{{ t('taskBall.form.prompt') }}</span>
        <textarea
          v-model="newPrompt"
          class="conv-float__input conv-float__input--area"
          data-testid="conv-float-prompt"
          rows="4"
          :placeholder="t('taskBall.form.prompt')"
        />
      </label>
      <p v-if="createFailed" class="conv-float__error" role="alert" data-testid="conv-float-create-error">
        {{ t('taskBall.form.failed') }}
      </p>
      <button
        type="submit"
        class="conv-float__primary"
        data-testid="conv-float-create-submit"
        :disabled="!canCreate"
        :title="creating ? t('taskBall.conversation.loading') : (!newTitle.trim() ? t('settings.taskQueue.enqueueDesc') : t('taskBall.form.submit'))"
      >
        {{ t('taskBall.form.submit') }}
      </button>
    </form>

    <!-- ② 对话 -->
    <template v-else>
      <div ref="threadRef" class="conv-float__thread" data-testid="conv-float-thread">
        <p v-if="loading" class="conv-float__hint" role="status">
          {{ t('taskBall.conversation.loading') }}
        </p>
        <p v-else-if="messages.length === 0" class="conv-float__hint" data-testid="conv-float-empty">
          {{ t('taskBall.conversation.empty') }}
        </p>
        <ol v-else class="conv-float__messages">
          <li
            v-for="message in messages"
            :key="message.id"
            class="conv-float__msg"
            :class="`conv-float__msg--${message.role}`"
            :data-role="message.role"
          >
            <p class="conv-float__text">{{ message.text }}</p>
          </li>
        </ol>
        <p v-if="streaming" class="conv-float__hint" role="status" data-testid="conv-float-streaming">
          {{ t('chat.thinking') }}
        </p>
        <!-- 审批只能在主窗口裁决（浮窗不渲染审批卡）：如实说明，不假装还在算。 -->
        <p v-if="approvalPending" class="conv-float__hint" role="status" data-testid="conv-float-approval">
          {{ t('taskBall.conversation.approvalNeeded') }}
        </p>
        <p v-if="failed" class="conv-float__error" role="alert" data-testid="conv-float-error">
          {{ t('taskBall.conversation.failed', { error: failed }) }}
        </p>
      </div>

      <form class="conv-float__composer" @submit.prevent="onSend">
        <textarea
          ref="composerRef"
          v-model="draft"
          class="conv-float__input conv-float__input--composer"
          data-testid="conv-float-input"
          rows="2"
          :placeholder="t('chat.placeholder')"
          :aria-label="t('chat.placeholder')"
          @keydown="onComposerKeydown"
        />
        <button
          type="submit"
          class="conv-float__primary conv-float__send"
          data-testid="conv-float-send"
          :disabled="!canSend"
          :title="t('chat.send')"
          :aria-label="t('chat.send')"
        >
          <Icon name="send" :size="14" />
        </button>
      </form>
    </template>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import Icon from '@/components/Icon.vue'
import { useRpcStore } from '@/stores/rpc'
import { SESSION_LIST_VIEW } from '@/composables/useSessions'
import { createClientMessageId, createClientRequestId } from '@/utils/chat/messageIdentity'
import { frameSessionKey } from '@/utils/chat/streamEvents'
import type { RpcEventHandler } from '@/lib/rpc'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const rpc = useRpcStore()

const HISTORY_LIMIT = 50

type MessageRole = 'user' | 'assistant'
type MessageStatus = 'done' | 'streaming'

interface FloatMessage {
  id: string
  role: MessageRole
  text: string
  status: MessageStatus
}

interface ChatHistoryMessage {
  role?: string
  text?: string
}

interface ChatHistoryResponse {
  messages?: ChatHistoryMessage[]
}

interface SessionsListRow {
  key?: string
  title?: string
  display_name?: string
  displayName?: string
  subject?: string
  derived_title?: string
}

interface SessionsListLike {
  sessions?: Array<SessionsListRow | string>
  keys?: Array<SessionsListRow | string>
}

interface CreateTaskResponse {
  session?: string
}

/* ── 会话键：唯一真源是 URL（壳用 `?session=<key>` 唤出本窗口） ─────────── */
const sessionKey = computed(() => String(route.query.session || '').trim())

const messages = ref<FloatMessage[]>([])
const loading = ref(false)
const streaming = ref(false)
const failed = ref('')
const approvalPending = ref(false)
const sessionTitle = ref('')

const headerTitle = computed(() => {
  if (!sessionKey.value) return t('taskBall.newTask')
  return sessionTitle.value || t('taskBall.conversation.title')
})

/* ── 新建任务 ────────────────────────────────────────────────────────── */
const newTitle = ref('')
const newPrompt = ref('')
const creating = ref(false)
const createFailed = ref(false)
const canCreate = computed(() => newTitle.value.trim().length > 0 && !creating.value)

async function onCreateTask(): Promise<void> {
  const title = newTitle.value.trim()
  if (!title || creating.value) return
  creating.value = true
  createFailed.value = false
  try {
    const data = await rpc.call<CreateTaskResponse>('taskBall.createTask', {
      title,
      prompt: newPrompt.value.trim(),
    })
    const created = String(data?.session || '').trim()
    if (!created) throw new Error('taskBall.createTask returned no session')
    // 原地切到新会话：同一个窗口，不再多开一个。
    await router.replace({ path: '/conversation-float', query: { session: created } })
    sessionTitle.value = title
  } catch {
    // 失败只有一种诚实表达：把「没创建成功」说出来，不伪造一个会话键。
    createFailed.value = true
  } finally {
    creating.value = false
  }
}

/* ── 对话：历史 + 流式 + 发送 ─────────────────────────────────────────── */
const threadRef = ref<HTMLElement | null>(null)
const composerRef = ref<HTMLTextAreaElement | null>(null)

/** 帧是否属于本窗口的会话：无会话键的广播一律丢弃（网关会广播给所有客户端）。 */
function isOwnFrame(payload: unknown, meta?: unknown): boolean {
  const key = frameSessionKey(payload, meta)
  return key !== '' && key === sessionKey.value
}

function asRecord(value: unknown): Record<string, unknown> | null {
  return value && typeof value === 'object' ? (value as Record<string, unknown>) : null
}

function appendAssistantDelta(text: string): void {
  if (!text) return
  const last = messages.value[messages.value.length - 1]
  if (last && last.role === 'assistant' && last.status === 'streaming') {
    messages.value = [
      ...messages.value.slice(0, -1),
      { ...last, text: last.text + text },
    ]
    return
  }
  messages.value = [
    ...messages.value,
    { id: createClientMessageId(), role: 'assistant', text, status: 'streaming' },
  ]
}

function settleAssistant(status: MessageStatus): void {
  messages.value = messages.value.map(message =>
    message.status === 'streaming' ? { ...message, status } : message,
  )
}

const handlers: Array<[string, RpcEventHandler]> = [
  [
    'session.event.text_delta',
    (payload, meta) => {
      if (!isOwnFrame(payload, meta) || !streaming.value) return
      const record = asRecord(payload)
      const text = typeof record?.text === 'string' ? record.text : ''
      appendAssistantDelta(text)
    },
  ],
  [
    'session.event.done',
    (payload, meta) => {
      if (!isOwnFrame(payload, meta)) return
      streaming.value = false
      approvalPending.value = false
      settleAssistant('done')
    },
  ],
  [
    'session.event.error',
    (payload, meta) => {
      if (!isOwnFrame(payload, meta)) return
      const record = asRecord(payload)
      const raw = record?.message ?? record?.error
      streaming.value = false
      failed.value = typeof raw === 'string' && raw.trim() ? raw.trim() : 'unknown error'
      settleAssistant('done')
    },
  ],
  [
    'session.event.approval',
    (payload, meta) => {
      if (!isOwnFrame(payload, meta)) return
      const record = asRecord(payload)
      // 已裁决的帧（带 resolution / approved）解除提示；否则挂起等待主窗口处理。
      const resolved = typeof record?.approved === 'boolean' || typeof record?.resolution === 'string'
      approvalPending.value = !resolved
    },
  ],
]

let unsubs: Array<() => void> = []

/** 历史只读一次：浮窗不提供分页（要看更早的消息请回主窗口）。 */
async function loadHistory(): Promise<void> {
  const key = sessionKey.value
  if (!key) return
  loading.value = true
  failed.value = ''
  try {
    const data = await rpc.call<ChatHistoryResponse>('chat.history', {
      sessionKey: key,
      limit: HISTORY_LIMIT,
      includeCanonical: true,
      includeSummaries: true,
    })
    if (key !== sessionKey.value) return
    const rows = Array.isArray(data?.messages) ? data.messages : []
    messages.value = rows
      .filter(row => row && typeof row === 'object')
      .map((row) => {
        const role: MessageRole = row.role === 'user' ? 'user' : 'assistant'
        return {
          id: createClientMessageId(),
          role,
          text: typeof row.text === 'string' ? row.text : '',
          status: 'done' as MessageStatus,
        }
      })
      .filter(message => message.text !== '')
  } catch {
    // 历史不可达 → 空对话（仍可发送）。不弹窗、不显示连接状态。
    messages.value = []
  } finally {
    if (key === sessionKey.value) loading.value = false
  }
}

async function loadTitle(): Promise<void> {
  const key = sessionKey.value
  if (!key) return
  try {
    const data = await rpc.call<SessionsListLike>('sessions.list', {
      limit: 200,
      view: SESSION_LIST_VIEW,
    })
    const rows = data?.sessions ?? data?.keys ?? []
    for (const row of rows) {
      if (!row || typeof row === 'string' || row.key !== key) continue
      const title = [row.title, row.display_name, row.displayName, row.subject, row.derived_title]
        .find(value => typeof value === 'string' && value.trim() !== '')
      if (typeof title === 'string') sessionTitle.value = title.trim()
      return
    }
  } catch {
    // 标题拿不到就退回通用文案：对话本身不受影响。
  }
}

const draft = ref('')
const canSend = computed(() => draft.value.trim().length > 0 && !streaming.value)

async function onSend(): Promise<void> {
  const text = draft.value.trim()
  const key = sessionKey.value
  if (!text || !key || streaming.value) return
  draft.value = ''
  failed.value = ''
  streaming.value = true
  const optimisticId = createClientMessageId()
  messages.value = [
    ...messages.value,
    { id: optimisticId, role: 'user', text, status: 'done' },
  ]
  try {
    await rpc.call('chat.send', {
      sessionKey: key,
      message: text,
      clientRequestId: createClientRequestId(),
      clientMessageId: optimisticId,
      queueMode: 'followup',
    })
    // 成功与否由 WS 帧决定（done/error），这里不追加任何内容。
  } catch (error) {
    streaming.value = false
    settleAssistant('done')
    failed.value = error instanceof Error ? error.message : String(error ?? '')
    // 后端未接受时恢复草稿并撤掉乐观气泡，重试不会重复一条“已发送”消息。
    messages.value = messages.value.filter(message => message.id !== optimisticId)
    draft.value = text
  }
}

/** Enter 发送，Shift+Enter 换行；输入法组合中的 Enter 不发送。 */
function onComposerKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Enter' || event.shiftKey || event.isComposing) return
  event.preventDefault()
  void onSend()
}

async function scrollThreadToBottom(): Promise<void> {
  await nextTick()
  const el = threadRef.value
  if (el) el.scrollTop = el.scrollHeight
}

watch(
  [() => messages.value.length, streaming, failed, approvalPending],
  () => { void scrollThreadToBottom() },
)

/* 会话切换（新建任务成功后 router.replace）→ 重置并重新加载。 */
watch(sessionKey, async (key) => {
  messages.value = []
  streaming.value = false
  failed.value = ''
  approvalPending.value = false
  sessionTitle.value = ''
  if (!key) return
  await loadHistory()
  await loadTitle()
  await scrollThreadToBottom()
  await nextTick()
  composerRef.value?.focus()
})

/* ── 窗口关闭 ────────────────────────────────────────────────────────── */
interface TauriWindowHandle {
  close?: () => Promise<void>
}

interface TauriWindowScope {
  __TAURI__?: { window?: { getCurrentWindow?: () => TauriWindowHandle } }
}

/**
 * 关闭**本窗口**。
 *
 * 这不是「桌面能力」：没有任何网关侧语义要维护（不像 show/focusConversation 需要
 * 更新可见性状态），窗口自己的生命周期就该由窗口自己负责，所以它不走 `taskBall.*`
 * RPC，也不走 `__TAURI__.core.invoke`（PRD 约束 5 针对的是后者）。
 * 壳里用 window API 拿当前窗口关掉；纯 Web 预览则退回 `window.close()`，两者都失败
 * 就静默 —— 用户还有标题栏的原生关闭按钮。
 */
async function onClose(): Promise<void> {
  const scope = window as unknown as TauriWindowScope
  try {
    const current = scope.__TAURI__?.window?.getCurrentWindow?.()
    if (current?.close) {
      await current.close()
      return
    }
  } catch {
    // 落到下面的浏览器分支
  }
  try {
    window.close()
  } catch {
    // 纯 Web 预览里没有可关的窗口：静默（这不是错误）。
  }
}

onMounted(async () => {
  unsubs = handlers.map(([event, handler]) => rpc.on(event, handler))
  // 没有 `?session=` = 「新建任务」形态（core 的 focusConversation 不带会话时如此）。
  if (!sessionKey.value) return
  await loadHistory()
  await loadTitle()
  await scrollThreadToBottom()
  await nextTick()
  composerRef.value?.focus()
})

onUnmounted(() => {
  unsubs.forEach(off => off())
  unsubs = []
})
</script>

<style scoped>
.conv-float {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  height: 100%;
  min-height: 0;
  padding: var(--sp-3);
  background: var(--bg-surface);
  color: var(--text);
  font-family: var(--font-sans, system-ui);
}

.conv-float__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex-shrink: 0;
  padding-bottom: var(--sp-2);
  border-bottom: 1px solid var(--hairline);
}
.conv-float__title {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-sm);
  font-weight: 600;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.conv-float__close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  width: 26px;
  height: 26px;
  padding: 0;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
}
.conv-float__close:hover {
  background: var(--bg-hover);
  color: var(--text);
}
.conv-float__close:focus-visible {
  outline: none;
  box-shadow: var(--focus-ring);
}

/* ── 新建任务表单 ─────────────────────────────────────────────────── */
.conv-float__form {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  min-height: 0;
  overflow-y: auto;
}
.conv-float__field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}
.conv-float__label {
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
.conv-float__input {
  width: 100%;
  padding: 7px 9px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  color: var(--text);
  font: inherit;
  font-size: var(--fs-sm);
  line-height: 1.5;
}
.conv-float__input--area,
.conv-float__input--composer {
  resize: none;
}
.conv-float__input::placeholder {
  color: var(--text-dim);
}
.conv-float__input:focus-visible {
  outline: none;
  border-color: var(--accent);
  box-shadow: var(--focus-ring);
}
.conv-float__primary {
  align-self: flex-start;
  padding: 7px 14px;
  border: 0;
  border-radius: var(--radius-md);
  background: var(--accent);
  color: var(--accent-foreground);
  font: inherit;
  font-size: var(--fs-sm);
  cursor: pointer;
}
.conv-float__primary:hover:not(:disabled) {
  background: var(--accent-hover);
}
.conv-float__primary:disabled {
  opacity: 0.45;
  cursor: default;
}
.conv-float__primary:focus-visible {
  outline: none;
  box-shadow: var(--focus-ring);
}

/* ── 消息区 ───────────────────────────────────────────────────────── */
.conv-float__thread {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.conv-float__messages {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.conv-float__msg {
  max-width: 86%;
  padding: 7px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
}
.conv-float__msg--user {
  align-self: flex-end;
  background: color-mix(in srgb, var(--accent) 14%, var(--bg-surface));
  border-color: color-mix(in srgb, var(--accent) 32%, var(--border));
}
.conv-float__msg--assistant {
  align-self: flex-start;
}
.conv-float__text {
  margin: 0;
  font-size: var(--fs-sm);
  line-height: 1.55;
  white-space: pre-wrap;
  word-break: break-word;
}
.conv-float__hint {
  margin: 0;
  color: var(--text-dim);
  font-size: var(--fs-xs);
  line-height: 1.5;
}
.conv-float__error {
  margin: 0;
  padding: 6px 9px;
  border: 1px solid color-mix(in srgb, var(--danger) 38%, transparent);
  border-radius: var(--radius-md);
  background: color-mix(in srgb, var(--danger) 8%, transparent);
  color: var(--text);
  font-size: var(--fs-xs);
}

/* ── 输入区 ───────────────────────────────────────────────────────── */
.conv-float__composer {
  display: flex;
  align-items: flex-end;
  gap: 6px;
  flex-shrink: 0;
  padding-top: 6px;
  border-top: 1px solid var(--hairline);
}
.conv-float__input--composer {
  flex: 1;
  min-width: 0;
  min-height: 40px;
  max-height: 132px;
}
.conv-float__send {
  align-self: flex-end;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 34px;
  padding: 0;
  flex-shrink: 0;
}

@media (prefers-reduced-motion: reduce) {
  .conv-float__close,
  .conv-float__primary {
    transition: none;
  }
}
</style>
