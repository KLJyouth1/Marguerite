// @vitest-environment happy-dom
//
// 回归：拖拽/选择附件 → chat.send → 后端读内容的**整条链**。
//
// 为什么需要这条测试：前端把附件交给 `addAttachments`、后端
// `core/src/gateway/attachments.rs::parse` 读 `attachments` 里的 `name` / `mime`
// （回退 `type`）/ `data` / `file_uuid`。任何一侧改名都会让「模型真的读到文件」
// 静默退化成「只看到一句文本」——历史缺陷正是 Rust 侧整段没读这两个字段。
// 单测不连真实网关：`rpc.call` 与 `fetch` 都是 mock，断言的是发出去的 payload 形状。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'

import { useChatAttachments } from './useChatAttachments'
import { useChatSend, type UseChatSendOptions } from './useChatSend'
import type { Attachment, ChatMessage } from '@/types/chat'
import type { CollaborationMode } from '@/types/plans'
import type { BusySendMode } from '@/composables/chat/useChatPendingQueue'
import type { FoldLiveTurnMode } from './useChatTurnLog'

const pushToast = vi.hoisted(() => vi.fn())

vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast }),
}))

const INLINE_BODY = 'attachment-chain-marker: MARGUERITE-SEEN-42'

function makeSendOptions(overrides: Partial<UseChatSendOptions> = {}) {
  const rpc = {
    call: vi.fn().mockResolvedValue({ sessionKey: 'agent:main:webchat:attachment-chain' }),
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
    inputText: ref('read these files'),
    messages: ref<ChatMessage[]>([]),
    sessionKey: ref('agent:main:webchat:attachment-chain'),
    pendingQueueOwnerContext: ref(null),
    busySendMode: ref<BusySendMode>('queue'),
    modelRoutingMode: ref<'off'>('off'),
    modelRoutingSettingsBusy: ref(false),
    elevatedMode: ref(''),
    runMode: ref('safe'),
    pendingAttachments: ref<Attachment[]>([]),
    pendingSessionIntent: ref(null),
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
  return { api: useChatSend(options), options, rpc }
}

async function waitFor(predicate: () => boolean, label: string): Promise<void> {
  for (let attempt = 0; attempt < 100; attempt += 1) {
    if (predicate()) return
    await new Promise(resolve => setTimeout(resolve, 10))
  }
  throw new Error(`timed out waiting for ${label}`)
}

/**
 * 后端 `attachments.rs::parse` 真正读取的字段名（其他键一律被忽略）：
 * `name`、`mime`（缺失时回退 `type`）、以及二选一的 `data` / `file_uuid`。
 */
function assertGatewayReadable(entry: Record<string, unknown>) {
  expect(typeof entry.name).toBe('string')
  expect(typeof entry.mime).toBe('string')
  expect(typeof entry.type).toBe('string')
  expect(
    typeof entry.data === 'string' || typeof entry.file_uuid === 'string',
    '每条附件必须带 data（inline）或 file_uuid（staged），否则后端 parse 会跳过它',
  ).toBe(true)
}

describe('attachment send chain (addAttachments → chat.send)', () => {
  beforeEach(() => {
    pushToast.mockClear()
  })

  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it('sends a dragged batch with the exact field names the gateway parses', async () => {
    const fetchMock = vi.fn().mockResolvedValue({
      ok: true,
      status: 200,
      json: async () => ({ file_uuid: 'file-staged-deck' }),
      text: async () => '',
    })
    vi.stubGlobal('fetch', fetchMock)

    // 与拖拽 drop 事件交给 addAttachments 的批次同形：一份小文本（走 inline base64），
    // 一份超过 2MB 的 PDF（走侧车 staged uuid）。
    const inlineFile = new File([INLINE_BODY], 'notes.txt', { type: 'text/plain' })
    const stagedFile = new File([new Uint8Array(2_000_001)], 'deck.pdf', { type: 'application/pdf' })

    const attachments = useChatAttachments()
    await attachments.addAttachments([inlineFile, stagedFile])
    await waitFor(
      () => attachments.pendingAttachments.value.length === 2
        && attachments.pendingAttachments.value.every(
          attachment => attachment.kind === 'inline' || attachment.kind === 'staged',
        ),
      'attachment pipeline to finish (FileReader + staged upload)',
    )
    expect(attachments.pendingAttachments.value).toMatchObject([
      { kind: 'inline', name: 'notes.txt', mime: 'text/plain' },
      { kind: 'staged', name: 'deck.pdf', mime: 'application/pdf', file_uuid: 'file-staged-deck' },
    ])

    const { api, rpc } = makeSendOptions({
      pendingAttachments: attachments.pendingAttachments,
      hasPendingAttachmentWork: attachments.hasPendingAttachmentWork,
      prepareAttachmentsForSend: attachments.prepareAttachmentsForSend,
    })

    await api.onSend()

    const sendCall = rpc.call.mock.calls.find(([method]) => method === 'chat.send')
    expect(sendCall, 'chat.send must be dispatched with the batch attached').toBeTruthy()
    const params = sendCall?.[1] as Record<string, unknown>
    const payload = params.attachments as Array<Record<string, unknown>>
    expect(Array.isArray(payload)).toBe(true)
    expect(payload.length).toBe(2)
    payload.forEach(assertGatewayReadable)

    const byName = Object.fromEntries(payload.map(entry => [entry.name, entry]))
    const inlineEntry = byName['notes.txt']
    const stagedEntry = byName['deck.pdf']

    // inline：后端 parse 解码 `data`（base64）成字节——这里验证字节确实是文件内容。
    expect(Object.keys(inlineEntry).sort()).toEqual(['data', 'mime', 'name', 'type'])
    expect(inlineEntry.type).toBe('text/plain')
    expect(inlineEntry.mime).toBe('text/plain')
    expect(Buffer.from(String(inlineEntry.data), 'base64').toString('utf8')).toBe(INLINE_BODY)

    // staged：后端按 `file_uuid` 回侧车取字节；缺它则该附件在本进程不存在。
    expect(Object.keys(stagedEntry).sort()).toEqual(['file_uuid', 'mime', 'name', 'type'])
    expect(stagedEntry.type).toBe('application/pdf')
    expect(stagedEntry.mime).toBe('application/pdf')
    expect(stagedEntry.file_uuid).toBe('file-staged-deck')

    // 前端内部字段不得泄漏到协议里（后端会把它们当未知键忽略，但泄漏即协议漂移）。
    expect(JSON.stringify(payload)).not.toContain('local_id')
  })
})
