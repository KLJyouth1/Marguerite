<script setup lang="ts">
/**
 * P0-4 本地用量统计：把本机台账（~/.marguerite/usage.db 的 usage_events）
 * 按模型 / 会话 / 日三视图摊开，并给出费用估算与导出。
 *
 * 数据源是既有的 usage.query（core/src/usage/mod.rs 的 query_contract），
 * 本面板不新建事实源、不新增 RPC、不上传任何数据。
 *
 * 诚实口径（写进面板文案，不藏）：
 *  · 命中内置价目表的部分标为 Marguerite_estimate，不是厂商账单；
 *  · 价目表只按 input/output 折算，缓存读写部分按全价计入；
 *  · 未登记价格的模型标为 unavailable/missing，金额显示未知而非 0；
 *  · session 为空的行是「未归属」，不计入会话数口径。
 */
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRpcStore } from '@/stores/rpc'
import { requestUsageSnapshot } from '@/composables/usage/useUsageQuery'
import type { UsageRangeSelection, UsageSnapshot } from '@/types/usage'
import { buildUsageCsv } from '@/composables/usage/usageCsv'
import { formatUsageCost } from '@/composables/usage/nativeBilling'
import { downloadText } from '@/utils/browser'

const { t } = useI18n()
const rpc = useRpcStore()

/** 金额展示小数位（具名常量：硬编码门禁不收裸字面量）。 */
const COST_DECIMALS = 4
/** 三张表各自最多渲染的行数。 */
const MAX_ROWS = 20
/** 导出文件名里的范围后缀上限。 */
const EXPORT_NAME_MAX = 32

const RANGES: UsageRangeSelection[] = ['today', '7', '14', '30', 'all']

const range = ref<UsageRangeSelection>('30')
const snapshot = ref<UsageSnapshot | null>(null)
const loading = ref(false)
const error = ref<string | null>(null)

const totals = computed(() => snapshot.value?.totals ?? null)
const modelRows = computed(() => (snapshot.value?.models ?? []).slice(0, MAX_ROWS))
const sessionRows = computed(() => (snapshot.value?.sessions ?? []).slice(0, MAX_ROWS))
const dayRows = computed(() => (snapshot.value?.days ?? []).slice(0, MAX_ROWS))

const ledgerUnavailable = computed(() =>
  (snapshot.value?.coverage?.reasonCodes ?? []).includes('ledger_unavailable'),
)

function sessionLabel(row: Record<string, unknown>): string {
  const key = (row.sessionKey ?? row.session ?? row.key ?? '') as string
  return key === '' ? t('settings.localUsage.unattributed') : key
}

function number(value: unknown): number {
  const parsed = typeof value === 'number' ? value : Number(value)
  return Number.isFinite(parsed) ? parsed : 0
}

function money(value: unknown, source?: object): string {
  if (value == null) return '—'
  const parsed = Number(value)
  if (!Number.isFinite(parsed)) return '—'
  return formatUsageCost(
    parsed,
    'USD',
    1,
    COST_DECIMALS,
    source as Record<string, unknown> | undefined,
  )
}

async function load(): Promise<void> {
  loading.value = true
  error.value = null
  try {
    snapshot.value = await requestUsageSnapshot(rpc, range.value, {})
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

function exportCsv(): void {
  const current = snapshot.value
  if (!current) return
  try {
    const suffix = String(current.range.preset).slice(0, EXPORT_NAME_MAX)
    downloadText(
      `Marguerite-local-usage-${suffix}.csv`,
      'text/csv',
      buildUsageCsv(current, current.sessions ?? []),
    )
  } catch (e) {
    error.value = e instanceof Error ? e.message : t('settings.localUsage.exportFailed')
  }
}

onMounted(() => {
  void load()
})
</script>

<template>
  <section class="control-section" data-testid="local-usage-panel">
    <div class="control-section__head">
      <h3 class="control-section__title">{{ t('settings.localUsage.title') }}</h3>
      <p class="control-section__desc">{{ t('settings.localUsage.description') }}</p>
    </div>

    <p class="localusage-note" role="note">{{ t('settings.localUsage.localOnlyNotice') }}</p>
    <p class="localusage-note" role="note">{{ t('settings.localUsage.estimateNotice') }}</p>

    <div class="localusage-toolbar">
      <span class="localusage-toolbar__label">{{ t('settings.localUsage.rangeLabel') }}</span>
      <button
        v-for="item in RANGES"
        :key="item"
        type="button"
        class="btn btn--sm btn--ghost"
        :class="{ 'is-active': range === item }"
        :disabled="loading"
        @click="range = item; void load()"
      >
        {{ t('settings.localUsage.range.' + item) }}
      </button>
      <button type="button" class="btn btn--sm" :disabled="loading" @click="void load()">
        {{ t('settings.localUsage.refresh') }}
      </button>
      <button type="button" class="btn btn--sm btn--ghost" :disabled="!snapshot" @click="exportCsv()">
        {{ t('settings.localUsage.export') }}
      </button>
    </div>

    <div v-if="error" class="localusage-banner" role="alert">{{ error }}</div>
    <div v-if="loading" class="localusage-empty">{{ t('settings.localUsage.loading') }}</div>
    <p v-else-if="ledgerUnavailable" class="localusage-empty" role="status">
      {{ t('settings.localUsage.coverageUnavailable') }}
    </p>

    <template v-else-if="totals">
      <div class="localusage__grid">
        <div class="localusage__item">
          <span class="localusage__label">{{ t('settings.localUsage.totalTokens') }}</span>
          <span class="localusage__value">{{ totals.totalTokens.toLocaleString() }}</span>
        </div>
        <div class="localusage__item">
          <span class="localusage__label">{{ t('settings.localUsage.inputTokens') }}</span>
          <span class="localusage__value">{{ totals.input.toLocaleString() }}</span>
        </div>
        <div class="localusage__item">
          <span class="localusage__label">{{ t('settings.localUsage.outputTokens') }}</span>
          <span class="localusage__value">{{ totals.output.toLocaleString() }}</span>
        </div>
        <div class="localusage__item">
          <span class="localusage__label">{{ t('settings.localUsage.cacheReadTokens') }}</span>
          <span class="localusage__value">{{ totals.cacheRead.toLocaleString() }}</span>
        </div>
        <div class="localusage__item">
          <span class="localusage__label">{{ t('settings.localUsage.cacheWriteTokens') }}</span>
          <span class="localusage__value">{{ totals.cacheWrite.toLocaleString() }}</span>
        </div>
        <div class="localusage__item">
          <span class="localusage__label">{{ t('settings.localUsage.calls') }}</span>
          <span class="localusage__value">{{ totals.eventCount.toLocaleString() }}</span>
        </div>
        <div class="localusage__item">
          <span class="localusage__label">{{ t('settings.localUsage.sessions') }}</span>
          <span class="localusage__value">{{ totals.sessions.toLocaleString() }}</span>
        </div>
        <div class="localusage__item">
          <span class="localusage__label">{{ t('settings.localUsage.cost') }}</span>
          <span class="localusage__value localusage__value--cost">{{ money(totals.cost, totals) }}</span>
        </div>
      </div>

      <h4 class="localusage__subtitle">{{ t('settings.localUsage.byModel') }}</h4>
      <table v-if="modelRows.length" class="localusage-table">
        <thead>
          <tr>
            <th>{{ t('settings.localUsage.model') }}</th>
            <th>{{ t('settings.localUsage.totalTokens') }}</th>
            <th>{{ t('settings.localUsage.sessions') }}</th>
            <th>{{ t('settings.localUsage.cost') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="row in modelRows" :key="row.model">
            <td>{{ row.model }}</td>
            <td>{{ row.totalTokens.toLocaleString() }}</td>
            <td>{{ row.sessions.toLocaleString() }}</td>
            <td>{{ money(row.costUsd, row) }}</td>
          </tr>
        </tbody>
      </table>
      <p v-else class="localusage-empty">{{ t('settings.localUsage.empty') }}</p>

      <h4 class="localusage__subtitle">{{ t('settings.localUsage.bySession') }}</h4>
      <table v-if="sessionRows.length" class="localusage-table">
        <thead>
          <tr>
            <th>{{ t('settings.localUsage.session') }}</th>
            <th>{{ t('settings.localUsage.inputTokens') }}</th>
            <th>{{ t('settings.localUsage.outputTokens') }}</th>
            <th>{{ t('settings.localUsage.cost') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(row, index) in sessionRows" :key="`${sessionLabel(row)}-${index}`">
            <td>{{ sessionLabel(row) }}</td>
            <td>{{ number(row.inputTokens ?? row.input_tokens).toLocaleString() }}</td>
            <td>{{ number(row.outputTokens ?? row.output_tokens).toLocaleString() }}</td>
            <td>{{ money(row.costUsd ?? row.cost_usd, row) }}</td>
          </tr>
        </tbody>
      </table>
      <p v-else class="localusage-empty">{{ t('settings.localUsage.empty') }}</p>

      <h4 class="localusage__subtitle">{{ t('settings.localUsage.byDay') }}</h4>
      <table v-if="dayRows.length" class="localusage-table">
        <thead>
          <tr>
            <th>{{ t('settings.localUsage.date') }}</th>
            <th>{{ t('settings.localUsage.totalTokens') }}</th>
            <th>{{ t('settings.localUsage.cost') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="row in dayRows" :key="row.date">
            <td>{{ row.date }}</td>
            <td>{{ row.totals.totalTokens.toLocaleString() }}</td>
            <td>{{ money(row.totals.cost, row.totals) }}</td>
          </tr>
        </tbody>
      </table>
      <p v-else class="localusage-empty">{{ t('settings.localUsage.empty') }}</p>
    </template>
  </section>
</template>

<style scoped>
.localusage-note {
  color: var(--text-dim);
  font-size: var(--fs-xs);
  margin: var(--sp-1) 0;
}
.localusage-toolbar {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  margin: var(--sp-3) 0;
}
.localusage-toolbar__label {
  color: var(--text-dim);
  font-size: var(--fs-xs);
}
.localusage-banner {
  background: color-mix(in srgb, var(--danger) 15%, var(--bg-surface));
  border-radius: var(--radius-sm);
  color: var(--danger);
  font-size: var(--fs-sm);
  margin: var(--sp-2) 0;
  padding: var(--sp-2) var(--sp-3);
}
.localusage-empty {
  color: var(--text-muted);
  font-size: var(--fs-sm);
  padding: var(--sp-3) 0;
}
.localusage__grid {
  display: grid;
  gap: var(--sp-2);
  grid-template-columns: repeat(auto-fit, minmax(8rem, 1fr));
  margin: var(--sp-3) 0;
}
.localusage__item {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.localusage__label {
  color: var(--text-dim);
  font-size: var(--fs-xs);
}
.localusage__value {
  font-size: var(--fs-sm);
  font-weight: 600;
}
.localusage__value--cost {
  color: var(--accent);
}
.localusage__subtitle {
  font-size: var(--fs-sm);
  margin: var(--sp-4) 0 var(--sp-2);
}
.localusage-table {
  border-collapse: collapse;
  font-size: var(--fs-sm);
  width: 100%;
}
.localusage-table th,
.localusage-table td {
  border-bottom: 1px solid var(--hairline, var(--border));
  padding: var(--sp-2);
  text-align: left;
}
</style>
