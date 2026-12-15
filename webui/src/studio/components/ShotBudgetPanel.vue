<script setup lang="ts">
/**
 * 镜头预算：本地可编辑上限随项目 JSON 保存；用量与后端有效 gate 优先采用
 * /budget?shotId=… 的返回值。前端状态只作提示，真正重试裁决在后端。
 */
import { computed, onBeforeUnmount, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useStudioStore } from '../store'
import { budgetUsage, type ShotBudget } from '../model'
import { translateOperations } from '../operationsI18n'

/** 预算抽屉可见时的刷新周期（毫秒）。 */
const BUDGET_REFRESH_MS = 5000

const props = withDefaults(defineProps<{ active?: boolean }>(), { active: true })
const { t, locale } = useI18n()
const store = useStudioStore()
const shot = computed(() => store.selectedShot)
const project = computed(() => store.project)
const localUsage = computed(() =>
  project.value && shot.value ? budgetUsage(project.value, shot.value) : null,
)
const backendBudget = computed(() => store.operations.shotId === shot.value?.id
  ? store.operations.budget
  : null)
const gate = computed(() => store.operations.shotId === shot.value?.id
  ? store.operations.gate
  : null)
const active = computed(() => store.operationsPanelVisible || props.active)
const usage = computed(() => {
  const local = localUsage.value
  if (!local) return null
  const backend = backendBudget.value
  return {
    ...local,
    maxAttempts: backend?.shotMaxAttempts ?? local.maxAttempts,
    maxCandidates: backend?.shotMaxCandidates ?? local.maxCandidates,
    maxCostUsd: backend?.shotMaxUsd ?? local.maxCostUsd,
  }
})
const statusText = computed(() => {
  if (!gate.value) return op('statusUnavailable')
  if (gate.value.allowed === false || store.operations.circuit?.state === 'open') {
    return t('studio.budget.statusExceeded')
  }
  if (gate.value.allowed !== true) return op('statusUnavailable')
  return localUsage.value?.status === 'warn'
    ? t('studio.budget.statusWarn')
    : t('studio.budget.statusOk')
})
const gateText = computed(() => {
  if (!gate.value) return op('gateUnknown')
  return gate.value.allowed === false
    ? op('gateDenied', { level: gate.value.level, reason: gate.value.reason })
    : `${gate.value.reason} (${gate.value.used ?? '?'}/${gate.value.limit ?? '?'})`
})

let budgetTimer: ReturnType<typeof setInterval> | null = null
watch(
  () => [active.value, shot.value?.id, store.operationsPageVisible, store.operationsPanelVisible] as const,
  ([visible, shotId, pageVisible, drawerVisible]) => {
    if (budgetTimer) {
      clearInterval(budgetTimer)
      budgetTimer = null
    }
    if (!visible || !shotId || !pageVisible || drawerVisible) return
    store.invalidateOperationsRequests()
    void store.refreshOperations()
    budgetTimer = setInterval(() => {
      void store.refreshOperations()
    }, BUDGET_REFRESH_MS)
  },
  { immediate: true },
)
onBeforeUnmount(() => {
  if (budgetTimer) clearInterval(budgetTimer)
})

function numCap(value: string): number | undefined {
  const n = Number(value)
  return Number.isFinite(n) && n > 0 ? n : undefined
}

function patch(next: Partial<ShotBudget>) {
  const data = shot.value
  if (!data) return
  const merged: ShotBudget = { ...(data.budget || {}), ...next }
  for (const key of ['maxAttempts', 'maxCandidates', 'maxCostUsd'] as const) {
    if (merged[key] === undefined) delete merged[key]
  }
  store.setShotBudget(data.id, Object.keys(merged).length ? merged : ({} as ShotBudget))
}

function clearCaps() {
  if (!shot.value) return
  store.setShotBudget(shot.value.id, {})
  store.notice = t('studio.budget.cleared')
}

function openOperations() {
  store.setOperationsPanelVisible(true)
}

function op(key: string, params: Record<string, unknown> = {}): string {
  return translateOperations(locale.value, key, params)
}
</script>

<template>
  <div v-if="shot && usage" class="budget" data-testid="studio-budget">
    <header class="budget__head">
      <h3 class="budget__title">{{ t('studio.budget.title') }}</h3>
      <span
        class="budget__status"
        :class="`is-${store.operationsStatus}`"
        data-testid="studio-budget-status"
      >{{ statusText }}</span>
    </header>
    <p class="budget__hint">{{ op('budgetHint') }}</p>

    <div class="budget__usage" role="group" :aria-label="t('studio.budget.usageTitle')">
      <div class="metric">
        <span class="metric__num">{{ gate?.used ?? usage.attempts }}</span>
        <span class="metric__cap" v-if="usage.maxAttempts">/{{ usage.maxAttempts }}</span>
        <span class="metric__label">{{ t('studio.budget.usedAttempts') }}</span>
      </div>
      <div class="metric">
        <span class="metric__num">{{ usage.candidates }}</span>
        <span class="metric__cap" v-if="usage.maxCandidates">/{{ usage.maxCandidates }}</span>
        <span class="metric__label">{{ t('studio.budget.usedCandidates') }}</span>
      </div>
      <div class="metric">
        <span class="metric__num" :class="{ 'metric__num--na': usage.costUsd === null }">
          {{ usage.costUsd === null ? 'unknown' : `$${usage.costUsd.toFixed(4)}` }}
        </span>
        <span class="metric__cap" v-if="usage.maxCostUsd">/{{ usage.maxCostUsd }}</span>
        <span class="metric__label">{{ t('studio.budget.usedCost') }}</span>
      </div>
    </div>

    <p class="budget__gate" data-testid="studio-budget-gate" :data-allowed="gate?.allowed ?? 'unknown'">
      {{ gateText }}
    </p>
    <p v-if="usage.costUnknown" class="budget__alarm" data-testid="studio-budget-cost-unknown">
      {{ op(usage.costReason === 'unpriced' ? 'costReasonUnpriced' : 'costReasonUsage') }}
      <template v-if="usage.recordedCostUsd !== null">
        · {{ op('costPartial', { value: usage.recordedCostUsd.toFixed(4) }) }}
      </template>
    </p>
    <div v-if="gate?.allowed === false || usage.overAttempts || usage.overCandidates" class="budget__alarm" role="alert" data-testid="studio-budget-alarm">
      {{ gate?.reason || t('studio.budget.alarm') }}
    </div>

    <div class="budget__caps">
      <label class="budget__field">
        <span>{{ t('studio.budget.attemptCap') }}</span>
        <input
          type="number"
          min="1"
          step="1"
          inputmode="numeric"
          :value="shot.budget?.maxAttempts ?? ''"
          data-testid="studio-budget-attempts"
          @change="patch({ maxAttempts: numCap(($event.target as HTMLInputElement).value) })"
        />
      </label>
      <label class="budget__field">
        <span>{{ t('studio.budget.candidateCap') }}</span>
        <input
          type="number"
          min="1"
          step="1"
          inputmode="numeric"
          :value="shot.budget?.maxCandidates ?? ''"
          data-testid="studio-budget-candidates"
          @change="patch({ maxCandidates: numCap(($event.target as HTMLInputElement).value) })"
        />
      </label>
      <label class="budget__field">
        <span>{{ t('studio.budget.costCap') }}</span>
        <input
          type="number"
          min="0"
          step="0.01"
          inputmode="decimal"
          :value="shot.budget?.maxCostUsd ?? ''"
          data-testid="studio-budget-cost"
          @change="patch({ maxCostUsd: numCap(($event.target as HTMLInputElement).value) })"
        />
      </label>
    </div>

    <p class="budget__hint">{{ op('enforceHint') }}</p>
    <div class="budget__actions">
      <button class="btn btn--ghost btn--sm" type="button" data-testid="studio-budget-open-operations" @click="openOperations">
        {{ op('openOperations') }}
      </button>
      <button class="btn btn--ghost btn--sm" type="button" data-testid="studio-budget-clear" @click="clearCaps">
        {{ t('studio.budget.clear') }}
      </button>
    </div>
  </div>
  <p v-else class="budget__empty">{{ t('studio.budget.noShot') }}</p>
</template>

<style scoped>
.budget { display: flex; flex-direction: column; gap: var(--sp-2); padding: var(--sp-3); min-height: 0; overflow: auto; }
.budget__head { display: flex; align-items: center; justify-content: space-between; gap: var(--sp-2); }
.budget__title { margin: 0; font-size: 13px; }
.budget__status { font-size: var(--fs-2xs); padding: 2px 8px; border-radius: var(--radius-pill); border: 1px solid var(--border); color: var(--text-dim); white-space: nowrap; }
.budget__status.is-ok { color: var(--ok); border-color: color-mix(in srgb, var(--ok) 45%, var(--border)); }
.budget__status.is-warn { color: var(--warn); border-color: color-mix(in srgb, var(--warn) 45%, var(--border)); }
.budget__status.is-exceeded { color: var(--danger); border-color: color-mix(in srgb, var(--danger) 50%, var(--border)); background: color-mix(in srgb, var(--danger) 12%, transparent); }
.budget__hint { margin: 0; font-size: 11px; color: var(--text-muted); line-height: 1.6; }
.budget__usage { display: grid; grid-template-columns: repeat(3, 1fr); gap: var(--sp-2); }
.metric { display: flex; flex-direction: column; gap: 2px; padding: var(--sp-2); border: 1px solid var(--border); border-radius: var(--radius-md); background: var(--bg-elevated); text-align: center; }
.metric__num { font-size: var(--fs-lg); font-weight: 600; font-variant-numeric: tabular-nums; color: var(--text); }
.metric__num--na { color: var(--text-dim); font-size: var(--fs-sm); }
.metric__cap { font-size: 11px; color: var(--text-dim); font-variant-numeric: tabular-nums; }
.metric__label { font-size: var(--fs-2xs); color: var(--text-dim); }
.budget__alarm, .budget__gate { margin: 0; font-size: 11px; line-height: 1.55; padding: var(--sp-2); border-radius: var(--radius-md); }
.budget__alarm { color: var(--danger); background: color-mix(in srgb, var(--danger) 12%, transparent); border: 1px solid color-mix(in srgb, var(--danger) 40%, var(--border)); }
.budget__gate { color: var(--text-muted); border: 1px solid var(--border); }
.budget__caps { display: flex; flex-direction: column; gap: var(--sp-2); }
.budget__field { display: flex; align-items: center; justify-content: space-between; gap: var(--sp-2); font-size: 11px; color: var(--text-muted); }
.budget__field input { width: 96px; background: var(--bg-elevated); border: 1px solid var(--border-strong); border-radius: var(--radius-sm); color: var(--text); font-size: 11px; font-variant-numeric: tabular-nums; padding: var(--sp-1) var(--sp-2); }
.budget__field input:focus { outline: none; border-color: var(--accent); }
.budget__actions { display: flex; justify-content: space-between; gap: var(--sp-2); }
.budget__empty { padding: var(--sp-3); color: var(--text-dim); font-size: 12px; }
</style>
