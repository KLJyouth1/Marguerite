// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest'
import { createApp, nextTick } from 'vue'
import { createI18n } from 'vue-i18n'
import en from '@/locales/en.json'
import SessionsLedger from './SessionsLedger.vue'
import type { SessionLedgerEntry } from '@/composables/useSessions'
import {
  forkSourceTitle,
  sessionAgentIdentity,
  sessionStatusBadge,
  sessionTerminalView,
  workspaceBadge,
} from './sessionDisplay'
import sessionInspectSource from './SessionInspectDrawer.vue?raw'
import type { SessionItem } from '@/composables/useSessions'

function sessionItem(overrides: Partial<SessionItem>): SessionItem {
  return {
    key: 'agent:main:webchat:test',
    title: 'Test chat',
    subtitle: '',
    groupLabel: 'main',
    effectiveAgentId: 'main',
    sessionKind: 'chat',
    surface: 'webchat',
    conversationKind: 'direct',
    threadLabel: '',
    channelContext: null,
    status: 'killed',
    visualStatus: 'killed',
    runStatus: 'cancelled',
    runLabel: 'Stopped after 1s',
    messageCount: 1,
    updatedAt: 1000,
    interactive: true,
    forkedFromParent: false,
    contractGaps: [],
    raw: { key: 'agent:main:webchat:test' },
    ...overrides,
  }
}

describe('sessionTerminalView', () => {
  it('renders the backend terminal status and terminalMessage when present', () => {
    const view = sessionTerminalView(sessionItem({
      runStatus: 'failed',
      live: {
        known: true,
        running: false,
        terminalStatus: 'failed',
        terminalMessage: 'HTTP 402 余额不足',
        terminalAtMs: 42,
      },
    }))

    expect(view.visible).toBe(true)
    expect(view.source).toBe('live')
    expect(view.kind).toBe('failed')
    expect(view.message).toBe('HTTP 402 余额不足')
    expect(view.atMs).toBe(42)
    expect(view.label).not.toBe('')
  })

  it('falls back to the row-level terminalStatus and failure reason', () => {
    const view = sessionTerminalView(sessionItem({
      runStatus: 'cancelled',
      raw: { key: 'agent:main:webchat:test', terminalStatus: 'cancelled' },
      failure: { code: 'TURN_NOT_CLOSED', message: '回合未正常收口' },
      finishedAtMs: 100,
    }))

    expect(view.visible).toBe(true)
    expect(view.source).toBe('session')
    expect(view.kind).toBe('cancelled')
    expect(view.message).toBe('回合未正常收口')
  })

  it('treats a closed successful attempt as a normal end', () => {
    const view = sessionTerminalView(sessionItem({
      runStatus: 'idle',
      attemptKnown: true,
      raw: { key: 'agent:main:webchat:test', lastTask: { status: 'succeeded' } },
      finishedAtMs: 200,
    }))

    expect(view.visible).toBe(true)
    expect(view.kind).toBe('completed')
    expect(view.label).toBe('Completed')
    expect(view.atMs).toBe(200)
  })

  it('reports unavailable instead of inventing completion when no terminal state exists', () => {
    const view = sessionTerminalView(sessionItem({ runStatus: 'idle' }))

    expect(view.visible).toBe(false)
    expect(view.kind).toBe('unavailable')
    expect(view.source).toBe('none')
    expect(view.label).toBe('Unavailable')
    expect(view.message).toBe('')
  })

  it('does not let a stale terminal state masquerade as the current run', () => {
    const view = sessionTerminalView(sessionItem({
      runStatus: 'running',
      live: { known: true, running: true, terminalStatus: 'failed', terminalMessage: 'stale' },
    }))

    expect(view.visible).toBe(false)
    expect(view.kind).toBe('unavailable')
  })
})

describe('SessionsLedger terminal state rendering', () => {
  const i18n = createI18n({
    legacy: false,
    locale: 'en',
    missingWarn: false,
    fallbackWarn: false,
    messages: { en },
  })

  async function render(item: SessionItem): Promise<string> {
    const el = document.createElement('div')
    document.body.appendChild(el)
    const entries: SessionLedgerEntry[] = [{ item, depth: 0, parentTitle: '' }]
    const app = createApp(SessionsLedger, {
      entries,
      agentNames: new Map<string, string>(),
      agentsLoaded: true,
      needsInputKeys: new Set<string>(),
    })
    app.use(i18n)
    app.mount(el)
    await nextTick()
    const text = el.textContent || ''
    app.unmount()
    el.remove()
    return text
  }

  it('shows a normal end instead of a blank row', async () => {
    const text = await render(sessionItem({
      runStatus: 'idle',
      attemptKnown: true,
      raw: { key: 'agent:main:webchat:test', lastTask: { status: 'succeeded' } },
    }))

    expect(text).toContain('Completed')
  })

  it('shows the backend terminalMessage for a failed run', async () => {
    const text = await render(sessionItem({
      runStatus: 'failed',
      live: {
        known: true,
        running: false,
        terminalStatus: 'failed',
        terminalMessage: 'HTTP 402 余额不足',
      },
    }))

    expect(text).toContain('HTTP 402 余额不足')
  })

  it('does not claim completion when the backend sent no terminal state', async () => {
    const text = await render(sessionItem({ runStatus: 'idle' }))

    expect(text).not.toContain('Completed')
    expect(text).not.toContain('Unavailable')
  })
})

describe('sessionStatusBadge', () => {
  it('shows the normalized stop label for cancelled sessions', () => {
    const badge = sessionStatusBadge(sessionItem({ runStatus: 'cancelled', runLabel: 'Stopped after 1s' }))

    expect(badge?.label).toBe('Stopped after 1s')
  })

  it('shows the normalized stop label for interrupted sessions', () => {
    const badge = sessionStatusBadge(sessionItem({
      runStatus: 'interrupted',
      runLabel: 'Output interrupted',
    }))

    expect(badge?.label).toBe('Output interrupted')
  })
})

describe('sessionAgentIdentity', () => {
  const agents = new Map([['main', 'Main agent']])

  it('does not report deletion while agents.list has not succeeded', () => {
    expect(sessionAgentIdentity('retired', agents, false)).toEqual({
      kind: 'raw',
      value: 'retired',
    })
  })

  it('reports a missing effective agent only after the catalog loaded', () => {
    expect(sessionAgentIdentity('retired', agents, true)).toEqual({
      kind: 'deleted',
      value: 'retired',
    })
    expect(sessionAgentIdentity('main', agents, true)).toEqual({
      kind: 'known',
      value: 'Main agent',
    })
  })
})

describe('workspaceBadge', () => {
  it('treats a bound project dir as the neutral state', () => {
    const badge = workspaceBadge({ root: 'D:\\proj', source: 'bound' })

    expect(badge.cls).toBe('is-bound')
    expect(badge.icon).toBe('folder')
  })

  it('flags both app-data fallbacks instead of rendering them neutral', () => {
    for (const source of ['app_data', 'process_cwd']) {
      const badge = workspaceBadge({ root: 'C:\\AppData', source })

      expect(badge.cls).toBe('is-unbound')
      expect(badge.icon).toBe('alertTriangle')
    }
  })

  it('flags a declared-but-missing dir distinctly from an unbound one', () => {
    const badge = workspaceBadge({ root: 'D:\\gone', source: 'missing' })

    expect(badge.cls).toBe('is-missing')
    expect(badge.icon).toBe('alertTriangle')
  })

  it('falls back to the unbound chip for an unknown source rather than claiming a binding', () => {
    const badge = workspaceBadge({ root: 'D:\\x', source: 'something_new' })

    expect(badge.cls).toBe('is-unbound')
  })

  /**
   * Guards the i18n wiring: every chip label must resolve to a real translation.
   * A missing locale key renders `sessions.inspect.*` verbatim to the user.
   */
  it('never renders a raw i18n key for any workspace state', () => {
    for (const source of ['bound', 'app_data', 'process_cwd', 'missing']) {
      const { label } = workspaceBadge({ root: 'x', source })

      expect(label.trim()).not.toBe('')
      expect(label).not.toContain('sessions.inspect')
    }
  })
})

describe('SessionInspectDrawer lifecycle labels', () => {
  it('uses localized labels instead of exposing raw RPC method names', () => {
    expect(sessionInspectSource).toContain("{{ t('cronSkills.list.resume') }}")
    expect(sessionInspectSource).toContain("{{ t('harness.detail.replay') }}")
    expect(sessionInspectSource).not.toContain('>sessions.resume</button>')
    expect(sessionInspectSource).not.toContain('>sessions.replay</button>')
  })
})

describe('forkSourceTitle', () => {
  const parent = sessionItem({ key: 'agent:main:webchat:parent', title: 'Original task' })

  it('resolves the parent title from the loaded rows', () => {
    const forked = sessionItem({ forkedFromParent: true, parentSessionKey: parent.key })

    expect(forkSourceTitle(forked, key => (key === parent.key ? parent : undefined)))
      .toBe('Original task')
  })

  it('stays empty when the parent is not in the loaded page', () => {
    const forked = sessionItem({ forkedFromParent: true, parentSessionKey: 'agent:main:webchat:elsewhere' })

    expect(forkSourceTitle(forked, () => undefined)).toBe('')
  })

  it('stays empty for rows without parent provenance', () => {
    expect(forkSourceTitle(sessionItem({}), () => parent)).toBe('')
    expect(forkSourceTitle(sessionItem({ parentSessionKey: '  ' }), () => parent)).toBe('')
  })
})
