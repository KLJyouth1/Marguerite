// @vitest-environment happy-dom

import { createApp, h, nextTick } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'
import AgentWindowSummary from './AgentWindowSummary.vue'

const mounted: Array<ReturnType<typeof createApp>> = []

interface Props {
  runningCount: number
  queuedCount: number
  approvalCount: number
  costText: string | null
  projectCount: number | null
  rootCount: number | null
  multiRootTaskCount: number | null
  ssh: { status: 'unavailable' | 'ready'; hosts: number; probed: number; ok: number } | null
  runningFilterActive: boolean
  groupByProject: boolean
}

const baseProps: Props = {
  runningCount: 0,
  queuedCount: 0,
  approvalCount: 0,
  costText: null,
  projectCount: 0,
  rootCount: 0,
  multiRootTaskCount: 0,
  ssh: { status: 'ready', hosts: 0, probed: 0, ok: 0 },
  runningFilterActive: false,
  groupByProject: true,
}

async function render(props: Partial<Props> = {}, listeners: Record<string, () => void> = {}) {
  i18n.global.locale.value = 'en'
  const root = document.createElement('div')
  document.body.appendChild(root)
  const app = createApp({
    render: () => h(AgentWindowSummary, { ...baseProps, ...props, ...listeners }),
  })
  app.use(i18n)
  app.mount(root)
  mounted.push(app)
  await nextTick()
  return root
}

afterEach(() => {
  mounted.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

describe('AgentWindowSummary', () => {
  it('renders real running counts and cost, not marketing copy', async () => {
    const root = await render({
      runningCount: 3,
      queuedCount: 2,
      approvalCount: 1,
      costText: '$1.24 today',
    })

    expect(root.textContent).toContain('One Agent window for every project')
    expect(root.textContent).toContain('3 running')
    expect(root.textContent).toContain('2 queued')
    expect(root.textContent).toContain('1 awaiting approval')
    expect(root.textContent).toContain('$1.24 today')
  })

  it('says nothing is running instead of showing a fake zero metric', async () => {
    const root = await render({ runningCount: 0 })

    expect(root.textContent).toContain('nothing running')
    expect(root.textContent).not.toContain('0 running')
  })

  it('marks unavailable project/ssh data as unavailable rather than zero', async () => {
    const root = await render({ projectCount: null, rootCount: null, multiRootTaskCount: null, ssh: null })

    expect(root.textContent).toContain('project data unavailable')
    expect(root.textContent).toContain('SSH registry unavailable')
  })

  it('reports real project, directory and multi-folder counts', async () => {
    const root = await render({ projectCount: 4, rootCount: 7, multiRootTaskCount: 2 })

    expect(root.textContent).toContain('4 projects · 7 directories · 2 tasks use multiple folders')
  })

  it('names an empty SSH registry and an unprobed one differently', async () => {
    const empty = await render({ ssh: { status: 'ready', hosts: 0, probed: 0, ok: 0 } })
    expect(empty.textContent).toContain('no hosts registered')

    const unprobed = await render({ ssh: { status: 'ready', hosts: 2, probed: 0, ok: 0 } })
    expect(unprobed.textContent).toContain('2 hosts · none probed yet')

    const probed = await render({ ssh: { status: 'ready', hosts: 2, probed: 2, ok: 1 } })
    expect(probed.textContent).toContain('1 of 2 recently reachable')
  })

  it('emits filter-running, toggle-group and open-ssh from the three rows', async () => {
    const onFilterRunning = vi.fn()
    const onToggleGroup = vi.fn()
    const onOpenSsh = vi.fn()
    const root = await render(
      { projectCount: 2, rootCount: 3, ssh: { status: 'ready', hosts: 1, probed: 0, ok: 0 } },
      { onFilterRunning, onToggleGroup, onOpenSsh },
    )

    const buttons = Array.from(root.querySelectorAll('button'))
    expect(buttons).toHaveLength(3)
    buttons[0].click()
    buttons[1].click()
    buttons[2].click()

    expect(onFilterRunning).toHaveBeenCalledTimes(1)
    expect(onToggleGroup).toHaveBeenCalledTimes(1)
    expect(onOpenSsh).toHaveBeenCalledTimes(1)
  })

  it('does not render unavailable rows as buttons', async () => {
    const root = await render({ projectCount: null, rootCount: null, multiRootTaskCount: null, ssh: null })

    expect(root.querySelectorAll('button')).toHaveLength(1)
  })
})
