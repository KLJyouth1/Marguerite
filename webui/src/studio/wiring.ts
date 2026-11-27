/**
 * 画布接线（wiring）：「谁的首帧来自谁的画面」。
 *
 * 这里不引入任何新的连线存储 —— 一条线必须对应一个真实的首帧，否则不许画：
 *  - 抽帧接口把来源素材记在 `lineage.sourceAssetId`，把目标镜头记在 `lineage.shotId`；
 *  - 「设为首帧」直接写 `shot.firstFrameAssetId`。
 * 所以线是项目数据的投影：数据被清掉，线自己就消失，不会出现「画着连着、其实没接」的孤儿线。
 *
 * 端口语义只有一个方向：从「输出」（镜头的末帧 / 素材的画面）接到「输入」（镜头的首帧）。
 */
import type { Asset, CanvasNode, Shot, StudioProject } from './model'

export type WireSource =
  | { kind: 'shot'; shotId: string; assetId: string }
  | { kind: 'asset'; assetId: string }

export interface FirstFrameLink {
  id: string
  toShotId: string
  source: { kind: 'shot'; shotId: string } | { kind: 'asset'; assetId: string }
  /** last_frame：从另一镜的画面抽末帧接过来；image：直接拿一张图当首帧。 */
  via: 'last_frame' | 'image'
}

/** 镜头用于出画的素材：导演选定的成片优先，没有就取该镜最新的一条视频。 */
export function clipForShot(project: StudioProject, shot: Shot): Asset | null {
  const own = project.assets.filter(
    asset => asset.lineage?.shotId === shot.id && asset.kind === 'video',
  )
  const selected = own.find(asset => asset.id === shot.selectedClipAssetId)
  if (selected) return selected
  return [...own].sort((a, b) => b.createdAt.localeCompare(a.createdAt))[0] || null
}

/** 逐镜反推首帧来源；首帧资产被删掉的坏引用不产生线。 */
export function firstFrameLinks(project: StudioProject): FirstFrameLink[] {
  const assets = new Map(project.assets.map(asset => [asset.id, asset]))
  const links: FirstFrameLink[] = []
  for (const shot of project.shots) {
    const first = shot.firstFrameAssetId ? assets.get(shot.firstFrameAssetId) : undefined
    if (!first) continue
    const sourceId = first.lineage?.sourceAssetId || first.lineage?.parentAssetId
    const origin = sourceId ? assets.get(sourceId) : undefined
    const fromShotId = (origin ?? first).lineage?.shotId
    if (fromShotId && fromShotId !== shot.id) {
      links.push({
        id: `first-${shot.id}`,
        toShotId: shot.id,
        source: { kind: 'shot', shotId: fromShotId },
        via: origin ? 'last_frame' : 'image',
      })
    } else {
      links.push({
        id: `first-${shot.id}`,
        toShotId: shot.id,
        source: { kind: 'asset', assetId: (origin ?? first).id },
        via: 'image',
      })
    }
  }
  return links
}

/**
 * 从某个画布节点往外接线时，真正会被拿去当首帧的那份素材。
 * 没有可用画面返回 null —— 对应的输出口应当置灰，而不是画一条连不上的线。
 */
export function wireSourceOf(project: StudioProject, node: CanvasNode): WireSource | null {
  if (node.kind === 'shot') {
    const shot = project.shots.find(item => item.id === node.refId)
    if (!shot) return null
    const clip = clipForShot(project, shot)
    if (clip) return { kind: 'shot', shotId: shot.id, assetId: clip.id }
    const still = project.assets.find(
      asset => asset.lineage?.shotId === shot.id && asset.kind === 'image',
    )
    return still ? { kind: 'shot', shotId: shot.id, assetId: still.id } : null
  }
  if (node.kind === 'asset') {
    const asset = project.assets.find(item => item.id === node.refId)
    return asset && (asset.kind === 'image' || asset.kind === 'video')
      ? { kind: 'asset', assetId: asset.id }
      : null
  }
  return null
}

/** 镜头不能把自己的末帧接成自己的首帧；其余目标都允许。 */
export function canWire(source: WireSource | null, targetShotId: string | null): boolean {
  if (!source || !targetShotId) return false
  if (source.kind === 'shot') return source.shotId !== targetShotId
  return true
}
