import { describe, expect, it, vi } from 'vitest'
import type { LicenseStatus } from '@/platform'
import {
  LicenseMarketError,
  downloadPrivateAsset,
  readPrivateAssets,
  type LicenseMarketAsset,
  type LicenseMarketTransport,
} from './licenseMarket'

const privateAsset: LicenseMarketAsset = {
  id: 'private-pack',
  name: 'Private Pack',
  description: 'Constructed private asset used to prove the client gate is not empty.',
  version: '1.0.0',
  filename: 'private-pack.zip',
  visibility: 'private',
}

function status(features: string[], state: LicenseStatus['state'] = 'active'): LicenseStatus {
  return {
    buildChannel: 'public',
    state,
    features,
    supportCommercial: 'not_integrated',
  }
}

function transport(overrides: Partial<LicenseMarketTransport> = {}): LicenseMarketTransport {
  return {
    getStatus: vi.fn(async () => status(['market.private.read', 'market.private.download'])),
    listAssets: vi.fn(async () => [privateAsset]),
    downloadAsset: vi.fn(async () => ({ id: privateAsset.id, contentBase64: 'cHJpdmF0ZQ' })),
    ...overrides,
  }
}

async function rejectionCode(promise: Promise<unknown>): Promise<string> {
  try {
    await promise
  } catch (error) {
    expect(error).toBeInstanceOf(LicenseMarketError)
    return (error as LicenseMarketError).code
  }
  throw new Error('Expected the private asset operation to be rejected')
}

describe('licenseMarket direct client gates', () => {
  it('rejects a constructed private asset before any request when entitlement is absent', async () => {
    const listAssets = vi.fn(async () => [privateAsset])
    const client = transport({
      getStatus: vi.fn(async () => status([])),
      listAssets,
    })

    await expect(rejectionCode(readPrivateAssets(client))).resolves.toBe('ENTITLEMENT_REQUIRED')
    expect(listAssets).not.toHaveBeenCalled()
  })

  it('allows the same private asset when entitlement contains market.private.read', async () => {
    const listAssets = vi.fn(async () => [
      { ...privateAsset, id: 'public-pack', visibility: 'public' as const },
      privateAsset,
    ])
    const client = transport({ listAssets })

    await expect(readPrivateAssets(client)).resolves.toEqual([privateAsset])
    expect(listAssets).toHaveBeenCalledTimes(1)
  })

  it('reports network failure separately from missing entitlement', async () => {
    const client = transport({
      listAssets: vi.fn(async () => {
        throw new TypeError('fetch failed')
      }),
    })

    await expect(rejectionCode(readPrivateAssets(client))).resolves.toBe('NETWORK_UNAVAILABLE')
  })

  it('requires organization.workspace in addition to private read for organization assets', async () => {
    const organizationAsset = { ...privateAsset, visibility: 'organization' as const }
    const listAssets = vi.fn(async () => [organizationAsset])
    const client = transport({ listAssets })

    await expect(rejectionCode(readPrivateAssets(client))).resolves.toBe('ENTITLEMENT_REQUIRED')
    const allowed = transport({
      getStatus: vi.fn(async () => status(['market.private.read', 'organization.workspace'])),
      listAssets,
    })
    await expect(readPrivateAssets(allowed)).resolves.toEqual([organizationAsset])
  })

  it('gates private downloads locally and only invokes transport with both download features', async () => {
    const downloadAsset = vi.fn(async () => ({ id: privateAsset.id, contentBase64: 'cHJpdmF0ZQ' }))
    const denied = transport({
      getStatus: vi.fn(async () => status(['market.private.read'])),
      downloadAsset,
    })
    await expect(rejectionCode(downloadPrivateAsset(privateAsset, denied))).resolves.toBe('ENTITLEMENT_REQUIRED')
    expect(downloadAsset).not.toHaveBeenCalled()

    const allowed = transport({ downloadAsset })
    await expect(downloadPrivateAsset(privateAsset, allowed)).resolves.toEqual({
      id: privateAsset.id,
      contentBase64: 'cHJpdmF0ZQ',
    })
    expect(downloadAsset).toHaveBeenCalledWith(privateAsset.id)
  })

  it('makes zero asset network calls on both denied read and denied download paths', async () => {
    const listAssets = vi.fn(async () => [privateAsset])
    const downloadAsset = vi.fn(async () => ({ id: privateAsset.id, contentBase64: 'cHJpdmF0ZQ' }))
    const client = transport({
      getStatus: vi.fn(async () => status([])),
      listAssets,
      downloadAsset,
    })

    await expect(rejectionCode(readPrivateAssets(client))).resolves.toBe('ENTITLEMENT_REQUIRED')
    await expect(rejectionCode(downloadPrivateAsset(privateAsset, client))).resolves.toBe('ENTITLEMENT_REQUIRED')
    expect(listAssets).toHaveBeenCalledTimes(0)
    expect(downloadAsset).toHaveBeenCalledTimes(0)
  })
})
