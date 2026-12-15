<template>
  <div class="assets">
    <div class="assets__head">
      <span class="assets__title">{{ t('design.assets.title') }}</span>
      <button class="assets__toggle" @click="collapsed = !collapsed">
        {{ collapsed ? '▸' : '▾' }}
      </button>
    </div>

    <div v-if="!collapsed" class="assets__body">
      <div class="assets__search">
        <input
          v-model="query"
          class="assets__input"
          :placeholder="t('design.assets.placeholder')"
          @keydown.enter="runSearch"
        />
        <button class="assets__go" :disabled="busy || !query.trim()" @click="runSearch">
          {{ busy ? '…' : t('design.assets.search') }}
        </button>
      </div>

      <p v-if="error" class="assets__error">{{ error }}</p>
      <p v-else-if="searched && hits.length === 0" class="assets__empty">{{ t('design.assets.empty') }}</p>

      <ul class="assets__list">
        <li v-for="hit in hits" :key="hit.id" class="hit">
          <div class="hit__main">
            <span class="hit__type" :data-type="hit.type">{{ hit.type }}</span>
            <span class="hit__title" :title="hit.title">{{ hit.title }}</span>
          </div>
          <p class="hit__snippet">{{ hit.snippet }}</p>
          <div class="hit__actions">
            <button class="hit__place" @click="place(hit)">{{ t('design.assets.place') }}</button>
            <span class="hit__took">{{ Math.round(hit.score * 100) / 100 }}</span>
          </div>
        </li>
      </ul>

      <p v-if="lastPlaced" class="assets__placed">
        {{ t('design.assets.placed', { name: lastPlaced }) }}
      </p>
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'

import { searchContent, type ContentHit } from '@/api/contentSearch'

import type { DesignStore } from '../store'

const props = defineProps<{ store: DesignStore }>()
const { t } = useI18n()
const { artboard } = props.store

const collapsed = ref(false)
const query = ref('')
const busy = ref(false)
const searched = ref(false)
const error = ref('')
const hits = ref<ContentHit[]>([])
const lastPlaced = ref('')
let cascade = 0

async function runSearch() {
  const keyword = query.value.trim()
  if (!keyword) return
  busy.value = true
  error.value = ''
  try {
    const result = await searchContent({ q: keyword, limit: 12 })
    hits.value = result.items
    searched.value = true
  } catch (cause) {
    error.value = cause instanceof Error ? cause.message : String(cause)
  } finally {
    busy.value = false
  }
}

function usableImageUrl(hit: ContentHit): string | null {
  const meta = hit.meta ?? {}
  for (const key of ['url', 'previewUrl', 'preview', 'thumb']) {
    const value = meta[key]
    if (typeof value === 'string' && /^(https?:)?\/\//.test(value)) return value
    if (typeof value === 'string' && value.startsWith('/')) return value
  }
  if (hit.type === 'media' && /\.(png|jpe?g|webp|gif|svg)$/i.test(hit.path)) {
    return hit.path.startsWith('/') ? hit.path : null
  }
  return null
}

/**
 * 放置素材：有可用图片 URL 就放图片层；否则放"引用卡"（标题 + 来源），
 * **不伪造缩略图**——搜到的是一条索引记录，就把这条记录如实放到画布上。
 */
function place(hit: ContentHit) {
  const board = artboard.value
  if (!board) return
  const x = board.x + 48 + (cascade % 4) * 28
  const y = board.y + board.height - 260 + (cascade % 6) * 26
  cascade += 1
  const url = usableImageUrl(hit)
  if (url) {
    props.store.addLayer('image', { x, y, width: 320, height: 200 }, { imageUrl: url, name: hit.title })
  } else {
    props.store.addLayer('rect', { x, y, width: 320, height: 88 }, {
      name: `${hit.type} · ${hit.title}`.slice(0, 60),
      fill: 'bg-surface',
      radius: 12,
    })
    props.store.addLayer('text', { x: x + 16, y: y + 14, width: 288, height: 26 }, {
      name: hit.title,
      text: hit.title,
      fontSize: 14,
      fontWeight: 600,
    })
    props.store.addLayer('text', { x: x + 16, y: y + 44, width: 288, height: 24 }, {
      name: `${hit.type} source`,
      text: hit.path,
      fontSize: 10,
      fontWeight: 400,
    })
  }
  lastPlaced.value = hit.title
  props.store.notify(t('design.assets.placedToast', { name: hit.title }), 'ok')
}
</script>

<style scoped>
.assets {
  display: flex;
  flex-direction: column;
  border-top: 1px solid var(--border);
  background: var(--bg-surface);
  max-height: 42%;
  min-height: 0;
}

.assets__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: var(--sp-2) var(--sp-3);
}

.assets__title {
  font-size: 11px;
  font-weight: 600;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  color: var(--text-dim);
}

.assets__toggle {
  border: none;
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
  font-size: 11px;
  padding: 0;
}

.assets__body {
  display: flex;
  flex-direction: column;
  min-height: 0;
  padding: 0 var(--sp-2) var(--sp-2);
}

.assets__search {
  display: flex;
  gap: var(--sp-1);
}

.assets__input {
  flex: 1;
  min-width: 0;
  height: 26px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-control);
  background: var(--bg);
  color: var(--text);
  font-size: 11px;
  padding: 0 7px;
  outline: none;
}

.assets__input:focus {
  border-color: var(--accent);
}

.assets__go {
  height: 26px;
  padding: 0 var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-control);
  background: var(--bg-elevated);
  color: var(--text-muted);
  font-size: 11px;
  cursor: pointer;
}

.assets__go:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.assets__error,
.assets__empty,
.assets__placed {
  margin: 6px 2px 0;
  font-size: 11px;
  color: var(--text-dim);
  line-height: 1.5;
}

.assets__error {
  color: var(--danger);
}

.assets__list {
  list-style: none;
  margin: var(--sp-2) 0 0;
  padding: 0;
  overflow-y: auto;
  min-height: 0;
}

.hit {
  padding: var(--sp-1) var(--sp-1);
  border-bottom: 1px solid var(--border);
}

.hit__main {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
}

.hit__type {
  font-size: 11px;
  text-transform: uppercase;
  letter-spacing: 0.04em;
  color: var(--text-dim);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  padding: 0 3px;
  flex-shrink: 0;
}

.hit__type[data-type='media'] {
  color: var(--info);
  border-color: color-mix(in srgb, var(--info) 45%, transparent);
}

.hit__title {
  font-size: 11px;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.hit__snippet {
  margin: 2px 0;
  font-size: 11px;
  color: var(--text-dim);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.hit__actions {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}

.hit__place {
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--accent);
  font-size: 11px;
  padding: 1px 8px;
  cursor: pointer;
}

.hit__place:hover {
  background: color-mix(in srgb, var(--accent) 14%, transparent);
}

.hit__took {
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
  margin-left: auto;
}
</style>
