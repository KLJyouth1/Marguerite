import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { useDesignStore } from './store'
import type { DesignOp } from './types'

/**
 * store 层测试：op 提交路径 / 乐观渲染与回滚 / 光标锚定 / 软锁提示。
 *
 * 用 vi.mock 掉 REST 层，`pollOps` 返回一个永不 resolve 的 Promise（长轮询在真实
 * 环境里就是这样挂着的），所以整条链路除网络外全部真跑：DesignSync 打时间戳、
 * 乐观 ingest、16ms 合并提交、拒绝回滚。
 */
const api = vi.hoisted(() => ({
  listDocs: vi.fn(),
  createDoc: vi.fn(),
  getDoc: vi.fn(),
  appendOps: vi.fn(),
  pollOps: vi.fn(),
  join: vi.fn(),
  sendPresence: vi.fn(),
  getPresence: vi.fn(),
  lifecycle: vi.fn(),
  agentCommand: vi.fn(),
  listVersions: vi.fn(),
  createVersion: vi.fn(),
  exportTokens: vi.fn(),
}))

vi.mock('./api', () => ({ designApi: api }))

const ARTBOARD: DesignOp = {
  id: 'seed:1',
  actor: 'seed',
  clock: 1,
  k: 'ab',
  aid: 'artboard:main',
  path: 'name',
  value: '主画板',
}

async function boot() {
  api.listDocs.mockResolvedValue({
    ok: true,
    docs: [{ id: 'doc-1', title: '测试稿', rev: 1, updatedAt: '', actors: 1 }],
  })
  api.getDoc.mockResolvedValue({
    ok: true,
    doc: {
      schemaVersion: 1,
      id: 'doc-1',
      title: '测试稿',
      createdAt: '',
      updatedAt: '',
      rev: 1,
      lamport: 1,
      actors: {},
    },
    ops: [ARTBOARD],
  })
  api.join.mockImplementation(async (_docId: string, payload: { id: string; label?: string; kind?: string; level?: number }) => ({
    ok: true,
    actor: {
      id: payload.id,
      label: payload.label,
      kind: payload.kind ?? 'human',
      level: payload.level ?? 0,
      status: 'active',
    },
  }))
  api.pollOps.mockImplementation(() => new Promise(() => {}))
  api.getPresence.mockResolvedValue({ ok: true, serverTime: 0, presence: [], actors: [], rev: 1 })
  api.listVersions.mockResolvedValue({ ok: true, versions: [] })
  api.sendPresence.mockResolvedValue({ ok: true, presence: {} as never, serverTime: 0 })
  api.appendOps.mockResolvedValue({ ok: true, accepted: [], rev: 1 })

  const store = useDesignStore()
  await store.open('doc-1')
  return store
}

function opsFor(store: Awaited<ReturnType<typeof boot>>, lid: string): DesignOp[] {
  return store.crdt.allOps().filter((op) => ('lid' in op ? op.lid === lid : false))
}

describe('design store · 画板与 op 提交路径', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.clearAllMocks()
  })

  it('新建图层立刻出现在画布（乐观渲染），并落到画板子节点里', async () => {
    const store = await boot()
    try {
      const id = store.addLayer('rect', { x: 12, y: 34, width: 50, height: 60 })

      // 乐观：还没等服务端回执，本地副本就有了。
      const layer = store.doc.value.layers.get(id)
      expect(layer).toBeTruthy()
      expect(layer?.x).toBe(12)
      expect(layer?.parent).toBe('artboard:main')
      expect(store.doc.value.children.get('artboard:main')).toContain(id)

      const ins = store.crdt.allOps().find((op) => op.k === 'ins' && op.layer.id === id)
      expect(ins?.actor).toBe(store.selfId)
      expect(ins?.id.startsWith(`${store.selfId}:`)).toBe(true)
      expect(store.undoStack.value).toHaveLength(1)
      expect(store.selection.value).toEqual([id])
    } finally {
      store.close()
    }
  })

  it('Studio 资产引用使用稳定 id，重复打开不产生重复图层或 token URL', async () => {
    const store = await boot()
    try {
      const input = { projectId: 'st_1', assetId: 'as_1', name: '镜头', kind: 'image' as const }
      const first = store.addStudioReference(input)
      const second = store.addStudioReference(input)

      expect(first).toBe('ref:studio:st_1:as_1')
      expect(second).toBe(first)
      expect(store.selection.value).toEqual([first])
      expect(store.doc.value.layers.get(first)).toMatchObject({
        kind: 'image',
        name: '镜头',
        imageUrl: 'studio://st_1/as_1',
      })
      expect(store.crdt.allOps().filter(op => op.k === 'ins')).toHaveLength(1)
      expect(JSON.stringify(store.crdt.allOps())).not.toContain('token=')
    } finally {
      store.close()
    }
  })

  it('非图片 Studio 资产生成真实引用卡，不伪造缩略图', async () => {
    const store = await boot()
    try {
      const id = store.addStudioReference({ projectId: 'st_1', assetId: 'as_video', name: '镜头', kind: 'video' })

      expect(id).toBe('ref:studio:st_1:as_video')
      expect(store.doc.value.layers.get(id)).toMatchObject({ kind: 'text', name: '镜头' })
      expect(store.doc.value.layers.get(id)?.text).toContain('镜头')
      expect(store.doc.value.layers.get(id)?.text).toContain('video')
      expect(store.doc.value.layers.get(id)?.imageUrl).toBeUndefined()
    } finally {
      store.close()
    }
  })

  it('改属性 / 拖动 / 调整尺寸都产生字段级 set op，且本地立即生效', async () => {
    const store = await boot()
    try {
      const id = store.addLayer('rect', { x: 0, y: 0, width: 100, height: 100 })
      store.patchLayer(id, 'fill', 'warn')
      expect(store.doc.value.layers.get(id)?.fill).toBe('warn')

      store.moveLayers([{ lid: id, x: 40, y: 80 }])
      store.resizeLayer(id, { x: 40, y: 80, width: 200, height: 120 })

      const sets = opsFor(store, id).filter((op) => op.k === 'set')
      const paths = sets.map((op) => (op.k === 'set' ? op.path : ''))
      expect(paths).toContain('fill')
      expect(paths).toContain('x')
      expect(paths).toContain('y')
      expect(paths).toContain('width')
      expect(paths).toContain('height')
      const layer = store.doc.value.layers.get(id)
      expect([layer?.x, layer?.y, layer?.width, layer?.height]).toEqual([40, 80, 200, 120])
    } finally {
      store.close()
    }
  })

  it('文本块走 tins/tdel 最小 diff，不是整段 set', async () => {
    const store = await boot()
    try {
      const id = store.addLayer('text', { x: 0, y: 0, width: 240, height: 40 }, { text: 'ab' })
      expect(store.doc.value.layers.get(id)?.text).toBe('ab')

      store.beginTextEdit(id)
      store.updateTextEdit('ac')
      store.endTextEdit()
      expect(store.doc.value.layers.get(id)?.text).toBe('ac')

      const kinds = opsFor(store, id).map((op) => op.k)
      expect(kinds).toContain('tins')
      expect(kinds).toContain('tdel')
      // 文本内容不允许走 set path=text（服务端会 400）。
      expect(opsFor(store, id).some((op) => op.k === 'set' && op.path === 'text')).toBe(false)

      const tdel = opsFor(store, id).find((op) => op.k === 'tdel')
      expect(tdel && tdel.k === 'tdel' ? tdel.ids : []).toHaveLength(1)
    } finally {
      store.close()
    }
  })

  it('撤销/重做：撤销只回退我自己的 op，重做能回来', async () => {
    const store = await boot()
    try {
      const id = store.addLayer('rect', { x: 0, y: 0, width: 10, height: 10 })
      store.patchLayer(id, 'x', 99)
      expect(store.doc.value.layers.get(id)?.x).toBe(99)

      store.undo()
      expect(store.doc.value.layers.get(id)?.x).toBe(0)
      expect(store.doc.value.layers.has(id)).toBe(true)
      expect(store.redoStack.value).toHaveLength(1)

      store.redo()
      expect(store.doc.value.layers.get(id)?.x).toBe(99)

      store.undo()
      store.undo()
      expect(store.doc.value.layers.has(id)).toBe(false)
    } finally {
      store.close()
    }
  })
})

describe('design store · 乐观渲染与回滚', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.clearAllMocks()
  })

  it('服务端 409 拒绝：乐观图层被回滚，原因写进 rejectedOps', async () => {
    const store = await boot()
    try {
      api.appendOps.mockRejectedValue(Object.assign(new Error('智能体已被暂停'), { status: 409 }))
      const id = store.addLayer('rect', { x: 1, y: 2, width: 3, height: 4 })
      expect(store.doc.value.layers.has(id)).toBe(true) // 先乐观显示

      await vi.advanceTimersByTimeAsync(40)
      expect(store.doc.value.layers.has(id)).toBe(false) // 被拒后回滚
      expect(store.crdt.allOps().some((op) => op.k === 'ins' && op.layer.id === id)).toBe(false)
      expect(store.rejectedOps.value).toHaveLength(1)
      expect(store.rejectedOps.value[0].reason).toContain('暂停')
      expect(store.rejectedOps.value[0].lids).toContain(id)
      expect(store.lastError.value).toContain('暂停')
    } finally {
      store.close()
    }
  })

  it('网络失败不滚：op 留在本地等重试（断线不丢改动）', async () => {
    const store = await boot()
    try {
      api.appendOps.mockRejectedValue(Object.assign(new Error('network down'), { status: 0 }))
      const id = store.addLayer('rect', { x: 5, y: 6, width: 7, height: 8 })

      await vi.advanceTimersByTimeAsync(40)
      expect(store.doc.value.layers.has(id)).toBe(true)
      expect(store.rejectedOps.value).toHaveLength(0)
      expect(store.syncState.value).toBe('offline')
    } finally {
      store.close()
    }
  })
})

describe('design store · document lifecycle', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    useDesignStore().close()
    vi.useRealTimers()
    vi.clearAllMocks()
  })

  function doc(id: string) {
    return {
      ok: true,
      doc: { schemaVersion: 1, id, title: id, createdAt: '', updatedAt: '', rev: 1, lamport: 1, actors: {} },
      ops: [ARTBOARD],
    }
  }

  it('does not restart sync when close happens while open is awaiting the listing', async () => {
    let resolveListing!: (value: { ok: boolean; docs: Array<Record<string, unknown>> }) => void
    api.listDocs.mockImplementationOnce(() => new Promise(resolve => { resolveListing = resolve }))
    api.getDoc.mockResolvedValue(doc('doc-old'))
    const store = useDesignStore()

    const opening = store.open('doc-old')
    store.close()
    resolveListing({ ok: true, docs: [{ id: 'doc-old' }] })
    await opening

    expect(api.join).not.toHaveBeenCalled()
    expect(store.syncState.value).toBe('offline')
  })

  it('ignores an older open that finishes after a newer document', async () => {
    let resolveListing!: (value: { ok: boolean; docs: Array<Record<string, unknown>> }) => void
    api.listDocs.mockImplementationOnce(() => new Promise(resolve => { resolveListing = resolve }))
      .mockResolvedValueOnce({ ok: true, docs: [{ id: 'doc-new' }] })
    api.getDoc.mockImplementation(async (id: string) => doc(id))
    const store = useDesignStore()

    const older = store.open('doc-old')
    await store.open('doc-new')
    resolveListing({ ok: true, docs: [{ id: 'doc-old' }] })
    await older

    expect(store.meta.value?.id).toBe('doc-new')
    expect(api.join).toHaveBeenCalledTimes(1)
    expect(api.join).toHaveBeenCalledWith('doc-new', expect.anything())
  })

  it('does not carry CRDT operations into a newly opened document', async () => {
    const store = await boot()
    const oldLayer = store.addLayer('rect', { x: 1, y: 2, width: 3, height: 4 })
    api.listDocs.mockResolvedValueOnce({ ok: true, docs: [{ id: 'doc-new' }] })
    api.getDoc.mockResolvedValueOnce({ ...doc('doc-new'), ops: [] })

    await store.open('doc-new')

    expect(store.meta.value?.id).toBe('doc-new')
    expect(store.doc.value.layers.has(oldLayer)).toBe(false)
  })

  it('ignores presence and version responses from a previous document', async () => {
    const store = await boot()
    let resolvePresence!: (value: { ok: boolean; presence: unknown[]; actors: Array<Record<string, unknown>> }) => void
    let resolveVersions!: (value: { ok: boolean; versions: unknown[] }) => void
    api.getPresence.mockImplementationOnce(() => new Promise(resolve => { resolvePresence = resolve }))
    api.listVersions.mockImplementationOnce(() => new Promise(resolve => { resolveVersions = resolve }))
    const presence = store.refreshPresence()
    const versions = store.refreshVersions()

    api.listDocs.mockResolvedValueOnce({ ok: true, docs: [{ id: 'doc-new' }] })
    api.getDoc.mockResolvedValueOnce(doc('doc-new'))
    await store.open('doc-new')
    resolvePresence({ ok: true, presence: ['stale'], actors: [{ id: 'stale', label: 'old' }] })
    resolveVersions({ ok: true, versions: [{ id: 'old-version' }] })
    await Promise.all([presence, versions])

    expect(store.presenceList.value).toEqual([])
    expect(store.participants.value.map(person => person.actor)).not.toContain('stale')
    expect(store.versions.value).toEqual([])
  })

  it('does not revive sync when join resolves after close', async () => {
    let resolveJoin!: (value: { ok: boolean; actor: Record<string, unknown> }) => void
    api.listDocs.mockResolvedValueOnce({ ok: true, docs: [{ id: 'doc-1' }] })
    api.getDoc.mockResolvedValueOnce(doc('doc-1'))
    api.join.mockImplementationOnce(() => new Promise(resolve => { resolveJoin = resolve }))
    const store = useDesignStore()

    const opening = store.open('doc-1')
    await Promise.resolve()
    await Promise.resolve()
    store.close()
    resolveJoin({ ok: true, actor: { id: store.selfId, label: 'self', kind: 'human', level: 0, status: 'active' } })
    await opening

    expect(store.syncState.value).toBe('offline')
    expect(api.pollOps).not.toHaveBeenCalled()
  })
})

describe('design store · 昵称', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.clearAllMocks()
  })

  it('默认昵称是「用户-短id」，不会和别的客户端都叫「我」', async () => {
    const store = await boot()
    try {
      expect(store.selfLabel.value).toBe(`用户-${store.selfId.slice(-4)}`)
      expect(store.participants.value.find((p) => p.isSelf)?.label).toBe(store.selfLabel.value)
    } finally {
      store.close()
    }
  })

  it('ignores a rename response after another document becomes active', async () => {
    const store = await boot()
    try {
      let resolveJoin!: (value: { ok: boolean; actor: Record<string, unknown> }) => void
      api.join.mockImplementationOnce(() => new Promise(resolve => { resolveJoin = resolve }))
      const renaming = store.renameSelf('old-name')

      api.listDocs.mockResolvedValueOnce({ ok: true, docs: [{ id: 'doc-new' }] })
      api.getDoc.mockResolvedValueOnce({
        ok: true,
        doc: { schemaVersion: 1, id: 'doc-new', title: 'new', createdAt: '', updatedAt: '', rev: 1, lamport: 1, actors: {} },
        ops: [],
      })
      await store.open('doc-new')
      await store.renameSelf('new-name')
      api.sendPresence.mockClear()

      resolveJoin({ ok: true, actor: { id: store.selfId, label: 'stale-server-name', kind: 'human', level: 0, status: 'active' } })
      await renaming

      expect(store.selfLabel.value).toBe('new-name')
      expect(api.sendPresence).not.toHaveBeenCalledWith('doc-new', expect.objectContaining({ label: 'stale-server-name' }))
    } finally {
      store.close()
    }
  })

  it('改昵称会重新 join 并以服务端返回的名称为准；空名回落默认', async () => {
    const store = await boot()
    try {
      const renamed = await store.renameSelf('  设计师小林  ')
      expect(renamed).toBe('设计师小林')
      expect(store.selfLabel.value).toBe('设计师小林')
      expect(api.join).toHaveBeenLastCalledWith(
        'doc-1',
        expect.objectContaining({ id: store.selfId, label: '设计师小林' }),
      )

      const fallback = await store.renameSelf('   ')
      expect(fallback).toBe(`用户-${store.selfId.slice(-4)}`)
    } finally {
      store.close()
    }
  })
})

describe('design store · 光标锚定与软锁提示', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.clearAllMocks()
  })

  it('指针落在图层上时带锚上报，离开画布清空', async () => {
    const store = await boot()
    try {
      const id = store.addLayer('rect', { x: 100, y: 50, width: 80, height: 40 })
      store.setCursor({ x: 130, y: 70 }, { lid: id, dx: 30, dy: 20 })
      expect(store.cursor.value).toEqual({ x: 130, y: 70 })
      expect(store.cursorAnchor.value).toEqual({ lid: id, dx: 30, dy: 20 })

      store.setCursor(null)
      expect(store.cursor.value).toBeNull()
      expect(store.cursorAnchor.value).toBeNull()
    } finally {
      store.close()
    }
  })

  it('别人正在编辑某图层字段时，softLock/softLocks 能指名道姓', async () => {
    const store = await boot()
    try {
      const id = store.addLayer('rect', { x: 0, y: 0, width: 10, height: 10 })
      store.presenceList.value = [
        {
          actor: 'human:bob',
          cursor: { x: 4, y: 4 },
          anchor: { lid: id, dx: 4, dy: 4 },
          selection: [id],
          editing: { lid: id, path: 'x' },
          tool: 'select',
          paused: false,
          status: 'active',
          at: Date.now(),
          serverTime: Date.now(),
        },
      ]

      expect(store.softLock(id, 'x')).toEqual({ label: 'human:bob', paused: false })
      expect(store.softLock(id, 'y')).toBeNull()
      expect(store.softLocks.value).toEqual([
        { lid: id, path: 'x', actor: 'human:bob', label: 'human:bob', paused: false },
      ])
      expect(store.editingMap.value.get(`${id}:x`)?.actor).toBe('human:bob')
    } finally {
      store.close()
    }
  })

  it('被暂停的智能体仍然占着软锁，但标记 paused（画布据此半透明）', async () => {
    const store = await boot()
    try {
      const id = store.addLayer('rect', { x: 0, y: 0, width: 10, height: 10 })
      store.presenceList.value = [
        {
          actor: 'agent:atlas',
          cursor: null,
          anchor: null,
          selection: [id],
          editing: { lid: id, path: 'font.size' },
          tool: 'select',
          paused: true,
          status: 'paused',
          at: Date.now(),
          serverTime: Date.now(),
        },
      ]

      expect(store.softLock(id, 'font.size')).toEqual({ label: 'agent:atlas', paused: true })
      const person = store.participants.value.find((item) => item.actor === 'agent:atlas')
      expect(person?.paused).toBe(true)
      expect(person?.kind).toBe('agent')
    } finally {
      store.close()
    }
  })
})
