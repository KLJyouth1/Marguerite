<!--
  顶栏五模式签名（瓣光系统）：一个 18px 的 SVG，模式切换时**瓣数**变化。
  它是低成本识别符，不是控件 —— 因此不响应点击、不进 Tab 序列，也不重复播报模式
  文案（文案由 ModeBadge 负责，签名只做形状语言）。
-->
<template>
  <span
    class="mode-sigil"
    :class="`mode-sigil--${key}`"
    :style="{ color: meta.tone }"
    aria-hidden="true"
  >
    <svg :viewBox="`0 0 ${SIGIL_VIEWBOX} ${SIGIL_VIEWBOX}`" class="mode-sigil__svg">
      <polygon class="mode-sigil__petals" :points="points" />
      <circle class="mode-sigil__core" :cx="SIGIL_CENTER" :cy="SIGIL_CENTER" r="1.3" />
    </svg>
  </span>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { activeMode } from '@/composables/useActiveMode'
import { modeSigilKeyFor, modeSigilMeta, modeSigilPolygon } from './modeSigil'

const props = defineProps<{
  /** 显式指定模式 kind；省略时跟随全局 activeMode（跨 chunk 共享的 Pinia store）。 */
  kind?: string
}>()

const SIGIL_VIEWBOX = 18
const SIGIL_CENTER = 9

const resolvedKind = computed(() => props.kind ?? activeMode.value?.kind ?? '')
const key = computed(() => modeSigilKeyFor(resolvedKind.value))
const meta = computed(() => modeSigilMeta(resolvedKind.value))
const points = computed(() => modeSigilPolygon(meta.value.petals))
</script>

<style scoped>
.mode-sigil {
  display: inline-grid;
  place-items: center;
  width: var(--mv-sigil-size);
  height: var(--mv-sigil-size);
  flex: none;
  color: var(--mv-mode-tone, var(--mv-chan-accent));
}

.mode-sigil__svg {
  width: 100%;
  height: 100%;
  overflow: visible;
}

.mode-sigil__petals {
  fill: none;
  stroke: currentColor;
  stroke-width: 1.2;
  stroke-linejoin: round;
  transition: stroke var(--mv-dur-base) var(--mv-ease-standard);
}

.mode-sigil__core {
  fill: currentColor;
}
</style>
