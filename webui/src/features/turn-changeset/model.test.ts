import { describe, expect, it } from 'vitest'
import { buildTurnChangeSet, isConfigPath, summarizeChangeSet } from './model'
import type { SessionFileChange } from '@/utils/chat/toolPayload'
import type { ArtifactPayload } from '@/types/rpc'

function file(overrides: Partial<SessionFileChange> = {}): SessionFileChange {
  return {
    path: 'src/a.ts',
    kind: 'modify',
    tool: 'edit_file',
    added: 3,
    removed: 1,
    diff: '',
    truncated: false,
    ts: 1001,
    ...overrides,
  }
}

describe('turn change set model', () => {
  it('unscoped turn produces no entries (never guesses from conversation text)', () => {
    const entries = buildTurnChangeSet({
      files: [file()],
      artifacts: [{ path: 'out/report.pdf', ts: 1002, size: 100 }],
      sinceSeconds: null,
    })
    expect(entries).toEqual([])
  })

  it('every entry carries a real ledger source', () => {
    const entries = buildTurnChangeSet({
      files: [file()],
      artifacts: [{ path: 'out/report.pdf', ts: 1002, size: 4096, sha256: 'abcdef0123456789' }],
      sinceSeconds: 1000,
      untilSeconds: 1010,
    })
    expect(entries).toHaveLength(2)
    for (const entry of entries) {
      expect(['sessions.fileChanges', 'artifacts.list']).toContain(entry.evidence.source)
    }
    const artifact = entries.find(entry => entry.kind === 'artifact')
    expect(artifact?.evidence.source).toBe('artifacts.list')
    expect(artifact?.evidence.version).toBe('abcdef0123')
    expect(artifact?.revertable).toBe(false)
    expect(artifact?.size).toBe(4096)
  })

  it('file ledger wins over artifact ledger for the same path', () => {
    const entries = buildTurnChangeSet({
      files: [file({ path: 'out/report.pdf', tool: 'write_file', kind: 'create' })],
      artifacts: [{ path: 'out/report.pdf', ts: 1002, size: 4096 }],
      sinceSeconds: 1000,
    })
    expect(entries).toHaveLength(1)
    expect(entries[0].kind).toBe('file')
    expect(entries[0].evidence.source).toBe('sessions.fileChanges')
    expect(entries[0].revertable).toBe(true)
  })

  it('drops entries without a timestamp instead of attributing them by guess', () => {
    const entries = buildTurnChangeSet({
      files: [file({ ts: null })],
      artifacts: [{ path: 'out/x.bin' }],
      sinceSeconds: 1000,
    })
    expect(entries).toEqual([])
  })

  it('classifies config files from real path evidence', () => {
    for (const path of ['config.yaml', '.env', 'settings/app.json', 'configs/app.toml']) {
      expect(isConfigPath(path)).toBe(true)
    }
    expect(isConfigPath('src/config.ts')).toBe(false)
    const entries = buildTurnChangeSet({
      files: [file({ path: 'config.yaml' })],
      sinceSeconds: 1000,
    })
    expect(entries[0].kind).toBe('config')
    expect(entries[0].evidence.source).toBe('sessions.fileChanges')
  })

  it('maps artifact kinds to move/copy operations without inventing revertability', () => {
    const entries = buildTurnChangeSet({
      artifacts: [
        { path: 'out/new.docx', ts: 1001, kind: 'moved' },
        { path: 'out/copy.docx', ts: 1002, kind: 'copied' },
      ],
      sinceSeconds: 1000,
    })
    expect(entries.find(entry => entry.path === 'out/new.docx')?.op).toBe('move')
    expect(entries.find(entry => entry.path === 'out/copy.docx')?.op).toBe('copy')
    for (const entry of entries) expect(entry.revertable).toBe(false)
  })

  it('merges repeated edits to the same path: earliest op + summed line stats', () => {
    const entries = buildTurnChangeSet({
      files: [
        // 台账顺序：最新在前
        { ...file({ path: 'src/app.ts', ts: 1005, added: 2, removed: 1, tool: 'edit_file' }) },
        { ...file({ path: 'src/app.ts', ts: 1002, added: 5, removed: 0, tool: 'edit_file' }) },
      ],
      sinceSeconds: 1000,
    })
    expect(entries).toHaveLength(1)
    const [entry] = entries
    expect(entry.op).toBe('modify')
    expect(entry.evidence.ts).toBe(1002)
    expect(entry.added).toBe(7)
    expect(entry.removed).toBe(1)
  })

  it('summarizes files, artifacts and config without double counting', () => {
    const entries = buildTurnChangeSet({
      files: [file({ path: 'src/a.ts' }), file({ path: 'config.yaml' })],
      artifacts: [{ path: 'out/report.pdf', ts: 1002, size: 1024 }],
      sinceSeconds: 1000,
    })
    expect(summarizeChangeSet(entries)).toEqual({
      files: 1,
      artifacts: 1,
      config: 1,
      added: 6,
      removed: 2,
    })
  })

  it('empty inputs stay empty — no placeholder row', () => {
    expect(buildTurnChangeSet({ files: [], artifacts: [], sinceSeconds: 1000 })).toEqual([])
  })
})

describe('artifact shape tolerance', () => {
  it('accepts legacy name/filename fields but still requires a path', () => {
    const artifacts: ArtifactPayload[] = [
      { name: 'legacy.pdf', ts: 1002, size: '2048' },
      { filename: 'alias.pdf', ts: 1003 },
      { noName: true } as ArtifactPayload,
    ]
    const entries = buildTurnChangeSet({ artifacts, sinceSeconds: 1000 })
    expect(entries.map(entry => entry.path)).toEqual(['alias.pdf', 'legacy.pdf'])
  })
})
