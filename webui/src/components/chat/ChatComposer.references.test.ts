// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, reactive, type App } from 'vue'
import { createPinia } from 'pinia'
import i18n from '@/i18n'
import { useRpcStore } from '@/stores/rpc'
import ChatComposer from './ChatComposer.vue'
import { clearContextRefs, snapshotContextRefs } from '@/composables/chat/contextRefs'

const BASE_PROPS = {
  modelValue: '',
  'onUpdate:modelValue': () => {},
  attachments: [],
  busySendMode: 'queue',
  hasSendContent: false,
  isStreaming: false,
  canStop: false,
  isNewLanding: false,
  placeholder: 'Send a message',
  sendButtonTitle: 'Send',
  runMode: 'safe',
  allowedRunModes: ['safe', 'full'],
  runModeLocked: false,
  runModeLockMessage: '',
  modelRoutingMode: 'off',
  modelRoutingSettingsBusy: false,
  codingModeEnabled: false,
  codingModeSettingsBusy: false,
  voiceBusy: false,
  voiceRecording: false,
  voiceReady: true,
}

let mounted: App<Element> | null = null

async function mountComposer(overrides: Record<string, unknown> = {}) {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const props = reactive<Record<string, unknown>>({ ...BASE_PROPS, ...overrides })
  const userUpdate = props['onUpdate:modelValue']
  props['onUpdate:modelValue'] = (value: string) => {
    props.modelValue = value
    if (typeof userUpdate === 'function') userUpdate(value)
  }
  const app = createApp({
    // 测试用 reactive 动态拼 props，无法静态满足组件全部 90+ 个必填 prop。
    setup: () => () => h(ChatComposer, props as never),
  })
  app.use(createPinia())
  app.use(i18n)
  const rpc = useRpcStore()
  rpc.waitForConnection = vi.fn().mockResolvedValue(undefined)
  rpc.call = vi.fn(async (method: string) => {
    switch (method) {
      case 'skills.list':
        return { skills: [{ name: 'pdf-processing', description: 'Process PDF documents' }], disabledSkills: [] }
      case 'mcp.servers.list':
        return { ok: true, servers: [{ name: 'filesystem', command: 'mcp-fs', args: [], env: [], enabled: true }] }
      case 'plugins.coverage':
        return { plugins: [{ id: 'office', description: 'Office documents', skills: ['xlsx'], enabled: true, effectiveEnabled: true }] }
      case 'artifacts.list':
        return { artifacts: [{ id: 'artifact:1', name: 'report.md', path: 'D:/out/report.md', present: true }] }
      case 'experts.list': return { experts: [] }
      case 'agents.list': return { agents: [] }
      case 'context.references': return { ok: true, groups: [] }
      default: return {}
    }
  }) as typeof rpc.call
  mounted = app
  app.mount(host)
  await nextTick()
  return { app, host, rpc }
}

async function openCategory(host: HTMLElement, label: string) {
  host.querySelector<HTMLButtonElement>('button[aria-label="Add"]')?.click()
  await nextTick()
  const item = [...host.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')]
    .find(button => button.textContent?.includes(label))
  expect(item, `missing add-menu item ${label}`).toBeTruthy()
  item?.click()
  await nextTick()
  await vi.waitFor(() => {
    expect(host.querySelector('.mention-popover__list')).not.toBeNull()
  })
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  clearContextRefs()
  localStorage.clear()
  document.body.innerHTML = ''
})

afterEach(() => {
  mounted?.unmount()
  mounted = null
  clearContextRefs()
  document.body.innerHTML = ''
})

describe('ChatComposer inline capability references', () => {
  it('opens skills beside the composer, selects with the keyboard, and removes the entity chip', async () => {
    const { app, host } = await mountComposer()
    await openCategory(host, 'Skills')

    const search = host.querySelector<HTMLInputElement>('[data-testid="reference-search"]')
    expect(search).toBeTruthy()
    expect(host.textContent).toContain('pdf-processing')
    expect(host.textContent).toContain('Process PDF documents')

    const textarea = host.querySelector<HTMLTextAreaElement>('.chat-textarea')!
    textarea.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true, cancelable: true }))
    textarea.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
    await nextTick()

    const chip = host.querySelector<HTMLElement>('[data-reference-kind="skill"]')
    expect(chip?.textContent).toContain('pdf-processing')
    expect(snapshotContextRefs()).toEqual([
      expect.objectContaining({ kind: 'skill', id: 'pdf-processing' }),
    ])

    chip?.querySelector<HTMLButtonElement>('button')?.click()
    await nextTick()
    expect(host.querySelector('[data-reference-kind="skill"]')).toBeNull()
    expect(snapshotContextRefs()).toEqual([])
    app.unmount()
    if (mounted === app) mounted = null
  })

  it('offers MCP services inline instead of requiring a management-page detour', async () => {
    const { host } = await mountComposer()
    await openCategory(host, 'MCP')

    expect(host.textContent).toContain('filesystem')
    const option = host.querySelector<HTMLButtonElement>('[data-reference-id="mcp:filesystem"]')
    expect(option).toBeTruthy()
    option?.click()
    await nextTick()
    expect(snapshotContextRefs()).toEqual([
      expect.objectContaining({ kind: 'mcp', id: 'filesystem' }),
    ])
  })

  it('does not open or confirm @ candidates while IME composition owns the input', async () => {
    let model = ''
    const { host } = await mountComposer({
      modelValue: model,
      'onUpdate:modelValue': (value: string) => { model = value },
    })
    const textarea = host.querySelector<HTMLTextAreaElement>('.chat-textarea')!
    textarea.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }))
    textarea.value = '@'
    textarea.dispatchEvent(new Event('input', { bubbles: true }))
    await nextTick()

    expect(host.querySelector('.mention-popover')).toBeNull()
    textarea.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true, isComposing: true }))
    expect(snapshotContextRefs()).toEqual([])

    textarea.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true }))
    await nextTick()
    expect(model).toBe('@')
    await vi.waitFor(() => {
      expect(host.querySelector('.mention-popover')).not.toBeNull()
    })
  })
})
