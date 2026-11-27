import { describe, expect, it } from 'vitest'
import { canWire, clipForShot, firstFrameLinks, wireSourceOf } from './wiring'
import { createProject, normalizeProject, type Asset, type StudioProject } from './model'

function fixture(): StudioProject {
  const project = normalizeProject(createProject('p'))
  const [first] = project.shots
  project.shots = ['sh_a', 'sh_b', 'sh_c'].map((id, i) => ({ ...first, id, index: i + 1 }))
  project.scenes[0].shotIds = project.shots.map(shot => shot.id)
  const base = project.assets[0] || ({} as Asset)
  const asset = (patch: Partial<Asset>): Asset => ({
    ...base,
    id: 'as_x',
    kind: 'video',
    name: 'clip',
    relPath: 'p/assets/x.mp4',
    bytes: 1,
    sha256: 'x',
    createdAt: '2026-01-01T00:00:00Z',
    origin: 'generation',
    tags: [],
    text: '',
    lineage: {},
    ...patch,
  })
  project.assets = [
    asset({ id: 'clip_a', lineage: { shotId: 'sh_a' } }),
    asset({ id: 'clip_b', lineage: { shotId: 'sh_b' } }),
    asset({ id: 'frame_ab', kind: 'image', lineage: { shotId: 'sh_b', sourceAssetId: 'clip_a' } }),
    asset({ id: 'still_c', kind: 'image', lineage: { shotId: 'sh_c' } }),
    asset({ id: 'upload', kind: 'image', lineage: {} }),
  ]
  project.canvas = {
    nodes: [
      { id: 'n_a', kind: 'shot', refId: 'sh_a', x: 0, y: 0, w: 220, h: 140 },
      { id: 'n_upload', kind: 'asset', refId: 'upload', x: 0, y: 200, w: 220, h: 140 },
    ],
    viewport: { x: 0, y: 0, zoom: 1 },
  }
  return project
}

describe('firstFrameLinks 接线由数据反推', () => {
  it('抽帧接过来的首帧画成「来源镜头 → 目标镜头」', () => {
    const project = fixture()
    project.shots[1].firstFrameAssetId = 'frame_ab'
    expect(firstFrameLinks(project)).toEqual([
      {
        id: 'first-sh_b',
        toShotId: 'sh_b',
        source: { kind: 'shot', shotId: 'sh_a' },
        via: 'last_frame',
      },
    ])
  })

  it('直接指定的图若属于另一镜，仍画成镜头之间的线', () => {
    const project = fixture()
    project.shots[1].firstFrameAssetId = 'still_c'
    const [link] = firstFrameLinks(project)
    expect(link.source).toEqual({ kind: 'shot', shotId: 'sh_c' })
    expect(link.via).toBe('image')
  })

  it('不属于任何镜头的图只能从素材节点出线', () => {
    const project = fixture()
    project.shots[0].firstFrameAssetId = 'upload'
    expect(firstFrameLinks(project)).toEqual([
      { id: 'first-sh_a', toShotId: 'sh_a', source: { kind: 'asset', assetId: 'upload' }, via: 'image' },
    ])
  })

  it('没有首帧、或首帧资产已被删除，都不产生线', () => {
    const project = fixture()
    expect(firstFrameLinks(project)).toEqual([])
    project.shots[2].firstFrameAssetId = 'as_ghost'
    expect(firstFrameLinks(project)).toEqual([])
  })
})

describe('wireSourceOf / canWire 端口可用性', () => {
  it('镜头优先给出选定的成片', () => {
    const project = fixture()
    project.shots[0].selectedClipAssetId = 'clip_a'
    expect(wireSourceOf(project, project.canvas.nodes[0])).toEqual({
      kind: 'shot',
      shotId: 'sh_a',
      assetId: 'clip_a',
    })
  })

  it('没有成片时退到该镜的静帧，两者都没有就不能接线', () => {
    const project = fixture()
    project.assets = project.assets.filter(asset => asset.id !== 'clip_a')
    expect(wireSourceOf(project, project.canvas.nodes[0])).toBeNull()
    project.assets.push({
      ...project.assets[0],
      id: 'still_a',
      kind: 'image',
      lineage: { shotId: 'sh_a' },
    })
    expect(wireSourceOf(project, project.canvas.nodes[0])?.assetId).toBe('still_a')
  })

  it('素材节点只有图片和视频能出线', () => {
    const project = fixture()
    const node = project.canvas.nodes[1]
    expect(wireSourceOf(project, node)).toEqual({ kind: 'asset', assetId: 'upload' })
    project.assets[4].kind = 'audio'
    expect(wireSourceOf(project, node)).toBeNull()
  })

  it('镜头不能接到自己，素材可以接到任何镜头', () => {
    expect(canWire({ kind: 'shot', shotId: 'sh_a', assetId: 'clip_a' }, 'sh_a')).toBe(false)
    expect(canWire({ kind: 'shot', shotId: 'sh_a', assetId: 'clip_a' }, 'sh_b')).toBe(true)
    expect(canWire({ kind: 'asset', assetId: 'upload' }, 'sh_a')).toBe(true)
    expect(canWire(null, 'sh_a')).toBe(false)
    expect(canWire({ kind: 'asset', assetId: 'upload' }, null)).toBe(false)
  })

  it('clipForShot 取选定成片，否则取最新视频', () => {
    const project = fixture()
    project.shots[1].selectedClipAssetId = 'clip_b'
    expect(clipForShot(project, project.shots[1])?.id).toBe('clip_b')
    expect(clipForShot(project, project.shots[2])).toBeNull()
  })
})
