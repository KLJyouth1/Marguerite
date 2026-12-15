// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mount, flushPromises, DOMWrapper } from '@vue/test-utils'
import { createPinia } from 'pinia'
import i18n from '@/i18n'
import SessionRefComposer from './SessionRefComposer.vue'
import { clearContextRefs, upsertSessionRefCard } from '@/composables/chat/contextRefs'
import type { SessionRefEnvelope } from '@/api/sessionRefs'

const api = vi.hoisted(() => ({
  formats: vi.fn(), importContent: vi.fn(), get: vi.fn(), update: vi.fn(),
  redact: vi.fn(), authorize: vi.fn(), render: vi.fn(),
}))
vi.mock('@/api/sessionRefs', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@/api/sessionRefs')>()
  return {
    ...actual,
    sessionRefFormats: api.formats,
    importSessionRefContent: api.importContent,
    getSessionRef: api.get,
    updateSessionRefSelection: api.update,
    redactSessionRef: api.redact,
    authorizeSessionRef: api.authorize,
    renderSessionRef: api.render,
  }
})

const SESSION = 'agent:main:webchat:test'
const WORKSPACE = 'ws-1'
const HASH = 'b'.repeat(64)
const NOW = Date.parse('2026-12-05T12:00:00Z')

function makeEnvelope(variant: 'raw' | 'redacted' = 'raw', revision = 3): SessionRefEnvelope {
  const secret = variant === 'raw'
    ? { id: 'f1', category: 'secret', messageId: 'm1', field: 'text' }
    : undefined
  return {
    ok: true,
    package: {
      schema: 'SessionRefPackage/v1', schemaVersion: 1,
      packageId: 'pkg-a', revision, variant,
      rawSha256: 'a'.repeat(64), packageSha256: variant === 'raw' ? HASH : 'c'.repeat(64),
      source: { product: 'codex' },
      session: {
        externalId: 'ext-1', title: 'Codex migration',
        startedAt: '2026-12-04T09:00:00Z', endedAt: '2026-12-04T10:00:00Z',
      },
      selection: {
        selectedMessageIds: null, excludedMessageIds: [], selectedArtifactIds: null,
        excludedArtifactIds: [], includeToolEvents: false, truncated: true,
        omittedRanges: [{ fromMessageId: 'm0', toMessageId: 'm0', reason: 'earlier-history-budget' }],
      },
      messages: [
        { id: 'm1', role: 'user', text: 'secret sk-abcdefghijklmnop' },
        { id: 'm2', role: 'assistant', text: 'safe conclusion' },
        { id: 'm3', role: 'tool', text: 'tool result', toolEvents: [] },
      ],
      artifacts: [{ id: 'art1', name: 'report.md', sizeBytes: 20 }],
      redaction: {
        status: variant === 'redacted' ? 'applied' : 'none',
        rules: variant === 'redacted' ? ['secrets-v1'] : [],
        findings: secret ? [secret] : [],
      },
      permission: {
        owner: 'local-owner', subjects: [], scopes: ['context:use'], readOnly: true,
        sessionKey: SESSION, workspaceId: WORKSPACE,
        expiresAt: '2026-12-06T12:00:00Z', grantId: 'grant-context',
        raw: { scopes: ['raw:read'], expiresAt: '2026-12-06T12:00:00Z', grantId: 'grant-raw' },
        redacted: { scopes: ['redacted:read'], expiresAt: '2026-12-06T12:00:00Z', grantId: 'grant-redacted' },
      },
    },
    packageId: 'pkg-a', revision, variant,
    rawSha256: 'a'.repeat(64), packageSha256: variant === 'raw' ? HASH : 'c'.repeat(64),
    grantId: 'grant-context',
    permission: {
      owner: 'local-owner', subjects: [], scopes: ['context:use'], readOnly: true,
      sessionKey: SESSION, workspaceId: WORKSPACE,
      expiresAt: '2026-12-06T12:00:00Z', grantId: 'grant-context',
      raw: { scopes: ['raw:read'], expiresAt: '2026-12-06T12:00:00Z' },
      redacted: { scopes: ['redacted:read'], expiresAt: '2026-12-06T12:00:00Z' },
    },
    findingCount: secret ? 1 : 0, secretFindingCount: secret ? 1 : 0,
    selectedMessageCount: 3, selectedArtifactCount: 1,
  }
}

function seedCard(variant: 'raw' | 'redacted' = 'raw') {
  const envelope = makeEnvelope(variant)
  upsertSessionRefCard(envelope, { sessionKey: SESSION, workspaceId: WORKSPACE })
}

function teleported(selector: string): DOMWrapper<Element> {
  const element = document.querySelector(selector)
  if (!element) throw new Error(`missing teleported element: ${selector}`)
  return new DOMWrapper(element)
}

async function mountComposer() {
  const wrapper = mount(SessionRefComposer, {
    props: { sessionKey: SESSION, workspaceId: WORKSPACE },
    global: { plugins: [createPinia(), i18n] },
    attachTo: document.body,
  })
  await flushPromises()
  return wrapper
}

beforeEach(() => {
  vi.useFakeTimers({ now: new Date(NOW) })
  i18n.global.locale.value = 'en'
  clearContextRefs()
  api.formats.mockResolvedValue({
    ok: true, formats: ['md', 'jsonl'], inputEncodings: ['utf-8'], externalAccess: 'none',
    capabilityRegistry: {
      products: [
        {
          id: 'codex', displayName: 'Codex',
          capabilities: {
            importFile: { status: 'import-only', margueriteEnabled: true, reason: 'Universal parser' },
            importPaste: { status: 'import-only', margueriteEnabled: true },
            sessionRead: { status: 'official-beta', margueriteEnabled: false, reason: 'Not connected' },
            delegate: { status: 'unavailable', margueriteEnabled: false, reason: 'Task23' },
          },
        },
        {
          id: 'grok', displayName: 'Grok',
          capabilities: {
            importFile: { status: 'unavailable', margueriteEnabled: false, reason: 'No verified export' },
            delegate: { status: 'unavailable', margueriteEnabled: false },
          },
        },
      ],
    },
  })
  api.importContent.mockResolvedValue(makeEnvelope())
  api.get.mockImplementation(async (params: { variant: 'raw' | 'redacted' }) => makeEnvelope(params.variant))
  api.update.mockImplementation(async (params: { selection: unknown }) => {
    const envelope = makeEnvelope()
    envelope.package.selection = params.selection as typeof envelope.package.selection
    envelope.revision = 4
    envelope.package.revision = 4
    envelope.packageSha256 = 'd'.repeat(64)
    return envelope
  })
  api.redact.mockResolvedValue(makeEnvelope('raw', 4))
  api.authorize.mockResolvedValue(makeEnvelope('raw', 5))
  api.render.mockResolvedValue({
    ok: true, packageId: 'pkg-a', revision: 3, packageSha256: HASH,
    grantId: 'grant-context', rendered: 'boundary', chars: 1234,
    selectedMessageCount: 2, truncated: true,
    omittedRanges: [{ fromMessageId: 'm0', toMessageId: 'm0', reason: 'budget' }],
  })
})

afterEach(() => {
  vi.useRealTimers()
  document.body.innerHTML = ''
  clearContextRefs()
  vi.clearAllMocks()
})

describe('SessionRefComposer', () => {
  it('adds paste input, imports a card, and shows title/time/count/sensitive/auth/truncation', async () => {
    const wrapper = await mountComposer()
    await wrapper.find('[data-testid="session-ref-add-empty"]').trigger('click')
    await teleported('.session-ref-picker__actions .btn--ghost').trigger('click')
    const textarea = teleported('.session-ref-paste textarea')
    await textarea.setValue('user: hello\nassistant: world')
    await teleported('.session-ref-paste').trigger('submit')
    await flushPromises()

    expect(api.importContent).toHaveBeenCalledWith(expect.objectContaining({
      sessionKey: SESSION, workspaceId: WORKSPACE, text: 'user: hello\nassistant: world',
    }))
    const card = wrapper.find('[data-testid="session-ref-card"]')
    expect(card.text()).toContain('Codex migration')
    expect(card.text()).toContain('12/04')
    expect(card.text()).toContain('3/3 messages')
    expect(card.text()).toContain('1 artifacts selected')
    expect(card.text()).toContain('1 secret hits')
    expect(card.text()).toContain('context:use authorized')
    expect(card.text()).toContain('Truncated · 1 omitted ranges')
  })

  it('shows only margueriteEnabled imports as connected and never fakes delegation', async () => {
    const wrapper = await mountComposer()
    await wrapper.find('[data-testid="session-ref-add-empty"]').trigger('click')
    const products = Array.from(document.querySelectorAll<HTMLElement>('.session-ref-product'))
    expect(products).toHaveLength(2)
    expect(products[0]?.textContent ?? '').toContain('Import connected')
    expect(products[0]?.textContent ?? '').toContain('Delegation: Not connected')
    expect(products[1]?.textContent ?? '').toContain('Import only / manual handoff')
    expect(document.querySelector('[data-testid="session-ref-picker"]')?.textContent).not.toContain('Delegate now')
  })

  it('searches and multi-selects messages, toggles tools and artifacts through update RPC', async () => {
    seedCard()
    const wrapper = await mountComposer()
    await wrapper.find('.session-ref-card__main').trigger('click')
    await flushPromises()
    const search = teleported('.session-ref-preview__search input')
    await search.setValue('safe')
    expect(document.querySelectorAll('.session-ref-message')).toHaveLength(1)
    await search.setValue('')
    const boxes = document.querySelectorAll<HTMLInputElement>('.session-ref-message input[type="checkbox"]')
    await new DOMWrapper(boxes[0]!).setValue(false)
    await flushPromises()
    expect(api.update).toHaveBeenCalledWith(expect.objectContaining({
      expectedRevision: 3, expectedPackageSha256: HASH,
      selection: expect.objectContaining({ selectedMessageIds: ['m2', 'm3'] }),
    }))
    const tools = teleported('.session-ref-preview__toolbar input[type="checkbox"]')
    await tools.setValue(true)
    await flushPromises()
    expect(api.update).toHaveBeenLastCalledWith(expect.objectContaining({
      selection: expect.objectContaining({ includeToolEvents: true }),
    }))
    const artifact = teleported('.session-ref-preview__side section:nth-child(2) input[type="checkbox"]')
    await artifact.setValue(false)
    await flushPromises()
    expect(api.update).toHaveBeenLastCalledWith(expect.objectContaining({
      selection: expect.objectContaining({ selectedArtifactIds: [] }),
    }))
  })

  it('redacts, reauthorizes expired context, and removes the card', async () => {
    seedCard()
    const wrapper = await mountComposer()
    await wrapper.find('.session-ref-card__main').trigger('click')
    await flushPromises()
    await teleported('.session-ref-preview__side section:nth-child(3) .btn').trigger('click')
    await flushPromises()
    expect(api.redact).toHaveBeenCalledWith(expect.objectContaining({
      expectedRevision: 3, expectedPackageSha256: HASH, rules: ['secrets-v1', 'local-paths-v1', 'pii-v1'],
    }))
    expect(api.get).toHaveBeenLastCalledWith(expect.objectContaining({ variant: 'redacted' }))

    await teleported('.session-ref-preview__side section:nth-child(4) .btn').trigger('click')
    await flushPromises()
    expect(api.authorize).toHaveBeenCalledWith(expect.objectContaining({
      permission: expect.objectContaining({
        scopes: ['context:use'], workspaceId: WORKSPACE, readOnly: true,
        raw: expect.objectContaining({ scopes: ['raw:read'] }),
        redacted: expect.objectContaining({ scopes: ['redacted:read'] }),
      }),
    }))
    const ghostButtons = document.querySelectorAll<HTMLButtonElement>('.session-ref-preview__footer .btn--ghost')
    await new DOMWrapper(ghostButtons[1]!).trigger('click')
    expect(wrapper.find('[data-testid="session-ref-card"]').exists()).toBe(false)
  })

  it('surfaces render failure and explicit omitted ranges', async () => {
    seedCard()
    upsertSessionRefCard((() => {
      const clean = makeEnvelope()
      clean.package.redaction!.findings = []
      clean.findingCount = 0
      clean.secretFindingCount = 0
      return clean
    })(), { sessionKey: SESSION, workspaceId: WORKSPACE })
    api.render.mockRejectedValueOnce(Object.assign(new Error('stale hash'), { code: 'SESSION_REF_HASH_MISMATCH' }))
    const wrapper = await mountComposer()
    const exposed = wrapper.vm as unknown as { validateForSend: () => Promise<unknown> }
    await expect(exposed.validateForSend()).rejects.toThrow()
    await flushPromises()
    expect(wrapper.text()).toContain('Server validation/render failed')
    expect(wrapper.text()).toContain('SESSION_REF_HASH_MISMATCH')
  })
})
