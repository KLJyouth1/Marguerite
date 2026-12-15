// @vitest-environment happy-dom
import { createApp, nextTick, type App } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'

const h = vi.hoisted(() => ({
  call: null as unknown as ReturnType<typeof vi.fn>,
}))

vi.mock('@/stores/rpc', async () => {
  const { reactive } = await import('vue')
  const call = vi.fn()
  h.call = call
  return {
    useRpcStore: () => reactive({
      call,
      state: 'connected',
      isConnected: true,
      supportsMethod: () => true,
      on: () => () => {},
    }),
  }
})

import RunDiagnosticsPanel from './RunDiagnosticsPanel.vue'

let app: App<Element> | null = null
const flush = () => new Promise(resolve => setTimeout(resolve, 0))

function install(handlers: Record<string, () => unknown>) {
  h.call.mockImplementation(async (method: string) => {
    const handler = handlers[method]
    if (!handler) throw new Error(`unexpected method: ${method}`)
    return handler()
  })
}

async function mount(): Promise<HTMLElement> {
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(RunDiagnosticsPanel)
  app.use(i18n)
  app.mount(el)
  await nextTick()
  return el
}

function click(el: HTMLElement, testid: string): void {
  const node = el.querySelector<HTMLElement>(`[data-testid="${testid}"]`)
  if (!node) throw new Error(`node not found: ${testid}`)
  node.click()
}

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.clearAllMocks()
})

describe('RunDiagnosticsPanel run cards', () => {
  it('does not invoke any RPC merely by mounting, especially side-effect methods', async () => {
    install({})
    await mount()
    expect(h.call).not.toHaveBeenCalled()
  })

  it('lists cards from run.liveness.list and reads one card via run.liveness.get', async () => {
    install({
      'run.liveness.list': () => ({
        ok: true,
        total: 1,
        cards: [{
          runId: 'run-1',
          kind: 'subagent',
          state: 'stalled',
          stallCode: 'RUN_STALLED',
          silenceSeconds: 900,
          noEvidence: true,
          actions: ['terminate', 'retry', 'reassign', 'resume', 'viewTranscript'],
          evidence: { proc: 'unknown' },
        }],
      }),
      'run.liveness.get': () => ({
        ok: true,
        card: {
          runId: 'run-1',
          kind: 'subagent',
          state: 'stalled',
          badge: 'red',
          stallCode: 'RUN_STALLED',
          stallReason: 'idle=900000ms',
          silenceSeconds: 900,
          thresholdMs: 600000,
          noEvidence: true,
          isTerminal: false,
          actions: ['terminate', 'retry', 'reassign', 'resume', 'viewTranscript'],
          evidence: { proc: 'unknown' },
          retryGate: { allowed: false, code: 'tool_calls_parsed', reason: 'already executed' },
        },
      }),
    })

    const el = await mount()
    click(el, 'run-diag-cards-load')
    await flush()

    expect(h.call).toHaveBeenCalledWith('run.liveness.list', { limit: 50 })
    const row = el.querySelector('[data-testid="run-diag-card-run-1"]')!
    expect(row.textContent).toContain('RUN_STALLED')
    // 无证据必须如实标出，不得把未知渲染成「在跑」。
    expect(row.textContent).toContain(i18n.global.t('engineHealth.runDiag.runs.noEvidence'))

    click(el, 'run-diag-select-run-1')
    await flush()

    expect(h.call).toHaveBeenCalledWith('run.liveness.get', { runId: 'run-1' })
    const detail = el.querySelector('[data-testid="run-diag-detail"]')!
    expect(detail.textContent).toContain('idle=900000ms')
    expect(detail.textContent).toContain('tool_calls_parsed')
    expect(el.querySelector('[data-testid="run-diag-detail-evidence"]')?.textContent)
      .toContain('"proc":"unknown"')

    // 只暴露 run.control 真支持的动作：resume / viewTranscript 不在本 RPC 面。
    expect(el.querySelector('[data-testid="run-diag-control-terminate"]')).not.toBeNull()
    expect(el.querySelector('[data-testid="run-diag-control-retry"]')).not.toBeNull()
    expect(el.querySelector('[data-testid="run-diag-control-reassign"]')).not.toBeNull()
    expect(el.querySelector('[data-testid="run-diag-control-resume"]')).toBeNull()
    expect(el.querySelector('[data-testid="run-diag-control-viewTranscript"]')).toBeNull()
  })

  it('surfaces a ledger failure instead of rendering an empty list', async () => {
    install({
      'run.liveness.list': () => {
        const err = new Error('harness 台账不可用') as Error & { code: string }
        err.code = 'LEDGER_UNAVAILABLE'
        throw err
      },
    })

    const el = await mount()
    click(el, 'run-diag-cards-load')
    await flush()

    const error = el.querySelector('[data-testid="run-diag-cards-error"]')!
    expect(error.textContent).toContain('LEDGER_UNAVAILABLE')
    expect(error.textContent).toContain('harness 台账不可用')
    expect(el.querySelector('[data-testid="run-diag-cards-empty"]')).toBeNull()
  })

  it('sends run.control with runId/action/actor and the newRunId the backend requires', async () => {
    install({
      'run.liveness.list': () => ({
        ok: true,
        total: 1,
        cards: [{ runId: 'run-2', state: 'stalled', actions: ['retry'] }],
      }),
      'run.liveness.get': () => ({
        ok: true,
        card: { runId: 'run-2', state: 'stalled', actions: ['retry'], evidence: { proc: 'alive' } },
      }),
      'run.control': () => ({ ok: true, action: 'retry', oldRunId: 'run-2', newRunId: 'run-9' }),
    })

    const el = await mount()
    click(el, 'run-diag-cards-load')
    await flush()
    click(el, 'run-diag-select-run-2')
    await flush()

    const input = el.querySelector<HTMLInputElement>('[data-testid="run-diag-new-run-id"]')!
    input.value = 'run-9'
    input.dispatchEvent(new Event('input', { bubbles: true }))
    await nextTick()

    click(el, 'run-diag-control-retry')
    await flush()

    expect(h.call).toHaveBeenCalledWith('run.control', {
      runId: 'run-2', action: 'retry', actor: 'webui', newRunId: 'run-9',
    }, { queue: false })
    expect(el.querySelector('[data-testid="run-diag-control-result"]')?.textContent)
      .toContain('"newRunId":"run-9"')
  })

  it('shows the backend rejection when run.control refuses to record', async () => {
    install({
      'run.liveness.list': () => ({
        ok: true,
        total: 1,
        cards: [{ runId: 'run-3', state: 'stalled', actions: ['terminate'] }],
      }),
      'run.liveness.get': () => ({
        ok: true,
        card: { runId: 'run-3', state: 'stalled', actions: ['terminate'], evidence: { proc: 'alive' } },
      }),
      'run.control': () => {
        const err = new Error('该 run 已收口过（或不在台账），本次未重复 kill') as Error & { code: string }
        err.code = 'TERMINATE_NOT_CLAIMED'
        throw err
      },
    })

    const el = await mount()
    click(el, 'run-diag-cards-load')
    await flush()
    click(el, 'run-diag-select-run-3')
    await flush()
    click(el, 'run-diag-control-terminate')
    await flush()

    const error = el.querySelector('[data-testid="run-diag-control-error"]')!
    expect(error.textContent).toContain('TERMINATE_NOT_CLAIMED')
    expect(error.textContent).toContain('本次未重复 kill')
    expect(el.querySelector('[data-testid="run-diag-control-result"]')).toBeNull()
  })

  it('treats an ok:false list payload as an error, not a successful empty ledger', async () => {
    install({
      'run.liveness.list': () => ({
        ok: false,
        code: 'LEDGER_UNAVAILABLE',
        cards: [],
        message: 'harness 台账不可用',
      }),
    })

    const el = await mount()
    click(el, 'run-diag-cards-load')
    await flush()

    const error = el.querySelector('[data-testid="run-diag-cards-error"]')!
    expect(error.textContent).toContain('LEDGER_UNAVAILABLE')
    expect(error.textContent).toContain('harness 台账不可用')
    expect(el.querySelector('[data-testid="run-diag-cards-empty"]')).toBeNull()
  })

  it('does not show a rejected run.control receipt as a successful result', async () => {
    install({
      'run.liveness.list': () => ({
        ok: true,
        cards: [{ runId: 'run-4', state: 'stalled', actions: ['terminate'] }],
      }),
      'run.liveness.get': () => ({
        ok: true,
        card: { runId: 'run-4', state: 'stalled', actions: ['terminate'] },
      }),
      'run.control': () => ({
        ok: false,
        action: 'terminate',
        code: 'TERMINATE_NOT_CLAIMED',
        message: '该 run 已收口过，本次未重复 kill',
      }),
    })

    const el = await mount()
    click(el, 'run-diag-cards-load')
    await flush()
    click(el, 'run-diag-select-run-4')
    await flush()
    click(el, 'run-diag-control-terminate')
    await flush()

    const error = el.querySelector('[data-testid="run-diag-control-error"]')!
    expect(error.textContent).toContain('TERMINATE_NOT_CLAIMED')
    expect(el.querySelector('[data-testid="run-diag-control-result"]')).toBeNull()
  })
})

describe('RunDiagnosticsPanel read-only probes', () => {
  it('renders run.selfcheck counts and flags a missing E4 tool ledger', async () => {
    install({
      'run.selfcheck': () => ({
        ok: true,
        atMs: 1,
        supervisor: { intervalSecs: 30 },
        liveness: {
          available: true, unfinished: 2, running: 1, queued: 0, stalled: 1, blocked: 0,
          thresholdsMs: { modelStream: 600000, tool: 600000, subagent: 600000, shell: 600000 },
        },
        toolLedger: { harnessItemRowsTotal: 0, e4Available: false, note: 'e4_missing_ledger_empty' },
      }),
    })

    const el = await mount()
    click(el, 'run-diag-selfcheck-load')
    await flush()

    expect(h.call).toHaveBeenCalledWith('run.selfcheck', {})
    const block = el.querySelector('[data-testid="run-diag-selfcheck"]')!
    expect(block.textContent).toContain('liveness.stalled')
    expect(block.textContent).toContain('liveness.thresholdsMs.modelStream')
    expect(block.textContent).toContain('600000')
    expect(block.textContent).toContain('e4_missing_ledger_empty')
    // E4 缺失必须标 warn，不得当作健康。
    expect(block.querySelector('.run-diag__warn')?.textContent).toContain('false')
  })

  it('renders cache.stats reconciliation and marks a no-sample reading', async () => {
    install({
      'cache.stats': () => ({
        ok: true,
        reconcile: {
          identity: 'Σinput = Σcached + Σnew_content + Σcompaction_repay + Σttl_repay',
          calls: 0,
          total_input_tokens: 0,
          cached_tokens: 0,
          miss_tokens: 0,
          residual: 0,
          residual_ok: true,
          nosample: true,
          health: { band: 'unknown', coverage_pct: 0 },
        },
        frozen_prefix_tokens: 122,
        pending_repay_tokens: 0,
      }),
    })

    const el = await mount()
    click(el, 'run-diag-cache-load')
    await flush()

    expect(h.call).toHaveBeenCalledWith('cache.stats', {})
    const block = el.querySelector('[data-testid="run-diag-cache"]')!
    expect(block.textContent).toContain('frozen_prefix_tokens')
    expect(block.textContent).toContain('122')
    expect(block.querySelector('.run-diag__warn')?.textContent).toContain('true')
    // 文案必须如实：不得从这些读数吹命中率。
    expect(block.textContent).toContain(i18n.global.t('engineHealth.runDiag.cache.note'))
  })

  it('renders context.inspect tracker readings with the backend note', async () => {
    install({
      'context.inspect': () => ({
        ok: true,
        mode: 'tracker',
        frozenPrefixTokens: 122,
        capability: { model: 'claude', min_tokens: 1024 },
        note: '无请求文本入参：返回 tracker 实测读数',
      }),
    })

    const el = await mount()
    click(el, 'run-diag-context-load')
    await flush()

    expect(h.call).toHaveBeenCalledWith('context.inspect', {})
    const block = el.querySelector('[data-testid="run-diag-context"]')!
    expect(block.textContent).toContain('tracker')
    expect(block.textContent).toContain('122')
    expect(block.textContent).toContain('无请求文本入参')
  })

  it('runs kb.rebuild with scope/dryRun/budget and reads kb.rebuild.status', async () => {
    install({
      'kb.rebuild': () => ({
        scope: 'stale_only',
        dry_run: true,
        planned: 2,
        attempted: 2,
        rebuilt: ['a.md'],
        removed: [],
        failed: [],
        drifts_after: 1,
        needs_rebuild_after: 1,
        missing_after: 0,
        marker_cleared: false,
        elapsed_ms: 12,
        error: null,
      }),
      'kb.rebuild.status': () => ({
        ok: true,
        pendingDrift: true,
        markerPath: 'D:/kb/.rebuild-marker.json',
        checkpoint: { scope: 'stale_only', processed: 3 },
        lastReport: null,
        indexPath: 'D:/kb/index.json',
        autoRebuildEnabled: false,
      }),
    })

    const el = await mount()
    click(el, 'run-diag-kb-status')
    await flush()
    expect(h.call).toHaveBeenCalledWith('kb.rebuild.status', {})
    expect(el.querySelector('[data-testid="run-diag-kb"]')?.textContent).toContain('pendingDrift')

    click(el, 'run-diag-kb-start')
    await flush()
    expect(h.call).toHaveBeenCalledWith(
      'kb.rebuild', { scope: 'stale_only', dryRun: true }, { queue: false },
    )
    const kbBlock = el.querySelector('[data-testid="run-diag-kb"]')!
    expect(kbBlock.textContent).toContain('drifts_after')
    expect(kbBlock.textContent).toContain('needs_rebuild_after')
    expect(el.querySelector('[data-testid="run-diag-kb-result"]')?.textContent).toContain('a.md')
    expect(el.querySelector('[data-testid="run-diag-kb-status-result"]')?.textContent)
      .toContain('"pendingDrift": true')
  })

  it('surfaces a kb.rebuild ok:false rejection instead of pretending the rebuild ran', async () => {
    install({
      'kb.rebuild': () => ({
        ok: false,
        code: 'KB_INVALID_PARAMS',
        message: 'scope 只接受 stale_only | all（收到 "bad"）',
      }),
    })

    const el = await mount()
    click(el, 'run-diag-kb-start')
    await flush()

    const error = el.querySelector('[data-testid="run-diag-kb-error"]')!
    expect(error.textContent).toContain('KB_INVALID_PARAMS')
    expect(el.querySelector('[data-testid="run-diag-kb-result"]')).toBeNull()
  })
})
