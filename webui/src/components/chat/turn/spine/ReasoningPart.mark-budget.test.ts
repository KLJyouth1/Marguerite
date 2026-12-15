// @vitest-environment happy-dom
//
// 量子标的实例预算（LOGO.md §3 / 设计稿 §五：一个视图最多 1 个 live）。
//
// 本轮流式时 live 实例归顶行（角色行），脊上的思考行必须走静态帧 —— 但**文案**
// 仍然是流式口径（「正在思考 · Ns」）。两者必须能分开，所以这里锁的是
// `markActive` 这条线：它只决定标动不动，不许顺手改掉 `live` 的文案语义。
import { createApp, h, nextTick } from 'vue'
import { createI18n } from 'vue-i18n'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const markProps = vi.hoisted(() => [] as Array<Record<string, unknown>>)

vi.mock('@/utils/browser', () => ({ copyTextWithFallback: vi.fn(async () => undefined) }))
vi.mock('@/components/chat/parts/ThinkingMark.vue', () => ({
  default: {
    name: 'ThinkingMarkStub',
    props: ['live', 'paused', 'label'],
    setup(props: Record<string, unknown>) {
      markProps.push({ ...props })
      return () => h('i', { 'data-mark': 'stub' })
    },
  },
}))

import ReasoningPart from './ReasoningPart.vue'
import type { ChatPart } from '@/types/parts'

type ReasoningChatPart = Extract<ChatPart, { type: 'reasoning' }>

const mountedApps: ReturnType<typeof createApp>[] = []

const i18n = createI18n({
  legacy: false,
  locale: 'en',
  messages: {
    en: {
      chat: {
        thinkingForSeconds: 'Thinking · {seconds}s',
        thoughtProcess: 'Thought process',
        thoughtForSeconds: 'Thought for {seconds}s',
        thoughtForMinutes: 'Thought for {minutes}m {seconds}s',
        reasoning: {
          metrics: '{chars} chars',
          metricsBlocks: '{chars} chars · {blocks} blocks',
          copy: 'Copy reasoning',
          copied: 'Copied',
        },
      },
    },
  },
})

function part(text: string, seconds: number): ReasoningChatPart {
  return { type: 'reasoning', key: `reasoning:${seconds}`, text, seconds }
}

function mount(props: {
  part: ReasoningChatPart
  embedded?: boolean
  live?: boolean
  nested?: boolean
  hideSummary?: boolean
  markActive?: boolean
}) {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp({ render: () => h(ReasoningPart, props) })
  mountedApps.push(app)
  app.use(i18n)
  app.mount(host)
  return host
}

/** 最近一次渲染给量子标的 props（目标库是 ES2020，没有 Array.prototype.at）。 */
function lastMark(): Record<string, unknown> | undefined {
  return markProps[markProps.length - 1]
}

beforeEach(() => {
  document.body.innerHTML = ''
  markProps.length = 0
})

afterEach(() => {
  while (mountedApps.length) mountedApps.pop()?.unmount()
  document.body.innerHTML = ''
})

describe('ReasoningPart —— 量子标实例预算', () => {
  it('流式 + 默认：标可以 live，文案是流式口径', async () => {
    const host = mount({ part: part('Checked the evidence.', 7), live: true })
    await nextTick()
    expect(lastMark()?.live).toBe(true)
    expect(host.textContent).toContain('Thinking · 7s')
  })

  it('流式 + markActive=false：标走静态帧，文案仍然是流式口径', async () => {
    const host = mount({ part: part('Checked the evidence.', 7), live: true, markActive: false })
    await nextTick()
    expect(lastMark()?.live).toBe(false)
    // 文案不许跟着降级成「思考了 7 秒」——那会把「正在想」说成「想完了」。
    expect(host.textContent).toContain('Thinking · 7s')
  })

  it('已收口：标静态，文案是收口口径（markActive 不改变它）', async () => {
    const host = mount({ part: part('Checked the evidence.', 7) })
    await nextTick()
    expect(lastMark()?.live).toBe(false)
    expect(host.textContent).toContain('Thought for 7s')
  })

  it('embedded 形态同样遵守预算', async () => {
    mount({ part: part('Checked the evidence.', 7), live: true, embedded: true, markActive: false })
    await nextTick()
    expect(lastMark()?.live).toBe(false)
  })
})
