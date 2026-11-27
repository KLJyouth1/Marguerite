import { describe, expect, it, vi } from 'vitest'
import {
  fetchReferenceCandidates,
  unavailableReferenceReasonKey,
  validateReferencesWithRpc,
  type ReferenceRpc,
} from './referenceCatalog'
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
    // 后端只回 reason 的用例没有可映射的原因码，只能给通用人话；
    // 本地判定出来的失效必须带稳定原因码，供界面映射成人话而不是直接拼 reason。
    expect(restored.map(ref => ref.unavailableCode)).toEqual([
      undefined,
      undefined,
      'reference_missing',
    ])
  })

  it('tags every locally detected missing kind with a stable reason code', async () => {
    const rpc = {
      call: vi.fn(async (method: string) => {
        if (method === 'artifacts.get') return { present: false }
        if (method === 'mcp.servers.list') return { servers: [] }
        if (method === 'plugins.coverage') return { plugins: [] }
        if (method === 'sessions.preview') return { previews: [] }
        if (method === 'context.references') return { groups: [] }
        return {}
      }),
      isConnected: true,
      waitForConnection: vi.fn().mockResolvedValue(undefined),
    } as unknown as ReferenceRpc

    const restored = await validateReferencesWithRpc(rpc, [
      { kind: 'artifact', id: 'artifact:gone', label: 'gone.md' },
      { kind: 'mcp', id: 'gone-mcp', label: 'gone-mcp' },
      { kind: 'plugin', id: 'gone-plugin', label: 'gone-plugin' },
      { kind: 'session', id: 'gone-session', label: 'gone-session' },
      { kind: 'file', id: 'gone.ts', label: 'gone.ts' },
    ])

    expect(restored.map(ref => ref.unavailableCode)).toEqual([
      'artifact_missing',
      'mcp_missing',
      'plugin_missing',
      'session_missing',
      'reference_missing',
    ])
  })

  it('maps known unavailable codes to human copy and unknown ones to the generic line', () => {
    expect(unavailableReferenceReasonKey('artifact_missing'))
      .toBe('chat.references.unavailableCodes.artifactMissing')
    expect(unavailableReferenceReasonKey('reference_missing'))
      .toBe('chat.references.unavailableCodes.referenceMissing')
    expect(unavailableReferenceReasonKey(undefined)).toBeNull()
    expect(unavailableReferenceReasonKey('E_SKILL_GONE')).toBeNull()
  })
})
