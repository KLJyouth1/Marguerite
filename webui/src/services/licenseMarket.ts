import { usePlatform, type LicenseDownloadResult, type LicenseStatus } from '@/platform'

export type LicenseMarketErrorCode =
  | 'ENTITLEMENT_REQUIRED'
  | 'NETWORK_UNAVAILABLE'
  | 'LICENSE_UNAVAILABLE'
  | 'NOT_APPLICABLE'
  | 'ASSET_RESPONSE_INVALID'
  | 'ASSET_NOT_PRIVATE'
  | string

export class LicenseMarketError extends Error {
  readonly code: LicenseMarketErrorCode

  constructor(code: LicenseMarketErrorCode, message: string) {
    super(message)
    this.name = 'LicenseMarketError'
    this.code = code
  }
}

export interface LicenseMarketAsset {
  id: string
  name: string
  description?: string
  version?: string
  filename?: string
  visibility: 'private' | 'organization'
}

export interface LicenseMarketTransport {
  getStatus(): Promise<LicenseStatus>
  listAssets(): Promise<unknown>
  downloadAsset(assetId: string): Promise<LicenseDownloadResult>
}

function defaultTransport(): LicenseMarketTransport {
  const api = usePlatform().license
  return {
    getStatus: () => api.getStatus(),
    listAssets: () => {
      if (!api.assetsList) {
        throw new LicenseMarketError('NOT_APPLICABLE', 'This build has no private asset command.')
      }
      return api.assetsList()
    },
    downloadAsset: (assetId: string) => {
      if (!api.assetDownload) {
        throw new LicenseMarketError('NOT_APPLICABLE', 'This build has no private asset command.')
      }
      return api.assetDownload(assetId)
    },
  }
}

function errorDetails(error: unknown): { code?: string; message: string } {
  const fallback = 'Private asset request failed.'
  if (error && typeof error === 'object') {
    const raw = error as { code?: unknown; message?: unknown }
    return {
      code: typeof raw.code === 'string' && raw.code.trim() ? raw.code : undefined,
      message: typeof raw.message === 'string' && raw.message.trim() ? raw.message : fallback,
    }
  }
  return { message: typeof error === 'string' && error.trim() ? error : fallback }
}

function requestError(error: unknown): LicenseMarketError {
  if (error instanceof LicenseMarketError) return error
  const { code, message } = errorDetails(error)
  if (code === 'ASSET_ENTITLEMENT_REQUIRED' || code === 'ASSET_FEATURE_REQUIRED') {
    return new LicenseMarketError('ENTITLEMENT_REQUIRED', message)
  }
  if (code) return new LicenseMarketError(code, message)
  return new LicenseMarketError('NETWORK_UNAVAILABLE', message)
}

async function licenseStatus(client: LicenseMarketTransport): Promise<LicenseStatus> {
  try {
    return await client.getStatus()
  } catch (error) {
    throw requestError(error)
  }
}

function requireFeature(status: LicenseStatus, feature: string): void {
  if (status.buildChannel === 'internal' || status.state === 'internal_unrestricted') {
    throw new LicenseMarketError('NOT_APPLICABLE', 'Private asset commands are not part of internal builds.')
  }
  if (status.state === 'unavailable') {
    throw new LicenseMarketError('LICENSE_UNAVAILABLE', 'License status is unavailable on this host.')
  }
  const usable = status.state === 'active' || status.state === 'offline_grace'
  if (!usable || !status.features.includes(feature)) {
    throw new LicenseMarketError('ENTITLEMENT_REQUIRED', `Missing entitlement feature: ${feature}`)
  }
}

function parsePrivateAssets(payload: unknown, status: LicenseStatus): LicenseMarketAsset[] {
  const rows = Array.isArray(payload)
    ? payload
    : payload && typeof payload === 'object' && Array.isArray((payload as { assets?: unknown }).assets)
      ? (payload as { assets: unknown[] }).assets
      : null
  if (!rows) throw new LicenseMarketError('ASSET_RESPONSE_INVALID', 'Asset list must be an array.')

  const assets: LicenseMarketAsset[] = []
  for (const row of rows) {
    if (!row || typeof row !== 'object') {
      throw new LicenseMarketError('ASSET_RESPONSE_INVALID', 'Asset entry must be an object.')
    }
    const raw = row as Record<string, unknown>
    if (typeof raw.id !== 'string' || !raw.id || typeof raw.name !== 'string') {
      throw new LicenseMarketError('ASSET_RESPONSE_INVALID', 'Asset id and name are required.')
    }
    const visibility = raw.visibility ?? 'public'
    if (visibility !== 'public' && visibility !== 'private' && visibility !== 'organization') {
      throw new LicenseMarketError('ASSET_RESPONSE_INVALID', 'Asset visibility is invalid.')
    }
    if (visibility === 'public') continue
    if (visibility === 'organization') requireFeature(status, 'organization.workspace')
    assets.push({
      id: raw.id,
      name: raw.name,
      ...(typeof raw.description === 'string' ? { description: raw.description } : {}),
      ...(typeof raw.version === 'string' ? { version: raw.version } : {}),
      ...(typeof raw.filename === 'string' ? { filename: raw.filename } : {}),
      visibility,
    })
  }
  return assets
}

export async function readPrivateAssets(
  client: LicenseMarketTransport = defaultTransport(),
): Promise<LicenseMarketAsset[]> {
  const status = await licenseStatus(client)
  requireFeature(status, 'market.private.read')
  try {
    return parsePrivateAssets(await client.listAssets(), status)
  } catch (error) {
    throw requestError(error)
  }
}

export async function downloadPrivateAsset(
  asset: LicenseMarketAsset,
  client: LicenseMarketTransport = defaultTransport(),
): Promise<LicenseDownloadResult> {
  if (asset.visibility !== 'private' && asset.visibility !== 'organization') {
    throw new LicenseMarketError('ASSET_NOT_PRIVATE', 'This download path only accepts private assets.')
  }
  const status = await licenseStatus(client)
  requireFeature(status, 'market.private.read')
  requireFeature(status, 'market.private.download')
  if (asset.visibility === 'organization') requireFeature(status, 'organization.workspace')
  try {
    return await client.downloadAsset(asset.id)
  } catch (error) {
    throw requestError(error)
  }
}
