<!-- TestResultsTable — 结构化测试结果表（code-work-modes §3.3-③）。
     只渲染解析器从真实输出里认出的用例；未解析（0 用例）绝不渲染成通过，
     而是如实显示「未解析」与解析备注。 -->
<template>
  <div class="test-results" data-testid="test-results-table">
    <!-- 还没有任何输出可解析 -->
    <p v-if="!summary" class="test-results__empty">{{ t('testResults.empty') }}</p>

    <!-- 有输出但一个用例都没认出来：不是通过，是未解析 -->
    <template v-else-if="summary.unparsed">
      <p class="test-results__unparsed" role="status">{{ t('testResults.unparsed') }}</p>
      <ul v-if="summary.parseNotes.length" class="test-results__notes">
        <li v-for="(note, i) in summary.parseNotes" :key="i">{{ note }}</li>
      </ul>
      <p v-if="summary.runnerSummary" class="test-results__runner">
        {{ t('testResults.runnerSummary', { summary: summary.runnerSummary }) }}
      </p>
    </template>

    <template v-else>
      <div class="test-results__summary" role="status">
        <span class="test-results__chip test-results__chip--pass">
          {{ t('testResults.passed', { n: summary.passed }) }}
        </span>
        <span class="test-results__chip test-results__chip--fail">
          {{ t('testResults.failed', { n: summary.failed }) }}
        </span>
        <span class="test-results__chip">
          {{ t('testResults.skipped', { n: summary.skipped }) }}
        </span>
        <span class="test-results__chip">
          {{ t('testResults.total', { n: summary.total }) }}
        </span>
        <span v-if="summary.format" class="test-results__chip">{{ summary.format }}</span>
        <span v-if="summary.durationMs !== null" class="test-results__chip">
          {{ formatDuration(summary.durationMs) }}
        </span>
      </div>
      <p v-if="summary.parseNotes.length" class="test-results__notes test-results__notes--inline">
        <span v-for="(note, i) in summary.parseNotes" :key="i">{{ note }}</span>
      </p>
      <table class="test-results__table">
        <thead>
          <tr>
            <th>{{ t('testResults.colName') }}</th>
            <th>{{ t('testResults.colStatus') }}</th>
            <th>{{ t('testResults.colDuration') }}</th>
            <th>{{ t('testResults.colFailure') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="c in summary.cases" :key="c.id" :class="`test-results__row--${c.status}`">
            <td>
              <code :title="c.id">{{ c.name }}</code>
              <span v-if="c.suite" class="test-results__suite">{{ c.suite }}</span>
            </td>
            <td>
              <span :class="`test-results__status test-results__status--${c.status}`">
                {{ t(`testResults.status.${c.status}`) }}
              </span>
            </td>
            <td>{{ c.durationMs === null ? '—' : formatDuration(c.durationMs) }}</td>
            <td>
              <pre v-if="c.failure" class="test-results__failure">{{ c.failure }}</pre>
              <span v-else>—</span>
            </td>
          </tr>
        </tbody>
      </table>
    </template>
  </div>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import type { TestResultsSummary } from '@/utils/testResults'

defineProps<{
  /** null = 还没有任何输出可解析；unparsed = 有输出但没认出用例。 */
  summary: TestResultsSummary | null
}>()

const { t } = useI18n()

function formatDuration(ms: number): string {
  if (ms >= 1000) return `${(ms / 1000).toFixed(2)}s`
  return `${ms}ms`
}
</script>

<style scoped>
/* 沿用 CodingWorkspace 的 slate/mint 视觉语言（变量由祖先 .coding 定义）。 */
.test-results { display: flex; flex-direction: column; gap: 8px; margin-top: 8px; }
.test-results__empty, .test-results__unparsed { color: var(--slate-400); font-size: 11px; margin: 0; }
.test-results__unparsed { color: var(--amber-warn); }
.test-results__notes { color: var(--slate-400); font-size: 11px; margin: 0; padding-left: 16px; }
.test-results__notes--inline { padding-left: 0; list-style: none; display: flex; flex-direction: column; gap: 2px; }
.test-results__runner { color: var(--slate-400); font-size: 11px; margin: 0; overflow-wrap: anywhere; }
.test-results__summary { display: flex; flex-wrap: wrap; gap: 6px; }
.test-results__chip {
  padding: 2px 8px; border: 1px solid var(--slate-700); border-radius: 999px;
  color: var(--slate-200); font-size: 11px; white-space: nowrap;
}
.test-results__chip--pass { color: var(--mint); border-color: var(--mint-dim); }
.test-results__chip--fail { color: var(--red-missing); border-color: var(--red-missing); }
.test-results__table { width: 100%; border-collapse: collapse; font-size: 11px; }
.test-results__table th, .test-results__table td {
  padding: 4px 6px; border-bottom: 1px solid var(--slate-800);
  text-align: left; vertical-align: top;
}
.test-results__table th { color: var(--slate-400); font-weight: 400; }
.test-results__table code { color: var(--slate-200); overflow-wrap: anywhere; }
.test-results__suite { display: block; color: var(--slate-400); font-size: 10px; overflow-wrap: anywhere; }
.test-results__status { padding: 1px 6px; border-radius: 999px; border: 1px solid currentColor; white-space: nowrap; }
.test-results__status--passed { color: var(--mint); }
.test-results__status--failed { color: var(--red-missing); }
.test-results__status--skipped { color: var(--slate-400); }
.test-results__row--failed { background: color-mix(in srgb, var(--red-missing) 6%, transparent); }
.test-results__failure {
  margin: 0; max-width: 320px; max-height: 120px; overflow: auto;
  white-space: pre-wrap; word-break: break-word; color: var(--slate-400); font-size: 10px;
}
</style>
