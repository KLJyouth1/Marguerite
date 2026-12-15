<!--
  思考态量子标（LOGO.md §3 · micro 预设，16–18px）。
  · 运行中：真实 canvas 实例（`QuantumMarguerite`，自带呼吸与坍缩帧）；
  · 等待人 / 无心跳：`paused`（同一实例停住，不是换一个图标）；
  · 已收口 / reduced-motion / 无 2D canvas：官方静态帧 PNG。
  旁边已有可见文案时给标 `aria-hidden`，避免读屏重复播报。
-->
<template>
  <QuantumMarguerite
    v-if="animate"
    class="thinking-mark"
    preset="micro"
    :theme="theme"
    :paused="paused"
    :label="label"
    :aria-hidden="true"
  />
  <img
    v-else
    class="thinking-mark"
    :src="staticUrl"
    width="16"
    height="16"
    alt=""
    aria-hidden="true"
  />
</template>

<script setup lang="ts">
import { computed } from 'vue'
import QuantumMarguerite from '@/components/QuantumMarguerite.vue'
import { useQuantumMark } from '@/composables/useQuantumMark'

const props = withDefaults(defineProps<{
  /** 本轮正在跑（否则一律静态帧）。 */
  live?: boolean
  /** 等待裁决 / 无心跳：canvas 停住。 */
  paused?: boolean
  label?: string
}>(), {
  live: false,
  paused: false,
  label: 'Marguerite',
})

const { theme, reduced, staticUrl } = useQuantumMark()

// 无 2D canvas 的环境（happy-dom 等）不能跑粒子：退回静态帧，而不是让组件抛错。
const has2d = typeof document !== 'undefined'
  && typeof document.createElement('canvas').getContext === 'function'
  && !!document.createElement('canvas').getContext('2d')

const animate = computed(() => props.live && !reduced.value && has2d)
</script>

<style scoped>
.thinking-mark {
  flex: 0 0 auto;
  display: block;
  width: 16px;
  height: 16px;
}
</style>
