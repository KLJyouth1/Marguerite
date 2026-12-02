/**
 * 统一媒体工作流契约（前端即时校验）。
 *
 * 这是 `core/src/tools/media_workflow.rs` 同一契约的 TS 镜像：画布连线校验要在前端
 * 即时反馈（<100ms，NFR「性能」行），core 校验仍是门禁的唯一真源——前端是反馈，
 * 不是豁免。节点动作只调用既有工具面（screenplay_tool / video_gen / ffmpeg /
 * realesrgan / asset_index / psd_layerize），画布是编排层不是第五个执行引擎。
 */

/** 失败分支（PRD F1 规则 4）：一级重试 → 二级降级 → 三级人工接管。 */
export interface FailurePolicy {
  maxRetries: number
  fallbackClassType: string | null
  manualTakeover: boolean
}

/** 节点契约：输入 schema → 动作 → 输出 schema → 失败分支。 */
export interface WorkflowNodeContract {
  id: string
  /** 既有工具面的一个入口，如 `ffmpeg.render`、`exec.render`。 */
  classType: string
  /** 必需输入：字段 → 是否必需。 */
  inputs: Record<string, boolean>
  /** 产出字段声明（连线覆盖校验的来源）。 */
  outputs: string[]
  failure: FailurePolicy
}

/** 有向边：from 的产出接 to 的输入。 */
export interface WorkflowEdge {
  from: string
  to: string
}

export type GraphIssueKind =
  | 'duplicate-node-id'
  | 'unknown-node'
  | 'unregistered-executor'
  | 'missing-failure-branch'
  | 'uncovered-input'
  | 'cycle'

export interface GraphIssue {
  kind: GraphIssueKind
  node?: string
  from?: string
  to?: string
  field?: string
  detail?: string
}

export type GraphValidation =
  | { ok: true; order: string[] }
  | { ok: false; issues: GraphIssue[] }

/** 动作语义前缀（对齐 check_action_evidence 的动作类清单）。 */
const ACTION_EVIDENCE_PREFIXES = ['run', 'start', 'launch', 'exec', 'download', 'stop'] as const

/** 动作类 class_type（含 `exec.render` 这类点分入口）成功路径必须带外部副作用证据 token。 */
export function requiresActionEvidence(classType: string): boolean {
  return ACTION_EVIDENCE_PREFIXES.some(
    prefix => classType === prefix || classType.startsWith(`${prefix}.`),
  )
}

/** 失败分支齐备：降级与人工接管至少要有一条出路。 */
export function failureHasEscape(failure: FailurePolicy): boolean {
  return failure.fallbackClassType !== null || failure.manualTakeover
}

/**
 * 图校验（AC-02）：重复 id / 未知节点 / 执行器注册 / 失败分支 / schema 覆盖 / 禁环。
 * 全部通过时给出拓扑执行序（Kahn 稳定序）；任何一条不过即列出全部问题，0 静默失败。
 */
export function validateGraph(
  nodes: readonly WorkflowNodeContract[],
  edges: readonly WorkflowEdge[],
  knownClassTypes: ReadonlySet<string>,
): GraphValidation {
  const issues: GraphIssue[] = []
  const byId = new Map<string, WorkflowNodeContract>()
  for (const node of nodes) {
    if (byId.has(node.id)) {
      issues.push({ kind: 'duplicate-node-id', node: node.id })
      continue
    }
    byId.set(node.id, node)
  }
  for (const edge of edges) {
    if (!byId.has(edge.from)) issues.push({ kind: 'unknown-node', node: edge.from })
    if (!byId.has(edge.to)) issues.push({ kind: 'unknown-node', node: edge.to })
  }
  for (const node of nodes) {
    if (!knownClassTypes.has(node.classType)) {
      issues.push({
        kind: 'unregistered-executor',
        node: node.id,
        detail: `class_type ${node.classType} 无执行器，节点置不可用态`,
      })
    }
    if (!failureHasEscape(node.failure)) {
      issues.push({ kind: 'missing-failure-branch', node: node.id })
    }
  }
  // schema 覆盖：to 的每个必需输入必须被 from 的产出声明覆盖，不满足即标红该连线。
  for (const edge of edges) {
    const from = byId.get(edge.from)
    const to = byId.get(edge.to)
    if (!from || !to) continue
    const produced = new Set(from.outputs)
    for (const [field, required] of Object.entries(to.inputs)) {
      if (required && !produced.has(field)) {
        issues.push({ kind: 'uncovered-input', from: edge.from, to: edge.to, field })
      }
    }
  }
  // Kahn 禁环：拓扑位次不足即有环，报出环内第一个节点。
  const indegree = new Map<string, number>()
  const adjacency = new Map<string, string[]>()
  for (const node of nodes) {
    indegree.set(node.id, 0)
    adjacency.set(node.id, [])
  }
  for (const edge of edges) {
    if (!byId.has(edge.from) || !byId.has(edge.to)) continue
    adjacency.get(edge.from)?.push(edge.to)
    indegree.set(edge.to, (indegree.get(edge.to) ?? 0) + 1)
  }
  const ready: string[] = nodes
    .filter(node => (indegree.get(node.id) ?? 0) === 0)
    .map(node => node.id)
  const order: string[] = []
  while (ready.length > 0) {
    const id = ready.shift() as string
    order.push(id)
    for (const next of adjacency.get(id) ?? []) {
      indegree.set(next, (indegree.get(next) ?? 1) - 1)
      if ((indegree.get(next) ?? 0) === 0) ready.push(next)
    }
  }
  if (order.length !== byId.size) {
    const stuck = nodes.find(node => !order.includes(node.id))
    issues.push({ kind: 'cycle', node: stuck?.id })
  }
  if (issues.length > 0) return { ok: false, issues }
  return { ok: true, order }
}

export type RunNodeStatus = 'pending' | 'succeeded' | 'failed' | 'degraded' | 'manual-takeover'

/** 运行报告单行（PRD F8）：编号|动作|状态|证据 token|产物 SHA|耗时。 */
export interface RunReportRow {
  nodeId: string
  classType: string
  status: RunNodeStatus
  evidenceToken?: string
  artifactSha256?: string
  elapsedMs: number
}

/** 动作类节点成功路径缺外部副作用证据 token 的行（回读不能证明进程真起来）。 */
export function evidenceGaps(rows: readonly RunReportRow[]): RunReportRow[] {
  return rows.filter(
    row => row.status === 'succeeded' && requiresActionEvidence(row.classType) && !row.evidenceToken,
  )
}

/** 插值档诚实标注（PRD F5 规则 2）：无 GPU 落插值档时 100% 覆盖。 */
export const INTERPOLATION_LABEL = '插值放大，非超分'

/** 超分三档显式通道（PRD F5 规则 1）。 */
export type UpscaleChannel = 'realesrgan' | 'comfy-upscale' | 'lanczos'

/** 通道路由：真超分与 ComfyUI 放大都要 Vulkan GPU；无 GPU 必须落插值档（AC-09）。 */
export function routeUpscaleChannel(
  vulkanGpu: boolean,
  realesrganAvailable: boolean,
  comfyAvailable: boolean,
): UpscaleChannel {
  if (vulkanGpu && realesrganAvailable) return 'realesrgan'
  if (vulkanGpu && comfyAvailable) return 'comfy-upscale'
  return 'lanczos'
}

/** 通道自身的诚实标签（交付话术以此为准，不许把插值包装成超分）。 */
export function upscaleLabel(channel: UpscaleChannel): string {
  switch (channel) {
    case 'realesrgan':
      return '真超分：Real-ESRGAN（本机 Vulkan GPU）'
    case 'comfy-upscale':
      return 'AI 放大：ComfyUI Upscale（本机 GPU）'
    case 'lanczos':
      return INTERPOLATION_LABEL
  }
}

/** 超分验收量具输入（PRD F5 规则 3）：ffprobe 三件套 + Laplacian + 音轨 + 体积 + 标注覆盖。 */
export interface UpscaleAcceptance {
  channel: UpscaleChannel
  scale: number
  srcWidth: number
  srcHeight: number
  actualWidth: number
  actualHeight: number
  srcFps: number
  actualFps: number
  srcDurationSec: number
  actualDurationSec: number
  laplacianSrc: number
  laplacianDst: number
  /** 有参考帧时的 SSIM；无参考为 null，不编造。 */
  ssim: number | null
  srcHasAudio: boolean
  audioKept: boolean
  srcSizeBytes: number
  actualSizeBytes: number
  interpolationLabeled: boolean
}

export type UpscaleIssueKind = 'resolution' | 'frames' | 'sharpness' | 'audio' | 'label'

export interface UpscaleIssue {
  kind: UpscaleIssueKind
  detail: string
}

const DURATION_DRIFT_TOLERANCE_SEC = 0.05

/** 体积膨胀倍数（如实报告，不评价好坏）。 */
export function sizeInflation(acc: UpscaleAcceptance): number {
  return acc.srcSizeBytes > 0 ? acc.actualSizeBytes / acc.srcSizeBytes : 1
}

/** 验收判定（AC-08/AC-09）：逐项核对，返回全部不符项；空数组即通过。 */
export function upscaleVerdict(acc: UpscaleAcceptance): UpscaleIssue[] {
  const issues: UpscaleIssue[] = []
  const expectedW = acc.srcWidth * acc.scale
  const expectedH = acc.srcHeight * acc.scale
  if (acc.actualWidth !== expectedW || acc.actualHeight !== expectedH) {
    issues.push({
      kind: 'resolution',
      detail: `期望 ${expectedW}x${expectedH}，实测 ${acc.actualWidth}x${acc.actualHeight}`,
    })
  }
  const fpsMatch = Math.abs(acc.srcFps - acc.actualFps) <= Number.EPSILON
  const durationMatch =
    Math.abs(acc.srcDurationSec - acc.actualDurationSec) <= DURATION_DRIFT_TOLERANCE_SEC
  if (!fpsMatch || !durationMatch) {
    issues.push({ kind: 'frames', detail: '丢帧或变时长' })
  }
  if (acc.laplacianDst <= acc.laplacianSrc) {
    issues.push({ kind: 'sharpness', detail: '同帧 Laplacian 方差未上升' })
  }
  if (acc.srcHasAudio && !acc.audioKept) {
    issues.push({ kind: 'audio', detail: '音轨丢失（帧序列路线需显式 map）' })
  }
  if (acc.channel === 'lanczos' && !acc.interpolationLabeled) {
    issues.push({ kind: 'label', detail: `缺「${INTERPOLATION_LABEL}」标注` })
  }
  return issues
}
