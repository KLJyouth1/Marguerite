<template>
  <div v-if="report" class="gate-report" :class="report.passed ? 'is-pass' : 'is-fail'">
    <div class="gate-report__head">
      <span>{{ report.passed ? t('gateReport.passed') : t('gateReport.failed') }}</span>
      <span v-if="report.blocking.length" class="gate-report__muted">
        {{ t('gateReport.blockingLabel', { items: report.blocking.join(t('gateReport.blockingSeparator')) }) }}
      </span>
    </div>
    <ul v-if="report.findings.length" class="gate-report__list">
      <li v-for="(f, i) in report.findings" :key="i" :class="'v-' + f.verdict">
        <span class="gate-report__v">{{ verdictLabel(f.verdict) }}</span>
        <b>{{ f.element }}</b>{{ t('gateReport.findingSeparator') }} {{ f.detail }}
      </li>
    </ul>
  </div>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import type { GateReport, GateFinding } from './gateTypes'

defineProps<{ report: GateReport | null }>()

const { t } = useI18n()

function verdictLabel(v: GateFinding['verdict']): string {
  return v === 'pass'
    ? t('gateReport.verdictPass')
    : v === 'warn'
      ? t('gateReport.verdictWarn')
      : t('gateReport.verdictFail')
}
</script>

<style scoped>
.gate-report {
  margin-top: var(--sp-3);
  padding: var(--sp-3) var(--sp-3);
  border-radius: var(--radius-sm);
  font-size: var(--fs-xs);
  background: color-mix(in srgb, var(--card) 60%, transparent);
  border: 1px solid var(--hairline);
}
.gate-report.is-pass { border-color: color-mix(in srgb, var(--ok) 35%, var(--hairline)); }
.gate-report.is-fail { border-color: color-mix(in srgb, var(--danger) 35%, var(--hairline)); }
.gate-report__head {
  font-weight: 700;
  margin-bottom: var(--sp-2);
  display: flex;
  gap: var(--sp-2);
  align-items: baseline;
  flex-wrap: wrap;
}
.gate-report__muted { color: var(--text-dim); font-weight: 400; }
.gate-report__list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: var(--sp-1); }
.gate-report__list li { display: flex; gap: var(--sp-2); line-height: 1.5; }
.gate-report__v {
  flex-shrink: 0;
  padding: 0 var(--sp-2);
  border-radius: var(--radius-xs);
  font-size: var(--fs-2xs);
  font-weight: 700;
}
.gate-report__list li.v-pass .gate-report__v { background: color-mix(in srgb, var(--ok) 16%, transparent); color: var(--ok); }
.gate-report__list li.v-warn .gate-report__v { background: color-mix(in srgb, var(--warn) 16%, transparent); color: var(--warn); }
.gate-report__list li.v-fail .gate-report__v { background: color-mix(in srgb, var(--danger) 16%, transparent); color: var(--danger); }
.gate-report__list li.v-pass b { color: var(--ok); }
.gate-report__list li.v-fail b { color: var(--danger); }
</style>
