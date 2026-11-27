import { readFileSync } from 'node:fs'

import { describe, expect, it } from 'vitest'
import compactionEventSource from '../components/chat/CompactionEvent.vue?raw'
import chatViewSource from './ChatView.vue?raw'
// context.compact / context.rollback 的动作已随状态层抽出到
// views/chat/useChatUsageActions.ts；断言目标跟着实现走，判据不变。
import usageActionsSource from './chat/useChatUsageActions.ts?raw'

const chatViewStyles = readFileSync(
  new URL('../styles/chat-view.css', import.meta.url),
  'utf8',
)

describe('compaction maintenance presentation', () => {
  it('renders one neutral transcript event without a fabricated progress surface', () => {
    expect(chatViewSource).toContain('class="chat-compaction-event"')
    expect(chatViewSource).toContain('data-testid="compaction-event"')
    expect(chatViewSource).toContain('data-placement="turn-boundary"')
    expect(chatViewSource).not.toContain('class="chat-compact-status"')
    expect(chatViewSource).not.toContain('role="progressbar"')
    expect(chatViewStyles).not.toContain('.chat-compact-status__gauge')
    expect(chatViewStyles).not.toContain('compactGaugeIndeterminate')
  })

  it('context.rollback 只在 rolled_back=true 时提示成功，并展示无快照原因', () => {
    const start = usageActionsSource.indexOf('async function requestContextRollback')
    const end = usageActionsSource.indexOf('watch(compactStatus', start)
    const body = usageActionsSource.slice(start, end)

    expect(start).toBeGreaterThan(-1)
    expect(end).toBeGreaterThan(start)
    expect(body).toContain('rolled_back?: boolean')
    expect(body).toContain('message?: string')
    expect(body).toContain("if (res?.rolled_back !== true)")
    expect(body).toContain('res?.error || res?.message')
  })

  it('uses only a small running marker and respects reduced motion', () => {
    // The transcript event is rendered through ChatMessageList, outside
    // ChatView's scoped-style boundary, so the component must own these rules.
    expect(compactionEventSource).toContain('<style scoped>')
    expect(compactionEventSource).toMatch(
      /\.chat-compaction-event\s*\{[^}]*min-height:\s*1\.75rem[^}]*font-size:\s*var\(--fs-xs\)/s,
    )
    expect(compactionEventSource).toMatch(
      /\.chat-compaction-event--running \.chat-compaction-event__marker\s*\{[^}]*animation:\s*compactionEventSpin/s,
    )
    expect(compactionEventSource).toMatch(/prefers-reduced-motion:\s*reduce[\s\S]*chat-compaction-event--running[\s\S]*animation:\s*none/)
    expect(compactionEventSource).not.toMatch(/\.chat-compaction-event\s*\{[^}]*box-shadow/s)
  })
})
