<script setup lang="ts">
/**
 * Agent 记忆面板（`/memory` 页顶部的"可操作"一块）。
 *
 * 与下面那六块设置面板的分工：
 * - 那六块走 RPC，管的是「模型侧记忆」（分层/画像/知识库/专家）；
 * - 这一块走 REST `/api/memory/*`，管的是「Agent 记忆」——带来源、版本历史、
 *   过期策略和任务上下文预算的那套。
 *
 * 页面上如实显示后端给的读数（条目数、任务数、缓存命中率、库体积），
 * 不用前端估算值替代；拿不到就显示 `—` 并把错误原样贴出来。
 */
import { computed, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import {
  MEMORY_KINDS,
  getMemory,
  listMemory,
  memoryContext,
  memoryStats,
  searchMemory,
  sweepMemory,
  type MemoryItem,
  type MemoryKind,
  type MemoryStats,
  type TaskContext,
} from '@/api/agentMemory'

const { t } = useI18n()

/** 面板一次拉取的条目数（列表与搜索同值，比 API 默认页更大）。 */
const MEMORY_PAGE_LIMIT = 50
/** 查询输入防抖（ms）。 */
const SEARCH_DEBOUNCE_MS = 220

const loading = ref(false)
const error = ref('')
const note = ref('')

const stats = ref<MemoryStats | null>(null)
const items = ref<MemoryItem[]>([])
const total = ref(0)

const query = ref('')
const project = ref('')
const activeKinds = ref<MemoryKind[]>([])

const selected = ref<MemoryItem | null>(null)
const detailLoading = ref(false)
const detailError = ref('')

const taskId = ref('')
const budgetChars = ref(4000)
const context = ref<TaskContext | null>(null)
const contextLoading = ref(false)
const contextError = ref('')

const sweeping = ref(false)

let debounceTimer: number | undefined
let requestSeq = 0
let detailSeq = 0

const kindLabel = (kind: string) => t(`memoryPage.agent.kinds.${kind}`)
const statusLabel = (status: string) => {
  const key = `memoryPage.agent.status.${status}`
  const label = t(key)
  return label === key ? status : label
}

const statCards = computed(() => {
  const snapshot = stats.value
  if (!snapshot) return []
  return [
    { key: 'total', label: t('memoryPage.agent.statTotal'), value: String(snapshot.total) },
    {
      key: 'active',
      label: t('memoryPage.agent.statActive'),
      value: String(snapshot.counts.active ?? 0),
    },
    {
      key: 'expired',
      label: t('memoryPage.agent.statExpired'),
      value: String(snapshot.counts.expired ?? 0),
    },
    { key: 'tasks', label: t('memoryPage.agent.statTasks'), value: String(snapshot.tasks) },
    {
      key: 'hit',
      label: t('memoryPage.agent.statCacheHit'),
      value: snapshot.cache.lookups
        ? `${(snapshot.cache.hitRate * 100).toFixed(1)}%`
        : t('memoryPage.agent.notMeasured'),
    },
    { key: 'size', label: t('memoryPage.agent.statDbSize'), value: formatBytes(snapshot.dbBytes) },
  ]
})

function formatBytes(size: number): string {
  if (!Number.isFinite(size) || size <= 0) return '—'
  if (size < 1024) return `${size} B`
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KB`
  return `${(size / 1024 / 1024).toFixed(2)} MB`
}

function formatTime(seconds: number | null): string {
  if (!seconds) return '—'
  const date = new Date(seconds * 1000)
  return Number.isNaN(date.getTime()) ? '—' : date.toLocaleString()
}

function toggleKind(kind: MemoryKind) {
  const next = new Set(activeKinds.value)
  if (next.has(kind)) next.delete(kind)
  else next.add(kind)
  activeKinds.value = MEMORY_KINDS.filter(item => next.has(item))
}

async function loadStats() {
  try {
    stats.value = await memoryStats()
  } catch {
    stats.value = null
  }
}

async function loadItems() {
  const seq = ++requestSeq
  loading.value = true
  error.value = ''
  try {
    const trimmed = query.value.trim()
    const result = trimmed
      ? await searchMemory({
          q: trimmed,
          kinds: activeKinds.value.length ? activeKinds.value : undefined,
          project: project.value.trim() || undefined,
          limit: MEMORY_PAGE_LIMIT,
        })
      : await listMemory({
          kinds: activeKinds.value.length ? activeKinds.value : undefined,
          project: project.value.trim() || undefined,
          limit: MEMORY_PAGE_LIMIT,
        })
    if (seq !== requestSeq) return
    items.value = result.items
    total.value = result.total
    if (selected.value && !result.items.some(item => item.id === selected.value?.id)) {
      selected.value = null
    }
  } catch (e) {
    if (seq !== requestSeq) return
    error.value = e instanceof Error ? e.message : String(e)
    items.value = []
    total.value = 0
  } finally {
    if (seq === requestSeq) loading.value = false
  }
}

function schedule(delay = SEARCH_DEBOUNCE_MS) {
  window.clearTimeout(debounceTimer)
  debounceTimer = window.setTimeout(() => void loadItems(), delay)
}

async function refreshAll() {
  note.value = ''
  await Promise.all([loadStats(), loadItems()])
}

async function openItem(item: MemoryItem) {
  const seq = ++detailSeq
  selected.value = item
  detailError.value = ''
  detailLoading.value = true
  try {
    const result = await getMemory(item.id)
    if (seq === detailSeq && selected.value?.id === item.id) selected.value = result.item
  } catch (e) {
    if (seq === detailSeq) detailError.value = e instanceof Error ? e.message : String(e)
  } finally {
    if (seq === detailSeq) detailLoading.value = false
  }
}

async function loadContext() {
  const id = taskId.value.trim()
  if (!id) return
  contextLoading.value = true
  contextError.value = ''
  try {
    context.value = await memoryContext({ taskId: id, budgetChars: budgetChars.value })
  } catch (e) {
    context.value = null
    contextError.value = e instanceof Error ? e.message : String(e)
  } finally {
    contextLoading.value = false
  }
}

async function sweep() {
  sweeping.value = true
  note.value = ''
  try {
    const result = await sweepMemory()
    note.value = t('memoryPage.agent.sweepDone', { expired: result.expired })
    await refreshAll()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    sweeping.value = false
  }
}

watch(query, () => schedule())
watch([activeKinds, project], () => schedule(0), { deep: true })

onMounted(() => void refreshAll())

const contextPreview = computed(() => context.value?.text ?? '')
</script>

<template>
  <section class="agent-memory" :aria-label="t('memoryPage.agent.title')">
    <header class="agent-memory__head">
      <div class="agent-memory__heading">
        <h2 class="agent-memory__title">{{ t('memoryPage.agent.title') }}</h2>
        <p class="agent-memory__desc">{{ t('memoryPage.agent.desc') }}</p>
      </div>
      <div class="agent-memory__actions">
        <button
          class="agent-memory__btn"
          type="button"
          :disabled="loading"
          :aria-label="t('memoryPage.agent.refresh')"
          @click="refreshAll"
        >
          <Icon name="refresh" :size="14" />
          <span>{{ t('memoryPage.agent.refresh') }}</span>
        </button>
        <button class="agent-memory__btn" type="button" :disabled="sweeping" @click="sweep">
          <span>{{ sweeping ? t('memoryPage.agent.sweeping') : t('memoryPage.agent.sweep') }}</span>
        </button>
      </div>
    </header>

    <ul v-if="statCards.length" class="agent-memory__stats">
      <li v-for="card in statCards" :key="card.key" class="agent-memory__stat">
        <span class="agent-memory__stat-label">{{ card.label }}</span>
        <span class="agent-memory__stat-value">{{ card.value }}</span>
      </li>
    </ul>

    <p v-if="note" class="agent-memory__note">{{ note }}</p>
    <p v-if="error" class="agent-memory__note agent-memory__note--error">{{ error }}</p>

    <div class="agent-memory__toolbar">
      <label class="agent-memory__field">
        <span class="agent-memory__field-label">{{ t('memoryPage.agent.searchLabel') }}</span>
        <input
          v-model="query"
          class="agent-memory__input"
          type="search"
          :placeholder="t('memoryPage.agent.searchPlaceholder')"
          data-testid="agent-memory-search"
        />
      </label>
      <label class="agent-memory__field agent-memory__field--narrow">
        <span class="agent-memory__field-label">{{ t('memoryPage.agent.projectLabel') }}</span>
        <input
          v-model="project"
          class="agent-memory__input"
          type="text"
          :placeholder="t('memoryPage.agent.projectPlaceholder')"
        />
      </label>
    </div>

    <div class="agent-memory__chips" role="group" :aria-label="t('memoryPage.agent.kindsLabel')">
      <button
        class="agent-memory__chip"
        :class="{ 'is-active': activeKinds.length === 0 }"
        type="button"
        @click="activeKinds = []"
      >
        {{ t('memoryPage.agent.allKinds') }}
      </button>
      <button
        v-for="kind in MEMORY_KINDS"
        :key="kind"
        class="agent-memory__chip"
        :class="{ 'is-active': activeKinds.includes(kind) }"
        type="button"
        @click="toggleKind(kind)"
      >
        {{ kindLabel(kind) }}
      </button>
    </div>

    <div class="agent-memory__body">
      <div class="agent-memory__list-wrap">
        <p v-if="!loading && !error" class="agent-memory__count">
          {{ t('memoryPage.agent.resultCount', { shown: items.length, total }) }}
        </p>
        <ul class="agent-memory__list">
          <li v-if="loading && !items.length" class="agent-memory__empty">
            {{ t('memoryPage.agent.loading') }}
          </li>
          <li v-else-if="!items.length && !error" class="agent-memory__empty">
            {{ query ? t('memoryPage.agent.searchEmpty') : t('memoryPage.agent.empty') }}
          </li>
          <li v-for="item in items" :key="item.id">
            <button
              class="agent-memory__row"
              :class="{ 'is-selected': selected?.id === item.id }"
              type="button"
              @click="openItem(item)"
            >
              <span class="agent-memory__row-top">
                <span class="agent-memory__badge" :class="`agent-memory__badge--${item.kind}`">
                  {{ kindLabel(item.kind) }}
                </span>
                <span class="agent-memory__row-title">{{ item.title || item.id }}</span>
                <span v-if="item.pinned" class="agent-memory__pin">{{ t('memoryPage.agent.pinned') }}</span>
                <span v-if="item.status !== 'active'" class="agent-memory__status">
                  {{ statusLabel(item.status) }}
                </span>
              </span>
              <span class="agent-memory__row-meta">
                <span class="agent-memory__mono">v{{ item.version }}</span>
                <span>{{ item.provenance.sourceKind }} · {{ item.provenance.sourceRef }}</span>
                <span>{{ formatTime(item.updatedAt) }}</span>
                <span v-if="item.score !== undefined">score {{ item.score.toFixed(3) }}</span>
              </span>
            </button>
          </li>
        </ul>
      </div>

      <aside class="agent-memory__detail" :aria-label="t('memoryPage.agent.detailTitle')">
        <p v-if="!selected" class="agent-memory__empty">{{ t('memoryPage.agent.detailEmpty') }}</p>
        <template v-else>
          <h3 class="agent-memory__detail-title">{{ selected.title || selected.id }}</h3>
          <div v-if="detailError" class="agent-memory__note agent-memory__note--error" role="alert">
            {{ detailError }}
            <button type="button" class="agent-memory__btn" @click="openItem(selected)">{{ t('shared.errorState.retry') }}</button>
          </div>
          <p v-if="detailLoading" class="agent-memory__empty">{{ t('memoryPage.agent.loading') }}</p>
          <pre class="agent-memory__body-text">{{ selected.body }}</pre>

          <dl class="agent-memory__facts">
            <dt>{{ t('memoryPage.agent.kind') }}</dt>
            <dd>{{ kindLabel(selected.kind) }}</dd>
            <dt>{{ t('memoryPage.agent.statusLabel') }}</dt>
            <dd>{{ statusLabel(selected.status) }}</dd>
            <dt>{{ t('memoryPage.agent.version') }}</dt>
            <dd class="agent-memory__mono">v{{ selected.version }}</dd>
            <dt>{{ t('memoryPage.agent.confidence') }}</dt>
            <dd>{{ (selected.confidence * 100).toFixed(0) }}%</dd>
            <dt>{{ t('memoryPage.agent.expiresAt') }}</dt>
            <dd>{{ selected.expiresAt ? formatTime(selected.expiresAt) : t('memoryPage.agent.neverExpires') }}</dd>
            <dt>{{ t('memoryPage.agent.project') }}</dt>
            <dd>{{ selected.project || '—' }}</dd>
            <dt>{{ t('memoryPage.agent.taskId') }}</dt>
            <dd class="agent-memory__mono">{{ selected.taskId || '—' }}</dd>
            <dt>{{ t('memoryPage.agent.source') }}</dt>
            <dd>
              {{ selected.provenance.sourceKind }} · {{ selected.provenance.sourceRef }}
              <span v-if="selected.provenance.session" class="agent-memory__mono">
                · {{ selected.provenance.session }}
              </span>
            </dd>
            <dt>{{ t('memoryPage.agent.changedBy') }}</dt>
            <dd>{{ selected.provenance.updatedBy || '—' }}</dd>
            <dt v-if="selected.supersedes">{{ t('memoryPage.agent.supersedes') }}</dt>
            <dd v-if="selected.supersedes" class="agent-memory__mono">{{ selected.supersedes }}</dd>
          </dl>

          <div v-if="selected.history?.length" class="agent-memory__history">
            <h4 class="agent-memory__subtitle">
              {{ t('memoryPage.agent.historyTitle', { count: selected.history.length }) }}
            </h4>
            <ol class="agent-memory__history-list">
              <li v-for="entry in selected.history" :key="entry.version" class="agent-memory__history-item">
                <span class="agent-memory__mono">v{{ entry.version }}</span>
                <span class="agent-memory__history-actor">{{ entry.actor }}</span>
                <span class="agent-memory__history-time">{{ formatTime(entry.changedAt) }}</span>
                <p class="agent-memory__history-reason">{{ entry.reason || '—' }}</p>
              </li>
            </ol>
          </div>
        </template>
      </aside>
    </div>

    <section class="agent-memory__context">
      <h3 class="agent-memory__subtitle">{{ t('memoryPage.agent.contextTitle') }}</h3>
      <p class="agent-memory__desc">{{ t('memoryPage.agent.contextDesc') }}</p>
      <div class="agent-memory__toolbar">
        <label class="agent-memory__field">
          <span class="agent-memory__field-label">{{ t('memoryPage.agent.taskId') }}</span>
          <input
            v-model="taskId"
            class="agent-memory__input"
            type="text"
            :placeholder="t('memoryPage.agent.contextTaskPlaceholder')"
            data-testid="agent-memory-task"
          />
        </label>
        <label class="agent-memory__field agent-memory__field--narrow">
          <span class="agent-memory__field-label">{{ t('memoryPage.agent.budgetChars') }}</span>
          <input v-model.number="budgetChars" class="agent-memory__input" type="number" min="500" step="500" />
        </label>
        <button
          class="agent-memory__btn agent-memory__btn--primary"
          type="button"
          :disabled="contextLoading || !taskId.trim()"
          @click="loadContext"
        >
          {{ contextLoading ? t('memoryPage.agent.contextLoading') : t('memoryPage.agent.contextLoad') }}
        </button>
      </div>
      <p v-if="contextError" class="agent-memory__note agent-memory__note--error">{{ contextError }}</p>
      <template v-if="context">
        <ul class="agent-memory__stats">
          <li class="agent-memory__stat">
            <span class="agent-memory__stat-label">{{ t('memoryPage.agent.contextChars') }}</span>
            <span class="agent-memory__stat-value">{{ context.chars }}</span>
          </li>
          <li class="agent-memory__stat">
            <span class="agent-memory__stat-label">{{ t('memoryPage.agent.contextItems') }}</span>
            <span class="agent-memory__stat-value">{{ context.items.length }}</span>
          </li>
          <li class="agent-memory__stat">
            <span class="agent-memory__stat-label">{{ t('memoryPage.agent.contextCache') }}</span>
            <span class="agent-memory__stat-value">
              {{ context.cacheHit ? t('memoryPage.agent.cacheHit') : t('memoryPage.agent.cacheMiss') }}
            </span>
          </li>
          <li class="agent-memory__stat">
            <span class="agent-memory__stat-label">{{ t('memoryPage.agent.contextTruncated') }}</span>
            <span class="agent-memory__stat-value">
              {{ context.truncated ? t('memoryPage.agent.yes') : t('memoryPage.agent.no') }}
            </span>
          </li>
        </ul>
        <pre class="agent-memory__body-text agent-memory__body-text--context">{{ contextPreview }}</pre>
      </template>
    </section>
  </section>
</template>

<style scoped>
.agent-memory {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
  padding: var(--sp-5);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-surface);
  min-width: 0;
}

.agent-memory__head {
  align-items: flex-start;
  display: flex;
  gap: var(--sp-4);
  justify-content: space-between;
}

.agent-memory__heading {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  min-width: 0;
}

.agent-memory__title {
  font-size: var(--fs-md);
  margin: 0;
}

.agent-memory__desc {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  line-height: 1.55;
  margin: 0;
}

.agent-memory__actions {
  display: flex;
  flex-shrink: 0;
  gap: var(--sp-2);
}

.agent-memory__btn {
  align-items: center;
  background: var(--bg);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-dim);
  cursor: pointer;
  display: inline-flex;
  font-size: var(--fs-xs);
  gap: var(--sp-1);
  padding: var(--sp-1) var(--sp-3);
}

.agent-memory__btn:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text);
}

.agent-memory__btn:disabled {
  cursor: default;
  opacity: 0.55;
}

.agent-memory__btn--primary {
  border-color: var(--accent);
  color: var(--accent);
}

.agent-memory__stats {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-3);
  list-style: none;
  margin: 0;
  padding: 0;
}

.agent-memory__stat {
  background: var(--bg);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 96px;
  padding: var(--sp-2) var(--sp-3);
}

.agent-memory__stat-label {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.agent-memory__stat-value {
  font-size: var(--fs-sm);
  font-variant-numeric: tabular-nums;
}

.agent-memory__note {
  border-inline-start: 2px solid var(--accent);
  color: var(--text-dim);
  font-size: var(--fs-xs);
  margin: 0;
  padding-inline-start: var(--sp-2);
}

.agent-memory__note--error {
  border-inline-start-color: var(--danger, var(--accent));
  color: var(--danger, var(--text));
}

.agent-memory__toolbar {
  align-items: flex-end;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-3);
}

.agent-memory__field {
  display: flex;
  flex: 1 1 220px;
  flex-direction: column;
  gap: var(--sp-1);
  min-width: 0;
}

.agent-memory__field--narrow {
  flex: 0 1 180px;
}

.agent-memory__field-label {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.agent-memory__input {
  background: var(--bg);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text);
  font-size: var(--fs-sm);
  padding: var(--sp-1) var(--sp-2);
  width: 100%;
}

.agent-memory__input:focus-visible {
  border-color: var(--accent);
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

.agent-memory__chips {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.agent-memory__chip {
  background: var(--bg);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-dim);
  cursor: pointer;
  font-size: var(--fs-xs);
  padding: 2px var(--sp-2);
}

.agent-memory__chip.is-active {
  border-color: var(--accent);
  color: var(--accent);
}

.agent-memory__body {
  display: grid;
  gap: var(--sp-3);
  grid-template-columns: minmax(0, 1fr) minmax(0, 320px);
}

.agent-memory__list-wrap {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  min-width: 0;
}

.agent-memory__count {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  margin: 0;
}

.agent-memory__list {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  list-style: none;
  margin: 0;
  max-height: 340px;
  overflow-y: auto;
  padding: 0;
}

.agent-memory__empty {
  color: var(--text-muted);
  font-size: var(--fs-xs);
  margin: 0;
  padding: var(--sp-3) 0;
}

.agent-memory__row {
  background: var(--bg);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text);
  cursor: pointer;
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-2) var(--sp-3);
  text-align: start;
  width: 100%;
}

.agent-memory__row:hover {
  background: var(--bg-hover);
}

.agent-memory__row.is-selected {
  border-color: var(--accent);
}

.agent-memory__row-top {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  min-width: 0;
}

.agent-memory__row-title {
  font-size: var(--fs-sm);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-memory__row-meta {
  color: var(--text-muted);
  display: flex;
  flex-wrap: wrap;
  font-size: var(--fs-2xs);
  gap: var(--sp-2);
}

.agent-memory__badge {
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-dim);
  font-size: var(--fs-2xs);
  padding: 0 4px;
}

.agent-memory__badge--decision {
  border-color: var(--accent);
  color: var(--accent);
}

.agent-memory__pin,
.agent-memory__status {
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}

.agent-memory__mono {
  font-family: var(--font-mono);
}

.agent-memory__detail {
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  max-height: 340px;
  min-width: 0;
  overflow-y: auto;
  padding: var(--sp-3);
}

.agent-memory__detail-title {
  font-size: var(--fs-sm);
  margin: 0;
}

.agent-memory__body-text {
  background: var(--bg);
  border-radius: var(--radius-sm);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  line-height: 1.6;
  margin: 0;
  max-height: 180px;
  overflow: auto;
  padding: var(--sp-2);
  white-space: pre-wrap;
  word-break: break-word;
}

.agent-memory__body-text--context {
  max-height: 260px;
}

.agent-memory__facts {
  display: grid;
  font-size: var(--fs-2xs);
  gap: 2px var(--sp-2);
  grid-template-columns: auto minmax(0, 1fr);
  margin: 0;
}

.agent-memory__facts dt {
  color: var(--text-muted);
}

.agent-memory__facts dd {
  margin: 0;
  overflow-wrap: anywhere;
}

.agent-memory__subtitle {
  font-size: var(--fs-xs);
  margin: 0;
}

.agent-memory__history {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}

.agent-memory__history-list {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  list-style: none;
  margin: 0;
  padding: 0;
}

.agent-memory__history-item {
  background: var(--bg);
  border-radius: var(--radius-sm);
  display: flex;
  flex-wrap: wrap;
  font-size: var(--fs-2xs);
  gap: var(--sp-2);
  padding: var(--sp-1) var(--sp-2);
}

.agent-memory__history-actor {
  color: var(--text-dim);
}

.agent-memory__history-time {
  color: var(--text-muted);
}

.agent-memory__history-reason {
  color: var(--text-muted);
  flex: 1 1 100%;
  margin: 0;
}

.agent-memory__context {
  border-top: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding-top: var(--sp-4);
}

@media (max-width: 768px) {
  .agent-memory__body {
    grid-template-columns: minmax(0, 1fr);
  }

  .agent-memory__head {
    flex-direction: column;
  }
}
</style>
