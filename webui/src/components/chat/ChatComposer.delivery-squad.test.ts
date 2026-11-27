// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick } from 'vue'
import { createPinia } from 'pinia'
import i18n from '@/i18n'
import ChatComposer from './ChatComposer.vue'

const rpcMocks = vi.hoisted(() => ({
  methods: [] as string[],
  supportsMethod: vi.fn(() => false),
  call: vi.fn(),
  on: vi.fn(() => () => {}),
}))

vi.mock('@/stores/rpc', () => ({ useRpcStore: () => rpcMocks }))

async function flushPromises() {
  await Promise.resolve()
  await Promise.resolve()
  await nextTick()
}

const DELIVERY_CONTRACT = {
  id: 'delivery_squad',
  name: '产品研发·全栈交付团',
  mode: 'FDE/ADP',
  goal: '贴着客户环境交付可验收成果',
  gate: { judge: '用户与完成门禁', criteria: ['产物真实存在且可复核'] },
  seats: [{
    role: '测试',
    mission: '按验收标准执行测试',
    not_doing: ['不修改需求迁就实现'],
    tools: ['terminal'],
    deliverables: ['用例表', '执行证据'],
    acceptance: { judge: '交付上线', criteria: ['命令退出码为 0'] },
    escalation: { owner: '交付上线', triggers: ['测试阻断'], to_human: ['是否带缺陷交付'] },
  }],
}

beforeEach(() => {
  rpcMocks.supportsMethod.mockReset().mockReturnValue(false)
  rpcMocks.call.mockReset().mockResolvedValue({ items: [] })
  rpcMocks.on.mockClear()
})

afterEach(() => {
  document.body.innerHTML = ''
  vi.restoreAllMocks()
})

function mountComposer(updateOrchestration = vi.fn(), teams: string[] = []) {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(ChatComposer, {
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
    voiceBusy: false,
    voiceRecording: false,
    voiceReady: true,
    orchestration: {
      form: teams.length ? 'expert' : 'single',
      agents: [],
      teams,
      swarmOn: false,
      swarmSize: 3,
      modeKey: 'standard_doit',
      capabilities: [],
      confirmed: false,
    },
    onUpdateOrchestration: updateOrchestration,
  })
  app.use(createPinia())
  app.use(i18n)
  app.mount(host)
  return { app, host }
}

describe('ChatComposer delivery squad shortcut', () => {
  it('summons the delivery squad in one click', async () => {
    const update = vi.fn()
    const { app, host } = mountComposer(update)
    await nextTick()

    const button = host.querySelector<HTMLButtonElement>('[data-testid="chat-delivery-squad"]')
    expect(button).toBeTruthy()
    expect(button?.getAttribute('aria-pressed')).toBe('false')
    button?.click()

    expect(update).toHaveBeenCalledOnce()
    expect(update).toHaveBeenCalledWith({
      teams: ['delivery_squad'],
      form: 'expert',
      confirmed: false,
    })

    app.unmount()
  })

  it('removes only the delivery squad when already active', async () => {
    const update = vi.fn()
    const { app, host } = mountComposer(update, ['delivery_squad', 'deck_craft'])
    await nextTick()

    const button = host.querySelector<HTMLButtonElement>('[data-testid="chat-delivery-squad"]')
    expect(button?.getAttribute('aria-pressed')).toBe('true')
    button?.click()

    expect(update).toHaveBeenCalledWith({
      teams: ['deck_craft'],
      form: 'expert',
      confirmed: false,
    })

    app.unmount()
  })

  it('loads the delivery contract and exposes its acceptance details', async () => {
    rpcMocks.supportsMethod.mockReturnValue(true)
    rpcMocks.call.mockImplementation((method: string) => Promise.resolve(
      method === 'teams.contracts.list'
        ? { ok: true, items: [DELIVERY_CONTRACT], total: 1 }
        : { ok: true, items: [] },
    ))
    const update = vi.fn()
    const { app, host } = mountComposer(update, ['delivery_squad'])
    await nextTick()
    host.querySelector<HTMLButtonElement>('[data-testid="chat-orchestration-btn-team"]')?.click()
    await flushPromises()

    expect(rpcMocks.call).toHaveBeenCalledWith('teams.contracts.list', {})
    expect(host.textContent).toContain('贴着客户环境交付可验收成果')
    expect(host.textContent).toContain('1')
    const details = host.querySelector<HTMLButtonElement>('[data-testid="team-contract-details-delivery_squad"]')
    details?.focus()
    details?.click()
    await nextTick()

    const sheet = host.querySelector('.tool-sheet')
    expect(sheet?.textContent).toContain('用户与完成门禁')
    expect(sheet?.textContent).toContain('产物真实存在且可复核')
    expect(sheet?.textContent).toContain('按验收标准执行测试')
    expect(sheet?.textContent).toContain('用例表')
    expect(sheet?.textContent).toContain('命令退出码为 0')
    expect(sheet?.textContent).toContain('是否带缺陷交付')
    expect(update).not.toHaveBeenCalled()

    sheet?.querySelector<HTMLButtonElement>('button')?.click()
    await nextTick()
    expect(host.querySelector('.tool-sheet')).toBeNull()
    expect(document.activeElement).toBe(details)

    app.unmount()
  })

  it('closes only the contract drawer on Escape and restores its trigger focus', async () => {
    rpcMocks.supportsMethod.mockReturnValue(true)
    rpcMocks.call.mockResolvedValue({ ok: true, items: [DELIVERY_CONTRACT], total: 1 })
    const { app, host } = mountComposer(vi.fn(), ['delivery_squad'])
    await nextTick()
    const trigger = host.querySelector<HTMLButtonElement>('[data-testid="chat-orchestration-btn-team"]')
    trigger?.click()
    await flushPromises()

    const details = host.querySelector<HTMLButtonElement>('[data-testid="team-contract-details-delivery_squad"]')
    details?.focus()
    details?.click()
    await nextTick()
    const close = host.querySelector<HTMLButtonElement>('.tool-sheet button')
    close?.dispatchEvent(new KeyboardEvent('keydown', {
      key: 'Escape',
      bubbles: true,
      cancelable: true,
    }))
    await nextTick()

    expect(host.querySelector('.tool-sheet')).toBeNull()
    expect(host.querySelector('.orch-popover')).not.toBeNull()
    expect(trigger?.getAttribute('aria-expanded')).toBe('true')
    expect(document.activeElement).toBe(details)

    app.unmount()
  })

  it('keeps team selection usable when contract loading fails', async () => {
    const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => {})
    rpcMocks.supportsMethod.mockReturnValue(true)
    rpcMocks.call.mockImplementation((method: string) => method === 'teams.contracts.list'
      ? Promise.reject(new Error('contract unavailable'))
      : Promise.resolve({ ok: true, items: [] }))
    const update = vi.fn()
    const { app, host } = mountComposer(update)
    await nextTick()
    host.querySelector<HTMLButtonElement>('[data-testid="chat-orchestration-btn-team"]')?.click()
    await flushPromises()

    expect(host.querySelector('.orch-team')).not.toBeNull()
    expect(host.querySelector('[data-testid="team-contract-details-delivery_squad"]')).toBeNull()
    expect(host.querySelector('[data-testid="team-contract-load-error"]')?.textContent)
      .toContain(i18n.global.t('chat.orchestration.contractLoadFailed'))
    expect(errorSpy).toHaveBeenCalledWith('Failed to load team contracts', expect.any(Error))
    const option = [...host.querySelectorAll<HTMLButtonElement>('.orch-team')]
      .find(button => button.textContent?.includes('产品研发·全栈交付团'))
    option?.click()

    expect(update).toHaveBeenCalledWith({
      teams: ['delivery_squad'],
      form: 'expert',
      confirmed: false,
    })

    app.unmount()
  })
})