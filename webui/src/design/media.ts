import { authHeaders } from '@/studio/api'

const createdBlobUrls = new Set<string>()

export function parseStudioAssetRef(value: string): { projectId: string; assetId: string } | null {
  const match = /^studio:\/\/([^/?#@\s]+)\/([^/?#@\s]+)$/.exec(value)
  return match ? { projectId: match[1], assetId: match[2] } : null
}

export async function resolveLayerMedia(imageUrl: string): Promise<string> {
  const reference = parseStudioAssetRef(imageUrl)
  if (!reference) return imageUrl
  const path = `/api/studio/media/${encodeURIComponent(reference.projectId)}/${encodeURIComponent(reference.assetId)}`
  const response = await fetch(path, {
    credentials: 'same-origin',
    headers: authHeaders(),
  })
  if (!response.ok) throw new Error(`Studio media ${response.status}: ${path}`)
  const url = URL.createObjectURL(await response.blob())
  createdBlobUrls.add(url)
  return url
}

export function releaseLayerMedia(source: string): void {
  if (!createdBlobUrls.delete(source)) return
  URL.revokeObjectURL(source)
}
