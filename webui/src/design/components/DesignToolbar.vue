<template>
  <div class="rail">
    <div class="rail__group">
      <button
        v-for="item in tools"
        :key="item.value"
        class="rail__btn"
        :class="{ 'rail__btn--active': tool === item.value }"
        :title="`${t(item.labelKey)} · ${item.hint}`"
        :aria-label="t(item.labelKey)"
        @click="tool = item.value"
      >
        <svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true">
          <path :d="item.path" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" />
        </svg>
      </button>
    </div>

    <div class="rail__divider" />

    <div class="rail__group">
      <button
        class="rail__btn"
        :class="{ 'rail__btn--active': showGrid }"
        :title="t('design.canvas.grid')"
        :aria-label="t('design.canvas.grid')"
        @click="showGrid = !showGrid"
      >
        <svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true">
          <path d="M3 3h14v14H3z M3 8h14 M3 13h14 M8 3v14 M13 3v14" fill="none" stroke="currentColor" stroke-width="0.9" />
        </svg>
      </button>
      <button
        class="rail__btn"
        :class="{ 'rail__btn--active': snapEnabled }"
        :title="t('design.canvas.snap')"
        :aria-label="t('design.canvas.snap')"
        @click="snapEnabled = !snapEnabled"
      >
        <svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true">
          <path d="M10 2v16 M2 10h16" fill="none" stroke="currentColor" stroke-width="1" stroke-dasharray="2 2" />
          <circle cx="10" cy="10" r="2.4" fill="none" stroke="currentColor" stroke-width="1.4" />
        </svg>
      </button>
      <button
        class="rail__btn"
        :class="{ 'rail__btn--active': snapToPixel }"
        :title="t('design.canvas.pixel')"
        :aria-label="t('design.canvas.pixel')"
        @click="snapToPixel = !snapToPixel"
      >
        <svg viewBox="0 0 20 20" width="18" height="18" aria-hidden="true">
          <path d="M4 4h4v4H4z M12 4h4v4h-4z M4 12h4v4H4z M12 12h4v4h-4z" fill="none" stroke="currentColor" stroke-width="1" />
        </svg>
      </button>
    </div>

    <div class="rail__spacer" />

    <div class="rail__zoom">
      <button class="rail__btn rail__btn--tiny" :title="t('design.zoom.out')" @click="emit('zoom-out')">
        <svg viewBox="0 0 20 20" width="14" height="14"><path d="M4 10h12" stroke="currentColor" stroke-width="1.6" /></svg>
      </button>
      <button class="rail__zoom-value" :title="t('design.zoom.fit')" @click="emit('fit')">
        {{ Math.round(viewport.scale * 100) }}%
      </button>
      <button class="rail__btn rail__btn--tiny" :title="t('design.zoom.in')" @click="emit('zoom-in')">
        <svg viewBox="0 0 20 20" width="14" height="14"><path d="M4 10h12 M10 4v12" stroke="currentColor" stroke-width="1.6" /></svg>
      </button>
    </div>
  </div>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'

import type { DesignStore, Tool } from '../store'

const props = defineProps<{ store: DesignStore }>()
const emit = defineEmits<{ (event: 'zoom-in' | 'zoom-out' | 'fit'): void }>()

const { t } = useI18n()
const { tool, showGrid, snapEnabled, snapToPixel, viewport } = props.store

const tools: { value: Tool; labelKey: string; hint: string; path: string }[] = [
  { value: 'select', labelKey: 'design.tools.select', hint: 'V', path: 'M4 3l10 6.4-4.4.9-1.6 4.5z' },
  { value: 'hand', labelKey: 'design.tools.hand', hint: 'H', path: 'M7 4v7 M10 4v7 M13 6v5 M16 8v4a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5v-2a2 2 0 0 1 4 0' },
  { value: 'frame', labelKey: 'design.tools.frame', hint: 'F', path: 'M6 2v16 M14 2v16 M2 6h16 M2 14h16' },
  { value: 'rect', labelKey: 'design.tools.rect', hint: 'R', path: 'M3 4h14v12H3z' },
  { value: 'ellipse', labelKey: 'design.tools.ellipse', hint: 'O', path: 'M10 4a6 6 0 1 0 0 12 6 6 0 0 0 0-12z' },
  { value: 'text', labelKey: 'design.tools.text', hint: 'T', path: 'M4 4h12 M10 4v12 M7.5 16h5' },
]
</script>

<style scoped>
.rail {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: var(--sp-1);
  width: 44px;
  padding: var(--sp-2) 0;
  background: var(--bg-surface);
  border-right: 1px solid var(--border);
  flex-shrink: 0;
}

.rail__group {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.rail__divider {
  width: 20px;
  height: 1px;
  background: var(--border);
  margin: var(--sp-1) 0;
}

.rail__btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border: 1px solid transparent;
  border-radius: var(--radius-control);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  transition: background var(--dur-fast) var(--ease-standard), color var(--dur-fast) var(--ease-standard);
}

.rail__btn:hover {
  background: var(--bg-elevated);
  color: var(--text);
}

.rail__btn--active {
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  border-color: color-mix(in srgb, var(--accent) 45%, transparent);
  color: var(--accent);
}

.rail__btn--tiny {
  width: 24px;
  height: 24px;
}

.rail__spacer {
  flex: 1;
}

.rail__zoom {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  padding-top: var(--sp-1);
  border-top: 1px solid var(--border);
  width: 100%;
}

.rail__zoom-value {
  border: none;
  background: transparent;
  color: var(--text-dim);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
  cursor: pointer;
  padding: 1px 0;
}

.rail__zoom-value:hover {
  color: var(--text);
}
</style>
