import { describe, expect, it, vi } from 'vitest'
import { fetchReferenceCandidates, validateReferencesWithRpc, type ReferenceRpc } from './referenceCatalog'
import type { ContextRefItem } from './contextRefs'

function rpcFixture() {
  const call = vi.fn(async (method: string) => {
    switch (method) {
      case 'skills.list':
        return { skills: [{ name: 'pdf-processing', description: 'Process PDF documents' }] }
      case 'mcp.servers.list':
        return { ok: true, servers: [{ name: 'filesystem', command: 'mcp-fs', args: [], env: [], enabled: true }] }
      case 'plugins.coverage':
        return { plugins: [{ id: 'office', description: 'Office documents', skills: ['xlsx'], effectiveEnabled: true }] }
      case 'artifacts.list':
        return { artifacts: [{ id: 'artifact:1', name: 'report.md', path: 'D:/out/report.md', present: true }] }
      case 'skills.get':
        return { error: '技能 deleted-skill 不存在' }
      case 'artifacts.get':
        return { error: '产物不存在' }
      case 'context.references':
        return { ok: true, groups: [] }
      case 'sessions.preview':
        return { previews: [{ key: 'session-1', title: 'Existing chat' }] }
      default:
        return {}
    }
  })
  return {
    call,
    isConnected: true,
    waitForConnection: vi.fn().mockResolvedValue(undefined),
  } as unknown as ReferenceRpc
}

describe('referenceCatalog', () => {
  it('maps real skill, MCP, plugin and artifact catalogs into selectable entities', async () => {
    const { candidates, errors } = await fetchReferenceCandidates(rpcFixture(), 'all', {
      attachments: [{
        kind: 'staged',
        local_id: 7,
        name: 'input.pdf',
        mime: 'application/pdf',
        file_uuid: 'file-7',
      }],
    })

    expect(errors).toEqual([])
    expect(candidates).toEqual(expect.arrayContaining([
      expect.objectContaining({ kind: 'skill', id: 'pdf-processing' }),
      expect.objectContaining({ kind: 'mcp', id: 'filesystem' }),
      expect.objectContaining({ kind: 'plugin', id: 'office' }),
      expect.objectContaining({ kind: 'artifact', id: 'artifact:1' }),
      expect.objectContaining({ kind: 'attachment', id: '7', attachmentId: 7 }),
    ]))
  })

  it('validates a restored history session by its stable session key', async () => {
    const restored = await validateReferencesWithRpc(rpcFixture(), [
      { kind: 'session', id: 'session-1', label: 'Existing chat' },
    ])

    expect(restored).toEqual([
      expect.objectContaining({ id: 'session-1', unavailable: false }),
    ])
  })

  it('keeps deleted restored entities visible with an explicit unavailable reason', async () => {
    const refs: ContextRefItem[] = [
      { kind: 'skill', id: 'deleted-skill', label: 'deleted-skill' },
      { kind: 'artifact', id: 'artifact:deleted', label: 'deleted.md' },
      { kind: 'file', id: 'deleted.ts', label: 'deleted.ts' },
    ]

    const restored = await validateReferencesWithRpc(rpcFixture(), refs)

    expect(restored).toHaveLength(3)
    expect(restored.every(ref => ref.unavailable === true)).toBe(true)
    expect(restored.map(ref => ref.unavailableReason)).toEqual([
      '技能 deleted-skill 不存在',
      '产物不存在',
      '引用对象不存在或已移除',
    ])
  })
})
