// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { readFileSync } from 'node:fs'
import i18n from '@/i18n'
import ChatEffortSlider from './ChatEffortSlider.vue'
import type { EffortLevel } from '@/types/effort'
import type { ModelCapabilityContract } from '@/types/modelCapability'

let app: App<Element> | null = null

function capability(efforts: ModelCapabilityContract['thinking']['efforts']): ModelCapabilityContract {
  return {
    thinking: { protocol: 'reasoning_effort', efforts },
    context: {
      default_tokens: 128_000,
      max_tokens: 1_000_000,
      max_output_tokens: 64_000,
      activation: { kind: 'automatic' },
    },
    cache: { semantics: 'automatic' },
  }
}

const FULL = capability({
  off: {}, normal: { effort: 'low' }, deep: { effort: 'medium' },
  xhigh: { effort: 'high' }, max: { effort: 'high' },
})
const ALWAYS = capability({ normal: { effort: 'low' }, deep: { effort: 'medium' } })
const PARTIAL = capability({ off: {}, normal: { effort: 'low' } })
/** 有契约但零档支持：protocol/efforts 都未声明，等同「该模型未声明思考档」。 */
const EMPTY = capability({})

function mount(options: {
  level?: EffortLevel
  contract?: ModelCapabilityContract | null
  reasoningActive?: boolean
} = {}) {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const events: EffortLevel[] = []
  app = createApp({
    components: { ChatEffortSlider },
    data: () => ({
      level: options.level ?? 'off',
      contract: options.contract === undefined ? FULL : options.contract,
      active: options.reasoningActive === true,
    }),
    methods: { pick(level: EffortLevel) { events.push(level) } },
    template: `<ChatEffortSlider
      :model-value="level"
      :capability="contract"
      :reasoning-active="active"
      @update:model-value="pick"
    />`,
  })
  app.use(i18n)
  app.mount(host)
  return { host, events }
}

async function openPanel(host: HTMLElement) {
  host.querySelector<HTMLButtonElement>('.effort-picker__trigger')?.click()
  await nextTick()
  return host.querySelector<HTMLElement>('.effort-track')!
}

function pointer(type: string, clientX: number): Event {
  return new MouseEvent(type, { clientX, bubbles: true })
}

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  i18n.global.locale.value = 'en'
})

describe('ChatEffortSlider capability honesty', () => {
  it('shows undeclared instead of inventing a full or normal level and blocks every mutation', async () => {
    const { host, events } = mount({ level: 'max', contract: null })
    expect(host.querySelector('.effort-picker__trigger')?.textContent).toContain('Undeclared')
    const track = await openPanel(host)
    const buttons = [...host.querySelectorAll<HTMLButtonElement>('.effort-scale__item')]
    expect(buttons.every(button => button.disabled)).toBe(true)
    track.getBoundingClientRect = () => ({ left: 0, width: 300, top: 0, height: 32, right: 300, bottom: 32, x: 0, y: 0, toJSON: () => ({}) }) as DOMRect
    track.dispatchEvent(pointer('pointerdown', 300))
    track.dispatchEvent(pointer('pointerup', 300))
    await nextTick()
    expect(events).toEqual([])
  })

  it('makes always-thinking explicit and explains why Off is unavailable', async () => {
    const { host, events } = mount({ level: 'off', contract: ALWAYS })
    expect(host.querySelector('.effort-picker__trigger')?.textContent).toContain('Cannot disable')
    await openPanel(host)
    const off = host.querySelector<HTMLButtonElement>('.effort-scale__item')!
    expect(off.disabled).toBe(true)
    expect(off.title).toContain('cannot be disabled')
    off.click()
    await nextTick()
    expect(events).toEqual([])
  })

  it('marks undeclared levels as unavailable with a concrete reason', async () => {
    const { host } = mount({ level: 'normal', contract: PARTIAL })
    await openPanel(host)
    const buttons = [...host.querySelectorAll<HTMLButtonElement>('.effort-scale__item')]
    expect(buttons[1]?.disabled).toBe(false)
    expect(buttons[2]?.disabled).toBe(true)
    expect(buttons[2]?.title).toContain('not declared')
  })

  it('shows a token range for the level being dragged, not a fake exact budget', async () => {
    const { host } = mount({ level: 'off' })
    const track = await openPanel(host)
    track.getBoundingClientRect = () => ({ left: 0, width: 300, top: 0, height: 32, right: 300, bottom: 32, x: 0, y: 0, toJSON: () => ({}) }) as DOMRect
    track.dispatchEvent(pointer('pointerdown', 10))
    track.dispatchEvent(pointer('pointermove', 155))
    await nextTick()
    const bubble = host.querySelector('.effort-track__bubble')
    expect(bubble?.textContent).toContain('Deep')
    expect(bubble?.textContent).toContain('4K–8K')
    expect(bubble?.textContent).not.toContain('24K')
  })

  it('limits particle shimmer to active reasoning and disables it for reduced motion', async () => {
    const idle = await mount({ reasoningActive: false })
    await openPanel(idle.host)
    expect(idle.host.querySelector('.effort-track__particles')).toBeNull()
    app?.unmount()
    app = null

    const active = await mount({ reasoningActive: true })
    await openPanel(active.host)
    expect(active.host.querySelector('.effort-track__particles')).not.toBeNull()

    const source = readFileSync('src/components/chat/ChatEffortSlider.vue', 'utf8')
    expect(source).toContain('prefers-reduced-motion: reduce')
    expect(source).toContain('.effort-track__particles')
    expect(source).toContain('animation: none')
    expect(source).not.toContain('WebGL')
  })

  // 零档支持（契约存在但 efforts 为空）：拖动绝不能把值改成「不传」。
  it('zero declared efforts: dragging never emits, so params.effort keeps its value', async () => {
    const { host, events } = mount({ level: 'deep', contract: EMPTY })
    expect(host.querySelector('.effort-picker__trigger')?.textContent).toContain('Undeclared')
    const track = await openPanel(host)
    const thumb = host.querySelector<HTMLButtonElement>('.effort-track__thumb')!
    expect(thumb.disabled).toBe(true)
    // 零档时必须给出可读原因，而不是一个可拖的假控件。
    expect(host.querySelector('.effort-pop__hint')?.textContent).toContain('has not declared')

    track.getBoundingClientRect = () => ({ left: 0, width: 300, top: 0, height: 32, right: 300, bottom: 32, x: 0, y: 0, toJSON: () => ({}) }) as DOMRect
    track.dispatchEvent(pointer('pointerdown', 300))
    track.dispatchEvent(pointer('pointermove', 300))
    track.dispatchEvent(pointer('pointerup', 300))
    await nextTick()

    expect(events).toEqual([])
  })

  // 有档位支持时，拖到末端必须 emit 具体档位（绝不能是 undefined）。
  it('full support: dragging to the end emits a concrete level, never undefined', async () => {
    const { host, events } = mount({ level: 'off', contract: FULL })
    const track = await openPanel(host)
    track.getBoundingClientRect = () => ({ left: 0, width: 300, top: 0, height: 32, right: 300, bottom: 32, x: 0, y: 0, toJSON: () => ({}) }) as DOMRect
    track.dispatchEvent(pointer('pointerdown', 300))
    track.dispatchEvent(pointer('pointerup', 300))
    await nextTick()

    expect(events).toEqual(['max'])
    expect(events[0]).toBeDefined()
  })
})
