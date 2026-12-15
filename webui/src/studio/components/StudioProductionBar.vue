<script setup lang="ts">
/**
 * Production bar（工单 B·5）：把原来互相打架的「拼接 dock」与「Copilot 浮条」收成一条底部控制条。
 *
 * 纯展示组件：所有 handler（顺序预览 / 导出清单 / 导出 MP4 / 排序 / 取舍）仍留在 StudioCanvas，
 * 这里只负责布局与外观，不碰 store、不碰 RPC。
 */
import { useI18n } from 'vue-i18n'

// 行数据由 StudioCanvas 用现有装配链组装（这里不碰 store、不碰 RPC）。
interface ProductionRow {
  shotId: string
  shotIndex: number
  title: string
  assetId: string
  assetName: string
  durationSec: number
  included: boolean
  thumb: string
}

defineProps<{
  rows: ProductionRow[]
  includedCount: number
  total: number
  durationSec: number
  assembling: boolean
  open: boolean
}>()

defineEmits<{
  toggle: []
  preview: []
  manifest: []
  render: []
  move: [shotId: string, delta: number]
  include: [shotId: string]
  openAsset: [assetId: string]
}>()

const { t } = useI18n()
</script>

<template>
  <section class="pbar" :class="{ 'is-open': open }" data-testid="studio-production-bar">
    <header class="pbar__rail">
      <button type="button" class="pbar__state" data-testid="studio-assembly-toggle" @click="$emit('toggle')">
        <span class="pbar__eyebrow">{{ t('studio.canvas.assembly') }}</span>
        <span class="pbar__meta">
          {{ t('studio.canvas.assemblyMeta', {
            included: includedCount,
            total,
            seconds: durationSec,
          }) }}
        </span>
        <svg
          class="pbar__chevron"
          :class="{ 'is-open': open }"
          viewBox="0 0 16 16"
          width="13"
          height="13"
          aria-hidden="true"
        >
          <path
            d="M4 10l4-4 4 4"
            fill="none"
            stroke="currentColor"
            stroke-width="1.5"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
      </button>

      <div class="pbar__actions">
        <button
          type="button"
          class="pbar__btn"
          :disabled="!includedCount"
          data-testid="studio-assembly-preview"
          @click="$emit('preview')"
        >
          {{ t('studio.canvas.assemblyPreview') }}
        </button>
        <button
          type="button"
          class="pbar__btn"
          :disabled="!includedCount"
          data-testid="studio-assembly-manifest"
          @click="$emit('manifest')"
        >
          {{ t('studio.canvas.assemblyExport') }}
        </button>
        <button
          type="button"
          class="pbar__btn pbar__btn--primary"
          :disabled="!includedCount || assembling"
          data-testid="studio-assembly-render"
          @click="$emit('render')"
        >
          {{ assembling ? t('studio.canvas.assemblyRendering') : t('studio.canvas.assemblyRender') }}
        </button>
      </div>
    </header>

    <div v-if="open" class="pbar__strip">
      <div
        v-for="(row, index) in rows"
        :key="row.shotId"
        class="clip"
        :class="{ 'is-off': !row.included }"
      >
        <button type="button" class="clip__thumb" :title="row.assetName" @click="$emit('openAsset', row.assetId)">
          <img v-if="row.thumb" :src="row.thumb" :alt="row.title" loading="lazy" decoding="async" />
          <span v-else class="clip__grain" aria-hidden="true" />
          <span class="clip__id">S{{ row.shotIndex }}</span>
        </button>
        <div class="clip__body">
          <span class="clip__name">{{ row.title || row.assetName }}</span>
          <span class="clip__time">{{ index + 1 }} · {{ row.durationSec }}s</span>
        </div>
        <div class="clip__ops">
          <button type="button" class="clip__op" :title="t('studio.canvas.moveUp')" @click="$emit('move', row.shotId, -1)">↑</button>
          <button type="button" class="clip__op" :title="t('studio.canvas.moveDown')" @click="$emit('move', row.shotId, 1)">↓</button>
          <button
            type="button"
            class="clip__op clip__op--wide"
            :title="row.included ? t('studio.canvas.exclude') : t('studio.canvas.include')"
            @click="$emit('include', row.shotId)"
          >
            {{ row.included ? t('studio.canvas.exclude') : t('studio.canvas.include') }}
          </button>
        </div>
      </div>
      <p v-if="!rows.length" class="pbar__empty">{{ t('studio.canvas.assemblyEmpty') }}</p>
    </div>
  </section>
</template>

<style scoped>
.pbar {
  display: flex;
  flex-direction: column;
  flex: 0 0 auto;
  gap: 0;
  border-top: 1px solid var(--border);
  background: var(--bg-elevated);
}
/* rail 定高 44（border-box）、不换行：StudioView 的底部浮层 clearance 以
   「1 边框 + 44 rail（收起）/ +92 片段清单（展开）」为算式真源，改这里必须同步那边。 */
.pbar__rail {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: nowrap;
  gap: var(--sp-3);
  height: 44px;
  padding: 0 var(--sp-3);
}
.pbar__state {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: 0 1 auto;
  min-width: 0;
  padding: 0;
  border: 0;
  background: none;
  color: var(--text);
  font: inherit;
  cursor: pointer;
  text-align: left;
}
.pbar__eyebrow {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: var(--eyebrow-track);
  text-transform: uppercase;
  white-space: nowrap;
}
/* 唯一一处拼接读数（时长用等宽数字，对齐工业台口径）。窄屏可截断，右侧三键不挤掉。 */
.pbar__meta {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.pbar__state:hover .pbar__meta {
  color: var(--accent);
}
.pbar__chevron {
  flex: 0 0 auto;
  color: var(--text-muted);
  transition: transform var(--dur-fast) var(--ease-standard);
}
.pbar__chevron.is-open {
  transform: rotate(180deg);
}
.pbar__actions {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: 0 0 auto;
}
.pbar__btn {
  padding: 5px 10px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-control);
  background: var(--bg-surface);
  color: var(--text);
  font-size: var(--fs-xs);
  font-weight: 500;
  line-height: 1.3;
  white-space: nowrap;
  cursor: pointer;
  transition: border-color var(--dur-fast) var(--ease-standard),
    background var(--dur-fast) var(--ease-standard);
}
.pbar__btn:hover:not(:disabled) {
  border-color: color-mix(in srgb, var(--accent) 60%, var(--border-strong));
  background: color-mix(in srgb, var(--accent) 12%, var(--bg-surface));
}
.pbar__btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
.pbar__btn--primary {
  border-color: transparent;
  background: var(--accent);
  color: var(--accent-foreground);
  font-weight: 600;
}
.pbar__btn--primary:hover:not(:disabled) {
  background: var(--accent);
  opacity: 0.9;
}
/* 展开档定高 92（border-box，含 1px 虚线分隔与内边距）：横向胶片清单居中排布。 */
.pbar__strip {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: 0 0 auto;
  height: 92px;
  overflow: auto;
  padding: var(--sp-2) var(--sp-3);
  border-top: 1px dashed var(--hairline);
}
.clip {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: 0 0 auto;
  max-width: 320px;
  padding: var(--sp-1) var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
}
.clip.is-off {
  opacity: 0.45;
}
.clip__thumb {
  position: relative;
  display: block;
  flex: 0 0 auto;
  width: 74px;
  aspect-ratio: 16 / 9;
  padding: 0;
  overflow: hidden;
  border: 1px solid var(--hairline);
  border-radius: var(--radius-xs);
  background: color-mix(in srgb, var(--text) 8%, var(--bg-elevated));
  cursor: pointer;
}
.clip__thumb img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}
.clip__grain {
  position: absolute;
  inset: 0;
  background: repeating-linear-gradient(
    90deg,
    color-mix(in srgb, var(--text) 18%, transparent) 0 5px,
    transparent 5px 13px
  );
}
.clip__id {
  position: absolute;
  left: 3px;
  bottom: 2px;
  padding: 0 3px;
  border-radius: var(--radius-xs);
  background: color-mix(in srgb, var(--bg) 70%, transparent);
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}
.clip__body {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  flex: 1;
}
.clip__name {
  overflow: hidden;
  color: var(--text);
  font-size: var(--fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.clip__time {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}
.clip__ops {
  display: flex;
  align-items: center;
  gap: 3px;
  flex: 0 0 auto;
}
.clip__op {
  min-width: 24px;
  padding: 3px 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-xs);
  background: var(--bg-elevated);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  line-height: 1.2;
  cursor: pointer;
  white-space: nowrap;
  transition: color var(--dur-fast) var(--ease-standard),
    border-color var(--dur-fast) var(--ease-standard);
}
.clip__op:hover {
  color: var(--text);
  border-color: var(--border-strong);
}
.pbar__empty {
  margin: 0;
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
</style>
