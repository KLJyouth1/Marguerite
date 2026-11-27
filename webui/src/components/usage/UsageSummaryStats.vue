<template>
  <section
    class="stat-row control-stat-grid"
    id="usage-metrics"
    :aria-busy="loading ? 'true' : undefined"
  >
    <span v-if="loading" class="usage-summary-sr">{{ t('shared.loading') }}</span>
    <div class="stat stat--hero control-stat control-stat--hero">
      <div class="stat-label control-stat__label">{{ t('usageLogs.summary.totalTokens') }}</div>
      <div class="stat-value control-stat__value">
        <span
          v-if="loading"
          class="usage-skeleton usage-skeleton--hero"
          aria-hidden="true"
        />
        <template v-else>{{ totalTokens }}</template>
      </div>
      <div class="stat-hint control-stat__hint usage-token-breakdown">
        <span v-if="loading" class="usage-skeleton usage-skeleton--hint" aria-hidden="true" />
        <template v-else>
          <template v-for="(part, index) in tokenParts" :key="part.label">
            <span v-if="index > 0" class="usage-token-breakdown__sep">·</span>
            <span><em>{{ part.label }}</em> {{ part.value }}</span>
          </template>
        </template>
      </div>
    </div>
    <div class="stat control-stat">
      <div class="stat-label control-stat__label">{{ t('usageLogs.summary.totalCost') }}</div>
      <div class="stat-value mono control-stat__value control-stat__value--mono">
        <span v-if="loading" class="usage-skeleton usage-skeleton--value" aria-hidden="true" />
        <template v-else>{{ totalCost }}</template>
      </div>
      <div class="stat-hint control-stat__hint" :title="costHintTitle">
        <span v-if="loading" class="usage-skeleton usage-skeleton--hint" aria-hidden="true" />
        <template v-else>{{ costHintText }}</template>
      </div>
    </div>
    <div class="stat control-stat">
      <div class="stat-label control-stat__label">{{ t('usageLogs.summary.sessions') }}</div>
      <div class="stat-value control-stat__value">
        <span v-if="loading" class="usage-skeleton usage-skeleton--value" aria-hidden="true" />
        <template v-else>{{ sessionCount }}</template>
      </div>
      <div class="stat-hint control-stat__hint">
        <span v-if="loading" class="usage-skeleton usage-skeleton--hint" aria-hidden="true" />
        <template v-else>{{ t('usageLogs.summary.acrossAllModels') }}</template>
      </div>
    </div>
    <div class="stat control-stat">
      <div class="stat-label control-stat__label">{{ t('usageLogs.summary.avgCostPerSession') }}</div>
      <div class="stat-value mono control-stat__value control-stat__value--mono">
        <span v-if="loading" class="usage-skeleton usage-skeleton--value" aria-hidden="true" />
        <template v-else>{{ avgCost }}</template>
      </div>
      <div class="stat-hint control-stat__hint">
        <span v-if="loading" class="usage-skeleton usage-skeleton--hint" aria-hidden="true" />
        <template v-else>{{ t('usageLogs.summary.runningAverage') }}</template>
      </div>
    </div>
    <!-- 缓存命中率：会话级口径（台账 prompt + cache_read），不用进程级 client_hit_rate -->
    <div class="stat control-stat">
      <div class="stat-label control-stat__label">{{ t('usageLogs.cache.hitRate') }}</div>
      <div class="stat-value mono control-stat__value control-stat__value--mono">
        <span v-if="loading" class="usage-skeleton usage-skeleton--value" aria-hidden="true" />
        <template v-else>{{ cacheHitRate }}</template>
      </div>
      <div class="stat-hint control-stat__hint">
        <span v-if="loading" class="usage-skeleton usage-skeleton--hint" aria-hidden="true" />
        <template v-else>{{ cacheHitRateHint }}</template>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

withDefaults(defineProps<{
  loading?: boolean
  totalTokens: string
  tokenParts: Array<{ label: string; value: string }>
  totalCost: string
  costHintText: string
  costHintTitle: string
  sessionCount: string
  avgCost: string
  cacheHitRate: string
  cacheHitRateHint: string
}>(), {
  loading: false,
})
</script>

<style scoped>
/* 5 个 KPI 在 4 列网格里会把"缓存命中率"挤成第二行单独一张卡（实测 1440：
   第 5 张只占 1/4 宽，右侧 3 格全空，读起来像漏了一张）。把最小列宽降到 180，
   同一行就能排 5 张；窄屏自然退成 3 / 2 列，不再出现孤卡（B7 数据栅格、
   G2 信息密度）。 */
.stat-row {
  --control-stat-min: 180px;
}

.stat-hint em {
  color: var(--text-dim);
  font-style: normal;
  margin-right: 4px;
}

/* Skeleton KPI: the label stays legible so the page reads as "loading this
   number", not as a blank card. Pulse is the shared waiting cue (opacity only,
   no displacement); values never render as 0 before the snapshot lands. */
.usage-skeleton {
  display: block;
  background: color-mix(in srgb, var(--text-dim) 20%, var(--bg-surface));
  border-radius: var(--radius-sm);
  animation: usage-stat-pulse var(--dur-pulse) var(--ease-standard) infinite alternate;
}

.usage-skeleton--hero {
  height: 30px;
  width: 120px;
}

.usage-skeleton--value {
  height: 26px;
  width: 76px;
}

.usage-skeleton--hint {
  height: 12px;
  margin-top: 4px;
  width: 70%;
}

.usage-summary-sr {
  position: absolute;
  width: 1px;
  height: 1px;
  margin: -1px;
  padding: 0;
  overflow: hidden;
  clip-path: inset(50%);
  white-space: nowrap;
  border: 0;
}

@keyframes usage-stat-pulse {
  from { opacity: 0.45; }
  to { opacity: 0.9; }
}

@media (prefers-reduced-motion: reduce) {
  .usage-skeleton {
    animation: none;
    opacity: 0.7;
  }
}
</style>
