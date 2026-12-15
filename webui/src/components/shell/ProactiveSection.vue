<!--
  主动关注（assistant.proactive.*）在记忆溯源抽屉里的唯一入口。

  为什么放在这里而不是新开页面：
  - 主动关注与「记住了什么」共用同一份本地台账语义，抽屉是现有审计落点；
  - 默认折叠，打开抽屉不会多发一次 RPC，旧网关/旧测试不受影响；
  - 只读写本地 `assistant_proactive.json`，不主动弹窗、不绕过审批。
-->
<template>
  <section class="prov-proactive" data-testid="proactive-section">
    <div class="prov-proactive__head">
      <h3 class="prov-proactive__title">{{ t('shell.provenance.proactive.title') }}</h3>
      <button
        type="button"
        class="prov-drawer__button"
        :aria-expanded="open"
        data-testid="proactive-toggle"
        @click="toggle"
      >
        {{ open ? t('shell.provenance.proactive.collapse') : t('shell.provenance.proactive.expand') }}
      </button>
    </div>

    <div v-if="open" class="prov-proactive__body" data-testid="proactive-body">
      <p v-if="state === 'loading'" class="prov-proactive__status" data-testid="proactive-loading">
        {{ t('shell.provenance.proactive.loading') }}
      </p>
      <p
        v-else-if="state === 'unsupported'"
        class="prov-proactive__status"
        data-testid="proactive-unsupported"
      >
        {{ t('shell.provenance.proactive.unsupported') }}
      </p>
      <div v-else-if="state === 'error'" class="prov-proactive__status prov-proactive__status--error">
        <p data-testid="proactive-error">{{ error }}</p>
        <button type="button" class="prov-drawer__button" @click="load">
          {{ t('shell.provenance.proactive.refresh') }}
        </button>
      </div>

      <template v-else-if="state === 'ready'">
        <p class="prov-proactive__summary" data-testid="proactive-summary">
          {{ t('shell.provenance.proactive.summary', {
            open: counts.open,
            delivered: counts.deliveredToday,
            rules: counts.rules,
          }) }}
        </p>
        <p class="prov-proactive__hint">
          {{ enabled ? t('shell.provenance.proactive.enabledHint') : t('shell.provenance.proactive.disabled') }}
        </p>

        <div class="prov-proactive__row">
          <button
            type="button"
            class="prov-drawer__button"
            :disabled="Boolean(busy)"
            data-testid="proactive-policy"
            @click="setPolicy(!enabled)"
          >
            {{ enabled ? t('shell.provenance.proactive.disable') : t('shell.provenance.proactive.enable') }}
          </button>
          <button
            type="button"
            class="prov-drawer__button"
            :disabled="Boolean(busy)"
            data-testid="proactive-review"
            @click="review"
          >
            {{ t('shell.provenance.proactive.review') }}
          </button>
          <button
            type="button"
            class="prov-drawer__button"
            :disabled="Boolean(busy)"
            data-testid="proactive-refresh"
            @click="load"
          >
            {{ t('shell.provenance.proactive.refresh') }}
          </button>
        </div>

        <ul v-if="items.length" class="prov-proactive__list" data-testid="proactive-items">
          <li v-for="item in items" :key="item.id" class="prov-proactive__item" data-testid="proactive-item">
            <p class="prov-proactive__item-title">
              <strong>{{ item.title }}</strong>
              <span class="prov-proactive__state">{{ item.state }}</span>
            </p>
            <p v-if="item.summary" class="prov-proactive__item-text">{{ item.summary }}</p>
            <p v-if="item.next_step" class="prov-proactive__item-meta">{{ item.next_step }}</p>
            <p v-if="item.last_reason" class="prov-proactive__item-meta">{{ item.last_reason }}</p>
            <div class="prov-proactive__row">
              <button
                type="button"
                class="prov-drawer__button"
                :disabled="Boolean(busy)"
                data-testid="proactive-decide"
                @click="decide(item.id)"
              >{{ t('shell.provenance.proactive.decide') }}</button>
              <button
                type="button"
                class="prov-drawer__button"
                :disabled="Boolean(busy)"
                data-testid="proactive-deliver"
                @click="settle(item.id, true)"
              >{{ t('shell.provenance.proactive.deliver') }}</button>
              <button
                type="button"
                class="prov-drawer__button"
                :disabled="Boolean(busy)"
                data-testid="proactive-defer"
                @click="settle(item.id, false, 30)"
              >{{ t('shell.provenance.proactive.defer') }}</button>
              <button
                type="button"
                class="prov-drawer__button"
                :disabled="Boolean(busy)"
                data-testid="proactive-tell-now"
                @click="learn(item.id, REPLY_TELL_NOW)"
              >{{ t('shell.provenance.proactive.tellNow') }}</button>
              <button
                type="button"
                class="prov-drawer__button"
                :disabled="Boolean(busy)"
                data-testid="proactive-too-late"
                @click="learn(item.id, REPLY_TOO_LATE)"
              >{{ t('shell.provenance.proactive.tooLate') }}</button>
              <button
                type="button"
                class="prov-drawer__button"
                :disabled="Boolean(busy)"
                data-testid="proactive-silent"
                @click="learn(item.id, REPLY_SILENT)"
              >{{ t('shell.provenance.proactive.silent') }}</button>
            </div>
          </li>
        </ul>
        <p v-else class="prov-proactive__status" data-testid="proactive-empty">
          {{ t('shell.provenance.proactive.empty') }}
        </p>

        <div class="prov-proactive__row">
          <input
            v-model="title"
            class="prov-proactive__input"
            type="text"
            maxlength="200"
            :aria-label="t('shell.provenance.proactive.titlePlaceholder')"
            :placeholder="t('shell.provenance.proactive.titlePlaceholder')"
            data-testid="proactive-title"
            @keydown.enter="enqueue"
          />
          <button
            type="button"
            class="prov-drawer__button"
            :disabled="Boolean(busy) || !title.trim()"
            data-testid="proactive-enqueue"
            @click="enqueue"
          >{{ t('shell.provenance.proactive.enqueue') }}</button>
        </div>

        <p
          v-if="message"
          class="prov-proactive__message"
          role="status"
          data-testid="proactive-message"
        >{{ message }}</p>
      </template>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRpcStore } from '@/stores/rpc'

const STATUS_METHOD = 'assistant.proactive.status'
const INBOX_METHOD = 'assistant.proactive.inbox'
const ENQUEUE_METHOD = 'assistant.proactive.enqueue'
const DECIDE_METHOD = 'assistant.proactive.decide'
const SETTLE_METHOD = 'assistant.proactive.settle'
const REPLY_METHOD = 'assistant.proactive.reply'
const REVIEW_METHOD = 'assistant.proactive.review'
const POLICY_METHOD = 'assistant.proactive.policy.set'
// 后端识别的是显式措辞而非语气；这里传英文稳定短语，避免把中文文案写进模板。
const REPLY_TELL_NOW = 'tell me directly'
const REPLY_TOO_LATE = 'too late, morning is better'
const REPLY_SILENT = "don't remind me about this"
// 后端 counts.open 统计 New | Deferred，列表不能用 state=new 把延后项漏掉。
// 取 all 后在前端只保留这两个开放态，避免把已送达/已静音的历史项混进待办。
const OPEN_STATES = new Set(['new', 'deferred'])

const { t } = useI18n()
const rpc = useRpcStore()

interface ProactivePolicy {
  enabled: boolean
}
interface ProactiveCounts {
  open: number
  deferred: number
  deliveredToday: number
  rules: number
  clues: number
}
interface ProactiveItem {
  id: string
  title: string
  summary: string
  next_step: string
  state: string
  last_reason: string
}

const open = ref(false)
const state = ref<'idle' | 'loading' | 'ready' | 'unsupported' | 'error'>('idle')
const error = ref('')
const busy = ref('')
const message = ref('')
const title = ref('')
const policy = ref<ProactivePolicy>({ enabled: false })
const counts = ref<ProactiveCounts>({
  open: 0,
  deferred: 0,
  deliveredToday: 0,
  rules: 0,
  clues: 0,
})
const items = ref<ProactiveItem[]>([])

const enabled = computed(() => policy.value.enabled === true)

function asRecord(value: unknown): Record<string, unknown> | null {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null
}

function asString(value: unknown): string {
  return typeof value === 'string' ? value : ''
}

function asNumber(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : 0
}

function assertSuccess(raw: unknown, method: string): Record<string, unknown> {
  const rec = asRecord(raw)
  if (rec && rec.success === false) {
    throw new Error(asString(rec.message) || `${method} failed`)
  }
  return rec ?? {}
}

function parseStatus(raw: unknown): void {
  const rec = assertSuccess(raw, STATUS_METHOD)
  const nextPolicy = asRecord(rec.policy)
  policy.value = { enabled: nextPolicy?.enabled === true }
  const next = asRecord(rec.counts)
  counts.value = {
    open: asNumber(next?.open),
    deferred: asNumber(next?.deferred),
    deliveredToday: asNumber(next?.deliveredToday),
    rules: asNumber(next?.rules),
    clues: asNumber(next?.clues),
  }
}

function parseInbox(raw: unknown): void {
  const rec = assertSuccess(raw, INBOX_METHOD)
  items.value = Array.isArray(rec.items)
    ? rec.items.flatMap((row) => {
        const item = asRecord(row)
        const id = asString(item?.id)
        const itemState = asString(item?.state)
        if (!id || !OPEN_STATES.has(itemState)) return []
        return [{
          id,
          title: asString(item?.title),
          summary: asString(item?.summary),
          next_step: asString(item?.next_step),
          state: itemState,
          last_reason: asString(item?.last_reason),
        }]
      })
    : []
}

async function run(label: string, action: () => Promise<void>): Promise<void> {
  if (busy.value) return
  busy.value = label
  message.value = ''
  try {
    await action()
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
    state.value = 'error'
  } finally {
    busy.value = ''
  }
}

async function load(): Promise<void> {
  if (state.value === 'loading') return
  if (!rpc.supportsMethod(STATUS_METHOD) || !rpc.supportsMethod(INBOX_METHOD)) {
    state.value = 'unsupported'
    return
  }
  state.value = 'loading'
  error.value = ''
  try {
    const [statusRaw, inboxRaw] = await Promise.all([
      rpc.call<unknown>(STATUS_METHOD, {}),
      rpc.call<unknown>(INBOX_METHOD, { state: 'all' }),
    ])
    parseStatus(statusRaw)
    parseInbox(inboxRaw)
    state.value = 'ready'
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
    state.value = 'error'
  }
}

async function refresh(): Promise<void> {
  if (!rpc.supportsMethod(STATUS_METHOD) || !rpc.supportsMethod(INBOX_METHOD)) return
  const [statusRaw, inboxRaw] = await Promise.all([
    rpc.call<unknown>(STATUS_METHOD, {}),
    rpc.call<unknown>(INBOX_METHOD, { state: 'all' }),
  ])
  parseStatus(statusRaw)
  parseInbox(inboxRaw)
}

function toggle(): void {
  open.value = !open.value
  if (open.value && state.value === 'idle') void load()
}

async function setPolicy(next: boolean): Promise<void> {
  await run(POLICY_METHOD, async () => {
    const raw = await rpc.call<unknown>(POLICY_METHOD, { enabled: next })
    assertSuccess(raw, POLICY_METHOD)
    await refresh()
    message.value = t('shell.provenance.proactive.saved')
  })
}

async function decide(id: string): Promise<void> {
  await run(DECIDE_METHOD, async () => {
    const raw = await rpc.call<unknown>(DECIDE_METHOD, { id })
    const rec = assertSuccess(raw, DECIDE_METHOD)
    const decision = asRecord(rec.decision)
    message.value = asString(decision?.message)
      || asString(decision?.action)
      || t('shell.provenance.proactive.noDecision')
  })
}

async function settle(id: string, delivered: boolean, deferMinutes?: number): Promise<void> {
  await run(SETTLE_METHOD, async () => {
    const params: Record<string, unknown> = { id, delivered }
    if (deferMinutes !== undefined) params.defer_minutes = deferMinutes
    const raw = await rpc.call<unknown>(SETTLE_METHOD, params)
    assertSuccess(raw, SETTLE_METHOD)
    await refresh()
    message.value = t('shell.provenance.proactive.settled')
  })
}

async function learn(id: string, reply: string): Promise<void> {
  await run(REPLY_METHOD, async () => {
    const raw = await rpc.call<unknown>(REPLY_METHOD, { id, reply })
    const rec = assertSuccess(raw, REPLY_METHOD)
    const learning = asRecord(rec.learning)
    const signal = asString(learning?.signal)
    message.value = signal
      ? t('shell.provenance.proactive.learned', { signal })
      : asString(rec.note) || t('shell.provenance.proactive.noLearning')
    await refresh()
  })
}

async function review(): Promise<void> {
  await run(REVIEW_METHOD, async () => {
    const raw = await rpc.call<unknown>(REVIEW_METHOD, {})
    const rec = assertSuccess(raw, REVIEW_METHOD)
    await refresh()
    message.value = t('shell.provenance.proactive.reviewDone', {
      added: asNumber(rec.rulesAdded),
      open: asNumber(rec.open),
    })
  })
}

async function enqueue(): Promise<void> {
  const value = title.value.trim()
  if (!value) return
  await run(ENQUEUE_METHOD, async () => {
    const raw = await rpc.call<unknown>(ENQUEUE_METHOD, {
      source: 'reminder',
      kind: 'manual_note',
      title: value,
      summary: '',
    })
    assertSuccess(raw, ENQUEUE_METHOD)
    title.value = ''
    await refresh()
    message.value = t('shell.provenance.proactive.added', { title: value })
  })
}
</script>

<style scoped>
.prov-proactive {
  display: grid;
  gap: var(--sp-2);
  padding-top: var(--sp-2);
  border-top: 1px solid var(--hairline);
}

.prov-proactive__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}

.prov-proactive__title {
  flex: 1 1 auto;
  margin: 0;
  color: var(--text);
  font-size: var(--fs-sm);
  font-weight: 600;
}

.prov-proactive__body {
  display: grid;
  gap: var(--sp-2);
}

.prov-proactive__status,
.prov-proactive__hint,
.prov-proactive__summary,
.prov-proactive__message {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

.prov-proactive__status--error {
  color: var(--danger, var(--text));
}

.prov-proactive__row {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
  align-items: center;
}

.prov-proactive__list {
  display: grid;
  gap: var(--sp-2);
  margin: 0;
  padding: 0;
  list-style: none;
}

.prov-proactive__item {
  display: grid;
  gap: var(--sp-1);
  padding: var(--sp-2);
  border: 1px solid var(--hairline);
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
}

.prov-proactive__item-title {
  display: flex;
  gap: var(--sp-2);
  align-items: baseline;
  margin: 0;
}

.prov-proactive__state {
  color: var(--text-dim);
  font-size: var(--fs-xs);
}

.prov-proactive__item-text,
.prov-proactive__item-meta {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  overflow-wrap: anywhere;
}

.prov-proactive__input {
  flex: 1 1 160px;
  min-height: 26px;
  padding: 0 var(--sp-2);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  color: var(--text);
  font-family: var(--font-sans);
  font-size: var(--fs-xs);
}

.prov-proactive__message {
  color: var(--text);
}
</style>
