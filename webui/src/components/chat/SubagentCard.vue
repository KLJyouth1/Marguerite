<template>
  <div class="agent-card" :class="`agent-card--${tone}`" @click="onFocus">
    <div class="agent-card__head">
      <span class="agent-card__icon" aria-hidden="true">
        <Icon :name="statusIcon" :size="14" />
      </span>
      <span class="agent-card__title">{{ t('chat.subagentCard.title') }}</span>
      <span class="agent-card__badge" :class="`agent-card__badge--${tone}`">{{ statusLabel }}</span>
      <!-- 子代理回报天然是转述：固定标注「未抽查」，避免被当成主会话本机实测。 -->
      <span
        class="agent-card__provenance"
        data-testid="subagent-provenance"
        :title="t('chat.provenance.agentRelayHint')"
      >{{ t('chat.provenance.agentRelay') }}</span>
      <time v-if="timeIso" class="agent-card__time" :datetime="timeIso" :title="timeFull">{{ timeAbs }}</time>
      <button
        type="button"
        class="agent-card__focus"
        :title="t('chat.subagentCard.openInSidebar')"
        :aria-label="t('chat.subagentCard.openInSidebar')"
        @click.stop="onFocus"
      >
        <Icon name="panel-right-open" :size="12" />
      </button>
    </div>

    <p v-if="summaryText" class="agent-card__summary" :class="{ 'is-clamped': !expanded && summaryLong }">
      {{ summaryText }}
    </p>
    <button
      v-if="summaryLong"
      type="button"
      class="agent-card__more"
      @click.stop="expanded = !expanded"
    >{{ expanded ? t('chat.subagentCard.collapse') : t('chat.subagentCard.expand') }}</button>

    <div v-if="sessionShort" class="agent-card__meta">
      <code class="agent-card__session">{{ sessionShort }}</code>
      <button
        type="button"
        class="agent-card__copy"
        :title="t('chat.subagentCard.copySession')"
        :aria-label="t('chat.subagentCard.copySession')"
        @click.stop="copySession"
      >
        <Icon name="copy" :size="12" />
      </button>
    </div>

    <details v-if="rawJson" class="agent-card__details" @click.stop>
      <summary>{{ t('chat.subagentCard.viewJson') }}</summary>
      <pre>{{ rawJson }}</pre>
    </details>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import type { ChatRenderedMessage } from '@/types/chat'
import { copyTextWithFallback } from '@/utils/browser'
import { parseSubagentPayload, subagentTone } from '@/utils/chat/subagent'
import { absoluteTime, fullTime, isoTime } from '@/utils/messageTime'

const props = defineProps<{ message: ChatRenderedMessage }>()

const emit = defineEmits<{
  focus: [payload: { key: string }]
}>()

const { t } = useI18n()
const expanded = ref(false)
const copied = ref(false)

const payload = computed(() => parseSubagentPayload(props.message.text))

const rawJson = computed(() => {
  try {
    return JSON.stringify(payload.value, null, 2)
  } catch {
    return props.message.text || ''
  }
})

// 状态归一与右栏「子智能体」轴共用同一套口径（utils/chat/subagent.ts）。
const tone = computed(() => subagentTone(payload.value?.status || payload.value?.terminal_reason))

const statusIcon = computed(() => {
  if (tone.value === 'ok') return 'check'
  if (tone.value === 'err') return 'x'
  if (tone.value === 'run') return 'clock'
  return 'terminal'
})

const statusLabel = computed(() => {
  if (tone.value === 'ok') return t('chat.subagentCard.statusDone')
  if (tone.value === 'err') return t('chat.subagentCard.statusFailed')
  if (tone.value === 'run') return t('chat.subagentCard.statusRunning')
  return t('chat.subagentCard.statusIdle')
})

const resultText = computed(() => {
  const result = payload.value?.result
  const text = typeof result?.text === 'string' && result.text.trim()
    ? result.text.trim()
    : typeof result?.summary === 'string' && result.summary.trim()
      ? result.summary.trim()
      : ''
  return text
})

const terminalReason = computed(() => {
  const reason = payload.value?.terminal_reason
  return typeof reason === 'string' && reason.trim() ? reason.trim() : ''
})

const summaryText = computed(() => {
  const parts: string[] = []
  if (resultText.value) parts.push(resultText.value)
  if (terminalReason.value && terminalReason.value !== resultText.value) {
    parts.push(`[${terminalReason.value}]`)
  }
  return parts.join('\n')
})

const SUMMARY_CLAMP_CHARS = 220
const summaryLong = computed(() => summaryText.value.length > SUMMARY_CLAMP_CHARS)

const sessionKey = computed(() => {
  return String(payload.value?.child_session_key || payload.value?.session_key || '').trim()
})

const sessionShort = computed(() => {
  const key = sessionKey.value
  if (!key) return ''
  return key.length > 40 ? `${key.slice(0, 18)}…${key.slice(-14)}` : key
})

function onFocus() {
  emit('focus', { key: sessionKey.value })
}

async function copySession() {
  const key = sessionKey.value
  if (!key) return
  try {
    await copyTextWithFallback(key)
    copied.value = true
    window.setTimeout(() => { copied.value = false }, 1600)
  } catch {
    copied.value = false
  }
}

const timeIso = computed(() => isoTime(props.message.ts))
const timeAbs = computed(() => absoluteTime(props.message.ts))
const timeFull = computed(() => fullTime(props.message.ts))
</script>

<style scoped>
.agent-card {
  background: var(--bg-surface);
  border: 1px solid var(--border);
  border-left: 3px solid var(--text-dim);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-xs);
  cursor: pointer;
  display: flex;
  flex-direction: column;
  gap: 0.375rem;
  max-width: 560px;
  padding: 0.625rem 0.75rem;
}

.agent-card--ok { border-left-color: var(--ok); }
.agent-card--err { border-left-color: var(--danger); }
.agent-card--run { border-left-color: var(--accent); }

.agent-card__head {
  align-items: center;
  display: flex;
  gap: 0.4375rem;
  min-width: 0;
}

.agent-card__icon {
  color: var(--text-dim);
  display: inline-flex;
  flex-shrink: 0;
}

.agent-card--ok .agent-card__icon { color: var(--ok); }
.agent-card--err .agent-card__icon { color: var(--danger); }
.agent-card--run .agent-card__icon { color: var(--accent); }

.agent-card__title {
  color: var(--text);
  font-size: var(--fs-xs);
  font-weight: 650;
  line-height: 1.4;
}

/* 转述标注：与状态徽章并列，但不使用状态色（避免与"完成"混淆）。 */
.agent-card__provenance {
  border: 1px dashed color-mix(in srgb, var(--warn) 45%, var(--border));
  border-radius: var(--radius-full);
  color: var(--warn);
  flex-shrink: 0;
  font-size: var(--fs-2xs);
  padding: 0 6px;
  white-space: nowrap;
}

.agent-card__badge {
  border: 1px solid var(--border);
  border-radius: var(--radius-full);
  color: var(--text-dim);
  flex-shrink: 0;
  font-size: var(--fs-2xs);
  font-weight: 700;
  letter-spacing: 0.05em;
  line-height: 1.2;
  padding: 0.125rem 0.4375rem;
  text-transform: uppercase;
}

.agent-card__badge--ok {
  border-color: color-mix(in srgb, var(--ok) 45%, var(--border));
  color: var(--ok);
}

.agent-card__badge--err {
  border-color: color-mix(in srgb, var(--danger) 45%, var(--border));
  color: var(--danger);
}

.agent-card__badge--run {
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  color: var(--accent);
}

.agent-card__time {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
  margin-left: auto;
  opacity: 0;
  transition: opacity var(--dur-fast);
  white-space: nowrap;
}

.agent-card:hover .agent-card__time {
  opacity: 1;
}

@media (hover: none) {
  .agent-card__time { opacity: 1; }
}

.agent-card__summary {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.55;
  margin: 0;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}

.agent-card__summary.is-clamped {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 3;
  overflow: hidden;
}

.agent-card__more {
  align-self: flex-start;
  background: transparent;
  border: 0;
  color: var(--accent);
  cursor: pointer;
  font: inherit;
  font-size: var(--fs-xs);
  font-weight: 600;
  padding: 0;
}

.agent-card__more:hover { text-decoration: underline; }

.agent-card__meta {
  align-items: center;
  display: flex;
  gap: 0.3125rem;
  min-width: 0;
}

.agent-card__session {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  line-height: 1.4;
  min-width: 0;
  overflow: hidden;
  padding: 0.125rem 0.375rem;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-card__copy {
  align-items: center;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  color: var(--text-dim);
  cursor: pointer;
  display: inline-flex;
  height: 1.375rem;
  justify-content: center;
  padding: 0;
  transition: color var(--dur-fast), border-color var(--dur-fast);
  width: 1.375rem;
}

.agent-card__copy:hover {
  border-color: var(--border);
  color: var(--text);
}

.agent-card__focus {
  align-items: center;
  margin-left: auto;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  color: var(--text-dim);
  cursor: pointer;
  display: inline-flex;
  flex-shrink: 0;
  height: 1.375rem;
  justify-content: center;
  padding: 0;
  transition: color var(--dur-fast), border-color var(--dur-fast), background var(--dur-fast);
  width: 1.375rem;
}

.agent-card__focus:hover {
  background: var(--bg-hover);
  border-color: var(--border);
  color: var(--text);
}

.agent-card__focus:focus-visible {
  outline: 2px solid var(--focus-ring, var(--accent));
  outline-offset: 1px;
}

.agent-card__copy:focus-visible {
  box-shadow: var(--focus-ring);
  outline: 0;
}

.agent-card__details {
  border-top: 1px solid var(--hairline);
  font-size: var(--fs-xs);
  margin: 0.125rem 0 0;
  padding-top: 0.375rem;
}

.agent-card__details summary {
  color: var(--text-dim);
  cursor: pointer;
  font-weight: 600;
  user-select: none;
}

.agent-card__details pre {
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  line-height: 1.5;
  margin: 0.375rem 0 0;
  max-height: 200px;
  overflow: auto;
  padding: 0.5rem;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
</style>
