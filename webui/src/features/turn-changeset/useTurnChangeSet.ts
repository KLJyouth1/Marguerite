/**
 * 回合变更清单的取数 / 回退编排。
 *
 * 只读两个真实台账：`sessions.fileChanges` 与 `artifacts.list`；回退走
 * `workspace.file_changes.list`（取回合开始前的 before 正文）+ `revert`。
 * 台账不可用就如实降级，绝不在前端拼一份「看起来像变更」的清单。
 */
import { computed, ref } from 'vue'
import type { ArtifactPayload, FileChangeListPayload } from '@/types/rpc'
import { normalizeSessionFileChanges } from '@/utils/chat/toolPayload'
import { earliestSnapshots } from '@/composables/chat/useTurnFileChanges'
import {
  buildTurnChangeSet,
  summarizeChangeSet,
  toEpochSeconds,
  type ChangeSetEntry,
} from './model'

type ChangesetRpc = {
  call: (method: string, params?: Record<string, unknown>) => Promise<unknown>
  supportsMethod?: (method: string) => boolean
}

export type ChangeSetState =
  | 'idle'
  | 'loading'
  | 'list'
  | 'empty'
  | 'unscoped'
  | 'degraded'
  | 'error'

export interface ChangeSetRevertFailure {
  path: string
  code: 'no_snapshot' | 'ledger_unavailable' | 'revert_failed' | 'artifact_no_snapshot'
  error: string
}

export interface ChangeSetRevertResult {
  reverted: number
  skipped: number
  failures: ChangeSetRevertFailure[]
}

export interface UseTurnChangeSetOptions {
  rpc: ChangesetRpc
  sessionKey: () => string
  since: () => string | number | null | undefined
  until?: () => string | number | null | undefined
}

export function useTurnChangeSet(options: UseTurnChangeSetOptions) {
  const entries = ref<ChangeSetEntry[]>([])
  const state = ref<ChangeSetState>('idle')
  const errorMessage = ref('')
  const reverting = ref(false)
  const failures = ref<ChangeSetRevertFailure[]>([])

  const summary = computed(() => summarizeChangeSet(entries.value))
  const canRevert = computed(() =>
    !!options.rpc.supportsMethod?.('workspace.file_changes.revert')
    && entries.value.some(entry => entry.revertable),
  )

  function reset() {
    entries.value = []
    state.value = 'idle'
    errorMessage.value = ''
    failures.value = []
  }

  async function load(): Promise<void> {
    const session = options.sessionKey().trim()
    const since = toEpochSeconds(options.since())
    const until = toEpochSeconds(options.until?.() ?? null)
    if (!session) {
      reset()
      return
    }
    if (since === null) {
      // 没有回合时间窗就无法把会话级台账裁到「这一回合」——不猜。
      entries.value = []
      state.value = 'unscoped'
      return
    }
    if (options.rpc.supportsMethod && !options.rpc.supportsMethod('sessions.fileChanges')) {
      entries.value = []
      state.value = 'degraded'
      return
    }
    state.value = 'loading'
    errorMessage.value = ''
    try {
      const [rawFileResponse, rawArtifactResponse] = await Promise.all([
        options.rpc.call('sessions.fileChanges', { session }),
        options.rpc.supportsMethod?.('artifacts.list') === false
          ? Promise.resolve({ artifacts: [] })
          : options.rpc.call('artifacts.list', {
            sessionKey: session,
            limit: 200,
          }),
      ])
      const fileResponse = rawFileResponse as Record<string, unknown> | null
      const artifactResponse = rawArtifactResponse as Record<string, unknown> | null
      if (fileResponse && fileResponse.ok === false) {
        state.value = 'error'
        errorMessage.value = String(fileResponse.error || '')
        entries.value = []
        return
      }
      if (artifactResponse && artifactResponse.ok === false) {
        state.value = 'error'
        errorMessage.value = String(artifactResponse.error || '')
        entries.value = []
        return
      }
      const artifacts = Array.isArray(artifactResponse?.artifacts)
        ? artifactResponse.artifacts as ArtifactPayload[]
        : []
      entries.value = buildTurnChangeSet({
        files: normalizeSessionFileChanges(rawFileResponse),
        artifacts,
        sinceSeconds: since,
        untilSeconds: until,
      })
      state.value = entries.value.length ? 'list' : 'empty'
    } catch (error) {
      state.value = 'error'
      errorMessage.value = error instanceof Error ? error.message : String(error)
      entries.value = []
    }
  }

  async function revertPath(path: string, kind: string, before: string): Promise<string | null> {
    try {
      const result = await options.rpc.call(
        'workspace.file_changes.revert',
        { path, kind, before },
      ) as { ok?: boolean, reverted?: boolean, error?: string } | null
      if (result?.ok === true || result?.reverted === true) return null
      return result?.error || ''
    } catch (error) {
      // 错误消息会返回给调用方展示；这里补日志，避免回退失败只出现在 UI 而无从追溯。
      console.warn('useTurnChangeSet: revertPath failed', error)
      return error instanceof Error ? error.message : String(error)
    }
  }

  /**
   * 回退变更；`paths` 为空表示本轮全部可回退条目。
   *
   * 产物条目没有 before 正文 → 计入 `skipped`，绝不假装删除/覆盖成功。
   */
  async function revert(paths?: string[]): Promise<ChangeSetRevertResult | null> {
    if (reverting.value) return null
    const since = toEpochSeconds(options.since())
    if (since === null) return null
    const selected = entries.value.filter(entry =>
      entry.revertable && (paths ? paths.includes(entry.path) : true))
    const skipped = entries.value.filter(entry =>
      !entry.revertable && (paths ? paths.includes(entry.path) : true)).length
    if (selected.length === 0) {
      return { reverted: 0, skipped, failures: [] }
    }

    reverting.value = true
    failures.value = []
    const failuresList: ChangeSetRevertFailure[] = []
    const revertedPaths: string[] = []
    try {
      let snapshots = new Map<string, { kind: string, before: string }>()
      let ledgerUnavailable = false
      try {
        const ledger = await options.rpc.call('workspace.file_changes.list', {
          limit: 200,
        }) as FileChangeListPayload | null
        const items = Array.isArray(ledger?.items) ? ledger.items : []
        snapshots = new Map(
          [...earliestSnapshots(items, since)].map(([path, item]) => [
            path,
            { kind: item.kind, before: item.before },
          ]),
        )
      } catch (error) {
        // 状态位已置 ledgerUnavailable；补日志便于区分「账本不存在」与「账本损坏」。
        console.warn('useTurnChangeSet: change ledger unavailable', error)
        ledgerUnavailable = true
      }

      for (const entry of selected) {
        if (entry.op === 'create') {
          const error = await revertPath(entry.path, 'create', '')
          if (error === null) revertedPaths.push(entry.path)
          else failuresList.push({ path: entry.path, code: 'revert_failed', error })
          continue
        }
        const snapshot = snapshots.get(entry.path)
        if (!snapshot) {
          failuresList.push({
            path: entry.path,
            code: ledgerUnavailable ? 'ledger_unavailable' : 'no_snapshot',
            error: '',
          })
          continue
        }
        const error = await revertPath(entry.path, snapshot.kind, snapshot.before)
        if (error === null) revertedPaths.push(entry.path)
        else failuresList.push({ path: entry.path, code: 'revert_failed', error })
      }

      entries.value = entries.value.filter(entry => !revertedPaths.includes(entry.path))
      failures.value = failuresList
      return { reverted: revertedPaths.length, skipped, failures: failuresList }
    } finally {
      reverting.value = false
    }
  }

  return {
    entries,
    state,
    errorMessage,
    reverting,
    failures,
    summary,
    canRevert,
    load,
    reset,
    revert,
  }
}
