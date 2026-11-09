import { test, expect } from '@playwright/test'

const CONTROL_URL = '/control/'
const LIVE = process.env.OPENSQUILLA_E2E_LIVE === '1'

test.describe('Inline citation pills', () => {
  test('idle chat renders no citation pills or sources row', async ({ page }) => {
    await page.goto(CONTROL_URL + 'chat/new')
    await page.waitForSelector('.status-band__chip--conn', { timeout: 10000 })

    await expect(page.locator('.citation-pill')).toHaveCount(0)
    await expect(page.locator('.sources-row')).toHaveCount(0)
  })

  test('only [n] markers that map to a real source become pills', async ({ page }) => {
    const sources = [
      { sourceId: 1, url: 'https://a.example/1', title: 'One', domain: 'a.example' },
      { sourceId: 2, url: 'https://b.example/2', title: 'Two', domain: 'b.example' },
      { sourceId: 3, url: 'https://c.example/3', title: 'Three', domain: 'c.example' },
    ]
    await page.route('**/api/approvals', route => route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ pending: [] }),
    }))
    await page.routeWebSocket(/\/ws$/, ws => {
      ws.send(JSON.stringify({ type: 'event', event: 'connect.challenge', payload: {} }))
      ws.onMessage(message => {
        let frame: Record<string, unknown>
        try {
          frame = JSON.parse(String(message)) as Record<string, unknown>
        } catch {
          return
        }
        if (frame.type !== 'req') return
        if (frame.method === 'connect') {
          ws.send(JSON.stringify({ protocol: 3, policy: { tick_interval_ms: 30000 } }))
          return
        }
        const payloads: Record<string, unknown> = {
          'agents.list': { agents: [] },
          'chat.history': {
            messages: [{
              role: 'assistant',
              text: 'Solar grew [2] and wind [5].',
              id: 'msg-citation-mapping',
              timestamp: Math.floor(Date.now() / 1000) - 30,
              tool_calls: [{
                tool_use_id: 'tool-citation-mapping',
                name: 'web_search',
                input: { query: 'citation mapping' },
                sources,
                result: JSON.stringify({ ok: true, results: sources }),
                status: 'success',
              }],
            }],
            has_more: false,
          },
          'commands.list_for_surface': { commands: [] },
          'config.get': {
            squilla_router: { enabled: false, rollout_phase: 'observe', tiers: {} },
            permissions: {},
            skills: {},
          },
          'sessions.list': { sessions: [], has_more: false },
          'sessions.messages.subscribe': {
            subscribed: true,
            replay_complete: true,
            current_stream_seq: 0,
            run_status: 'idle',
          },
          'usage.status': { sessions: [] },
        }
        ws.send(JSON.stringify({
          type: 'res',
          id: frame.id,
          ok: true,
          payload: payloads[String(frame.method)] ?? {},
        }))
      })
    })

    await page.goto(CONTROL_URL + 'chat?session=' + encodeURIComponent('agent:main:webchat:e2ecitations'))
    await page.waitForSelector('.status-band__chip--conn', { timeout: 10000 })

    const markdown = page.locator('.msg-ai-text').first()
    await expect(markdown).toContainText('Solar grew')
    await expect(page.locator('.sources-row__count')).toHaveText('3')
    const pills = markdown.locator('.citation-pill')
    await expect(pills).toHaveCount(1)
    await expect(pills.first()).toHaveAttribute('data-citation', '2')
    await expect(pills.first()).toHaveAttribute('aria-label', 'Jump to source 2: Two')
    await expect(markdown).toContainText('[5]')
    await expect(markdown.locator('[data-citation="5"]')).toHaveCount(0)

    await pills.first().click()
    await expect(page.locator('.sources-row__toggle')).toHaveAttribute('aria-expanded', 'true')
    await expect(page.locator('[data-source-id="2"]')).toBeVisible()
  })

  test('rendered citation pills only ever target real sources', async ({ page }) => {
    test.skip(!LIVE, 'Live gateway test; set OPENSQUILLA_E2E_LIVE=1 to run.')
    test.setTimeout(240000)

    await page.goto(CONTROL_URL + 'chat/new')
    await page.waitForSelector('.status-band__chip--conn', { timeout: 10000 })

    const textarea = page.locator('.chat-textarea')
    await textarea.fill('Use your web search tool to find one recent headline about renewable energy, then answer in one sentence and cite the source inline as [1].')
    await page.locator('.chat-send-btn[aria-label="Send"]').click()

    // The turn runs and completes.
    const ribbon = page.locator('.stream-activity')
    await expect(ribbon).toBeVisible({ timeout: 30000 })
    await expect(ribbon).toHaveCount(0, { timeout: 180000 })

    await assertCitationInvariant(page)

    // The invariant survives a reload through the history render path. Absence of
    // pills is acceptable both times — the model may not cite.
    await page.reload()
    await page.waitForSelector('.status-band__chip--conn', { timeout: 10000 })
    await page.waitForTimeout(500)
    await assertCitationInvariant(page)
  })
})

// Invariant: every rendered pill points at a real numbered source, and
// activating one opens the paired row and brings the matching item into view.
// Pills are optional — the model may emit none — so we assert only over pills
// that exist.
async function assertCitationInvariant(page: import('@playwright/test').Page) {
  const message = page.locator('.msg-ai').filter({ has: page.locator('.sources-row') }).first()
  const pills = message.locator('.citation-pill')
  const pillCount = await pills.count()
  if (pillCount === 0) return

  const sourceCount = await message.locator('.sources-row__item, [data-source-id]').count()
  for (let i = 0; i < pillCount; i++) {
    const raw = await pills.nth(i).getAttribute('data-citation')
    expect(raw).toMatch(/^[0-9]+$/)
    const n = Number(raw)
    expect(n).toBeGreaterThanOrEqual(1)
    expect(n).toBeLessThanOrEqual(sourceCount)
  }

  // Activating the first pill opens the row and reveals its target source.
  const first = pills.first()
  const target = Number(await first.getAttribute('data-citation'))
  await first.click()
  const toggle = message.locator('.sources-row__toggle')
  await expect(toggle).toHaveAttribute('aria-expanded', 'true')
  const item = message.locator(`[data-source-id="${target}"]`)
  await expect(item).toBeVisible()
}
