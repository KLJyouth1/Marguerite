import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  clearContextRefs,
  exposedUnresolvedSecretCount,
  firstSessionRefBlock,
  consumeSessionRefs,
  patchSessionRefCard,
  removeSessionRefCard,
  sessionRefCards,
  sessionRefBlockReason,
  snapshotMaterialRefs,
  snapshotSessionRefs,
  upsertSessionRefCard,
  validateSessionRefsForSend,
  type SessionRefCardState,
} from './contextRefs'
import type { SessionRefEnvelope, SessionRefPackage } from '@/api/sessionRefs'

const rpc = vi.hoisted(() => ({ render: vi.fn() }))
vi.mock('@/api/sessionRefs', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/api/sessionRefs')>()
  return { ...actual, renderSessionRef: rpc.render }
})

const SESSION = 'agent:main:webchat:target'
const WORKSPACE = 'ws-current'
const NOW = Date.parse('2026-12-05T12:00:00Z')

afterEach(() => {
  vi.useRealTimers()
})

function pkg(): SessionRefPackage {
  return {
    schema: 'SessionRefPackage/v1', schemaVersion: 1,
    packageId: 'pkg-a', revision: 3, variant: 'raw',
    rawSha256: 'a'.repeat(64), packageSha256: 'b'.repeat(64),
    source: { product: 'codex' }, session: {
      externalId: 'ext-1', title: 'Release review',
      startedAt: '2026-12-04T09:00:00Z', endedAt: '2026-12-04T10:00:00Z',
    },
    selection: { includeToolEvents: false, omittedRanges: [] },
    messages: [
      { id: 'm1', role: 'user', text: 'secret one' },
      { id: 'm2', role: 'assistant', text: 'safe conclusion' },
      { id: 'm3', role: 'tool', text: 'tool output' },
    ],
    artifacts: [{ id: 'art1', name: 'report.md', sizeBytes: 12 }],
    redaction: {
      status: 'none', findings: [
        { id: 'f1', category: 'secret', messageId: 'm1', field: 'text' },
        { id: 'f2', category: 'secret', messageId: 'm3', field: 'toolEvents' },
        { id: 'f3', category: 'prompt_injection', messageId: 'm2', field: 'text' },
      ],
    },
    permission: {
      owner: 'local-owner', subjects: [], scopes: ['context:use'], readOnly: true,
      sessionKey: SESSION, workspaceId: WORKSPACE,
      expiresAt: '2026-12-06T12:00:00Z', grantId: 'grant-context',
      raw: { scopes: ['raw:read'], expiresAt: '2026-12-06T12:00:00Z', grantId: 'grant-raw' },
      redacted: { scopes: ['redacted:read'], expiresAt: '2026-12-06T12:00:00Z', grantId: 'grant-redacted' },
    },
  }
}

function envelope(overrides: Partial<SessionRefEnvelope> = {}): SessionRefEnvelope {
  const p = pkg()
  return {
    ok: true, package: p, packageId: p.packageId, revision: p.revision,
    variant: p.variant, rawSha256: p.rawSha256, packageSha256: p.packageSha256,
    grantId: p.permission!.grantId!, permission: p.permission!,
    findingCount: 3, secretFindingCount: 2,
    selectedMessageCount: 3, selectedArtifactCount: 1,
    ...overrides,
  }
}

function addCard(id = 'pkg-a', overrides: Partial<SessionRefEnvelope> = {}) {
  const value = { ...envelope(), ...overrides }
  value.packageId = id
  value.package.packageId = id
  upsertSessionRefCard(value, { sessionKey: SESSION, workspaceId: WORKSPACE })
}

function ref(id = 'pkg-a'): SessionRefCardState {
  const state = sessionRefCards().find(item => item.id === id)?.sessionRef
  if (!state) throw new Error('missing card')
  return state
}

beforeEach(() => {
  // 授权夹具使用绝对时间；不冻结系统时钟会让整套用例在到期日后一起变红。
  vi.useFakeTimers({ now: new Date(NOW) })
  clearContextRefs()
  rpc.render.mockReset()
  rpc.render.mockImplementation(async params => ({
    ok: true, packageId: params.packageId, revision: params.expectedRevision,
    packageSha256: params.expectedPackageSha256, grantId: params.grantId,
    rendered: `<untrusted>${params.packageId}</untrusted>`, chars: 42,
    selectedMessageCount: 2,
    omittedRanges: [{ fromMessageId: 'm1', toMessageId: 'm1', reason: 'budget' }],
    truncated: true,
  }))
})

describe('session_ref card state', () => {
  it('keeps session refs out of ordinary contextRefs and freezes exact send fields', () => {
    addCard()
    expect(snapshotMaterialRefs()).toEqual([])
    expect(snapshotSessionRefs(SESSION)).toEqual([{
      packageId: 'pkg-a', variant: 'raw', revision: 3,
      packageSha256: 'b'.repeat(64), grantId: 'grant-context',
    }])
    expect(firstSessionRefBlock(SESSION, WORKSPACE)).toEqual({ code: 'unresolved-secret', label: 'Release review' })
    expect(exposedUnresolvedSecretCount(ref())).toBe(1)
  })

  it('does not count excluded or unselected secret messages and tool events', () => {
    addCard()
    patchSessionRefCard('pkg-a', {
      packageId: 'pkg-a',
      selection: {
        ...ref().selection,
        selectedMessageIds: ['m2'],
        excludedMessageIds: [],
        includeToolEvents: false,
      },
    })
    expect(exposedUnresolvedSecretCount(ref())).toBe(0)
    expect(firstSessionRefBlock(SESSION, WORKSPACE)).toBeNull()
    patchSessionRefCard('pkg-a', {
      packageId: 'pkg-a',
      selection: { ...ref().selection, selectedMessageIds: ['m2', 'm3'], includeToolEvents: true },
    })
    expect(exposedUnresolvedSecretCount(ref())).toBe(1)
  })

  it('blocks expiry, missing scope/grant, session and workspace mismatch', () => {
    addCard()
    patchSessionRefCard('pkg-a', { packageId: 'pkg-a', findings: [] })
    expect(firstSessionRefBlock(SESSION, WORKSPACE)).toBeNull()
    patchSessionRefCard('pkg-a', { packageId: 'pkg-a', contextExpiresAt: '2020-01-01T00:00:00Z' })
    expect(firstSessionRefBlock(SESSION, WORKSPACE)?.code).toBe('grant-expired')
    patchSessionRefCard('pkg-a', { packageId: 'pkg-a', contextExpiresAt: '2026-12-06T12:00:00Z', contextScopes: [] })
    expect(firstSessionRefBlock(SESSION, WORKSPACE)?.code).toBe('missing-context-scope')
    patchSessionRefCard('pkg-a', { packageId: 'pkg-a', contextScopes: ['context:use'], grantId: '' })
    expect(firstSessionRefBlock(SESSION, WORKSPACE)?.code).toBe('missing-grant')
    patchSessionRefCard('pkg-a', { packageId: 'pkg-a', grantId: 'g', contextWorkspaceId: 'ws-other' })
    expect(firstSessionRefBlock(SESSION, WORKSPACE)?.code).toBe('workspace-mismatch')
    patchSessionRefCard('pkg-a', { packageId: 'pkg-a', contextWorkspaceId: WORKSPACE })
    // 非当前会话卡片不参与本轮发送，因此不应阻塞其他会话；直接检查单卡仍能识别错绑。
    expect(firstSessionRefBlock('other-session', WORKSPACE)).toBeNull()
    expect(sessionRefBlockReason(sessionRefCards()[0]!, {
      sessionKey: 'other-session', workspaceId: WORKSPACE,
    })).toBe('session-mismatch')
  })

  it('supports multiple cards and independent removal', () => {
    addCard('pkg-a')
    addCard('pkg-b')
    expect(sessionRefCards()).toHaveLength(2)
    expect(snapshotSessionRefs(SESSION).map(item => item.packageId)).toEqual(['pkg-a', 'pkg-b'])
    removeSessionRefCard('pkg-a')
    expect(sessionRefCards().map(item => item.id)).toEqual(['pkg-b'])
  })

  it('consumes only sent package ids in the request session', () => {
    addCard('pkg-a')
    addCard('pkg-b')
    consumeSessionRefs(SESSION, [{
      packageId: 'pkg-a', variant: 'raw', revision: 3,
      packageSha256: 'b'.repeat(64), grantId: 'grant-context',
    }])
    expect(sessionRefCards().map(item => item.id)).toEqual(['pkg-b'])
  })

  it('blocks unavailable restored cards instead of silently dropping them', () => {
    addCard()
    const item = sessionRefCards()[0]!
    item.unavailable = true
    expect(firstSessionRefBlock(SESSION, WORKSPACE)?.code).toBe('reference-unavailable')
  })

  it('uses raw expected revision/hash for mutations but variant hash for send', () => {
    addCard()
    patchSessionRefCard('pkg-a', {
      packageId: 'pkg-a', variant: 'redacted', revision: 4,
      packageSha256: 'redacted-hash', rawRevision: 4, rawPackageSha256: 'raw-hash',
      grantId: 'grant-context-2',
    })
    expect(snapshotSessionRefs(SESSION)[0]).toMatchObject({
      variant: 'redacted', revision: 4, packageSha256: 'redacted-hash',
    })
    expect(ref().rawPackageSha256).toBe('raw-hash')
  })
})

describe('validateSessionRefsForSend', () => {
  it('renders every card in stable order and stores actual omitted ranges', async () => {
    addCard('pkg-a')
    addCard('pkg-b')
    patchSessionRefCard('pkg-a', { packageId: 'pkg-a', findings: [] })
    patchSessionRefCard('pkg-b', { packageId: 'pkg-b', findings: [] })
    const results = await validateSessionRefsForSend({
      sessionKey: SESSION, workspaceId: WORKSPACE,
      t: key => key,
    })
    expect(results.map(result => result.packageId)).toEqual(['pkg-a', 'pkg-b'])
    expect(rpc.render.mock.calls.map(call => call[0].packageId)).toEqual(['pkg-a', 'pkg-b'])
    expect(results[0]?.omittedRanges[0]).toMatchObject({ fromMessageId: 'm1', reason: 'budget' })
  })

  it('fails closed on tampered hash / stale grant and preserves the card', async () => {
    addCard()
    patchSessionRefCard('pkg-a', { packageId: 'pkg-a', findings: [] })
    rpc.render.mockRejectedValueOnce(Object.assign(new Error('hash mismatch'), {
      code: 'SESSION_REF_HASH_MISMATCH',
    }))
    await expect(validateSessionRefsForSend({
      sessionKey: SESSION, workspaceId: WORKSPACE, t: key => key,
    })).rejects.toMatchObject({ code: 'SESSION_REF_HASH_MISMATCH' })
    expect(sessionRefCards()).toHaveLength(1)
    expect(ref().errorCode).toBe('SESSION_REF_HASH_MISMATCH')
  })

  it('does not call render when local safety precondition blocks secrets', async () => {
    addCard()
    await expect(validateSessionRefsForSend({
      sessionKey: SESSION, workspaceId: WORKSPACE, t: key => key,
    })).rejects.toThrow('chat.sessionRefs.blockSecret')
    expect(rpc.render).not.toHaveBeenCalled()
  })
})
