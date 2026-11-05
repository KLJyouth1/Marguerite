// @vitest-environment happy-dom
/**
 * 工作证据条组件：零证据不渲染、计数照实显示、失败 tone 为 danger、
 * 只有压缩状态带 aria-live（避免每次计数 tick 都刷屏）。
 */
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { afterEach, describe, expect, it } from 'vitest'
import WorkEvidenceStrip from './WorkEvidenceStrip.vue'

const i18n = createI18n({
  legacy: false,
  locale: 'en',
  missingWarn: false,
  fallbackWarn: false,
  messages: {
    en: {
      chat: {
        workEvidence: {
          steps: '{count} steps',
          failures: '{count} failed',
          tools: '{count} tools running',
          context: '{count}% context',
          compacting: 'Compacting context',
        },
      },
    },
  },
})

let app: App<Element> | null = null

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
})

async function mount(props: Record<string, unknown>): Promise<HTMLElement> {
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(WorkEvidenceStrip, props)
  app.use(i18n)
  app.mount(el)
  await nextTick()
  return el
}

function byTestId(el: HTMLElement, id: string): HTMLElement | null {
  return el.querySelector<HTMLElement>(`[data-testid="${id}"]`)
}

describe('WorkEvidenceStrip', () => {
  it('renders nothing when there is no evidence', async () => {
    const el = await mount({ stepCount: 0, failureCount: 0, activeToolCount: 0, phase: 'idle' })
    expect(byTestId(el, 'work-evidence')).toBeNull()
  })

  it('renders the step count as a readable fact line', async () => {
    const el = await mount({ stepCount: 4, phase: 'execute' })
    const strip = byTestId(el, 'work-evidence')
    expect(strip).not.toBeNull()
    const steps = byTestId(el, 'work-evidence-steps')
    expect(steps).not.toBeNull()
    expect(steps!.textContent).toContain('4 steps')
  })

  it('renders failures with the danger tone', async () => {
    const el = await mount({ stepCount: 3, failureCount: 2 })
    const failures = byTestId(el, 'work-evidence-failures')
    expect(failures).not.toBeNull()
    expect(failures!.getAttribute('data-tone')).toBe('danger')
    expect(failures!.textContent).toContain('2 failed')
  })

  it('announces compaction through a polite status region', async () => {
    const el = await mount({ compacting: true })
    const strip = byTestId(el, 'work-evidence')
    expect(strip).not.toBeNull()
    const compacting = byTestId(el, 'work-evidence-compacting')
    expect(compacting).not.toBeNull()
    expect(compacting!.getAttribute('role')).toBe('status')
    expect(compacting!.getAttribute('aria-live')).toBe('polite')
    expect(compacting!.textContent).toContain('Compacting context')
    // 计数没有 live region：其余状态不该重复播报。
    expect(byTestId(el, 'work-evidence-steps')).toBeNull()
  })
})
