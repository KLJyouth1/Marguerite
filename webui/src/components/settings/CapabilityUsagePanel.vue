<script setup lang="ts">
import { computed, onMounted, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import LoadingSpinner from '@/components/LoadingSpinner.vue'
import { useRpcStore } from '@/stores/rpc'

/**
 * 能力净贡献：把「已装载」与「真的被用」放在同一张表里。
 *
 * 为什么需要这一屏：本机实测 skill 的 `selectionsTotal` 是 2、`calls30d` 是 0
 * ——路由选中过、模型一次没调用。后端账本（`capability.router.usage` +
 * `capability_router_stats.json`）早就在记这件事，但**前端从未调用过这个 RPC**，
 * 于是「装了 25 个技能、0 次调用」这种状态可以躺几个月没人发现。
 *
 * 这里只做读取与排序，不新增任何指标口径：口径唯一事实源在
 * `core/src/agent/sparse_activation.rs::usage_report`。
 */
const USAGE_METHOD = 'capability.router.usage'
const WINDOW_DAYS = 30
const TOP_ROWS = 8

interface CapabilityRow {
  id: string
  kind: string
  title: string
  calls: number
  successes: number
  hitRate: number | null
  selections: number
  alwaysOn: boolean
}

const { t } = useI18n()
const rpc = useRpcStore()

const state = ref<'loading' | 'ready' | 'unsupported' | 'error'>('loading')
const rows = shallowRef<CapabilityRow[]>([])
const windowDays = ref(WINDOW_DAYS)

function objectValue(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' ? value as Record<string, unknown> : {}
}
function numberValue(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : 0
}

function normalize(payload: unknown): CapabilityRow[] {
  const data = objectValue(payload)
  const list = Array.isArray(data.capabilities) ? data.capabilities : []
  windowDays.value = numberValue(data.windowDays) || WINDOW_DAYS
  const out: CapabilityRow[] = []
  for (const raw of list) {
    const entry = objectValue(raw)
    const id = typeof entry.id === 'string' ? entry.id : ''
    if (!id) continue
    const hit = entry.hitRate30d
    out.push({
      id,
      kind: typeof entry.kind === 'string' ? entry.kind : '',
      title: typeof entry.title === 'string' && entry.title ? entry.title : id,
      calls: numberValue(entry.calls30d),
      successes: numberValue(entry.successes30d),
      hitRate: typeof hit === 'number' && Number.isFinite(hit) ? hit : null,
      selections: numberValue(entry.selectionsTotal),
      alwaysOn: entry.alwaysOn === true,
    })
  }
  return out
}

const loaded = computed(() => rows.value.length)
const called = computed(() => rows.value.filter((r) => r.calls > 0).length)
/**
 * 选中但零调用：最刺眼的一列。
 *
 * 判据只认「路由确实选中过 + 窗口内一次没调用」。仅凭 `calls === 0` 会把
 * 从未进入候选池的能力也算进来（那属于"没装上/不相关"，不是"装了没用"）。
 */
const selectedNeverUsed = computed(() =>
  rows.value.filter((r) => r.selections > 0 && r.calls === 0),
)
/**
 * 表格排序：**「选中但零调用」永远排最前**，其余按选中次数降序。
 *
 * 不按「选中次数」当第一关键字：那样 `bash`（选中 9 次、调用 12 次）会压住
 * 「选中 2 次、调用 0 次」——正是最该被看见的那一行被挤到看不见的位置，
 * 这一屏就白做了。
 */
const tableRows = computed(() =>
  [...rows.value]
    .sort((a, b) => {
      const idle = (r: CapabilityRow) => (r.selections > 0 && r.calls === 0 ? 0 : 1)
      return idle(a) - idle(b) || b.selections - a.selections || b.calls - a.calls
    })
    .slice(0, TOP_ROWS),
)
const neverUsedNames = computed(() =>
  selectedNeverUsed.value.slice(0, 6).map((r) => r.title).join('、'),
)

function percent(rate: number | null): string {
  if (rate === null) return '—'
  return `${Math.round(rate * 100)}%`
}

async function load(): Promise<void> {
  if (!rpc.supportsMethod(USAGE_METHOD)) {
    state.value = 'unsupported'
    return
  }
  state.value = 'loading'
  try {
    rows.value = normalize(await rpc.call(USAGE_METHOD, { days: WINDOW_DAYS }))
    state.value = 'ready'
  } catch {
    state.value = 'error'
  }
}

onMounted(load)
</script>

<template>
  <section class="cap-usage" data-testid="capability-usage-panel">
    <header class="cap-usage__head">
      <h3 class="cap-usage__title">{{ t('settings.capabilityUsage.title') }}</h3>
      <p class="cap-usage__desc">{{ t('settings.capabilityUsage.desc') }}</p>
      <button type="button" class="cap-usage__refresh" :disabled="state === 'loading'" @click="load">
        {{ t('settings.capabilityUsage.refresh') }}
      </button>
    </header>

    <div v-if="state === 'loading'" class="cap-usage__center">
      <LoadingSpinner />
    </div>
    <p v-else-if="state === 'unsupported'" class="cap-usage__notice" role="status">
      {{ t('settings.capabilityUsage.unsupported') }}
    </p>
    <p v-else-if="state === 'error'" class="cap-usage__notice cap-usage__notice--error" role="alert">
      {{ t('settings.capabilityUsage.failed') }}
    </p>
    <template v-else>
      <ul class="cap-usage__summary">
        <li class="cap-usage__stat">
          <span class="cap-usage__stat-value">{{ loaded }}</span>
          <span class="cap-usage__stat-label">{{ t('settings.capabilityUsage.loaded') }}</span>
        </li>
        <li class="cap-usage__stat">
          <span class="cap-usage__stat-value">{{ called }}</span>
          <span class="cap-usage__stat-label">
            {{ t('settings.capabilityUsage.called', { days: windowDays }) }}
          </span>
        </li>
        <li class="cap-usage__stat" :data-warn="selectedNeverUsed.length > 0 ? 'true' : 'false'">
          <span class="cap-usage__stat-value">{{ selectedNeverUsed.length }}</span>
          <span class="cap-usage__stat-label">
            {{ t('settings.capabilityUsage.selectedNeverUsed') }}
          </span>
        </li>
      </ul>

      <table class="cap-usage__table">
        <thead>
          <tr>
            <th scope="col">{{ t('settings.capabilityUsage.colName') }}</th>
            <th scope="col">{{ t('settings.capabilityUsage.colSelections') }}</th>
            <th scope="col">{{ t('settings.capabilityUsage.colCalls', { days: windowDays }) }}</th>
            <th scope="col">{{ t('settings.capabilityUsage.colHitRate') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="row in tableRows"
            :key="row.id"
            :data-idle="row.selections > 0 && row.calls === 0 ? 'true' : 'false'"
          >
            <td class="cap-usage__name" :title="row.id">{{ row.title }}</td>
            <td>{{ row.selections }}</td>
            <td>{{ row.calls }}</td>
            <td>{{ percent(row.hitRate) }}</td>
          </tr>
        </tbody>
      </table>

      <!-- 只统计「被选中过却一次没调用」：这是「装了但没用」的可核对证据。 -->
      <p v-if="selectedNeverUsed.length > 0" class="cap-usage__notice" role="status">
        {{ t('settings.capabilityUsage.neverUsed', { names: neverUsedNames }) }}
      </p>
    </template>
  </section>
</template>

<style scoped>
.cap-usage {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-4);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  color: var(--text);
}
.cap-usage__head { display: flex; flex-direction: column; gap: var(--sp-1); position: relative; }
.cap-usage__title { margin: 0; font-size: var(--fs-md); font-weight: 600; }
.cap-usage__desc { margin: 0; font-size: var(--fs-xs); color: var(--text-muted); line-height: 1.55; }
.cap-usage__refresh {
  position: absolute;
  inset-inline-end: 0;
  inset-block-start: 0;
  padding: 0 var(--sp-2);
  height: 26px;
  font-size: 0.75rem;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg);
  color: var(--text);
  cursor: pointer;
}
.cap-usage__refresh:disabled { opacity: 0.6; cursor: default; }
.cap-usage__center { display: flex; justify-content: center; padding: var(--sp-4) 0; }
.cap-usage__summary { display: flex; flex-wrap: wrap; gap: var(--sp-3); margin: 0; padding: 0; list-style: none; }
.cap-usage__stat {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 96px;
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg);
}
.cap-usage__stat[data-warn='true'] { border-color: var(--warning, var(--border)); }
.cap-usage__stat-value { font-size: var(--fs-lg); font-weight: 600; font-variant-numeric: tabular-nums; }
.cap-usage__stat-label { font-size: var(--fs-2xs); color: var(--text-muted); }
.cap-usage__table { width: 100%; border-collapse: collapse; font-size: var(--fs-xs); }
.cap-usage__table th,
.cap-usage__table td { padding: var(--sp-1) var(--sp-2); text-align: start; border-bottom: 1px solid var(--border); }
.cap-usage__table th { color: var(--text-muted); font-weight: 500; }
.cap-usage__table td:not(.cap-usage__name) { font-variant-numeric: tabular-nums; }
.cap-usage__table tr[data-idle='true'] .cap-usage__name { color: var(--warning, var(--text-muted)); }
.cap-usage__name { max-width: 240px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.cap-usage__notice { margin: 0; font-size: var(--fs-xs); color: var(--text-muted); line-height: 1.55; }
.cap-usage__notice--error { color: var(--danger, var(--text-muted)); }
</style>
