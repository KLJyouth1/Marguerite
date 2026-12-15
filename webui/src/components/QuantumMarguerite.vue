<template>
  <span class="qm" :style="boxStyle">
    <canvas
      ref="canvas"
      role="img"
      :aria-label="ariaHidden ? undefined : label"
      :aria-hidden="ariaHidden ? 'true' : undefined"
    ></canvas>
  </span>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch, type PropType } from 'vue'
import './quantum-mark.js'
import type { QuantumMarkInstance } from './quantum-mark.js'

const props = defineProps({
  preset: { type: String, default: 'large' },
  theme: { type: String, default: 'dark' },
  paused: { type: Boolean, default: false },
  label: { type: String, default: 'Marguerite' },
  size: { type: [Number, String] as PropType<number | string | null>, default: null },
  ariaHidden: { type: Boolean, default: false }
})

const SIZES: Record<string, number> = { large: 480, medium: 160, small: 48, micro: 18 }
const canvas = ref<HTMLCanvasElement | null>(null)
let inst: QuantumMarkInstance | null = null

const boxStyle = computed(() => {
  const px = props.size == null
    ? (SIZES[props.preset] || 480)
    : (typeof props.size === 'number' ? `${props.size}px` : props.size)
  return { width: px, height: px }
})

onMounted(() => {
  const q = window.QuantumMarguerite
  if (!q || !canvas.value) {
    console.warn('[QuantumMarguerite] quantum-mark.js is not loaded')
    return
  }
  inst = q.createQuantumMark(canvas.value, {
    preset: props.preset,
    theme: props.theme,
    paused: props.paused,
    label: props.label
  })
})

watch(() => props.preset, (v) => inst?.setPreset(v))
watch(() => props.theme, (v) => inst?.setTheme(v))
watch(() => props.paused, (v) => inst?.setPaused(v))
watch([() => props.label, () => props.ariaHidden], () => {
  const el = canvas.value
  if (!el) return
  if (props.ariaHidden) {
    el.setAttribute('aria-hidden', 'true')
    el.removeAttribute('aria-label')
  } else {
    el.removeAttribute('aria-hidden')
    el.setAttribute('aria-label', props.label)
  }
})

onBeforeUnmount(() => {
  inst?.destroy()
  inst = null
})
</script>

<style scoped>
.qm {
  display: inline-block;
  line-height: 0;
  vertical-align: middle;
}
canvas {
  display: block;
  width: 100%;
  height: 100%;
}
</style>
