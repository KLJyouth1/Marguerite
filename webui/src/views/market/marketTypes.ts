/**
 * Shared types for the market storefront.
 *
 * Field names mirror `server/app/marketplace/service.py` (`product_view`,
 * `tier_view`, `version_view`) so an injected provider can pass backend
 * payloads through with minimal mapping.
 *
 * `rating` / `rating_count` are nullable on purpose: the current marketplace
 * backend has no rating endpoint. The card renders an explicit "no ratings yet"
 * slot instead of inventing a score.
 */

export type MarketSlot =
  | 'skill'
  | 'tool'
  | 'mcp'
  | 'agent'
  | 'agent_team'
  | 'connector'
  | 'theme'
  | 'desktop_build'
  | 'desktop_source'

/** The exact nine values accepted by `ProductCreateInput.slot` on the server. */
export const MARKET_SLOTS: readonly MarketSlot[] = [
  'skill',
  'tool',
  'mcp',
  'agent',
  'agent_team',
  'connector',
  'theme',
  'desktop_build',
  'desktop_source',
]

export function isMarketSlot(value: unknown): value is MarketSlot {
  return MARKET_SLOTS.some((slot) => slot === value)
}

export type MarketLicenseMode = 'official' | 'third_party'
export type MarketLicenseScope = 'personal' | 'team' | 'enterprise'
export type MarketWatermarkLevel = 'none' | 'standard' | 'aggressive'
export type MarketPerkKind = 'consumable' | 'entitlement'

export interface MarketPerk {
  id: string
  kind: MarketPerkKind
  code: string
  name: string
  quantity: number
  validity_days: number
  note: string
}

export interface MarketTier {
  id: string
  code: string
  name: string
  price_cents: number
  /** Convenience mirror of `price_cents / 100` returned by the backend. */
  price: number
  currency: string
  license_scope: MarketLicenseScope
  seats: number
  max_devices: number
  transferable: boolean
  resale_allowed: boolean
  share_bps: number
  features: string[]
  model_grants: string[]
  offline_grace_seconds: number
  watermark_level: MarketWatermarkLevel
  perks: MarketPerk[]
}

export interface MarketVersion {
  id: string
  version: string
  filename: string
  size: number
  sha256: string
  changelog: string
  min_client: string
  scan_status: string
  created_at: string
}

export interface MarketItem {
  id: string
  author_id: string
  author_name: string
  slot: MarketSlot
  title: string
  summary: string
  license_mode: MarketLicenseMode
  /** Server lifecycle status (`published`, `delisted`, …); kept open-ended. */
  status: string
  current_version: string | null
  version: MarketVersion | null
  /** Present on `GET /api/market/products/{id}` only. */
  versions: MarketVersion[]
  /** Present on `GET /api/market/products/{id}` only. */
  tiers: MarketTier[]
  /** Present on `GET /api/market/catalog` only. */
  min_price_cents: number | null
  /** Present on `GET /api/market/catalog` only. */
  tier_count: number | null
  rating: number | null
  rating_count: number | null
  published_at: string | null
  created_at: string | null
  updated_at: string | null
}

/**
 * Formats a minor-unit amount for display. Returns `null` when the product has
 * no tiers (catalog `min_price_cents` is SQL `NULL`), so callers can render an
 * explicit pending state rather than a fake `0`.
 */
export function formatMarketPrice(
  cents: number | null | undefined,
  currency: string = 'CNY',
): string | null {
  if (typeof cents !== 'number' || !Number.isFinite(cents)) return null
  try {
    return new Intl.NumberFormat(undefined, {
      style: 'currency',
      currency,
      currencyDisplay: 'narrowSymbol',
    }).format(cents / 100)
  } catch {
    console.warn('[F10] swallowed error at webui/src/views/market/marketTypes.ts:132')
    return `${(cents / 100).toFixed(2)} ${currency}`
  }
}
