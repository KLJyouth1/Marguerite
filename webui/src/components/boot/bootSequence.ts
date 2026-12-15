/**
 * Hardcoded boot-orchestra script — the visual shell sequence shown after
 * mount when splash tier is `full`. Pure presentation data; not gateway truth.
 *
 * 2026-12-16 启动体验收口：删掉了 `BOOT NN/06` 这种「假进度」日志（它宣称
 * 子系统已上线，实际只是定时器）与写死的网关端口文案。进入时机只由
 * 网关就绪决定，不再有最短展示窗口。
 */

export type BootNodeKind = 'agent' | 'subagent' | 'tool' | 'memory' | 'retrieval' | 'knowledge'

export interface BootNode {
  id: string
  kind: BootNodeKind
  label: string
  detail: string
  /** polar placement: angle degrees, radius 0..1 */
  angle: number
  radius: number
}

export const BOOT_NODES: BootNode[] = [
  { id: 'lead', kind: 'agent', label: 'Lead Agent', detail: 'orchestrating', angle: -90, radius: 0.78 },
  { id: 'arch', kind: 'subagent', label: 'Architect', detail: 'planning', angle: -30, radius: 0.82 },
  { id: 'build', kind: 'subagent', label: 'Builder', detail: 'coding', angle: 30, radius: 0.82 },
  { id: 'review', kind: 'subagent', label: 'Reviewer', detail: 'verifying', angle: 90, radius: 0.78 },
  { id: 'tools', kind: 'tool', label: 'Tool Runtime', detail: '12 adapters', angle: 150, radius: 0.84 },
  { id: 'mem', kind: 'memory', label: 'Memory', detail: 'episodic + semantic', angle: 210, radius: 0.8 },
  { id: 'retr', kind: 'retrieval', label: 'Retrieval', detail: 'hybrid search', angle: 250, radius: 0.86 },
  { id: 'kb', kind: 'knowledge', label: 'Knowledge', detail: 'graph online', angle: 310, radius: 0.82 },
]

// `BOOT NN/06` 假进度日志已移除：它们由定时器驱动、与真实网关状态无关。
// 现在等待态只显示品牌与星座装饰，就绪后立即进入。

/**
 * Boot-orchestra display window — the single source of truth for its timing.
 *
 * 2026-12-16 改造：
 *   · 最短展示窗口取消（旧值 10s）——网关就绪即进入，不再让用户干等。
 *   · 最长 30s —— 网关始终不就绪时不能无限挡住界面：到 30s 强制进入并打一条
 *     console.warn（可观测原因），把「卡在启动」变成可诊断问题而不是黑屏。
 *   · 用户显式跳过（Enter / Esc / 点击）不受这个数字约束，立即进入。
 */
export const BOOT_ORCHESTRA_MAX_MS = 30_000

export const BOOT_ORCHESTRA_SEEN_KEY = 'marguerite-boot-orchestra-seen'
