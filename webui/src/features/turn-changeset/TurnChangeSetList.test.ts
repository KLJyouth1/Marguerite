// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest'
import { createApp, h, nextTick, type App } from 'vue'
import i18n from '@/i18n'
import TurnChangeSetList from './TurnChangeSetList.vue'
import type { ChangeSetEntry } from './model'

const apps: App<Element>[] = []

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

function entry(overrides: Partial<ChangeSetEntry> = {}): ChangeSetEntry {
  return {
    id: 'file:src/a.ts:1001',
    kind: 'file',
    op: 'modify',
    path: 'src/a.ts',
    added: 2,
    removed: 1,
    size: null,
    evidence: { source: 'sessions.fileChanges', tool: 'edit_file', ts: 1001 },
    revertable: true,
    ...overrides,
  }
}

async function mountList(props: Record<string, unknown> = {}) {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp({
    render: () => h(TurnChangeSetList, {
      entries: [],
      summary: { files: 0, artifacts: 0, config: 0, added: 0, removed: 0 },
      state: 'empty',
      canRevert: false,
      reverting: false,
      failures: [],
      ...props,
    }),
  })
  app.use(i18n)
  app.mount(host)
  apps.push(app)
  await nextTick()
  return host
}

describe('TurnChangeSetList', () => {
  it('renders the explicit no-change line for an empty turn', async () => {
    const host = await mountList()
    expect(host.querySelector('[data-testid="turn-changeset-empty"]')?.textContent)
      .toContain(i18n.global.t('chat.turnChangeset.empty'))
  })

  it('shows rows only after expanding; default is collapsed', async () => {
    const host = await mountList({
      entries: [entry()],
      summary: { files: 1, artifacts: 0, config: 0, added: 2, removed: 1 },
      state: 'list',
      canRevert: true,
    })
    expect(host.querySelectorAll('[data-testid="turn-changeset-row"]')).toHaveLength(0)
    host.querySelector<HTMLButtonElement>('[data-testid="turn-changeset-toggle"]')?.click()
    await nextTick()
    expect(host.querySelectorAll('[data-testid="turn-changeset-row"]')).toHaveLength(1)
    expect(host.querySelector('[data-testid="turn-changeset-row"]')?.getAttribute('data-source'))
      .toBe('sessions.fileChanges')
  })

  it('marks artifact-only entries as not revertable instead of showing a fake button', async () => {
    const artifact = entry({
      id: 'artifact:out/report.pdf:1002',
      kind: 'artifact',
      op: 'create',
      path: 'out/report.pdf',
      added: null,
      removed: null,
      size: 4096,
      evidence: { source: 'artifacts.list', ts: 1002, version: 'abc1234567' },
      revertable: false,
    })
    const host = await mountList({
      entries: [artifact],
      summary: { files: 0, artifacts: 1, config: 0, added: 0, removed: 0 },
      state: 'list',
      canRevert: true,
    })
    host.querySelector<HTMLButtonElement>('[data-testid="turn-changeset-toggle"]')?.click()
    await nextTick()
    expect(host.querySelector('[data-testid="turn-changeset-artifact-lock"]')).not.toBeNull()
    expect(host.querySelector('[data-testid="turn-changeset-revert-row"]')).toBeNull()
  })

  it('requires two-step confirmation before emitting a revert', async () => {
    const emitted: Array<string[] | undefined> = []
    const host = await mountList({
      entries: [entry()],
      summary: { files: 1, artifacts: 0, config: 0, added: 2, removed: 1 },
      state: 'list',
      canRevert: true,
      onRevert: (paths?: string[]) => emitted.push(paths),
    })
    host.querySelector<HTMLButtonElement>('[data-testid="turn-changeset-revert"]')?.click()
    await nextTick()
    expect(emitted).toHaveLength(0)
    expect(host.textContent).toContain(i18n.global.t('chat.turnChanges.confirmHint'))
    host.querySelector<HTMLButtonElement>('[data-testid="turn-changeset-confirm"]')?.click()
    await nextTick()
    expect(emitted).toEqual([undefined])
  })

  it('shows an honest limitation when the turn window is missing', async () => {
    const host = await mountList({ state: 'unscoped' })
    expect(host.querySelector('[data-testid="turn-changeset-unscoped"]')?.textContent)
      .toContain(i18n.global.t('chat.turnChangeset.unscoped'))
  })
})
