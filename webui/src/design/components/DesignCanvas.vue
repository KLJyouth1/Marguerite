<template>
  <div class="canvas-shell" :class="[`tool--${tool}`, { 'is-panning': drag?.mode === 'pan' }]">
    <div class="ruler-corner" aria-hidden="true">
      <span class="ruler-corner__pct">{{ Math.round(viewport.scale * 100) }}%</span>
    </div>

    <div
      class="ruler ruler--x"
      aria-hidden="true"
      @pointerdown="startGuideDrag($event, 'x')"
    >
      <svg :width="size.width" :height="RULER" class="ruler__svg">
        <g v-for="tick in ticksX" :key="`x${tick.value}`">
          <line
            :x1="tick.px"
            :y1="tick.major ? RULER - 9 : RULER - 4"
            :x2="tick.px"
            :y2="RULER"
            class="ruler__tick"
          />
          <text v-if="tick.major" :x="tick.px + 4" :y="11" class="ruler__label">{{ tick.value }}</text>
        </g>
        <line :x1="pointerScreen.x" :y1="0" :x2="pointerScreen.x" :y2="RULER" class="ruler__cursor" />
      </svg>
    </div>

    <div
      class="ruler ruler--y"
      aria-hidden="true"
      @pointerdown="startGuideDrag($event, 'y')"
    >
      <svg :width="RULER" :height="size.height" class="ruler__svg">
        <g v-for="tick in ticksY" :key="`y${tick.value}`">
          <line
            :x1="tick.major ? RULER - 9 : RULER - 4"
            :y1="tick.px"
            :x2="RULER"
            :y2="tick.px"
            class="ruler__tick"
          />
          <text
            v-if="tick.major"
            :x="3"
            :y="tick.px - 4"
            class="ruler__label ruler__label--rotated"
          >{{ tick.value }}</text>
        </g>
        <line :x1="0" :y1="pointerScreen.y" :x2="RULER" :y2="pointerScreen.y" class="ruler__cursor" />
      </svg>
    </div>

    <div
      ref="viewportEl"
      class="viewport"
      @pointerdown="onPointerDown"
      @pointermove="onPointerMove"
      @pointerup="onPointerUp"
      @pointercancel="onPointerUp"
      @pointerleave="onPointerLeave"
      @dblclick="onDoubleClick"
      @wheel.prevent="onWheel"
      @contextmenu.prevent
    >
      <!-- 画板与图层：真实 DOM，文字用 DOM 渲染所以 100% 也清晰 -->
      <div class="world" :style="worldStyle">
        <div
          v-for="board in doc.artboards"
          :key="board.id"
          class="artboard"
          :class="{ 'artboard--active': activeArtboard?.id === board.id }"
          :style="artboardStyle(board)"
          :data-artboard="board.id"
        >
          <LayerNode
            v-for="childId in doc.children.get(board.id) ?? []"
            :key="childId"
            :layer-id="childId"
            :layers="doc.layers"
            :selected="selection"
            :hovered="hovered"
            :preview="previewMap"
            :size-preview="resizePreview"
            :rotate-preview="rotatePreview"
            :active-artboard="activeArtboard?.id ?? ''"
            :handle-layer-down="onLayerPointerDown"
          />
        </div>
      </div>

      <!-- 屏幕空间覆盖层：1px 线永远清晰 -->
      <svg class="overlay" :width="size.width" :height="size.height">
        <g v-if="showGrid" class="overlay__grid">
          <line
            v-for="gx in gridLines.x"
            :key="`gx${gx}`"
            :x1="gx"
            y1="0"
            :x2="gx"
            :y2="size.height"
          />
          <line
            v-for="gy in gridLines.y"
            :key="`gy${gy}`"
            x1="0"
            :y1="gy"
            :x2="size.width"
            :y2="gy"
          />
        </g>

        <g v-for="guide in visibleGuides" :key="guide.id">
          <line
            :x1="guide.axis === 'x' ? guide.px : 0"
            :y1="guide.axis === 'x' ? 0 : guide.px"
            :x2="guide.axis === 'x' ? guide.px : size.width"
            :y2="guide.axis === 'x' ? size.height : guide.px"
            class="overlay__guide"
          />
        </g>

        <g v-for="(line, index) in snapLines" :key="`snap${index}`">
          <line
            :x1="line.axis === 'x' ? toScreenX(line.at) : toScreenX(line.from)"
            :y1="line.axis === 'x' ? toScreenY(line.from) : toScreenY(line.at)"
            :x2="line.axis === 'x' ? toScreenX(line.at) : toScreenX(line.to)"
            :y2="line.axis === 'x' ? toScreenY(line.to) : toScreenY(line.at)"
            class="overlay__snap"
            :class="{ 'overlay__snap--spacing': line.kind === 'spacing' }"
          />
        </g>

        <g v-for="(hint, index) in spacingHints" :key="`sp${index}`">
          <rect
            :x="toScreenX(hint.between.x)"
            :y="toScreenY(hint.between.y)"
            :width="hint.between.width * viewport.scale"
            :height="hint.between.height * viewport.scale"
            class="overlay__spacing"
          />
          <text
            :x="toScreenX(hint.axis === 'x' ? hint.between.x + hint.between.width / 2 : hint.between.x)"
            :y="toScreenY(hint.axis === 'y' ? hint.between.y + hint.between.height / 2 : hint.between.y)"
            class="overlay__spacing-label"
            text-anchor="middle"
          >{{ hint.gap }}</text>
        </g>

        <g v-if="selectionBox && selection.length > 0">
          <rect
            :x="selectionBox.x"
            :y="selectionBox.y"
            :width="selectionBox.width"
            :height="selectionBox.height"
            class="overlay__selection"
            :transform="selectionTransform"
          />
          <template v-if="selection.length === 1">
            <rect
              v-for="handle in handles"
              :key="handle.handle"
              :x="handle.point.x - 4"
              :y="handle.point.y - 4"
              width="8"
              height="8"
              class="overlay__handle"
              :data-handle="handle.handle"
              :transform="selectionTransform"
              @pointerdown.stop="startResize($event, handle.handle)"
            />
            <circle
              :cx="handles.rotate.x"
              :cy="handles.rotate.y"
              r="4.5"
              class="overlay__handle overlay__handle--rotate"
              :transform="selectionTransform"
              @pointerdown.stop="startRotate($event)"
            />
          </template>
        </g>

        <rect
          v-if="marquee"
          :x="marquee.x"
          :y="marquee.y"
          :width="marquee.width"
          :height="marquee.height"
          class="overlay__marquee"
        />

        <rect
          v-if="createPreview"
          :x="createPreview.x"
          :y="createPreview.y"
          :width="createPreview.width"
          :height="createPreview.height"
          class="overlay__create"
        />

        <!-- 别人正在编辑的图层：虚线环 + 名字（悬停看具体字段，软锁提示） -->
        <g v-for="mark in editingOutlines" :key="`ed${mark.actor}`">
          <title>{{ mark.title }}</title>
          <rect
            :x="mark.rect.x - 3"
            :y="mark.rect.y - 3"
            :width="mark.rect.width + 6"
            :height="mark.rect.height + 6"
            class="overlay__editing"
            :style="{ stroke: mark.color, opacity: mark.paused ? 0.4 : 1 }"
          />
          <text
            :x="mark.rect.x"
            :y="mark.rect.y - 8"
            class="overlay__editing-label"
            :style="{ fill: mark.color, opacity: mark.paused ? 0.45 : 1 }"
          >{{ mark.label }}</text>
        </g>
      </svg>

      <!-- 智能体/人的光标 -->
      <div
        v-for="person in cursorList"
        :key="person.actor"
        class="cursor"
        :class="{ 'cursor--paused': person.paused, 'cursor--stale': person.stale }"
        :style="{ transform: `translate(${person.screen.x}px, ${person.screen.y}px)`, '--actor': person.color }"
      >
        <svg width="18" height="18" viewBox="0 0 18 18" class="cursor__arrow">
          <path d="M2 1.5 15.5 9.2 9.4 10.4 7 16.5z" />
        </svg>
        <span class="cursor__label">{{ person.label }}</span>
        <span v-if="person.paused" class="cursor__badge">{{ statusLabel(person.status) }}</span>
      </div>

      <!-- 文本编辑：浮在图层正上方的 textarea，字体与画布一致 -->
      <textarea
        v-if="editingText && textEditorStyle"
        ref="textAreaEl"
        class="text-editor"
        :style="textEditorStyle"
        :value="editingText.value"
        spellcheck="false"
        @input="onTextInput"
        @keydown.esc.stop.prevent="endTextEdit"
        @keydown.meta.enter.stop.prevent="endTextEdit"
        @keydown.ctrl.enter.stop.prevent="endTextEdit"
        @blur="endTextEdit"
      />

      <div v-if="guideHint" class="guide-hint" :style="guideHint.style">{{ guideHint.text }}</div>

      <slot name="overlay" />
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'

import { INITIAL_VIEWPORT_OFFSET_PX, type DesignStore } from '../store'
import {
  fitViewport,
  marqueeSelect,
  rectUnion,
  resizeRect,
  rulerTicks,
  screenToWorld,
  selectionHandles,
  snapRect,
  stepZoom,
  worldToScreen,
  zoomAt,
  type ResizeHandle,
  type Rect,
  type SnapLine,
  type SpacingHint,
} from '../geometry'
import type { MaterializedLayer } from '../types'
import { anchorOf, resolveCursor } from '../presence'
import LayerNode from './LayerNode.vue'

const props = defineProps<{ store: DesignStore }>()

const {
  doc,
  selection,
  hovered,
  tool,
  viewport,
  showGrid,
  snapEnabled,
  snapToPixel,
} = props.store
const guides = props.store.guides
const editingText = props.store.editingText
const artboard = props.store.artboard
const layers = props.store.layers
const participants = props.store.participants

const RULER = 24
const SNAP_PX = 6
/** 网格步长（文档单位）：网格绘制与网格吸附共用。 */
const GRID_STEP_PX = 8

const viewportEl = ref<HTMLElement | null>(null)
const textAreaEl = ref<HTMLTextAreaElement | null>(null)
const size = ref({ width: 800, height: 600 })
const pointerScreen = ref({ x: -100, y: -100 })
const pointerWorld = ref({ x: 0, y: 0 })
const spaceDown = ref(false)

let observer: ResizeObserver | null = null

const activeArtboard = computed(() => {
  const primary = props.store.primaryLayer.value
  if (primary && doc.value.layers.has(primary.parent)) {
    return doc.value.artboards.find((item) => item.id === primary.parent) ?? artboard.value
  }
  return artboard.value
})

const worldStyle = computed(() => ({
  transform: `translate(${viewport.x}px, ${viewport.y}px) scale(${viewport.scale})`,
}))

function artboardStyle(board: { x: number; y: number; width: number; height: number }) {
  return {
    left: `${board.x}px`,
    top: `${board.y}px`,
    width: `${board.width}px`,
    height: `${board.height}px`,
  }
}

// ------------------------------------------------------------------------- //
// 标尺与网格
// ------------------------------------------------------------------------- //
const ticksX = computed(() => {
  const { ticks } = rulerTicks(size.value.width, viewport.scale, viewport.x, 78)
  return ticks.map((tick) => ({ ...tick, px: tick.value * viewport.scale + viewport.x }))
})

const ticksY = computed(() => {
  const { ticks } = rulerTicks(size.value.height, viewport.scale, viewport.y, 78)
  return ticks.map((tick) => ({ ...tick, px: tick.value * viewport.scale + viewport.y }))
})

const gridLines = computed(() => {
  const step = GRID_STEP_PX * viewport.scale
  if (step < 4) return { x: [], y: [] }
  const xs: number[] = []
  const ys: number[] = []
  const startX = viewport.x % step
  const startY = viewport.y % step
  for (let x = startX; x < size.value.width; x += step) xs.push(Math.round(x) + 0.5)
  for (let y = startY; y < size.value.height; y += step) ys.push(Math.round(y) + 0.5)
  return { x: xs, y: ys }
})

const toScreenX = (value: number) => value * viewport.scale + viewport.x
const toScreenY = (value: number) => value * viewport.scale + viewport.y

const visibleGuides = computed(() =>
  guides.value.map((guide) => ({
    ...guide,
    px: guide.axis === 'x' ? toScreenX(guide.at) : toScreenY(guide.at),
  })),
)

// ------------------------------------------------------------------------- //
// 绝对坐标（图层嵌套时累加父偏移与旋转）
// ------------------------------------------------------------------------- //
function absoluteOf(layer: MaterializedLayer): Rect & { rotation: number } {
  let x = layer.x
  let y = layer.y
  let rotation = layer.rotation
  let cursor = layer
  let guard = 0
  while (doc.value.layers.has(cursor.parent) && guard < 32) {
    const parent = doc.value.layers.get(cursor.parent)!
    x += parent.x
    y += parent.y
    rotation += parent.rotation
    cursor = parent
    guard += 1
  }
  return { x, y, width: layer.width, height: layer.height, rotation }
}

// ------------------------------------------------------------------------- //
// 拖动预览
// ------------------------------------------------------------------------- //
const drag = ref<
  | null
  | {
      mode: 'pan' | 'marquee' | 'move' | 'resize' | 'rotate' | 'create'
      startScreen: { x: number; y: number }
      startWorld: { x: number; y: number }
      startViewport: { x: number; y: number }
      additive: boolean
      moved: boolean
      handle?: ResizeHandle
      startRects?: Map<string, Rect>
      layerId?: string
    }
>(null)

const preview = ref<{ dx: number; dy: number; ids: string[] } | null>(null)
const resizePreview = ref<{ lid: string; rect: Rect } | null>(null)
const rotatePreview = ref<{ lid: string; angle: number } | null>(null)
const marquee = ref<Rect | null>(null)
const createPreview = ref<Rect | null>(null)
const snapLines = ref<SnapLine[]>([])
const spacingHints = ref<SpacingHint[]>([])
const guideHint = ref<{ text: string; style: Record<string, string> } | null>(null)

const previewMap = computed(() => {
  const map = new Map<string, { dx: number; dy: number }>()
  if (preview.value) {
    for (const id of preview.value.ids) map.set(id, { dx: preview.value.dx, dy: preview.value.dy })
  }
  return map
})

const selectionBox = computed(() => {
  const selected = props.store.selectedLayers.value
  if (selected.length === 0) return null
  const rects = selected.map((layer) => {
    const abs = absoluteOf(layer)
    const previewed = previewMap.value.get(layer.id)
    const resize = resizePreview.value?.lid === layer.id ? resizePreview.value.rect : null
    return {
      x: abs.x + (previewed?.dx ?? 0) + (resize ? 0 : 0),
      y: abs.y + (previewed?.dy ?? 0),
      width: resize?.width ?? abs.width,
      height: resize?.height ?? abs.height,
    }
  })
  const union = rectUnion(rects)
  return {
    x: toScreenX(union.x),
    y: toScreenY(union.y),
    width: union.width * viewport.scale,
    height: union.height * viewport.scale,
  }
})

const selectionRotation = computed(() => {
  const selected = props.store.selectedLayers.value
  if (selected.length !== 1) return 0
  return rotatePreview.value?.angle ?? absoluteOf(selected[0]).rotation
})

const selectionTransform = computed(() => {
  const box = selectionBox.value
  if (!box || !selectionRotation.value) return undefined
  return `rotate(${selectionRotation.value} ${box.x + box.width / 2} ${box.y + box.height / 2})`
})

const handles = computed(() => {
  const box = selectionBox.value
  if (!box) return selectionHandles({ x: 0, y: 0, width: 0, height: 0 })
  return selectionHandles({ ...box, height: Math.max(box.height, 2) })
})

const cursorList = computed(() => {
  const list: {
    actor: string
    label: string
    status: string
    paused: boolean
    stale: boolean
    color: string
    screen: { x: number; y: number }
  }[] = []
  for (const person of participants.value) {
    if (person.isSelf || (!person.cursor && !person.anchor)) continue
    if (person.status === 'terminated') continue
    // 优先按图层锚解算：别人拖走图层后光标跟着图层走，不会钉在旧位置。
    const point = resolveCursor(person.cursor, person.anchor, doc.value.layers)
    if (!point) continue
    const screen = worldToScreen({ x: viewport.x, y: viewport.y, scale: viewport.scale }, point)
    if (screen.x < -40 || screen.y < -40 || screen.x > size.value.width + 80 || screen.y > size.value.height + 80) continue
    list.push({
      actor: person.actor,
      label: person.label,
      status: person.status,
      paused: person.paused,
      stale: person.stale,
      color: actorColor(person.level),
      screen,
    })
  }
  return list
})

const editingOutlines = computed(() => {
  const marks: { actor: string; label: string; path: string; title: string; paused: boolean; color: string; rect: Rect }[] = []
  for (const person of participants.value) {
    if (person.isSelf) continue
    const targetIds = person.editing ? [person.editing.lid] : person.selection
    for (const lid of targetIds) {
      const layer = doc.value.layers.get(lid)
      if (!layer) continue
      const abs = absoluteOf(layer)
      const path = person.editing?.path ?? ''
      marks.push({
        actor: `${person.actor}:${lid}`,
        label: person.label,
        path,
        title: path ? `${person.label} · ${layer.name} · ${path}` : `${person.label} · ${layer.name}`,
        paused: person.paused,
        color: actorColor(person.level),
        rect: {
          x: toScreenX(abs.x),
          y: toScreenY(abs.y),
          width: abs.width * viewport.scale,
          height: abs.height * viewport.scale,
        },
      })
      break
    }
  }
  return marks
})

function actorColor(level: number): string {
  // 层级色沿用桌面可视化层的约定：L0 白、L1 青、L2 琥珀、L3 绿。
  const table = ['var(--text)', 'var(--accent)', 'var(--warn)', 'var(--ok)']
  return table[Math.max(0, Math.min(3, level))] ?? 'var(--accent)'
}

function statusLabel(status: string): string {
  if (status === 'paused') return '已暂停'
  if (status === 'taken_over') return '已接管'
  if (status === 'terminated') return '已终止'
  return ''
}

// ------------------------------------------------------------------------- //
// 指针交互
// ------------------------------------------------------------------------- //
function localPoint(event: PointerEvent | WheelEvent) {
  const rect = viewportEl.value?.getBoundingClientRect()
  return { x: event.clientX - (rect?.left ?? 0), y: event.clientY - (rect?.top ?? 0) }
}

/**
 * 指针命中的图层 → 光标锚；落在画板空白处返回 null（远端退回世界坐标）。
 * 用 DOM 命中（`data-layer-id`）而不是几何遍历：旋转/嵌套/裁剪都由浏览器算好了。
 */
function anchorAt(target: EventTarget | null, world: { x: number; y: number }) {
  const node = (target as Element | null)?.closest?.('[data-layer-id]') as HTMLElement | null
  const lid = node?.dataset.layerId
  if (!lid) return null
  const layer = doc.value.layers.get(lid)
  return layer ? anchorOf(world, layer, doc.value.layers) : null
}

function snapTargets(excludeIds: string[]): Rect[] {
  const targets: Rect[] = []
  const board = activeArtboard.value
  if (board) targets.push({ x: board.x, y: board.y, width: board.width, height: board.height })
  for (const layer of layers.value) {
    if (excludeIds.includes(layer.id) || !layer.visible) continue
    if (layer.parent !== (board?.id ?? '')) continue
    targets.push(absoluteOf(layer))
  }
  for (const guide of guides.value) {
    targets.push(
      guide.axis === 'x'
        ? { x: guide.at, y: -100000, width: 0, height: 200000 }
        : { x: -100000, y: guide.at, width: 200000, height: 0 },
    )
  }
  return targets
}

function onPointerDown(event: PointerEvent) {
  if (event.button === 2) return
  const local = localPoint(event)
  const world = screenToWorld({ x: viewport.x, y: viewport.y, scale: viewport.scale }, local)
  pointerScreen.value = local
  pointerWorld.value = world
  const wantsPan = spaceDown.value || tool.value === 'hand' || event.button === 1

  viewportEl.value?.setPointerCapture(event.pointerId)
  if (wantsPan) {
    drag.value = {
      mode: 'pan',
      startScreen: local,
      startWorld: world,
      startViewport: { x: viewport.x, y: viewport.y },
      additive: false,
      moved: false,
    }
    return
  }

  if (tool.value !== 'select') {
    drag.value = {
      mode: 'create',
      startScreen: local,
      startWorld: world,
      startViewport: { x: viewport.x, y: viewport.y },
      additive: false,
      moved: false,
    }
    createPreview.value = { x: world.x, y: world.y, width: 0, height: 0 }
    return
  }

  if (!event.shiftKey) props.store.clearSelection()
  drag.value = {
    mode: 'marquee',
    startScreen: local,
    startWorld: world,
    startViewport: { x: viewport.x, y: viewport.y },
    additive: event.shiftKey,
    moved: false,
  }
  marquee.value = { x: local.x, y: local.y, width: 0, height: 0 }
}

function onLayerPointerDown(event: PointerEvent, lid: string) {
  if (event.button === 2 || spaceDown.value || tool.value === 'hand') return
  const layer = doc.value.layers.get(lid)
  if (!layer) return
  event.stopPropagation()
  const local = localPoint(event)
  const world = screenToWorld({ x: viewport.x, y: viewport.y, scale: viewport.scale }, local)
  pointerScreen.value = local
  pointerWorld.value = world

  if (event.shiftKey) {
    props.store.toggleSelect(lid)
  } else if (!selection.value.includes(lid)) {
    props.store.select([lid])
  }

  if (layer.locked) return
  viewportEl.value?.setPointerCapture(event.pointerId)
  const ids = selection.value.includes(lid) ? [...selection.value] : [lid]
  const startRects = new Map<string, Rect>()
  for (const id of ids) {
    const target = doc.value.layers.get(id)
    if (target) startRects.set(id, { x: target.x, y: target.y, width: target.width, height: target.height })
  }
  drag.value = {
    mode: 'move',
    startScreen: local,
    startWorld: world,
    startViewport: { x: viewport.x, y: viewport.y },
    additive: event.shiftKey,
    moved: false,
    startRects,
    layerId: lid,
  }
}

function onPointerMove(event: PointerEvent) {
  const local = localPoint(event)
  pointerScreen.value = local
  const world = screenToWorld({ x: viewport.x, y: viewport.y, scale: viewport.scale }, local)
  pointerWorld.value = world
  props.store.setCursor(world, anchorAt(event.target, world))

  const current = drag.value
  if (!current) return
  const dxScreen = local.x - current.startScreen.x
  const dyScreen = local.y - current.startScreen.y
  if (!current.moved && Math.hypot(dxScreen, dyScreen) > 2) current.moved = true

  if (current.mode === 'pan') {
    viewport.x = current.startViewport.x + dxScreen
    viewport.y = current.startViewport.y + dyScreen
    return
  }

  if (current.mode === 'marquee') {
    marquee.value = {
      x: Math.min(current.startScreen.x, local.x),
      y: Math.min(current.startScreen.y, local.y),
      width: Math.abs(dxScreen),
      height: Math.abs(dyScreen),
    }
    return
  }

  if (current.mode === 'create') {
    const rect = {
      x: Math.min(current.startWorld.x, world.x),
      y: Math.min(current.startWorld.y, world.y),
      width: Math.abs(world.x - current.startWorld.x),
      height: Math.abs(world.y - current.startWorld.y),
    }
    createPreview.value = {
      x: toScreenX(rect.x),
      y: toScreenY(rect.y),
      width: rect.width * viewport.scale,
      height: rect.height * viewport.scale,
    }
    return
  }

  const allowSnap = snapEnabled.value && !event.altKey

  if (current.mode === 'move' && current.startRects) {
    const ids = [...current.startRects.keys()]
    let dx = world.x - current.startWorld.x
    let dy = world.y - current.startWorld.y
    const primary = doc.value.layers.get(current.layerId ?? ids[0])
    if (primary) {
      const start = current.startRects.get(primary.id)!
      const abs = absoluteOf(primary)
      const offsetX = abs.x - primary.x
      const offsetY = abs.y - primary.y
      if (allowSnap) {
        const result = snapRect(
          { x: start.x + offsetX + dx, y: start.y + offsetY + dy, width: start.width, height: start.height },
          snapTargets(ids),
          {
            thresholdPx: SNAP_PX,
            scale: viewport.scale,
            grid: showGrid.value ? GRID_STEP_PX : null,
            snapToPixel: snapToPixel.value,
          },
        )
        dx = result.x - offsetX - start.x
        dy = result.y - offsetY - start.y
        snapLines.value = result.lines
        spacingHints.value = result.spacings
      }
    }
    preview.value = { dx, dy, ids }
    return
  }

  if (current.mode === 'resize' && current.layerId && current.startRects) {
    const layer = doc.value.layers.get(current.layerId)
    const start = current.startRects.get(current.layerId)
    if (!layer || !start) return
    const abs = absoluteOf(layer)
    const offsetX = abs.x - layer.x
    const offsetY = abs.y - layer.y
    const pointer = { x: world.x - offsetX, y: world.y - offsetY }
    let rect = resizeRect(start, current.handle!, pointer, {
      fromCenter: event.altKey,
      keepRatio: event.shiftKey,
    })
    if (allowSnap) {
      const snapped = snapRect(rect, snapTargets([layer.id]), {
        thresholdPx: SNAP_PX,
        scale: viewport.scale,
        snapToPixel: snapToPixel.value,
      })
      rect = { ...rect, x: snapped.x, y: snapped.y }
      snapLines.value = snapped.lines
    }
    resizePreview.value = { lid: layer.id, rect }
    return
  }

  if (current.mode === 'rotate' && current.layerId) {
    const layer = doc.value.layers.get(current.layerId)
    if (!layer) return
    const abs = absoluteOf(layer)
    const center = { x: abs.x + abs.width / 2, y: abs.y + abs.height / 2 }
    let angle = (Math.atan2(world.y - center.y, world.x - center.x) * 180) / Math.PI + 90
    if (event.shiftKey) angle = Math.round(angle / 15) * 15
    rotatePreview.value = { lid: layer.id, angle }
  }
}

function onPointerUp(event: PointerEvent) {
  const current = drag.value
  drag.value = null
  viewportEl.value?.releasePointerCapture?.(event.pointerId)
  if (!current) return

  if (current.mode === 'marquee') {
    const box = marquee.value
    marquee.value = null
    if (box && (box.width > 3 || box.height > 3)) {
      const worldBox = {
        x: (box.x - viewport.x) / viewport.scale,
        y: (box.y - viewport.y) / viewport.scale,
        width: box.width / viewport.scale,
        height: box.height / viewport.scale,
      }
      const board = activeArtboard.value
      const candidates = layers.value
        .filter((layer) => layer.parent === (board?.id ?? '') && layer.visible && !layer.locked)
        .map((layer) => ({ id: layer.id, rect: absoluteOf(layer) }))
      const hits = marqueeSelect(worldBox, candidates)
      props.store.select(hits, current.additive)
    }
    return
  }

  if (current.mode === 'create' && createPreview.value) {
    const worldRect = {
      x: (createPreview.value.x - viewport.x) / viewport.scale,
      y: (createPreview.value.y - viewport.y) / viewport.scale,
      width: createPreview.value.width / viewport.scale,
      height: createPreview.value.height / viewport.scale,
    }
    createPreview.value = null
    if (worldRect.width < 4 || worldRect.height < 4) {
      worldRect.width = 160
      worldRect.height = 120
    }
    const kind = tool.value === 'text' ? 'text' : tool.value === 'ellipse' ? 'ellipse' : tool.value === 'frame' ? 'rect' : 'rect'
    props.store.addLayer(kind, worldRect)
    tool.value = 'select'
    return
  }

  if (current.mode === 'move' && preview.value && current.moved) {
    const { dx, dy } = preview.value
    preview.value = null
    if (Math.abs(dx) > 0.01 || Math.abs(dy) > 0.01) {
      const pairs = props.store.selectedLayers.value.map((layer) => ({
        lid: layer.id,
        x: layer.x + dx,
        y: layer.y + dy,
      }))
      props.store.moveLayers(pairs)
    }
    snapLines.value = []
    spacingHints.value = []
    return
  }
  preview.value = null
  snapLines.value = []
  spacingHints.value = []

  if (current.mode === 'resize' && resizePreview.value) {
    const { lid, rect } = resizePreview.value
    resizePreview.value = null
    props.store.resizeLayer(lid, rect)
    return
  }

  if (current.mode === 'rotate' && rotatePreview.value) {
    const { lid, angle } = rotatePreview.value
    rotatePreview.value = null
    props.store.setLayerRotation(lid, Math.round(angle * 10) / 10)
  }
}

function onPointerLeave() {
  if (!drag.value) props.store.setCursor(null)
}

function onDoubleClick(event: MouseEvent) {
  const target = event.target as HTMLElement | null
  const node = target?.closest('[data-layer-id]') as HTMLElement | null
  const lid = node?.dataset.layerId
  if (!lid) return
  const layer = doc.value.layers.get(lid)
  if (!layer) return
  if (layer.kind === 'text') {
    props.store.beginTextEdit(lid)
    void nextTick(() => textAreaEl.value?.focus())
  }
}

function startResize(event: PointerEvent, handle: ResizeHandle) {
  const layer = props.store.primaryLayer.value
  if (!layer) return
  event.stopPropagation()
  const local = localPoint(event)
  viewportEl.value?.setPointerCapture(event.pointerId)
  drag.value = {
    mode: 'resize',
    startScreen: local,
    startWorld: screenToWorld({ x: viewport.x, y: viewport.y, scale: viewport.scale }, local),
    startViewport: { x: viewport.x, y: viewport.y },
    additive: false,
    moved: false,
    handle,
    layerId: layer.id,
    startRects: new Map([[layer.id, { x: layer.x, y: layer.y, width: layer.width, height: layer.height }]]),
  }
  resizePreview.value = { lid: layer.id, rect: { x: layer.x, y: layer.y, width: layer.width, height: layer.height } }
}

function startRotate(event: PointerEvent) {
  const layer = props.store.primaryLayer.value
  if (!layer) return
  event.stopPropagation()
  const local = localPoint(event)
  viewportEl.value?.setPointerCapture(event.pointerId)
  drag.value = {
    mode: 'rotate',
    startScreen: local,
    startWorld: screenToWorld({ x: viewport.x, y: viewport.y, scale: viewport.scale }, local),
    startViewport: { x: viewport.x, y: viewport.y },
    additive: false,
    moved: false,
    layerId: layer.id,
  }
  rotatePreview.value = { lid: layer.id, angle: layer.rotation }
}

function onWheel(event: WheelEvent) {
  const local = localPoint(event)
  if (event.ctrlKey || event.metaKey) {
    const factor = Math.exp(-event.deltaY * 0.0016)
    const next = zoomAt({ x: viewport.x, y: viewport.y, scale: viewport.scale }, local, viewport.scale * factor)
    viewport.x = next.x
    viewport.y = next.y
    viewport.scale = next.scale
    return
  }
  viewport.x -= event.deltaX
  viewport.y -= event.deltaY
}

// ------------------------------------------------------------------------- //
// 参考线
// ------------------------------------------------------------------------- //
function startGuideDrag(event: PointerEvent, axis: 'x' | 'y') {
  event.preventDefault()
  const rect = (event.currentTarget as HTMLElement).getBoundingClientRect()
  const createAt = () => {
    const world = screenToWorld(
      { x: viewport.x, y: viewport.y, scale: viewport.scale },
      {
        x: axis === 'x' ? event.clientX - (viewportEl.value?.getBoundingClientRect().left ?? 0) : 0,
        y: axis === 'y' ? event.clientY - (viewportEl.value?.getBoundingClientRect().top ?? 0) : 0,
      },
    )
    const guide = { id: `g${Date.now().toString(36)}`, axis, at: axis === 'x' ? world.x : world.y }
    guides.value = [...guides.value, guide]
    return guide
  }
  const guide = createAt()
  void rect

  const move = (moveEvent: PointerEvent) => {
    const box = viewportEl.value?.getBoundingClientRect()
    if (!box) return
    const world = screenToWorld(
      { x: viewport.x, y: viewport.y, scale: viewport.scale },
      { x: moveEvent.clientX - box.left, y: moveEvent.clientY - box.top },
    )
    const at = Math.round(axis === 'x' ? world.x : world.y)
    guides.value = guides.value.map((item) => (item.id === guide.id ? { ...item, at } : item))
    guideHint.value = {
      text: `${at}px`,
      style: {
        left: `${axis === 'x' ? toScreenX(at) + 8 : moveEvent.clientX - box.left + 12}px`,
        top: `${axis === 'x' ? moveEvent.clientY - box.top + 12 : toScreenY(at) + 8}px`,
      },
    }
  }
  const up = (upEvent: PointerEvent) => {
    const box = viewportEl.value?.getBoundingClientRect()
    window.removeEventListener('pointermove', move)
    window.removeEventListener('pointerup', up)
    guideHint.value = null
    if (!box) return
    const inside =
      upEvent.clientX >= box.left &&
      upEvent.clientX <= box.right &&
      upEvent.clientY >= box.top &&
      upEvent.clientY <= box.bottom
    if (!inside) {
      guides.value = guides.value.filter((item) => item.id !== guide.id)
    }
  }
  window.addEventListener('pointermove', move)
  window.addEventListener('pointerup', up)
}

// ------------------------------------------------------------------------- //
// 文本编辑
// ------------------------------------------------------------------------- //
const textEditorStyle = computed(() => {
  const current = editingText.value
  if (!current) return null
  const layer = doc.value.layers.get(current.lid)
  if (!layer) return null
  const abs = absoluteOf(layer)
  const font = layer.font ?? { size: 16, weight: 400, lineHeight: 1.4 }
  return {
    left: `${toScreenX(abs.x)}px`,
    top: `${toScreenY(abs.y)}px`,
    width: `${Math.max(80, abs.width * viewport.scale)}px`,
    minHeight: `${Math.max(24, abs.height * viewport.scale)}px`,
    fontSize: `${font.size * viewport.scale}px`,
    fontWeight: `${font.weight}`,
    lineHeight: `${font.lineHeight}`,
    transform: abs.rotation ? `rotate(${abs.rotation}deg)` : undefined,
    transformOrigin: 'center center',
    color: font.color ? `var(--${font.color})` : 'var(--text)',
  }
})

function onTextInput(event: Event) {
  const value = (event.target as HTMLTextAreaElement).value
  props.store.updateTextEdit(value)
}

function endTextEdit() {
  props.store.endTextEdit()
}

// ------------------------------------------------------------------------- //
// 快捷键与缩放
// ------------------------------------------------------------------------- //
function isTypingTarget(target: EventTarget | null): boolean {
  const element = target as HTMLElement | null
  if (!element) return false
  const tag = element.tagName
  return tag === 'INPUT' || tag === 'TEXTAREA' || element.isContentEditable
}

function onKeyDown(event: KeyboardEvent) {
  if (event.code === 'Space' && !isTypingTarget(event.target)) {
    spaceDown.value = true
    event.preventDefault()
  }
  if (isTypingTarget(event.target)) return
  const meta = event.metaKey || event.ctrlKey
  const key = event.key.toLowerCase()

  if (meta && key === 'z') {
    event.preventDefault()
    if (event.shiftKey) props.store.redo()
    else props.store.undo()
    return
  }
  if (meta && key === 'y' && !event.shiftKey) {
    event.preventDefault()
    props.store.redo()
    return
  }
  if (meta && key === 'a') {
    event.preventDefault()
    props.store.select(
      layers.value.filter((layer) => layer.visible && !layer.locked).map((layer) => layer.id),
    )
    return
  }
  if (meta && key === 'd') {
    event.preventDefault()
    props.store.duplicateSelection()
    return
  }
  if (meta && key === 'g') {
    event.preventDefault()
    if (event.shiftKey) props.store.ungroupSelection()
    else props.store.groupSelection()
    return
  }
  if (meta && event.code === 'Semicolon') {
    event.preventDefault()
    guides.value = []
    return
  }
  if (meta && event.code === 'Quote') {
    event.preventDefault()
    showGrid.value = !showGrid.value
    return
  }
  if (meta && key === '0') {
    event.preventDefault()
    viewport.scale = 1
    return
  }
  if (meta && key === '1') {
    event.preventDefault()
    zoomToFit()
    return
  }
  if (meta && key === '2') {
    event.preventDefault()
    zoomToSelection()
    return
  }
  if (event.key === 'Escape') {
    props.store.clearSelection()
    return
  }
  if (event.key === 'Delete' || event.key === 'Backspace') {
    event.preventDefault()
    props.store.deleteSelection()
    return
  }
  if (event.key.startsWith('Arrow') && selection.value.length > 0) {
    event.preventDefault()
    const step = event.shiftKey ? 10 : 1
    const dx = event.key === 'ArrowLeft' ? -step : event.key === 'ArrowRight' ? step : 0
    const dy = event.key === 'ArrowUp' ? -step : event.key === 'ArrowDown' ? step : 0
    props.store.nudgeSelection(dx, dy)
    return
  }
  if (!meta) {
    if (key === 'v') tool.value = 'select'
    else if (key === 'h') tool.value = 'hand'
    else if (key === 'r') tool.value = 'rect'
    else if (key === 'o') tool.value = 'ellipse'
    else if (key === 't') tool.value = 'text'
    else if (key === 'f') tool.value = 'frame'
  }
}

function onKeyUp(event: KeyboardEvent) {
  if (event.code === 'Space') spaceDown.value = false
}

function zoomToFit() {
  const board = activeArtboard.value
  if (!board) return
  const next = fitViewport(
    { x: board.x, y: board.y, width: board.width, height: board.height },
    size.value,
    56,
  )
  viewport.x = next.x
  viewport.y = next.y
  viewport.scale = next.scale
}

function zoomToSelection() {
  const selected = props.store.selectedLayers.value
  if (selected.length === 0) {
    zoomToFit()
    return
  }
  const union = rectUnion(selected.map((layer) => absoluteOf(layer)))
  const next = fitViewport(union, size.value, 96)
  viewport.x = next.x
  viewport.y = next.y
  viewport.scale = next.scale
}

function zoomStep(dir: 1 | -1) {
  const center = { x: size.value.width / 2, y: size.value.height / 2 }
  const next = zoomAt({ x: viewport.x, y: viewport.y, scale: viewport.scale }, center, stepZoom(viewport.scale, dir))
  viewport.x = next.x
  viewport.y = next.y
  viewport.scale = next.scale
}

defineExpose({ zoomToFit, zoomToSelection, zoomStep })

watch(
  () => props.store.hovered.value,
  () => undefined,
)

onMounted(() => {
  const element = viewportEl.value
  if (element) {
    const box = element.getBoundingClientRect()
    size.value = { width: box.width, height: box.height }
    observer = new ResizeObserver((entries) => {
      const entry = entries[0]
      if (entry) {
        size.value = { width: entry.contentRect.width, height: entry.contentRect.height }
      }
    })
    observer.observe(element)
  }
  window.addEventListener('keydown', onKeyDown)
  window.addEventListener('keyup', onKeyUp)
  void nextTick(() => {
    if (doc.value.artboards[0] && viewport.scale === 1 && viewport.x === INITIAL_VIEWPORT_OFFSET_PX) zoomToFit()
  })
})

onBeforeUnmount(() => {
  observer?.disconnect()
  window.removeEventListener('keydown', onKeyDown)
  window.removeEventListener('keyup', onKeyUp)
})

// 画板尺寸变化时按约束重算子层（属性面板改画板尺寸时会调用）。
watch(
  () => {
    const board = activeArtboard.value
    return board ? `${board.width}x${board.height}` : ''
  },
  () => undefined,
)
</script>

<style scoped>
.canvas-shell {
  display: grid;
  grid-template-columns: 24px 1fr;
  grid-template-rows: 24px 1fr;
  width: 100%;
  height: 100%;
  min-width: 0;
  min-height: 0;
  background: var(--bg);
  position: relative;
}

.ruler-corner {
  grid-column: 1;
  grid-row: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  background: var(--bg-surface);
  border-right: 1px solid var(--border);
  border-bottom: 1px solid var(--border);
  overflow: hidden;
}

.ruler-corner__pct {
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}

.ruler {
  background: var(--bg-surface);
  overflow: hidden;
  user-select: none;
  cursor: crosshair;
}

.ruler--x {
  grid-column: 2;
  grid-row: 1;
  border-bottom: 1px solid var(--border);
}

.ruler--y {
  grid-column: 1;
  grid-row: 2;
  border-right: 1px solid var(--border);
}

.ruler__svg {
  display: block;
}

.ruler__tick {
  stroke: var(--border-strong);
  stroke-width: 1;
  shape-rendering: crispEdges;
}

.ruler__label {
  fill: var(--text-dim);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}

.ruler__cursor {
  stroke: var(--accent);
  stroke-width: 1;
  shape-rendering: crispEdges;
}

.viewport {
  grid-column: 2;
  grid-row: 2;
  position: relative;
  overflow: hidden;
  min-width: 0;
  min-height: 0;
  touch-action: none;
  cursor: default;
}

.tool--hand .viewport {
  cursor: grab;
}

.canvas-shell.is-panning .viewport {
  cursor: grabbing;
}

.tool--rect .viewport,
.tool--ellipse .viewport,
.tool--text .viewport,
.tool--frame .viewport {
  cursor: crosshair;
}

.world {
  position: absolute;
  inset: 0;
  transform-origin: 0 0;
  will-change: transform;
}

.artboard {
  position: absolute;
  background: var(--bg-surface);
  box-shadow: var(--shadow-lg);
  overflow: hidden;
  border-radius: var(--radius-sm);
}

.artboard--active {
  outline: 1px solid var(--border-strong);
}

.overlay {
  position: absolute;
  inset: 0;
  pointer-events: none;
  overflow: visible;
}

.overlay__grid line {
  stroke: var(--border);
  stroke-width: 1;
  opacity: 0.45;
  shape-rendering: crispEdges;
}

.overlay__guide {
  stroke: var(--info);
  stroke-width: 1;
  shape-rendering: crispEdges;
}

.overlay__snap {
  stroke: var(--danger);
  stroke-width: 1;
  shape-rendering: crispEdges;
}

.overlay__snap--spacing {
  stroke-dasharray: 3 3;
}

.overlay__spacing {
  fill: color-mix(in srgb, var(--danger) 14%, transparent);
  stroke: none;
}

.overlay__spacing-label {
  fill: var(--danger);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
  dominant-baseline: middle;
}

.overlay__selection {
  fill: none;
  stroke: var(--accent);
  stroke-width: 1;
  shape-rendering: crispEdges;
}

.overlay__handle {
  fill: var(--bg-surface);
  stroke: var(--accent);
  stroke-width: 1;
  pointer-events: auto;
  cursor: nwse-resize;
}

.overlay__handle--rotate {
  cursor: grab;
}

.overlay__marquee {
  fill: color-mix(in srgb, var(--accent) 12%, transparent);
  stroke: var(--accent);
  stroke-width: 1;
  shape-rendering: crispEdges;
}

.overlay__create {
  fill: color-mix(in srgb, var(--accent) 10%, transparent);
  stroke: var(--accent);
  stroke-width: 1;
  stroke-dasharray: 4 3;
}

.overlay__editing {
  fill: none;
  stroke-width: 1;
  stroke-dasharray: 4 3;
}

.overlay__editing-label {
  font-size: 11px;
  font-weight: 600;
}

.cursor {
  position: absolute;
  top: 0;
  left: 0;
  pointer-events: none;
  display: flex;
  align-items: flex-start;
  gap: 2px;
  transition: transform var(--dur-fast) var(--ease-out);
  will-change: transform;
  z-index: 40;
}

.cursor--paused {
  opacity: 0.45;
}

.cursor--stale {
  opacity: 0.35;
}

.cursor__arrow {
  fill: var(--actor, var(--accent));
  stroke: var(--bg);
  stroke-width: 1.2;
  filter: drop-shadow(0 1px 2px var(--scrim));
}

.cursor__label {
  margin-top: var(--sp-3);
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  background: var(--actor, var(--accent));
  color: var(--bg);
  font-size: 11px;
  font-weight: 600;
  white-space: nowrap;
  max-width: 160px;
  overflow: hidden;
  text-overflow: ellipsis;
}

.cursor__badge {
  margin-top: var(--sp-3);
  padding: 1px 5px;
  border-radius: var(--radius-sm);
  border: 1px dashed var(--border-strong);
  background: var(--bg-surface);
  color: var(--text-muted);
  font-size: 11px;
  white-space: nowrap;
}

.text-editor {
  position: absolute;
  margin: 0;
  padding: 0;
  border: 1px dashed var(--accent);
  background: color-mix(in srgb, var(--bg) 72%, transparent);
  outline: none;
  resize: none;
  overflow: hidden;
  font-family: var(--font-sans);
  z-index: 30;
  caret-color: var(--accent);
}

.guide-hint {
  position: absolute;
  padding: 1px 5px;
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  color: var(--text);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
  pointer-events: none;
  z-index: 50;
  white-space: nowrap;
}
</style>
