// @vitest-environment happy-dom
// 模型选择器的能力卡：行内三槽 + 悬停三块。
//
// 锁的是用户能看见并据以行动的**行为**，不是 DOM 是否存在：
//   · 「未声明」必须与「不支持」渲染成不同 class、不同文案（灰掉 ≠ 没有登记）；
//   · 已声明档位点选后必须 emit 正确档位，且来源要回显「自动升档」；
//   · 1M 三态（已开 / 可开未开 / 不可用）的 class 与可点性各不相同，
//     并明确这是**会话级覆盖**（换会话即失效）；
//   · 模态输入与输出必须分列，缺项的 title 要给出原因。
import { createApp, nextTick, type App } from 'vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createI18n } from 'vue-i18n'
import { createPinia } from 'pinia'
import zhHans from '@/locales/zh-Hans.json'
import type { ModelCapabilityContract } from '@/types/modelCapability'

const rpcCall = vi.fn()

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    state: 'connected',
    methods: [],
    call: rpcCall,
    on: () => () => {},
    supportsMethod: () => true,
  }),
}))

import ChatModelPicker from '@/components/chat/ChatModelPicker.vue'

const caps = zhHans.chat.modelPicker.caps
const ONE_M = 1_000_000

const DECLARED_CAPABILITY: ModelCapabilityContract = {
  context: { default_tokens: 200_000, max_tokens: 200_000, max_output_tokens: 64_000, activation: { kind: 'automatic' } },
  thinking: {
    protocol: 'reasoning_effort',
    efforts: {
      off: {},
      normal: { effort: 'low' },
      deep: { effort: 'medium' },
      max: { effort: 'high' },
    },
  },
  cache: { semantics: 'automatic' },
}

const ONE_M_CAPABILITY: ModelCapabilityContract = {
  context: {
    default_tokens: 200_000,
    max_tokens: ONE_M,
    max_output_tokens: 64_000,
    activation: { kind: 'header', name: 'anthropic-beta', value: 'context-1m-2025-08-07' },
  },
  thinking: { protocol: 'anthropic_thinking', efforts: { off: {}, deep: { budget_tokens: 8_192 } } },
  cache: { semantics: 'explicit_breakpoints' },
}

const DECLARED_ROW = {
  id: 'r-declared',
  provider: 'openai',
  model: 'gpt-5',
  kind: 'cloud',
  active: false,
  capability: DECLARED_CAPABILITY,
}
const ONE_M_ROW = {
  id: 'r-1m',
  provider: 'anthropic',
  model: 'claude-sonnet-4',
  kind: 'cloud',
  active: false,
  capability: ONE_M_CAPABILITY,
}
const UNDECLARED_ROW = {
  id: 'r-undeclared',
  provider: 'custom',
  model: 'my-local',
  kind: 'custom',
  active: false,
}

const DECLARED_PROFILE = {
  id: 'r-declared',
  capabilities: {
    declared: true,
    text: true,
    image_input: true,
    audio_input: true,
    image_output: false,
    video_output: false,
    audio_output: false,
  },
  effectiveCapabilities: {
    text: true,
    image_input: true,
    audio_input: true,
    image_output: false,
    video_output: false,
    audio_output: false,
  },
}

let app: App<Element> | null = null
/** 每个用例只允许一个「当前模型」—— 悬停卡的可拨药丸与档位高亮都依赖它。 */
let activeRowId: string | null = null

function rowsForTest() {
  return [DECLARED_ROW, ONE_M_ROW, UNDECLARED_ROW].map(row => ({ ...row, active: row.id === activeRowId }))
}

const i18n = createI18n({
  legacy: false,
  locale: 'zh-Hans',
  missingWarn: false,
  fallbackWarn: false,
  messages: { 'zh-Hans': zhHans },
})

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  rpcCall.mockReset()
})

beforeEach(() => {
  activeRowId = null
  rpcCall.mockImplementation((method: string) => {
    if (method === 'config.get') {
      return Promise.resolve({
        llm: { provider: 'openai', model: 'gpt-5' },
        llm_profile_rows: rowsForTest(),
      })
    }
    if (method === 'models.profiles.list') {
      return Promise.resolve({ ok: true, profiles: [DECLARED_PROFILE] })
    }
    return Promise.resolve({ ok: true })
  })
})

async function flush() {
  for (let i = 0; i < 8; i += 1) {
    await Promise.resolve()
    await nextTick()
  }
}

async function mountPicker(overrides: Record<string, unknown> = {}) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(ChatModelPicker, {
    sessionKey: 'session-1',
    contextStatus: { contextWindowTokens: 200_000 },
    ...overrides,
  })
  app.use(i18n)
  app.use(createPinia())
  app.mount(el)
  await flush()
  return el
}

async function openPanel() {
  const trigger = document.querySelector<HTMLButtonElement>('.model-picker__trigger')
  if (!trigger) throw new Error('模型选择器触发器未渲染')
  trigger.click()
  await flush()
}

function rowWrap(label: string): HTMLElement {
  const wraps = Array.from(document.querySelectorAll<HTMLElement>('.model-picker__row-wrap'))
  const found = wraps.find(wrap => wrap.querySelector('.model-picker__row-label')?.textContent?.trim() === label)
  if (!found) throw new Error(`缺少模型行：${label}`)
  return found
}

function rowPill(label: string): HTMLElement {
  const pill = rowWrap(label).querySelector<HTMLElement>('.model-picker__caps-pill')
  if (!pill) throw new Error(`模型行 ${label} 缺少 1M 药丸`)
  return pill
}

async function hover(label: string): Promise<HTMLElement> {
  rowWrap(label).dispatchEvent(new MouseEvent('mouseenter'))
  await flush()
  const card = document.querySelector<HTMLElement>('.model-picker__card')
  if (!card) throw new Error(`悬停 ${label} 后能力卡未渲染`)
  return card
}

function cardText(card: HTMLElement): string {
  return card.textContent?.replace(/\s+/g, ' ').trim() ?? ''
}

function modalityRows(card: HTMLElement): HTMLElement[] {
  return Array.from(card.querySelectorAll<HTMLElement>('.model-picker__modality-row'))
}

describe('ChatModelPicker 能力卡：未声明 ≠ 不支持', () => {
  it('未登记能力的模型渲染为 unknown，并给出「可能只是没登记」而不是「不支持」', async () => {
    await mountPicker()
    await openPanel()
    const card = await hover('my-local')

    expect(rowPill('my-local').classList.contains('is-undeclared')).toBe(true)
    expect(rowPill('my-local').classList.contains('is-na')).toBe(false)

    const note = card.querySelector('.model-picker__card-note')?.textContent?.trim()
    expect(note).toBe(caps.oneMUndeclared)
    expect(note).not.toBe(caps.oneMUnsupported)

    // 四个行内模态图标全部 unknown，不能渲染成 off（那等于宣称「不支持」）。
    const rowMarks = Array.from(rowWrap('my-local').querySelectorAll('.model-picker__caps-mod'))
    expect(rowMarks).toHaveLength(4)
    expect(rowMarks.every(mark => mark.classList.contains('is-unknown'))).toBe(true)
    expect(rowMarks.some(mark => mark.classList.contains('is-off'))).toBe(false)

    // 无档案时的解释文案也必须区别于「支持但未开」。
    expect(cardText(card)).toContain(caps.modalNoProfile)
    expect(modalityRows(card)[0].querySelectorAll('.model-picker__modality.is-unknown')).toHaveLength(3)
  })

  it('已声明但窗口只有 200K 的模型渲染为不支持，并写明具体上限', async () => {
    await mountPicker()
    await openPanel()
    const card = await hover('gpt-5')

    expect(rowPill('gpt-5').classList.contains('is-na')).toBe(true)
    expect(rowPill('gpt-5').classList.contains('is-undeclared')).toBe(false)

    const note = card.querySelector('.model-picker__card-note')?.textContent?.trim()
    expect(note).toBe(caps.oneMUnsupported.replace('{window}', '200K'))
    expect(note).not.toBe(caps.oneMUndeclared)
  })
})

describe('ChatModelPicker 能力卡：思考档位可选择且回显来源', () => {
  it('当前档高亮、来源显示自动升档，点选后 emit 对应档位', async () => {
    activeRowId = 'r-declared'
    const onSetEffort = vi.fn()
    await mountPicker({ effort: 'deep', effortOrigin: 'normalized', onSetEffort })
    await openPanel()
    const card = await hover('gpt-5')

    const chips = Array.from(card.querySelectorAll<HTMLButtonElement>('.model-picker__effort-chip'))
    expect(chips.map(chip => chip.textContent?.trim())).toEqual([
      caps.effortShort.off,
      caps.effortShort.normal,
      caps.effortShort.deep,
      caps.effortShort.max,
    ])

    const current = chips.find(chip => chip.classList.contains('is-current'))
    expect(current?.textContent?.trim()).toBe(caps.effortShort.deep)
    // 来源必须能区分「用户选择」与「自动升档」，否则用户无法解释档位为何自己变了。
    expect(cardText(card)).toContain(caps.originAuto)
    expect(cardText(card)).not.toContain(caps.originUser)

    chips.find(chip => chip.textContent?.trim() === caps.effortShort.max)?.click()
    await flush()
    expect(onSetEffort).toHaveBeenLastCalledWith('max')
    // 当前模型已激活时，点档位不应再触发一次模型切换。
    expect(rpcCall.mock.calls.some(call => call[0] === 'onboarding.llmProfile.activate')).toBe(false)
  })
})

describe('ChatModelPicker 能力卡：1M 三态与会话级覆盖', () => {
  it('支持未开：行内描边药丸、卡里可拨，title 写明仅当前会话生效', async () => {
    activeRowId = 'r-1m'
    const onActivateWindow = vi.fn()
    await mountPicker({
      contextStatus: { contextWindowTokens: 200_000 },
      onActivateWindow,
    })
    await openPanel()

    expect(rowPill('claude-sonnet-4').classList.contains('is-off')).toBe(true)
    // 药丸 tooltip 必须写明会话级覆盖，否则换会话消失会被当成故障。
    expect(rowPill('claude-sonnet-4').getAttribute('title')).toContain(caps.oneMSessionOnly)

    const card = await hover('claude-sonnet-4')
    const action = card.querySelector<HTMLButtonElement>('.model-picker__caps-pill--action')
    if (!action) throw new Error('支持 1M 的模型缺少可拨药丸')
    expect(action.disabled).toBe(false)
    expect(action.textContent?.trim()).toBe(caps.oneMOff)
    expect(action.getAttribute('title')).toContain(caps.oneMSessionOnly)

    expect(card.querySelector('.model-picker__card-note--session')?.textContent?.trim())
      .toBe(caps.oneMSessionOnly)

    action.click()
    await flush()
    expect(onActivateWindow).toHaveBeenLastCalledWith(ONE_M)
  })

  it('已开：行内实心高亮，卡里显示已开启', async () => {
    activeRowId = 'r-1m'
    await mountPicker({ contextStatus: { contextWindowTokens: ONE_M } })
    await openPanel()

    expect(rowPill('claude-sonnet-4').classList.contains('is-on')).toBe(true)
    const card = await hover('claude-sonnet-4')
    const action = card.querySelector<HTMLButtonElement>('.model-picker__caps-pill--action')
    if (!action) throw new Error('已开 1M 的模型缺少可拨药丸')
    expect(action.textContent?.trim()).toBe(caps.oneMOn)
    expect(action.classList.contains('is-lit')).toBe(true)
  })

  it('不支持：药丸不可点，改为静态说明而不是假开关', async () => {
    await mountPicker()
    await openPanel()

    expect(rowPill('gpt-5').classList.contains('is-na')).toBe(true)
    const card = await hover('gpt-5')
    expect(card.querySelector('.model-picker__caps-pill--action')).toBeNull()
    const staticPill = card.querySelector<HTMLElement>('.model-picker__card-row .model-picker__caps-pill')
    expect(staticPill?.classList.contains('is-na')).toBe(true)
    expect(staticPill?.classList.contains('is-off')).toBe(false)
  })
})

describe('ChatModelPicker 能力卡：模态输入与输出分列', () => {
  it('输入与输出各自成行，缺项带原因而非只灰掉', async () => {
    await mountPicker()
    await openPanel()
    const card = await hover('gpt-5')

    const [inputs, outputs] = modalityRows(card)
    expect(inputs.querySelector('.model-picker__modality-axis')?.textContent?.trim()).toBe(caps.modalInputs)
    expect(outputs.querySelector('.model-picker__modality-axis')?.textContent?.trim()).toBe(caps.modalOutputs)

    const inputChips = Array.from(inputs.querySelectorAll<HTMLElement>('.model-picker__modality'))
    expect(inputChips).toHaveLength(3)
    // 图片输入已声明且生效：输入行是 on；输出行同一模态是 off —— 两行不能互相顶替。
    const imageInput = inputChips.find(chip => chip.textContent?.includes(caps.modalImage))
    expect(imageInput?.classList.contains('is-on')).toBe(true)

    const outputChips = Array.from(outputs.querySelectorAll<HTMLElement>('.model-picker__modality'))
    expect(outputChips).toHaveLength(4)
    const imageOutput = outputChips.find(chip => chip.textContent?.includes(caps.modalImage))
    expect(imageOutput?.classList.contains('is-off')).toBe(true)
    expect(imageOutput?.getAttribute('title')).toBe(caps.modalOff)
    const videoOutput = outputChips.find(chip => chip.textContent?.includes(caps.modalVideo))
    expect(videoOutput?.classList.contains('is-off')).toBe(true)

    // 所有项都已声明清楚时不应再挂「未声明」说明。
    expect(cardText(card)).not.toContain(caps.modalUnknownNote)
  })
})
