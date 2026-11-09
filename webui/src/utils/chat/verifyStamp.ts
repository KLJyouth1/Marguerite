/**
 * `scripts/verify.sh` 机器戳记（`artifacts/verify-stamp.json`）的读取与判定。
 *
 * 为什么要有这一层：回执原先只读 `task.receipt` 的 `verification.status`，而那个状态
 * 由「命令退出码」推出 —— `--fast`、带 `[SKIP]`、扫描面为 0 的运行都能显示"通过"。
 * 门禁自己已经把模式 / clean / 逐项结果写进戳记，前端只负责**读**，不另造一套真相。
 *
 * 纯函数：不碰 DOM、不碰 RPC，便于单测。
 */

export type VerifyStampModeClass = 'fast' | 'governance' | 'full' | 'unknown'

/** 四态互斥：只有"完成档位 + clean + 无 SKIP + 有扫描项"才允许 `passed`。 */
export type VerificationVerdict = 'passed' | 'partial' | 'failed' | 'unverified'

export interface VerifyStampCheck {
  id: string
  /** `pass` | `fail` | `skip` | `not_run`（verify.sh 的原始词表） */
  status: string
  rc: number | null
}

export interface VerifyStampSummary {
  pass: number
  failed: number
  unverified: number
  notRun: number
}

export interface VerifyStamp {
  schema: string
  mode: string
  modeClass: VerifyStampModeClass
  clean: boolean
  head: string
  worktreeDirty: boolean | null
  started: string
  finished: string
  /** M11：判据版本。当前 `verify.sh` 戳记尚未声明 → 空串（显示「判据版本未知」）。 */
  criteriaVersion: string
  summary: VerifyStampSummary
  checks: VerifyStampCheck[]
}

const SCHEMA_PREFIX = 'marguerite.verify.stamp/'
const STAMP_PATH_RE = /(?:^|[\s"'`])STAMP=([^\s"'`]+)/
const STAMP_RELATIVE_RE = /artifacts[\\/]verify-stamp\.json$/i
const COMPLETION_TIER_RE = /(^|\s)(all|release)(\s|$)/

function text(value: unknown): string {
  return typeof value === 'string' ? value.trim() : ''
}

function int(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) ? Math.trunc(value) : 0
}

/**
 * 从工具结果里取 `STAMP=<路径>`。`--fast` 结尾会显式声明它只支撑可提交，
 * 所以这里只认路径，不认"看着像全绿"的任何文字。
 */
export function extractStampPath(result: unknown): string {
  const raw = text(result)
  if (!raw) return ''
  const match = STAMP_PATH_RE.exec(raw)
  if (!match) return ''
  const path = text(match[1])
  if (!path || path.toLowerCase() === 'unknown') return ''
  return path
}

/**
 * 把戳记的绝对路径收敛成工作区相对路径。
 *
 * `verify.sh` 跑在 Git Bash 下，绝对路径可能是 `D:/...` 或 `/d/...`，
 * `workspace.file.read` 只接受工作区内路径 —— 因此固定取 `artifacts/` 之后的后缀。
 */
export function stampWorkspacePath(raw: unknown): string {
  const path = text(raw).replace(/\\/g, '/')
  if (!path) return ''
  const match = STAMP_RELATIVE_RE.exec(path)
  if (!match) return ''
  return 'artifacts/verify-stamp.json'
}

/** 解析戳记 JSON；schema 不匹配或结构不可读时返回 null（不猜）。 */
export function parseVerifyStamp(raw: unknown): VerifyStamp | null {
  let value: unknown = raw
  if (typeof raw === 'string') {
    try {
      value = JSON.parse(raw)
    } catch (error) {
      // 戳记损坏时按「没有戳记」处理（不猜档位），但要留下解析失败原因。
      console.warn('[verify-stamp] 戳记 JSON 解析失败，按未验证处理', error)
      return null
    }
  }
  if (!value || typeof value !== 'object' || Array.isArray(value)) return null
  const record = value as Record<string, unknown>
  const schema = text(record.schema)
  if (!schema.startsWith(SCHEMA_PREFIX)) return null

  const modeClassRaw = text(record.mode_class).toLowerCase()
  const modeClass: VerifyStampModeClass =
    modeClassRaw === 'fast' || modeClassRaw === 'governance' || modeClassRaw === 'full'
      ? modeClassRaw
      : 'unknown'

  const summaryRaw = (record.summary && typeof record.summary === 'object')
    ? record.summary as Record<string, unknown>
    : {}
  const checksRaw = Array.isArray(record.checks) ? record.checks : []
  const checks: VerifyStampCheck[] = []
  for (const entry of checksRaw) {
    if (!entry || typeof entry !== 'object') continue
    const item = entry as Record<string, unknown>
    const id = text(item.id)
    if (!id) continue
    checks.push({
      id,
      status: text(item.status).toLowerCase() || 'unknown',
      rc: typeof item.rc === 'number' && Number.isFinite(item.rc) ? item.rc : null,
    })
  }

  const dirty = record.worktree_dirty
  return {
    schema,
    mode: text(record.mode),
    modeClass,
    clean: record.clean === true,
    head: text(record.head),
    worktreeDirty: typeof dirty === 'boolean' ? dirty : null,
    started: text(record.started),
    finished: text(record.finished),
    criteriaVersion: text(record.criteria_version) || text(record.criteriaVersion),
    summary: {
      pass: int(summaryRaw.pass),
      failed: int(summaryRaw.failed),
      unverified: int(summaryRaw.unverified),
      notRun: int(summaryRaw.not_run),
    },
    checks,
  }
}

/** SKIP 只在**未验证 + 未执行**两栏里；两者都不计入通过。 */
export function stampSkipped(stamp: VerifyStamp | null): number {
  if (!stamp) return 0
  return stamp.summary.unverified + stamp.summary.notRun
}

/** 完成档位：`--all` / `--release` 且 `--clean`。单跑 `--core` 也算 `mode_class=full`，所以必须看 mode。 */
export function isCompletionTier(stamp: VerifyStamp | null): boolean {
  if (!stamp) return false
  return COMPLETION_TIER_RE.test(stamp.mode) && stamp.clean
}

/**
 * 四态判定。
 * - `failed`：戳记里任一项失败（退出码优先于任何文字结论）
 * - `passed`：完成档位 + clean + 无 SKIP + 至少一个扫描项
 * - `partial`：跑过，但不足以支撑"完成"
 * - `unverified`：既无戳记也无回执命令
 */
export function stampVerdict(
  stamp: VerifyStamp | null,
  receiptChecks = 0,
): VerificationVerdict {
  if (stamp) {
    if (stamp.summary.failed > 0 || stamp.checks.some(check => check.status === 'fail')) return 'failed'
    if (isCompletionTier(stamp) && stampSkipped(stamp) === 0 && stamp.checks.length > 0) return 'passed'
    return 'partial'
  }
  return receiptChecks > 0 ? 'partial' : 'unverified'
}

/** 降级项：戳记里没通过/没跑的项，就是这轮**没做到的检查**，必须在回执里点名。 */
export function stampDegradations(stamp: VerifyStamp | null): VerifyStampCheck[] {
  if (!stamp) return []
  return stamp.checks.filter(check => check.status !== 'pass')
}

/**
 * 判据集合：本次实际执行过的门禁项。
 * 戳记缺失时回落到回执里的命令数（来源不同，文案必须区分）。
 */
export function stampCriteria(
  stamp: VerifyStamp | null,
  receiptChecks = 0,
): { count: number, source: 'stamp' | 'receipt' | 'none' } {
  if (stamp && stamp.checks.length > 0) return { count: stamp.checks.length, source: 'stamp' }
  if (receiptChecks > 0) return { count: receiptChecks, source: 'receipt' }
  return { count: 0, source: 'none' }
}

/** M11：判据版本。拿不到就返回空串 —— 调用方必须显示「未知」，不得显示为 0 或省略。 */
export function stampCriteriaVersion(stamp: VerifyStamp | null): string {
  return stamp?.criteriaVersion ?? ''
}

/** 戳记时间 → `MM-DD HH:mm`（本地时区）；无法解析时返回空串，不显示 `Invalid Date`。 */
export function formatStampTime(iso: unknown): string {
  const raw = text(iso)
  if (!raw) return ''
  const ms = Date.parse(raw)
  if (!Number.isFinite(ms)) return ''
  const date = new Date(ms)
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`
}
