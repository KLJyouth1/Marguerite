import { computed, onScopeDispose, ref, watch } from 'vue'
import type { ComputedRef, Ref } from 'vue'
import { t } from '@/i18n'
import {
  isMarketSlot,
  type MarketItem,
  type MarketPerk,
  type MarketSlot,
  type MarketTier,
  type MarketVersion,
} from './marketTypes'

/**
 * Data adapter for the market storefront.
 *
 * Components inject the provider through `defineProps<{ provider: MarketProvider }>()`
 * and hand it to `useMarketCatalog`. This module never reaches for the global
 * RPC store or a router: it only knows the two calls the storefront needs.
 */
export interface MarketProvider {
  list(slot: MarketSlot | null, q: string): Promise<MarketItem[]>
  detail(id: string): Promise<MarketItem>
}

export interface MarketCatalogOptions {
  slot?: MarketSlot | null
  query?: string
  /** Debounce for filter/search edits; the initial load is immediate. */
  debounceMs?: number
}

export interface MarketCatalogController {
  slot: Ref<MarketSlot | null>
  query: Ref<string>
  items: Ref<MarketItem[]>
  loading: Ref<boolean>
  error: Ref<string | null>
  isEmpty: ComputedRef<boolean>
  reload: () => Promise<void>
  selectSlot: (next: MarketSlot | null) => void
  clearFilters: () => void
  detail: Ref<MarketItem | null>
  detailLoading: Ref<boolean>
  detailError: Ref<string | null>
  openDetail: (id: string) => Promise<void>
  retryDetail: () => Promise<void>
  closeDetail: () => void
}

export class MarketRequestError extends Error {
  readonly status: number

  constructor(message: string, status: number) {
    super(message)
    this.name = 'MarketRequestError'
    this.status = status
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null
}

function asString(value: unknown): string {
  return typeof value === 'string' ? value : ''
}

function asStringArray(value: unknown): string[] {
  return Array.isArray(value)
    ? value.filter((entry): entry is string => typeof entry === 'string')
    : []
}

function asNumber(value: unknown, fallback: number): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : fallback
}

function asNumberOrNull(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null
}

function asLicenseScope(value: unknown): MarketTier['license_scope'] {
  return value === 'team' || value === 'enterprise' ? value : 'personal'
}

function asWatermarkLevel(value: unknown): MarketTier['watermark_level'] {
  return value === 'none' || value === 'aggressive' ? value : 'standard'
}

function asPerkKind(value: unknown): MarketPerk['kind'] {
  return value === 'entitlement' ? 'entitlement' : 'consumable'
}

function toMarketPerk(value: unknown): MarketPerk {
  if (!isRecord(value) || typeof value.id !== 'string' || typeof value.name !== 'string') {
    throw new MarketRequestError(t('market.error.json'), 200)
  }
  return {
    id: value.id,
    kind: asPerkKind(value.kind),
    code: asString(value.code),
    name: value.name,
    quantity: asNumber(value.quantity, 1),
    validity_days: asNumber(value.validity_days, 0),
    note: asString(value.note),
  }
}

function toMarketTier(value: unknown): MarketTier {
  if (!isRecord(value) || typeof value.id !== 'string' || typeof value.name !== 'string') {
    throw new MarketRequestError(t('market.error.json'), 200)
  }
  const priceCents = asNumber(value.price_cents, 0)
  return {
    id: value.id,
    code: asString(value.code),
    name: value.name,
    price_cents: priceCents,
    price: asNumber(value.price, priceCents / 100),
    currency: asString(value.currency) || 'CNY',
    license_scope: asLicenseScope(value.license_scope),
    seats: asNumber(value.seats, 1),
    max_devices: asNumber(value.max_devices, 1),
    transferable: value.transferable === true,
    resale_allowed: value.resale_allowed === true,
    share_bps: asNumber(value.share_bps, 0),
    features: asStringArray(value.features),
    model_grants: asStringArray(value.model_grants),
    offline_grace_seconds: asNumber(value.offline_grace_seconds, 0),
    watermark_level: asWatermarkLevel(value.watermark_level),
    perks: Array.isArray(value.perks)
      ? (value.perks as unknown[]).map(toMarketPerk)
      : [],
  }
}

function toMarketVersion(value: unknown): MarketVersion | null {
  if (!isRecord(value) || typeof value.id !== 'string') return null
  return {
    id: value.id,
    version: asString(value.version),
    filename: asString(value.filename),
    size: asNumber(value.size, 0),
    sha256: asString(value.sha256),
    changelog: asString(value.changelog),
    min_client: asString(value.min_client),
    scan_status: asString(value.scan_status),
    created_at: asString(value.created_at),
  }
}

function toMarketItem(value: unknown): MarketItem {
  if (!isRecord(value) || typeof value.id !== 'string' || typeof value.title !== 'string') {
    throw new MarketRequestError(t('market.error.json'), 200)
  }
  const rawSlot = value.slot
  if (!isMarketSlot(rawSlot)) {
    throw new MarketRequestError(t('market.error.json'), 200)
  }
  const slot: MarketSlot = rawSlot
  return {
    id: value.id,
    author_id: asString(value.author_id),
    author_name: asString(value.author_name),
    slot,
    title: value.title,
    summary: asString(value.summary),
    license_mode: value.license_mode === 'official' ? 'official' : 'third_party',
    status: asString(value.status),
    current_version: asString(value.current_version) || null,
    version: toMarketVersion(value.version),
    versions: Array.isArray(value.versions)
      ? (value.versions as unknown[])
          .map(toMarketVersion)
          .filter((version): version is MarketVersion => version !== null)
      : [],
    tiers: Array.isArray(value.tiers)
      ? (value.tiers as unknown[]).map(toMarketTier)
      : [],
    min_price_cents: asNumberOrNull(value.min_price_cents),
    tier_count: asNumberOrNull(value.tier_count),
    rating: asNumberOrNull(value.rating),
    rating_count: asNumberOrNull(value.rating_count),
    published_at: asString(value.published_at) || null,
    created_at: asString(value.created_at) || null,
    updated_at: asString(value.updated_at) || null,
  }
}

function toMessage(cause: unknown): string {
  if (cause instanceof Error && cause.message) return cause.message
  if (typeof cause === 'string' && cause) return cause
  return t('market.error.unknown')
}

export function useMarketCatalog(
  provider: MarketProvider,
  options: MarketCatalogOptions = {},
): MarketCatalogController {
  const slot = ref<MarketSlot | null>(options.slot ?? null)
  const query = ref(options.query ?? '')
  const items = ref<MarketItem[]>([])
  const loading = ref(false)
  const error = ref<string | null>(null)

  const detail = ref<MarketItem | null>(null)
  const detailLoading = ref(false)
  const detailError = ref<string | null>(null)

  const debounceMs = Math.max(0, options.debounceMs ?? 180)
  let listRequest = 0
  let detailRequest = 0
  let timer: ReturnType<typeof setTimeout> | null = null
  let lastDetailId: string | null = null
  let initialLoad = true

  const isEmpty = computed(
    () => !loading.value && error.value === null && items.value.length === 0,
  )

  async function reload(): Promise<void> {
    const request = ++listRequest
    loading.value = true
    error.value = null
    try {
      const next = await provider.list(slot.value, query.value.trim())
      if (request !== listRequest) return
      items.value = next
    } catch (cause) {
      if (request !== listRequest) return
      items.value = []
      error.value = toMessage(cause)
    } finally {
      if (request === listRequest) loading.value = false
    }
  }

  function scheduleReload(): void {
    if (timer !== null) clearTimeout(timer)
    if (initialLoad) {
      initialLoad = false
      void reload()
      return
    }
    timer = setTimeout(() => {
      timer = null
      void reload()
    }, debounceMs)
  }

  async function openDetail(id: string): Promise<void> {
    lastDetailId = id
    const request = ++detailRequest
    detail.value = null
    detailError.value = null
    detailLoading.value = true
    try {
      const next = await provider.detail(id)
      if (request !== detailRequest) return
      detail.value = next
    } catch (cause) {
      if (request !== detailRequest) return
      detailError.value = toMessage(cause)
    } finally {
      if (request === detailRequest) detailLoading.value = false
    }
  }

  async function retryDetail(): Promise<void> {
    if (lastDetailId === null) return
    await openDetail(lastDetailId)
  }

  function closeDetail(): void {
    detailRequest += 1
    lastDetailId = null
    detail.value = null
    detailError.value = null
    detailLoading.value = false
  }

  function selectSlot(next: MarketSlot | null): void {
    slot.value = next
  }

  function clearFilters(): void {
    slot.value = null
    query.value = ''
  }

  watch([slot, query], scheduleReload, { immediate: true })

  onScopeDispose(() => {
    if (timer !== null) clearTimeout(timer)
    listRequest += 1
    detailRequest += 1
  })

  return {
    slot,
    query,
    items,
    loading,
    error,
    isEmpty,
    reload,
    selectSlot,
    clearFilters,
    detail,
    detailLoading,
    detailError,
    openDetail,
    retryDetail,
    closeDetail,
  }
}

/**
 * Real HTTP provider for `server/app/marketplace/api.py`.
 *
 * Only the two storefront reads are implemented: the catalog list and a single
 * product detail. Checkout/orders stay with the host (this skeleton does not
 * POST anything).
 */
export function createHttpProvider(baseUrl: string = '/api/market'): MarketProvider {
  const root = baseUrl.replace(/\/+$/, '')

  async function readErrorMessage(response: Response): Promise<string> {
    try {
      const payload: unknown = await response.json()
      if (isRecord(payload)) {
        if (typeof payload.error === 'string' && payload.error) return payload.error
        if (typeof payload.detail === 'string' && payload.detail) return payload.detail
      }
    } catch {
      console.warn('[F10] swallowed error at webui/src/views/market/useMarketCatalog.ts:335')
      // Non-JSON error body — fall through to the status message.
    }
    return t('market.error.http', { status: response.status })
  }

  async function request(path: string): Promise<unknown> {
    let response: Response
    try {
      response = await fetch(`${root}${path}`, {
        headers: { Accept: 'application/json' },
      })
    } catch {
      throw new MarketRequestError(t('market.error.network'), 0)
    }
    if (!response.ok) {
      throw new MarketRequestError(await readErrorMessage(response), response.status)
    }
    try {
      return (await response.json()) as unknown
    } catch {
      throw new MarketRequestError(t('market.error.json'), response.status)
    }
  }

  return {
    async list(slot: MarketSlot | null, q: string): Promise<MarketItem[]> {
      const params = new URLSearchParams()
      if (slot !== null) params.set('slot', slot)
      const trimmed = q.trim()
      if (trimmed) params.set('q', trimmed)
      params.set('page_size', '48')
      const search = params.toString()
      const payload = await request(`/catalog${search ? `?${search}` : ''}`)
      if (!isRecord(payload) || !Array.isArray(payload.items)) {
        throw new MarketRequestError(t('market.error.json'), 200)
      }
      return (payload.items as unknown[]).map(toMarketItem)
    },
    async detail(id: string): Promise<MarketItem> {
      const payload = await request(`/products/${encodeURIComponent(id)}`)
      return toMarketItem(payload)
    },
  }
}

interface MockSeed {
  slot: MarketSlot
  title: string
  summary: string
  priceCents: number
}

const MOCK_SEEDS: readonly MockSeed[] = [
  {
    slot: 'skill',
    title: 'Release Notes Writer',
    summary: 'Turns merged pull requests into a weekly changelog.',
    priceCents: 1900,
  },
  {
    slot: 'tool',
    title: 'Schema Diff',
    summary: 'Compares two database schemas and highlights risky migrations.',
    priceCents: 2900,
  },
  {
    slot: 'mcp',
    title: 'Local Files MCP',
    summary: 'A scoped MCP server for reading and writing project folders.',
    priceCents: 0,
  },
  {
    slot: 'agent',
    title: 'Review Copilot',
    summary: 'An agent that reads diffs and leaves actionable review notes.',
    priceCents: 4900,
  },
  {
    slot: 'agent_team',
    title: 'Launch Crew',
    summary: 'A four-agent team for positioning, copy, assets and QA.',
    priceCents: 9900,
  },
  {
    slot: 'connector',
    title: 'Issue Tracker Bridge',
    summary: 'Two-way sync between project tasks and an issue tracker.',
    priceCents: 3900,
  },
  {
    slot: 'theme',
    title: 'Paper Ledger',
    summary: 'A warm, low-contrast theme for long writing sessions.',
    priceCents: 900,
  },
  {
    slot: 'desktop_build',
    title: 'Studio Build',
    summary: 'A signed desktop build with the studio preset baked in.',
    priceCents: 12900,
  },
  {
    slot: 'desktop_source',
    title: 'Studio Source',
    summary: 'Full desktop source tree with the plugin SDK enabled.',
    priceCents: 19900,
  },
]

function mockVersion(productId: string): MarketVersion {
  return {
    id: `${productId}-v1`,
    version: '1.0.0',
    filename: `${productId}.zip`,
    size: 0,
    sha256: '',
    changelog: 'Initial mock release for local preview.',
    min_client: '',
    scan_status: 'clean',
    created_at: '2026-01-01T00:00:00Z',
  }
}

function mockTier(productId: string, priceCents: number): MarketTier {
  return {
    id: `${productId}-standard`,
    code: 'standard',
    name: 'Standard',
    price_cents: priceCents,
    price: priceCents / 100,
    currency: 'CNY',
    license_scope: 'personal',
    seats: 1,
    max_devices: 2,
    transferable: false,
    resale_allowed: false,
    share_bps: 7000,
    features: ['Lifetime updates', 'Community support'],
    model_grants: [],
    offline_grace_seconds: 604800,
    watermark_level: 'standard',
    perks: [
      {
        id: `${productId}-license`,
        kind: 'entitlement',
        code: 'license',
        name: 'Personal license',
        quantity: 1,
        validity_days: 0,
        note: '',
      },
    ],
  }
}

const MOCK_ITEMS: readonly MarketItem[] = MOCK_SEEDS.map((seed): MarketItem => {
  const id = `mock-${seed.slot}`
  const version = mockVersion(id)
  const tier = mockTier(id, seed.priceCents)
  return {
    id,
    author_id: 'mock-author',
    author_name: 'Marguerite Labs',
    slot: seed.slot,
    title: seed.title,
    summary: seed.summary,
    license_mode: 'official',
    status: 'published',
    current_version: version.version,
    version,
    versions: [version],
    tiers: [tier],
    min_price_cents: tier.price_cents,
    tier_count: 1,
    rating: null,
    rating_count: null,
    published_at: '2026-01-01T00:00:00Z',
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
  }
})

function cloneItem(item: MarketItem): MarketItem {
  return {
    ...item,
    version: item.version ? { ...item.version } : null,
    versions: item.versions.map((version) => ({ ...version })),
    tiers: item.tiers.map((tier) => ({
      ...tier,
      features: [...tier.features],
      model_grants: [...tier.model_grants],
      perks: tier.perks.map((perk) => ({ ...perk })),
    })),
  }
}

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => {
    setTimeout(resolve, ms)
  })
}

/**
 * In-memory provider for previewing the storefront before the REST surface is
 * wired in. It is intentionally labelled as mock data; the components still
 * render the real loading / error / empty states around it.
 */
export function createMockProvider(): MarketProvider {
  const MOCK_LIST_DELAY_MS = 180
  const MOCK_DETAIL_DELAY_MS = 120
  return {
    async list(slot: MarketSlot | null, q: string): Promise<MarketItem[]> {
      await delay(MOCK_LIST_DELAY_MS)
      const needle = q.trim().toLowerCase()
      return MOCK_ITEMS.filter((item) => {
        if (slot !== null && item.slot !== slot) return false
        if (!needle) return true
        return (
          item.title.toLowerCase().includes(needle) ||
          item.summary.toLowerCase().includes(needle)
        )
      }).map(cloneItem)
    },
    async detail(id: string): Promise<MarketItem> {
      await delay(MOCK_DETAIL_DELAY_MS)
      const found = MOCK_ITEMS.find((item) => item.id === id)
      if (!found) throw new MarketRequestError(t('market.detail.unavailable'), 404)
      return cloneItem(found)
    },
  }
}

export default createHttpProvider
