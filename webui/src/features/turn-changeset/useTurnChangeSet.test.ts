import { describe, expect, it, vi } from 'vitest'
import { useTurnChangeSet } from './useTurnChangeSet'

function rpcStub(overrides: Record<string, unknown> = {}) {
  const calls: Array<{ method: string, params?: Record<string, unknown> }> = []
  const call = vi.fn(async (method: string, params?: Record<string, unknown>) => {
    calls.push({ method, params })
    if (method === 'sessions.fileChanges') {
      return {
        ok: true,
        changes: [
          { path: 'src/a.ts', kind: 'modify', tool: 'edit_file', added: 2, removed: 1, ts: 1001 },
          { path: 'old.txt', kind: 'modify', tool: 'edit_file', added: 5, removed: 0, ts: 900 },
        ],
      }
    }
    if (method === 'artifacts.list') {
      return { artifacts: [{ path: 'out/report.pdf', ts: 1002, size: 4096, sha256: 'abc1234567' }] }
    }
    if (method === 'workspace.file_changes.list') {
      return {
        items: [
          { path: 'src/a.ts', kind: 'modify', before: 'old', after: 'new', ts: 1001 },
        ],
      }
    }
    if (method === 'workspace.file_changes.revert') {
      return { ok: true, reverted: true }
    }
    return overrides[method] ?? {}
  })
  return {
    rpc: {
      call,
      supportsMethod: (method: string) => (
        method === 'sessions.fileChanges'
        || method === 'artifacts.list'
        || method === 'workspace.file_changes.list'
        || method === 'workspace.file_changes.revert'
      ),
    },
    calls,
  }
}

describe('useTurnChangeSet', () => {
  it('builds entries only from the real file and artifact ledgers', async () => {
    const { rpc, calls } = rpcStub()
    const store = useTurnChangeSet({
      rpc,
      sessionKey: () => 's1',
      since: () => 1000,
      until: () => 1005,
    })
    await store.load()

    expect(calls.map(call => call.method)).toEqual(['sessions.fileChanges', 'artifacts.list'])
    expect(store.entries.value.map(entry => entry.path)).toEqual(['out/report.pdf', 'src/a.ts'])
    expect(store.entries.value.every(entry => entry.evidence.source !== undefined)).toBe(true)
    expect(store.entries.value.some(entry => entry.path === 'old.txt')).toBe(false)
    expect(store.state.value).toBe('list')
  })

  it('revert only touches revertable file entries and reports artifact skips', async () => {
    const { rpc, calls } = rpcStub()
    const store = useTurnChangeSet({
      rpc,
      sessionKey: () => 's1',
      since: () => 1000,
      until: () => 1005,
    })
    await store.load()
    const result = await store.revert()

    expect(result?.reverted).toBe(1)
    expect(result?.skipped).toBe(1)
    expect(calls.some(call => call.method === 'workspace.file_changes.revert')).toBe(true)
    expect(store.entries.value.map(entry => entry.path)).toEqual(['out/report.pdf'])
  })

  it('shows empty state when both ledgers are empty (no fabricated rows)', async () => {
    const rpc = {
      supportsMethod: () => true,
      call: vi.fn(async (method: string) => (
        method === 'artifacts.list' ? { artifacts: [] } : { ok: true, changes: [] }
      )),
    }
    const store = useTurnChangeSet({ rpc, sessionKey: () => 's1', since: () => 1000 })
    await store.load()
    expect(store.state.value).toBe('empty')
    expect(store.entries.value).toEqual([])
  })

  it('surfaces an artifact ledger failure instead of showing a partial success', async () => {
    const rpc = {
      supportsMethod: () => true,
      call: vi.fn(async (method: string) => (
        method === 'artifacts.list'
          ? { ok: false, error: 'artifact ledger unavailable' }
          : { ok: true, changes: [{ path: 'src/a.ts', kind: 'modify', ts: 1001 }] }
      )),
    }
    const store = useTurnChangeSet({ rpc, sessionKey: () => 's1', since: () => 1000 })
    await store.load()

    expect(store.state.value).toBe('error')
    expect(store.errorMessage.value).toBe('artifact ledger unavailable')
    expect(store.entries.value).toEqual([])
  })

  it('refuses to attribute changes without a turn window', async () => {
    const rpc = { supportsMethod: () => true, call: vi.fn() }
    const store = useTurnChangeSet({ rpc, sessionKey: () => 's1', since: () => null })
    await store.load()
    expect(store.state.value).toBe('unscoped')
    expect(store.entries.value).toEqual([])
    expect(rpc.call).not.toHaveBeenCalled()
  })
})
