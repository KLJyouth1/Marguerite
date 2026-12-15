/**
 * 五模式签名（Mode Sigil）—— 纯几何 + 纯映射，无 DOM。
 *
 * 模式签名只用两个自由度：**瓣数**与**色相位置**。颜色不新造，直接落回光谱六通道；
 * 瓣数是几何常量（plan 1 / agent 2 / ensemble 3 / bloom 5 / omni 8），与品牌雏菊、
 * 超脑八瓣共用同一套几何语言 —— 于是「模式」和「生命体」看起来是同源的。
 *
 * 运行时 kind 由网关广播（`MODE_KINDS`：plan / agent / ensemble / bloom /
 * omni-transcend）。`omni-transcend` 在签名里收敛成 `omni`：UI 只需一个识别符，
 * 不必把「transcend」这个执行档细节画在 18px 的图形上。
 */
import { normalizeModeKind } from '@/stores/activeMode'

export const MODE_SIGIL_KEYS = ['plan', 'agent', 'ensemble', 'bloom', 'omni'] as const
export type ModeSigilKey = (typeof MODE_SIGIL_KEYS)[number]

export interface ModeSigilMeta {
  readonly key: ModeSigilKey
  readonly petals: number
  /** 签名色：光谱通道，不新增色值。 */
  readonly tone: string
}

export const MODE_SIGIL_META: Readonly<Record<ModeSigilKey, ModeSigilMeta>> = {
  plan: { key: 'plan', petals: 1, tone: 'var(--mv-chan-info)' },
  agent: { key: 'agent', petals: 2, tone: 'var(--mv-chan-accent)' },
  ensemble: { key: 'ensemble', petals: 3, tone: 'var(--mv-chan-ok)' },
  bloom: { key: 'bloom', petals: 5, tone: 'var(--mv-chan-strike)' },
  omni: { key: 'omni', petals: 8, tone: 'var(--mv-chan-queued)' },
}

/** 运行时 kind → 签名键；未知/未 hydrate 一律落 agent（与默认执行档一致）。 */
export function modeSigilKeyFor(kind: unknown): ModeSigilKey {
  const normalized = normalizeModeKind(typeof kind === 'string' ? kind : '')
  if (normalized === 'omni-transcend' || normalized === 'omni') return 'omni'
  return (MODE_SIGIL_KEYS as readonly string[]).includes(normalized)
    ? (normalized as ModeSigilKey)
    : 'agent'
}

export function modeSigilMeta(kind: unknown): ModeSigilMeta {
  return MODE_SIGIL_META[modeSigilKeyFor(kind)]
}

/**
 * 生成「星形多边形」顶点：n 瓣 = 2n 个交替半径的点。
 * 返回 SVG `points` 属性字符串（viewBox 18×18，中心 9,9）。
 */
export function modeSigilPolygon(petals: number, center = 9, radius = 6.4): string {
  const count = Math.max(1, Math.round(petals))
  const points: string[] = []
  for (let i = 0; i < count * 2; i += 1) {
    const angle = (Math.PI * 2 * i) / (count * 2) - Math.PI / 2
    const r = i % 2 === 0 ? radius : radius * 0.42
    points.push(`${(center + Math.cos(angle) * r).toFixed(2)},${(center + Math.sin(angle) * r).toFixed(2)}`)
  }
  return points.join(' ')
}
