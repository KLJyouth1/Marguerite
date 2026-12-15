<template>
  <div class="mcp-catalog">
    <header class="mcp-catalog__header">
      <h1>{{ t('mcp.catalog.title') }}</h1>
      <p>{{ t('mcp.catalog.intro') }}</p>
    </header>

    <div class="mcp-catalog__filters" role="group" :aria-label="t('mcp.catalog.filtersLabel')">
      <button
        v-for="c in categories"
        :key="c.id"
        type="button"
        :class="{ 'is-active': activeCategory === c.id }"
        :aria-pressed="activeCategory === c.id"
        @click="activeCategory = c.id"
      >
        {{ t(c.labelKey) }} ({{ countByCategory(c.id) }})
      </button>
      <button
        v-for="r in regions"
        :key="r.id"
        type="button"
        :class="{ 'is-active': activeRegion === r.id }"
        :aria-pressed="activeRegion === r.id"
        @click="activeRegion = r.id"
      >
        {{ t(r.labelKey) }}
      </button>
      <input
        v-model="query"
        type="search"
        :placeholder="t('mcp.catalog.searchPlaceholder')"
        :aria-label="t('mcp.catalog.searchPlaceholder')"
      />
    </div>

    <p class="mcp-catalog__summary" aria-live="polite">
      {{
        t('mcp.catalog.summary', {
          total: filtered.length,
          verified: verifiedCount,
          guide: guideCount,
          pending: pendingCount,
        })
      }}
    </p>

    <ul class="mcp-catalog__list">
      <li v-for="item in filtered" :key="item.id" class="mcp-card" :data-status="item.status">
        <div class="mcp-card__top">
          <strong>{{ itemName(item) }}</strong>
          <span class="mcp-card__badge" :data-status="item.status">{{ statusLabel(item.status) }}</span>
        </div>
        <p class="mcp-card__meta">{{ categoryLabel(item) }} · {{ regionLabel(item) }}</p>
        <p class="mcp-card__desc">{{ itemDescription(item) }}</p>
        <p class="mcp-card__scopes">{{ t('mcp.catalog.scopesLabel') }} {{ itemScopes(item) }}</p>
        <p class="mcp-card__auth">
          {{ t('mcp.catalog.authLabel') }} {{ itemAuth(item) }}
          <span v-if="item.status === 'pending'">—— {{ t('mcp.catalog.pendingNote') }}</span>
        </p>
        <div class="mcp-card__actions">
          <a v-if="item.docsUrl" :href="item.docsUrl" target="_blank" rel="noopener">{{
            t('mcp.catalog.docsLink')
          }}</a>
          <button
            v-if="item.status !== 'pending'"
            type="button"
            @click="emit('request-authorization', item.id)"
          >
            {{ t('mcp.catalog.requestAuthorization') }}
          </button>
          <button
            v-if="item.status === 'pending'"
            type="button"
            disabled
            :title="t('mcp.catalog.pendingNote')"
          >
            {{ t('mcp.catalog.notConnectable') }}
          </button>
        </div>
      </li>
    </ul>

    <p v-if="filtered.length === 0" class="mcp-catalog__empty">{{ t('mcp.catalog.empty') }}</p>

    <footer class="mcp-catalog__footer">
      <p>{{ t('mcp.catalog.footer', { file: 'AUTHORIZATION-FLOW.md' }) }}</p>
    </footer>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { DEFAULT_ITEMS, type McpCatalogItem, type McpCategory, type McpRegion, type McpStatus } from './mcpCatalogData'

const { t } = useI18n()

const props = withDefaults(
  defineProps<{ items?: McpCatalogItem[] }>(),
  { items: () => DEFAULT_ITEMS },
)

const emit = defineEmits<{
  (e: 'request-authorization', id: string): void
}>()

const categories: Array<{ id: McpCategory | 'all'; labelKey: string }> = [
  { id: 'all', labelKey: 'mcp.catalog.categoryAll' },
  { id: 'social', labelKey: 'mcp.catalog.categorySocial' },
  { id: 'office', labelKey: 'mcp.catalog.categoryOffice' },
  { id: 'email', labelKey: 'mcp.catalog.categoryEmail' },
  { id: 'food', labelKey: 'mcp.catalog.categoryFood' },
  { id: 'ride', labelKey: 'mcp.catalog.categoryRide' },
]

const regions: Array<{ id: McpRegion | 'all'; labelKey: string }> = [
  { id: 'all', labelKey: 'mcp.catalog.regionAll' },
  { id: 'cn', labelKey: 'mcp.catalog.regionCn' },
  { id: 'us', labelKey: 'mcp.catalog.regionUs' },
]

const activeCategory = ref<McpCategory | 'all'>('all')
const activeRegion = ref<McpRegion | 'all'>('all')
const query = ref('')

const CATEGORY_LABEL_KEYS: Record<McpCategory, string> = {
  social: 'mcp.catalog.categorySocial',
  office: 'mcp.catalog.categoryOffice',
  email: 'mcp.catalog.categoryEmail',
  food: 'mcp.catalog.categoryFood',
  ride: 'mcp.catalog.categoryRide',
}

/** Item copy comes from the locale files (mcp.catalog.items.<id>.*). */
function itemName(item: McpCatalogItem): string {
  return t(item.nameKey)
}

function itemDescription(item: McpCatalogItem): string {
  return t(item.descriptionKey)
}

function itemScopes(item: McpCatalogItem): string {
  return t(item.scopesKey)
}

function itemAuth(item: McpCatalogItem): string {
  return t(item.authKey)
}

function categoryLabel(item: McpCatalogItem): string {
  return t(CATEGORY_LABEL_KEYS[item.category])
}

function regionLabel(item: McpCatalogItem): string {
  if (item.regionLabelKey) return t(item.regionLabelKey)
  if (item.region === 'cn') return t('mcp.catalog.regionCn')
  if (item.region === 'us') return t('mcp.catalog.regionUs')
  return t('mcp.catalog.regionGlobal')
}

function statusLabel(status: McpStatus): string {
  return status === 'verified'
    ? t('mcp.catalog.statusVerified')
    : status === 'guide'
      ? t('mcp.catalog.statusGuide')
      : t('mcp.catalog.statusPending')
}

function countByCategory(id: McpCategory | 'all'): number {
  return id === 'all' ? props.items.length : props.items.filter((i) => i.category === id).length
}

const filtered = computed(() => {
  const q = query.value.trim().toLowerCase()
  return props.items.filter((item) => {
    if (activeCategory.value !== 'all' && item.category !== activeCategory.value) return false
    if (activeRegion.value !== 'all' && item.region !== activeRegion.value && item.region !== 'global') return false
    if (q && !(itemName(item) + itemDescription(item) + itemScopes(item)).toLowerCase().includes(q)) return false
    return true
  })
})

const verifiedCount = computed(() => filtered.value.filter((i) => i.status === 'verified').length)
const guideCount = computed(() => filtered.value.filter((i) => i.status === 'guide').length)
const pendingCount = computed(() => filtered.value.filter((i) => i.status === 'pending').length)
</script>

<style scoped>
.mcp-catalog { font-family: inherit; }
.mcp-catalog__filters { display: flex; flex-wrap: wrap; gap: var(--sp-2); margin: var(--sp-3) 0; }
.mcp-catalog__filters button { padding: var(--sp-2) var(--sp-3); border: 1px solid var(--mcp-line-soft); border-radius: 999px; background: transparent; cursor: pointer; }
.mcp-catalog__filters button.is-active { background: var(--mcp-ink); color: var(--pet-white); border-color: var(--mcp-ink); }
.mcp-catalog__list { list-style: none; padding: 0; display: grid; gap: var(--sp-3); }
.mcp-card { border: 1px solid var(--mcp-line); border-radius: var(--radius-md); padding: var(--sp-4); }
.mcp-card__top { display: flex; justify-content: space-between; gap: var(--sp-2); }
.mcp-card__badge[data-status='verified'] { color: var(--mcp-ok); }
.mcp-card__badge[data-status='guide'] { color: var(--mcp-guide); }
.mcp-card__badge[data-status='pending'] { color: var(--mcp-idle); }
.mcp-card__actions { display: flex; gap: var(--sp-3); align-items: center; }
.mcp-card__actions button:disabled { opacity: 0.5; cursor: not-allowed; }
</style>
