/**
 * 回合变更清单的纯数据模型。
 *
 * 诚实边界（与后端台账对齐）：
 *   · 只接受**真实来源**：`sessions.fileChanges`（文件 diff 台账）与
 *     `artifacts.list`（产物台账）。函数签名里没有「模型文本」这一路输入，
 *     因此模型说「我改了 A」不会产生任何条目；
 *   · 时间戳缺失的条目无法归属到某个回合，直接丢弃，不猜「大概是本回合的」；
 *   · 配置项不另造台账：精确识别 `config.yaml` / `.env` 等路径后，仍用同一份
 *     文件 diff 作为证据（来源字段标明是文件台账）。
 */
import type { ArtifactPayload } from '@/types/rpc'
import { countDiffLines, type SessionFileChange } from '@/utils/chat/toolPayload'

export type ChangeSetKind = 'file' | 'artifact' | 'config'
export type ChangeSetOp = 'create' | 'modify' | 'delete' | 'move' | 'copy' | 'unknown'

export interface ChangeSetEvidence {
  source: 'sessions.fileChanges' | 'artifacts.list'
  tool?: string
  /** unix 秒 */
  ts?: number
  /** 产物版本标识（sha256 前 10 位）；文件条目为空 */
  version?: string
}

export interface ChangeSetEntry {
  id: string
  kind: ChangeSetKind
  op: ChangeSetOp
  path: string
  added: number | null
  removed: number | null
  /** 产物字节数；文件条目为 null */
  size: number | null
  evidence: ChangeSetEvidence
  /** 能否用真实 before 快照回退；产物条目默认不能 */
  revertable: boolean
}

export interface ChangeSetSummary {
  files: number
  artifacts: number
  config: number
  added: number
  removed: number
}

export interface BuildChangeSetInput {
  files?: SessionFileChange[]
  artifacts?: ArtifactPayload[]
  /** 回合开始（unix 秒）；null 表示无法归属 */
  sinceSeconds: number | null
  /** 回合结束（unix 秒，可选） */
  untilSeconds?: number | null
}

const CLOCK_SKEW_SECONDS = 5

const CONFIG_NAMES = new Set([
  'config.yaml',
  'config.yml',
  'config.toml',
  'config.json',
  '.env',
])

export function isConfigPath(path: string): boolean {
  const normalized = String(path || '').replace(/\\/g, '/').toLowerCase()
  const name = normalized.split('/').pop() || ''
  if (CONFIG_NAMES.has(name)) return true
  // `settings/*.json` / `config/*.yaml` 这类目录约定：路径**目录段**必须是
  // settings/config，不能凭文件名里有 "settings" 就误判（如 src/settings.ts）。
  const segments = normalized.split('/').filter(Boolean)
  const parent = segments.length >= 2 ? segments[segments.length - 2] : ''
  const configDir = parent === 'settings' || parent === 'config' || parent === 'configs'
  return configDir && ['.json', '.yaml', '.yml', '.toml'].some(ext => name.endsWith(ext))
}

export function toEpochSeconds(value: unknown): number | null {
  if (value === null || value === undefined || value === '') return null
  if (typeof value === 'number') {
    if (!Number.isFinite(value) || value <= 0) return null
    return value >= 1e12 ? Math.floor(value / 1000) : Math.floor(value)
  }
  const raw = String(value).trim()
  if (!raw) return null
  if (/^\d+(?:\.\d+)?$/.test(raw)) return toEpochSeconds(Number(raw))
  const parsed = Date.parse(raw)
  return Number.isFinite(parsed) ? Math.floor(parsed / 1000) : null
}

function artifactTs(artifact: ArtifactPayload): number | null {
  return toEpochSeconds(artifact.ts ?? artifact.createdAt ?? artifact.epoch)
}

function artifactSize(artifact: ArtifactPayload): number | null {
  const raw = artifact.size
  if (typeof raw === 'number' && Number.isFinite(raw) && raw >= 0) return Math.floor(raw)
  if (typeof raw === 'string' && /^\d+$/.test(raw.trim())) return Number(raw.trim())
  return null
}

function artifactPath(artifact: ArtifactPayload): string {
  return String(artifact.path || artifact.name || artifact.filename || '').trim()
}

function artifactOp(kind: string): ChangeSetOp {
  const normalized = String(kind || '').toLowerCase()
  if (normalized === 'moved') return 'move'
  if (normalized === 'copied') return 'copy'
  if (normalized === 'created' || normalized === 'generated' || normalized === '') return 'create'
  return 'create'
}

function fileOp(kind: string): ChangeSetOp {
  return kind === 'create' || kind === 'modify' || kind === 'delete' ? kind : 'unknown'
}

function withinWindow(
  ts: number | null,
  sinceSeconds: number | null,
  untilSeconds: number | null,
): boolean {
  if (ts === null) return false
  if (sinceSeconds === null) return false
  if (ts < sinceSeconds - CLOCK_SKEW_SECONDS) return false
  if (untilSeconds !== null && ts > untilSeconds + CLOCK_SKEW_SECONDS) return false
  return true
}

function fileStats(change: SessionFileChange): { added: number, removed: number } {
  if (change.added !== null || change.removed !== null) {
    return { added: change.added ?? 0, removed: change.removed ?? 0 }
  }
  return countDiffLines(change.diff)
}

/**
 * 真实台账 → 回合变更清单。
 *
 * 同一路径同时出现在文件台账与产物台账时，**文件台账优先**：它带 diff 与真实
 * before/after，是更可核验的那一份；产物只补足文件台账没有的条目。
 */
export function buildTurnChangeSet(input: BuildChangeSetInput): ChangeSetEntry[] {
  const since = input.sinceSeconds
  const until = input.untilSeconds ?? null
  const byPath = new Map<string, ChangeSetEntry>()

  // 台账是「最新在前」；反过来遍历，让每条路径保留**最早**那次改动的
  // 类型与时间（= 相对回合开始时的净效果），同时把多次改动的行数累加。
  for (const change of [...(input.files ?? [])].reverse()) {
    const path = String(change.path || '').trim()
    if (!path) continue
    if (!withinWindow(change.ts, since, until)) continue
    const stats = fileStats(change)
    const existing = byPath.get(path)
    if (existing) {
      existing.added = (existing.added ?? 0) + stats.added
      existing.removed = (existing.removed ?? 0) + stats.removed
      existing.revertable = existing.revertable
        || change.kind === 'create'
        || change.kind === 'modify'
        || change.kind === 'delete'
      continue
    }
    byPath.set(path, {
      id: `file:${path}:${change.ts ?? ''}`,
      kind: isConfigPath(path) ? 'config' : 'file',
      op: fileOp(change.kind),
      path,
      added: stats.added,
      removed: stats.removed,
      size: null,
      evidence: {
        source: 'sessions.fileChanges',
        tool: change.tool || undefined,
        ts: change.ts ?? undefined,
      },
      revertable: change.kind === 'create' || change.kind === 'modify' || change.kind === 'delete',
    })
  }

  for (const artifact of input.artifacts ?? []) {
    const path = artifactPath(artifact)
    if (!path) continue
    if (byPath.has(path)) continue
    const ts = artifactTs(artifact)
    if (!withinWindow(ts, since, until)) continue
    const version = String(artifact.sha256 || '').trim().slice(0, 10)
    byPath.set(path, {
      id: `artifact:${path}:${ts ?? ''}`,
      kind: 'artifact',
      op: artifactOp(String(artifact.kind || '')),
      path,
      added: null,
      removed: null,
      size: artifactSize(artifact),
      evidence: {
        source: 'artifacts.list',
        ts: ts ?? undefined,
        version: version || undefined,
      },
      // 产物台账只有 after，没有 before；不能假装能回退。
      revertable: false,
    })
  }

  return [...byPath.values()].sort((left, right) => {
    const leftTs = left.evidence.ts ?? 0
    const rightTs = right.evidence.ts ?? 0
    if (leftTs !== rightTs) return rightTs - leftTs
    return left.path.localeCompare(right.path)
  })
}

export function summarizeChangeSet(entries: ChangeSetEntry[]): ChangeSetSummary {
  return entries.reduce<ChangeSetSummary>((acc, entry) => {
    if (entry.kind === 'file') acc.files += 1
    else if (entry.kind === 'artifact') acc.artifacts += 1
    else acc.config += 1
    acc.added += entry.added ?? 0
    acc.removed += entry.removed ?? 0
    return acc
  }, { files: 0, artifacts: 0, config: 0, added: 0, removed: 0 })
}

export function formatSizeLabel(size: number | null): string {
  if (size === null || !Number.isFinite(size) || size < 0) return ''
  if (size < 1024) return `${size} B`
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KB`
  return `${(size / (1024 * 1024)).toFixed(1)} MB`
}
