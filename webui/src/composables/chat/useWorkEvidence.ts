// 工作证据条（Work Evidence Strip）的纯推导。
//
// 为什么做：竞品实测（2026-11-01，截图见 artifacts/competitive-ui-2026-11-01/）里，
// Trae 在任务区写「已读取 14 个文件，
// 执行 12 条命令」，WorkBuddy 逐行留证据「运行命令 / 运行受影响模块 / 推送成功 /
// 已消耗 31.66」，Qoder 写「已压缩上下文 / 正在执行中·23s」。它们的共同点不是
// 动画，而是把「智能体此刻做了什么」变成可读的**事实行**。Marguerite 的
// CommandDeck 只有相位与原因，缺少数量级证据，这里补上这一层。
//
// 纪律（宁可少说，不可编造）：
//   · 零不显示 —— 没有任何计数、也不在压缩时整条不渲染，绝不写「0 条」占位；
//   · 相位（explore/execute/review）只描述"在做什么"，本身不构成事实行；
//     没有数量就没有可读内容，非 idle 且全零同样不凭空渲染；
//   · 失败 > 0 才是 danger，上下文告警才是 warn；
//   · 数量原样输出（只去掉无效/负数），不做四舍五入到好看的数字。
import type { WorkPhaseKind } from '@/composables/shell/useWorkPhase'

export type WorkEvidenceId = 'steps' | 'failures' | 'tools' | 'context'
export type WorkEvidenceTone = 'normal' | 'warn' | 'danger'

export interface WorkEvidenceInput {
  /** 本轮已发生的步骤数（活动簇 + 语义状态步 + 思考中） */
  stepCount: number
  /** 其中失败的活动簇数 */
  failureCount: number
  /** 正在跑的工具任务组数量 */
  activeToolCount: number
  /** CommandDeck 的工作相位；只用于确认"确实无信号"，不单独制造事实行 */
  phase: WorkPhaseKind
  /** 上下文压力百分比字符串（来自 contextWarning.pct）；空串 = 无告警 */
  contextAlert: string
  /** 是否正在压缩上下文（压缩本身即一条事实） */
  compacting?: boolean
}

export interface WorkEvidenceItem {
  id: WorkEvidenceId
  count: number
  tone: WorkEvidenceTone
}

export interface WorkEvidence {
  visible: boolean
  items: WorkEvidenceItem[]
  compacting: boolean
}

/** 计数只接受有限正数；0 / 负数 / NaN / Infinity 一律视为"没有信号"。 */
function countOf(value: number): number {
  return Number.isFinite(value) && value > 0 ? Math.floor(value) : 0
}

/**
 * 上下文告警先解析出真实百分比；契约上 `contextAlert` 是 `String(pct)`。
 * 若拿到非数值的告警文本（例如旧调用方传了描述句），就退化为"存在 1 条告警"，
 * 而不是编造一个百分比。
 */
function contextCountOf(contextAlert: string): number {
  const alert = String(contextAlert ?? '').trim()
  if (!alert) return 0
  const match = /(\d+(?:\.\d+)?)/.exec(alert)
  if (!match) return 1
  const parsed = Number(match[1])
  return Number.isFinite(parsed) && parsed > 0 ? Math.round(parsed) : 1
}

export function deriveWorkEvidence(input: WorkEvidenceInput): WorkEvidence {
  const compacting = input.compacting === true
  const items: WorkEvidenceItem[] = []

  const steps = countOf(input.stepCount)
  if (steps > 0) items.push({ id: 'steps', count: steps, tone: 'normal' })

  const failures = countOf(input.failureCount)
  if (failures > 0) items.push({ id: 'failures', count: failures, tone: 'danger' })

  const tools = countOf(input.activeToolCount)
  if (tools > 0) items.push({ id: 'tools', count: tools, tone: 'normal' })

  const context = contextCountOf(input.contextAlert)
  if (context > 0) items.push({ id: 'context', count: context, tone: 'warn' })

  return {
    visible: items.length > 0 || compacting,
    items,
    compacting,
  }
}
