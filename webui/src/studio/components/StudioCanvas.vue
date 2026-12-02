<script setup lang="ts">
/**
 * Production canvas.
 *
 * Two honest modes:
 *  - `flow`: the shot chain is computed from project.shots and drawn with real
 *    SVG connectors; each card owns its preview, script annotation, nine stage
 *    modules and asset strip. This is the default because a storyboard is a
 *    graph, not a pile of loose cards.
 *  - `free`: the persisted `canvas.nodes` arrangement (drag / pan / zoom).
 *
 * The assembly drawer plays the selected clips in order, exports a manifest,
 * and can ask the gateway to concatenate them into a real MP4. The UI only
 * reports success after the backend asset exists.
 */
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import ContentSearchPanel from '@/components/ContentSearchPanel.vue'
import type { ContentType } from '@/api/contentSearch'
import { useStudioStore } from '../store'
import {
  QUALITY_CHECKS,
  WORKFLOW_KINDS,
  activePrompt,
  assetUrl,
  formatBytes,
  latestJob,
  workflowNodesFor,
  type Asset,
  type CanvasNode,
  type Shot,
  type WorkflowKind,
} from '../model'
import { canWire, firstFrameLinks, wireSourceOf, type WireSource } from '../wiring'

const { t } = useI18n()
const store = useStudioStore()
const emit = defineEmits<{
  module: [payload: { shotId: string; kind: WorkflowKind }]
}>()

type CanvasMode = 'flow' | 'free'
const MODE_KEY = 'marguerite.studio.canvasMode'
/** 首屏取景：细节优先，Fit 可看全卡。y 留出浮动工具条的高度，第一排卡片不会被压住。 */
const FLOW_VIEW = { x: 20, y: 56, zoom: 0.85 }
/** 画布顶部浮动工具条（标签 / 模式 / 缩放）占用的高度；Fit 与首屏都从这里往下排。 */
const TOP_INSET = 52
const mode = ref<CanvasMode>('flow')
try {
  const saved = localStorage.getItem(MODE_KEY)
  if (saved === 'free' || saved === 'flow') mode.value = saved
} catch (error) {
  // F10：加固 WebView 可能禁用 localStorage；读失败不阻断画布，但要留痕。
  console.warn('[F10] studio canvas mode read failed', error)
}

const viewportEl = ref<HTMLElement | null>(null)
const dragging = ref<{ id: string; dx: number; dy: number } | null>(null)
const panning = ref<{ x: number; y: number; vx: number; vy: number } | null>(null)
const preview = ref<{ url: string; title: string } | null>(null)
const searchOpen = ref(false)
// The script rail is a summary by default. Keeping it expanded ate ~40px of a
// 1080p viewport and clipped the bottom of the first node row (modules/assets).
const scriptOpen = ref(false)
const canvasPreset = ['canvas', 'media'] as ContentType[]
const editingNote = ref('')
const noteDraft = ref('')

const project = computed(() => store.project)
const zoom = computed(() => project.value?.canvas.viewport.zoom || 1)
const offset = computed(() => ({
  x: project.value?.canvas.viewport.x || 0,
  y: project.value?.canvas.viewport.y || 0,
}))
const nodes = computed(() => project.value?.canvas.nodes || [])
const shots = computed(() =>
  [...(project.value?.shots || [])].sort((a, b) => a.index - b.index),
)

function setMode(next: CanvasMode) {
  mode.value = next
  try {
    localStorage.setItem(MODE_KEY, next)
  } catch (error) {
    // F10：写失败不影响当前会话的模式切换，但要留痕。
    console.warn('[F10] studio canvas mode persist failed', error)
  }
  if (next === 'flow') void nextTick(fitView)
}

// ---- flow layout --------------------------------------------------------- //
const FLOW_W = 318
const FLOW_H = 262
const FLOW_GAP_X = 72
const FLOW_GAP_Y = 92
const FLOW_X = 40
const FLOW_Y = 32
const FLOW_COLS = 3

const flowPositions = computed(() => {
  const map = new Map<string, { x: number; y: number }>()
  shots.value.forEach((shot, index) => {
    const col = index % FLOW_COLS
    const row = Math.floor(index / FLOW_COLS)
    map.set(shot.id, {
      x: FLOW_X + col * (FLOW_W + FLOW_GAP_X),
      y: FLOW_Y + row * (FLOW_H + FLOW_GAP_Y),
    })
  })
  return map
})

const flowNodes = computed<CanvasNode[]>(() =>
  shots.value.map((shot, index) => {
    const pos = flowPositions.value.get(shot.id) || { x: FLOW_X, y: FLOW_Y }
    return {
      id: `flow_${shot.id}`,
      kind: 'shot',
      refId: shot.id,
      x: pos.x,
      y: pos.y,
      w: FLOW_W,
      h: FLOW_H,
      z: index,
    }
  }),
)

const displayNodes = computed(() => (mode.value === 'flow' ? flowNodes.value : nodes.value))
const stageExtent = computed(() => {
  const list = displayNodes.value
  const maxX = list.reduce((max, node) => Math.max(max, node.x + node.w), 0)
  const maxY = list.reduce((max, node) => Math.max(max, node.y + node.h), 0)
  return {
    width: Math.max(1400, maxX + 480),
    height: Math.max(980, maxY + 420),
  }
})

function shotById(id: string): Shot | null {
  return shots.value.find(shot => shot.id === id) || null
}

function assetById(id: string): Asset | null {
  return project.value?.assets.find(asset => asset.id === id) || null
}

function videosFor(shotId: string): Asset[] {
  return (project.value?.assets || [])
    .filter(asset => asset.lineage.shotId === shotId && asset.kind === 'video')
    .sort((a, b) => b.createdAt.localeCompare(a.createdAt))
}

function selectedClip(shot: Shot): Asset | null {
  const data = project.value
  if (!data) return null
  if (shot.selectedClipAssetId) {
    const selected = data.assets.find(asset => asset.id === shot.selectedClipAssetId)
    if (selected?.kind === 'video') return selected
  }
  return videosFor(shot.id)[0] || null
}

function thumbForShot(shot: Shot): string | null {
  const clip = selectedClip(shot)
  if (clip) return assetUrl(project.value!.id, clip.id)
  const still = (project.value?.assets || []).find(
    asset => asset.lineage.shotId === shot.id && asset.kind === 'image',
  )
  return still ? assetUrl(project.value!.id, still.id) : null
}

// Video cards load a still poster first (one image request) and only fetch the
// MP4 when hovered/played. Loading 7–14 MP4s just to paint their first frame
// both floods the gateway's per-IP bucket and leaves blank cards on cold start.
function posterForShot(shot: Shot): string {
  const still = (project.value?.assets || []).find(
    asset => asset.lineage.shotId === shot.id && asset.kind === 'image',
  )
  return still ? assetUrl(project.value!.id, still.id) : ''
}

function assetsForShot(shotId: string): Asset[] {
  const all = (project.value?.assets || []).filter(asset => asset.lineage.shotId === shotId)
  return all
    .slice()
    .sort((a, b) => {
      if (a.kind === 'video' && b.kind !== 'video') return -1
      if (a.kind !== 'video' && b.kind === 'video') return 1
      return b.createdAt.localeCompare(a.createdAt)
    })
    .slice(0, 5)
}

// ---- edges --------------------------------------------------------------- //
interface CanvasEdge {
  id: string
  d: string
  kind: 'shot' | 'asset' | 'link'
  active: boolean
  /** 仅首帧接线：线的中点标签，以及它接到的镜头（断开时用）。 */
  label?: string
  toShotId?: string
  mid?: { x: number; y: number }
  /** 来源不在画布上：没有线，标签贴在目标首帧口旁。 */
  anchored?: boolean
}

function curveBetween(
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  horizontal: boolean,
): string {
  if (horizontal) {
    const bend = Math.max(46, Math.abs(x2 - x1) * 0.46)
    return `M ${x1} ${y1} C ${x1 + bend} ${y1}, ${x2 - bend} ${y2}, ${x2} ${y2}`
  }
  const bend = Math.max(36, Math.abs(y2 - y1) * 0.52)
  return `M ${x1} ${y1} C ${x1} ${y1 + bend}, ${x2} ${y2 - bend}, ${x2} ${y2}`
}

const baseEdges = computed<CanvasEdge[]>(() => {
  const data = project.value
  if (!data) return []
  if (mode.value === 'flow') {
    const list: CanvasEdge[] = []
    for (let i = 0; i < shots.value.length - 1; i++) {
      const from = flowPositions.value.get(shots.value[i].id)
      const to = flowPositions.value.get(shots.value[i + 1].id)
      if (!from || !to) continue
      const sameRow = Math.abs(from.y - to.y) < 10
      const d = sameRow
        ? curveBetween(from.x + FLOW_W, from.y + FLOW_H / 2, to.x, to.y + FLOW_H / 2, true)
        : curveBetween(from.x + FLOW_W / 2, from.y + FLOW_H, to.x + FLOW_W / 2, to.y, false)
      list.push({
        id: `shot-${i}`,
        d,
        kind: 'shot',
        active:
          shots.value[i].id === store.selectedShotId ||
          shots.value[i + 1].id === store.selectedShotId,
      })
    }
    return list
  }

  const byRef = new Map<string, CanvasNode>()
  for (const node of nodes.value) byRef.set(node.refId, node)
  const list: CanvasEdge[] = []
  for (const shot of shots.value) {
    const node = byRef.get(shot.id)
    if (!node) continue
    for (const asset of data.assets.filter(item => item.lineage.shotId === shot.id)) {
      const assetNode = nodes.value.find(item => item.kind === 'asset' && item.refId === asset.id)
      if (!assetNode) continue
      list.push({
        id: `${shot.id}-${asset.id}`,
        d: curveBetween(
          node.x + node.w / 2,
          node.y + node.h,
          assetNode.x + assetNode.w / 2,
          assetNode.y,
          false,
        ),
        kind: 'asset',
        active: shot.id === store.selectedShotId,
      })
    }
  }
  return list
})

// ---- wiring：首帧接线 ---------------------------------------------------- //
// 端口贴在卡片标题行的高度上（卡片内边距 + 标题行一半）；卡片本身 overflow:hidden，
// 所以端口作为舞台里的独立元素渲染，不挂在卡片内部。
const PORT_Y = 17

interface PortSpot {
  nodeId: string
  side: 'in' | 'out'
  x: number
  y: number
  shotId?: string
}

const wireSources = computed(() => {
  const map = new Map<string, WireSource | null>()
  if (!project.value) return map
  for (const node of displayNodes.value) map.set(node.id, wireSourceOf(project.value, node))
  return map
})

const ports = computed<PortSpot[]>(() =>
  displayNodes.value.flatMap((node) => {
    const y = node.y + PORT_Y
    if (node.kind === 'shot') {
      return [
        { nodeId: node.id, side: 'in' as const, x: node.x, y, shotId: node.refId },
        { nodeId: node.id, side: 'out' as const, x: node.x + node.w, y },
      ]
    }
    return wireSources.value.get(node.id)
      ? [{ nodeId: node.id, side: 'out' as const, x: node.x + node.w, y }]
      : []
  }),
)

/** 接线中的那条橡皮筋：从输出口跟到指针。 */
const wiring = ref<{ nodeId: string; x: number; y: number } | null>(null)
const wireTarget = ref<string | null>(null)
const wireBusy = ref(false)
const linkMenu = ref<string | null>(null)
const wireSource = computed<WireSource | null>(() =>
  wiring.value ? wireSources.value.get(wiring.value.nodeId) || null : null,
)
const wirePort = computed(() =>
  wiring.value
    ? ports.value.find(port => port.side === 'out' && port.nodeId === wiring.value!.nodeId) || null
    : null,
)
const wirePath = computed(() => {
  const from = wirePort.value
  const to = wiring.value
  return from && to ? curveBetween(from.x, from.y, to.x, to.y, true) : ''
})

/**
 * 线是首帧数据的投影（见 studio/wiring.ts）。两端都在画布上才画长线；
 * 来源不在画布上（例如流程模式下的独立图片）时没有线可画，标签直接落在
 * 目标镜头的首帧口旁 —— 照样可点、可断开，不因为画不出线就断不掉。
 */
const linkEdges = computed<CanvasEdge[]>(() => {
  const data = project.value
  if (!data) return []
  const nodeOf = (kind: 'shot' | 'asset', refId: string) =>
    displayNodes.value.find(node => node.kind === kind && node.refId === refId)
  return firstFrameLinks(data).flatMap((link) => {
    const to = nodeOf('shot', link.toShotId)
    if (!to) return []
    const from = link.source.kind === 'shot'
      ? nodeOf('shot', link.source.shotId)
      : nodeOf('asset', link.source.assetId)
    const label = t(
      link.via === 'last_frame' ? 'studio.canvas.wireLinkLast' : 'studio.canvas.wireLinkImage',
    )
    const active
      = link.toShotId === store.selectedShotId
      || (link.source.kind === 'shot' && link.source.shotId === store.selectedShotId)
    const inPort = { x: to.x, y: to.y + PORT_Y }
    if (!from) {
      return [{
        id: link.id,
        kind: 'link' as const,
        d: '',
        active,
        label,
        toShotId: link.toShotId,
        mid: { x: inPort.x, y: inPort.y },
        anchored: true,
      }]
    }
    return [{
      id: link.id,
      kind: 'link' as const,
      d: curveBetween(from.x + from.w, from.y + PORT_Y, inPort.x, inPort.y, true),
      active,
      label,
      toShotId: link.toShotId,
      mid: { x: (from.x + from.w + inPort.x) / 2, y: (from.y + to.y) / 2 + PORT_Y },
    }]
  })
})

const edges = computed<CanvasEdge[]>(() => [...baseEdges.value, ...linkEdges.value])

// ---- modules / quality --------------------------------------------------- //
const MODULE_LABEL: Record<WorkflowKind, string> = {
  script: 'studio.workflow.nodeScript',
  shot: 'studio.workflow.nodeShot',
  prompt: 'studio.workflow.nodePrompt',
  continuity: 'studio.workflow.nodeContinuity',
  sound: 'studio.workflow.nodeSound',
  generate: 'studio.workflow.nodeGenerate',
  asset: 'studio.workflow.nodeAsset',
  review: 'studio.workflow.nodeReview',
  canvas: 'studio.workflow.nodeCanvas',
}

function modulesFor(shot: Shot) {
  return workflowNodesFor(project.value!, shot.id)
}

function moduleStatus(shot: Shot, kind: WorkflowKind) {
  return modulesFor(shot).find(node => node.kind === kind)?.status || 'idle'
}

function qualityIssues(shot: Shot): number {
  return QUALITY_CHECKS.filter(
    item => shot.quality?.checks?.[item.id]?.status === 'fail',
  ).length
}

// ---- interaction --------------------------------------------------------- //
function nodeStyle(node: CanvasNode) {
  return {
    left: `${node.x}px`,
    top: `${node.y}px`,
    width: `${node.w}px`,
    height: `${node.h}px`,
  }
}

function onNodePointerDown(event: PointerEvent, node: CanvasNode) {
  event.stopPropagation()
  // 自由模式下镜头、素材、备注都能拖；流程模式的位置由镜头顺序算出，不手动挪。
  if (mode.value !== 'free') return
  if (event.button !== 0) return
  const p = stagePoint(event)
  dragging.value = { id: node.id, dx: p.x - node.x, dy: p.y - node.y }
  ;(event.target as HTMLElement).setPointerCapture?.(event.pointerId)
}

/** 指针位置换算成舞台坐标（已扣除平移与缩放）。 */
function stagePoint(event: { clientX: number; clientY: number }) {
  const rect = viewportEl.value?.getBoundingClientRect()
  if (!rect) return { x: 0, y: 0 }
  return {
    x: (event.clientX - rect.left - offset.value.x) / zoom.value,
    y: (event.clientY - rect.top - offset.value.y) / zoom.value,
  }
}

function onPointerMove(event: PointerEvent) {
  // 接线中：橡皮筋跟到指针，并找出指针下方的首帧口。
  if (wiring.value) {
    const p = stagePoint(event)
    wiring.value.x = p.x
    wiring.value.y = p.y
    wireTarget.value
      = document
        .elementFromPoint(event.clientX, event.clientY)
        ?.closest<HTMLElement>('[data-port-in]')
        ?.dataset.portIn || null
    return
  }
  const rect = viewportEl.value?.getBoundingClientRect()
  if (!rect) return
  if (dragging.value) {
    const px = (event.clientX - rect.left - offset.value.x) / zoom.value
    const py = (event.clientY - rect.top - offset.value.y) / zoom.value
    store.moveNode(dragging.value.id, px - dragging.value.dx, py - dragging.value.dy)
    return
  }
  if (panning.value) {
    store.setViewport({
      x: panning.value.vx + (event.clientX - panning.value.x),
      y: panning.value.vy + (event.clientY - panning.value.y),
    })
  }
}

function onPointerUp() {
  if (wiring.value) {
    const source = wireSource.value
    const target = wireTarget.value
    wiring.value = null
    wireTarget.value = null
    if (canWire(source, target)) void applyWire(source!, target!)
    return
  }
  dragging.value = null
  panning.value = null
}

function onCanvasPointerDown(event: PointerEvent) {
  if (event.button !== 0) return
  linkMenu.value = null
  panning.value = {
    x: event.clientX,
    y: event.clientY,
    vx: offset.value.x,
    vy: offset.value.y,
  }
}

function portTitle(port: PortSpot): string {
  if (port.side === 'in') {
    const shot = port.shotId ? shotById(port.shotId) : null
    const first = shot?.firstFrameAssetId ? assetById(shot.firstFrameAssetId) : null
    return first
      ? t('studio.canvas.wireFirstFrameOf', { name: first.name })
      : t('studio.canvas.wireIn')
  }
  if (!wireSources.value.get(port.nodeId)) return t('studio.canvas.wireNoSource')
  const node = displayNodes.value.find(item => item.id === port.nodeId)
  return t(node?.kind === 'shot' ? 'studio.canvas.wireOutShot' : 'studio.canvas.wireOutAsset')
}

/** 只有输出口能起线；没有可用画面的输出口不起线（提示里说明原因）。 */
function onPortPointerDown(event: PointerEvent, port: PortSpot) {
  event.stopPropagation()
  if (event.button !== 0 || port.side !== 'out' || wireBusy.value) return
  if (!wireSources.value.get(port.nodeId)) return
  linkMenu.value = null
  wiring.value = { nodeId: port.nodeId, x: port.x, y: port.y }
  ;(event.currentTarget as HTMLElement | null)?.setPointerCapture?.(event.pointerId)
}

async function applyWire(source: WireSource, shotId: string) {
  wireBusy.value = true
  try {
    // 接上后选中目标镜头：线、首帧口、参数面板都跟着它走。
    if (await store.wireFirstFrame(source.assetId, shotId)) store.selectedShotId = shotId
  } finally {
    wireBusy.value = false
  }
}

function unlink(shotId: string) {
  linkMenu.value = null
  void store.unlinkFirstFrame(shotId)
}

/**
 * 删除镜头（StudioCanvas 一侧的 A-06 同类缺口，2026-12-01）。
 * 级联删除：shots 里的一行、所属分场的 shotIds 引用、free 模式画布上
 * 指向该镜头的节点、该镜头的工作流节点与连线；选中态被删时落到首个
 * 剩余镜头（无剩余时为空串，与 store 的 boot 约定一致）。
 * 镜头编号（S 号）按剩余顺序重排，保持连续。
 * 已生成的产物（assets）不删：它们是已落盘的文件，删镜头 ≠ 删文件；
 * 首帧连线随镜头对象一起消失，不留悬空引用。
 * 保存走既有防抖：store.markDirty()（touch → save）；镜头删减会触发
 * 画布已有的 shots watch，装配顺序随之同步。删除立即生效，无撤销。
 */
function deleteShot(shotId: string): boolean {
  const data = project.value
  if (!data) return false
  const index = data.shots.findIndex(shot => shot.id === shotId)
  if (index === -1) return false
  data.shots.splice(index, 1)
  for (const scene of data.scenes) {
    scene.shotIds = scene.shotIds.filter(id => id !== shotId)
  }
  data.canvas.nodes = data.canvas.nodes.filter(
    node => !(node.kind === 'shot' && node.refId === shotId),
  )
  const workflowNodeIds = new Set(
    data.workflow.nodes.filter(node => node.shotId === shotId).map(node => node.id),
  )
  data.workflow.nodes = data.workflow.nodes.filter(node => node.shotId !== shotId)
  data.workflow.edges = data.workflow.edges.filter(
    edge => !workflowNodeIds.has(edge.from) && !workflowNodeIds.has(edge.to),
  )
  ;[...data.shots]
    .sort((a, b) => a.index - b.index)
    .forEach((shot, i) => { shot.index = i + 1 })
  if (store.selectedShotId === shotId) {
    store.selectedShotId = data.shots[0]?.id ?? ''
  }
  store.markDirty()
  return true
}

/**
 * 删除画布节点（仅 free 模式有独立节点可删；flow 模式的节点由 shots
 * 算出，没有独立节点，删镜头请用 deleteShot）。
 * 只移出画布：kind 为 'shot' 的节点被移出后镜头本身仍在项目里，切回
 * flow 模式会重新出现；资产节点被移出后资产文件本身不删。
 * 保存同样走 store.markDirty()。删除立即生效，无撤销。
 */
function removeNode(nodeId: string): boolean {
  const data = project.value
  if (!data || mode.value !== 'free') return false
  const index = data.canvas.nodes.findIndex(node => node.id === nodeId)
  if (index === -1) return false
  data.canvas.nodes.splice(index, 1)
  store.markDirty()
  return true
}

function onWheel(event: WheelEvent) {
  if (event.ctrlKey || event.metaKey) {
    event.preventDefault()
    const next = Math.min(2.4, Math.max(0.28, zoom.value * (event.deltaY > 0 ? 0.92 : 1.08)))
    store.setViewport({ zoom: Number(next.toFixed(3)) })
    return
  }
  store.setViewport({
    x: offset.value.x - event.deltaX,
    y: offset.value.y - event.deltaY,
  })
}

function zoomBy(factor: number) {
  const next = Math.min(2.4, Math.max(0.28, zoom.value * factor))
  store.setViewport({ zoom: Number(next.toFixed(3)) })
}

function fitView() {
  const rect = viewportEl.value?.getBoundingClientRect()
  const list = displayNodes.value
  if (!rect || !list.length) {
    store.setViewport({ x: 0, y: 0, zoom: 1 })
    return
  }
  const minX = Math.min(...list.map(node => node.x))
  const minY = Math.min(...list.map(node => node.y))
  const maxX = Math.max(...list.map(node => node.x + node.w))
  const maxY = Math.max(...list.map(node => node.y + node.h))
  const width = Math.max(1, maxX - minX)
  const height = Math.max(1, maxY - minY)
  // 顶部那条浮动工具条不参与取景：否则 Fit 会把第一排卡片正好塞到它下面。
  const usableHeight = Math.max(160, rect.height - TOP_INSET)
  const next = Math.min(1.18, Math.max(0.28, Math.min((rect.width - 48) / width, (usableHeight - 24) / height)))
  store.setViewport({
    x: Math.round((rect.width - width * next) / 2 - minX * next),
    y: Math.round(TOP_INSET + (usableHeight - height * next) / 2 - minY * next),
    zoom: Number(next.toFixed(3)),
  })
}

function selectNode(node: CanvasNode) {
  if (node.kind === 'shot') {
    store.selectedShotId = node.refId
  } else if (node.kind === 'asset') {
    openAsset(node.refId)
  }
}

function openModule(shot: Shot, kind: WorkflowKind) {
  store.selectedShotId = shot.id
  emit('module', { shotId: shot.id, kind })
}

function openAsset(assetId: string) {
  const data = project.value
  const asset = assetById(assetId)
  if (!data || !asset) return
  store.selectedAssetId = assetId
  preview.value = { url: assetUrl(data.id, assetId), title: asset.name }
}

function openShotPreview(shot: Shot) {
  const clip = selectedClip(shot)
  if (clip) openAsset(clip.id)
}

// preload="metadata" alone leaves Chromium on a blank first frame (readyState 4,
// currentTime 0). A tiny seek forces the decoder to paint frame 0 without autoplay.
function primeVideo(event: Event) {
  const video = event.currentTarget as HTMLVideoElement | null
  if (!video || video.readyState < 1) return
  try {
    if (video.currentTime === 0) video.currentTime = 0.2
  } catch (error) {
    console.warn('[F10] video seek rejected; metadata/preview badge kept', error)
  }
}

function hoverVideo(event: Event, play: boolean) {
  const video = (event.currentTarget as HTMLElement).querySelector('video')
  if (!video) return
  if (play) {
    void video.play().catch((error) => {
      console.warn('[F10] hover preview playback blocked', error)
    })
  }
  else video.pause()
}

function startNote(shot: Shot) {
  editingNote.value = shot.id
  noteDraft.value = shot.note || shot.intent || ''
}

function commitNote(shot: Shot) {
  store.patchShot(shot.id, { note: noteDraft.value.trim() })
  editingNote.value = ''
}

// ---- assembly ------------------------------------------------------------ //
// Keep the assembly as a dock: expanded by default it would eat the whole
// viewport on a 1920x1080 desktop and hide the actual node cards.
const assemblyOpen = ref(false)
const assemblyOrder = ref<string[]>([])
const excludedIds = ref<string[]>([])
const assemblyPlaying = ref(false)
const assemblyIndex = ref(0)
const assembling = ref(false)

function syncAssemblyOrder() {
  const ids = shots.value.map(shot => shot.id)
  assemblyOrder.value = [
    ...assemblyOrder.value.filter(id => ids.includes(id)),
    ...ids.filter(id => !assemblyOrder.value.includes(id)),
  ]
  excludedIds.value = excludedIds.value.filter(id => ids.includes(id))
}

watch(() => shots.value.map(shot => shot.id).join('|'), syncAssemblyOrder, { immediate: true })

interface AssemblyItem {
  shot: Shot
  asset: Asset
  included: boolean
}

const assemblyItems = computed<AssemblyItem[]>(() =>
  assemblyOrder.value
    .map((id) => {
      const shot = shotById(id)
      const asset = shot ? selectedClip(shot) : null
      return shot && asset ? { shot, asset, included: !excludedIds.value.includes(id) } : null
    })
    .filter((item): item is AssemblyItem => item !== null),
)

const includedItems = computed(() => assemblyItems.value.filter(item => item.included))
const assemblyDuration = computed(() =>
  includedItems.value.reduce((sum, item) => sum + (item.shot.stage.durationSec || item.shot.durationSec || 0), 0),
)

function toggleIncluded(shotId: string) {
  excludedIds.value = excludedIds.value.includes(shotId)
    ? excludedIds.value.filter(id => id !== shotId)
    : [...excludedIds.value, shotId]
}

function moveAssembly(shotId: string, delta: number) {
  const index = assemblyOrder.value.indexOf(shotId)
  const target = index + delta
  if (index < 0 || target < 0 || target >= assemblyOrder.value.length) return
  const next = [...assemblyOrder.value]
  ;[next[index], next[target]] = [next[target], next[index]]
  assemblyOrder.value = next
}

function currentAssemblyItem(): AssemblyItem | null {
  return includedItems.value[assemblyIndex.value] || null
}

function startAssemblyPreview() {
  if (!includedItems.value.length) return
  assemblyIndex.value = 0
  assemblyPlaying.value = true
}

function nextAssembly() {
  if (assemblyIndex.value + 1 >= includedItems.value.length) {
    assemblyPlaying.value = false
    return
  }
  assemblyIndex.value += 1
}

async function exportAssemblyMp4() {
  const data = project.value
  if (!data || !includedItems.value.length || assembling.value) return
  assembling.value = true
  try {
    const created = await store.renderAssembly(
      includedItems.value.map(item => ({ shotId: item.shot.id, assetId: item.asset.id })),
    )
    if (created) {
      preview.value = { url: assetUrl(data.id, created.id), title: created.name }
    }
  } finally {
    assembling.value = false
  }
}

function exportAssemblyManifest() {
  const data = project.value
  if (!data) return
  const payload = {
    schema: 'marguerite.studio.assembly/v1',
    projectId: data.id,
    title: data.title,
    exportedAt: new Date().toISOString(),
    durationSec: assemblyDuration.value,
    segments: includedItems.value.map((item, index) => ({
      index: index + 1,
      shotId: item.shot.id,
      shotIndex: item.shot.index,
      title: item.shot.title,
      assetId: item.asset.id,
      durationSec: item.shot.stage.durationSec || item.shot.durationSec,
      note: item.shot.note || '',
    })),
  }
  const blob = new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json' })
  const url = URL.createObjectURL(blob)
  const anchor = document.createElement('a')
  anchor.href = url
  anchor.download = `${data.id}-assembly.json`
  anchor.click()
  URL.revokeObjectURL(url)
}

watch(
  () => project.value?.id,
  async id => {
    if (!id) return
    await nextTick()
    // Flow mode gets a readable first view (detail first, Fit shows all cards).
    if (mode.value === 'flow') store.setViewport(FLOW_VIEW)
  },
  { immediate: true },
)

function onGlobalKeydown(event: KeyboardEvent) {
  if (event.key === 'Delete') {
    // A-06 同款：选中镜头后按 Delete 删除该镜头。输入框 / 文本域 /
    // 预览 / 搜索 / 播放 / 接线进行中时不触发，避免误触。
    const target = event.target as HTMLElement | null
    if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)) return
    if (preview.value || searchOpen.value || assemblyPlaying.value || wiring.value) return
    if (store.selectedShotId) deleteShot(store.selectedShotId)
    return
  }
  if (event.key !== 'Escape') return
  // Esc 的第一顺位是取消进行中的接线，其次收起断开菜单。
  if (wiring.value) {
    wiring.value = null
    wireTarget.value = null
  }
  linkMenu.value = null
  if (preview.value) preview.value = null
  if (assemblyPlaying.value) assemblyPlaying.value = false
  if (searchOpen.value) searchOpen.value = false
}

onMounted(() => window.addEventListener('keydown', onGlobalKeydown))

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onGlobalKeydown)
  dragging.value = null
  panning.value = null
  wiring.value = null
})
</script>

<template>
  <section class="studio-canvas" data-testid="studio-canvas">
    <header class="studio-canvas__bar">
      <span class="studio-canvas__label">{{ t('studio.canvas.title') }}</span>
      <div class="mode-switch" role="group" :aria-label="t('studio.canvas.mode')">
        <button
          type="button"
          class="mode-switch__btn"
          :class="{ 'is-on': mode === 'flow' }"
          @click="setMode('flow')"
        >
          {{ t('studio.canvas.modeFlow') }}
        </button>
        <button
          type="button"
          class="mode-switch__btn"
          :class="{ 'is-on': mode === 'free' }"
          @click="setMode('free')"
        >
          {{ t('studio.canvas.modeFree') }}
        </button>
      </div>
      <span class="studio-canvas__hint" :class="{ 'is-wiring': wiring }" data-testid="canvas-hint">
        <template v-if="wiring">
          {{ wireTarget && canWire(wireSource, wireTarget) ? t('studio.canvas.wirePickTarget') : t('studio.canvas.wireHint') }}
        </template>
        <template v-else>
          {{ mode === 'flow' ? t('studio.canvas.hintFlow') : t('studio.canvas.hint') }} · {{ t('studio.canvas.wireHintShort') }}
        </template>
      </span>
      <div class="studio-canvas__tools">
        <button class="mini" type="button" @click="zoomBy(0.9)">−</button>
        <span class="mini-num">{{ Math.round(zoom * 100) }}%</span>
        <button class="mini" type="button" @click="zoomBy(1.1)">＋</button>
        <button class="mini" type="button" @click="fitView">{{ t('studio.canvas.fit') }}</button>
        <button v-if="mode === 'free'" class="mini" type="button" @click="store.resetCanvas()">
          {{ t('studio.canvas.relayout') }}
        </button>
        <button class="mini" type="button" data-testid="canvas-content-search" @click="searchOpen = true">
          {{ t('contentSearch.openShort') }}
        </button>
      </div>
    </header>

    <ContentSearchPanel
      v-if="searchOpen"
      :open="searchOpen"
      :preset-types="canvasPreset"
      :preset-project="project?.id || ''"
      @close="searchOpen = false"
    />

    <div v-if="mode === 'flow' && project" class="script-rail" :class="{ 'is-open': scriptOpen }">
      <div class="script-rail__head">
        <button
          type="button"
          class="script-rail__toggle"
          :aria-expanded="scriptOpen"
          @click="scriptOpen = !scriptOpen"
        >
          <span class="script-rail__chev">{{ scriptOpen ? '▾' : '▸' }}</span>
          <span class="script-rail__title">{{ t('studio.canvas.scriptTitle') }}</span>
        </button>
        <span class="script-rail__meta">
          {{ t('studio.canvas.scriptMeta', { scenes: project.scenes.length, shots: shots.length }) }}
        </span>
        <span v-if="!scriptOpen" class="script-rail__inline">
          {{ project.brief.logline || project.brief.style || t('studio.canvas.scriptEmpty') }}
        </span>
      </div>
      <p v-if="scriptOpen" class="script-rail__logline">
        {{ project.brief.logline || project.brief.style || t('studio.canvas.scriptEmpty') }}
      </p>
      <div v-if="scriptOpen" class="script-rail__beats">
        <button
          v-for="shot in shots"
          :key="shot.id"
          type="button"
          class="beat"
          :class="{ 'is-active': shot.id === store.selectedShotId }"
          :title="shot.action || shot.title"
          @click="store.selectedShotId = shot.id"
        >
          <b>S{{ shot.index }}</b>
          <span>{{ shot.action || shot.title || t('studio.canvas.shotFallback') }}</span>
        </button>
      </div>
    </div>

    <div
      ref="viewportEl"
      class="studio-canvas__viewport"
      @pointerdown="onCanvasPointerDown"
      @pointermove="onPointerMove"
      @pointerup="onPointerUp"
      @pointercancel="onPointerUp"
      @wheel.prevent="onWheel"
    >
      <div
        class="studio-canvas__stage"
        :class="{ 'is-wiring': wiring }"
        :style="{
          width: `${stageExtent.width}px`,
          height: `${stageExtent.height}px`,
          transform: `translate(${offset.x}px, ${offset.y}px) scale(${zoom})`,
        }"
      >
        <svg class="edges" :width="stageExtent.width" :height="stageExtent.height" aria-hidden="true">
          <defs>
            <marker id="studio-arrow" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
              <path d="M 0 0 L 10 5 L 0 10 z" fill="currentColor" />
            </marker>
            <marker id="studio-arrow-link" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
              <path d="M 0 0 L 10 5 L 0 10 z" style="fill: var(--accent)" />
            </marker>
          </defs>
          <path
            v-for="edge in edges"
            :key="edge.id"
            :d="edge.d"
            class="edge"
            :class="[`edge--${edge.kind}`, { 'is-active': edge.active }]"
            :marker-end="edge.kind === 'link' ? 'url(#studio-arrow-link)' : edge.kind === 'shot' ? 'url(#studio-arrow)' : undefined"
          />
          <path v-if="wiring" class="edge edge--wire" :d="wirePath" marker-end="url(#studio-arrow-link)" />
        </svg>

        <!-- 端口与线上的标签：舞台内的独立元素，不挂在会裁切的卡片里。 -->
        <template v-for="port in ports" :key="`${port.nodeId}:${port.side}`">
          <button
            v-if="port.side === 'out'"
            type="button"
            class="port port--out"
            :class="{ 'is-dead': !wireSources.get(port.nodeId) }"
            :style="{ left: `${port.x}px`, top: `${port.y}px` }"
            :title="portTitle(port)"
            :aria-label="portTitle(port)"
            :data-port-out="port.nodeId"
            :data-testid="`studio-port-out-${port.nodeId}`"
            @pointerdown="onPortPointerDown($event, port)"
          >
            <span class="port__dot" />
          </button>
          <span
            v-else
            class="port port--in"
            :class="{
              'is-live': shotById(port.shotId || '')?.firstFrameAssetId,
              'is-target': port.shotId === wireTarget,
              'is-invalid': port.shotId === wireTarget && !canWire(wireSource, wireTarget),
            }"
            :style="{ left: `${port.x}px`, top: `${port.y}px` }"
            :title="portTitle(port)"
            :data-port-in="port.shotId"
            :data-testid="`studio-port-in-${port.shotId}`"
          >
            <span class="port__dot" />
          </span>
        </template>

        <div
          v-for="edge in linkEdges"
          :key="`chip-${edge.id}`"
          class="wire-chip"
          :class="{ 'is-anchored': edge.anchored }"
          :style="{ left: `${edge.mid?.x ?? 0}px`, top: `${edge.mid?.y ?? 0}px` }"
          @pointerdown.stop
        >
          <button
            type="button"
            class="wire-chip__btn"
            :aria-expanded="linkMenu === edge.id"
            :data-testid="`studio-wire-label-${edge.toShotId}`"
            @click.stop="linkMenu = linkMenu === edge.id ? null : edge.id"
          >
            {{ edge.label }}
          </button>
          <button
            v-if="linkMenu === edge.id"
            type="button"
            class="wire-chip__unlink"
            data-testid="studio-wire-unlink"
            @click.stop="unlink(edge.toShotId || '')"
          >
            {{ t('studio.canvas.wireUnlink') }}
          </button>
        </div>

        <article
          v-for="node in displayNodes"
          :key="node.id"
          class="card"
          :data-shot-id="node.kind === 'shot' ? node.refId : undefined"
          :class="[
            `card--${node.kind}`,
            {
              'is-active':
                (node.kind === 'shot' && node.refId === store.selectedShotId) ||
                (node.kind === 'asset' && node.refId === store.selectedAssetId),
              'is-compact': mode === 'free',
              'is-wire-target': node.kind === 'shot' && node.refId === wireTarget,
              'is-wiring-dim': Boolean(wiring) && !(node.kind === 'shot' && node.refId === wireTarget),
            },
          ]"
          :style="nodeStyle(node)"
          @pointerdown="onNodePointerDown($event, node)"
          @click.stop="selectNode(node)"
        >
          <template v-if="node.kind === 'shot' && shotById(node.refId)">
            <div class="card__head">
              <span class="card__index">S{{ shotById(node.refId)!.index }}</span>
              <span class="card__title">{{ shotById(node.refId)!.title || t('studio.canvas.shotFallback') }}</span>
              <span class="dot" :class="`dot--${shotById(node.refId)!.status}`" />
              <!-- 删除镜头（A-06 同类）：级联删镜头、分场引用、画布节点与工作流
                   节点/连线；已生成的视频文件不删。文案暂用中文原文，待补
                   studio.canvas.deleteShot / removeFromCanvas i18n 键。 -->
              <button
                type="button"
                class="mini card__delete"
                :data-testid="`studio-shot-delete-${shotById(node.refId)!.id}`"
                :title="t('studio.canvas.deleteShotTitle')"
                @click.stop="deleteShot(shotById(node.refId)!.id)"
              >{{ t('studio.canvas.deleteShot') }}</button>
              <button
                v-if="mode === 'free'"
                type="button"
                class="mini card__delete"
                :data-testid="`studio-node-remove-${node.id}`"
                :title="t('studio.canvas.removeShotNodeTitle')"
                @click.stop="removeNode(node.id)"
              >{{ t('studio.canvas.removeFromCanvas') }}</button>
            </div>
            <div
              class="shot-media"
              @click.stop="openShotPreview(shotById(node.refId)!)"
              @mouseenter="hoverVideo($event, true)"
              @mouseleave="hoverVideo($event, false)"
            >
              <video
                v-if="thumbForShot(shotById(node.refId)!)"
                :src="thumbForShot(shotById(node.refId)!) || ''"
                :poster="posterForShot(shotById(node.refId)!) || undefined"
                :preload="posterForShot(shotById(node.refId)!) ? 'none' : 'metadata'"
                muted
                loop
                playsinline
                @loadedmetadata="primeVideo"
              />
              <div v-else class="card__empty">
                {{ activePrompt(shotById(node.refId)!) ? t('studio.canvas.toGenerate') : t('studio.canvas.noPrompt') }}
              </div>
              <span v-if="thumbForShot(shotById(node.refId)!)" class="shot-media__badge">
                {{ t('studio.canvas.preview') }}
              </span>
            </div>

            <div class="shot-note" @click.stop>
              <textarea
                v-if="editingNote === shotById(node.refId)!.id"
                v-model="noteDraft"
                class="shot-note__input"
                rows="2"
                :placeholder="t('studio.canvas.notePlaceholder')"
                @blur="commitNote(shotById(node.refId)!)"
                @keydown.enter.exact.prevent="commitNote(shotById(node.refId)!)"
                @keydown.esc="editingNote = ''"
              />
              <button v-else type="button" class="shot-note__button" @click="startNote(shotById(node.refId)!)">
                <span class="shot-note__label">{{ t('studio.canvas.annotation') }}</span>
                <span class="shot-note__text">
                  {{ shotById(node.refId)!.note || shotById(node.refId)!.intent || t('studio.canvas.noteEmpty') }}
                </span>
              </button>
            </div>

            <div class="modules" @click.stop>
              <button
                v-for="kind in WORKFLOW_KINDS"
                :key="kind"
                type="button"
                class="module"
                :class="`s--${moduleStatus(shotById(node.refId)!, kind)}`"
                :title="`${t(MODULE_LABEL[kind])} · ${t(`studio.workflow.status.${moduleStatus(shotById(node.refId)!, kind)}`)}`"
                @click="openModule(shotById(node.refId)!, kind)"
              >
                <span class="module__dot" />
                <span class="module__label">{{ t(MODULE_LABEL[kind]) }}</span>
              </button>
            </div>

            <div class="asset-strip" @click.stop>
              <button
                v-for="asset in assetsForShot(shotById(node.refId)!.id)"
                :key="asset.id"
                type="button"
                class="asset-thumb"
                :class="{ 'is-selected': asset.id === shotById(node.refId)!.selectedClipAssetId }"
                :data-kind="asset.kind"
                :title="`${asset.name} · ${formatBytes(asset.bytes)}`"
                @click="openAsset(asset.id)"
              >
                <!-- 卡片资产条只做“有/无”提示，预加载 28 条视频元数据会触发网关限流。 -->
                <video v-if="asset.kind === 'video'" :src="assetUrl(project!.id, asset.id)" muted preload="none" />
                <img
                  v-else-if="asset.kind === 'image'"
                  :src="assetUrl(project!.id, asset.id)"
                  :alt="asset.name"
                  loading="lazy"
                  decoding="async"
                />
                <span>{{ asset.kind === 'video' ? 'V' : asset.kind === 'image' ? 'I' : 'A' }}</span>
              </button>
              <span v-if="!assetsForShot(shotById(node.refId)!.id).length" class="asset-strip__empty">
                {{ t('studio.canvas.assetsEmpty') }}
              </span>
            </div>

            <div class="card__meta">
              <span>{{ shotById(node.refId)!.stage.durationSec || 0 }}s</span>
              <span>{{ Math.round(shotById(node.refId)!.stage.focalLengthMm || 0) }}mm</span>
              <span v-if="qualityIssues(shotById(node.refId)!)" class="quality-badge">
                QA {{ qualityIssues(shotById(node.refId)!) }}
              </span>
              <span v-if="latestJob(project!, shotById(node.refId)!.id)?.status === 'running'" class="card__running">
                {{ t('studio.canvas.generating', { progress: latestJob(project!, shotById(node.refId)!.id)?.progress || 0 }) }}
              </span>
            </div>
          </template>

          <template v-else-if="node.kind === 'asset' && assetById(node.refId)">
            <div class="card__head">
              <span class="card__index card__index--asset">{{ t('studio.canvas.assetLabel') }}</span>
              <span class="card__title">{{ assetById(node.refId)!.name }}</span>
              <button
                v-if="mode === 'free'"
                type="button"
                class="mini card__delete"
                :data-testid="`studio-node-remove-${node.id}`"
                :title="t('studio.canvas.removeAssetNodeTitle')"
                @click.stop="removeNode(node.id)"
              >{{ t('studio.canvas.removeFromCanvas') }}</button>
            </div>
            <div class="card__media">
              <video
                v-if="assetById(node.refId)!.kind === 'video'"
                :src="assetUrl(project!.id, node.refId)"
                muted
                playsinline
                preload="metadata"
                @loadedmetadata="primeVideo"
              />
              <img
                v-else-if="assetById(node.refId)!.kind === 'image'"
                :src="assetUrl(project!.id, node.refId)"
                :alt="assetById(node.refId)!.name"
                loading="lazy"
                decoding="async"
              />
              <div v-else class="card__empty">{{ t('studio.canvas.assetEmpty') }}</div>
            </div>
            <div class="card__meta">
              <span>{{ formatBytes(assetById(node.refId)!.bytes) }}</span>
              <span v-if="assetById(node.refId)!.lineage.shotId">{{ t('studio.canvas.fromShot') }}</span>
            </div>
          </template>

          <template v-else>
            <div class="card__head">
              <span class="card__index">{{ t('studio.canvas.noteLabel') }}</span>
              <button
                v-if="mode === 'free'"
                type="button"
                class="mini card__delete"
                :data-testid="`studio-node-remove-${node.id}`"
                :title="t('studio.canvas.removeNodeTitle')"
                @click.stop="removeNode(node.id)"
              >{{ t('studio.canvas.removeFromCanvas') }}</button>
            </div>
            <div class="card__note">{{ t('studio.canvas.noteBody') }}</div>
          </template>
        </article>

        <p v-if="!displayNodes.length" class="studio-canvas__empty">{{ t('studio.canvas.empty') }}</p>
      </div>
    </div>

    <section class="assembly" :class="{ 'is-collapsed': !assemblyOpen }">
      <header class="assembly__bar">
        <button type="button" class="assembly__toggle" @click="assemblyOpen = !assemblyOpen">
          <span class="assembly__title">{{ t('studio.canvas.assembly') }}</span>
          <span class="assembly__meta">
            {{ t('studio.canvas.assemblyMeta', { included: includedItems.length, total: assemblyItems.length, seconds: assemblyDuration }) }}
          </span>
        </button>
        <div class="assembly__actions">
          <button type="button" class="mini" :disabled="!includedItems.length" @click="startAssemblyPreview">
            {{ t('studio.canvas.assemblyPreview') }}
          </button>
          <button type="button" class="mini" :disabled="!includedItems.length" @click="exportAssemblyManifest">
            {{ t('studio.canvas.assemblyExport') }}
          </button>
          <button
            type="button"
            class="mini assembly__render"
            :disabled="!includedItems.length || assembling"
            @click="exportAssemblyMp4"
          >
            {{ assembling ? t('studio.canvas.assemblyRendering') : t('studio.canvas.assemblyRender') }}
          </button>
        </div>
      </header>
      <div v-if="assemblyOpen" class="assembly__strip">
        <div v-for="(item, index) in assemblyItems" :key="item.shot.id" class="assembly__item" :class="{ 'is-off': !item.included }">
          <button
            type="button"
            class="assembly__thumb"
            :title="item.asset.name"
            @click="openAsset(item.asset.id)"
          >
            <video
              :src="assetUrl(project!.id, item.asset.id)"
              :poster="posterForShot(item.shot) || undefined"
              muted
              preload="none"
            />
            <span>▶ S{{ item.shot.index }}</span>
          </button>
          <div class="assembly__body">
            <span class="assembly__name">{{ item.shot.title || item.asset.name }}</span>
            <span class="assembly__time">
              {{ index + 1 }} · {{ item.shot.stage.durationSec || item.shot.durationSec }}s
            </span>
          </div>
          <div class="assembly__item-actions">
            <button type="button" class="mini" :title="t('studio.canvas.moveUp')" @click="moveAssembly(item.shot.id, -1)">↑</button>
            <button type="button" class="mini" :title="t('studio.canvas.moveDown')" @click="moveAssembly(item.shot.id, 1)">↓</button>
            <button type="button" class="mini" @click="toggleIncluded(item.shot.id)">
              {{ item.included ? t('studio.canvas.exclude') : t('studio.canvas.include') }}
            </button>
          </div>
        </div>
        <p v-if="!assemblyItems.length" class="assembly__empty">{{ t('studio.canvas.assemblyEmpty') }}</p>
      </div>
    </section>

    <div v-if="assemblyPlaying && currentAssemblyItem()" class="studio-canvas__preview" @click.self="assemblyPlaying = false">
      <div class="preview-box">
        <div class="preview-box__head">
          <span>S{{ currentAssemblyItem()!.shot.index }} · {{ currentAssemblyItem()!.shot.title }}</span>
          <span>{{ assemblyIndex + 1 }} / {{ includedItems.length }}</span>
        </div>
        <video
          :key="currentAssemblyItem()!.asset.id"
          :src="assetUrl(project!.id, currentAssemblyItem()!.asset.id)"
          controls
          autoplay
          playsinline
          @ended="nextAssembly"
        />
        <button class="mini" type="button" @click="assemblyPlaying = false">{{ t('studio.canvas.close') }}</button>
      </div>
    </div>

    <div v-if="preview" class="studio-canvas__preview" @click.self="preview = null">
      <div class="preview-box">
        <div class="preview-box__head">
          <span>{{ preview.title }}</span>
          <span>{{ t('studio.canvas.previewAsset') }}</span>
        </div>
        <video :src="preview.url" controls autoplay playsinline />
        <div class="preview-box__actions">
          <a class="mini" :href="preview.url" :download="preview.title">{{ t('studio.canvas.download') }}</a>
          <button class="mini" type="button" @click="preview = null">{{ t('studio.canvas.close') }}</button>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.studio-canvas {
  display: flex;
  flex-direction: column;
  min-height: 350px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-surface);
  overflow: hidden;
}
.studio-canvas__bar {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: var(--sp-2) var(--sp-3);
  border-bottom: 1px solid var(--border);
  font-size: 12px;
  flex: 0 0 auto;
}
.studio-canvas__label {
  font-weight: 600;
  letter-spacing: 0.04em;
  color: var(--text);
}
.studio-canvas__hint {
  color: var(--text-dim);
  font-size: 11px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.studio-canvas__tools {
  margin-left: auto;
  display: flex;
  align-items: center;
  gap: 6px;
  flex: 0 0 auto;
}
.mode-switch {
  display: inline-flex;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  overflow: hidden;
}
.mode-switch__btn {
  padding: 3px 9px;
  border: 0;
  background: transparent;
  color: var(--text-dim);
  font-size: 11px;
  cursor: pointer;
}
.mode-switch__btn.is-on {
  color: var(--text);
  background: var(--bg-elevated);
}
.mini {
  padding: 3px 8px;
  font-size: 11px;
  color: var(--text-muted);
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  cursor: pointer;
}
.mini:hover:not(:disabled) {
  color: var(--text);
  background: var(--bg-hover);
}
.mini:disabled {
  opacity: 0.45;
  cursor: default;
}
.mini-num {
  font-variant-numeric: tabular-nums;
  color: var(--text-dim);
  min-width: 40px;
  text-align: center;
}

.script-rail {
  flex: 0 0 auto;
  border-bottom: 1px solid var(--border);
  padding: 8px 12px 7px;
  background: color-mix(in srgb, var(--accent) 4%, var(--bg-surface));
}
.script-rail__head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}
.script-rail__toggle {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 0;
  border: 0;
  background: transparent;
  color: inherit;
  cursor: pointer;
}
.script-rail__chev {
  font-size: 11px;
  color: var(--text-dim);
}
.script-rail__inline {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 11px;
  color: var(--text-muted);
}
.script-rail__title {
  font-size: 12px;
  font-weight: 700;
  color: var(--text);
}
.script-rail__meta {
  font-size: 11px;
  color: var(--text-dim);
}
.script-rail__logline {
  margin: 2px 0 6px;
  font-size: 11px;
  color: var(--text-muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.script-rail__beats {
  display: flex;
  gap: 5px;
  overflow-x: auto;
  padding-bottom: 2px;
}
.beat {
  flex: 0 0 auto;
  max-width: 230px;
  display: flex;
  align-items: baseline;
  gap: 5px;
  padding: 3px 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: var(--bg-elevated);
  color: var(--text-dim);
  font-size: 11px;
  cursor: pointer;
}
.beat:hover,
.beat.is-active {
  color: var(--text);
  border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
}
.beat.is-active {
  background: color-mix(in srgb, var(--accent) 12%, var(--bg-elevated));
}
.beat b {
  color: var(--accent);
  font-variant-numeric: tabular-nums;
}
.beat span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.studio-canvas__viewport {
  position: relative;
  flex: 1;
  min-height: 0;
  overflow: hidden;
  background-image:
    radial-gradient(circle at 1px 1px, color-mix(in srgb, var(--text) 9%, transparent) 1px, transparent 0);
  background-size: 24px 24px;
  cursor: grab;
  touch-action: none;
}
.studio-canvas__viewport:active {
  cursor: grabbing;
}
.studio-canvas__stage {
  position: absolute;
  inset: 0;
  transform-origin: 0 0;
}
.edges {
  position: absolute;
  left: 0;
  top: 0;
  pointer-events: none;
  color: color-mix(in srgb, var(--accent) 50%, transparent);
  overflow: visible;
}
.edge {
  fill: none;
  stroke: color-mix(in srgb, var(--text) 22%, transparent);
  stroke-width: 1.4;
  stroke-dasharray: 5 5;
  opacity: 0.72;
}
.edge--shot {
  stroke: color-mix(in srgb, var(--accent) 55%, transparent);
  stroke-dasharray: none;
}
.edge.is-active {
  stroke: var(--accent);
  stroke-width: 2;
  opacity: 1;
}
/* 首帧接线：实线、全强调色，和「顺序衔接」的虚线箭头一眼分得开；橡皮筋是同色的短虚线。 */
.edge--link {
  stroke: var(--accent);
  stroke-width: 2;
  stroke-dasharray: none;
  opacity: 0.95;
}
.edge--wire {
  stroke: var(--accent);
  stroke-width: 2;
  stroke-dasharray: 6 5;
  opacity: 0.9;
}
.port {
  position: absolute;
  z-index: 5;
  display: grid;
  place-items: center;
  width: 22px;
  height: 22px;
  margin: 0;
  padding: 0;
  transform: translate(-50%, -50%);
  border: 0;
  border-radius: 50%;
  background: transparent;
  cursor: default;
}
.port--out {
  cursor: crosshair;
}
.port--out.is-dead {
  cursor: not-allowed;
}
.port__dot {
  box-sizing: border-box;
  width: 9px;
  height: 9px;
  border: 1.5px solid var(--text-dim);
  border-radius: 50%;
  background: var(--bg-surface);
  transition:
    transform var(--dur-fast) var(--ease-standard),
    border-color var(--dur-fast) var(--ease-standard),
    background var(--dur-fast) var(--ease-standard);
}
.port--out.is-dead .port__dot {
  opacity: 0.4;
}
.port--out:hover .port__dot,
.port--out:focus-visible .port__dot {
  transform: scale(1.4);
  border-color: var(--accent);
}
.port--out:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: 1px;
}
.port--in.is-live .port__dot {
  border-color: var(--accent);
  background: var(--accent);
}
.port--in.is-target .port__dot {
  transform: scale(1.7);
  border-color: var(--accent);
  box-shadow: 0 0 0 4px color-mix(in srgb, var(--accent) 26%, transparent);
}
.port--in.is-invalid .port__dot {
  border-color: var(--danger);
  background: var(--danger);
  box-shadow: 0 0 0 4px color-mix(in srgb, var(--danger) 22%, transparent);
}
/* 接线时压暗无关卡片，「能接到哪」一眼可见。 */
.card.is-wiring-dim {
  opacity: 0.5;
}
.card.is-wire-target {
  border-color: var(--accent);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 45%, transparent), var(--shadow-md);
}
.studio-canvas__hint.is-wiring {
  color: var(--accent);
}
.wire-chip {
  position: absolute;
  z-index: 6;
  display: flex;
  align-items: center;
  gap: 4px;
  transform: translate(-50%, -50%);
  white-space: nowrap;
}
/* 来源不在画布上时没有线，标签贴在目标首帧口的左侧。 */
.wire-chip.is-anchored {
  transform: translate(calc(-100% - 10px), -50%);
}
.wire-chip__btn,
.wire-chip__unlink {
  padding: 1px 7px;
  font: inherit;
  font-size: var(--fs-2xs);
  line-height: 1.5;
  border-radius: var(--radius-pill);
  background: var(--bg-surface);
  cursor: pointer;
}
.wire-chip__btn {
  border: 1px solid color-mix(in srgb, var(--accent) 45%, var(--border));
  color: var(--accent);
}
.wire-chip__btn:hover {
  border-color: var(--accent);
}
.wire-chip__btn:focus-visible,
.wire-chip__unlink:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: 1px;
}
.wire-chip__unlink {
  border: 1px solid color-mix(in srgb, var(--danger) 55%, var(--border));
  color: var(--danger);
}
.wire-chip__unlink:hover {
  border-color: var(--danger);
}
.card {
  position: absolute;
  display: flex;
  flex-direction: column;
  gap: 5px;
  padding: var(--sp-2);
  box-sizing: border-box;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-elevated);
  box-shadow: var(--shadow-md);
  cursor: pointer;
  user-select: none;
  overflow: hidden;
  transition: opacity var(--dur-fast) var(--ease-standard);
}
.card.is-active {
  border-color: var(--accent);
  box-shadow: 0 0 0 1px var(--accent), var(--shadow-md);
}
.card--asset {
  background: color-mix(in srgb, var(--accent) 6%, var(--bg-elevated));
}
.card__head {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 11px;
  flex: 0 0 auto;
}
/* 卡片删除按钮：贴到 head 右端；危险操作只用文字按钮，不做红色强调
   （与画布其余 mini 按钮同一视觉层级，避免误点时的视觉惊吓）。 */
.card__delete {
  margin-left: auto;
  flex: 0 0 auto;
}
.card__index {
  font-variant-numeric: tabular-nums;
  font-weight: 700;
  color: var(--accent);
}
.card__index--asset {
  color: var(--text-dim);
  letter-spacing: 0.08em;
}
.card__title {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text);
}
.dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--text-dim);
}
.dot--prompted { background: var(--warn); }
.dot--generating { background: var(--accent); }
.dot--generated { background: var(--ok); }
.dot--failed { background: var(--danger); }
.shot-media {
  position: relative;
  height: 86px;
  flex: 0 0 86px;
  border-radius: var(--radius-sm);
  overflow: hidden;
  background: color-mix(in srgb, var(--text) 7%, transparent);
  display: grid;
  place-items: center;
}
.shot-media video,
.shot-media img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}
.shot-media__badge {
  position: absolute;
  right: 5px;
  bottom: 5px;
  padding: 1px 5px;
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--bg) 72%, transparent);
  color: var(--text);
  font-size: 11px;
  opacity: 0;
  transition: opacity var(--dur-fast) linear;
}
.shot-media:hover .shot-media__badge {
  opacity: 1;
}
.card__empty {
  font-size: 11px;
  color: var(--text-dim);
  text-align: center;
  padding: 6px;
}
.shot-note {
  flex: 0 0 auto;
  min-height: 25px;
}
.shot-note__button {
  display: flex;
  width: 100%;
  align-items: baseline;
  gap: 5px;
  padding: 2px 4px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  font-size: 11px;
  text-align: left;
  cursor: text;
}
.shot-note__button:hover {
  border-color: var(--border);
  background: var(--bg-hover);
}
.shot-note__label {
  flex: 0 0 auto;
  color: var(--accent);
  font-weight: 600;
}
.shot-note__text {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.shot-note__input {
  width: 100%;
  box-sizing: border-box;
  min-height: 34px;
  resize: vertical;
  background: var(--bg-surface);
  border: 1px solid var(--accent);
  border-radius: var(--radius-sm);
  color: var(--text);
  font-size: 11px;
  padding: 3px 5px;
}
.modules {
  display: flex;
  flex-wrap: wrap;
  gap: 3px;
  flex: 0 0 auto;
}
.module {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 1px 4px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-dim);
  font-size: 11px;
  cursor: pointer;
}
.module:hover {
  color: var(--text);
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
}
.module__dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--text-dim);
}
.module.s--done .module__dot { background: var(--ok); }
.module.s--ready .module__dot { background: var(--warn); }
.module.s--running .module__dot { background: var(--accent); box-shadow: 0 0 5px var(--accent); }
.module.s--failed .module__dot { background: var(--danger); }
.module.s--done .module__label { color: var(--ok); }
.module.s--running .module__label { color: var(--accent); }
.module.s--failed .module__label { color: var(--danger); }
.asset-strip {
  display: flex;
  gap: var(--sp-1);
  align-items: center;
  min-height: 34px;
  flex: 0 0 34px;
  overflow: hidden;
}
.asset-thumb {
  position: relative;
  width: 48px;
  height: 32px;
  flex: 0 0 48px;
  padding: 0;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
  overflow: hidden;
  cursor: pointer;
}
.asset-thumb.is-selected {
  border-color: var(--accent);
  box-shadow: 0 0 0 1px var(--accent);
}
.asset-thumb video,
.asset-thumb img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}
/* preload="none" 的视频格不拉流；用播放符号明确“这是视频”而不是空白块。 */
.asset-thumb[data-kind='video']::before {
  content: '▶';
  position: absolute;
  inset: 0;
  display: grid;
  place-items: center;
  font-size: 11px;
  color: var(--text-muted);
  background: color-mix(in srgb, var(--bg) 70%, transparent);
  pointer-events: none;
}
.asset-thumb span {
  position: absolute;
  right: 2px;
  bottom: 1px;
  font-size: 11px;
  color: var(--text);
  text-shadow: 0 1px 2px var(--bg);
}
.asset-strip__empty {
  color: var(--text-dim);
  font-size: 11px;
}
.card__meta {
  display: flex;
  gap: var(--sp-2);
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
  flex: 0 0 auto;
  margin-top: auto;
}
.card__running {
  margin-left: auto;
  color: var(--accent);
}
.quality-badge {
  margin-left: auto;
  padding: 0 var(--sp-1);
  border-radius: var(--radius-pill);
  color: var(--danger);
  background: color-mix(in srgb, var(--danger) 14%, transparent);
}
.card__media {
  flex: 1;
  min-height: 0;
  border-radius: var(--radius-sm);
  overflow: hidden;
  background: color-mix(in srgb, var(--text) 6%, transparent);
  display: grid;
  place-items: center;
}
.card__media video,
.card__media img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}
.card__note {
  color: var(--text-muted);
  font-size: 12px;
}
.card.is-compact .shot-note,
.card.is-compact .modules,
.card.is-compact .asset-strip {
  display: none;
}
.studio-canvas__empty {
  position: absolute;
  left: 24px;
  top: 24px;
  color: var(--text-dim);
  font-size: 12px;
}

.assembly {
  position: relative;
  z-index: 20;
  flex: 0 0 auto;
  border-top: 1px solid var(--border);
  background: var(--bg-surface);
}
.assembly__bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding: 5px 10px;
}
.assembly__toggle {
  display: flex;
  align-items: baseline;
  gap: var(--sp-2);
  flex: 1;
  min-width: 0;
  padding: 2px 0;
  border: 0;
  background: transparent;
  color: var(--text);
  text-align: left;
  cursor: pointer;
}
.assembly__title {
  font-size: 11px;
  font-weight: 600;
}
.assembly__meta {
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.assembly__actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 5px;
}
.assembly__render {
  border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
  color: var(--accent);
}
.assembly__render:hover:not(:disabled) {
  background: color-mix(in srgb, var(--accent) 12%, transparent);
}
.assembly__strip {
  position: absolute;
  left: 6px;
  right: 6px;
  bottom: calc(100% + 4px);
  z-index: 30;
  display: flex;
  gap: 6px;
  max-height: 150px;
  padding: 8px;
  overflow-x: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: color-mix(in srgb, var(--bg-elevated) 96%, transparent);
  box-shadow: 0 14px 32px color-mix(in srgb, var(--bg) 55%, transparent);
  backdrop-filter: blur(12px);
}
.assembly__item {
  display: flex;
  align-items: center;
  gap: 5px;
  flex: 0 0 auto;
  padding: var(--sp-1);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
}
.assembly__item.is-off {
  opacity: 0.45;
}
.assembly__thumb {
  position: relative;
  width: 76px;
  height: 44px;
  flex: 0 0 76px;
  padding: 0;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  overflow: hidden;
  background: var(--bg-surface);
  cursor: pointer;
}
.assembly__thumb video {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}
.assembly__thumb span {
  position: absolute;
  left: 3px;
  bottom: 1px;
  color: var(--text);
  font-size: 11px;
  text-shadow: 0 1px 2px var(--bg);
}
.assembly__body {
  display: flex;
  flex-direction: column;
  gap: 1px;
  max-width: 110px;
}
.assembly__name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 11px;
  color: var(--text);
}
.assembly__time {
  font-size: 11px;
  color: var(--text-dim);
  font-variant-numeric: tabular-nums;
}
.assembly__item-actions {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.assembly__item-actions .mini {
  padding: 0 5px;
  font-size: 11px;
}
.assembly__empty {
  margin: 0;
  padding: var(--sp-2) 0;
  color: var(--text-dim);
  font-size: 11px;
}
.assembly.is-collapsed .assembly__bar {
  padding-bottom: 5px;
}

.studio-canvas__preview {
  position: fixed;
  inset: 0;
  z-index: 90;
  display: grid;
  place-items: center;
  background: var(--scrim);
}
.preview-box {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  align-items: flex-end;
  max-width: min(92vw, 1200px);
}
.preview-box__actions {
  display: flex;
  gap: 6px;
}
.preview-box__actions a {
  text-decoration: none;
}
.preview-box__head {
  display: flex;
  gap: 14px;
  justify-content: space-between;
  width: 100%;
  color: var(--text);
  font-size: 12px;
}
.preview-box video {
  max-width: min(88vw, 1100px);
  max-height: 74vh;
  border-radius: var(--radius-lg);
  background: var(--scrim);
}
</style>