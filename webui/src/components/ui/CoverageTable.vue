<!--
  覆盖枚举表（M10）+ 数字新鲜度（M12）。

  为什么不是一根进度条：`CoverageBar` 只能表达「覆盖了多少」，
  说不出「哪一类没覆盖、为什么」。这张表逐项枚举状态，
  顶部汇总用「已覆盖 N/M 类」，并强制写明数据来源与更新时间 ——
  没有时间戳的计数不允许出现在这张表上。
-->
<template>
  <section class="coverage-table" data-testid="coverage-table">
    <header class="coverage-table__head">
      <h4 class="coverage-table__title">{{ title }}</h4>
      <span class="coverage-table__summary" data-testid="coverage-summary">
        {{ t('coverage.summary', { covered, total: items.length }) }}
      </span>
    </header>

    <ul class="coverage-table__rows">
      <li
        v-for="item in items"
        :key="item.id"
        class="coverage-table__row"
        :class="`is-${item.status}`"
        :data-coverage-status="item.status"
      >
        <span class="coverage-table__dot" aria-hidden="true" />
        <span class="coverage-table__label">{{ item.label }}</span>
        <span class="coverage-table__status">{{ statusLabel(item.status) }}</span>
        <span v-if="item.detail" class="coverage-table__detail">{{ item.detail }}</span>
      </li>
    </ul>

    <!-- 新鲜度：来源 + 截至时间缺一不可；缺失时明说「未知」，不回填当前时间。 -->
    <p class="coverage-table__freshness" data-testid="coverage-freshness">
      {{ freshnessText }}
    </p>
  </section>
</template>

<script lang="ts">
export type CoverageStatus = 'covered' | 'partial' | 'missing'

export interface CoverageItem {
  id: string
  label: string
  status: CoverageStatus
  detail?: string
}
</script>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

const props = withDefaults(defineProps<{
  items: CoverageItem[]
  title: string
  /** 数据来源（如 `localModels.status`）。 */
  source?: string
  /** 数据时间（ISO / 毫秒）；拿不到就传空，界面显示「未知」。 */
  updatedAt?: string | number | null
}>(), { source: '', updatedAt: null })

const { t } = useI18n()

const covered = computed(() => props.items.filter(i => i.status === 'covered').length)

function statusLabel(status: CoverageStatus): string {
  return t(`coverage.status.${status}`)
}

const freshnessText = computed(() => {
  const source = props.source || t('coverage.sourceUnknown')
  const time = formatFreshness(props.updatedAt)
  return time
    ? t('coverage.freshness', { source, time })
    : t('coverage.freshnessUnknown', { source })
})

/** `MM-DD HH:mm`；无法解析返回空串（不显示 Invalid Date）。 */
function formatFreshness(raw: string | number | null | undefined): string {
  if (raw === null || raw === undefined || raw === '') return ''
  const date = typeof raw === 'number' ? new Date(raw) : new Date(raw)
  if (Number.isNaN(date.getTime())) return ''
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`
}
</script>

<style scoped>
.coverage-table {
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  padding: var(--sp-2) var(--sp-3);
  display: grid;
  gap: var(--sp-2);
  background: var(--bg-elevated, transparent);
}

.coverage-table__head {
  display: flex;
  align-items: baseline;
  gap: var(--sp-2);
}

.coverage-table__title {
  margin: 0;
  font-size: var(--fs-sm);
  font-weight: 650;
}

.coverage-table__summary {
  margin-inline-start: auto;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
}

.coverage-table__rows {
  list-style: none;
  margin: 0;
  padding: 0;
  display: grid;
  gap: 3px;
}

.coverage-table__row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  font-size: var(--fs-xs);
  min-height: 20px;
}

.coverage-table__dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  flex-shrink: 0;
  background: var(--text-dim);
}

.coverage-table__row.is-covered .coverage-table__dot { background: var(--ok); }
.coverage-table__row.is-partial .coverage-table__dot { background: var(--warn); }
.coverage-table__row.is-missing .coverage-table__dot {
  background: transparent;
  border: 1px solid var(--text-dim);
}

.coverage-table__label { font-weight: 600; }

.coverage-table__status { color: var(--text-muted); }

.coverage-table__detail {
  margin-inline-start: auto;
  color: var(--text-dim);
  text-align: end;
}

.coverage-table__freshness {
  margin: 0;
  color: var(--text-dim);
  font-size: var(--fs-2xs, var(--fs-xs));
}
</style>
