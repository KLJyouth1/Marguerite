// useMallowGrowth.ts — Mallow 养成系统（核心，全部本地）。
//
// 只记次数与天数，不记对话内容、不记任务内容；数据只存在 localStorage，
// 不上传、不联网。渲染由第 1 路的 DollCompanion 按 outfit prop 与 stage
// 表现，这里只出数据与解锁逻辑。
//
// 写法与桥上 `useMallowPet.ts`（头 c73f6b2）一致：可注入 storage 便于测试，
// 默认 window.localStorage；读时逐字段回落默认值、绝不抛错；写失败静默。
//
// 诚实规则：亲密度只按真实发生的摸 / 任务 / 访问计数增长，不凭空伪造。

import { computed, ref } from 'vue'
import type { ComputedRef, Ref } from 'vue'

export const MALLOW_GROWTH_STORAGE_KEY = 'marguerite.mallow.growth.v1'

export type MallowGrowthStage = 'seed' | 'sprout' | 'bloom'

export type MallowOutfit =
  | 'daisy-crown'
  | 'star-pin'
  | 'golden-ribbon'
  | 'cloud-cape'

export interface MallowGrowthState {
  affection: number
  pats: number
  tasksDone: number
  streakDays: number
  /** 本地日期 `YYYY-MM-DD`；从未访问过为空字符串。 */
  lastActiveDay: string
  unlockedOutfits: MallowOutfit[]
}

/** 亲密度来源（写进常量，不散落魔法数字）。 */
export const MALLOW_GROWTH_AFFECTION_PAT = 2
export const MALLOW_GROWTH_AFFECTION_TASK_DONE = 5
export const MALLOW_GROWTH_AFFECTION_DAILY_VISIT = 3

/** 阶段阈值（雏菊成长：种子 → 发芽 → 开花）。 */
export const MALLOW_GROWTH_SPROUT_AFFECTION = 30
export const MALLOW_GROWTH_SPROUT_STREAK_DAYS = 3
export const MALLOW_GROWTH_BLOOM_AFFECTION = 100
export const MALLOW_GROWTH_BLOOM_STREAK_DAYS = 7

/** 里程碑阈值（陪伴奖励，不是内购）。 */
export const MALLOW_GROWTH_MILESTONE_PATS_DAISY_CROWN = 10
export const MALLOW_GROWTH_MILESTONE_STREAK_STAR_PIN = 3
export const MALLOW_GROWTH_MILESTONE_TASKS_GOLDEN_RIBBON = 20

export const MALLOW_GROWTH_OUTFITS: readonly MallowOutfit[] = [
  'daisy-crown',
  'star-pin',
  'golden-ribbon',
  'cloud-cape',
]

export const MALLOW_GROWTH_STAGE_LABELS: Record<MallowGrowthStage, string> = {
  seed: '种子',
  sprout: '发芽',
  bloom: '开花',
}

export const DEFAULT_MALLOW_GROWTH_STATE: MallowGrowthState = {
  affection: 0,
  pats: 0,
  tasksDone: 0,
  streakDays: 0,
  lastActiveDay: '',
  unlockedOutfits: [],
}

function defaultGrowthState(): MallowGrowthState {
  return { ...DEFAULT_MALLOW_GROWTH_STATE, unlockedOutfits: [] }
}

function defaultStorage(): Storage | null {
  try {
    if (typeof window !== 'undefined' && window.localStorage) return window.localStorage
  } catch {
    return null
  }
  return null
}

function isNonNegativeInt(value: unknown): value is number {
  return typeof value === 'number' && Number.isInteger(value) && value >= 0
}

function isDayString(value: unknown): value is string {
  return (
    typeof value === 'string' &&
    /^\d{4}-\d{2}-\d{2}$/.test(value) &&
    !Number.isNaN(Date.parse(`${value}T00:00:00`))
  )
}

function sanitizeOutfits(value: unknown): MallowOutfit[] {
  if (!Array.isArray(value)) return []
  const seen = new Set<MallowOutfit>()
  for (const item of value) {
    if (
      typeof item === 'string' &&
      (MALLOW_GROWTH_OUTFITS as readonly string[]).includes(item) &&
      !seen.has(item as MallowOutfit)
    ) {
      seen.add(item as MallowOutfit)
    }
  }
  // 按固定顺序输出，存储里乱序/重复也不影响结果。
  return MALLOW_GROWTH_OUTFITS.filter((o) => seen.has(o))
}

/** 按真实计数重新推导应解锁的装扮（只增不减；旧存档读入时也补齐）。 */
export function deriveUnlockedOutfits(state: MallowGrowthState): MallowOutfit[] {
  const unlocked = new Set<MallowOutfit>(sanitizeOutfits(state.unlockedOutfits))
  if (state.pats >= MALLOW_GROWTH_MILESTONE_PATS_DAISY_CROWN) {
    unlocked.add('daisy-crown')
  }
  if (state.streakDays >= MALLOW_GROWTH_MILESTONE_STREAK_STAR_PIN) {
    unlocked.add('star-pin')
  }
  if (state.tasksDone >= MALLOW_GROWTH_MILESTONE_TASKS_GOLDEN_RIBBON) {
    unlocked.add('golden-ribbon')
  }
  if (stageFor(state) === 'bloom') {
    unlocked.add('cloud-cape')
  }
  return MALLOW_GROWTH_OUTFITS.filter((o) => unlocked.has(o))
}

/** 读成长数据：localStorage 不可用 / JSON 损坏 / 字段非法时逐项回落默认值，绝不抛错。 */
export function loadMallowGrowth(
  storage: Pick<Storage, 'getItem'> | null | undefined = defaultStorage(),
): MallowGrowthState {
  const fallback = defaultGrowthState()
  if (!storage) return fallback
  let raw: string | null = null
  try {
    raw = storage.getItem(MALLOW_GROWTH_STORAGE_KEY)
  } catch {
    return fallback
  }
  if (raw === null) return fallback
  let parsed: unknown
  try {
    parsed = JSON.parse(raw)
  } catch {
    return fallback
  }
  if (typeof parsed !== 'object' || parsed === null) return fallback
  const p = parsed as Partial<MallowGrowthState>
  const state: MallowGrowthState = {
    affection: isNonNegativeInt(p.affection) ? p.affection : fallback.affection,
    pats: isNonNegativeInt(p.pats) ? p.pats : fallback.pats,
    tasksDone: isNonNegativeInt(p.tasksDone) ? p.tasksDone : fallback.tasksDone,
    streakDays: isNonNegativeInt(p.streakDays) ? p.streakDays : fallback.streakDays,
    lastActiveDay: isDayString(p.lastActiveDay) ? p.lastActiveDay : fallback.lastActiveDay,
    unlockedOutfits: sanitizeOutfits(p.unlockedOutfits),
  }
  state.unlockedOutfits = deriveUnlockedOutfits(state)
  return state
}

/** 写成长数据：localStorage 不可用时静默跳过，返回 false；成功返回 true。 */
export function saveMallowGrowth(
  state: MallowGrowthState,
  storage: Pick<Storage, 'setItem'> | null | undefined = defaultStorage(),
): boolean {
  if (!storage) return false
  try {
    storage.setItem(MALLOW_GROWTH_STORAGE_KEY, JSON.stringify(state))
    return true
  } catch {
    return false
  }
}

/** 阶段判定：种子 → 发芽（亲密度 ≥30 或连续 3 天）→ 开花（亲密度 ≥100 且连续 7 天）。 */
export function stageFor(state: MallowGrowthState): MallowGrowthStage {
  if (
    state.affection >= MALLOW_GROWTH_BLOOM_AFFECTION &&
    state.streakDays >= MALLOW_GROWTH_BLOOM_STREAK_DAYS
  ) {
    return 'bloom'
  }
  if (
    state.affection >= MALLOW_GROWTH_SPROUT_AFFECTION ||
    state.streakDays >= MALLOW_GROWTH_SPROUT_STREAK_DAYS
  ) {
    return 'sprout'
  }
  return 'seed'
}

function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0
  return Math.min(1, Math.max(0, value))
}

/**
 * 到下一阶段的进度（0–1）：
 * - seed → sprout：任一条件先到即进阶，取亲密度/连续天数两条进度中较大者；
 * - sprout → bloom：两条件缺一不可，取两条进度的平均值（取较小者会在只凭
 *   一条进阶时把进度打回 0；平均值随任一真实计数单调上升，且仅当两条都
 *   到顶时为 1，而那时已是 bloom）；
 * - bloom：已到顶，返回 1。
 */
export function progressFor(state: MallowGrowthState): number {
  const stage = stageFor(state)
  if (stage === 'bloom') return 1
  if (stage === 'seed') {
    return clamp01(
      Math.max(
        state.affection / MALLOW_GROWTH_SPROUT_AFFECTION,
        state.streakDays / MALLOW_GROWTH_SPROUT_STREAK_DAYS,
      ),
    )
  }
  return clamp01(
    (state.affection / MALLOW_GROWTH_BLOOM_AFFECTION +
      state.streakDays / MALLOW_GROWTH_BLOOM_STREAK_DAYS) /
      2,
  )
}

/**
 * 按真实时钟问候：早上 6–10 点打招呼；下午 11–17 点；晚上 18–22 点；
 * 深夜 23–5 点提醒休息。非法小时返回 null。
 */
export function greetingForHour(
  hour: number,
): 'morning' | 'afternoon' | 'evening' | 'late-night' | null {
  if (typeof hour !== 'number' || !Number.isInteger(hour) || hour < 0 || hour > 23) {
    return null
  }
  if (hour >= 6 && hour <= 10) return 'morning'
  if (hour >= 11 && hour <= 17) return 'afternoon'
  if (hour >= 18 && hour <= 22) return 'evening'
  return 'late-night'
}

/** 深夜（23–5 点）提醒休息。非法小时返回 false。 */
export function shouldRemindRest(hour: number): boolean {
  if (typeof hour !== 'number' || !Number.isInteger(hour) || hour < 0 || hour > 23) {
    return false
  }
  return hour >= 23 || hour < 6
}

/** 本地日期 `YYYY-MM-DD`（按本地时区取日历日）。 */
export function localDayString(date: Date): string {
  const y = date.getFullYear()
  const m = String(date.getMonth() + 1).padStart(2, '0')
  const d = String(date.getDate()).padStart(2, '0')
  return `${y}-${m}-${d}`
}

/** 两本地日期字符串相差的天数（UTC 午夜换算，避开夏令时 23/25 小时日）。 */
export function dayDiff(aDay: string, bDay: string): number {
  const a = Date.parse(`${aDay}T00:00:00Z`)
  const b = Date.parse(`${bDay}T00:00:00Z`)
  if (Number.isNaN(a) || Number.isNaN(b)) return Number.NaN
  return Math.round((b - a) / 86_400_000)
}

export interface UseMallowGrowthOptions {
  /** 注入 storage，便于测试；默认 window.localStorage。 */
  storage?: Pick<Storage, 'getItem' | 'setItem'> | null
  /** 注入当前时间，便于测试连续天数；默认 new Date()。 */
  now?: () => Date
}

export interface UseMallowGrowth {
  state: Ref<MallowGrowthState>
  stage: ComputedRef<MallowGrowthStage>
  progress: ComputedRef<number>
  recordPat: () => void
  recordTaskDone: () => void
  recordVisit: () => void
}

export function useMallowGrowth(options: UseMallowGrowthOptions = {}): UseMallowGrowth {
  const storage = options.storage === undefined ? defaultStorage() : options.storage
  const now = options.now ?? (() => new Date())
  const state = ref<MallowGrowthState>(loadMallowGrowth(storage ?? undefined))

  const stage = computed(() => stageFor(state.value))
  const progress = computed(() => progressFor(state.value))

  function persist(): void {
    saveMallowGrowth(state.value, storage ?? undefined)
  }

  function applyMilestones(): void {
    state.value.unlockedOutfits = deriveUnlockedOutfits(state.value)
  }

  /** 被摸：摸摸次数 +1，亲密度 +2。 */
  function recordPat(): void {
    state.value.pats += 1
    state.value.affection += MALLOW_GROWTH_AFFECTION_PAT
    applyMilestones()
    persist()
  }

  /** 完成任务：任务数 +1，亲密度 +5。 */
  function recordTaskDone(): void {
    state.value.tasksDone += 1
    state.value.affection += MALLOW_GROWTH_AFFECTION_TASK_DONE
    applyMilestones()
    persist()
  }

  /**
   * 每日首次访问：亲密度 +3，并按日期算连续天数。
   * 同一天重复调用不重复计；隔 1 天连续 +1；断档（≥2 天）从 1 重新计。
   */
  function recordVisit(): void {
    const today = localDayString(now())
    const last = state.value.lastActiveDay
    if (last === today) return
    if (last !== '' && dayDiff(last, today) === 1) {
      state.value.streakDays += 1
    } else {
      state.value.streakDays = 1
    }
    state.value.lastActiveDay = today
    state.value.affection += MALLOW_GROWTH_AFFECTION_DAILY_VISIT
    applyMilestones()
    persist()
  }

  return { state, stage, progress, recordPat, recordTaskDone, recordVisit }
}
