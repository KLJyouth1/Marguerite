<script setup lang="ts">
/**
 * 统一内容检索覆盖层。
 *
 * 三个入口（`/artifacts` 头部、`/studio` 头部、画布工具栏）渲染的是**同一个**组件、
 * 调的是**同一个** `/api/search`：换入口只是换预设的类型/项目过滤，不换索引。
 *
 * 诚实边界：结果来自侧车索引（`hybrid-hashed-v1` 默认是字面分布相似度，不是大模型
 * embedding），页脚把 backend 与构建耗时原样显示，不把"看起来相关"说成语义命中。
 */
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import Icon from '@/components/Icon.vue'
import {
  CONTENT_TYPES,
  contentSearchStats,
  reindexContent,
  searchContent,
  type ContentHit,
  type ContentSearchStats,
  type ContentType,
} from '@/api/contentSearch'

const props = withDefaults(
  defineProps<{
    open: boolean
    initialQuery?: string
    presetTypes?: ContentType[]
    presetProject?: string
  }>(),
  { initialQuery: '', presetTypes: undefined, presetProject: '' },
)
const emit = defineEmits<{ close: [] }>()

const { t } = useI18n()
const router = useRouter()

/** 查询输入防抖（ms）。 */
const SEARCH_DEBOUNCE_MS = 220
/** 每次搜索请求的页大小。 */
const SEARCH_PAGE_LIMIT = 20

const query = ref('')
const activeTypes = ref<ContentType[]>([])
const project = ref('')
const since = ref<'' | '7' | '30' | '365'>('')
const items = ref<ContentHit[]>([])
const total = ref(0)
const loading = ref(false)
const error = ref('')
const tookMs = ref(0)
const backend = ref('')
const stats = ref<ContentSearchStats | null>(null)
const reindexing = ref(false)
const reindexNote = ref('')
const inputEl = ref<HTMLInputElement | null>(null)

let debounceTimer: number | undefined
let requestSeq = 0

const typeLabel = (type: string) => t(`contentSearch.types.${type}`)
const allTypes = computed(() => activeTypes.value.length === 0)
const projectOptions = computed(() =>
  Object.keys(stats.value?.byProject || {})
    .filter(key => key)
    .sort(),
)
const lockedProject = computed(() => props.presetProject)

function formatBytes(size: number): string {
  if (!Number.isFinite(size) || size <= 0) return '—'
  if (size < 1024) return `${size} B`
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KB`
  return `${(size / 1024 / 1024).toFixed(1)} MB`
}

function secondsAgo(days: number): number {
  return Math.floor(Date.now() / 1000) - days * 86400
}

function setType(type: ContentType) {
  const current = new Set(activeTypes.value)
  if (current.has(type)) current.delete(type)
  else current.add(type)
  activeTypes.value = CONTENT_TYPES.filter(item => current.has(item))
}

function schedule(delay = SEARCH_DEBOUNCE_MS) {
  window.clearTimeout(debounceTimer)
  debounceTimer = window.setTimeout(() => void run(true), delay)
}

async function run(reset: boolean) {
  const seq = ++requestSeq
  loading.value = true
  if (reset) {
    error.value = ''
  }
  try {
    const offset = reset ? 0 : items.value.length
    const result = await searchContent({
      q: query.value.trim(),
      types: activeTypes.value.length ? activeTypes.value : undefined,
      project: lockedProject.value || project.value || undefined,
      since: since.value ? secondsAgo(Number(since.value)) : undefined,
      limit: SEARCH_PAGE_LIMIT,
      offset,
    })
    if (seq !== requestSeq) return
    total.value = result.total
    tookMs.value = result.tookMs
    backend.value = result.backend
    items.value = reset ? result.items : [...items.value, ...result.items]
  } catch (e) {
    if (seq !== requestSeq) return
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    if (seq === requestSeq) loading.value = false
  }
}

async function loadStats() {
  try {
    stats.value = await contentSearchStats()
  } catch {
    stats.value = null
  }
}

function resetFilters() {
  activeTypes.value = props.presetTypes ? [...props.presetTypes] : []
  project.value = ''
  since.value = ''
  query.value = props.initialQuery || ''
}

watch(
  () => props.open,
  async open => {
    if (!open) return
    resetFilters()
    reindexNote.value = ''
    items.value = []
    total.value = 0
    await nextTick()
    inputEl.value?.focus()
    void loadStats()
    void run(true)
  },
  { immediate: true },
)

watch([activeTypes, project, since], () => schedule(0), { deep: true })
watch(query, () => schedule())

onBeforeUnmount(() => window.clearTimeout(debounceTimer))

function hrefFor(hit: ContentHit): string {
  const route = typeof hit.meta.route === 'string' ? hit.meta.route : ''
  if (route.startsWith('/')) return route
  switch (hit.type) {
    case 'skill':
      return '/skills'
    case 'plugin':
      return '/plugins'
    case 'code':
      return '/graph'
    case 'media':
      return '/artifacts'
    case 'canvas':
      return '/studio'
    default:
      return '/artifacts'
  }
}

function openHit(hit: ContentHit) {
  emit('close')
  void router.push(hrefFor(hit))
}

async function rebuild() {
  reindexing.value = true
  reindexNote.value = ''
  try {
    const result = await reindexContent(false)
    reindexNote.value = t('contentSearch.reindexDone', {
      added: result.added,
      updated: result.updated,
      removed: result.removed,
      skipped: result.skipped,
      ms: Math.round(result.elapsedMs),
    })
    await loadStats()
    await run(true)
  } catch (e) {
    reindexNote.value = e instanceof Error ? e.message : String(e)
  } finally {
    reindexing.value = false
  }
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    event.preventDefault()
    emit('close')
  }
}

/** 命中词高亮：只按原查询切分，不做模糊推断，避免"高亮得比匹配还多"。 */
function snippetParts(text: string): { text: string; hit: boolean }[] {
  const raw = query.value.trim()
  if (!raw || !text) return [{ text, hit: false }]
  const probes = Array.from(new Set(raw.split(/\s+/).filter(item => item.length > 1)))
  if (!probes.length) return [{ text, hit: false }]
  const pattern = probes
    .map(item => item.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))
    .sort((a, b) => b.length - a.length)
    .join('|')
  const matcher = new RegExp(`(${pattern})`, 'gi')
  const probeSet = new Set(probes.map(item => item.toLowerCase()))
  return text
    .split(matcher)
    .filter(part => part !== '')
    .map(part => ({ text: part, hit: probeSet.has(part.toLowerCase()) }))
}
</script>

<template>
  <div
    v-if="open"
    class="content-search"
    role="dialog"
    aria-modal="true"
    :aria-label="t('contentSearch.title')"
    @keydown="onKeydown"
  >
    <div class="content-search__backdrop" @click="emit('close')" />
    <section class="content-search__panel">
      <header class="content-search__head">
        <div class="content-search__title">
          <Icon name="search" :size="16" />
          <span>{{ t('contentSearch.title') }}</span>
          <span v-if="lockedProject" class="content-search__scope">{{ lockedProject }}</span>
        </div>
        <button class="btn btn--ghost btn--sm" type="button" :aria-label="t('contentSearch.close')" @click="emit('close')">
          <Icon name="x" :size="15" />
        </button>
      </header>

      <div class="content-search__bar">
        <input
          ref="inputEl"
          v-model="query"
          class="content-search__input"
          type="search"
          :placeholder="t('contentSearch.placeholder')"
          data-testid="content-search-input"
        />
        <select v-if="!lockedProject" v-model="project" class="content-search__select">
          <option value="">{{ t('contentSearch.allProjects') }}</option>
          <option v-for="name in projectOptions" :key="name" :value="name">{{ name }}</option>
        </select>
        <select v-model="since" class="content-search__select">
          <option value="">{{ t('contentSearch.anyTime') }}</option>
          <option value="7">{{ t('contentSearch.last7d') }}</option>
          <option value="30">{{ t('contentSearch.last30d') }}</option>
          <option value="365">{{ t('contentSearch.last365d') }}</option>
        </select>
      </div>

      <div class="content-search__chips">
        <button
          type="button"
          class="content-search__chip"
          :class="{ 'is-active': allTypes }"
          @click="activeTypes = []"
        >
          {{ t('contentSearch.allTypes') }}
        </button>
        <button
          v-for="type in CONTENT_TYPES"
          :key="type"
          type="button"
          class="content-search__chip"
          :class="{ 'is-active': activeTypes.includes(type) }"
          @click="setType(type)"
        >
          {{ typeLabel(type) }}
          <span v-if="stats?.byType?.[type]" class="content-search__chip-count">{{ stats.byType[type] }}</span>
        </button>
      </div>

      <p v-if="error" class="content-search__error">{{ error }}</p>

      <ul v-else class="content-search__results">
        <li v-if="loading && !items.length" class="content-search__empty">{{ t('contentSearch.loading') }}</li>
        <li v-else-if="!items.length" class="content-search__empty">
          {{ query ? t('contentSearch.empty') : t('contentSearch.emptyRecent') }}
        </li>
        <li v-for="hit in items" :key="hit.id">
          <button class="content-search__hit" type="button" @click="openHit(hit)">
            <span class="content-search__hit-top">
              <span class="content-search__badge" :class="`content-search__badge--${hit.type}`">
                {{ typeLabel(hit.type) }}
              </span>
              <span class="content-search__hit-title">{{ hit.title }}</span>
              <span v-if="hit.project" class="content-search__hit-project">{{ hit.project }}</span>
            </span>
            <span v-if="hit.snippet" class="content-search__hit-snippet">
              <template v-for="(part, index) in snippetParts(hit.snippet)" :key="index">
                <mark v-if="part.hit">{{ part.text }}</mark>
                <span v-else>{{ part.text }}</span>
              </template>
            </span>
            <span class="content-search__hit-fields">{{ hit.matchedFields.join(' · ') }}</span>
          </button>
        </li>
      </ul>

      <div v-if="items.length < total" class="content-search__more">
        <button class="btn btn--ghost btn--sm" type="button" :disabled="loading" @click="run(false)">
          {{ t('contentSearch.loadMore') }}
        </button>
      </div>

      <footer class="content-search__foot">
        <span>
          {{ t('contentSearch.summary', { total, ms: tookMs }) }}
          <span class="content-search__backend">{{ backend }}</span>
        </span>
        <span class="content-search__foot-right">
          <span v-if="stats">
            {{ t('contentSearch.indexInfo', {
              docs: stats.docs,
              size: formatBytes(stats.indexBytes),
              ms: Math.round(stats.lastBuild?.elapsedMs || 0),
            }) }}
          </span>
          <button class="btn btn--ghost btn--sm" type="button" :disabled="reindexing" @click="rebuild">
            <Icon name="refresh" :size="13" />
            <span>{{ reindexing ? t('contentSearch.reindexing') : t('contentSearch.reindex') }}</span>
          </button>
        </span>
      </footer>
      <p v-if="reindexNote" class="content-search__note">{{ reindexNote }}</p>
    </section>
  </div>
</template>

<style scoped>
.content-search {
  position: fixed;
  inset: 0;
  z-index: var(--layer-modal-scrim);
  display: flex;
  align-items: flex-start;
  justify-content: center;
  padding: 8vh var(--sp-4) var(--sp-4);
  background: var(--scrim);
}
.content-search__backdrop {
  position: absolute;
  inset: 0;
}
.content-search__panel {
  position: relative;
  display: flex;
  flex-direction: column;
  width: min(860px, 100%);
  max-height: 78vh;
  border: 1px solid var(--border);
  border-radius: var(--radius-modal);
  background: var(--bg-surface);
  box-shadow: var(--shadow-lg);
  overflow: hidden;
}
.content-search__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: var(--sp-3) var(--sp-4) var(--sp-2);
}
.content-search__title {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  color: var(--text);
  font-size: var(--fs-sm);
  font-weight: 600;
}
.content-search__scope {
  padding: 1px 7px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  font-weight: 400;
}
.content-search__bar {
  display: flex;
  gap: var(--sp-2);
  padding: 0 var(--sp-4) var(--sp-2);
}
.content-search__input {
  flex: 1;
  min-width: 0;
  padding: 9px 11px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  background: var(--bg);
  color: var(--text);
  font-size: var(--fs-sm);
}
.content-search__input:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}
.content-search__select {
  max-width: 180px;
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg);
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
.content-search__chips {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding: 0 var(--sp-4) var(--sp-3);
  border-bottom: 1px solid var(--border);
}
.content-search__chip {
  display: inline-flex;
  gap: var(--sp-1);
  align-items: center;
  padding: 4px 9px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: transparent;
  color: var(--text-muted);
  font-size: var(--fs-xs);
  cursor: pointer;
}
.content-search__chip.is-active {
  border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
  background: color-mix(in srgb, var(--accent) 14%, transparent);
  color: var(--text);
}
.content-search__chip-count {
  color: var(--text-dim);
  font-family: var(--font-mono);
}
.content-search__results {
  flex: 1;
  margin: 0;
  padding: var(--sp-2) 0;
  overflow-y: auto;
  list-style: none;
}
.content-search__empty {
  padding: 28px 16px;
  color: var(--text-dim);
  font-size: var(--fs-sm);
  text-align: center;
}
.content-search__hit {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  width: 100%;
  padding: var(--sp-3) var(--sp-4);
  border: 0;
  border-bottom: 1px solid var(--border);
  background: transparent;
  color: var(--text);
  text-align: left;
  cursor: pointer;
}
.content-search__hit:hover,
.content-search__hit:focus-visible {
  background: var(--bg-hover);
}
.content-search__hit-top {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  align-items: center;
}
.content-search__hit-title {
  font-size: var(--fs-sm);
  font-weight: 600;
}
.content-search__hit-project {
  color: var(--text-dim);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
}
.content-search__hit-snippet {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.55;
  overflow-wrap: anywhere;
}
.content-search__hit-snippet mark {
  padding: 0 1px;
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--accent) 26%, transparent);
  color: inherit;
}
.content-search__hit-fields {
  color: var(--text-dim);
  font-size: 11px;
  letter-spacing: 0.04em;
  text-transform: uppercase;
}
.content-search__badge {
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-muted);
  font-size: 11px;
  letter-spacing: 0.04em;
}
.content-search__badge--skill {
  background: color-mix(in srgb, var(--accent) 18%, transparent);
}
.content-search__badge--plugin {
  background: color-mix(in srgb, var(--accent) 28%, transparent);
}
.content-search__badge--code {
  background: color-mix(in srgb, var(--text-muted) 18%, transparent);
}
.content-search__badge--media {
  background: color-mix(in srgb, var(--warn) 22%, transparent);
}
.content-search__badge--canvas {
  background: color-mix(in srgb, var(--accent) 10%, var(--bg-hover));
}
.content-search__more {
  display: flex;
  justify-content: center;
  padding: var(--sp-2);
  border-top: 1px solid var(--border);
}
.content-search__foot {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  align-items: center;
  justify-content: space-between;
  padding: var(--sp-2) var(--sp-4);
  border-top: 1px solid var(--border);
  color: var(--text-dim);
  font-size: var(--fs-xs);
}
.content-search__foot-right {
  display: flex;
  gap: var(--sp-3);
  align-items: center;
}
.content-search__backend {
  padding: 1px 5px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  font-family: var(--font-mono);
}
.content-search__note {
  margin: 0;
  padding: 0 var(--sp-4) var(--sp-3);
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
.content-search__error {
  padding: var(--sp-5) var(--sp-4);
  color: var(--warn);
  font-size: var(--fs-sm);
}
@media (max-width: 640px) {
  .content-search {
    padding-top: 3vh;
  }
  .content-search__panel {
    max-height: 90vh;
  }
  .content-search__bar {
    flex-wrap: wrap;
  }
  .content-search__select {
    flex: 1;
    max-width: none;
  }
}
</style>
