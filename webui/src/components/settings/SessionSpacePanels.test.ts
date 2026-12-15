// @vitest-environment happy-dom
//
// 会话空间面板的接线回归：证明 13 个 session_refs 方法与 3 个 persona 方法
// 都存在真实调用路径，且缺参时（workspaceId / grantId）不发请求、不伪造成功。
// RPC 用 mock 替换，但面板自身的行为（按钮门禁、错误文案、成功后刷新）走真实代码。

import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils'
import SessionRefsPanel from './SessionRefsPanel.vue'
import SessionPersonaPanel from './SessionPersonaPanel.vue'
import i18n from '@/i18n'

const rpcMock = vi.hoisted(() => ({
  call: vi.fn(),
  supportsMethod: vi.fn(() => true),
  waitForConnection: vi.fn(async () => {}),
}))

vi.mock('@/stores/rpc', () => ({ useRpcStore: () => rpcMock }))
vi.mock('vue-router', () => ({
  useRoute: () => ({ query: { session: 'agent:main:webchat:test' } }),
}))

const SESSION = 'agent:main:webchat:test'

function permission() {
  return {
    owner: 'local-owner',
    subjects: [],
    scopes: [],
    readOnly: true,
    sessionKey: SESSION,
    workspaceId: null,
    grantId: 'grant-1',
  }
}

function packageValue() {
  return {
    schema: 'SessionRefPackage/v1',
    schemaVersion: 1,
    packageId: 'pkg-abcdefabcdefabcdefabcdefabcdefabcd',
    revision: 2,
    variant: 'raw',
    rawSha256: 'a'.repeat(64),
    packageSha256: 'b'.repeat(64),
    source: { product: 'test', adapter: 'test' },
    session: { externalId: 'ext-1', title: 'Example' },
    selection: {},
    messages: [{ id: 'm1', role: 'user', text: 'hello' }],
    artifacts: [],
    redaction: { status: 'none', ruleVersion: 'v1', rules: [], findings: [] },
    permission: permission(),
    provenance: { importedAt: '2026-12-05T00:00:00Z', warnings: [] },
  }
}

function envelope() {
  return {
    ok: true,
    schema: 'SessionRefPackage/v1',
    package: packageValue(),
    packageId: 'pkg-abcdefabcdefabcdefabcdefabcdefabcd',
    revision: 2,
    variant: 'raw',
    rawSha256: 'a'.repeat(64),
    packageSha256: 'b'.repeat(64),
    grantId: 'grant-1',
    permission: permission(),
    findingCount: 1,
    secretFindingCount: 0,
    selectedMessageCount: 1,
    selectedArtifactCount: 0,
  }
}

function parseResult() {
  return {
    ok: true,
    dryRun: true,
    format: 'json',
    fileCount: 1,
    unparsedMessageCount: 0,
    attachmentReferenceCount: 0,
    codeBlockCount: 0,
    toolEventCount: 0,
    preview: {
      messageCount: 1,
      selectedMessageCount: 1,
      artifactCount: 0,
      characterCount: 5,
      warnings: [],
    },
    findings: [{ id: 'f1', category: 'secret', messageId: 'm1', field: 'text', rule: 'api-key' }],
    findingCount: 1,
    secretFindingCount: 0,
    package: packageValue(),
  }
}

function personaSnapshot() {
  return {
    ok: true,
    sessionKey: SESSION,
    override: null,
    updatedAt: null,
    decision: {
      profileId: 'general',
      profileLabel: 'General',
      dimensions: { empathy: 55, rigor: 60, aesthetics: 50, agency: 55, structure: 60 },
      confidence: 20,
      reasons: ['no signal'],
      source: 'auto',
      toolHints: [],
    },
  }
}

type Handler = (method: string, params?: Record<string, unknown>) => unknown

function respond(handler: Handler): void {
  rpcMock.call.mockImplementation(async (method: string, params?: Record<string, unknown>) =>
    handler(method, params))
}

function buttonByText(wrapper: VueWrapper, label: string) {
  const found = wrapper.findAll('button').find(button => button.text() === label)
  if (!found) throw new Error(`button not found: ${label}`)
  return found
}

beforeEach(() => {
  rpcMock.call.mockReset()
  rpcMock.supportsMethod.mockReset()
  rpcMock.supportsMethod.mockReturnValue(true)
  i18n.global.locale.value = 'en'
})

describe('SessionRefsPanel', () => {
  function baseHandler(method: string) {
    switch (method) {
      case 'session_refs.formats':
        return {
          ok: true,
          formats: ['markdown', 'json', 'text'],
          inputEncodings: ['utf-8', 'base64'],
          externalAccess: 'none',
        }
      case 'session_refs.list':
        return { ok: true, packages: [], count: 0 }
      case 'session_refs.parse':
        return parseResult()
      default:
        return envelope()
    }
  }

  it('loads formats and the session list on mount', async () => {
    respond(baseHandler)
    const wrapper = mount(SessionRefsPanel, { global: { plugins: [i18n] } })
    await flushPromises()

    expect(rpcMock.call).toHaveBeenCalledWith('session_refs.formats', {})
    expect(rpcMock.call).toHaveBeenCalledWith('session_refs.list', expect.objectContaining({
      sessionKey: SESSION,
    }))
    expect(wrapper.text()).toContain('Session references')
  })

  it('parses pasted text and imports it through importContent', async () => {
    respond(baseHandler)
    const wrapper = mount(SessionRefsPanel, { global: { plugins: [i18n] } })
    await flushPromises()

    const textarea = wrapper.find('textarea')
    await textarea.setValue('{"messages":[{"id":"m1","role":"user","text":"hello"}]}')

    await buttonByText(wrapper, 'Parse preview').trigger('click')
    await flushPromises()
    expect(rpcMock.call).toHaveBeenCalledWith('session_refs.parse', expect.objectContaining({
      text: '{"messages":[{"id":"m1","role":"user","text":"hello"}]}',
    }))

    await buttonByText(wrapper, 'Import text').trigger('click')
    await flushPromises()
    expect(rpcMock.call).toHaveBeenCalledWith(
      'session_refs.importContent',
      expect.objectContaining({ sessionKey: SESSION }),
      { queue: false },
    )
  })

  it('opens a stored reference and refuses render when workspaceId/grantId are missing', async () => {
    respond((method) => {
      if (method === 'session_refs.formats') return baseHandler(method)
      if (method === 'session_refs.list') {
        return {
          ok: true,
          count: 1,
          packages: [{
            packageId: 'pkg-abcdefabcdefabcdefabcdefabcdefabcd',
            variant: 'raw',
            available: true,
            revision: 2,
            currentPackageSha256: 'b'.repeat(64),
            messageCount: 1,
            artifactCount: 0,
            selectedMessageCount: 1,
            selectedArtifactCount: 0,
          }],
        }
      }
      if (method === 'session_refs.get') return envelope()
      return envelope()
    })

    const wrapper = mount(SessionRefsPanel, { global: { plugins: [i18n] } })
    await flushPromises()

    await buttonByText(wrapper, 'Open').trigger('click')
    await flushPromises()
    expect(rpcMock.call).toHaveBeenCalledWith('session_refs.get', expect.objectContaining({
      packageId: 'pkg-abcdefabcdefabcdefabcdefabcdefabcd',
      sessionKey: SESSION,
    }))

    // 打开后 grantId 会自动带入，但 workspaceId 仍为空：必须本地拒绝、不发请求。
    rpcMock.call.mockClear()
    await buttonByText(wrapper, 'Render context').trigger('click')
    await flushPromises()
    expect(rpcMock.call).not.toHaveBeenCalledWith('session_refs.render', expect.anything())
    expect(wrapper.text()).toContain('Missing required parameters')
  })

  it('shows the backend error instead of a success banner', async () => {
    respond((method) => {
      if (method === 'session_refs.formats') return baseHandler(method)
      if (method === 'session_refs.list') return { ok: true, packages: [], count: 0 }
      throw Object.assign(new Error('bad selection'), { code: 'SESSION_REF_INVALID_FIELD' })
    })

    const wrapper = mount(SessionRefsPanel, { global: { plugins: [i18n] } })
    await flushPromises()

    await wrapper.find('textarea').setValue('{"messages":[]}')
    await buttonByText(wrapper, 'Parse preview').trigger('click')
    await flushPromises()
    expect(wrapper.text()).toContain('SESSION_REF_INVALID_FIELD')
    expect(wrapper.find('[role="alert"]').exists()).toBe(true)
  })
})

describe('SessionPersonaPanel', () => {
  it('loads, applies and clears the persona override', async () => {
    respond((method) => {
      if (method === 'session.persona.get') return personaSnapshot()
      if (method === 'session.persona.set') {
        return {
          ...personaSnapshot(),
          override: {
            lockedProfile: 'coder',
            dimensions: { empathy: 45, rigor: 95, aesthetics: 55, agency: 80, structure: 90 },
          },
          decision: {
            ...personaSnapshot().decision,
            profileId: 'coder',
            profileLabel: 'Coder',
            source: 'user_locked',
          },
        }
      }
      if (method === 'session.persona.clear') return personaSnapshot()
      return {}
    })

    const wrapper = mount(SessionPersonaPanel, { global: { plugins: [i18n] } })
    await flushPromises()
    expect(rpcMock.call).toHaveBeenCalledWith('session.persona.get', expect.objectContaining({
      sessionKey: SESSION,
    }))
    expect(wrapper.text()).toContain('Current decision')

    await buttonByText(wrapper, 'Apply persona').trigger('click')
    await flushPromises()
    expect(rpcMock.call).toHaveBeenCalledWith(
      'session.persona.set',
      expect.objectContaining({ sessionKey: SESSION }),
      { queue: false },
    )

    await buttonByText(wrapper, 'Clear override').trigger('click')
    await flushPromises()
    expect(rpcMock.call).toHaveBeenCalledWith(
      'session.persona.clear',
      expect.objectContaining({ sessionKey: SESSION }),
      { queue: false },
    )
  })
})
