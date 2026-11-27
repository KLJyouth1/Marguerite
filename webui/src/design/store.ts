/**
 * 画布状态中枢：CRDT 副本 + 同步器 + 选区/工具/视口 + 每个参与者独立的撤销栈。
 *
 * 设计约束（都是为了"像成熟设计工具"而不是 demo）：
 * - 所有写操作都走 `commit(pairs, label)`：**正向 op 与逆 op 同时记下**，撤销/重做才有得算。
 * - 撤销栈只装自己发的 op；别人的 op 永远不会进我的栈（撤销独立性）。
 * - 最近 1.2s 内我写过的字段被别人覆盖 → 进冲突列表，可一键"恢复我的"（不撤别人）。
 * - 软锁只是提示，不阻塞写入（CRDT 不会丢数据），但输入框会有可见的虚线边框。
 */
import { computed, reactive, ref, shallowRef } from 'vue'

import { useToasts } from '@/composables/useToasts'

import { designApi, type DocSummary } from './api'
import { CrdtDoc } from './crdt'
import type { Viewport } from './geometry'
import { keyAfter, keyBetween } from './orderKey'
import {
  deletePair,
  insertPair,
  mergePairs,
  movePair,
  setPair,
  textDiffPair,
  tokenPair,
  type OpPair,
} from './ops'
import { DesignSync, type LatencySummary, type SyncState } from './sync'
import {
  emptyLayer,
  newLayerId,
  type ActorRecord,
  type CursorAnchor,
  type DesignOp,
  type DocMeta,
  type LayerKind,
  type LayerRecord,
  type MaterializedLayer,
  type PendingOp,
  type PresenceRecord,
  type VersionRecord,
} from './types'

export type Tool = 'select' | 'hand' | 'rect' | 'ellipse' | 'text' | 'frame'

export interface Guide {
  id: string
  axis: 'x' | 'y'
  at: number
}

export interface ConflictEntry {
  id: string
  lid: string
  path: string
  byActor: string
  byLabel: string
  mine: unknown
  theirs: unknown
  at: number
}

/** 服务端拒掉的乐观批次（已从本地副本回滚，仅用于提示与排查）。 */
export interface RejectedEntry {
  id: string
  kinds: string
  lids: string[]
  count: number
  reason: string
  at: number
}

export interface SoftLockEntry {
  lid: string
  path: string
  actor: string
  label: string
  paused: boolean
}

interface UndoEntry {
  label: string
  forward: PendingOp[]
  inverse: PendingOp[]
}

export interface ParticipantView {
  actor: string
  label: string
  kind: 'human' | 'agent'
  level: number
  status: ActorRecord['status']
  paused: boolean
  stale: boolean
  isSelf: boolean
  cursor: { x: number; y: number } | null
  /** 光标锚定的图层与偏移；优先级高于 `cursor`。 */
  anchor: CursorAnchor | null
  selection: string[]
  editing: { lid: string; path: string } | null
  ageMs: number
}

const SELF_KEY = 'marguerite.design.actor'
const SELF_LABEL_KEY = 'marguerite.design.label'
const CONFLICT_WINDOW_MS = 1200
const UNDO_LIMIT = 200
const LABEL_MAX = 24
/** 初始视口偏移（px）：画布据此判断「仍是初始机位」才自动 zoomToFit。 */
export const INITIAL_VIEWPORT_OFFSET_PX = 60
/** 文档载入后的视口纵向偏移（px），给标尺/工具栏留位。 */
const LOADED_VIEWPORT_Y_PX = 56
/** 撤销栈为新条目预留的槽位：截断后总量仍不超过 UNDO_LIMIT。 */
const UNDO_ENTRY_HEADROOM = 1

function readSelfId(): string {
  try {
    const saved = localStorage.getItem(SELF_KEY)
    if (saved) return saved
    const id = `human:${Math.random().toString(36).slice(2, 8)}`
    localStorage.setItem(SELF_KEY, id)
    return id
  } catch {
    console.warn('[F10] swallowed error at webui/src/design/store.ts:117')
    return `human:${Math.random().toString(36).slice(2, 8)}`
  }
}

/** 默认昵称：「用户-短id」。两个人偶然后四位相同也不怕，服务端会再破一次重。 */
export function defaultLabel(selfId: string): string {
  const suffix = selfId.replace(/^human:/, '').slice(-4) || '0000'
  return `用户-${suffix}`
}

function readSelfLabel(selfId: string): string {
  try {
    const saved = (localStorage.getItem(SELF_LABEL_KEY) || '').trim()
    return saved ? saved.slice(0, LABEL_MAX) : defaultLabel(selfId)
  } catch {
    console.warn('[F10] swallowed error at webui/src/design/store.ts:132')
    return defaultLabel(selfId)
  }
}

function writeSelfLabel(label: string): void {
  try {
    localStorage.setItem(SELF_LABEL_KEY, label)
  } catch {
    console.warn('[F10] swallowed error at webui/src/design/store.ts:140')
    // 隐私模式/无 localStorage：昵称只在本页有效，不影响协作。
  }
}

/** 图层在画板坐标系里的矩形（不做旋转展开，用于吸附/框选/包围盒）。 */
export function layerRect(layer: MaterializedLayer): { x: number; y: number; width: number; height: number } {
  return { x: layer.x, y: layer.y, width: layer.width, height: layer.height }
}

export type DesignStore = ReturnType<typeof useDesignStore>

export function useDesignStore() {
  const toast = useToasts()
  const selfId = readSelfId()
  const selfLabel = ref(readSelfLabel(selfId))

  let crdt = new CrdtDoc()
  const version = ref(0)
  const docs = ref<DocSummary[]>([])
  const meta = ref<DocMeta | null>(null)
  const versions = ref<VersionRecord[]>([])
  const syncState = ref<SyncState>('idle')
  const lastError = ref<string | null>(null)
  const presenceList = ref<PresenceRecord[]>([])
  const actorTable = ref<Record<string, ActorRecord>>({})
  const selection = ref<string[]>([])
  const hovered = ref<string | null>(null)
  const tool = ref<Tool>('select')
  const viewport = reactive<Viewport>({ x: INITIAL_VIEWPORT_OFFSET_PX, y: INITIAL_VIEWPORT_OFFSET_PX, scale: 1 })
  const guides = ref<Guide[]>([])
  const showGrid = ref(false)
  const snapEnabled = ref(true)
  const snapToPixel = ref(false)
  const conflicts = ref<ConflictEntry[]>([])
  const rejectedOps = ref<RejectedEntry[]>([])
  const stats = ref<{ presence: LatencySummary; ops: LatencySummary; poll: LatencySummary }>({
    presence: { count: 0, p50: 0, p95: 0, max: 0, last: 0 },
    ops: { count: 0, p50: 0, p95: 0, max: 0, last: 0 },
    poll: { count: 0, p50: 0, p95: 0, max: 0, last: 0 },
  })
  const undoStack = shallowRef<UndoEntry[]>([])
  const redoStack = shallowRef<UndoEntry[]>([])
  const editingText = ref<{ lid: string; value: string } | null>(null)
  const busy = ref(false)

  const syncRef = shallowRef<DesignSync | null>(null)
  let documentGeneration = 0
  /** 我最近写过的字段：用于判断"被别人覆盖"。 */
  const localWrites = new Map<string, { value: unknown; at: number }>()
  const cursor = ref<{ x: number; y: number } | null>(null)
  const cursorAnchor = ref<CursorAnchor | null>(null)

  const bump = () => {
    version.value += 1
  }

  const doc = computed(() => {
    void version.value
    return crdt.materialize()
  })

  const layers = computed(() => [...doc.value.layers.values()])
  const selectedLayers = computed(() =>
    selection.value.map((id) => doc.value.layers.get(id)).filter((item): item is MaterializedLayer => !!item),
  )
  const primaryLayer = computed(() => selectedLayers.value[0] ?? null)
  const artboard = computed(() => doc.value.artboards[0] ?? null)

  const selfPresence = computed(() => presenceList.value.find((item) => item.actor === selfId) ?? null)

  const participants = computed<ParticipantView[]>(() => {
    const byActor = new Map<string, ParticipantView>()
    for (const record of Object.values(actorTable.value)) {
      byActor.set(record.id, {
        actor: record.id,
        label: record.label || record.id,
        kind: record.kind,
        level: record.level ?? 1,
        status: record.status,
        paused: record.status !== 'active',
        stale: false,
        isSelf: record.id === selfId,
        cursor: null,
        anchor: null,
        selection: [],
        editing: null,
        ageMs: 0,
      })
    }
    for (const presence of presenceList.value) {
      const record = actorTable.value[presence.actor]
      byActor.set(presence.actor, {
        actor: presence.actor,
        label: record?.label || presence.actor,
        kind: record?.kind ?? (presence.actor.startsWith('agent:') ? 'agent' : 'human'),
        level: record?.level ?? 1,
        status: presence.status,
        paused: presence.paused || presence.status !== 'active',
        stale: Boolean(presence.stale),
        isSelf: presence.actor === selfId,
        cursor: presence.cursor,
        anchor: presence.anchor ?? null,
        selection: presence.selection ?? [],
        editing: presence.editing ?? null,
        ageMs: presence.ageMs ?? 0,
      })
    }
    return [...byActor.values()].sort((a, b) => {
      if (a.isSelf !== b.isSelf) return a.isSelf ? -1 : 1
      if (a.kind !== b.kind) return a.kind === 'agent' ? -1 : 1
      return a.label.localeCompare(b.label)
    })
  })

  const remoteParticipants = computed(() => participants.value.filter((item) => !item.isSelf))

  /** 软锁：谁正在编辑哪个图层的哪个字段。 */
  const editingMap = computed(() => {
    const map = new Map<string, { actor: string; label: string; paused: boolean }>()
    for (const person of participants.value) {
      if (person.isSelf || !person.editing) continue
      map.set(`${person.editing.lid}:${person.editing.path}`, {
        actor: person.actor,
        label: person.label,
        paused: person.paused,
      })
    }
    return map
  })

  /** 展开成列表：画布/图层面板按图层聚合展示"谁在编辑什么"。 */
  const softLocks = computed<SoftLockEntry[]>(() =>
    [...editingMap.value.entries()].map(([key, value]) => {
      const split = key.indexOf(':')
      return {
        lid: key.slice(0, split),
        path: key.slice(split + 1),
        actor: value.actor,
        label: value.label,
        paused: value.paused,
      }
    }),
  )

  function softLock(lid: string, path: string): { label: string; paused: boolean } | null {
    const hit = editingMap.value.get(`${lid}:${path}`)
    return hit ? { label: hit.label, paused: hit.paused } : null
  }

  function notify(text: string, tone: 'info' | 'ok' | 'warn' | 'danger' = 'info') {
    if (!text) return
    toast.pushToast(text, { tone })
  }

  // --------------------------------------------------------------------- //
  // 同步接线
  // --------------------------------------------------------------------- //
  function ingest(ops: DesignOp[], source: 'remote' | 'self') {
    if (ops.length === 0) return
    if (source === 'remote') detectConflicts(ops)
    const changed = crdt.applyBatch(ops)
    if (changed) bump()
  }

  function detectConflicts(ops: DesignOp[]) {
    const now = Date.now()
    for (const op of ops) {
      if (op.k !== 'set' && op.k !== 'mv') continue
      if (op.actor === selfId) continue
      const path = op.k === 'set' ? op.path : 'order'
      const key = `${op.lid}:${path}`
      const mine = localWrites.get(key)
      if (!mine || now - mine.at > CONFLICT_WINDOW_MS) continue
      const label =
        actorTable.value[op.actor]?.label ?? presenceList.value.find((p) => p.actor === op.actor)?.actor ?? op.actor
      conflicts.value.unshift({
        id: `${op.id}:${path}`,
        lid: op.lid,
        path,
        byActor: op.actor,
        byLabel: label,
        mine: mine.value,
        theirs: op.k === 'set' ? op.value : op.order,
        at: now,
      })
      if (conflicts.value.length > 12) conflicts.value.pop()
    }
  }

  function trackLocalWrite(op: DesignOp) {
    if (op.k !== 'set' && op.k !== 'mv') return
    const path = op.k === 'set' ? op.path : 'order'
    const previous = op.k === 'set' ? crdt.fieldOf(op.lid, path) : undefined
    localWrites.set(`${op.lid}:${path}`, { value: previous, at: Date.now() })
  }

  function ensureSync(): DesignSync {
    const existing = syncRef.value
    if (existing && existing.id === meta.value?.id) return existing
    existing?.stop()
    syncRef.value = null
    const generation = documentGeneration
    const docId = meta.value?.id ?? ''
    const self: ActorRecord = {
      id: selfId,
      label: selfLabel.value,
      kind: 'human',
      level: 0,
      status: 'active',
    }
    const isCurrent = () => generation === documentGeneration && syncRef.value === created
    const created = new DesignSync(docId, self, {
      onOps: (ops, source) => {
        if (isCurrent()) ingest(ops, source)
      },
      onPresence: (snapshot) => {
        if (!isCurrent()) return
        presenceList.value = snapshot.presence
        const table: Record<string, ActorRecord> = { ...actorTable.value }
        for (const record of snapshot.actors) table[record.id] = record
        actorTable.value = table
        stats.value = created.stats()
      },
      onState: (state) => {
        if (!isCurrent()) return
        syncState.value = state
        if (state === 'offline') lastError.value = 'offline'
      },
      onError: (error, context) => {
        if (!isCurrent()) return
        const message = error instanceof Error ? error.message : String(error)
        lastError.value = message
        if (context === 'ops') notify(message, 'danger')
      },
      onJoined: (actor) => {
        if (!isCurrent()) return
        // 服务端可能因为重名给我加了短 id 后缀，以自己的权威记录为准。
        selfLabel.value = actor.label || selfLabel.value
        actorTable.value = { ...actorTable.value, [actor.id]: actor }
      },
      onRejected: (ops, error) => {
        if (isCurrent()) rollbackOps(ops, error)
      },
    })
    syncRef.value = created
    return created
  }

  async function open(preferredId?: string) {
    const generation = ++documentGeneration
    syncRef.value?.stop()
    syncRef.value = null
    busy.value = true
    const isCurrent = () => generation === documentGeneration
    try {
      const listing = await designApi.listDocs()
      if (!isCurrent()) return ''
      docs.value = listing.docs
      let docId = preferredId || listing.docs[0]?.id || ''
      if (!docId) {
        const created = await designApi.createDoc('未命名设计稿')
        if (!isCurrent()) return ''
        docId = created.doc.id
        docs.value = [{ id: docId, title: created.doc.title, rev: 0, updatedAt: '', actors: 1 }]
      }
      const full = await designApi.getDoc(docId)
      if (!isCurrent()) return ''
      crdt = new CrdtDoc()
      crdt.applyBatch(full.ops)
      meta.value = full.doc
      actorTable.value = full.doc.actors ?? {}
      bump()
      const sync = ensureSync()
      const lamport = full.ops.reduce((max, op) => Math.max(max, op.clock ?? 0), 0)
      sync.seed(full.ops.length, lamport)
      await sync.start(selfLabel.value)
      if (!isCurrent() || syncRef.value !== sync) {
        sync.stop()
        if (syncRef.value === sync) syncRef.value = null
        return ''
      }
      void refreshVersions()
      void refreshPresence()
      const artboards = doc.value.artboards
      if (artboards[0]) {
        viewport.x = 72
        viewport.y = LOADED_VIEWPORT_Y_PX
        viewport.scale = 1
      }
      return docId
    } catch (error) {
      if (!isCurrent()) return ''
      lastError.value = error instanceof Error ? error.message : String(error)
      notify(lastError.value, 'danger')
      throw error
    } finally {
      if (isCurrent()) busy.value = false
    }
  }

  function close() {
    documentGeneration += 1
    syncRef.value?.stop()
    syncRef.value = null
    syncState.value = 'offline'
    busy.value = false
  }

  async function refreshPresence() {
    const docId = meta.value?.id
    if (!docId) return
    const generation = documentGeneration
    try {
      const snapshot = await designApi.getPresence(docId)
      if (generation !== documentGeneration || meta.value?.id !== docId) return
      presenceList.value = snapshot.presence
      const table: Record<string, ActorRecord> = { ...actorTable.value }
      for (const record of snapshot.actors) table[record.id] = record
      actorTable.value = table
    } catch {
      if (generation !== documentGeneration || meta.value?.id !== docId) return
      console.warn('[F10] swallowed error at webui/src/design/store.ts:473')
      /* presence 掉了不影响画布本身 */
    }
  }

  async function refreshVersions() {
    const docId = meta.value?.id
    if (!docId) return
    const generation = documentGeneration
    try {
      const result = await designApi.listVersions(docId)
      if (generation !== documentGeneration || meta.value?.id !== docId) return
      versions.value = result.versions
    } catch {
      if (generation !== documentGeneration || meta.value?.id !== docId) return
      versions.value = []
    }
  }

  function pushPresence(patch: {
    cursor?: { x: number; y: number } | null
    anchor?: CursorAnchor | null
    selection?: string[]
    editing?: { lid: string; path: string } | null
    tool?: string
  }) {
    const sync = syncRef.value
    if (!sync) return
    sync.presence({
      label: selfLabel.value,
      cursor: patch.cursor === undefined ? cursor.value : patch.cursor,
      anchor: patch.anchor === undefined ? cursorAnchor.value : patch.anchor,
      selection: patch.selection ?? selection.value,
      editing: patch.editing ?? null,
      tool: patch.tool ?? tool.value,
    })
  }

  /**
   * 指针位置上报。`anchor` 由画布的命中测试给出（指针落在某图层上时），
   * 远端渲染时优先按锚解算，图层被拖走后光标跟着走。
   */
  function setCursor(point: { x: number; y: number } | null, anchor: CursorAnchor | null = null) {
    cursor.value = point
    cursorAnchor.value = point ? anchor : null
    pushPresence({ cursor: point, anchor: cursorAnchor.value })
  }

  /**
   * 改昵称：落本地、重新 join（服务端参与者表改名的权威入口）、再上报一次 presence。
   * 空名 / 纯空白回落到「用户-短id」；服务端遇到重名会追加短 id，保证同文档不重名。
   */
  async function renameSelf(next: string): Promise<string> {
    const clean = next.trim().slice(0, LABEL_MAX)
    const label = clean || defaultLabel(selfId)
    selfLabel.value = label
    writeSelfLabel(label)
    const sync = syncRef.value
    if (sync) {
      const generation = documentGeneration
      await sync.setLabel(label)
      if (generation !== documentGeneration || syncRef.value !== sync) return selfLabel.value
      // setLabel 可能被服务端破重（追加了短 id），以返回的权威名称为准。
      selfLabel.value = sync.selfLabel || label
      writeSelfLabel(selfLabel.value)
      pushPresence({})
    }
    return selfLabel.value
  }

  // --------------------------------------------------------------------- //
  // 提交与撤销
  // --------------------------------------------------------------------- //
  function commit(pairs: OpPair[], label: string) {
    const entry = mergePairs(pairs, label)
    if (entry.forward.length === 0) return
    const sync = syncRef.value
    if (!sync) {
      notify('尚未连接文档', 'warn')
      return
    }
    undoStack.value = [...undoStack.value.slice(-UNDO_LIMIT + UNDO_ENTRY_HEADROOM), entry]
    redoStack.value = []
    sync.queue(entry.forward, (ops) => {
      // 先乐观落到本地副本，再记"我写过这个字段"（记的是**写入后**的值，
      // 冲突面板的「恢复我的」才能把我的值写回去）。
      ingest(ops, 'self')
      for (const op of ops) trackLocalWrite(op)
    })
    pushPresence({})
  }

  function undo() {
    const entry = undoStack.value[undoStack.value.length - 1]
    if (!entry) return
    undoStack.value = undoStack.value.slice(0, -1)
    redoStack.value = [...redoStack.value, entry]
    syncRef.value?.queue(entry.inverse, (ops) => ingest(ops, 'self'))
    notify(`已撤销：${entry.label}`, 'info')
  }

  function redo() {
    const entry = redoStack.value[redoStack.value.length - 1]
    if (!entry) return
    redoStack.value = redoStack.value.slice(0, -1)
    undoStack.value = [...undoStack.value, entry]
    syncRef.value?.queue(entry.forward, (ops) => ingest(ops, 'self'))
  }

  /**
   * 服务端明确拒绝一批乐观 op → 从本地副本撤回并提示。
   *
   * 只删这一批 op，别人的 op 和已确认的 op 不动；物化缓存失效后画布自动回到
   * "这条操作没发生过"的状态。拒绝原因（409 暂停 / 410 终止 / 400 参数）原样展示，
   * 不做静默失败 —— 这是验收里"被拒要说明被谁占用"的落点。
   */
  function rollbackOps(ops: DesignOp[], error: unknown) {
    if (ops.length === 0) return
    const reason = error instanceof Error ? error.message : String(error ?? '服务端拒绝')
    const changed = crdt.removeBatch(ops.map((op) => op.id))
    if (changed) bump()
    const lids = [
      ...new Set(
        ops
          .map((op) => (op.k === 'ins' ? op.layer.id : 'lid' in op ? op.lid : ''))
          .filter(Boolean),
      ),
    ]
    rejectedOps.value = [
      {
        id: ops[0].id,
        kinds: [...new Set(ops.map((op) => op.k))].join(','),
        lids,
        count: ops.length,
        reason,
        at: Date.now(),
      },
      ...rejectedOps.value,
    ].slice(0, 12)
    lastError.value = reason
    notify(`写入被拒绝，已回滚 ${ops.length} 条操作：${reason}`, 'danger')
  }

  // --------------------------------------------------------------------- //
  // 选择
  // --------------------------------------------------------------------- //
  function select(ids: string[], additive = false) {
    const next = additive
      ? Array.from(new Set([...selection.value, ...ids]))
      : ids
    selection.value = next
    pushPresence({ selection: next })
  }

  function toggleSelect(id: string) {
    const exists = selection.value.includes(id)
    const next = exists ? selection.value.filter((item) => item !== id) : [...selection.value, id]
    selection.value = next
    pushPresence({ selection: next })
  }

  function clearSelection() {
    selection.value = []
    pushPresence({ selection: [] })
  }

  // --------------------------------------------------------------------- //
  // 图层操作
  // --------------------------------------------------------------------- //
  function siblingsOf(parent: string): MaterializedLayer[] {
    const ids = doc.value.children.get(parent) ?? []
    return ids.map((id) => doc.value.layers.get(id)).filter((item): item is MaterializedLayer => !!item)
  }

  function nextOrder(parent: string): string {
    const siblings = siblingsOf(parent)
    return keyAfter(siblings[siblings.length - 1]?.order ?? null)
  }

  function currentParent(): string {
    const primary = primaryLayer.value
    if (primary && primary.kind === 'group') return primary.id
    if (primary) return primary.parent
    return artboard.value?.id ?? 'artboard:main'
  }

  function addLayer(
    kind: LayerKind,
    rect: { x: number; y: number; width: number; height: number },
    extra: {
      name?: string
      text?: string
      fill?: string
      radius?: number
      imageUrl?: string
      fontSize?: number
      fontWeight?: number
    } = {},
  ) {
    const parent = currentParent()
    const id = newLayerId(kind)
    const layer = emptyLayer({
      id,
      parent,
      order: nextOrder(parent),
      kind,
      name: extra.name ?? (kind === 'text' ? '文字' : kind === 'ellipse' ? '椭圆' : kind === 'image' ? '图片' : '矩形'),
      x: Math.round(rect.x),
      y: Math.round(rect.y),
      width: Math.max(1, Math.round(rect.width)),
      height: Math.max(1, Math.round(rect.height)),
      fill: extra.fill ?? (kind === 'text' ? 'transparent' : 'accent'),
      radius: extra.radius ?? (kind === 'ellipse' ? 999 : 0),
    })
    if (kind === 'text') {
      layer.font = {
        size: extra.fontSize ?? 20,
        weight: extra.fontWeight ?? 500,
        lineHeight: 1.4,
        color: 'text',
      }
    }
    if (extra.imageUrl) layer.imageUrl = extra.imageUrl
    const pairs: OpPair[] = [insertPair(layer)]
    if (kind === 'text') {
      const chars = Array.from(extra.text ?? '双击编辑文字')
      const ids = chars.map((_, index) => `${selfId}#seed${id}${index}`)
      pairs.push({
        forward: [{ k: 'tins', lid: id, after: null, ids, chars }],
        inverse: [{ k: 'tdel', lid: id, ids, deleted: true }],
      })
    }
    commit(pairs, `新建${layer.name}`)
    selection.value = [id]
    pushPresence({ selection: [id] })
    return id
  }

  function addStudioReference(input: {
    projectId: string
    assetId: string
    name: string
    kind: 'video' | 'image' | 'audio' | 'other'
    width?: number | null
    height?: number | null
  }): string {
    const id = `ref:studio:${input.projectId}:${input.assetId}`
    if (doc.value.layers.has(id)) {
      select([id])
      return id
    }

    const parent = artboard.value?.id ?? 'artboard:main'
    const image = input.kind === 'image'
    const layer = emptyLayer({
      id,
      parent,
      order: nextOrder(parent),
      kind: image ? 'image' : 'text',
      name: input.name,
      x: (artboard.value?.x ?? 0) + 40,
      y: (artboard.value?.y ?? 0) + 40,
      width: Math.max(1, Math.round(input.width ?? (image ? 480 : 320))),
      height: Math.max(1, Math.round(input.height ?? (image ? 270 : 120))),
      fill: image ? 'transparent' : 'bg-surface',
      radius: image ? 0 : 12,
    })
    const pairs: OpPair[] = []
    if (image) {
      layer.imageUrl = `studio://${input.projectId}/${input.assetId}`
    } else {
      layer.font = { size: 18, weight: 500, lineHeight: 1.4, color: 'text' }
      const chars = Array.from(`${input.name}\n${input.kind}`)
      const ids = chars.map((_, index) => `${selfId}#seed${id}${index}`)
      pairs.push({
        forward: [{ k: 'tins', lid: id, after: null, ids, chars }],
        inverse: [{ k: 'tdel', lid: id, ids, deleted: true }],
      })
    }
    pairs.unshift(insertPair(layer))
    commit(pairs, `引用 Studio 资产 · ${input.name}`)
    select([id])
    return id
  }

  function patchLayer(lid: string, path: string, value: unknown, opts: { silent?: boolean } = {}) {
    const layer = doc.value.layers.get(lid)
    if (!layer) return
    const previous = crdt.fieldOf(lid, path)
    if (Object.is(previous, value)) return
    commit([setPair(lid, path, value, previous)], `改 ${layer.name} · ${path}`)
    if (!opts.silent) pushPresence({ editing: null })
  }

  /** 批量改同一字段（多选拖拽、方向键微调都走这里，只产生一条撤销记录）。 */
  function patchSelection(path: string, resolve: (layer: MaterializedLayer) => unknown, label: string) {
    const pairs: OpPair[] = []
    for (const layer of selectedLayers.value) {
      const next = resolve(layer)
      const previous = crdt.fieldOf(layer.id, path)
      if (Object.is(previous, next)) continue
      pairs.push(setPair(layer.id, path, next, previous))
    }
    commit(pairs, label)
  }

  function deleteSelection() {
    const targets = selectedLayers.value.filter((layer) => !layer.locked)
    if (targets.length === 0) return
    commit(targets.map((layer) => deletePair(layer)), `删除 ${targets.length} 个图层`)
    clearSelection()
  }

  function duplicateSelection() {
    const targets = selectedLayers.value
    if (targets.length === 0) return
    const pairs: OpPair[] = []
    const newIds: string[] = []
    for (const layer of targets) {
      const id = newLayerId(layer.kind)
      newIds.push(id)
      const copy: LayerRecord = {
        ...layer,
        id,
        name: `${layer.name} 副本`,
        x: layer.x + 24,
        y: layer.y + 24,
        order: nextOrder(layer.parent),
      }
      pairs.push(insertPair(copy))
      if (layer.kind === 'text') {
        const chars = Array.from(layer.text)
        const ids = chars.map((_, index) => `${selfId}#dup${id}${index}`)
        pairs.push({
          forward: [{ k: 'tins', lid: id, after: null, ids, chars }],
          inverse: [{ k: 'tdel', lid: id, ids, deleted: true }],
        })
      }
    }
    commit(pairs, `复制 ${targets.length} 个图层`)
    selection.value = newIds
    pushPresence({ selection: newIds })
  }

  function groupSelection() {
    const targets = selectedLayers.value
    if (targets.length < 2) return
    const parent = targets[0].parent
    const minX = Math.min(...targets.map((item) => item.x))
    const minY = Math.min(...targets.map((item) => item.y))
    const maxX = Math.max(...targets.map((item) => item.x + item.width))
    const maxY = Math.max(...targets.map((item) => item.y + item.height))
    const groupId = newLayerId('group')
    const group = emptyLayer({
      id: groupId,
      parent,
      order: nextOrder(parent),
      kind: 'group',
      name: '编组',
      x: minX,
      y: minY,
      width: maxX - minX,
      height: maxY - minY,
      fill: 'transparent',
    })
    const pairs: OpPair[] = [insertPair(group)]
    for (const layer of targets) {
      pairs.push(movePair(layer.id, groupId, layer.order, layer.parent, layer.order))
      pairs.push(setPair(layer.id, 'x', layer.x - minX, layer.x))
      pairs.push(setPair(layer.id, 'y', layer.y - minY, layer.y))
    }
    commit(pairs, `编组 ${targets.length} 个图层`)
    selection.value = [groupId]
    pushPresence({ selection: [groupId] })
  }

  function ungroupSelection() {
    const groups = selectedLayers.value.filter((layer) => layer.kind === 'group')
    if (groups.length === 0) return
    const pairs: OpPair[] = []
    for (const group of groups) {
      for (const childId of group.childIds) {
        const child = doc.value.layers.get(childId)
        if (!child) continue
        pairs.push(movePair(child.id, group.parent, nextOrder(group.parent), group.id, child.order))
        pairs.push(setPair(child.id, 'x', child.x + group.x, child.x))
        pairs.push(setPair(child.id, 'y', child.y + group.y, child.y))
      }
      pairs.push(deletePair(group))
    }
    commit(pairs, '解组')
    clearSelection()
  }

  function reorderLayer(lid: string, parent: string, beforeId: string | null) {
    const layer = doc.value.layers.get(lid)
    if (!layer) return
    const siblings = siblingsOf(parent).filter((item) => item.id !== lid)
    const index = beforeId === null ? siblings.length : siblings.findIndex((item) => item.id === beforeId)
    const prev = index > 0 ? siblings[index - 1]?.order ?? null : null
    const next = index >= 0 && index < siblings.length ? siblings[index]?.order ?? null : null
    const order = next === null ? keyAfter(prev) : keyBetween(prev, next)
    commit([movePair(lid, parent, order, layer.parent, layer.order)], '调整图层顺序')
  }

  function setLayerText(lid: string, nextText: string, commitLabel = '编辑文字') {
    const layer = doc.value.layers.get(lid)
    if (!layer) return
    const pair = textDiffPair(
      lid,
      layer.text,
      layer.textIds,
      nextText,
      selfId,
      `${lid}${Date.now().toString(36)}`,
    )
    if (pair.forward.length === 0) return
    commit([pair], commitLabel)
    pushPresence({ editing: { lid, path: 'text' } })
  }

  function beginTextEdit(lid: string) {
    const layer = doc.value.layers.get(lid)
    if (!layer) return
    editingText.value = { lid, value: layer.text }
    pushPresence({ editing: { lid, path: 'text' } })
  }

  function updateTextEdit(value: string) {
    const current = editingText.value
    if (!current) return
    editingText.value = { ...current, value }
    setLayerText(current.lid, value, '输入文字')
  }

  function endTextEdit() {
    editingText.value = null
    pushPresence({ editing: null })
  }

  function nudgeSelection(dx: number, dy: number) {
    if (selectedLayers.value.length === 0) return
    const pairs: OpPair[] = []
    for (const layer of selectedLayers.value) {
      if (layer.locked) continue
      pairs.push(setPair(layer.id, 'x', layer.x + dx, layer.x))
      pairs.push(setPair(layer.id, 'y', layer.y + dy, layer.y))
    }
    commit(pairs, '移动图层')
  }

  /** 拖拽结束后落库：一次拖动只产生一条撤销记录。 */
  function moveLayers(targets: { lid: string; x: number; y: number }[]) {
    const pairs: OpPair[] = []
    for (const target of targets) {
      const layer = doc.value.layers.get(target.lid)
      if (!layer || layer.locked) continue
      if (layer.x !== target.x) pairs.push(setPair(target.lid, 'x', target.x, layer.x))
      if (layer.y !== target.y) pairs.push(setPair(target.lid, 'y', target.y, layer.y))
    }
    commit(pairs, '移动图层')
  }

  function resizeLayer(lid: string, rect: { x: number; y: number; width: number; height: number }) {
    const layer = doc.value.layers.get(lid)
    if (!layer || layer.locked) return
    const pairs: OpPair[] = []
    if (layer.x !== rect.x) pairs.push(setPair(lid, 'x', rect.x, layer.x))
    if (layer.y !== rect.y) pairs.push(setPair(lid, 'y', rect.y, layer.y))
    if (Math.abs(layer.width - rect.width) > 0.001) pairs.push(setPair(lid, 'width', rect.width, layer.width))
    if (Math.abs(layer.height - rect.height) > 0.001) pairs.push(setPair(lid, 'height', rect.height, layer.height))
    commit(pairs, `调整尺寸 · ${layer.name}`)
  }

  function setLayerRotation(lid: string, angle: number) {
    const layer = doc.value.layers.get(lid)
    if (!layer) return
    commit([setPair(lid, 'rotation', angle, layer.rotation)], `旋转 · ${layer.name}`)
  }

  // --------------------------------------------------------------------- //
  // 令牌 / 版本 / 智能体
  // --------------------------------------------------------------------- //
  function setToken(path: string, value: unknown) {
    const [group, name] = path.split('.')
    const current = (doc.value.tokens as unknown as Record<string, Record<string, unknown>>)[group]?.[name]
    commit([tokenPair(path, value, current)], `改令牌 ${path}`)
  }

  async function snapshotVersion(label: string) {
    if (!meta.value) return
    try {
      const created = await designApi.createVersion(meta.value.id, label, selfId)
      versions.value = [created.version, ...versions.value]
      notify(`已存版本：${created.version.label}`, 'ok')
    } catch (error) {
      notify(error instanceof Error ? error.message : String(error), 'danger')
    }
  }

  async function setAgentLifecycle(actorId: string, action: 'pause' | 'resume' | 'takeover' | 'terminate') {
    const sync = syncRef.value
    if (!sync) return
    await sync.lifecycle(actorId, action)
    await refreshPresence()
  }

  /** 冲突提示里的「恢复我的」：只写回我的值，不动对方的后续修改。 */
  function restoreMine(entry: ConflictEntry) {
    const previous = crdt.fieldOf(entry.lid, entry.path)
    commit([setPair(entry.lid, entry.path, entry.mine, previous)], '恢复我的值')
    conflicts.value = conflicts.value.filter((item) => item.id !== entry.id)
  }

  function dismissConflict(id: string) {
    conflicts.value = conflicts.value.filter((item) => item.id !== id)
  }

  function dismissError() {
    lastError.value = null
  }

  /** 让画布把某个图层滚进视野（图层树点击时用）。 */
  function revealLayer(lid: string) {
    const layer = doc.value.layers.get(lid)
    if (!layer) return
    selection.value = [lid]
    pushPresence({ selection: [lid] })
  }

  return {
    // 身份与文档
    selfId,
    docs,
    meta,
    versions,
    get crdt() { return crdt },
    doc,
    layers,
    artboard,
    selection,
    selectedLayers,
    primaryLayer,
    hovered,
    tool,
    viewport,
    guides,
    showGrid,
    snapEnabled,
    snapToPixel,
    conflicts,
    rejectedOps,
    stats,
    undoStack,
    redoStack,
    editingText,
    busy,
    syncState,
    lastError,
    presenceList,
    participants,
    remoteParticipants,
    selfLabel,
    selfPresence,
    editingMap,
    softLocks,
    cursor,
    cursorAnchor,
    // 方法
    open,
    close,
    commit,
    undo,
    redo,
    select,
    toggleSelect,
    clearSelection,
    addLayer,
    addStudioReference,
    patchLayer,
    patchSelection,
    deleteSelection,
    duplicateSelection,
    groupSelection,
    ungroupSelection,
    reorderLayer,
    setLayerText,
    beginTextEdit,
    updateTextEdit,
    endTextEdit,
    nudgeSelection,
    moveLayers,
    resizeLayer,
    setLayerRotation,
    setToken,
    snapshotVersion,
    setAgentLifecycle,
    restoreMine,
    dismissConflict,
    dismissError,
    refreshPresence,
    refreshVersions,
    setCursor,
    pushPresence,
    renameSelf,
    softLock,
    notify,
    revealLayer,
  }
}
