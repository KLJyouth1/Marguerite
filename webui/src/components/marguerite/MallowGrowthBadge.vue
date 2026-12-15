<!--
  MallowGrowthBadge.vue — Mallow 成长徽章（纯展示组件）。
  克制不打扰：小徽章（当前阶段：一颗小雏菊图标 + 阶段名）+ 细成长条。
  不读 storage、不调任何接口；数据由父组件（第 4 路集成）经 props 传入。
  props 风格与桥上 DollCompanion.vue 一致：withDefaults(defineProps<...>）。
-->
<template>
  <div
    class="growth-badge"
    :data-stage="stage"
    role="status"
    :aria-label="ariaLabel"
  >
    <span class="growth-badge__daisy" aria-hidden="true">
      <svg viewBox="0 0 24 24" width="18" height="18">
        <g class="daisy-petals">
          <ellipse cx="12" cy="5.5" rx="2.4" ry="3.4" />
          <ellipse cx="12" cy="18.5" rx="2.4" ry="3.4" />
          <ellipse cx="5.5" cy="12" rx="3.4" ry="2.4" />
          <ellipse cx="18.5" cy="12" rx="3.4" ry="2.4" />
          <ellipse cx="7.4" cy="7.4" rx="2.4" ry="3.4" transform="rotate(-45 7.4 7.4)" />
          <ellipse cx="16.6" cy="7.4" rx="2.4" ry="3.4" transform="rotate(45 16.6 7.4)" />
          <ellipse cx="7.4" cy="16.6" rx="2.4" ry="3.4" transform="rotate(45 7.4 16.6)" />
          <ellipse cx="16.6" cy="16.6" rx="2.4" ry="3.4" transform="rotate(-45 16.6 16.6)" />
        </g>
        <circle class="daisy-center" cx="12" cy="12" r="3.2" />
      </svg>
    </span>
    <span class="growth-badge__label">{{ stageLabel }}</span>
    <span
      class="growth-badge__bar"
      role="progressbar"
      :aria-valuenow="percent"
      aria-valuemin="0"
      aria-valuemax="100"
      :aria-label="t('mallowGrowthBadge.progressAria', { percent })"
    >
      <span class="growth-badge__bar-fill" :style="{ width: `${percent}%` }" />
    </span>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { MallowGrowthStage } from '../../composables/useMallowGrowth'
import { MALLOW_GROWTH_STAGE_LABELS } from '../../composables/useMallowGrowth'

const { t } = useI18n()

export interface MallowGrowthBadgeProps {
  /** 当前阶段。 */
  stage: MallowGrowthStage
  /** 到下一阶段的进度（0–1）。 */
  progress: number
}

const props = withDefaults(defineProps<MallowGrowthBadgeProps>(), {
  stage: 'seed',
  progress: 0,
})

const stageLabel = computed(() => MALLOW_GROWTH_STAGE_LABELS[props.stage] ?? '种子')

/** progress 夹到 0–100 的整数百分比；非法输入按 0 计。 */
const percent = computed(() => {
  if (typeof props.progress !== 'number' || !Number.isFinite(props.progress)) return 0
  return Math.round(Math.min(1, Math.max(0, props.progress)) * 100)
})

const ariaLabel = computed(
  () => `Mallow 成长：${stageLabel.value}，进度 ${percent.value}%`,
)
</script>

<style scoped>
.growth-badge {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-2);
  padding: 2px 10px 2px 4px;
  border-radius: 999px;
  border: 1px solid var(--pet-hairline-6);
  background: var(--pet-white-72);
  color: var(--pet-ink);
  font-size: 12px;
  line-height: 1.4;
  white-space: nowrap;
  user-select: none;
}

.growth-badge__daisy {
  display: inline-flex;
  flex-shrink: 0;
}

.growth-badge__daisy .daisy-petals ellipse {
  fill: var(--pet-white);
  stroke: var(--daisy-stroke);
  stroke-width: 0.6;
}

.growth-badge__daisy .daisy-center {
  fill: var(--daisy-center);
}

.growth-badge[data-stage='sprout'] .growth-badge__daisy .daisy-petals ellipse {
  fill: var(--daisy-petal-sprout);
}

.growth-badge[data-stage='bloom'] .growth-badge__daisy .daisy-petals ellipse {
  fill: var(--daisy-petal-bloom);
}

.growth-badge__label {
  font-weight: 600;
}

.growth-badge__bar {
  width: 48px;
  height: 4px;
  border-radius: 999px;
  background: var(--pet-hairline-8);
  overflow: hidden;
  flex-shrink: 0;
}

.growth-badge__bar-fill {
  display: block;
  height: 100%;
  border-radius: 999px;
  background: var(--doll-accent);
  transition: width var(--dur-enter) var(--ease-out);
}

@media (prefers-reduced-motion: reduce) {
  .growth-badge__bar-fill {
    transition: none;
  }
}
</style>
