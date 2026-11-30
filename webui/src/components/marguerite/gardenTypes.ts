/**
 * gardenTypes.ts — 技能花圃（Skill Garden）阶段 1 原型的共享类型。
 *
 * 依据：docs/design/ecosystem-closed-loop-2026-11-30.md §3.1 / §4.1、
 * docs/design/ecosystem-landing-plan-2026-11-30.md §2（阶段 1）。
 *
 * 本文件是纯类型 + 纯函数：不调任何后端接口、不发网络请求、不读写
 * 存储。花圃原型的数据全部来自本地种子（gardenSeeds.ts）与浏览器
 * localStorage（gardenStore.ts）；没有后端支撑的功能在界面上诚实标
 * “未接通”，不做假按钮、假数据、假执行。
 *
 * 命名：原创名“技能花圃（Skill Garden）”，不照搬 WorkBuddy 的叫法。
 */

/** 花圃条目的种类：Skill / 模板 / MCP 服务。Demo 是阶段 2 的事，不在本阶段。 */
export type GardenSeedKind = 'skill' | 'template' | 'mcp-service'

/** 条目适用的模式：'all' 表示三模式通用（方舟变体、MCP 服务均属此类）。 */
export type GardenMode = 'video' | 'coding' | 'office' | 'all'

/** 权限的性质：只读 / 写操作 / 对外调用。写操作与对外调用必须逐项说明理由。 */
export type GardenPermissionKind = 'read' | 'write' | 'external'

/**
 * 一项权限声明。reason 是必填的逐项说明：写清“它能看到什么、能做
 * 什么、能分享什么，以及为什么需要”。理由含糊（L1 扫描判为空或过短）
 * 的提交直接拒绝，不进人工队列。
 */
export interface GardenPermission {
  scope: string
  reason: string
  kind: GardenPermissionKind
}

/**
 * 来源追溯：仓库内真实文档或代码路径 + 章节。每个种子必须可追溯到
 * 来源；来源写不出的内容不进花圃（不现编假 Skill）。
 */
export interface GardenSource {
  /** 仓库内路径，例如 docs/design/collaboration-ark-2026-11-30.md */
  doc: string
  /** 章节，例如 §2（方向制定） */
  section: string
}

/**
 * 方舟通用化变体的信任背书。方舟 Skill 本身不直接进集市，只有被多个
 * 项目验证过的通用化变体才可提交（闭环设计 §1.5 / §3.1）。
 * acceptanceSummary 只有在作者自愿公开的真实方舟验收摘要存在时才填；
 * 当前全部种子均无真实项目验收记录，因此一律为 null——绝不伪造背书。
 */
export interface GardenArkVariant {
  /** 方舟 Skill id，例如 ark-direction */
  arkSkillId: string
  /** 设计稿章节，例如 collaboration-ark §2 */
  designSection: string
  /** 作者自愿公开的验收摘要；无真实记录时为 null */
  acceptanceSummary: string | null
}

export interface GardenSeed {
  id: string
  name: string
  kind: GardenSeedKind
  mode: GardenMode
  description: string
  /** 种子版本号；当前全部种子均为 1.0.0，更新须走复扫 + 12 小时延迟。 */
  version: string
  /** 上架日期（ISO 日期）；更新延迟按此 + 12 小时起算的规则见 gardenL1Scan。 */
  publishedAt: string
  permissions: GardenPermission[]
  source: GardenSource
  /** MCP 服务种子的官方文档链接（仅 mcp-service 有；来自 MCP 目录文档原文）。 */
  docsUrl?: string
  /** 方舟通用化变体才有；非变体为 undefined。 */
  arkVariant?: GardenArkVariant
  /**
   * L1 自动扫描是否通过。本字段是“断言”：gardenCore.test.ts 会把每
   * 个种子的 manifest 实际跑一遍扫描器，通过才算数；扫描器改规则后
   * 若有种子不通过，测试即失败，不靠人工保证。
   */
  l1Passed: boolean
  /** 人工 Verified：冷启动期由 Noah + 核心用户兼任评审，当前全部为 false。 */
  verified: boolean
}

/** 提交进花圃的 manifest 形状（发布入口接收的 JSON 即此形状）。 */
export interface GardenManifestInput {
  id: string
  name: string
  version: string
  kind: GardenSeedKind
  mode: GardenMode
  description: string
  source: GardenSource
  permissions: GardenPermission[]
  /** 内容落点：SKILL.md 路径或模板文档路径，二者至少其一。 */
  contentRef?: string
  skillMd?: string
  /** 声明的对外调用主机名列表；manifest 里出现未声明的 URL 即拒绝。 */
  externalCalls?: string[]
  docsUrl?: string
}

/** 把一个种子转成可提交的 manifest 形状，供 L1 自检复用。 */
export function seedToManifest(seed: GardenSeed): GardenManifestInput {
  return {
    id: seed.id,
    name: seed.name,
    version: seed.version,
    kind: seed.kind,
    mode: seed.mode,
    description: seed.description,
    source: seed.source,
    permissions: seed.permissions,
    contentRef: seed.source.doc,
    docsUrl: seed.docsUrl,
  }
}

/* ── 信任分（L3）：只由可验证的维度加权，公式公开 ─────────────── */
/**
 * 信任分 0–100（闭环设计 §4.1 L3：搜索排序用，公示计分维度、不公示
 * 精确算法防刷——本原型把公式本身写进代码与文档，维度与分值全部公开，
 * 因为种子内容全部可追溯、无刷分空间；将来引入用户行为后再收紧）。
 *
 *   L1 自动扫描通过        +40
 *   来源可追溯（仓库内路径） +20
 *   方舟验收摘要（真实记录） +20（当前种子全部为 0，无真实记录）
 *   人工 Verified           +20（当前全部为 0，尚未人工审核）
 *
 * 当前种子满分 60/100——这是诚实的上限，不是缺陷：人工审核与方舟
 * 验收背书补上后才会涨分。界面必须同时展示分项，不只给一个总数。
 */
export const TRUST_L1_POINTS = 40
export const TRUST_SOURCE_POINTS = 20
export const TRUST_ARK_POINTS = 20
export const TRUST_VERIFIED_POINTS = 20

export interface TrustPart {
  key: 'l1' | 'source' | 'ark' | 'verified'
  points: number
  earned: boolean
}

export interface TrustScore {
  score: number
  parts: TrustPart[]
}

export function computeTrustScore(seed: Pick<GardenSeed, 'l1Passed' | 'source' | 'arkVariant' | 'verified'>): TrustScore {
  const parts: TrustPart[] = [
    { key: 'l1', points: TRUST_L1_POINTS, earned: seed.l1Passed },
    {
      key: 'source',
      points: TRUST_SOURCE_POINTS,
      earned: seed.source.doc.trim().length > 0 && seed.source.section.trim().length > 0,
    },
    {
      key: 'ark',
      points: TRUST_ARK_POINTS,
      earned: seed.arkVariant?.acceptanceSummary != null && seed.arkVariant.acceptanceSummary.trim().length > 0,
    },
    { key: 'verified', points: TRUST_VERIFIED_POINTS, earned: seed.verified },
  ]
  return { score: parts.reduce((sum, p) => sum + (p.earned ? p.points : 0), 0), parts }
}
