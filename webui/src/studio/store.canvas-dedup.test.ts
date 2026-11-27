// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { useStudioStore } from './store'
import { createProject, layoutShotNodes, normalizeProject, type CanvasNode } from './model'

function assetNode(id: string, refId: string, z: number): CanvasNode {
  return { id, kind: 'asset', refId, x: 300, y: 40, w: 220, h: 140, z }
}

describe('studio 画布节点去重（ensureCanvas 不翻倍资产）', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  it('画布已有资产节点时补齐镜头节点，资产节点不被重复追加', () => {
    const store = useStudioStore()
    const project = normalizeProject(createProject('p'))
    project.canvas = {
      nodes: [assetNode('cn_a1', 'a1', 1), assetNode('cn_a2', 'a2', 2)],
      viewport: { x: 0, y: 0, zoom: 1 },
    }
    store.project = project

    store.addScene()

    const nodes = store.project!.canvas.nodes
    const shotNodes = nodes.filter((n) => n.kind === 'shot')
    const assetNodes = nodes.filter((n) => n.kind === 'asset')
    expect(shotNodes.length).toBe(project.shots.length)
    expect(assetNodes.length).toBe(2)
    expect(nodes.length).toBe(project.shots.length + 2)
    expect(new Set(assetNodes.map((n) => n.id)).size).toBe(2)
  })

  it('layoutShotNodes 反复调用资产节点数恒定（幂等）', () => {
    const project = normalizeProject(createProject('p'))
    project.canvas = {
      nodes: [assetNode('cn_a1', 'a1', 1)],
      viewport: { x: 0, y: 0, zoom: 1 },
    }
    const once = layoutShotNodes(project)
    project.canvas = { nodes: once, viewport: { x: 0, y: 0, zoom: 1 } }
    const twice = layoutShotNodes(project)
    expect(twice.filter((n) => n.kind === 'asset').length).toBe(1)
    expect(twice.filter((n) => n.kind === 'shot').length).toBe(project.shots.length)
  })
})