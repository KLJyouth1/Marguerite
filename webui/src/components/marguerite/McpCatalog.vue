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

export type McpStatus = 'verified' | 'guide' | 'pending'
export type McpCategory = 'social' | 'office' | 'email' | 'food' | 'ride'
export type McpRegion = 'cn' | 'us' | 'global'

export interface McpCatalogItem {
  id: string
  name: string
  category: McpCategory
  categoryLabel: string
  region: McpRegion
  regionLabel: string
  description: string
  scopes: string
  auth: string
  docsUrl?: string
  status: McpStatus
}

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

/**
 * Staging 默认数据：与 MCP-CATALOG.md 一致的代表性子集（每类 2–3 项），
 * 完整 44 项见 MCP-CATALOG.md。本组件不发起任何网络请求、不执行授权，
 * “请求授权”只发出事件，由宿主按 AUTHORIZATION-FLOW.md 接管。
 */
export const DEFAULT_ITEMS: McpCatalogItem[] = [
  {
    id: 'didi', name: '滴滴出行', category: 'ride', categoryLabel: '打车出行',
    region: 'cn', regionLabel: '中国',
    description: '估价、叫车、查单、取消；或只生成回 App 下单的链接（默认推荐）。',
    scopes: '估价（只读）、行程查询（只读）、直接下单（写操作，默认不勾）',
    auth: 'MCP Key（写在 URL 里即凭据，勿入日志）',
    docsUrl: 'https://mcp.didichuxing.com/', status: 'verified',
  },
  {
    id: 'mcdonalds-cn', name: '麦当劳中国', category: 'food', categoryLabel: '点餐外卖',
    region: 'cn', regionLabel: '中国',
    description: '麦麦日历、优惠领取、点餐下单；支付跳回 App 完成。',
    scopes: '优惠查询、点餐下单（写操作，每次确认）',
    auth: '扫码登录后申请 MCP Token（Bearer）',
    docsUrl: 'https://open.mcd.cn/mcp/doc', status: 'verified',
  },
  {
    id: 'luckin', name: '瑞幸咖啡', category: 'food', categoryLabel: '点餐外卖',
    region: 'cn', regionLabel: '中国',
    description: '查门店、选品、匹配优惠券、下单取餐码；仅到店自取，支付扫码完成。',
    scopes: '门店/商品查询、下单（写操作，每次确认）',
    auth: '登录后复制 Token（约保留一个月）',
    docsUrl: 'http://open.lkcoffee.com', status: 'verified',
  },
  {
    id: 'feishu', name: '飞书 / Lark', category: 'office', categoryLabel: '效率办公',
    region: 'cn', regionLabel: '中国',
    description: '消息、日程、待办、文档、多维表格、审批。',
    scopes: '消息收发、日程、待办、文档读写（逐项勾选）',
    auth: 'OAuth / 官方 CLI 授权',
    docsUrl: 'https://open.feishu.cn', status: 'verified',
  },
  {
    id: 'gmail', name: 'Gmail', category: 'email', categoryLabel: '邮箱',
    region: 'us', regionLabel: '美国',
    description: '搜索、读信、管理标签、建草稿。官方 MCP 没有发送工具。',
    scopes: '读信、建草稿；不含发送',
    auth: '自有 Google Cloud OAuth；需加入 Workspace Developer Preview',
    docsUrl: 'https://gmailmcp.googleapis.com/mcp/v1', status: 'verified',
  },
  {
    id: 'slack', name: 'Slack', category: 'office', categoryLabel: '效率办公',
    region: 'us', regionLabel: '美国',
    description: '消息搜索与收发、频道、文件、成员。',
    scopes: '消息读写（需工作区管理员审批客户端）',
    auth: 'OAuth',
    docsUrl: 'https://mcp.slack.com/mcp', status: 'verified',
  },
  {
    id: 'uber', name: 'Uber', category: 'ride', categoryLabel: '打车出行',
    region: 'us', regionLabel: '美国',
    description: '实时估价与比价；叫车动作交回官方 Uber App。',
    scopes: '估价/比价（只读）',
    auth: 'OAuth（Uber 开发者应用；request 特权 scope 需审批）',
    docsUrl: 'https://mcp.uber.com/claude/rides-3p/mcp', status: 'verified',
  },
  {
    id: 'x', name: 'X', category: 'social', categoryLabel: '社交',
    region: 'us', regionLabel: '美国',
    description: '读帖、搜索、趋势；可发布文章；有只读模式。',
    scopes: '读帖/搜索、发布（逐项勾选）',
    auth: '自有 X 开发者应用 OAuth，按量计费',
    docsUrl: 'https://api.x.com/mcp', status: 'verified',
  },
  {
    id: 'doordash', name: 'DoorDash', category: 'food', categoryLabel: '点餐外卖',
    region: 'us', regionLabel: '美国',
    description: '无官方 MCP。社区封装需账号密码直连，不作为预置项。',
    scopes: '不预置',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'lyft', name: 'Lyft', category: 'ride', categoryLabel: '打车出行',
    region: 'us', regionLabel: '美国',
    description: '无可达官方 MCP。社区封装为浏览器自动化，且 ToS 禁止未授权自动化访问。',
    scopes: '不预置',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'instagram', name: 'Instagram / Facebook（自然发帖）', category: 'social', categoryLabel: '社交',
    region: 'us', regionLabel: '美国',
    description: 'Meta 官方只有广告、开发者工具、WhatsApp Business，没有自然发帖 MCP。',
    scopes: '不预置发帖',
    auth: '无官方入口',
    status: 'pending',
  },
  {
    id: 'stock-agent', name: 'stock-agent（行情，本地）', category: 'office', categoryLabel: '效率办公',
    region: 'global', regionLabel: '内置',
    description: '本地 stdio MCP，8 个只读行情工具，无下单工具。',
    scopes: '行情/信号只读',
    auth: '本地进程，无账号',
    status: 'verified',
  },
]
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
