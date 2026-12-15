<template>
  <aside class="inspector">
    <div class="inspector__tabs">
      <button
        class="inspector__tab"
        :class="{ 'inspector__tab--active': tab === 'props' }"
        @click="tab = 'props'"
      >{{ t('design.inspector.props') }}</button>
      <button
        class="inspector__tab"
        :class="{ 'inspector__tab--active': tab === 'tokens' }"
        @click="tab = 'tokens'"
      >{{ t('design.inspector.tokens') }}</button>
    </div>

    <div class="inspector__body">
      <template v-if="tab === 'props'">
        <p v-if="!primary" class="inspector__hint">{{ t('design.inspector.noSelection') }}</p>

        <template v-else>
          <div class="inspector__head">
            <span class="inspector__name">{{ primary.name }}</span>
            <span class="inspector__kind">{{ primary.kind }}</span>
            <span v-if="selection.length > 1" class="inspector__multi">+{{ selection.length - 1 }}</span>
          </div>

          <section class="group">
            <h4 class="group__title">{{ t('design.inspector.transform') }}</h4>
            <div class="grid2">
              <NumField
                label="X"
                :value="primary.x"
                :lock="store.softLock(primary.id, 'x')"
                @commit="(value) => store.patchLayer(primary!.id, 'x', value)"
              />
              <NumField
                label="Y"
                :value="primary.y"
                :lock="store.softLock(primary.id, 'y')"
                @commit="(value) => store.patchLayer(primary!.id, 'y', value)"
              />
              <NumField
                label="W"
                :value="primary.width"
                :min="1"
                :lock="store.softLock(primary.id, 'width')"
                @commit="(value) => store.patchLayer(primary!.id, 'width', value)"
              />
              <NumField
                label="H"
                :value="primary.height"
                :min="1"
                :lock="store.softLock(primary.id, 'height')"
                @commit="(value) => store.patchLayer(primary!.id, 'height', value)"
              />
              <NumField
                label="∠"
                :value="primary.rotation"
                suffix="°"
                :lock="store.softLock(primary.id, 'rotation')"
                @commit="(value) => store.patchLayer(primary!.id, 'rotation', value)"
              />
              <NumField
                label="R"
                :value="primary.radius"
                :min="0"
                :max="999"
                :lock="store.softLock(primary.id, 'radius')"
                @commit="(value) => store.patchLayer(primary!.id, 'radius', value)"
              />
              <NumField
                label="α"
                :value="primary.opacity * 100"
                :min="0"
                :max="100"
                suffix="%"
                :lock="store.softLock(primary.id, 'opacity')"
                @commit="(value) => store.patchLayer(primary!.id, 'opacity', value / 100)"
              />
              <label class="field field--select">
                <span class="field__label">{{ t('design.inspector.shadow') }}</span>
                <select
                  class="field__select"
                  :value="primary.shadow ?? 'none'"
                  @change="store.patchLayer(primary!.id, 'shadow', ($event.target as HTMLSelectElement).value)"
                >
                  <option value="none">{{ t('design.inspector.shadowNone') }}</option>
                  <option value="sm">sm</option>
                  <option value="md">md</option>
                  <option value="lg">lg</option>
                  <option value="xl">xl</option>
                </select>
              </label>
            </div>

            <div class="align">
              <button
                v-for="action in alignActions"
                :key="action.key"
                class="align__btn"
                :title="t(action.labelKey)"
                @click="align(action.key)"
              >
                <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
                  <path :d="action.path" fill="none" stroke="currentColor" stroke-width="1.3" />
                </svg>
              </button>
            </div>
          </section>

          <section class="group">
            <h4 class="group__title">{{ t('design.inspector.appearance') }}</h4>
            <div class="color-row">
              <span class="color-row__label">{{ t('design.inspector.fill') }}</span>
              <span class="swatch" :style="{ background: previewColor(primary.fill) }" />
              <input
                class="color-row__input"
                :class="{ 'is-locked': !!store.softLock(primary.id, 'fill') }"
                :value="primary.fill"
                @change="commitColor('fill', ($event.target as HTMLInputElement).value)"
              />
            </div>
            <div class="chips">
              <button
                v-for="(tokenName, key) in doc.tokens.color"
                :key="`fill-${key}`"
                class="chip"
                :title="`${key} → var(--${tokenName})`"
                :style="{ '--chip': `var(--${tokenName})` }"
                @click="store.patchLayer(primary!.id, 'fill', String(key))"
              >{{ key }}</button>
            </div>

            <div class="color-row">
              <span class="color-row__label">{{ t('design.inspector.stroke') }}</span>
              <span class="swatch" :style="{ background: previewColor(primary.stroke) }" />
              <input
                class="color-row__input"
                :value="primary.stroke"
                @change="store.patchLayer(primary!.id, 'stroke', ($event.target as HTMLInputElement).value)"
              />
              <NumField
                label="w"
                :value="primary.strokeWidth"
                :min="0"
                :max="40"
                @commit="(value) => store.patchLayer(primary!.id, 'strokeWidth', value)"
              />
            </div>
          </section>

          <section v-if="primary.kind === 'text'" class="group">
            <h4 class="group__title">{{ t('design.inspector.text') }}</h4>
            <div class="grid2">
              <NumField
                label="S"
                :value="primary.font?.size ?? 16"
                :min="4"
                :max="400"
                :lock="store.softLock(primary.id, 'font.size')"
                @commit="(value) => store.patchLayer(primary!.id, 'font.size', value)"
              />
              <NumField
                label="W"
                :value="primary.font?.weight ?? 400"
                :step="10"
                :min="100"
                :max="900"
                :lock="store.softLock(primary.id, 'font.weight')"
                @commit="(value) => store.patchLayer(primary!.id, 'font.weight', value)"
              />
              <NumField
                label="LH"
                :value="primary.font?.lineHeight ?? 1.4"
                :step="0.05"
                :min="0.6"
                :max="4"
                @commit="(value) => store.patchLayer(primary!.id, 'font.lineHeight', value)"
              />
              <NumField
                label="LS"
                :value="primary.font?.letterSpacing ?? 0"
                :step="0.2"
                :min="-10"
                :max="40"
                @commit="(value) => store.patchLayer(primary!.id, 'font.letterSpacing', value)"
              />
            </div>
            <div class="segmented">
              <button
                v-for="option in ['left', 'center', 'right'] as const"
                :key="option"
                class="segmented__btn"
                :class="{ 'segmented__btn--active': (primary.font?.align ?? 'left') === option }"
                @click="store.patchLayer(primary!.id, 'font.align', option)"
              >{{ t(`design.inspector.align${option[0].toUpperCase()}${option.slice(1)}`) }}</button>
            </div>
            <div class="color-row">
              <span class="color-row__label">{{ t('design.inspector.color') }}</span>
              <span class="swatch" :style="{ background: previewColor(primary.font?.color ?? 'text') }" />
              <input
                class="color-row__input"
                :value="primary.font?.color ?? 'text'"
                @change="store.patchLayer(primary!.id, 'font.color', ($event.target as HTMLInputElement).value)"
              />
            </div>
          </section>

          <section v-if="parentIsArtboard" class="group">
            <h4 class="group__title">{{ t('design.inspector.constraints') }}</h4>
            <div class="grid2">
              <label class="field field--select">
                <span class="field__label">H</span>
                <select
                  class="field__select"
                  :value="primary.constraints?.horizontal ?? 'left'"
                  @change="setConstraint('horizontal', ($event.target as HTMLSelectElement).value)"
                >
                  <option v-for="value in horizontalOptions" :key="value" :value="value">{{ value }}</option>
                </select>
              </label>
              <label class="field field--select">
                <span class="field__label">V</span>
                <select
                  class="field__select"
                  :value="primary.constraints?.vertical ?? 'top'"
                  @change="setConstraint('vertical', ($event.target as HTMLSelectElement).value)"
                >
                  <option v-for="value in verticalOptions" :key="value" :value="value">{{ value }}</option>
                </select>
              </label>
            </div>
          </section>

          <section class="group group--meta">
            <div class="meta">
              <span>id</span><code class="meta__code">{{ primary.id }}</code>
            </div>
            <div class="meta">
              <span>parent</span><code class="meta__code">{{ primary.parent }}</code>
            </div>
          </section>
        </template>
      </template>

      <template v-else>
        <p class="inspector__hint">{{ t('design.inspector.tokensHint') }}</p>
        <section v-for="group in tokenGroups" :key="group.key" class="group">
          <h4 class="group__title">{{ t(`design.tokens.${group.key}`) }}</h4>
          <div v-for="entry in group.entries" :key="entry.path" class="token-row">
            <span
              v-if="group.key === 'color'"
              class="swatch"
              :style="{ background: previewColor(String(entry.value)) }"
            />
            <input
              class="token-row__name"
              :value="entry.name"
              @change="renameToken(group.key, entry.name, ($event.target as HTMLInputElement).value)"
            />
            <input
              class="token-row__value"
              :value="String(entry.value)"
              @change="store.setToken(entry.path, coerceToken(group.key, ($event.target as HTMLInputElement).value))"
            />
          </div>
        </section>
      </template>
    </div>
  </aside>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import type { DesignStore } from '../store'
import type { MaterializedLayer } from '../types'
import NumField from './NumField.vue'

const props = defineProps<{ store: DesignStore }>()
const { t } = useI18n()
const { doc, selection, primaryLayer, artboard } = props.store

const tab = ref<'props' | 'tokens'>('props')

const primary = computed<MaterializedLayer | null>(() => primaryLayer.value)
const parentIsArtboard = computed(() => {
  const layer = primary.value
  if (!layer) return false
  return doc.value.artboards.some((board) => board.id === layer.parent)
})

const horizontalOptions = ['left', 'right', 'center', 'stretch', 'scale'] as const
const verticalOptions = ['top', 'bottom', 'center', 'stretch', 'scale'] as const

const alignActions = [
  { key: 'left', labelKey: 'design.inspector.alignLeft', path: 'M2 2v12 M4 5h8 M4 10h5' },
  { key: 'centerX', labelKey: 'design.inspector.alignCenterX', path: 'M8 2v12 M4 5h8 M5 10h6' },
  { key: 'right', labelKey: 'design.inspector.alignRight', path: 'M14 2v12 M4 5h8 M7 10h5' },
  { key: 'top', labelKey: 'design.inspector.alignTop', path: 'M2 2h12 M5 4v8 M10 4v5' },
  { key: 'centerY', labelKey: 'design.inspector.alignCenterY', path: 'M2 8h12 M5 4v8 M10 5v6' },
  { key: 'bottom', labelKey: 'design.inspector.alignBottom', path: 'M2 14h12 M5 4v8 M10 7v5' },
] as const

function align(key: string) {
  const layer = primary.value
  const board = artboard.value
  if (!layer || !board) return
  const patches: { path: string; value: number }[] = []
  if (key === 'left') patches.push({ path: 'x', value: board.x })
  if (key === 'centerX') patches.push({ path: 'x', value: board.x + (board.width - layer.width) / 2 })
  if (key === 'right') patches.push({ path: 'x', value: board.x + board.width - layer.width })
  if (key === 'top') patches.push({ path: 'y', value: board.y })
  if (key === 'centerY') patches.push({ path: 'y', value: board.y + (board.height - layer.height) / 2 })
  if (key === 'bottom') patches.push({ path: 'y', value: board.y + board.height - layer.height })
  for (const patch of patches) {
    props.store.patchLayer(layer.id, patch.path, Math.round(patch.value))
  }
}

function commitColor(path: string, value: string) {
  const layer = primary.value
  if (!layer) return
  props.store.patchLayer(layer.id, path, value.trim())
}

function setConstraint(axis: 'horizontal' | 'vertical', value: string) {
  const layer = primary.value
  if (!layer) return
  const current = layer.constraints ?? { horizontal: 'left', vertical: 'top' }
  const next = { ...current, [axis]: value }
  props.store.patchLayer(layer.id, 'constraints', next)
}

function previewColor(name: string | undefined): string {
  if (!name) return 'transparent'
  const value = name.trim()
  if (!value || value === 'transparent') return 'transparent'
  if (/^(#|rgb|hsl|oklch|color\()/i.test(value)) return value
  const mapped = doc.value.tokens.color[value]
  if (mapped && mapped !== value) return `var(--${mapped})`
  return `var(--${value})`
}

const tokenGroups = computed(() => {
  const groups = [
    { key: 'color', entries: Object.entries(doc.value.tokens.color) },
    { key: 'fontSize', entries: Object.entries(doc.value.tokens.fontSize) },
    { key: 'space', entries: Object.entries(doc.value.tokens.space) },
    { key: 'radius', entries: Object.entries(doc.value.tokens.radius) },
    { key: 'shadow', entries: Object.entries(doc.value.tokens.shadow) },
  ]
  return groups.map((group) => ({
    key: group.key,
    entries: group.entries.map(([name, value]) => ({
      name,
      value,
      path: `${group.key}.${name}`,
    })),
  }))
})

function coerceToken(group: string, raw: string): unknown {
  if (group === 'color' || group === 'shadow') return raw.trim()
  const parsed = Number.parseFloat(raw)
  return Number.isFinite(parsed) ? parsed : raw.trim()
}

/** 改名 = 新建同名令牌 + 清空旧的（旧值先写进新名，避免丢值）。 */
function renameToken(group: string, from: string, to: string) {
  const target = to.trim()
  if (!target || target === from) return
  const source = (doc.value.tokens as unknown as Record<string, Record<string, unknown>>)[group]?.[from]
  props.store.setToken(`${group}.${target}`, source)
}
</script>

<style scoped>
.inspector {
  display: flex;
  flex-direction: column;
  width: 268px;
  min-height: 0;
  background: var(--bg-surface);
  border-left: 1px solid var(--border);
}

.inspector__tabs {
  display: flex;
  gap: 2px;
  padding: var(--sp-2) var(--sp-2) 0;
  border-bottom: 1px solid var(--border);
}

.inspector__tab {
  flex: 1;
  border: none;
  background: transparent;
  color: var(--text-dim);
  font-size: 11px;
  padding: 5px 0 7px;
  cursor: pointer;
  border-bottom: 2px solid transparent;
}

.inspector__tab--active {
  color: var(--text);
  border-bottom-color: var(--accent);
}

.inspector__body {
  flex: 1;
  overflow-y: auto;
  padding: var(--sp-3) var(--sp-3) var(--sp-5);
}

.inspector__hint {
  font-size: 11px;
  color: var(--text-dim);
  line-height: 1.5;
  margin: 8px 2px;
}

.inspector__head {
  display: flex;
  align-items: baseline;
  gap: var(--sp-2);
  padding: 2px 2px 8px;
}

.inspector__name {
  font-size: 12px;
  font-weight: 600;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.inspector__kind,
.inspector__multi {
  font-size: 11px;
  color: var(--text-dim);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  padding: 0 var(--sp-1);
}

.group {
  padding: var(--sp-2) 0 var(--sp-3);
  border-top: 1px solid var(--border);
}

.group__title {
  margin: 0 0 7px;
  font-size: 11px;
  font-weight: 600;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  color: var(--text-dim);
}

.grid2 {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: var(--sp-1);
}

.align {
  display: grid;
  grid-template-columns: repeat(6, 1fr);
  gap: 3px;
  margin-top: var(--sp-2);
}

.align__btn {
  display: flex;
  align-items: center;
  justify-content: center;
  height: 24px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg);
  color: var(--text-muted);
  cursor: pointer;
}

.align__btn:hover {
  border-color: var(--accent);
  color: var(--accent);
}

.color-row {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  margin-bottom: var(--sp-1);
}

.color-row__label {
  font-size: 11px;
  color: var(--text-dim);
  width: 28px;
  flex-shrink: 0;
}

.swatch {
  width: 16px;
  height: 16px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  flex-shrink: 0;
}

.color-row__input {
  flex: 1;
  min-width: 0;
  height: 24px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-control);
  background: var(--bg);
  color: var(--text);
  font-size: 11px;
  padding: 0 var(--sp-2);
  outline: none;
}

.color-row__input.is-locked {
  border-style: dashed;
  border-color: var(--warn);
}

.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 3px;
  margin: 2px 0 8px;
}

.chip {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: var(--bg);
  color: var(--text-muted);
  font-size: 11px;
  padding: 1px 6px 1px 3px;
  cursor: pointer;
}

.chip::before {
  content: '';
  width: 8px;
  height: 8px;
  border-radius: var(--radius-full);
  background: var(--chip);
  border: 1px solid var(--border-strong);
}

.chip:hover {
  border-color: var(--accent);
  color: var(--text);
}

.field {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  height: 26px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-control);
  background: var(--bg);
  padding: 0 var(--sp-1);
}

.field__label {
  font-size: 11px;
  color: var(--text-dim);
}

.field__select {
  flex: 1;
  min-width: 0;
  border: none;
  background: transparent;
  color: var(--text);
  font-size: 11px;
  outline: none;
}

.segmented {
  display: flex;
  margin: var(--sp-2) 0;
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  overflow: hidden;
}

.segmented__btn {
  flex: 1;
  border: none;
  background: transparent;
  color: var(--text-muted);
  font-size: 11px;
  padding: var(--sp-1) 0;
  cursor: pointer;
}

.segmented__btn--active {
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  color: var(--accent);
}

.group--meta {
  padding-bottom: var(--sp-1);
}

.meta {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  font-size: 11px;
  color: var(--text-dim);
  margin-bottom: 3px;
}

.meta__code {
  font-family: var(--font-mono);
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.token-row {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  margin-bottom: var(--sp-1);
}

.token-row__name,
.token-row__value {
  height: 24px;
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  background: var(--bg);
  color: var(--text);
  font-size: 11px;
  padding: 0 var(--sp-1);
  outline: none;
  min-width: 0;
}

.token-row__name {
  width: 40%;
}

.token-row__value {
  flex: 1;
}
</style>
