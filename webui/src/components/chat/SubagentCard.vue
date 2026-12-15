<template>
  <!-- 子智能体回报是过程，不是答案（设计稿 §4.5）：默认只占一行（状态 + 转述标注 +
       耗时），展开才给结论与事实行。整卡点击仍然是「在右栏子智能体页打开」。 -->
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
      <span class="agent-card__tail">
        <!-- 收起态在头行给耗时；展开后事实行已经有同一条，头行就让位，
             同一个数字不在同一张卡里出现两次。 -->
        <span v-show="!open" class="agent-card__elapsed" :data-empty="elapsedText === '—'">
          {{ t('chat.subagentCard.elapsed') }} {{ elapsedText }}
        </span>
        <time v-if="timeIso" class="agent-card__time" :datetime="timeIso" :title="timeFull">{{ timeAbs }}</time>
        <button
          type="button"
          class="agent-card__toggle"
          :aria-expanded="open"
          :title="open ? t('chat.subagentCard.collapse') : t('chat.subagentCard.expand')"
          :aria-label="open ? t('chat.subagentCard.collapse') : t('chat.subagentCard.expand')"
          data-testid="subagent-toggle"
          @click.stop="open = !open"
        >
          <Icon name="chevronRight" :size="12" :class="['agent-card__chevron', { 'is-open': open }]" />
        </button>
        <button
          type="button"
          class="agent-card__focus"
          :title="t('chat.subagentCard.openInSidebar')"
          :aria-label="t('chat.subagentCard.openInSidebar')"
          @click.stop="onFocus"
        >
          <Icon name="panel-right-open" :size="12" />
        </button>
      </span>
    </div>

    <div v-show="open" class="agent-card__body">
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
        <code class="agent-card__session" :title="sessionShort">{{ sessionShort }}</code>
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

      <!-- 耗时 / 阻塞原因：后端没给就如实写「—」。
           这里宁可让人看见一个洞，也不拿消息时间戳或本地计时凑一个
           看起来像后端回执的数字 —— 那是防谎报在 UI 上的同一条规矩。
           阻塞原因与编排卡同一份码表（`utils/orchestrationBlocked.ts`），
           两个表面不可能对同一个码给出两种说法。 -->
      <div class="agent-card__facts">
        <span class="agent-card__fact" data-fact="elapsed" :data-empty="elapsedText === '—'">
          <Icon name="clock" :size="11" aria-hidden="true" />
          <span class="agent-card__fact-key">{{ t('chat.subagentCard.elapsed') }}</span>
          <span class="agent-card__fact-val" :title="elapsedText">{{ elapsedText }}</span>
        </span>
        <span class="agent-card__fact" data-fact="blocked" :data-empty="blockedText === '—'">
          <Icon name="pause" :size="11" aria-hidden="true" />
          <span class="agent-card__fact-key">{{ t('chat.subagentCard.blockedOn') }}</span>
          <span class="agent-card__fact-val" :title="blockedText">{{ blockedText }}</span>
        </span>
      </div>

      <details v-if="rawJson" class="agent-card__details" @click.stop>
        <summary>{{ t('chat.subagentCard.viewJson') }}</summary>
        <pre>{{ rawJson }}</pre>
      </details>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import type { ChatRenderedMessage } from '@/types/chat'
import { copyTextWithFallback } from '@/utils/browser'
import { useToasts } from '@/composables/useToasts'
import { parseSubagentPayload, formatElapsedMs, subagentElapsedMs, subagentSessionKey, subagentTone } from '@/utils/chat/subagent'
import { BLOCKED_DISPLAY_KEY, fillParams, resolveBlockedOn } from '@/utils/orchestrationBlocked'
import { absoluteTime, fullTime, isoTime } from '@/utils/messageTime'

const props = defineProps<{ message: ChatRenderedMessage }>()

const emit = defineEmits<{
  focus: [payload: { key: string }]
}>()

const { t } = useI18n()
const { pushToast } = useToasts()
/** 整卡默认收起成一行（设计稿 §4.5：过程不是答案）；`expanded` 只管结论的 3 行截断。 */
const open = ref(false)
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

/* D4 的 elapsed_ms / blocked_on 尚未从后端下发：读不到就返回「—」。
   一旦字段到位，同一个模板直接显示真值，前端不需要再改。
   取值与格式化都走 utils/chat/subagent.ts —— 组卡与本卡不可能对同一个
   payload 给出两种耗时说法。 */
const elapsedText = computed(() => formatElapsedMs(subagentElapsedMs(payload.value)))

const blockedText = computed(() => {
  const raw = payload.value?.blocked_on ?? payload.value?.blockedOn
  // 契约 §3.1：结构体 `{code, params}`，文案由前端查表；字符串只可能是旧帧，
  // 整串落进 rawCode 供诊断，不当文案渲染（否则英文界面会看到中文）。
  const resolved = resolveBlockedOn(raw)
  if (!resolved) return '—'
  if (!resolved.rawCode && resolved.code === 'unknown') return '—'
  const label = t(
    `chat.orchestration.blocked.${BLOCKED_DISPLAY_KEY[resolved.code]}`,
    fillParams(resolved.code, resolved.params),
  )
  return resolved.rawCode ? `${label} · ${resolved.rawCode}` : label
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

const sessionKey = computed(() => subagentSessionKey(payload.value))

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
    // 复制失败必须出声：按钮只有一个图标，静默失败和「按钮没反应」无法区分。
    copied.value = false
    pushToast(t('chat.toast.copyFailed'), { tone: 'danger' })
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
  /* 窄屏（390）放不下一整行头信息：允许换行，而不是把「转述 · 未抽查」与耗时
     挤出卡片 —— 转述标注是诚实性不变量，不能因为屏窄就消失。 */
  flex-wrap: wrap;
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

/* 耗时 / 阻塞原因这一行：两项等宽，缺值时数值位显示「—」并降一档颜色，
   让「后端还没给」和「后端给了很短的值」在视觉上也区分得开。 */
.agent-card__facts {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--sp-3, 12px);
  align-items: center;
  min-width: 0;
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}
.agent-card__fact {
  align-items: center;
  display: flex;
  gap: 0.3125rem;
  min-width: 0;
  white-space: nowrap;
}
.agent-card__fact-key {
  overflow: hidden;
  text-overflow: ellipsis;
  color: var(--text-muted);
}
.agent-card__fact-val {
  overflow: hidden;
  text-overflow: ellipsis;
  color: var(--text);
  font-variant-numeric: tabular-nums;
}
.agent-card__fact[data-empty='true'] .agent-card__fact-val { color: var(--text-dim); }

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

/* 头行右端一组（耗时 / 时间 / 展开 / 在侧栏打开）：整组靠右，
   组内不再各自 `margin-left: auto`（两个 auto 会把剩余空间平分，
   按钮就贴不到右边）。 */
.agent-card__tail {
  align-items: center;
  display: flex;
  gap: 0.4375rem;
  margin-left: auto;
  min-width: 0;
}

.agent-card__elapsed {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.agent-card__elapsed[data-empty='true'] {
  color: var(--text-dim);
}

.agent-card__toggle {
  align-items: center;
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

.agent-card__toggle:hover {
  background: var(--bg-hover);
  border-color: var(--border);
  color: var(--text);
}

.agent-card__toggle:focus-visible {
  outline: 2px solid var(--focus-ring, var(--accent));
  outline-offset: 1px;
}

.agent-card__chevron {
  transition: transform var(--dur-fast) var(--ease-out);
}

.agent-card__chevron.is-open {
  transform: rotate(90deg);
}

.agent-card__body {
  display: flex;
  flex-direction: column;
  gap: 0.375rem;
  min-width: 0;
}

@media (prefers-reduced-motion: reduce) {
  .agent-card__chevron {
    transition: none;
  }
}
</style>
