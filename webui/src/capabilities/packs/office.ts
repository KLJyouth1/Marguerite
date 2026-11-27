/**
 * 办公文档执行器：`/api/office/*` 的前端客户端 + 参数 → spec 的组装。
 *
 * 三条约定：
 *   1. **不猜**：模板、样张、能力探测全部来自网关（`/api/office/templates`），
 *      前端不内置一份可能过期的模板清单；
 *   2. **预览与生成分开**：预览只拿结构（哪一页有哪些块），生成才落盘；
 *   3. **失败带码**：错误码 + 修复建议原样透出，不包成「操作失败」。
 */
import type { PackFile, PackRunResult } from './store'

/** 字节单位换算基数（formatBytes 用）。 */
const BYTES_PER_KB = 1024
const BYTES_PER_MB = BYTES_PER_KB * BYTES_PER_KB

export interface OfficeTemplate {
  id: string
  label: string
  description: string
  formats: string[]
  palette: {
    bg: string
    surface: string
    ink: string
    inkMuted: string
    primary: string
    accent: string
    border: string
    darkBg: string
    darkInk: string
    series: string[]
  }
  typeScale: {
    latin: string
    cjk: string
    title: number
    h1: number
    h2: number
    body: number
    small: number
  }
  rounded: boolean
  page: { widthIn: number; heightIn: number; marginIn: number }
}

export interface OfficeCatalog {
  ok: boolean
  templates: OfficeTemplate[]
  dependencies: Record<string, { available: boolean; error?: string }>
  fonts: { families: Record<string, boolean>; cjkReady: boolean; searched: string[] }
  formats: string[]
}

export type OfficeFormat = 'docx' | 'pptx' | 'xlsx'

export interface OfficeBlockPreview {
  kind: string
  level?: number
  text?: string
  chars?: number
  ordered?: boolean
  count?: number
  items?: unknown[]
  rows?: number
  columns?: number
  head?: string[]
  path?: string
  caption?: string
  chartType?: string
  title?: string
  categories?: string[]
  series?: Array<{ name: string; values: number[] }>
  tone?: string
}

export interface OfficeSlidePreview {
  index: number
  layout: string
  title: string
  subtitle: string
  eyebrow: string
  blocks: OfficeBlockPreview[]
  notes: string
}

export interface OfficeSheetPreview {
  name: string
  title: string
  columns: string[]
  rows: number
  sample: string[][]
  formulas: number
  charts: number
  conditionalFormats: number
}

export interface OfficePreview {
  ok: boolean
  format: OfficeFormat
  template: string
  title: string
  warnings: string[]
  outline:
    | { kind: 'slides'; slides: OfficeSlidePreview[]; count: number }
    | { kind: 'blocks'; blocks: OfficeBlockPreview[]; count: number; headings: OfficeBlockPreview[] }
    | { kind: 'sheets'; sheets: OfficeSheetPreview[]; count: number }
}

export interface OfficeGenerateResult {
  ok: true
  format: OfficeFormat
  template: string
  path: string
  name: string
  bytes: number
  elapsedMs: number
  title: string
  mime: string
  folder: string
  metrics: Record<string, unknown>
  warnings: string[]
  downloadUrl?: string
  artifactId?: string
}

/** 网关返回的错误体（与 pyengine `OfficeRenderError.to_payload()` 对齐）。 */
export interface OfficeErrorBody {
  ok: false
  code: string
  error: string
  remedy?: string
  details?: Record<string, unknown>
}

const TOKEN_KEY = 'marguerite.wsToken'
const API_ROOT = '/api/office'

function authHeaders(): Record<string, string> {
  let token = ''
  try {
    token = sessionStorage.getItem(TOKEN_KEY) || ''
  } catch {
    console.warn('[F10] swallowed error at webui/src/capabilities/packs/office.ts:138')
    token = ''
  }
  return token ? { Authorization: `Bearer ${token}` } : {}
}

export class OfficeApiError extends Error {
  status: number
  body: OfficeErrorBody | null

  constructor(message: string, status: number, body: OfficeErrorBody | null) {
    super(message)
    this.name = 'OfficeApiError'
    this.status = status
    this.body = body
  }
}

async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  const response = await fetch(`${API_ROOT}${path}`, {
    ...init,
    credentials: 'same-origin',
    headers: {
      ...(init.body ? { 'Content-Type': 'application/json' } : {}),
      ...authHeaders(),
      ...((init.headers as Record<string, string>) || {}),
    },
  })
  const text = await response.text()
  let body: unknown = null
  try {
    body = text ? JSON.parse(text) : null
  } catch {
    console.warn('[F10] swallowed error at webui/src/capabilities/packs/office.ts:170')
    body = null
  }
  if (!response.ok) {
    const payload = (body || {}) as Partial<OfficeErrorBody>
    throw new OfficeApiError(
      payload.error || `HTTP ${response.status}`,
      response.status,
      (body as OfficeErrorBody) || null,
    )
  }
  return body as T
}

export const officeApi = {
  catalog: () => request<OfficeCatalog>('/templates'),
  preview: (spec: Record<string, unknown>) =>
    request<OfficePreview>('/preview', { method: 'POST', body: JSON.stringify(spec) }),
  generate: (spec: Record<string, unknown>) =>
    request<OfficeGenerateResult>('/generate', { method: 'POST', body: JSON.stringify(spec) }),
  reveal: (path: string, action: 'reveal' | 'open' = 'reveal') =>
    request<{ ok: boolean; folder: string; path: string }>('/reveal', {
      method: 'POST',
      body: JSON.stringify({ path, action }),
    }),
}

/** 一份内容 spec。字段与 pyengine `opensquilla.office.renderer` 对齐。 */
export interface OfficeSpec {
  format: OfficeFormat
  template: string
  title: string
  subtitle: string
  author?: string
  department?: string
  eyebrow?: string
  blocks?: unknown[]
  slides?: unknown[]
  sheets?: unknown[]
  outputDir?: string
  filename?: string
  projectPath?: string
  sessionKey?: string
}

/** 取某个模板的样张（真内容，不是 lorem），用于「先看效果再改」。 */
export async function loadSample(template: string, format: OfficeFormat): Promise<OfficeSpec | null> {
  const response = await request<{ ok: boolean; spec?: OfficeSpec }>(
    `/sample?template=${encodeURIComponent(template)}&format=${encodeURIComponent(format)}`,
  )
  return response?.spec ?? null
}

interface OutlineLine {
  kind: 'h1' | 'h2' | 'h3' | 'bullet' | 'paragraph'
  text: string
}

/** 解析大纲文本：`#` 标题、`-` 列表、其它当正文。 */
export function parseOutline(text: string): OutlineLine[] {
  const lines: OutlineLine[] = []
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim()
    if (!line) continue
    const heading = /^(#{1,3})\s+(.*)$/.exec(line)
    if (heading) {
      const level = heading[1].length
      lines.push({ kind: level === 1 ? 'h1' : level === 2 ? 'h2' : 'h3', text: heading[2].trim() })
      continue
    }
    const bullet = /^[-*·]\s+(.*)$/.exec(line)
    if (bullet) {
      lines.push({ kind: 'bullet', text: bullet[1].trim() })
      continue
    }
    lines.push({ kind: 'paragraph', text: line })
  }
  return lines
}

/** 大纲 → Word 块。 */
export function outlineToBlocks(text: string): unknown[] {
  const blocks: unknown[] = [{ type: 'toc' }]
  let pending: string[] = []
  const flush = () => {
    if (pending.length) {
      blocks.push({ type: 'list', items: [...pending] })
      pending = []
    }
  }
  for (const line of parseOutline(text)) {
    if (line.kind === 'bullet') {
      pending.push(line.text)
      continue
    }
    flush()
    if (line.kind === 'h1') blocks.push({ type: 'heading', level: 1, text: line.text })
    else if (line.kind === 'h2') blocks.push({ type: 'heading', level: 2, text: line.text })
    else if (line.kind === 'h3') blocks.push({ type: 'heading', level: 3, text: line.text })
    else blocks.push({ type: 'paragraph', text: line.text })
  }
  flush()
  return blocks
}

/** 大纲 → 幻灯片。首个 `#` 之前的内容落到概览页，避免用户写的导语被丢掉。 */
export function outlineToSlides(
  text: string,
  meta: { title: string; subtitle: string; eyebrow?: string },
): unknown[] {
  const slides: unknown[] = [
    { layout: 'cover', title: meta.title, subtitle: meta.subtitle, eyebrow: meta.eyebrow || '' },
    { layout: 'toc' },
  ]
  let current: { layout: string; title: string; blocks: unknown[] } | null = null
  let pending: string[] = []
  const flush = () => {
    if (!current) return
    if (pending.length) {
      current.blocks.push({ type: 'list', items: [...pending] })
      pending = []
    }
  }
  for (const line of parseOutline(text)) {
    if (line.kind === 'h1' || line.kind === 'h2') {
      flush()
      current = { layout: 'bullets', title: line.text, blocks: [] }
      slides.push(current)
      continue
    }
    if (!current) {
      current = { layout: 'bullets', title: meta.title || '概览', blocks: [] }
      slides.push(current)
    }
    if (line.kind === 'bullet') pending.push(line.text)
    else {
      flush()
      current.blocks.push({ type: 'paragraph', text: line.text })
    }
  }
  flush()
  slides.push({
    layout: 'end',
    title: '谢谢',
    subtitle: meta.subtitle ? `联系方式与后续安排：${meta.subtitle}` : '',
  })
  return slides
}

/**
 * 大纲 → 工作表。
 *
 * `|` 分隔的行按表格解析（首行是表头）；否则整体当成一列清单。
 * 不做「猜列」——猜错了比不猜更糟。
 */
export function outlineToSheets(text: string): unknown[] {
  const rows = text
    .split(/\r?\n/)
    .map(line => line.trim())
    .filter(Boolean)
  const isTable = rows.some(line => line.includes('|'))
  if (!isTable) {
    return [
      {
        name: '清单',
        title: '内容清单',
        columns: [{ title: '序号', width: 8 }, { title: '内容', width: 60 }],
        rows: rows.map((line, index) => [index + 1, line]),
      },
    ]
  }
  const cells = rows.map(line => line.replace(/^\||\|$/g, '').split('|').map(cell => cell.trim()))
  const width = Math.max(...cells.map(row => row.length))
  const head = cells[0]
  return [
    {
      name: '数据',
      columns: Array.from({ length: width }, (_, index) => ({
        title: head[index] || `列${index + 1}`,
        width: 16,
      })),
      rows: cells.slice(1),
      autoFilter: true,
    },
  ]
}

/**
 * 参数 + 样张 → 完整 spec。
 *
 * 逻辑：先拿样张打底（保证开箱就是一份完整的文档），再用用户填的标题/大纲覆盖。
 * 用户没填大纲就保留样张内容 —— 这比给一份空白模板更有用。
 */
export function buildSpec(
  format: OfficeFormat,
  params: Record<string, string | number>,
  sample: OfficeSpec | null,
): OfficeSpec {
  const template = String(params.template || 'formal-report')
  const title = String(params.title || '').trim()
  const subtitle = String(params.subtitle || '').trim()
  const outline = String(params.outline || '')

  const base: OfficeSpec = sample
    ? { ...sample }
    : { format, template, title: '', subtitle: '' }
  base.format = format
  base.template = template
  if (title) base.title = title
  if (subtitle) base.subtitle = subtitle
  if (!base.title) base.title = '未命名文档'

  if (outline.trim()) {
    if (format === 'pptx') {
      base.slides = outlineToSlides(outline, {
        title: base.title,
        subtitle: base.subtitle,
        eyebrow: base.eyebrow,
      })
      delete base.blocks
    } else if (format === 'docx') {
      base.blocks = outlineToBlocks(outline)
      delete base.slides
    } else {
      base.sheets = outlineToSheets(outline)
    }
  }
  return base
}

/** 生成结果 → 能力包统一结果（文件列表 + 摘要 + 读数）。 */
export function toPackResult(
  payload: OfficeGenerateResult,
  action: string,
): PackRunResult {
  const metrics = payload.metrics || {}
  const parts: string[] = []
  if (typeof metrics.slides === 'number') parts.push(`${metrics.slides} 页`)
  if (typeof metrics.sheets === 'number') parts.push(`${metrics.sheets} 张表`)
  if (typeof metrics.tables === 'number') parts.push(`${metrics.tables} 张表格`)
  if (typeof metrics.formulas === 'number') parts.push(`${metrics.formulas} 条公式`)
  if (typeof metrics.charts === 'number') parts.push(`${metrics.charts} 个图表`)
  parts.push(formatBytes(payload.bytes))
  parts.push(`${payload.elapsedMs} ms`)

  const files: PackFile[] = [
    {
      name: payload.name,
      path: payload.path,
      bytes: payload.bytes,
      mime: payload.mime,
      artifactId: payload.artifactId,
      downloadUrl: payload.downloadUrl,
    },
  ]

  return {
    ok: true,
    packId: 'office-docs',
    action,
    summary: parts.join(' · '),
    files,
    preview: { kind: 'none' },
    warnings: payload.warnings || [],
    office: payload,
  }
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'
  if (bytes < BYTES_PER_KB) return `${bytes} B`
  if (bytes < BYTES_PER_MB) return `${(bytes / BYTES_PER_KB).toFixed(1)} KB`
  return `${(bytes / BYTES_PER_MB).toFixed(2)} MB`
}

export const OFFICE_FORMATS: OfficeFormat[] = ['pptx', 'docx', 'xlsx']
