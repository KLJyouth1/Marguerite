<template>
  <details
    ref="detailsRef"
    :open="exceptional || changeSet.state.value === 'error' || changeSet.state.value === 'list'"
    class="turn-summary"
    data-testid="turn-summary-card"
    :aria-label="t('chat.turnSummary.aria')"
  >
    <summary class="turn-summary__title">{{ t('chat.turnSummary.title') }}<template v-if="view.totalMs !== null"> · {{ formatDurationMs(view.totalMs) }}</template></summary>
    <div class="turn-summary__details">

    <span class="turn-summary__metric" data-testid="turn-summary-total">
      <span class="turn-summary__label">{{ t('chat.turnSummary.total') }}</span>
      <span class="turn-summary__value">{{ formatDurationMs(view.totalMs) }}</span>
    </span>
    <span class="turn-summary__metric" data-testid="turn-summary-ttft">
      <span class="turn-summary__label">{{ t('chat.turnSummary.ttft') }}</span>
      <span class="turn-summary__value">{{ formatDurationMs(view.ttftMs) }}</span>
    </span>
    <span class="turn-summary__metric" data-testid="turn-summary-first-tool">
      <span class="turn-summary__label">{{ t('chat.turnSummary.firstTool') }}</span>
      <span class="turn-summary__value">{{ formatDurationMs(view.firstToolMs) }}</span>
    </span>
    <span class="turn-summary__metric" data-testid="turn-summary-tools">
      <span class="turn-summary__label">{{ t('chat.turnSummary.tools') }}</span>
      <span class="turn-summary__value">
        {{ view.toolCalls === null ? '—' : t('chat.turnSummary.toolCount', { n: view.toolCalls }) }}
      </span>
    </span>
    <span class="turn-summary__metric" data-testid="turn-summary-tokens">
      <span class="turn-summary__label">{{ t('chat.turnSummary.tokens') }}</span>
      <span class="turn-summary__value">
        <template v-if="view.inputTokens !== null || view.outputTokens !== null">
          ↑{{ tokenLabel(view.inputTokens) }} ↓{{ tokenLabel(view.outputTokens) }}
        </template>
        <template v-else>—</template>
      </span>
    </span>
    <span
      class="turn-summary__metric"
      data-testid="turn-summary-cost"
      :title="t('chat.turnSummary.costHint')"
    >
      <span class="turn-summary__label">{{ t('chat.turnSummary.cost') }}</span>
      <span class="turn-summary__value">{{ formatCostUsd(view.costUsd) }}</span>
    </span>

    <span
      class="turn-summary__badge"
      :class="{
        'turn-summary__badge--direct': view.directAnswer === true,
        'turn-summary__badge--tools': view.directAnswer === false,
      }"
      data-testid="turn-summary-direct"
    >
      {{ directAnswerLabel }}
    </span>

    <!-- 变更清单与指标共用这一张卡：默认折叠，空回合明确显示「本轮未修改任何文件」。 -->
    <TurnChangeSetList
      ref="changeListRef"
      class="turn-summary__changes"
      :entries="changeSet.entries.value"
      :summary="changeSet.summary.value"
      :state="changeSet.state.value"
      :error-message="changeSet.errorMessage.value"
      :can-revert="changeSet.canRevert.value"
      :reverting="changeSet.reverting.value"
      :failures="changeSet.failures.value"
      :exclusive-key="surfaceKey"
      @revert="onRevert"
    />
    </div>
  </details>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import TurnChangeSetList from '@/features/turn-changeset/TurnChangeSetList.vue'
import { useTurnChangeSet } from '@/features/turn-changeset/useTurnChangeSet'
import { registerTurnRevertHandler } from '@/features/turn-changeset/turnRevertBus'
import { useToasts } from '@/composables/useToasts'
import { useRpcStore } from '@/stores/rpc'
import {
  buildTurnSummary,
  formatCostUsd,
  formatDurationMs,
  type TurnSummaryFallback,
} from '@/features/turn-summary/turnMetrics'
import type { ChatTurnMetrics } from '@/types/chat'

const props = defineProps<{
  metrics?: ChatTurnMetrics | null
  exceptional?: boolean
  fallback?: TurnSummaryFallback
  /** 回合归属：缺任一时间边界时，变更清单如实显示「无法归属」，不猜。 */
  sessionKey?: string
  since?: string | number | null
  until?: string | number | null
}>()

const emit = defineEmits<{
  stats: [payload: { files: number, canRevert: boolean }]
  reverted: [count: number]
}>()

const { t, locale } = useI18n()
const rpc = useRpcStore()
const { pushToast } = useToasts()
const detailsRef = ref<HTMLDetailsElement | null>(null)
const changeListRef = ref<InstanceType<typeof TurnChangeSetList> | null>(null)

const view = computed(() => buildTurnSummary(props.metrics, props.fallback || {}))

/** 与回执卡使用同一回合键：证据明细 / 变更清单 / 缓存指标同一时刻只展开一个。 */
const surfaceKey = computed(() =>
  `${props.sessionKey || ''}|${String(props.since ?? '')}|${String(props.until ?? '')}`,
)

const changeSet = useTurnChangeSet({
  rpc,
  sessionKey: () => props.sessionKey || '',
  since: () => props.since,
  until: () => props.until,
})

const directAnswerLabel = computed(() => {
  if (view.value.directAnswer === true) return t('chat.turnSummary.directYes')
  if (view.value.directAnswer === false) return t('chat.turnSummary.directNo')
  return '—'
})

function tokenLabel(value: number | null): string {
  if (value === null) return '—'
  return value.toLocaleString(locale.value)
}

watch(
  () => [props.sessionKey, props.since, props.until] as const,
  ([sessionKey, since]) => {
    if (!sessionKey || since === null || since === undefined || since === '') {
      changeSet.reset()
      changeSet.state.value = 'unscoped'
      return
    }
    void changeSet.load()
  },
  { immediate: true },
)

watch(
  () => [changeSet.state.value, changeSet.summary.value.files, changeSet.summary.value.config, changeSet.canRevert.value] as const,
  ([state, files, config, canRevert]) => {
    emit('stats', {
      files: state === 'list' ? files + config : 0,
      canRevert: state === 'list' && canRevert,
    })
  },
  { immediate: true },
)

async function onRevert(paths?: string[]) {
  const result = await changeSet.revert(paths)
  if (!result) return
  if (result.failures.length === 0) {
    pushToast(t('chat.turnChanges.reverted', { n: result.reverted }), { tone: 'ok' })
    emit('reverted', result.reverted)
    return
  }
  pushToast(
    t('chat.turnChanges.partial', {
      reverted: result.reverted,
      failed: result.failures.length,
    }),
    { tone: 'warn' },
  )
}

/** 供「下一步建议」复用同一份清单的确认入口。 */
function requestRevert() {
  if (detailsRef.value) detailsRef.value.open = true
  changeListRef.value?.requestRevert()
}

let unregisterRevert: (() => void) | null = null
onMounted(() => {
  unregisterRevert = registerTurnRevertHandler(requestRevert)
})
onBeforeUnmount(() => {
  unregisterRevert?.()
  unregisterRevert = null
})

defineExpose({ requestRevert })
</script>

<style scoped>
.turn-summary {
  margin-top: 0.35rem;
  min-width: 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
}

.turn-summary__details {
  box-sizing: border-box;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.35rem 0.75rem;
  width: 100%;
  max-width: 100%;
  margin-top: 0.5rem;
  padding: 0.35rem 0.6rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.5;
}

.turn-summary__title {
  width: fit-content;
  max-width: 100%;
  cursor: pointer;
}

.turn-summary__title:focus-visible {
  box-shadow: var(--focus-ring);
}

.turn-summary__changes {
  flex: 1 1 100%;
  width: 100%;
  min-width: 0;
  margin-top: 0.35rem;
}

.turn-summary__metric {
  display: inline-flex;
  align-items: baseline;
  gap: 0.25rem;
  white-space: nowrap;
}

.turn-summary__label {
  color: var(--text-dim);
}

.turn-summary__value {
  color: var(--text);
  font-variant-numeric: tabular-nums;
}

.turn-summary__badge {
  padding: 0 0.35rem;
  border-radius: var(--radius-pill);
  border: 1px solid var(--border);
  color: var(--text-dim);
}

.turn-summary__badge--direct {
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  background: color-mix(in srgb, var(--accent) 12%, transparent);
  color: var(--accent);
}

.turn-summary__badge--tools {
  border-color: color-mix(in srgb, var(--text) 25%, var(--border));
  background: color-mix(in srgb, var(--text) 6%, transparent);
  color: var(--text-muted);
}
</style>
