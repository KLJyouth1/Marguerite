<template>
  <div class="tree">
    <div class="tree__head">
      <span class="tree__title">{{ t('design.layers.title') }}</span>
      <span class="tree__count">{{ rows.length }}</span>
    </div>
    <div class="tree__filter">
      <input
        v-model="filter"
        class="tree__search"
        :placeholder="t('design.layers.filter')"
        :aria-label="t('design.layers.filter')"
      />
    </div>

    <div class="tree__body" @dragover.prevent @drop="onDropRoot">
      <div
        v-for="row in visibleRows"
        :key="row.layer.id"
        class="row"
        :class="{
          'row--selected': selection.includes(row.layer.id),
          'row--hidden': !row.layer.visible,
          'row--hovered': hovered === row.layer.id,
          'row--drop-before': dropTarget?.beforeId === row.layer.id,
          'row--drop-after': dropTarget?.afterId === row.layer.id,
        }"
        :draggable="!row.layer.locked"
        :style="{ paddingLeft: `${6 + row.depth * 12}px` }"
        @pointerenter="hovered = row.layer.id"
        @pointerleave="hovered = null"
        @click="onSelect($event, row.layer.id)"
        @dblclick.stop="startRename(row.layer)"
        @dragstart="onDragStart($event, row.layer.id)"
        @dragover.prevent="onDragOver($event, row)"
        @drop.prevent.stop="onDropRow($event, row)"
        @dragend="resetDrag"
      >
        <button
          v-if="row.layer.childIds.length > 0"
          class="row__chevron"
          :aria-label="t('design.layers.expand')"
          @click.stop="toggleCollapse(row.layer.id)"
        >
          <svg viewBox="0 0 12 12" width="10" height="10" :style="{ transform: collapsed.has(row.layer.id) ? 'none' : 'rotate(90deg)' }">
            <path d="M4 2l4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.4" />
          </svg>
        </button>
        <span v-else class="row__chevron row__chevron--empty" />

        <span class="row__kind" :data-kind="row.layer.kind">
          <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
            <path :d="kindPath(row.layer.kind)" fill="none" stroke="currentColor" stroke-width="1.2" />
          </svg>
        </span>

        <input
          v-if="renaming === row.layer.id"
          ref="renameInput"
          class="row__rename"
          :value="row.layer.name"
          @keydown.enter.prevent="commitRename(row.layer.id, ($event.target as HTMLInputElement).value)"
          @keydown.esc.prevent="renaming = null"
          @blur="commitRename(row.layer.id, ($event.target as HTMLInputElement).value)"
        />
        <span v-else class="row__name" :title="row.layer.name">{{ row.layer.name }}</span>

        <span class="row__actions">
          <button
            class="row__icon"
            :class="{ 'row__icon--on': !row.layer.visible }"
            :title="t('design.layers.visible')"
            @click.stop="store.patchLayer(row.layer.id, 'visible', !row.layer.visible)"
          >
            <svg viewBox="0 0 16 16" width="12" height="12">
              <path
                :d="row.layer.visible ? EYE_VISIBLE_PATH : EYE_HIDDEN_PATH"
                fill="none"
                stroke="currentColor"
                stroke-width="1.2"
              />
              <circle v-if="row.layer.visible" cx="8" cy="8" r="1.8" fill="currentColor" />
            </svg>
          </button>
          <button
            class="row__icon"
            :class="{ 'row__icon--on': row.layer.locked }"
            :title="t('design.layers.lock')"
            @click.stop="store.patchLayer(row.layer.id, 'locked', !row.layer.locked)"
          >
            <svg viewBox="0 0 16 16" width="12" height="12">
              <rect x="3.5" y="7" width="9" height="7" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.2" />
              <path v-if="row.layer.locked" d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" fill="none" stroke="currentColor" stroke-width="1.2" />
            </svg>
          </button>
        </span>
      </div>

      <p v-if="visibleRows.length === 0" class="tree__empty">{{ t('design.layers.empty') }}</p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import type { DesignStore } from '../store'
import type { LayerKind, MaterializedLayer } from '../types'

/** 可见性眼睛图标路径（16×16 viewBox）：睁眼 / 闭眼斜线。 */
const EYE_VISIBLE_PATH = 'M1 8s2.5-4.5 7-4.5S15 8 15 8s-2.5 4.5-7 4.5S1 8 1 8Z'
const EYE_HIDDEN_PATH = 'M2 2l12 12'

const props = defineProps<{ store: DesignStore }>()
const { t } = useI18n()
const { doc, selection, hovered } = props.store

const filter = ref('')
const collapsed = ref(new Set<string>())
const renaming = ref<string | null>(null)
const renameInput = ref<HTMLInputElement[] | null>(null)
const dragging = ref<string | null>(null)
const dropTarget = ref<{ parent: string; beforeId: string | null; afterId: string | null } | null>(null)

interface Row {
  layer: MaterializedLayer
  depth: number
}

const rows = computed<Row[]>(() => {
  const out: Row[] = []
  const walk = (parentId: string, depth: number) => {
    for (const id of doc.value.children.get(parentId) ?? []) {
      const layer = doc.value.layers.get(id)
      if (!layer) continue
      out.push({ layer, depth })
      if (!collapsed.value.has(id)) walk(id, depth + 1)
    }
  }
  for (const board of doc.value.artboards) walk(board.id, 0)
  return out
})

const visibleRows = computed(() => {
  const keyword = filter.value.trim().toLowerCase()
  if (!keyword) return rows.value
  return rows.value.filter((row) => row.layer.name.toLowerCase().includes(keyword))
})

function kindPath(kind: LayerKind): string {
  switch (kind) {
    case 'text':
      return 'M3 3h10 M8 3v10 M6 13h4'
    case 'ellipse':
      return 'M8 3a5 5 0 1 0 0 10A5 5 0 0 0 8 3z'
    case 'image':
      return 'M2 3h12v10H2z M2 10l4-3 3 2 2-2 3 3'
    case 'group':
      return 'M2 5h4l1 1h7v6H2z'
    case 'line':
      return 'M2 13L14 3'
    case 'instance':
      return 'M3 3h10v10H3z M6 6h4v4H6z'
    default:
      return 'M2 3h12v10H2z'
  }
}

function toggleCollapse(id: string) {
  const next = new Set(collapsed.value)
  if (next.has(id)) next.delete(id)
  else next.add(id)
  collapsed.value = next
}

function onSelect(event: MouseEvent, id: string) {
  if (event.shiftKey) props.store.toggleSelect(id)
  else props.store.select([id])
}

function startRename(layer: MaterializedLayer) {
  renaming.value = layer.id
  void nextTick(() => {
    const input = renameInput.value?.[0]
    input?.focus()
    input?.select()
  })
}

function commitRename(id: string, value: string) {
  const trimmed = value.trim()
  const layer = doc.value.layers.get(id)
  if (layer && trimmed && trimmed !== layer.name) {
    props.store.patchLayer(id, 'name', trimmed)
  }
  renaming.value = null
}

function onDragStart(event: DragEvent, id: string) {
  dragging.value = id
  event.dataTransfer?.setData('text/plain', id)
  if (event.dataTransfer) event.dataTransfer.effectAllowed = 'move'
}

function onDragOver(event: DragEvent, row: Row) {
  if (!dragging.value || dragging.value === row.layer.id) return
  const box = (event.currentTarget as HTMLElement).getBoundingClientRect()
  const ratio = (event.clientY - box.top) / box.height
  if (row.layer.kind === 'group' && ratio > 0.3 && ratio < 0.7) {
    dropTarget.value = { parent: row.layer.id, beforeId: null, afterId: null }
    return
  }
  if (ratio < 0.5) {
    const siblings = doc.value.children.get(row.layer.parent) ?? []
    const index = siblings.indexOf(row.layer.id)
    dropTarget.value = {
      parent: row.layer.parent,
      beforeId: row.layer.id,
      afterId: index > 0 ? siblings[index - 1] : null,
    }
  } else {
    const siblings = doc.value.children.get(row.layer.parent) ?? []
    const index = siblings.indexOf(row.layer.id)
    dropTarget.value = {
      parent: row.layer.parent,
      beforeId: index >= 0 && index < siblings.length - 1 ? siblings[index + 1] : null,
      afterId: row.layer.id,
    }
  }
}

function onDropRow(event: DragEvent, row: Row) {
  event.stopPropagation()
  const source = dragging.value
  const target = dropTarget.value
  resetDrag()
  if (!source || !target) return
  if (row.layer.kind === 'group' && target.parent === row.layer.id) {
    props.store.reorderLayer(source, row.layer.id, null)
    return
  }
  props.store.reorderLayer(source, target.parent, target.beforeId)
}

function onDropRoot() {
  resetDrag()
}

function resetDrag() {
  dragging.value = null
  dropTarget.value = null
}
</script>

<style scoped>
.tree {
  display: flex;
  flex-direction: column;
  min-height: 0;
  width: 240px;
  background: var(--bg-surface);
  border-right: 1px solid var(--border);
}

.tree__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: var(--sp-2) var(--sp-3) var(--sp-2);
}

.tree__title {
  font-size: 11px;
  font-weight: 600;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  color: var(--text-dim);
}

.tree__count {
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}

.tree__filter {
  padding: 0 var(--sp-2) var(--sp-2);
}

.tree__search {
  width: 100%;
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  background: var(--bg);
  color: var(--text);
  font-size: 11px;
  padding: 4px 7px;
  outline: none;
}

.tree__search:focus {
  border-color: var(--accent);
}

.tree__body {
  flex: 1;
  overflow-y: auto;
  padding: 2px 4px 12px;
}

.row {
  display: flex;
  align-items: center;
  gap: 3px;
  height: 24px;
  padding-right: var(--sp-1);
  border-radius: var(--radius-sm);
  cursor: default;
  position: relative;
  user-select: none;
}

.row:hover,
.row--hovered {
  background: var(--bg-elevated);
}

.row--selected {
  background: color-mix(in srgb, var(--accent) 18%, transparent);
}

.row--hidden .row__name {
  color: var(--text-dim);
  text-decoration: line-through;
}

.row--drop-before::before,
.row--drop-after::after {
  content: '';
  position: absolute;
  left: 4px;
  right: 4px;
  height: 2px;
  background: var(--accent);
  border-radius: var(--radius-full);
}

.row--drop-before::before {
  top: -1px;
}

.row--drop-after::after {
  bottom: -1px;
}

.row__chevron {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 12px;
  height: 12px;
  border: none;
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
  padding: 0;
  flex-shrink: 0;
}

.row__chevron svg {
  transition: transform var(--dur-fast) var(--ease-standard);
}

.row__chevron--empty {
  width: 12px;
}

.row__kind {
  display: flex;
  color: var(--text-dim);
  flex-shrink: 0;
}

.row__kind[data-kind='text'] {
  color: var(--accent);
}

.row__name {
  flex: 1;
  font-size: 11px;
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.row__rename {
  flex: 1;
  min-width: 0;
  border: 1px solid var(--accent);
  border-radius: var(--radius-sm);
  background: var(--bg);
  color: var(--text);
  font-size: 11px;
  padding: 1px 4px;
  outline: none;
}

.row__actions {
  display: flex;
  gap: 1px;
  opacity: 0;
}

.row:hover .row__actions,
.row--selected .row__actions {
  opacity: 1;
}

.row__icon {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 18px;
  height: 18px;
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
}

.row__icon:hover {
  background: var(--bg);
  color: var(--text);
}

.row__icon--on {
  color: var(--warn);
}

.tree__empty {
  margin: var(--sp-4) var(--sp-2);
  font-size: 11px;
  color: var(--text-dim);
  text-align: center;
}
</style>
