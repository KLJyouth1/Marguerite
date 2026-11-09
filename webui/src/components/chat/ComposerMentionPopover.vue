<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import Icon from '@/components/Icon.vue'
import type { IconName } from '@/utils/icons'
import { useRpcStore } from '@/stores/rpc'
import type { ContextRefItem } from '@/composables/chat/contextRefs'
import type { Attachment } from '@/types/chat'
import {
  fetchReferenceCandidates,
  type ReferenceCandidate,
  type ReferenceCategory,
} from '@/composables/chat/referenceCatalog'

const props = withDefaults(defineProps<{
  query?: string
  category?: ReferenceCategory
  workspaceId?: string
  sessionKey?: string
  attachments?: Attachment[]
}>(), {
  query: '',
  category: 'all',
  attachments: () => [],
})
const emit = defineEmits<{
  select: [payload: { label: string; ref?: ContextRefItem; attachmentId?: number }]
  manage: [category: ReferenceCategory]
  explore: [category: ReferenceCategory]
  close: []
}>()

const { t } = useI18n()
const rpc = useRpcStore()
const candidates = ref<ReferenceCandidate[]>([])
const errors = ref<string[]>([])
const loading = ref(false)
const active = ref(0)
const search = ref('')
const searchEl = ref<HTMLInputElement | null>(null)
let debounce: ReturnType<typeof setTimeout> | null = null
let revision = 0
const MENTION_DEBOUNCE_MS = 120

const effectiveQuery = computed(() => props.category === 'all' ? props.query : search.value)
const filtered = computed(() => {
  const q = effectiveQuery.value.trim().toLowerCase()
  const items = q
    ? candidates.value.filter(item => `${item.label} ${item.id} ${item.description || ''}`.toLowerCase().includes(q))
    : candidates.value
  return items.slice(0, 50)
})
const title = computed(() => props.category === 'all'
  ? t('chat.references.all')
  : t(`chat.references.categories.${props.category}`))
const hasSecondaryExit = computed(() => ['skill', 'mcp', 'plugin', 'artifact'].includes(props.category))

async function load() {
  const current = ++revision
  loading.value = true
  try {
    const result = await fetchReferenceCandidates(rpc, props.category, {
      query: effectiveQuery.value,
      workspaceId: props.workspaceId,
      sessionKey: props.sessionKey,
      attachments: props.attachments,
    })
    if (current !== revision) return
    candidates.value = result.candidates
    errors.value = result.errors
  } finally {
    if (current === revision) loading.value = false
  }
}

watch(
  () => [effectiveQuery.value, props.category, props.workspaceId, props.sessionKey, props.attachments],
  () => {
    if (debounce) clearTimeout(debounce)
    debounce = setTimeout(() => void load(), MENTION_DEBOUNCE_MS)
  },
  { deep: true },
)
watch(filtered, () => { active.value = 0 })
onMounted(() => { void load() })
onBeforeUnmount(() => {
  revision += 1
  if (debounce) clearTimeout(debounce)
})

function move(delta: number) {
  const count = filtered.value.length
  if (count) active.value = (active.value + delta + count) % count
}
function selectActive() {
  const item = filtered.value[active.value]
  if (item) pick(item)
}
function pick(item: ReferenceCandidate) {
  emit('select', { label: item.label, ref: item.ref, attachmentId: item.attachmentId })
}
function onSearchKeydown(event: KeyboardEvent) {
  if (event.isComposing || event.keyCode === 229) return
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault()
    move(event.key === 'ArrowDown' ? 1 : -1)
  } else if (event.key === 'Enter' && filtered.value.length) {
    event.preventDefault()
    selectActive()
  } else if (event.key === 'Escape') {
    event.preventDefault()
    emit('close')
  }
}
function focusSearch() {
  void nextTick(() => searchEl.value?.focus())
}
function itemIcon(item: ReferenceCandidate): IconName {
  if (item.kind === 'skill') return 'skills'
  if (item.kind === 'mcp' || item.kind === 'plugin') return 'plugin'
  if (item.kind === 'attachment') return 'paperclip'
  if (item.kind === 'folder') return 'folder'
  if (item.kind === 'expert') return 'sparkles'
  if (item.kind === 'agent') return 'agents'
  return 'fileText'
}

defineExpose({ move, selectActive, focusSearch, hasCandidates: () => filtered.value.length > 0 })
</script>

<template>
  <div class="mention-popover" role="listbox" :aria-label="title">
    <div class="mention-popover__head">
      <Icon :name="category === 'all' ? 'sparkles' : category === 'skill' ? 'skills' : category === 'attachment' ? 'paperclip' : category === 'artifact' ? 'fileText' : 'plugin'" :size="15" />
      <span>{{ title }}</span>
    </div>
    <div v-if="category !== 'all'" class="mention-popover__search-wrap">
      <Icon name="search" :size="14" aria-hidden="true" />
      <input
        ref="searchEl"
        v-model="search"
        class="mention-popover__search"
        data-testid="reference-search"
        type="search"
        :placeholder="t('chat.references.searchPlaceholder')"
        :aria-label="t('chat.references.searchPlaceholder')"
        @keydown="onSearchKeydown"
      />
    </div>
    <p v-for="error in errors" :key="error" class="mention-popover__error" role="status">{{ error }}</p>
    <ul v-if="filtered.length" class="mention-popover__list">
      <li v-for="(item, index) in filtered" :key="`${item.kind}:${item.id}`">
        <button
          type="button"
          role="option"
          :aria-selected="index === active"
          class="mention-popover__item"
          :class="{ 'is-active': index === active }"
          :data-reference-id="`${item.kind}:${item.id}`"
          @mousedown.prevent
          @mouseenter="active = index"
          @click="pick(item)"
        >
          <Icon :name="itemIcon(item)" :size="15" />
          <span class="mention-popover__copy">
            <strong>{{ item.label }}</strong>
            <span v-if="item.description">{{ item.description }}</span>
          </span>
        </button>
      </li>
    </ul>
    <p v-else-if="loading" class="mention-popover__empty">{{ t('chat.references.loading') }}</p>
    <p v-else class="mention-popover__empty">{{ t('chat.references.empty') }}</p>
    <footer v-if="hasSecondaryExit" class="mention-popover__footer">
      <button type="button" @mousedown.prevent @click="emit('manage', category)">
        {{ category === 'skill' ? t('chat.references.manageSkills') : t('chat.references.manage') }}
      </button>
      <button v-if="category === 'skill'" type="button" @mousedown.prevent @click="emit('explore', category)">
        {{ t('chat.references.exploreSkills') }}
      </button>
    </footer>
  </div>
</template>

<style scoped>
.mention-popover {
  position: absolute;
  left: 0;
  bottom: calc(100% + 6px);
  z-index: 40;
  display: flex;
  flex-direction: column;
  width: min(420px, calc(100vw - 32px));
  max-height: 380px;
  overflow: hidden;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-elevated, var(--bg-surface));
  box-shadow: var(--shadow-xl);
}
.mention-popover__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
  color: var(--text);
  font-size: var(--fs-sm);
  font-weight: 650;
}
.mention-popover__search-wrap {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  margin: 0 var(--sp-2) var(--sp-2);
  padding: 0 var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-dim);
  background: var(--bg-input, var(--bg-surface));
}
.mention-popover__search {
  width: 100%;
  min-height: 36px;
  border: 0;
  outline: 0;
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: var(--fs-sm);
}
.mention-popover__list {
  margin: 0;
  padding: var(--sp-1);
  overflow-y: auto;
  list-style: none;
}
.mention-popover__item {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  width: 100%;
  min-height: 46px;
  padding: var(--sp-2);
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  font: inherit;
  text-align: left;
}
.mention-popover__item.is-active,
.mention-popover__item:hover {
  background: var(--bg-hover);
  color: var(--text);
}
.mention-popover__copy {
  display: grid;
  min-width: 0;
}
.mention-popover__copy strong,
.mention-popover__copy span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.mention-popover__copy strong {
  font-size: var(--fs-sm);
  font-weight: 600;
}
.mention-popover__copy span {
  color: var(--text-dim);
  font-size: var(--fs-xs);
}
.mention-popover__empty,
.mention-popover__error {
  margin: 0;
  padding: var(--sp-3);
  color: var(--text-dim);
  font-size: var(--fs-xs);
  text-align: center;
}
.mention-popover__error { color: var(--text-danger, var(--danger)); }
.mention-popover__footer {
  display: flex;
  justify-content: space-between;
  gap: var(--sp-2);
  padding: var(--sp-2);
  border-top: 1px solid var(--border);
}
.mention-popover__footer button {
  padding: var(--sp-1) var(--sp-2);
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  font: inherit;
  font-size: var(--fs-xs);
}
.mention-popover__footer button:hover { background: var(--bg-hover); color: var(--text); }
</style>
