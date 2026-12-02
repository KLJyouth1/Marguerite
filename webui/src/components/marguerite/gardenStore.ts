/**
 * gardenStore.ts — 技能花圃本地状态（localStorage，不调后端）。
 *
 * 依据：闭环设计 §3.1（安装即本地可用，无需同步）、§4.1（L1 → L2 →
 * L3）、§4.2（安装量只计真实使用过一次的用户；评分只允许安装使用后打分）。
 *
 * 全部状态只存浏览器 localStorage，花圃没有后端：
 *   marguerite.garden.installed.v1    已安装种子（本地记录）
 *   marguerite.garden.reviews.v1      用户评价（仅已安装可打分）
 *   marguerite.garden.reviewQueue.v1  人工审核队列（L1 通过后才入队）
 *   marguerite.garden.arkLinks.v1     花圃 → 方舟挂接记录（见 gardenArkLink.ts）
 *
 * 存储层可注入（GardenStorage），便于在 Node 下用内存实现跑测试；
 * 浏览器默认用 window.localStorage。损坏的 JSON 一律按空处理，不抛错。
 */
import type { GardenScanResult } from './gardenL1Scan'

export interface GardenStorage {
  getItem(key: string): string | null
  setItem(key: string, value: string): void
}

export const GARDEN_INSTALLED_KEY = 'marguerite.garden.installed.v1'
export const GARDEN_REVIEWS_KEY = 'marguerite.garden.reviews.v1'
export const GARDEN_REVIEW_QUEUE_KEY = 'marguerite.garden.reviewQueue.v1'
export const GARDEN_ARK_LINKS_KEY = 'marguerite.garden.arkLinks.v1'

export function browserGardenStorage(): GardenStorage | null {
  if (typeof window === 'undefined' || !window.localStorage) return null
  return window.localStorage
}

/** 读 JSON 列表：损坏或形状不对时返回空数组，不抛错。 */
export function readJsonList<T>(storage: GardenStorage | null, key: string): T[] {
  if (!storage) return []
  try {
    const raw = storage.getItem(key)
    if (!raw) return []
    const parsed: unknown = JSON.parse(raw)
    return Array.isArray(parsed) ? (parsed as T[]) : []
  } catch {
    return []
  }
}

export function writeJsonList<T>(storage: GardenStorage | null, key: string, list: T[]): void {
  if (!storage) return
  try {
    storage.setItem(key, JSON.stringify(list))
  } catch {
    // 存储满或不可写时静默失败：花圃是本地原型，不因此弹错打断使用。
  }
}

/* ── 已安装 ─────────────────────────────────────────────── */

export interface GardenInstalledEntry {
  seedId: string
  installedAt: string
  version: string
}

export function loadInstalled(storage: GardenStorage | null): GardenInstalledEntry[] {
  return readJsonList<GardenInstalledEntry>(storage, GARDEN_INSTALLED_KEY)
}

export function isInstalled(storage: GardenStorage | null, seedId: string): boolean {
  return loadInstalled(storage).some((entry) => entry.seedId === seedId)
}

/** 本地安装：只在 localStorage 记一条，不调任何后端、不下载、不执行代码。 */
export function installSeed(
  storage: GardenStorage | null,
  seedId: string,
  version: string,
): GardenInstalledEntry[] {
  const list = loadInstalled(storage)
  if (!list.some((entry) => entry.seedId === seedId)) {
    list.push({ seedId, installedAt: new Date().toISOString(), version })
    writeJsonList(storage, GARDEN_INSTALLED_KEY, list)
  }
  return list
}

export function uninstallSeed(storage: GardenStorage | null, seedId: string): GardenInstalledEntry[] {
  const list = loadInstalled(storage).filter((entry) => entry.seedId !== seedId)
  writeJsonList(storage, GARDEN_INSTALLED_KEY, list)
  return list
}

/* ── 评价：仅已安装可打分（闭环设计 §4.2） ─────────────── */

export interface GardenReview {
  seedId: string
  rating: number
  text: string
  at: string
}

export function loadReviews(storage: GardenStorage | null): GardenReview[] {
  return readJsonList<GardenReview>(storage, GARDEN_REVIEWS_KEY)
}

export function loadReviewsFor(storage: GardenStorage | null, seedId: string): GardenReview[] {
  return loadReviews(storage).filter((review) => review.seedId === seedId)
}

export function saveReview(
  storage: GardenStorage | null,
  review: GardenReview,
): { ok: boolean; reason?: string } {
  if (!Number.isInteger(review.rating) || review.rating < 1 || review.rating > 5) {
    return { ok: false, reason: 'rating 须为 1–5 的整数。' }
  }
  if (!isInstalled(storage, review.seedId)) {
    return { ok: false, reason: '评分只允许安装使用后打分：请先安装该条目。' }
  }
  const list = loadReviews(storage).filter((item) => item.seedId !== review.seedId)
  list.push({ ...review, at: review.at || new Date().toISOString() })
  writeJsonList(storage, GARDEN_REVIEWS_KEY, list)
  return { ok: true }
}

/* ── 人工审核队列：L1 通过才入队，失败直接拒 ───────────── */

export type GardenReviewStatus = 'pending-human-review' | 'rejected'

export interface GardenReviewEntry {
  id: string
  manifestId: string
  name: string
  version: string
  kind: string
  submittedAt: string
  /** L1 扫描结果摘要（通过才入队；失败的不进队列）。 */
  l1Passed: boolean
  status: GardenReviewStatus
  /** 更新提交时填：原版本号；新提交为空。 */
  updateOf?: string
  /** 更新提交通过复扫后可推送的最早时间；新提交为空。 */
  availableAt?: string
}

export function loadReviewQueue(storage: GardenStorage | null): GardenReviewEntry[] {
  return readJsonList<GardenReviewEntry>(storage, GARDEN_REVIEW_QUEUE_KEY)
}

export function submitToReviewQueue(
  storage: GardenStorage | null,
  args: {
    manifestId: string
    name: string
    version: string
    kind: string
    scan: GardenScanResult
    updateOf?: string
    availableAtMs?: number | null
  },
): { ok: boolean; reason?: string; entry?: GardenReviewEntry } {
  if (!args.scan.passed) {
    return {
      ok: false,
      reason: `L1 自动扫描未通过（${args.scan.failures.length} 项），直接拒绝，不进人工队列。`,
    }
  }
  const list = loadReviewQueue(storage)
  const entry: GardenReviewEntry = {
    id: `${args.manifestId}@${args.version}`,
    manifestId: args.manifestId,
    name: args.name,
    version: args.version,
    kind: args.kind,
    submittedAt: new Date().toISOString(),
    l1Passed: true,
    status: 'pending-human-review',
    updateOf: args.updateOf,
    availableAt: args.availableAtMs ? new Date(args.availableAtMs).toISOString() : undefined,
  }
  const next = list.filter((item) => item.id !== entry.id)
  next.push(entry)
  writeJsonList(storage, GARDEN_REVIEW_QUEUE_KEY, next)
  return { ok: true, entry }
}
