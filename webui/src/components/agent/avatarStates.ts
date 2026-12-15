/**
 * 状态视频（AgentAvatar）的状态映射表 —— 纯数据 + 纯函数，无 DOM。
 *
 * 设计约束（见设计交接 `proto/avatar.html`）：
 *   · 六个状态全部复用既有光谱通道（`--mv-chan-*`），不新增任何色值 ——
 *     模式签名、状态通道、图表共用同一套色，主题切换时视频周边与文字一起变。
 *   · 组件是**只读仪表**：只有 state / size 两个 prop、零个事件、零个控件。
 *     任何「点头像切换形态」的需求都是控件语义，会诱导误触，必须拒绝。
 *   · 触发源是真实事件（run 生命周期 / PlanGate 挂起 / 连接断开），
 *     不是随机动画；因此本文件的 `media` 只是素材名，不含任何造出来的状态。
 */
import { staticAssetUrl } from '@/utils/staticAsset'

export const AGENT_AVATAR_STATES = [
  'idle',
  'thinking',
  'working',
  'waiting',
  'done',
  'error',
] as const

export type AgentAvatarState = (typeof AGENT_AVATAR_STATES)[number]

/** 四档尺寸：同屏只允许一个 md/hero，其余一律 xs。 */
export const AGENT_AVATAR_SIZES = ['xs', 'sm', 'md', 'hero'] as const
export type AgentAvatarSize = (typeof AGENT_AVATAR_SIZES)[number]

export interface AgentAvatarStateMeta {
  readonly state: AgentAvatarState
  /** i18n key 后缀（`avatar.state.<i18n>`），模板与 aria-label 共用。 */
  readonly i18n: string
  /** 状态环 / 光晕色：直接指向光谱通道 token。 */
  readonly tone: string
  /** 待机呼吸（4600ms）：只在「无进度可等」的状态出现。 */
  readonly breath: boolean
  /** 执行环旋转（1800ms）：只在「有进度」的状态出现。 */
  readonly running: boolean
  /** 素材名（`public/media/avatar/<media>.{mp4,poster.jpg}`）。 */
  readonly media: string
}

/**
 * 状态 → 视觉/语义映射。
 *
 * | 状态 | 环 / 呼吸 | 真实触发源 |
 * |---|---|---|
 * | idle | 呼吸 4600ms | 会话已连接、无进行中 run |
 * | thinking | 呼吸 4600ms | 已发出请求，尚未收到首个 token |
 * | working | 环旋转 1800ms | run.step.started → run.finished |
 * | waiting | 环脉冲 1800ms | PlanGate / 审批卡挂起 |
 * | done | 一次性亮环 | run.finished{ok:true} 后 4s 内 |
 * | error | 无 | run.finished{ok:false} / 连接断开 |
 */
export const AGENT_AVATAR_STATE_META: Readonly<Record<AgentAvatarState, AgentAvatarStateMeta>> = {
  idle: { state: 'idle', i18n: 'idle', tone: 'var(--mv-chan-accent)', breath: true, running: false, media: 'idle' },
  thinking: { state: 'thinking', i18n: 'thinking', tone: 'var(--mv-chan-queued)', breath: true, running: false, media: 'thinking' },
  working: { state: 'working', i18n: 'working', tone: 'var(--mv-chan-accent)', breath: false, running: true, media: 'working' },
  waiting: { state: 'waiting', i18n: 'waiting', tone: 'var(--mv-chan-warn)', breath: false, running: false, media: 'waiting' },
  done: { state: 'done', i18n: 'done', tone: 'var(--mv-chan-ok)', breath: false, running: false, media: 'done' },
  error: { state: 'error', i18n: 'error', tone: 'var(--mv-chan-danger)', breath: false, running: false, media: 'error' },
}

export function isAgentAvatarState(value: unknown): value is AgentAvatarState {
  return typeof value === 'string' && (AGENT_AVATAR_STATES as readonly string[]).includes(value)
}

/** 非法/未知状态一律落到 idle：仪表不能因为上游脏数据而空白。 */
export function normalizeAgentAvatarState(value: unknown): AgentAvatarState {
  return isAgentAvatarState(value) ? value : 'idle'
}

export function avatarStateMeta(value: unknown): AgentAvatarStateMeta {
  return AGENT_AVATAR_STATE_META[normalizeAgentAvatarState(value)]
}

/** 静帧始终先到位：它是三档降级（失败 / 低性能 / reduced-motion）的共同退路。 */
export function avatarPosterUrl(state: AgentAvatarState): string {
  return staticAssetUrl(`media/avatar/${AGENT_AVATAR_STATE_META[state].media}.poster.jpg`)
}

export function avatarVideoUrl(state: AgentAvatarState): string {
  return staticAssetUrl(`media/avatar/${AGENT_AVATAR_STATE_META[state].media}.mp4`)
}

/**
 * 本会话「视频不可用」标记：连续两次加载/解码失败后落盘，
 * 之后只出静帧 + 状态环，不再拉流（避免每次进页面都重试一次 404）。
 */
export const AGENT_AVATAR_UNAVAILABLE_KEY = 'marguerite.avatar.videoUnavailable.v1'
