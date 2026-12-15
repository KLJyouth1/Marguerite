import { describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'

import { resolveSendWorkspaceIds, useChatSend, type UseChatSendOptions } from './useChatSend'
import type { FoldLiveTurnMode } from './useChatTurnLog'
import type { Attachment, ChatMessage } from '@/types/chat'
import type { CollaborationMode } from '@/types/plans'
import type { BusySendMode } from '@/composables/chat/useChatPendingQueue'
import { addContextRef, clearContextRefs, sessionRefCards, upsertSessionRefCard } from '@/composables/chat/contextRefs'
import type { SessionRefEnvelope } from '@/api/sessionRefs'
import type { EffortLevel } from '@/types/effort'
import { isManualEffortOrigin } from './composerEffortState'

const pushToast = vi.hoisted(() => vi.fn())

vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast }),
}))

function makeOptions(overrides: Partial<UseChatSendOptions> = {}) {
  const rpc = {
    call: vi.fn().mockResolvedValue({ sessionKey: 'agent:main:webchat:test' }),
  }
  const stream: UseChatSendOptions['stream'] = {
    isStreaming: ref(false),
    streamBubble: ref(false),
    streamHasVisibleOutput: ref(false),
    startStreaming: vi.fn(),
    endStreaming: vi.fn(),
    checkpointForUserMessage: vi.fn(),
    appendDelta: vi.fn(),
    scheduleRender: vi.fn(),
    appendToolCall: vi.fn(),
    appendToolDelta: vi.fn(),
    appendToolResult: vi.fn(),
    appendArtifact: vi.fn(),
    reconcileFinalText: vi.fn(),
    resetStreamIdleTimer: vi.fn(),
    clearStreamIdleTimer: vi.fn(),
    setStreamActivity: vi.fn(),
    showThinkingIndicator: vi.fn(),
    hideThinkingIndicator: vi.fn(),
    appendFrame: vi.fn(),
    setThinkingContent: vi.fn(),
    useReducer: ref<FoldLiveTurnMode>(false),
  }
  const options: UseChatSendOptions = {
    rpc,
    inputText: ref('hello'),
    messages: ref<ChatMessage[]>([]),
    sessionKey: ref('agent:main:webchat:test'),
    pendingQueueOwnerContext: ref(null),
    busySendMode: ref<BusySendMode>('queue'),
    modelRoutingMode: ref<'off'>('off'),
    modelRoutingSettingsBusy: ref(false),
    elevatedMode: ref(''),
    runMode: ref('safe'),
    pendingAttachments: ref<Attachment[]>([]),
    pendingSessionIntent: ref('followup'),
    initialCollaborationMode: ref<CollaborationMode>('default'),
    pendingForkBeforeMessageId: ref(null),
    aborted: ref(false),
    activeStreamTaskId: ref(''),
    activeStreamSessionKey: ref(''),
    autoScroll: ref(false),
    stream,
    normalizeElevatedMode: mode => mode,
    adoptResponseSession: vi.fn(),
    scheduleHistorySync: vi.fn(),
    schedulePendingDrainAfterTerminal: vi.fn(),
    flushDeferredPendingDrain: vi.fn(),
    isCompactInFlightForCurrentSession: () => false,
    hasPendingAttachmentWork: () => false,
    enqueuePendingInput: vi.fn(() => true),
    popAllPendingIntoComposer: vi.fn(() => false),
    executeSlashCommand: vi.fn(async () => false),
    closeSlashMenu: vi.fn(),
    autoResizeTextarea: vi.fn(),
    scrollToBottom: vi.fn(),
    ...overrides,
  }
  return { api: useChatSend(options), options, rpc, stream }
}

function sentParams(rpc: { call: ReturnType<typeof vi.fn> }, index = 0) {
  return rpc.call.mock.calls[index]?.[1] as Record<string, unknown>
}

describe('resolveSendWorkspaceIds', () => {
  it('主根固定在首位，去重保序', () => {
    expect(resolveSendWorkspaceIds('ws-a', ['ws-b', 'ws-a', 'ws-c', '']))
      .toEqual(['ws-a', 'ws-b', 'ws-c'])
  })

  it('只有主根时返回空数组（调用方据此完全不发 workspaceIds）', () => {
    expect(resolveSendWorkspaceIds('ws-a', [])).toEqual([])
    expect(resolveSendWorkspaceIds('ws-a', ['ws-a'])).toEqual([])
  })

  it('没有主根时不臆造多根绑定', () => {
    expect(resolveSendWorkspaceIds(null, ['ws-b', 'ws-c'])).toEqual([])
  })
})

describe('useChatSend 多根 workspaceIds', () => {
  it('主根 + 附加根时上行 workspaceIds，主根在首位', async () => {
    const pendingWorkspaceIds = ref(['ws-extra-1', 'ws-extra-2'])
    const boundWorkspaceId = ref<string | null>('ws-primary')
    const { api, rpc } = makeOptions({ pendingWorkspaceIds, boundWorkspaceId })

    await api.onSend()

    const params = sentParams(rpc)
    expect(params.workspaceId).toBe('ws-primary')
    expect(params.workspaceIds).toEqual(['ws-primary', 'ws-extra-1', 'ws-extra-2'])
  })

  it('只有单根时不发 workspaceIds（后端继续走旧的 workspaceId 路径）', async () => {
    const pendingWorkspaceIds = ref<string[]>([])
    const boundWorkspaceId = ref<string | null>('ws-primary')
    const { api, rpc } = makeOptions({ pendingWorkspaceIds, boundWorkspaceId })

    await api.onSend()

    const params = sentParams(rpc)
    expect(params.workspaceId).toBe('ws-primary')
    expect(Object.prototype.hasOwnProperty.call(params, 'workspaceIds')).toBe(false)
  })

  it('幂等回放比较包含 workspaceIds：附件不变但附加项目变了就是新请求', async () => {
    const pendingWorkspaceIds = ref(['ws-extra-1'])
    const boundWorkspaceId = ref<string | null>('ws-primary')
    const rpc = {
      call: vi.fn().mockRejectedValue(
        Object.assign(new Error('database busy'), { accepted: false }),
      ),
    }
    const { api } = makeOptions({ rpc, pendingWorkspaceIds, boundWorkspaceId })

    await api.onSend()
    const firstParams = sentParams(rpc)
    expect(firstParams.workspaceIds).toEqual(['ws-primary', 'ws-extra-1'])

    // 草稿与附件都没变 → 必须原样重放同一次请求（同 clientRequestId + 同参数）。
    await api.onSend()
    expect(sentParams(rpc, 1)).toEqual(firstParams)

    // 只改附加项目 → 旧指纹必须失效，否则「换了项目却复用旧请求」。
    pendingWorkspaceIds.value = ['ws-extra-2']
    await api.onSend()
    const thirdParams = sentParams(rpc, 2)
    expect(thirdParams.clientRequestId).not.toBe(firstParams.clientRequestId)
    expect(thirdParams.workspaceIds).toEqual(['ws-primary', 'ws-extra-2'])
  })
})

describe('useChatSend reasoning effort wiring', () => {
  // 滑块松手 emit 的档位就是 `reasoningEffort`；这里钉死它确实进了 chat.send 参数，
  // 而不是只停在组件本地状态里（「滑杆是玩具」的前端半段回归守卫）。
  it('拖动思考档后 chat.send 必须带 effort 与手动/自动标记', async () => {
    const reasoningEffort = ref<EffortLevel>('deep')
    const { api, rpc } = makeOptions({
      reasoningEffort,
      effortAutoUpgrade: ref(true),
      effortManual: ref(true),
    })

    await api.onSend()

    const params = sentParams(rpc)
    expect(params.effort).toBe('deep')
    expect(params.effortManual).toBe(true)
    expect(params.effortAutoUpgrade).toBe(true)
    expect(params.thinking).toBe(true)
  })

  it('零档支持时不得把 effort 变成 undefined（未提供就不上行该字段）', async () => {
    const { api, rpc } = makeOptions()

    await api.onSend()

    const params = sentParams(rpc)
    expect(Object.prototype.hasOwnProperty.call(params, 'effort')).toBe(false)
  })

  // 旧键迁移后的来源是 legacy，不是用户手动：chat.send 必须带 effortManual=false，
  // Long/Code 才可能继续自动升 deep（后端 effort_override_for 才会返回 None）。
  it('旧数据迁移（legacy）后 chat.send 的 effortManual 必须为 false', async () => {
    const { api, rpc } = makeOptions({
      reasoningEffort: ref<EffortLevel>('normal'),
      effortManual: ref(isManualEffortOrigin('legacy')),
      effortAutoUpgrade: ref(true),
    })

    await api.onSend()

    const params = sentParams(rpc)
    expect(params.effort).toBe('normal')
    expect(params.effortManual).toBe(false)
    expect(params.effortAutoUpgrade).toBe(true)
  })

  // 用户显式选档：manual=true，自动升档不得覆盖手动值（后端据此固定当前档位）。
  it('用户显式选档（user）后 chat.send 的 effortManual 必须为 true', async () => {
    const { api, rpc } = makeOptions({
      reasoningEffort: ref<EffortLevel>('max'),
      effortManual: ref(isManualEffortOrigin('user')),
      effortAutoUpgrade: ref(true),
    })

    await api.onSend()

    const params = sentParams(rpc)
    expect(params.effort).toBe('max')
    expect(params.effortManual).toBe(true)
  })
})

describe('useChatSend sessionRefs wire contract', () => {
  const SESSION = 'agent:main:webchat:test'
  const HASH = 'b'.repeat(64)

  function seedCard() {
    const envelope: SessionRefEnvelope = {
      ok: true,
      package: {
        schema: 'SessionRefPackage/v1', schemaVersion: 1,
        packageId: 'pkg-send', revision: 7, variant: 'redacted',
        rawSha256: 'a'.repeat(64), packageSha256: HASH,
        source: { product: 'trae' }, session: { title: 'Send contract' },
        selection: { includeToolEvents: false, omittedRanges: [] },
        messages: [], artifacts: [], redaction: { status: 'applied', findings: [] },
        permission: {
          owner: 'local-owner', scopes: ['context:use'], readOnly: true,
          sessionKey: SESSION, workspaceId: 'ws-primary',
          expiresAt: '2026-12-31T00:00:00Z', grantId: 'grant-context',
          redacted: { scopes: ['redacted:read'], expiresAt: '2026-12-31T00:00:00Z' },
        },
      },
      packageId: 'pkg-send', revision: 7, variant: 'redacted',
      rawSha256: 'a'.repeat(64), packageSha256: HASH,
      grantId: 'grant-context',
      permission: {
        owner: 'local-owner', scopes: ['context:use'], readOnly: true,
        sessionKey: SESSION, workspaceId: 'ws-primary',
        expiresAt: '2026-12-31T00:00:00Z', grantId: 'grant-context',
        redacted: { scopes: ['redacted:read'], expiresAt: '2026-12-31T00:00:00Z' },
      },
      findingCount: 0, secretFindingCount: 0,
      selectedMessageCount: 0, selectedArtifactCount: 0,
    }
    upsertSessionRefCard(envelope, { sessionKey: SESSION, workspaceId: 'ws-primary' })
  }

  it('renders first, then sends exact sessionRefs instead of ordinary contextRefs', async () => {
    clearContextRefs()
    seedCard()
    const { api, rpc } = makeOptions({ boundWorkspaceId: ref('ws-primary') })
    rpc.call.mockImplementation(async (method: string) => {
      if (method === 'session_refs.render') {
        return {
          ok: true, packageId: 'pkg-send', revision: 7, packageSha256: HASH,
          grantId: 'grant-context', rendered: 'untrusted', chars: 9,
          selectedMessageCount: 0, omittedRanges: [], truncated: false,
        }
      }
      return { sessionKey: SESSION, task_id: 'turn-1' }
    })
    try {
      await api.onSend()
      expect(rpc.call.mock.calls[0]?.[0]).toBe('session_refs.render')
      expect(rpc.call.mock.calls[0]?.[1]).toMatchObject({
        packageId: 'pkg-send', variant: 'redacted', expectedRevision: 7,
        expectedPackageSha256: HASH, grantId: 'grant-context', workspaceId: 'ws-primary',
      })
      expect(rpc.call.mock.calls[1]?.[0]).toBe('chat.send')
      const params = sentParams(rpc, 1)
      expect(params.sessionRefs).toEqual([{
        packageId: 'pkg-send', variant: 'redacted', revision: 7,
        packageSha256: HASH, grantId: 'grant-context',
      }])
      expect(params).not.toHaveProperty('contextRefs')
      expect(sessionRefCards()).toHaveLength(0)
    } finally {
      clearContextRefs()
    }
  })

  it('does not call chat.send when server render rejects a tampered package', async () => {
    clearContextRefs()
    seedCard()
    const { api, rpc } = makeOptions({ boundWorkspaceId: ref('ws-primary') })
    rpc.call.mockRejectedValue(Object.assign(new Error('hash mismatch'), {
      code: 'SESSION_REF_HASH_MISMATCH',
    }))
    try {
      await api.onSend()
      expect(rpc.call).toHaveBeenCalledTimes(1)
      expect(rpc.call.mock.calls[0]?.[0]).toBe('session_refs.render')
      expect(pushToast).toHaveBeenCalled()
    } finally {
      clearContextRefs()
    }
  })
})

describe('useChatSend capability references', () => {
  it('splits capability entities from context material into chat.send.capabilityRefs', async () => {
    clearContextRefs()
    addContextRef({ kind: 'skill', id: 'pdf-processing', label: 'pdf-processing' })
    addContextRef({ kind: 'mcp', id: 'filesystem', label: 'filesystem' })
    addContextRef({ kind: 'plugin', id: 'office', label: 'office' })
    addContextRef({ kind: 'artifact', id: 'artifact:1', label: 'report.md', path: 'D:/out/report.md' })
    const { api, rpc } = makeOptions()

    try {
      await api.onSend()

      const params = sentParams(rpc)
      expect(params.capabilityRefs).toEqual([
        expect.objectContaining({ kind: 'skill', id: 'pdf-processing' }),
        expect.objectContaining({ kind: 'mcp', id: 'filesystem' }),
        expect.objectContaining({ kind: 'plugin', id: 'office' }),
      ])
      expect(params.contextRefs).toEqual([
        expect.objectContaining({ kind: 'artifact', id: 'artifact:1' }),
      ])
    } finally {
      clearContextRefs()
    }
  })
})
