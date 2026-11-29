<template>
  <div class="mcp-catalog">
    <header class="mcp-catalog__header">
      <h1>预置 MCP</h1>
      <p>
        出厂即内置的服务目录。每个服务默认都是<strong>未授权</strong>状态，
        只有你逐项同意后才会调用；写操作（下单、发消息、付款）每次都要你再确认一次。
      </p>
    </header>

    <div class="mcp-catalog__filters" role="group" aria-label="筛选">
      <button
        v-for="c in categories"
        :key="c.id"
        type="button"
        :class="{ 'is-active': activeCategory === c.id }"
        :aria-pressed="activeCategory === c.id"
        @click="activeCategory = c.id"
      >
        {{ c.label }} ({{ countByCategory(c.id) }})
      </button>
      <button
        v-for="r in regions"
        :key="r.id"
        type="button"
        :class="{ 'is-active': activeRegion === r.id }"
        :aria-pressed="activeRegion === r.id"
        @click="activeRegion = r.id"
      >
        {{ r.label }}
      </button>
      <input v-model="query" type="search" placeholder="搜索服务…" aria-label="搜索服务" />
    </div>

    <p class="mcp-catalog__summary" aria-live="polite">
      共 {{ filtered.length }} 项：
      已核实官方入口 {{ verifiedCount }} 项 ·
      指南 {{ guideCount }} 项 ·
      待核实 {{ pendingCount }} 项
    </p>

    <ul class="mcp-catalog__list">
      <li v-for="item in filtered" :key="item.id" class="mcp-card" :data-status="item.status">
        <div class="mcp-card__top">
          <strong>{{ item.name }}</strong>
          <span class="mcp-card__badge" :data-status="item.status">{{ statusLabel(item.status) }}</span>
        </div>
        <p class="mcp-card__meta">{{ item.categoryLabel }} · {{ item.regionLabel }}</p>
        <p class="mcp-card__desc">{{ item.description }}</p>
        <p class="mcp-card__scopes">权限范围：{{ item.scopes }}</p>
        <p class="mcp-card__auth">
          认证：{{ item.auth }}
          <span v-if="item.status === 'pending'">—— 未核实官方入口，暂不提供连接。</span>
        </p>
        <div class="mcp-card__actions">
          <a v-if="item.docsUrl" :href="item.docsUrl" target="_blank" rel="noopener">官方文档</a>
          <button
            v-if="item.status !== 'pending'"
            type="button"
            @click="emit('request-authorization', item.id)"
          >
            请求授权
          </button>
          <button
            v-if="item.status === 'pending'"
            type="button"
            disabled
            title="未核实官方入口，暂不提供连接"
          >
            暂不可连接
          </button>
        </div>
      </li>
    </ul>

    <p v-if="filtered.length === 0" class="mcp-catalog__empty">没有匹配的服务。</p>

    <footer class="mcp-catalog__footer">
      <p>
        授权说明：分服务、分权限、可撤销。撤销后立即停用，凭据只保存在系统钥匙串里，
        不会出现在聊天记录或日志中。详情见
        <code>AUTHORIZATION-FLOW.md</code>。
      </p>
    </footer>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue'
import { DEFAULT_ITEMS, type McpCatalogItem, type McpCategory, type McpRegion, type McpStatus } from './mcpCatalogData'

const props = withDefaults(
  defineProps<{ items?: McpCatalogItem[] }>(),
  { items: () => DEFAULT_ITEMS },
)

const emit = defineEmits<{
  (e: 'request-authorization', id: string): void
}>()

const categories: Array<{ id: McpCategory | 'all'; label: string }> = [
  { id: 'all', label: '全部' },
  { id: 'social', label: '社交' },
  { id: 'office', label: '效率办公' },
  { id: 'email', label: '邮箱' },
  { id: 'food', label: '点餐外卖' },
  { id: 'ride', label: '打车出行' },
]

const regions: Array<{ id: McpRegion | 'all'; label: string }> = [
  { id: 'all', label: '中美全部' },
  { id: 'cn', label: '中国' },
  { id: 'us', label: '美国' },
]

const activeCategory = ref<McpCategory | 'all'>('all')
const activeRegion = ref<McpRegion | 'all'>('all')
const query = ref('')

function statusLabel(status: McpStatus): string {
  return status === 'verified' ? '已核实官方入口' : status === 'guide' ? '指南' : '待核实'
}

function countByCategory(id: McpCategory | 'all'): number {
  return id === 'all' ? props.items.length : props.items.filter((i) => i.category === id).length
}

const filtered = computed(() => {
  const q = query.value.trim().toLowerCase()
  return props.items.filter((item) => {
    if (activeCategory.value !== 'all' && item.category !== activeCategory.value) return false
    if (activeRegion.value !== 'all' && item.region !== activeRegion.value && item.region !== 'global') return false
    if (q && !(item.name + item.description + item.scopes).toLowerCase().includes(q)) return false
    return true
  })
})

const verifiedCount = computed(() => filtered.value.filter((i) => i.status === 'verified').length)
const guideCount = computed(() => filtered.value.filter((i) => i.status === 'guide').length)
const pendingCount = computed(() => filtered.value.filter((i) => i.status === 'pending').length)
</script>

<style scoped>
.mcp-catalog { font-family: inherit; }
.mcp-catalog__filters { display: flex; flex-wrap: wrap; gap: 8px; margin: 12px 0; }
.mcp-catalog__filters button { padding: 6px 12px; border: 1px solid #ccc; border-radius: 999px; background: transparent; cursor: pointer; }
.mcp-catalog__filters button.is-active { background: #111; color: #fff; border-color: #111; }
.mcp-catalog__list { list-style: none; padding: 0; display: grid; gap: 12px; }
.mcp-card { border: 1px solid #e5e5e5; border-radius: 12px; padding: 14px; }
.mcp-card__top { display: flex; justify-content: space-between; gap: 8px; }
.mcp-card__badge[data-status='verified'] { color: #0a7a2f; }
.mcp-card__badge[data-status='guide'] { color: #8a6d00; }
.mcp-card__badge[data-status='pending'] { color: #8a8a8a; }
.mcp-card__actions { display: flex; gap: 12px; align-items: center; }
.mcp-card__actions button:disabled { opacity: 0.5; cursor: not-allowed; }
</style>
