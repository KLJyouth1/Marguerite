/**
 * 编译式 Wiki L1（Knowledge Card）的前端 lint。
 *
 * 解析约定与 `core/src/kb/knowledge_card.rs::render_markdown` 是同一份格式：
 * `## Claims` / `## Evidence` 小节 + `- supersedes: <id>` 行。Rust 侧是权威实现；
 * 这里只做结构层检查（断链 / 重复标题 / 无证据断言 / 过期 / 孤立页 / 证据缺定位锚），
 * 断言语义正确性不属于 lint 能力，与 Rust 侧的边界声明一致。
 */

export interface LintablePage {
  id: string
  title: string
  updatedAt?: number
  content?: string
}

export type KnowledgeCardIssueKind =
  | 'brokenSupersedes'
  | 'duplicateTitle'
  | 'claimWithoutEvidence'
  | 'stalePage'
  | 'orphanPage'
  | 'unanchoredEvidence'

export interface KnowledgeCardIssue {
  pageId: string
  kind: KnowledgeCardIssueKind
  /** 机器可读的具体值（缺失的 id、重复的标题等）；措辞由 i18n 层负责。 */
  detail: string
}

export interface ParsedKnowledgeCard {
  supersedes: string | null
  claims: string[]
  evidence: string[]
}

const SECTION_CLAIMS = '## Claims'
const SECTION_EVIDENCE = '## Evidence'
const SUPERSEDES_LINE = /^- supersedes:\s*(.*)$/m

/** 解析一张知识卡的 Markdown；没有卡片约定小节时返回 null（视为普通知识页）。 */
export function parseKnowledgeCard(content: string): ParsedKnowledgeCard | null {
  if (!content.includes(SECTION_CLAIMS) && !content.includes(SECTION_EVIDENCE)) return null
  let supersedes: string | null = null
  const match = SUPERSEDES_LINE.exec(content)
  if (match) {
    const value = match[1].trim()
    supersedes = value === '' || value === 'none' ? null : value
  }
  return {
    supersedes,
    claims: sectionItems(content, SECTION_CLAIMS),
    evidence: sectionItems(content, SECTION_EVIDENCE),
  }
}

/** 取某个小节下的 `- ` 列表项；Rust 渲染的空小节占位（「（暂无…）」）不计入。 */
function sectionItems(content: string, section: string): string[] {
  const start = content.indexOf(section)
  if (start < 0) return []
  const rest = content.slice(start + section.length)
  const nextSection = rest.indexOf('\n## ')
  const body = nextSection >= 0 ? rest.slice(0, nextSection) : rest
  return body
    .split('\n')
    .map(line => line.trim())
    .filter(line => line.startsWith('- '))
    .map(line => line.slice(2).trim())
    .filter(item => !item.startsWith('（'))
}

/**
 * 对一批知识页做结构 lint。确定性：输出按 (pageId, 出现顺序) 排序；
 * `nowMs` 由调用方注入，`staleAfterMs <= 0` 时关闭过期检查。
 */
export function lintKnowledgePages(
  pages: readonly LintablePage[],
  nowMs: number,
  staleAfterMs: number,
): KnowledgeCardIssue[] {
  const issues: KnowledgeCardIssue[] = []
  const byId = new Map(pages.map(page => [page.id, page] as const))

  // 重复标题：同标题（去首尾空白）多于一页时，报告除首现外的每一页。
  const seenTitles = new Map<string, string>()
  for (const page of pages) {
    const title = page.title.trim()
    const firstId = seenTitles.get(title)
    if (firstId === undefined) {
      seenTitles.set(title, page.id)
    } else {
      issues.push({ pageId: page.id, kind: 'duplicateTitle', detail: firstId })
    }
  }

  for (const page of pages) {
    const card = page.content === undefined ? null : parseKnowledgeCard(page.content)
    if (card === null) continue

    if (card.supersedes !== null && !byId.has(card.supersedes)) {
      issues.push({ pageId: page.id, kind: 'brokenSupersedes', detail: card.supersedes })
    }
    if (card.claims.length > 0 && card.evidence.length === 0) {
      issues.push({ pageId: page.id, kind: 'claimWithoutEvidence', detail: String(card.claims.length) })
    }
    for (const ref of card.evidence) {
      if (!ref.includes('#')) {
        issues.push({ pageId: page.id, kind: 'unanchoredEvidence', detail: ref })
      }
    }
    if (
      staleAfterMs > 0 &&
      page.updatedAt !== undefined &&
      nowMs - page.updatedAt > staleAfterMs
    ) {
      issues.push({ pageId: page.id, kind: 'stalePage', detail: String(page.updatedAt) })
    }
    // 孤立页：无 supersede 入边/出边、也没有 evidence 锚定的卡片页（多页时才判）。
    const someoneSupersedesThis = pages.some(other => {
      const otherCard =
        other.content === undefined ? null : parseKnowledgeCard(other.content)
      return otherCard?.supersedes === page.id
    })
    if (
      pages.length > 1 &&
      card.supersedes === null &&
      !someoneSupersedesThis &&
      card.evidence.length === 0
    ) {
      issues.push({ pageId: page.id, kind: 'orphanPage', detail: '' })
    }
  }

  return issues.sort(
    (a, b) => a.pageId.localeCompare(b.pageId) || a.kind.localeCompare(b.kind),
  )
}
