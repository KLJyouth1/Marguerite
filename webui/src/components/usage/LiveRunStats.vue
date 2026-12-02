<!-- LiveRunStats — W4 长任务实时看板卡片（core/src/usage/live_counters.rs 的前端视图）。
     数据源两条：`usage.runLive` 快照（RPC）+ `session.event.run_counters` 帧（WS）。
     只如实渲染后端快照：预算条按 budget_fraction 归一化（超支允许 >100% 显示），
     终态对账行只在有账可对且零尾差时出现（无账 ≠ 已对平）。宿主可传入 snapshot
     直接渲染（纯展示模式）；未传时组件按 runId/session 自拉并订阅事件帧。 -->
<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import Icon from '@/components/Icon.vue'
import { t } from '@/i18n'
import { useRpcStore } from '@/stores/rpc'
import {
  frameMatchesRun,
  isReconciled,
  normalizeBudgetFraction,
  runLive,
  type RunCountersSnapshot,
} from '@/api/liveRun'

const props = defineProps<{
  /** 监听/拉取目标 run（优先）；未传时回退到 session。两者都未传则只渲染传入的 snapshot。 */
  runId?: string
  session?: string
  /** 宿主已持有快照时直接传入（纯展示模式，组件不再取数/订阅）。 */
  snapshot?: RunCountersSnapshot | null
}>()

const counters = ref<RunCountersSnapshot | null>(props.snapshot ?? null)
const error = ref<string | null>(null)
const loading = ref(false)

const title = computed(() => String(t('agentGovernance.liveRun.title')))
const displayed = computed<RunCountersSnapshot | null>(() => props.snapshot ?? counters.value)
const reconciled = computed(() => isReconciled(displayed.value))
const budgetFraction = computed(() => normalizeBudgetFraction(displayed.value?.budget_fraction ?? null))
/** 进度条只画到 100%，数字按真实比例显示（超支如实 >100%）。 */
const budgetBarWidth = computed(() => `${Math.min(budgetFraction.value, 1) * 100}%`)
const budgetOver = computed(() => budgetFraction.value > 1)

const stats = computed(() => {
  const c = displayed.value
  if (!c) return []
  return [
    { label: String(t('agentGovernance.liveRun.llmCalls')), value: c.llm_calls },
    { label: String(t('agentGovernance.liveRun.totalTokens')), value: c.total_tokens },
    { label: String(t('agentGovernance.liveRun.promptTokens')), value: c.prompt_tokens },
    { label: String(t('agentGovernance.liveRun.completionTokens')), value: c.completion_tokens },
    { label: String(t('agentGovernance.liveRun.cacheRead')), value: c.cache_read_tokens },
  ]
})

function applyFrame(frame: unknown, meta?: { session?: string }): void {
  const f = frame as Partial<RunCountersSnapshot> | null
  const target = { runId: props.runId, session: props.session ?? meta?.session }
  if (!frameMatchesRun(f, target)) return
  counters.value = f as RunCountersSnapshot
}

let offEvent: (() => void) | null = null

onMounted(async () => {
  const rpc = useRpcStore()
  offEvent = rpc.on('session.event.run_counters', (payload: unknown, meta: unknown) =>
    applyFrame(payload, meta as { session?: string } | undefined),
  )
  if (props.snapshot != null || (!props.runId && !props.session)) return
  loading.value = true
  try {
    const result = await runLive({ runId: props.runId, session: props.session })
    if (result.ok) {
      counters.value = result.counters
    } else {
      error.value = result.reason ?? String(t('agentGovernance.liveRun.empty'))
    }
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
})

onUnmounted(() => {
  offEvent?.()
  offEvent = null
})
</script>

<template>
  <section class="live-run" role="region" :aria-label="title">
    <header class="live-run__head">
      <Icon name="gauge" :size="15" aria-hidden="true" />
      <h3 class="live-run__title">{{ title }}</h3>
      <span v-if="displayed?.terminal" class="live-run__badge live-run__badge--terminal">
        {{ t('agentGovernance.liveRun.terminal') }}
      </span>
      <span v-else-if="displayed?.exhausted_100" class="live-run__badge live-run__badge--bad">
        {{ t('agentGovernance.liveRun.exhausted100') }}
      </span>
      <span v-else-if="displayed?.warned_80" class="live-run__badge live-run__badge--warn">
        {{ t('agentGovernance.liveRun.warned80') }}
      </span>
    </header>

    <p v-if="error" class="live-run__error">{{ error }}</p>
    <p v-else-if="loading" class="live-run__hint">{{ t('shared.loading') }}</p>
    <p v-else-if="!displayed" class="live-run__hint">{{ t('agentGovernance.liveRun.empty') }}</p>
    <template v-else>
      <dl class="live-run__stats">
        <div v-for="stat in stats" :key="stat.label" class="live-run__stat">
          <dt>{{ stat.label }}</dt>
          <dd class="live-run__value">{{ stat.value }}</dd>
        </div>
      </dl>

      <div v-if="displayed.budget_tokens != null" class="live-run__budget">
        <span class="live-run__budget-label">{{ t('agentGovernance.liveRun.budget') }}</span>
        <span
          class="live-run__budget-bar"
          role="progressbar"
          :aria-valuenow="Math.round(budgetFraction * 100)"
          aria-valuemin="0"
          aria-valuemax="100"
        >
          <span class="live-run__budget-fill" :class="{ 'live-run__budget-fill--over': budgetOver }" :style="{ width: budgetBarWidth }" />
        </span>
        <span class="live-run__budget-value">{{ displayed.total_tokens }} / {{ displayed.budget_tokens }}</span>
      </div>

      <p v-if="reconciled === true" class="live-run__reconciled">
        {{ t('agentGovernance.liveRun.reconciled') }}
      </p>
    </template>
  </section>
</template>

<style scoped>
.live-run {
  display: grid;
  gap: var(--sp-2);
  padding: var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  color: var(--text);
}
.live-run__head { display: flex; align-items: center; gap: var(--sp-2); }
.live-run__title { margin: 0; font-size: var(--fs-sm); font-weight: 700; flex: 1 1 auto; }
.live-run__badge {
  padding: 1px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  font-size: var(--fs-xs);
  white-space: nowrap;
}
.live-run__badge--terminal { color: var(--ok); border-color: var(--ok); }
.live-run__badge--warn { color: var(--warn); border-color: var(--warn); }
.live-run__badge--bad { color: var(--danger); border-color: var(--danger); }
.live-run__hint { margin: 0; font-size: var(--fs-xs); color: var(--text-muted); }
.live-run__error { margin: 0; font-size: var(--fs-xs); color: var(--danger); word-break: break-word; }
.live-run__stats {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-3);
  margin: 0;
}
.live-run__stat { display: grid; gap: 2px; }
.live-run__stat dt { font-size: var(--fs-xs); color: var(--text-muted); }
.live-run__value {
  margin: 0;
  font-size: var(--fs-sm);
  font-family: var(--font-mono, monospace);
  font-weight: 600;
}
.live-run__budget {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  font-size: var(--fs-xs);
}
.live-run__budget-label { color: var(--text-muted); }
.live-run__budget-bar {
  position: relative;
  flex: 1 1 8rem;
  height: 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  overflow: hidden;
}
.live-run__budget-fill { display: block; height: 100%; background: var(--ok); }
.live-run__budget-fill--over { background: var(--danger); }
.live-run__budget-value { font-family: var(--font-mono, monospace); white-space: nowrap; }
.live-run__reconciled { margin: 0; font-size: var(--fs-xs); color: var(--ok); }
</style>
