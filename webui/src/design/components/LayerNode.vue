<template>
  <div
    class="layer"
    :class="[
      `layer--${layer.kind}`,
      {
        'layer--hidden': !layer.visible,
        'layer--locked': layer.locked,
        'layer--selected': selected.includes(layer.id),
        'layer--hovered': hovered === layer.id,
      },
    ]"
    :data-layer-id="layer.id"
    :style="boxStyle"
    @pointerdown.stop="handleLayerDown($event, layer.id)"
  >
    <div v-if="layer.kind === 'text'" class="layer__text" :style="textStyle">{{ layer.text || ' ' }}</div>
    <img
      v-else-if="layer.kind === 'image' && resolvedImage && !mediaError"
      class="layer__image"
      :src="resolvedImage"
      :alt="layer.name"
      draggable="false"
      @error="onMediaError"
    />
    <div
      v-else-if="layer.kind === 'image' && layer.imageUrl && mediaError"
      class="layer__media-error"
      role="alert"
      data-media-error
    >
      {{ t('design.media.failed') }}
    </div>
    <!-- 子图层：编组内部用相对坐标，DOM 嵌套让旋转/透明度自然复合 -->
    <LayerNode
      v-for="childId in layer.childIds"
      :key="childId"
      :layer-id="childId"
      :layers="layers"
      :selected="selected"
      :hovered="hovered"
      :preview="preview"
      :size-preview="sizePreview"
      :rotate-preview="rotatePreview"
      :active-artboard="activeArtboard"
      :handle-layer-down="handleLayerDown"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import { releaseLayerMedia, resolveLayerMedia } from '../media'
import type { MaterializedLayer } from '../types'

const { t } = useI18n()

const props = defineProps<{
  layerId: string
  layers: Map<string, MaterializedLayer>
  selected: string[]
  hovered: string | null
  preview: Map<string, { dx: number; dy: number }>
  sizePreview: { lid: string; rect: { x: number; y: number; width: number; height: number } } | null
  rotatePreview: { lid: string; angle: number } | null
  activeArtboard: string
  handleLayerDown: (event: PointerEvent, lid: string) => void
}>()

const layer = computed(() => props.layers.get(props.layerId)!)
const resolvedImage = ref('')
const mediaError = ref(false)
let mediaRequest = 0
let activeSource = ''

function onMediaError(event: Event) {
  const source = (event.target as HTMLImageElement | null)?.getAttribute('src')
  if (!activeSource || !source || source !== resolvedImage.value) return
  mediaRequest += 1
  releaseLayerMedia(resolvedImage.value)
  resolvedImage.value = ''
  mediaError.value = true
  console.error('[design-layer] media decoding failed', activeSource)
}

watch(
  () => layer.value.imageUrl,
  async source => {
    const request = ++mediaRequest
    activeSource = source ?? ''
    releaseLayerMedia(resolvedImage.value)
    resolvedImage.value = ''
    mediaError.value = false
    if (!source) return
    try {
      const resolved = await resolveLayerMedia(source)
      if (request !== mediaRequest) {
        releaseLayerMedia(resolved)
        return
      }
      resolvedImage.value = resolved
    } catch (error) {
      if (request !== mediaRequest) return
      console.error('[design-layer] media resolution failed', source, error)
      mediaError.value = true
    }
  },
  { immediate: true },
)

onBeforeUnmount(() => {
  mediaRequest++
  releaseLayerMedia(resolvedImage.value)
  resolvedImage.value = ''
})

const boxStyle = computed(() => {
  const item = layer.value
  const size = props.sizePreview?.lid === item.id ? props.sizePreview.rect : null
  const drag = props.preview.get(item.id)
  const rotate = props.rotatePreview?.lid === item.id ? props.rotatePreview.angle : item.rotation
  const transforms: string[] = []
  if (drag) transforms.push(`translate(${drag.dx}px, ${drag.dy}px)`)
  if (rotate) transforms.push(`rotate(${rotate}deg)`)
  const style: Record<string, string> = {
    left: `${size?.x ?? item.x}px`,
    top: `${size?.y ?? item.y}px`,
    width: `${Math.max(1, size?.width ?? item.width)}px`,
    height: `${Math.max(1, size?.height ?? item.height)}px`,
    opacity: `${item.opacity}`,
  }
  if (transforms.length) style.transform = transforms.join(' ')
  if (item.kind === 'rect' || item.kind === 'instance' || item.kind === 'image') {
    style.borderRadius = item.radius > 0 ? (item.radius >= 999 ? '999px' : `${item.radius}px`) : '0'
    if (item.fill && item.fill !== 'transparent') style.background = cssColor(item.fill)
    if (item.stroke && item.strokeWidth > 0) {
      style.border = `${item.strokeWidth}px solid ${cssColor(item.stroke)}`
      style.boxSizing = 'border-box'
    }
    if (item.shadow && item.shadow !== 'none') style.boxShadow = `var(--shadow-${item.shadow})`
  }
  if (item.kind === 'ellipse') {
    style.borderRadius = '50%'
    if (item.fill && item.fill !== 'transparent') style.background = cssColor(item.fill)
    if (item.stroke && item.strokeWidth > 0) {
      style.border = `${item.strokeWidth}px solid ${cssColor(item.stroke)}`
      style.boxSizing = 'border-box'
    }
  }
  return style
})

const textStyle = computed(() => {
  const font = layer.value.font ?? { size: 16, weight: 400, lineHeight: 1.4 }
  return {
    fontSize: `${font.size}px`,
    fontWeight: `${font.weight}`,
    lineHeight: `${font.lineHeight}`,
    letterSpacing: `${font.letterSpacing ?? 0}px`,
    textAlign: font.align ?? 'left',
    color: cssColor(font.color || 'text'),
    fontFamily: font.family ? `${font.family}, var(--font-sans)` : 'var(--font-sans)',
  }
})

/** 令牌名 → `var(--name)`；已经是具体色值就原样用。 */
function cssColor(name: string): string {
  const value = name.trim()
  if (!value || value === 'transparent') return 'transparent'
  if (/^(#|rgb|hsl|oklch|color\(|var\()/i.test(value)) return value
  return `var(--${value})`
}
</script>

<style scoped>
.layer {
  position: absolute;
  transform-origin: center center;
  box-sizing: border-box;
}

.layer--hidden {
  display: none;
}

.layer--text {
  pointer-events: auto;
  cursor: text;
}

.layer__text {
  width: 100%;
  height: 100%;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  font-family: var(--font-sans);
}

.layer__image {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
  pointer-events: none;
  user-select: none;
}

.layer__media-error {
  width: 100%;
  height: 100%;
  display: grid;
  place-items: center;
  padding: var(--sp-3);
  box-sizing: border-box;
  color: var(--danger);
  background: var(--bg-surface);
  font-size: 12px;
  text-align: center;
}

.layer--group {
  background: transparent;
  pointer-events: none;
}

.layer--group > * {
  pointer-events: auto;
}
</style>
