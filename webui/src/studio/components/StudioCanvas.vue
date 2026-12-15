<script setup lang="ts">
/**
 * Production canvas.
 *
 * Two honest modes:
 *  - `flow`: the shot chain is computed from project.shots and drawn with real
 *    SVG connectors; each card is a storyboard frame — mono shot id + timecode,
 *    a 16:9 thumbnail (broken images always fall back to a film-grain plate),
 *    a 2-line annotation, the clip chips, and a footer with the three stage
 *    states, the asset count and a per-shot regenerate. This is the default
 *    because a storyboard is a graph, not a pile of loose cards.
 *  - `free`: the persisted `canvas.nodes` arrangement (drag / pan / zoom).
 *
 * Below the canvas sit the storyboard strip (LibTV-style persistent index) and
 * one production bar: the assembly plays the selected clips in order, exports a
 * manifest, and can ask the gateway to concatenate them into a real MP4. The UI
 * only reports success after the backend asset exists.
 */
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import ContentSearchPanel from '@/components/ContentSearchPanel.vue'
import type { ContentType } from '@/api/contentSearch'
import { useStudioStore } from '../store'
import {
  QUALITY_CHECKS,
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
import StudioTimeline from './StudioTimeline.vue'
import StudioStoryboardStrip from './StudioStoryboardStrip.vue'

const { t } = useI18n()
const store = useStudioStore()
/** 起手引导第 4 步之外，前三步都落到 StudioView 的既有工具位（互斥面板 / 参数面板）。 */
type CanvasGuideStep = 'script' | 'workflow' | 'prompt' | 'assemble'
const emit = defineEmits<{
  module: [payload: { shotId: string; kind: WorkflowKind }]
  guide: [step: CanvasGuideStep]
}>()

type CanvasMode = 'flow' | 'free'
const MODE_KEY = 'marguerite.studio.canvasMode'
/** 空画布起手取景：引导卡靠左上，不被顶部悬浮岛压住。 */
const IDLE_VIEW = { x: 28, y: 72, zoom: 1 }
/** 起手四步（写剧本→拆镜头→生成→拼接）：全部复用现有 i18n key，不新增文案。 */
const guideSteps = [
  { step: 'script', label: 'studio.view.toolScript' },
  { step: 'workflow', label: 'studio.view.toolWorkflow' },
  { step: 'prompt', label: 'studio.view.tabPrompt' },
  { step: 'assemble', label: 'studio.canvas.assembly' },
] as const
/** 画布上方悬浮分段岛占用的高度；Fit 与首屏取景都从这里往下排。 */
const TOP_INSET = 64
/** 首屏取景的缩放区间：卡面文字必须可读，也不把整条镜头链缩成一团。 */
const FRAME_MIN_ZOOM = 0.7
const FRAME_MAX_ZOOM = 1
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
const canvasPreset = ['canvas', 'media'] as ContentType[]
const editingNote = ref('')
const noteDraft = ref('')
/** 展开长注释的镜头 id（默认两行裁切，避免卡片高度随文案浮动）。 */
const openNote = ref('')
/** 卡片悬停菜单（删除镜头 / 移出画布）—— 常驻按钮把卡头挤成三行，收进这里。 */
const cardMenu = ref('')
/** 加载失败的媒体 URL：裂图（before 截图里的 S1）一律回落为胶片底板。 */
const failedMedia = ref<string[]>([])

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
// 卡片高度是给定的（卡头 + 16:9 画面 + 两行注释 + 资产条 + 状态脚），
// 连线与端口都沿卡头那条基线走，所以 FLOW_H 改动时要同步核对 CARD_SPINE。
const FLOW_W = 340
const FLOW_H = 332
const FLOW_GAP_X = 64
const FLOW_GAP_Y = 88
const FLOW_X = 40
const FLOW_Y = 40
const FLOW_COLS = 3
/** 卡头基线（内边距 + 半行卡头）：连线、箭头、首帧端口共用这一条线。 */
const CARD_SPINE = 17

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
      // 同行：沿卡头基线水平走，箭头正对下一张卡的左缘中点（= 端口高度）。
      // 换行：从上一张底边中点绕到下一张顶边中点，避免出现斜穿画面的长线。
      const d = sameRow
        ? curveBetween(from.x + FLOW_W, from.y + CARD_SPINE, to.x, to.y + CARD_SPINE, true)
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
// 端口贴在卡片标题行的高度上（见 CARD_SPINE）；卡片本身 overflow:hidden，
// 所以端口作为舞台里的独立元素渲染，不挂在卡片内部。
const PORT_Y = CARD_SPINE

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

/**
 * 卡脚只留三个真正决定「下一步做什么」的阶段状态（其余阶段在 Inspector /
 * 工作流面板里）：9 枚等大 pill 没有层级，读不出进度，也压不出工业台的密度。
 */
const CARD_STAGES: WorkflowKind[] = ['script', 'prompt', 'generate']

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

// ---- card chrome --------------------------------------------------------- //
function markMediaFailed(url: string) {
  if (url && !failedMedia.value.includes(url)) failedMedia.value = [...failedMedia.value, url]
}
function mediaOk(url: string | null): boolean {
  return Boolean(url) && !failedMedia.value.includes(url || '')
}
/** 缩略图可用 = 有地址且没被 @error 判死；否则一律走胶片底板（根治裂图）。 */
function thumbSrc(shot: Shot): string {
  const url = thumbForShot(shot)
  return mediaOk(url) ? url || '' : ''
}
/** 卡脚「资产 N」用全量计数；逐条预览留在 production bar 与资产库。 */
function assetCount(shotId: string): number {
  return (project.value?.assets || []).filter(asset => asset.lineage.shotId === shotId).length
}
function noteLong(shot: Shot): boolean {
  return (shot.note || shot.intent || '').trim().length > 78
}
/** 状态点只给一个 tooltip（沿用现有 workflow.status 词条，不新增 i18n key）。 */
const SHOT_STATUS_LABEL: Record<Shot['status'], string> = {
  draft: 'studio.workflow.status.idle',
  prompted: 'studio.workflow.status.ready',
  generating: 'studio.workflow.status.running',
  generated: 'studio.workflow.status.done',
  failed: 'studio.workflow.status.failed',
}
function shotStatusText(shot: Shot): string {
  return t(SHOT_STATUS_LABEL[shot.status] || 'studio.workflow.status.idle')
}
function toggleNote(shot: Shot) {
  openNote.value = openNote.value === shot.id ? '' : shot.id
}
/**
 * 单镜头重生成（OiiOii 借鉴）：只给这一镜的当前提示词版本起一个新 job，
 * 其余镜头的产物与作业不受影响 —— 复用 store.generate(shotId)，无新 RPC。
 */
function regenerateShot(shot: Shot) {
  store.selectedShotId = shot.id
  void store.generate(shot.id)
}
function shotGenerating(shot: Shot): boolean {
  const job = project.value ? latestJob(project.value, shot.id) : null
  return shot.status === 'generating' || job?.status === 'queued' || job?.status === 'running'
}
function canRegenerate(shot: Shot): boolean {
  return Boolean(project.value)
    && store.capabilities?.available === true
    && !shotGenerating(shot)
    && Boolean(activePrompt(shot))
}

/** 分镜时长缺省值：stage 与 shot 都未给出时长时记 0 秒（未知时长）。 */
const DEFAULT_SHOT_DURATION_SEC = 0

/** 分镜带（画布下方常驻索引）。 */
const storyboardRows = computed(() =>
  shots.value.map(shot => ({
    id: shot.id,
    index: shot.index,
    title: shot.title || t('studio.canvas.shotFallback'),
    thumb: thumbSrc(shot),
    durationSec: shot.stage.durationSec || shot.durationSec || DEFAULT_SHOT_DURATION_SEC,
    status: shot.status,
  })),
)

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
  cardMenu.value = ''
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

/** 首屏取景：把整条镜头链居中在可视区里，缩放锁在「文字读得清」的区间。 */
function frameFlowView() {
  const rect = viewportEl.value?.getBoundingClientRect()
  const list = displayNodes.value
  if (!rect || !list.length) {
    store.setViewport(IDLE_VIEW, { markDirty: false })
    return
  }
  const minX = Math.min(...list.map(node => node.x))
  const minY = Math.min(...list.map(node => node.y))
  const maxX = Math.max(...list.map(node => node.x + node.w))
  const maxY = Math.max(...list.map(node => node.y + node.h))
  const width = Math.max(1, maxX - minX)
  const height = Math.max(1, maxY - minY)
  const usableHeight = Math.max(240, rect.height - TOP_INSET)
  const next = Math.min(
    FRAME_MAX_ZOOM,
    Math.max(FRAME_MIN_ZOOM, Math.min((rect.width - 56) / width, (usableHeight - 32) / height)),
  )
  store.setViewport({
    x: Math.round((rect.width - width * next) / 2 - minX * next),
    y: Math.round(TOP_INSET + (usableHeight - height * next) / 2 - minY * next),
    zoom: Number(next.toFixed(3)),
  }, { markDirty: false })
}

/** 分镜带点击 = 选中该镜头并把它的节点摆到可视区正中。 */
function focusShot(shotId: string) {
  store.selectedShotId = shotId
  const rect = viewportEl.value?.getBoundingClientRect()
  const node = displayNodes.value.find(item => item.kind === 'shot' && item.refId === shotId)
  if (!rect || !node) return
  const next = Math.min(1.1, Math.max(FRAME_MIN_ZOOM, zoom.value))
  store.setViewport({
    x: Math.round(rect.width / 2 - (node.x + node.w / 2) * next),
    y: Math.round(TOP_INSET + (rect.height - TOP_INSET) / 2 - (node.y + node.h / 2) * next),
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
/** 起手引导只要求展开底部序列；时间线常驻后该动作保留为聚焦选中片段。 */
const assemblyOpen = ref(true)

function exportAssemblyManifest() {
  const data = project.value
  if (!data) return
  const clips = store.enabledSequenceClips()
  const payload = {
    schema: 'marguerite.studio.edl-manifest/v2',
    projectId: data.id,
    title: data.title,
    revision: data.revision,
    sequenceVersion: data.sequence.version,
    exportedAt: new Date().toISOString(),
    durationSec: store.timelineDuration,
    sequence: data.sequence,
    segments: clips.map((clip, index) => ({
      index: index + 1,
      clipId: clip.id,
      shotId: clip.shotId || '',
      assetId: clip.assetId,
      track: clip.track,
      timelineStart: clip.timelineStart,
      sourceIn: clip.sourceIn,
      sourceOut: clip.sourceOut,
      duration: clip.duration,
      enabled: clip.enabled,
      muted: clip.muted,
      volume: clip.volume,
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
    // Flow mode gets a readable first view: the whole chain centred, never
    // pinned to the top-left corner with dead space below it.
    if (mode.value === 'flow') frameFlowView()
  },
  { immediate: true },
)

// 拆完镜头（0 → N）时重新取景一次，否则新链会画在当前视口之外。
watch(
  () => shots.value.length,
  async (count, prev) => {
    if (mode.value !== 'flow' || !count || prev) return
    await nextTick()
    frameFlowView()
  },
)

function onGlobalKeydown(event: KeyboardEvent) {
  // 时间线在 bubbling 阶段已处理 Delete/空格/方向键；不要把删除片段升级成删除整镜。
  if (event.defaultPrevented) return
  if (event.key === 'Delete') {
    // A-06 同款：选中镜头后按 Delete 删除该镜头。输入框 / 文本域 /
    // 预览 / 搜索 / 播放 / 接线进行中时不触发，避免误触。
    const target = event.target as HTMLElement | null
    if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)) return
    if (preview.value || searchOpen.value || wiring.value) return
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
  cardMenu.value = ''
  openNote.value = ''
  if (preview.value) preview.value = null
  if (searchOpen.value) searchOpen.value = false
}

onMounted(async () => {
  window.addEventListener('keydown', onGlobalKeydown)
  await nextTick()
  // immediate watch 跑在挂载前，量不到视口尺寸；这里补一次真实取景。
  if (mode.value === 'flow' && project.value) frameFlowView()
})

/** 起手引导第 4 步（拼接）由 StudioView 触发：展开 production bar 的片段清单。 */
function openAssembly() {
  assemblyOpen.value = true
}

defineExpose({ openAssembly })

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onGlobalKeydown)
  dragging.value = null
  panning.value = null
  wiring.value = null
})
</script>

<template>
  <section class="studio-canvas" data-testid="studio-canvas">
    <ContentSearchPanel
      v-if="searchOpen"
      :open="searchOpen"
      :preset-types="canvasPreset"
      :preset-project="project?.id || ''"
      @close="searchOpen = false"
    />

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
            <!-- markerUnits=userSpaceOnUse：箭头大小不随 stroke-width 抖动，
                 refX 落在尖端，箭头正好停在节点边缘而不是扎进卡里。 -->
            <marker
              id="studio-arrow"
              viewBox="0 0 10 10"
              refX="9.5"
              refY="5"
              markerWidth="9"
              markerHeight="9"
              markerUnits="userSpaceOnUse"
              orient="auto-start-reverse"
            >
              <path d="M 0 0.6 L 9.5 5 L 0 9.4 Z" fill="currentColor" />
            </marker>
            <marker
              id="studio-arrow-link"
              viewBox="0 0 10 10"
              refX="9.5"
              refY="5"
              markerWidth="9"
              markerHeight="9"
              markerUnits="userSpaceOnUse"
              orient="auto-start-reverse"
            >
              <path d="M 0 0.6 L 9.5 5 L 0 9.4 Z" style="fill: var(--accent)" />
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
            <!-- 卡头：等宽镜号 + 标题 + 等宽 timecode + 状态点。删除类动作收进 ⋯ 菜单，
                 不再让两颗常驻按钮把卡头挤成三行。 -->
            <div class="card__head">
              <span class="card__index">S{{ shotById(node.refId)!.index }}</span>
              <span class="card__title">{{ shotById(node.refId)!.title || t('studio.canvas.shotFallback') }}</span>
              <span class="card__time">
                {{ shotById(node.refId)!.stage.durationSec || shotById(node.refId)!.durationSec || 0 }}s
                · {{ Math.round(shotById(node.refId)!.stage.focalLengthMm || 0) }}mm
              </span>
              <span
                class="dot"
                :class="`dot--${shotById(node.refId)!.status}`"
                :title="shotStatusText(shotById(node.refId)!)"
              />
              <button
                type="button"
                class="card__more"
                :class="{ 'is-on': cardMenu === node.id }"
                :aria-expanded="cardMenu === node.id"
                :aria-label="t('studio.canvas.deleteShot')"
                :data-testid="`studio-shot-menu-${shotById(node.refId)!.id}`"
                @click.stop="cardMenu = cardMenu === node.id ? '' : node.id"
              >⋯</button>
              <!-- 删除镜头（A-06 同类）：级联删镜头、分场引用、画布节点与工作流
                   节点/连线；已生成的视频文件不删；沿用既有防抖保存，无撤销。 -->
              <div v-if="cardMenu === node.id" class="card__menu" @pointerdown.stop>
                <button
                  type="button"
                  class="card__menu-item"
                  :data-testid="`studio-shot-delete-${shotById(node.refId)!.id}`"
                  :title="t('studio.canvas.deleteShotTitle')"
                  @click.stop="deleteShot(shotById(node.refId)!.id); cardMenu = ''"
                >{{ t('studio.canvas.deleteShot') }}</button>
                <button
                  v-if="mode === 'free'"
                  type="button"
                  class="card__menu-item"
                  :data-testid="`studio-node-remove-${node.id}`"
                  :title="t('studio.canvas.removeShotNodeTitle')"
                  @click.stop="removeNode(node.id); cardMenu = ''"
                >{{ t('studio.canvas.removeFromCanvas') }}</button>
              </div>
            </div>

            <!-- 16:9 画面：加载失败一律回落成带镜号的胶片底板（before 截图的 S1 裂图）。 -->
            <div
              class="shot-media"
              :class="{ 'is-live': Boolean(thumbSrc(shotById(node.refId)!)) }"
              @click.stop="openShotPreview(shotById(node.refId)!)"
              @mouseenter="hoverVideo($event, true)"
              @mouseleave="hoverVideo($event, false)"
            >
              <video
                v-if="thumbSrc(shotById(node.refId)!)"
                :src="thumbSrc(shotById(node.refId)!)"
                :poster="posterForShot(shotById(node.refId)!) || undefined"
                :preload="posterForShot(shotById(node.refId)!) ? 'none' : 'metadata'"
                muted
                loop
                playsinline
                @loadedmetadata="primeVideo"
                @error="markMediaFailed(thumbSrc(shotById(node.refId)!))"
              />
              <div v-else class="shot-media__plate">
                <span class="plate__id">S{{ shotById(node.refId)!.index }}</span>
                <span class="plate__hint">
                  {{ activePrompt(shotById(node.refId)!) ? t('studio.canvas.toGenerate') : t('studio.canvas.noPrompt') }}
                </span>
              </div>
              <span v-if="thumbSrc(shotById(node.refId)!)" class="shot-media__badge">
                {{ t('studio.canvas.preview') }}
              </span>
              <span v-if="shotGenerating(shotById(node.refId)!)" class="shot-media__progress">
                {{ t('studio.canvas.generating', { progress: latestJob(project!, shotById(node.refId)!.id)?.progress || 0 }) }}
              </span>
            </div>

            <!-- 注释：主文本色 + 两行裁切，展开时在卡内浮层里读全文，编辑仍走 textarea。 -->
            <div
              class="shot-note"
              :class="{ 'is-open': openNote === shotById(node.refId)!.id }"
              @click.stop
            >
              <div class="shot-note__head">
                <span class="shot-note__label">{{ t('studio.canvas.annotation') }}</span>
                <span class="shot-note__ops">
                  <button
                    v-if="noteLong(shotById(node.refId)!)"
                    type="button"
                    class="note-op"
                    :aria-expanded="openNote === shotById(node.refId)!.id"
                    :aria-label="t('common.edit')"
                    :data-testid="`studio-shot-note-toggle-${shotById(node.refId)!.id}`"
                    @click="toggleNote(shotById(node.refId)!)"
                  >{{ openNote === shotById(node.refId)!.id ? '▴' : '▾' }}</button>
                  <button
                    v-if="openNote === shotById(node.refId)!.id || editingNote !== shotById(node.refId)!.id"
                    type="button"
                    class="note-op note-op--text"
                    :data-testid="`studio-shot-note-edit-${shotById(node.refId)!.id}`"
                    @click="startNote(shotById(node.refId)!)"
                  >{{ t('common.edit') }}</button>
                </span>
              </div>
              <textarea
                v-if="editingNote === shotById(node.refId)!.id"
                v-model="noteDraft"
                class="shot-note__input"
                rows="4"
                :placeholder="t('studio.canvas.notePlaceholder')"
                @blur="commitNote(shotById(node.refId)!)"
                @keydown.enter.exact.prevent="commitNote(shotById(node.refId)!)"
                @keydown.esc="editingNote = ''"
              />
              <div v-else class="shot-note__text" :class="{ 'is-clamped': openNote !== shotById(node.refId)!.id }">
                {{ shotById(node.refId)!.note || shotById(node.refId)!.intent || t('studio.canvas.noteEmpty') }}
              </div>
            </div>

            <!-- 卡脚：三段阶段状态（其余阶段在 Inspector / 流程面板）+ 资产数 + 单镜头重生成。 -->
            <div class="card__foot" @click.stop>
              <span class="stage-dots">
                <button
                  v-for="kind in CARD_STAGES"
                  :key="kind"
                  type="button"
                  class="stage-dot"
                  :class="`is-${moduleStatus(shotById(node.refId)!, kind)}`"
                  :title="`${t(MODULE_LABEL[kind])} · ${t(`studio.workflow.status.${moduleStatus(shotById(node.refId)!, kind)}`)}`"
                  :data-testid="`studio-shot-${kind}-${shotById(node.refId)!.id}`"
                  @click="openModule(shotById(node.refId)!, kind)"
                >
                  <span class="stage-dot__bul" />
                  <span class="stage-dot__label">{{ t(MODULE_LABEL[kind]) }}</span>
                </button>
              </span>
              <span class="card__foot-tail">
                <span v-if="qualityIssues(shotById(node.refId)!)" class="quality-badge">
                  QA {{ qualityIssues(shotById(node.refId)!) }}
                </span>
                <button
                  type="button"
                  class="foot-count"
                  :data-testid="`studio-shot-assets-${shotById(node.refId)!.id}`"
                  @click="openModule(shotById(node.refId)!, 'asset')"
                >{{ assetCount(shotById(node.refId)!.id) }} {{ t('studio.canvas.assetLabel') }}</button>
                <button
                  type="button"
                  class="regen"
                  :disabled="!canRegenerate(shotById(node.refId)!)"
                  :title="t('studio.prompt.retry')"
                  :data-testid="`studio-shot-regenerate-${shotById(node.refId)!.id}`"
                  @click="regenerateShot(shotById(node.refId)!)"
                >{{ t('studio.prompt.generateVideo') }}</button>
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
                class="card__kill"
                :data-testid="`studio-node-remove-${node.id}`"
                :title="t('studio.canvas.removeAssetNodeTitle')"
                @click.stop="removeNode(node.id)"
              >{{ t('studio.canvas.removeFromCanvas') }}</button>
            </div>
            <div class="card__media">
              <video
                v-if="assetById(node.refId)!.kind === 'video' && mediaOk(assetUrl(project!.id, node.refId))"
                :src="assetUrl(project!.id, node.refId)"
                muted
                playsinline
                preload="metadata"
                @loadedmetadata="primeVideo"
                @error="markMediaFailed(assetUrl(project!.id, node.refId))"
              />
              <img
                v-else-if="assetById(node.refId)!.kind === 'image' && mediaOk(assetUrl(project!.id, node.refId))"
                :src="assetUrl(project!.id, node.refId)"
                :alt="assetById(node.refId)!.name"
                loading="lazy"
                decoding="async"
                @error="markMediaFailed(assetUrl(project!.id, node.refId))"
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
                class="card__kill"
                :data-testid="`studio-node-remove-${node.id}`"
                :title="t('studio.canvas.removeNodeTitle')"
                @click.stop="removeNode(node.id)"
              >{{ t('studio.canvas.removeFromCanvas') }}</button>
            </div>
            <div class="card__note">{{ t('studio.canvas.noteBody') }}</div>
          </template>
        </article>
      </div>

      <!-- 空画布起手引导（B-7）：写剧本→拆镜头→生成→拼接，点击直达对应工具。
           文字走 --text/--text-muted 主层级，不再用暗琥珀小字（B-8）。 -->
      <div v-if="!displayNodes.length" class="canvas-guide" data-testid="studio-canvas-guide">
        <span class="canvas-guide__eyebrow">{{ t('studio.view.title') }}</span>
        <p class="canvas-guide__desc">{{ t('studio.view.subtitle') }}</p>
        <ol class="canvas-guide__steps">
          <template v-for="(step, index) in guideSteps" :key="step.step">
            <li>
              <button
                type="button"
                class="canvas-guide__btn"
                :data-testid="`studio-guide-${step.step}`"
                @click.stop="emit('guide', step.step)"
              >
                <span class="canvas-guide__num">{{ index + 1 }}</span>
                <span class="canvas-guide__label">{{ t(step.label) }}</span>
              </button>
            </li>
            <li v-if="index < guideSteps.length - 1" class="canvas-guide__arrow" aria-hidden="true">→</li>
          </template>
        </ol>
      </div>

      <!-- 取景器收到画布右下角：原来这里是第三条横带（标签 / 模式 / 缩放），
           现在只保留模式、缩放、适配、检索，浮在画布上不再占一行。 -->
      <div class="canvas-vitals">
        <span class="canvas-vitals__hint" :class="{ 'is-wiring': wiring }" data-testid="canvas-hint">
          <template v-if="wiring">
            {{ wireTarget && canWire(wireSource, wireTarget) ? t('studio.canvas.wirePickTarget') : t('studio.canvas.wireHint') }}
          </template>
          <template v-else>
            {{ mode === 'flow' ? t('studio.canvas.hintFlow') : t('studio.canvas.hint') }} · {{ t('studio.canvas.wireHintShort') }}
          </template>
        </span>
        <div class="canvas-vitals__row">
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
          <div class="canvas-vitals__zoom">
            <button class="vital" type="button" :aria-label="t('studio.canvas.mode')" @click="zoomBy(0.9)">−</button>
            <span class="vital-num">{{ Math.round(zoom * 100) }}%</span>
            <button class="vital" type="button" @click="zoomBy(1.1)">＋</button>
            <button class="vital vital--wide" type="button" @click="fitView">{{ t('studio.canvas.fit') }}</button>
            <button v-if="mode === 'free'" class="vital vital--wide" type="button" @click="store.resetCanvas()">
              {{ t('studio.canvas.relayout') }}
            </button>
            <button class="vital vital--wide" type="button" data-testid="canvas-content-search" @click="searchOpen = true">
              {{ t('contentSearch.openShort') }}
            </button>
          </div>
        </div>
      </div>
    </div>

    <StudioStoryboardStrip
      :rows="storyboardRows"
      :selected-id="store.selectedShotId"
      @select="focusShot"
    />

    <StudioTimeline
      @export-manifest="exportAssemblyManifest"
      @preview-asset="openAsset($event.id)"
    />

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
  flex: 1;
  min-height: 0;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  /* 台面本身用最深的一档：分镜带与 production bar 才读得出「压在画布下面」。 */
  background: var(--bg);
  overflow: hidden;
}
/* ---- 空画布起手引导卡：靠左上，灵动岛（top 8 + ~40px）之下 ---- */
.canvas-guide {
  position: absolute;
  top: 56px; /* 悬浮岛占位 ~48px + 8px 间隙；与 IDLE_VIEW 起手取景同一坐标系 */
  left: var(--sp-4);
  z-index: 3;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  width: min(430px, calc(100% - 2 * var(--sp-4)));
  padding: var(--sp-3);
  border: 1px dashed color-mix(in srgb, var(--border-strong) 70%, transparent);
  border-radius: var(--radius-md);
  background: color-mix(in srgb, var(--bg-elevated) 74%, transparent);
  backdrop-filter: blur(10px);
}
.canvas-guide__eyebrow {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: var(--eyebrow-track);
  text-transform: uppercase;
}
/* 描述与步骤标签都是主文本级对比度（B-8：禁止暗琥珀小字）。 */
.canvas-guide__desc {
  color: var(--text);
  font-size: var(--fs-xs);
  line-height: 1.55;
}
.canvas-guide__steps {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-1);
  list-style: none;
}
.canvas-guide__btn {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-1) var(--sp-3) var(--sp-1) var(--sp-1);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-pill);
  background: var(--bg-surface);
  color: var(--text);
  font: inherit;
  font-size: var(--fs-xs);
  font-weight: 600;
  white-space: nowrap;
  cursor: pointer;
  transition: border-color var(--dur-fast) var(--ease-standard),
    background var(--dur-fast) var(--ease-standard);
}
.canvas-guide__btn:hover {
  border-color: var(--accent);
  background: color-mix(in srgb, var(--accent) 10%, var(--bg-surface));
}
.canvas-guide__num {
  display: grid;
  place-items: center;
  width: 18px;
  height: 18px;
  border-radius: 50%;
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}
.canvas-guide__arrow {
  color: var(--text-muted);
  font-size: var(--fs-xs);
}
/* ---- 取景器：浮在画布右下角，不再占一条横带 ---- */
.canvas-vitals {
  position: absolute;
  right: var(--sp-3);
  bottom: var(--sp-3);
  z-index: 8;
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: var(--sp-2);
  pointer-events: none;
}
.canvas-vitals__hint {
  max-width: 340px;
  padding: 2px 8px;
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--bg) 78%, transparent);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
  line-height: 1.6;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  backdrop-filter: blur(8px);
  pointer-events: auto;
}
.canvas-vitals__hint.is-wiring {
  color: var(--accent);
  white-space: normal;
}
.canvas-vitals__row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: 3px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--bg-surface) 92%, transparent);
  box-shadow: var(--shadow-md);
  backdrop-filter: blur(10px);
  pointer-events: auto;
}
.canvas-vitals__zoom {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  padding-right: 3px;
}
/* 模式分段控件住进右下角取景胶囊：外壳由 canvas-vitals__row 提供，
   分段自身扁平，只留一条 hairline 与缩放簇分隔。 */
.mode-switch {
  display: inline-flex;
  align-items: center;
  padding-right: var(--sp-1);
  border: 0;
  border-right: 1px solid var(--hairline);
  border-radius: 0;
  background: transparent;
  overflow: hidden;
}
.mode-switch__btn {
  padding: 3px 10px;
  border: 0;
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-2xs);
  letter-spacing: var(--eyebrow-track);
  text-transform: uppercase;
  cursor: pointer;
  transition: color var(--dur-fast) var(--ease-standard),
    background var(--dur-fast) var(--ease-standard);
}
.mode-switch__btn.is-on {
  color: var(--text);
  background: color-mix(in srgb, var(--accent) 16%, var(--bg-elevated));
}
.vital {
  display: grid;
  place-items: center;
  min-width: 24px;
  height: 24px;
  padding: 0 var(--sp-2);
  border: 0;
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-2xs);
  cursor: pointer;
  transition: color var(--dur-fast) var(--ease-standard),
    background var(--dur-fast) var(--ease-standard);
}
.vital:hover {
  color: var(--text);
  background: var(--bg-hover);
}
.vital--wide {
  font-family: var(--font-mono);
  letter-spacing: var(--eyebrow-track);
  text-transform: uppercase;
}
.vital-num {
  min-width: 42px;
  color: var(--text);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
  text-align: center;
}
/* 预览浮层里的小按钮（关闭 / 下载）沿用同一套皮肤。 */
.mini {
  padding: var(--sp-1) var(--sp-3);
  color: var(--text-muted);
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-control);
  font-size: var(--fs-xs);
  cursor: pointer;
  transition: color var(--dur-fast) var(--ease-standard),
    border-color var(--dur-fast) var(--ease-standard);
}
.mini:hover:not(:disabled) {
  color: var(--text);
  border-color: color-mix(in srgb, var(--accent) 60%, var(--border-strong));
}
.mini:disabled {
  opacity: 0.45;
  cursor: default;
}

.studio-canvas__viewport {
  position: relative;
  flex: 1;
  min-height: 0;
  overflow: hidden;
  /* dark studio 底：顶部一层极淡的琥珀舞台光，加同一种点阵网格。 */
  background-image:
    radial-gradient(120% 80% at 50% -10%, color-mix(in srgb, var(--accent) 7%, transparent), transparent 62%),
    radial-gradient(circle at 1px 1px, color-mix(in srgb, var(--text) 10%, transparent) 1px, transparent 0);
  background-size: 100% 100%, 22px 22px;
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
  color: color-mix(in srgb, var(--accent) 62%, transparent);
  overflow: visible;
}
.edge {
  fill: none;
  stroke: color-mix(in srgb, var(--text) 22%, transparent);
  stroke-width: 1.2;
  stroke-dasharray: 5 5;
  opacity: 0.72;
}
/* 镜头链：琥珀发丝线 + 落点在卡片右缘基线上的箭头，线不再断在半空。 */
.edge--shot {
  stroke: color-mix(in srgb, var(--accent) 62%, transparent);
  stroke-width: 1.25;
  stroke-dasharray: none;
  opacity: 0.9;
}
.edge.is-active {
  stroke: var(--accent);
  stroke-width: 1.75;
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
.wire-chip {
  position: absolute;
  z-index: 6;
  display: flex;
  align-items: center;
  gap: var(--sp-1);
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
/* ---- 节点卡：制片台的最小可读单元 ---- */
.card {
  position: absolute;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: 11px;
  box-sizing: border-box;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  box-shadow: var(--shadow-md), inset 0 1px 0 color-mix(in srgb, var(--text) 7%, transparent);
  cursor: pointer;
  user-select: none;
  overflow: hidden;
  transition: opacity var(--dur-fast) var(--ease-standard),
    border-color var(--dur-fast) var(--ease-standard);
}
.card:hover {
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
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
  gap: var(--sp-2);
  height: 26px;
  flex: 0 0 auto;
}
.card__index {
  flex: 0 0 auto;
  color: var(--accent);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  font-weight: 700;
  font-variant-numeric: tabular-nums;
  letter-spacing: var(--eyebrow-track);
}
.card__index--asset {
  color: var(--text-muted);
  letter-spacing: var(--eyebrow-track);
  text-transform: uppercase;
}
.card__title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text);
  font-size: var(--fs-sm);
  font-weight: 600;
  line-height: 1.3;
}
/* 等宽 timecode：主文本级对比度，不再是暗琥珀小字。 */
.card__time {
  flex: 0 0 auto;
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}
.dot {
  flex: 0 0 auto;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--text-dim);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--bg-elevated) 70%, transparent);
}
.dot--prompted { background: var(--warn); }
.dot--generating { background: var(--accent); box-shadow: 0 0 8px var(--accent); }
.dot--generated { background: var(--ok); }
.dot--failed { background: var(--danger); }
.card__more {
  position: relative;
  flex: 0 0 auto;
  width: 22px;
  height: 22px;
  padding: 0;
  border: 1px solid transparent;
  border-radius: var(--radius-xs);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-sm);
  line-height: 1;
  cursor: pointer;
  opacity: 0;
  transition: opacity var(--dur-fast) var(--ease-standard),
    color var(--dur-fast) var(--ease-standard),
    border-color var(--dur-fast) var(--ease-standard);
}
.card:hover .card__more,
.card__more.is-on,
.card__more:focus-visible {
  opacity: 1;
}
.card__more:hover,
.card__more.is-on {
  color: var(--text);
  border-color: var(--border-strong);
  background: var(--bg-hover);
}
.card__menu {
  position: absolute;
  top: 34px;
  right: 11px;
  z-index: 9;
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 168px;
  padding: var(--sp-1);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  box-shadow: var(--shadow-lg);
}
.card__menu-item {
  padding: var(--sp-1) var(--sp-2);
  border: 0;
  border-radius: var(--radius-xs);
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: var(--fs-xs);
  text-align: left;
  cursor: pointer;
  white-space: nowrap;
}
.card__menu-item:hover {
  background: var(--bg-hover);
  color: var(--danger);
}
.card__kill {
  flex: 0 0 auto;
  padding: 3px 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-xs);
  background: var(--bg-surface);
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-2xs);
  cursor: pointer;
  white-space: nowrap;
}
.card__kill:hover {
  color: var(--danger);
  border-color: color-mix(in srgb, var(--danger) 55%, var(--border));
}

.shot-media {
  position: relative;
  flex: 0 0 auto;
  width: 100%;
  aspect-ratio: 16 / 9;
  border-radius: var(--radius-sm);
  overflow: hidden;
  background: color-mix(in srgb, var(--text) 7%, var(--bg-surface));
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
/* 无资产 / 加载失败：齿孔胶片底板 + 大号等宽镜号（不是裂图图标）。 */
.shot-media__plate {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--sp-1);
  background:
    linear-gradient(
      180deg,
      color-mix(in srgb, var(--text) 9%, transparent) 0 7px,
      transparent 7px calc(100% - 7px),
      color-mix(in srgb, var(--text) 9%, transparent) calc(100% - 7px) 100%
    ),
    repeating-linear-gradient(
      90deg,
      color-mix(in srgb, var(--text) 12%, transparent) 0 6px,
      transparent 6px 16px
    );
}
.plate__id {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-lg);
  font-weight: 700;
  font-variant-numeric: tabular-nums;
  letter-spacing: 0.06em;
}
.plate__hint {
  padding: 1px 7px;
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--bg) 66%, transparent);
  color: var(--text-muted);
  font-size: var(--fs-2xs);
}
.shot-media__badge {
  position: absolute;
  right: 6px;
  bottom: 6px;
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--bg) 76%, transparent);
  color: var(--text);
  font-size: var(--fs-2xs);
  letter-spacing: var(--eyebrow-track);
  text-transform: uppercase;
  opacity: 0;
  transition: opacity var(--dur-fast) linear;
}
.shot-media:hover .shot-media__badge {
  opacity: 1;
}
/* 生成态只在画面条上标一次（真源仍是 toolbar，这里只是就地反馈）。 */
.shot-media__progress {
  position: absolute;
  left: 6px;
  top: 6px;
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  background: color-mix(in srgb, var(--bg) 76%, transparent);
  color: var(--accent);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}
.shot-note {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: 3px;
  /* 2026-12-03 截图实测：这里原是 `flex: 1 1 auto; min-height: 0`，与 .card__media
     的 `flex: 1` 同向抢高——332px 定高卡里画面区把注释压到不足一行，
     两行裁切的文字被父级 overflow 拦腰裁字。注释区改为按内容占高
     （head + 两行 clamp 的固定预算），剩余高度全给画面；展开态是
     卡内绝对浮层（is-open），不再回流撑卡。 */
  flex: 0 0 auto;
  min-height: 0;
}
.shot-note__head {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
}
.shot-note__label {
  flex: 1;
  min-width: 0;
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-weight: 600;
  letter-spacing: var(--eyebrow-track);
  text-transform: uppercase;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.shot-note__ops {
  display: flex;
  align-items: center;
  gap: 3px;
  flex: 0 0 auto;
}
.note-op {
  min-width: 20px;
  padding: 1px 5px;
  border: 1px solid transparent;
  border-radius: var(--radius-xs);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-2xs);
  line-height: 1.4;
  cursor: pointer;
}
.note-op:hover {
  color: var(--text);
  border-color: var(--border-strong);
  background: var(--bg-hover);
}
.note-op--text {
  font-family: var(--font-mono);
  letter-spacing: var(--eyebrow-track);
  text-transform: uppercase;
}
/* 注释正文：--text 主色、两行裁切；展开时改为卡内浮层，不再挤卡高。 */
.shot-note__text {
  color: var(--text);
  font-size: var(--fs-xs);
  line-height: 1.5;
  overflow-wrap: anywhere;
}
.shot-note__text.is-clamped {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  line-clamp: 2;
  overflow: hidden;
}
.shot-note.is-open {
  position: absolute;
  inset: 42px 0 44px;
  z-index: 6;
  gap: var(--sp-1);
  padding: var(--sp-2);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  box-shadow: var(--shadow-md);
}
.shot-note.is-open .shot-note__text {
  flex: 1;
  min-height: 0;
  overflow: auto;
  font-size: var(--fs-sm);
}
.shot-note__input {
  width: 100%;
  box-sizing: border-box;
  min-height: 54px;
  resize: vertical;
  background: var(--bg-surface);
  border: 1px solid var(--accent);
  border-radius: var(--radius-xs);
  color: var(--text);
  font: inherit;
  font-size: var(--fs-xs);
  line-height: 1.5;
  padding: var(--sp-1) var(--sp-2);
}
.shot-note__input:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: 1px;
}
.card__foot {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  height: 30px;
  flex: 0 0 auto;
  border-top: 1px solid var(--hairline);
  padding-top: var(--sp-2);
}
.stage-dots {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: 1;
  min-width: 0;
}
.stage-dot {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: var(--fs-2xs);
  cursor: pointer;
  white-space: nowrap;
}
.stage-dot__bul {
  width: 7px;
  height: 7px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: var(--text-dim);
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--bg) 40%, transparent);
}
.stage-dot__label {
  font-family: var(--font-mono);
  letter-spacing: var(--eyebrow-track);
  text-transform: uppercase;
}
.stage-dot:hover .stage-dot__label {
  color: var(--text);
}
.stage-dot.is-ready .stage-dot__bul { background: var(--warn); }
.stage-dot.is-running .stage-dot__bul { background: var(--accent); box-shadow: 0 0 6px var(--accent); }
.stage-dot.is-done .stage-dot__bul { background: var(--ok); }
.stage-dot.is-failed .stage-dot__bul { background: var(--danger); }
.stage-dot.is-done .stage-dot__label { color: var(--text); }
.stage-dot.is-running .stage-dot__label { color: var(--accent); }
.stage-dot.is-failed .stage-dot__label { color: var(--danger); }
.card__foot-tail {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: 0 0 auto;
}
.foot-count {
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
  letter-spacing: var(--eyebrow-track);
  text-transform: uppercase;
  cursor: pointer;
}
.foot-count:hover {
  color: var(--text);
}
.quality-badge {
  padding: 0 var(--sp-1);
  border-radius: var(--radius-pill);
  color: var(--danger);
  background: color-mix(in srgb, var(--danger) 14%, transparent);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}
/* 单镜头重生成：只重跑这一镜（OiiOii 借鉴），不牵动其余镜头。 */
.regen {
  padding: 4px 9px;
  border: 1px solid color-mix(in srgb, var(--accent) 55%, var(--border-strong));
  border-radius: var(--radius-control);
  background: color-mix(in srgb, var(--accent) 12%, transparent);
  color: var(--accent);
  font: inherit;
  font-size: var(--fs-2xs);
  font-weight: 600;
  line-height: 1.2;
  white-space: nowrap;
  cursor: pointer;
  transition: background var(--dur-fast) var(--ease-standard),
    color var(--dur-fast) var(--ease-standard);
}
.regen:hover:not(:disabled) {
  background: var(--accent);
  color: var(--accent-foreground);
}
.regen:disabled {
  border-color: var(--border);
  background: transparent;
  color: var(--text-dim);
  cursor: default;
}
.card__empty {
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  letter-spacing: var(--eyebrow-track);
  text-transform: uppercase;
  text-align: center;
  padding: var(--sp-2);
}
.card__meta {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: 0 0 auto;
  color: var(--text-muted);
  font-family: var(--font-mono);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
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
  color: var(--text);
  font-size: var(--fs-sm);
}
/* 自由模式的空间本来就紧，只留画面与卡头。 */
.card.is-compact .shot-note,
.card.is-compact .card__foot {
  display: none;
}
@media (prefers-reduced-motion: reduce) {
  .card,
  .mode-switch__btn,
  .vital,
  .mini,
  .regen,
  .card__more,
  .shot-media__badge {
    transition: none;
  }
}
@media (max-width: 768px) {
  /* 窄屏：取景提示与底部浮层抢那点画布高度，只留可用的缩放行。 */
  .canvas-vitals__hint {
    display: none;
  }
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
  gap: var(--sp-2);
}
.preview-box__actions a {
  text-decoration: none;
}
.preview-box__head {
  display: flex;
  gap: var(--sp-4);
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