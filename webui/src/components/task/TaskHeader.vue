<!-- TaskHeader — title + coarse lifecycle status + refresh for the task workspace
     (T05, P0-4). Presentational: the status is handed in from the shared
     `useTaskWorkspace` store; `refresh` is emitted so the owning view decides how
     to re-establish the live feed. -->
<script setup lang="ts">
import { computed } from 'vue'
import Icon from '@/components/Icon.vue'
import { t } from '@/i18n'
import type { TaskStatus } from '@/composables/task/useTaskWorkspace'

const props = withDefaults(
  defineProps<{
    /** Overrides the default `task.title` string (the workbench supplies its own). */
    title?: string
    subtitle?: string
    status: TaskStatus
    /** Strict gate-derived completion claim; undefined for legacy callers/tests. */
    canClaimComplete?: boolean
    /**
     * M8：等待原因码。有值时为「排队中」，**不显示失败红**；
     * 缺省表示后端没有声明等待原因 —— 不推断成「正常」也不推断成「失败」。
     */
    reasonCode?: '' | 'waiting_write_claim' | 'gate_queued'
    /** 原因细节（holder / 等待写者数 / 文件集），直接来自后端，不拼造。 */
    reasonMeta?: string
    /** 是否声明了写域：null = 后端没说 → 不显示任何字样。 */
    writeDomainDeclared?: boolean | null
  }>(),
  { title: '', subtitle: '', reasonCode: '', reasonMeta: '', writeDomainDeclared: null },
)

const emit = defineEmits<{ (e: 'refresh'): void }>()

const heading = computed(() => props.title || String(t('task.title')))
const sub = computed(() => props.subtitle || String(t('task.subtitle')))
const completionBlocked = computed(() =>
  props.status === 'completed' && props.canClaimComplete !== true,
)
const displayStatus = computed<TaskStatus>(() =>
  completionBlocked.value ? 'partial' : props.status,
)
const statusLabel = computed(() => {
  if (completionBlocked.value) {
    return String(t('workbench.runtime.quality.verdictValue.unverified'))
  }
  return String(t(`task.runStatus.${props.status}`))
})
const refreshLabel = computed(() => String(t('task.refresh')))

/** M8：有原因码 → 排队态；无原因码但明确「未声明写域」→ 只做灰字提示。 */
const queued = computed(() => props.reasonCode === 'waiting_write_claim' || props.reasonCode === 'gate_queued')
const queuedLabel = computed(() => {
  if (props.reasonCode === 'waiting_write_claim') return String(t('task.writeDomain.waitingClaim'))
  if (props.reasonCode === 'gate_queued') return String(t('task.writeDomain.gateQueued'))
  return ''
})
const showUndeclared = computed(
  () => !queued.value && props.writeDomainDeclared === false,
)

const STATUS_ICON: Record<TaskStatus, 'clock' | 'play' | 'check' | 'alertTriangle'> = {
  idle: 'clock',
  running: 'play',
  completed: 'check',
  partial: 'clock',
  failed: 'alertTriangle',
}
</script>

<template>
  <header class="task-header">
    <div class="task-header__titles">
      <h2 class="task-header__title">{{ heading }}</h2>
      <p class="task-header__subtitle">{{ sub }}</p>
    </div>
    <div class="task-header__actions">
      <span
        class="task-header__status"
        :class="`task-header__status--${displayStatus}`"
        data-testid="task-completion-claim"
        :data-can-claim-complete="canClaimComplete === true ? 'true' : 'false'"
      >
        <Icon :name="STATUS_ICON[displayStatus]" :size="13" aria-hidden="true" />
        {{ statusLabel }}
      </span>
      <!-- M8：等写域 / 门禁排队是「排队中」，不是失败。 -->
      <span
        v-if="queued"
        class="task-header__queued"
        :data-reason="reasonCode"
        :title="reasonMeta || queuedLabel"
        data-testid="task-queued-reason"
      >
        <Icon name="clock" :size="12" aria-hidden="true" />
        {{ queuedLabel }}<template v-if="reasonMeta"> · {{ reasonMeta }}</template>
      </span>
      <!-- 未声明写域：灰字提示，不把它说成等待，也不说成已获得写域。 -->
      <span v-else-if="showUndeclared" class="task-header__undeclared" data-testid="task-write-domain-undeclared">
        {{ t('task.writeDomain.undeclared') }}
      </span>
      <button
        type="button"
        class="task-header__refresh"
        :title="refreshLabel"
        :aria-label="refreshLabel"
        @click="emit('refresh')"
      >
        <Icon name="refresh" :size="14" />
      </button>
    </div>
  </header>
</template>

<style scoped>
.task-header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--sp-3);
  padding-bottom: var(--sp-3);
  border-bottom: 1px solid var(--border);
}
.task-header__titles { display: grid; gap: var(--sp-1); min-width: 0; }
.task-header__title { margin: 0; font-size: var(--fs-lg); letter-spacing: -0.01em; }
.task-header__subtitle { margin: 0; color: var(--text-muted); font-size: var(--fs-sm); }
.task-header__actions { display: flex; align-items: center; gap: var(--sp-2); flex: none; }
.task-header__status {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 2px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  font-size: var(--fs-xs);
  white-space: nowrap;
  color: var(--text-dim);
}
.task-header__status--running { color: var(--info); border-color: var(--info); }
.task-header__status--completed { color: var(--ok); border-color: var(--ok); }
.task-header__status--partial { color: var(--warn); border-color: var(--warn); }
.task-header__status--failed { color: var(--danger); border-color: var(--danger); }
/* M8：排队态用 info（非失败色），未声明写域用 dim（不是状态，只是说明）。 */
.task-header__queued {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 10px;
  border: 1px dashed color-mix(in srgb, var(--info) 55%, var(--border));
  border-radius: var(--radius-sm);
  color: var(--info);
  font-size: var(--fs-xs);
  white-space: nowrap;
}
.task-header__undeclared { color: var(--text-dim); font-size: var(--fs-xs); white-space: nowrap; }
.task-header__refresh {
  display: inline-grid;
  place-items: center;
  width: 28px;
  height: 28px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  color: var(--text-dim);
  cursor: pointer;
  transition: color var(--dur-fast) var(--ease-standard), border-color var(--dur-fast) var(--ease-standard);
}
.task-header__refresh:hover { color: var(--accent); border-color: var(--accent); }
@media (prefers-reduced-motion: reduce) { .task-header.task-header * { transition: none; animation: none; } }
</style>
