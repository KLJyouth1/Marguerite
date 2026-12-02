/**
 * gardenL1Scan.ts — 技能花圃 L1 自动扫描（前置关卡）。
 *
 * 依据：docs/design/ecosystem-closed-loop-2026-11-30.md §4.1（L1 自动扫描）
 * 与 §4.4（更新即重新审核）、landing-plan §2 阶段 1 验收标准。
 *
 * 规则（失败直接拒，不进人工队列）：
 *   1. manifest 校验：必填字段、id/版本号格式、种类与模式枚举。
 *   2. 权限清单逐项说明：权限非空，每项都有 scope 与理由（理由过短即含糊，拒）。
 *   3. 内容落点：必须给出 SKILL.md 或模板文档的落点（二者至少其一）。
 *   4. 密钥扫描：递归扫描全部字符串字段，命中硬编码凭证模式即拒。
 *   5. 未声明的外部网络调用：manifest 里出现 URL（文档链接除外）却没有
 *      在 externalCalls 里声明主机名，即拒。
 *   6. 更新复扫：版本号必须递增；通过后默认 12 小时延迟才推送。
 *
 * 纯函数、无依赖、无网络，可在 Node 下直接跑（vitest 同款断言见
 * gardenCore.test.ts）。本文件不含任何真实密钥，只含检测模式串——
 * 模式串本身不是凭证，写进代码是安全的。
 */
import type { GardenManifestInput } from './gardenTypes'

export interface GardenCheck {
  id: string
  passed: boolean
  detail: string
}

export interface GardenScanResult {
  passed: boolean
  checks: GardenCheck[]
  /** 未通过时的拒绝原因（为空即通过）。 */
  failures: string[]
}

/** 更新默认延迟：12 小时（闭环设计 §4.1 / §4.4）。 */
export const GARDEN_UPDATE_DELAY_MS = 12 * 60 * 60 * 1000

const ID_RE = /^[a-z0-9][a-z0-9-]{2,63}$/
const VERSION_RE = /^\d+\.\d+\.\d+$/
const URL_RE = /https?:\/\/[^\s"'<>]+/g
const HOST_RE = /^[a-z0-9][a-z0-9.-]*[a-z0-9]$/i
/** 权限理由最短长度：低于此值视为“含糊写权限理由”，直接拒。 */
export const PERMISSION_REASON_MIN_LENGTH = 8

/**
 * 密钥检测模式。只列“高置信”模式，避免把普通文本误判：
 * GitHub PAT、OpenAI/Anthropic 风格 key、AWS Access Key、聊天软件 token、
 * PEM 私钥头、以及 `api_key = "..."` / `password = "..."` 这类显式赋值。
 * 注意：`sk-` 前缀单独出现不判（太宽），必须带足够长度的随机段。
 */
export const SECRET_PATTERNS: ReadonlyArray<{ id: string; pattern: RegExp }> = [
  { id: 'github-pat', pattern: /ghp_[A-Za-z0-9]{20,}/ },
  { id: 'github-fine-grained-pat', pattern: /github_pat_[A-Za-z0-9_]{20,}/ },
  { id: 'openai-key', pattern: /sk-(?:proj-|ant-)?[A-Za-z0-9_-]{20,}/ },
  { id: 'anthropic-key', pattern: /sk-ant-[A-Za-z0-9_-]{10,}/ },
  { id: 'aws-access-key', pattern: /AKIA[0-9A-Z]{16}/ },
  { id: 'slack-token', pattern: /xox[baprs]-[A-Za-z0-9-]{10,}/ },
  { id: 'pem-private-key', pattern: /-----BEGIN (?:RSA |EC |OPENSSH |PGP )?PRIVATE KEY-----/ },
  { id: 'api-key-assignment', pattern: /api[_-]?key\s*[:=]\s*['"][^'"]{8,}['"]/i },
  { id: 'password-assignment', pattern: /password\s*[:=]\s*['"][^'"]+['"]/i },
  { id: 'token-assignment', pattern: /(?:access[_-]?)?token\s*[:=]\s*['"][^'"]{16,}['"]/i },
  { id: 'bearer-token', pattern: /Bearer\s+[A-Za-z0-9._-]{20,}/ },
]

const VALID_KINDS = ['skill', 'template', 'mcp-service'] as const
const VALID_MODES = ['video', 'coding', 'office', 'all'] as const

type UnknownRecord = Record<string, unknown>

function isRecord(value: unknown): value is UnknownRecord {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

/** 递归收集全部字符串字段，返回 [字段路径, 值]。 */
export function collectStringFields(value: unknown, path = '$'): Array<[string, string]> {
  const out: Array<[string, string]> = []
  if (typeof value === 'string') {
    out.push([path, value])
  } else if (Array.isArray(value)) {
    value.forEach((item, i) => out.push(...collectStringFields(item, `${path}[${i}]`)))
  } else if (isRecord(value)) {
    for (const [key, item] of Object.entries(value)) out.push(...collectStringFields(item, `${path}.${key}`))
  }
  return out
}

function fail(checks: GardenCheck[], id: string, detail: string): void {
  checks.push({ id, passed: false, detail })
}

function pass(checks: GardenCheck[], id: string, detail: string): void {
  checks.push({ id, passed: true, detail })
}

/** L1 扫描主入口：输入为发布入口收到的 JSON（unknown，先校验形状）。 */
export function scanGardenManifest(input: unknown): GardenScanResult {
  const checks: GardenCheck[] = []

  if (!isRecord(input)) {
    fail(checks, 'manifest-is-object', 'manifest 必须是 JSON 对象。')
    return { passed: false, checks, failures: checks.filter((c) => !c.passed).map((c) => c.detail) }
  }
  const m = input as UnknownRecord & Partial<GardenManifestInput>

  // 1. 必填字段
  const required: Array<[string, unknown]> = [
    ['id', m.id],
    ['name', m.name],
    ['version', m.version],
    ['kind', m.kind],
    ['mode', m.mode],
    ['description', m.description],
    ['source.doc', (m.source as UnknownRecord | undefined)?.doc],
    ['source.section', (m.source as UnknownRecord | undefined)?.section],
  ]
  const missing = required.filter(([, v]) => typeof v !== 'string' || v.trim().length === 0).map(([k]) => k)
  if (missing.length > 0) {
    fail(checks, 'required-fields', `缺必填字段：${missing.join('、')}。`)
  } else {
    pass(checks, 'required-fields', '必填字段齐全。')
  }

  // id / version 格式
  if (typeof m.id === 'string' && !ID_RE.test(m.id)) {
    fail(checks, 'id-format', 'id 须为 3–64 位小写字母、数字与连字符，且以字母或数字开头。')
  } else if (typeof m.id === 'string') {
    pass(checks, 'id-format', 'id 格式正确。')
  }
  if (typeof m.version === 'string' && !VERSION_RE.test(m.version)) {
    fail(checks, 'version-format', 'version 须为 x.y.z 语义化版本号。')
  } else if (typeof m.version === 'string') {
    pass(checks, 'version-format', 'version 格式正确。')
  }

  // 种类 / 模式枚举
  if (typeof m.kind === 'string' && !(VALID_KINDS as readonly string[]).includes(m.kind)) {
    fail(checks, 'kind-valid', `kind 须为 skill / template / mcp-service 之一，当前为 ${m.kind}。`)
  } else if (typeof m.kind === 'string') {
    pass(checks, 'kind-valid', 'kind 合法。')
  }
  if (typeof m.mode === 'string' && !(VALID_MODES as readonly string[]).includes(m.mode)) {
    fail(checks, 'mode-valid', `mode 须为 video / coding / office / all 之一，当前为 ${m.mode}。`)
  } else if (typeof m.mode === 'string') {
    pass(checks, 'mode-valid', 'mode 合法。')
  }

  // 2. 权限清单：非空、逐项有理由
  if (!Array.isArray(m.permissions) || m.permissions.length === 0) {
    fail(checks, 'permissions-present', '权限清单不可为空：每项权限都要写清 scope 与理由。')
  } else {
    const bad = (m.permissions as unknown[]).filter((p) => {
      if (!isRecord(p)) return true
      const scope = typeof p.scope === 'string' ? p.scope.trim() : ''
      const reason = typeof p.reason === 'string' ? p.reason.trim() : ''
      return scope.length === 0 || reason.length < PERMISSION_REASON_MIN_LENGTH
    })
    if (bad.length > 0) {
      fail(
        checks,
        'permissions-reasons',
        `${bad.length} 项权限缺少 scope 或理由过短（理由至少 ${PERMISSION_REASON_MIN_LENGTH} 字，须写清为什么需要这项权限）。`,
      )
    } else {
      pass(checks, 'permissions-reasons', `权限清单 ${m.permissions.length} 项，逐项均有理由。`)
    }
  }

  // 3. 内容落点
  const contentRef = typeof m.contentRef === 'string' ? m.contentRef.trim() : ''
  const skillMd = typeof m.skillMd === 'string' ? m.skillMd.trim() : ''
  if (contentRef.length === 0 && skillMd.length === 0) {
    fail(checks, 'content-ref', '缺内容落点：须给出 contentRef（模板/文档路径）或 skillMd（SKILL.md 路径）。')
  } else {
    pass(checks, 'content-ref', '内容落点已给出。')
  }

  // 4. 密钥扫描：全部字符串字段
  const hits: string[] = []
  for (const [path, value] of collectStringFields(input)) {
    for (const { id, pattern } of SECRET_PATTERNS) {
      if (pattern.test(value)) hits.push(`${path}（${id}）`)
    }
  }
  if (hits.length > 0) {
    fail(checks, 'secret-scan', `密钥扫描命中硬编码凭证：${hits.join('；')}。请改用授权流程，绝不把凭证写进提交内容。`)
  } else {
    pass(checks, 'secret-scan', '密钥扫描通过，未发现硬编码凭证。')
  }

  // 5. 未声明的外部网络调用：URL 出现在 docsUrl / source.doc 以外的字段，
  //    却没有在 externalCalls 里声明主机名，即拒。
  const declaredHosts = new Set<string>()
  if (Array.isArray(m.externalCalls)) {
    for (const h of m.externalCalls) {
      if (typeof h === 'string' && HOST_RE.test(h.trim())) declaredHosts.add(h.trim().toLowerCase())
    }
  }
  const undeclared: string[] = []
  for (const [path, value] of collectStringFields(input)) {
    if (path === '$.docsUrl' || path === '$.source.doc') continue
    for (const match of value.match(URL_RE) ?? []) {
      let host = ''
      try {
        host = new URL(match).hostname.toLowerCase()
      } catch {
        host = ''
      }
      if (host && !declaredHosts.has(host)) undeclared.push(`${path} → ${host}`)
    }
  }
  if (undeclared.length > 0) {
    fail(
      checks,
      'external-calls-declared',
      `发现未声明的外部网络调用：${[...new Set(undeclared)].join('；')}。请在 externalCalls 里逐项声明主机名，或去掉该调用。`,
    )
  } else {
    pass(checks, 'external-calls-declared', '外部调用均已声明（或无外部调用）。')
  }

  const failures = checks.filter((c) => !c.passed).map((c) => c.detail)
  return { passed: failures.length === 0, checks, failures }
}

/** 比较 x.y.z 版本号：1 表示 a > b，-1 表示 a < b，0 表示相等。 */
export function compareVersions(a: string, b: string): number {
  const pa = a.split('.').map((n) => Number(n))
  const pb = b.split('.').map((n) => Number(n))
  for (let i = 0; i < 3; i += 1) {
    const da = pa[i] ?? 0
    const db = pb[i] ?? 0
    if (da !== db) return da > db ? 1 : -1
  }
  return 0
}

export interface GardenUpdateRescan {
  scan: GardenScanResult
  /** 版本未递增时为 null（直接拒，不进复扫）。 */
  versionBumped: boolean
  /** 通过后可推送的最早时间（提交时间 + 12 小时）；未通过时为 null。 */
  availableAtMs: number | null
}

/**
 * 更新复扫：版本号必须递增，否则直接拒；递增后跑完整 L1 扫描；
 * 通过后默认 12 小时延迟才推送（闭环设计 §4.1：更新延迟与复扫不是可选项）。
 */
export function rescanGardenUpdate(args: {
  currentVersion: string
  newManifest: unknown
  submittedAtMs: number
}): GardenUpdateRescan {
  const newVersion =
    isRecord(args.newManifest) && typeof args.newManifest.version === 'string' ? args.newManifest.version : ''
  if (newVersion === '' || compareVersions(newVersion, args.currentVersion) <= 0) {
    const scan: GardenScanResult = {
      passed: false,
      checks: [
        {
          id: 'version-bump',
          passed: false,
          detail: `更新版本号须高于当前版本 ${args.currentVersion}，当前为 ${newVersion || '（缺失）'}。`,
        },
      ],
      failures: [`更新版本号须高于当前版本 ${args.currentVersion}。`],
    }
    return { scan, versionBumped: false, availableAtMs: null }
  }
  const scan = scanGardenManifest(args.newManifest)
  return {
    scan,
    versionBumped: true,
    availableAtMs: scan.passed ? args.submittedAtMs + GARDEN_UPDATE_DELAY_MS : null,
  }
}
