import { test, expect, type Page } from '@playwright/test'

const CONTROL_URL = '/control/'
const FLAG_KEY = 'marguerite.logs.runTrace'

/** Bounded window for the Logs view to poll in its first line. */
const LINES_TIMEOUT_MS = 15000

async function openLogs(page: Page) {
  await page.goto(CONTROL_URL + 'logs')
  await page.waitForSelector('.status-band__chip--conn', { timeout: 10000 })
  // 芯片自 0716efd7 起为 .status-band__chip--conn；就绪态由根 .status-band 的 data-connection 表达。
  await page.waitForSelector('.status-band[data-connection="ready"] .status-band__chip--conn', { timeout: 10000 }).catch(() => {})
  // The stream polls in; wait for at least one line or the honest empty state.
  await expect(page.locator('.lg-line, .lg-display__placeholder').first())
    .toBeVisible({ timeout: 10000 })
}

async function firstLine(page: Page) {
  const lines = page.locator('.lg-line')
  // Bounded wait first: the gateway's log file is created by the Python sidecar a
  // few seconds AFTER boot (logs.tail reads pyengine's debug.log), so counting the
  // instant the placeholder appears races the view's first poll.
  await expect(lines.first())
    .toBeVisible({ timeout: LINES_TIMEOUT_MS })
    .catch(() => {})
  const count = await lines.count()
  if (count === 0) {
    // Skip as a last resort, but ANNOTATE it so the reason is visible in the
    // report instead of looking like "nothing to check". A silent skip deletes
    // every assertion below from the run — and a skip is not a pass.
    const reason =
      `The Logs view rendered no lines within ${LINES_TIMEOUT_MS}ms. ` +
      'Gateway log file (logs.tail -> pyengine debug.log) is missing or empty; ' +
      'seed a log line or fix the environment.'
    test.info().annotations.push({ type: 'skip-reason', description: reason })
    test.skip(true, reason)
  }
  return lines.first()
}

test.describe('Logs detail drawer (opt-in run trace)', () => {
  test('flag off by default: log lines stay plain divs with no detail drawer', async ({ page }) => {
    await openLogs(page)
    const line = await firstLine(page)

    // The line is a non-interactive <div> — no button role, no tabindex.
    expect(await line.evaluate(el => el.tagName)).toBe('DIV')
    await expect(line).not.toHaveAttribute('role', 'button')
    expect(await line.getAttribute('tabindex')).toBeNull()

    // Clicking does nothing: no detail drawer exists in the DOM.
    await line.click();
    await expect(page.locator('.lg-detail')).toHaveCount(0)
    await expect(page.locator('.lg-detail-overlay')).toHaveCount(0)
  })

  test('flag on: clicking a line opens a detail drawer that Escape closes', async ({ page }) => {
    // Seed the opt-in flag before the app boots, then load Logs.
    await page.addInitScript(([key]) => {
      window.localStorage.setItem(key as string, '1')
    }, [FLAG_KEY])
    await openLogs(page)
    const line = await firstLine(page)

    // Now interactive: the row carries the button affordance.
    await expect(line).toHaveAttribute('role', 'button')
    await expect(line).toHaveAttribute('tabindex', '0')

    await line.click()
    const drawer = page.locator('.lg-detail')
    await expect(drawer).toBeVisible()
    await expect(drawer).toHaveAttribute('role', 'dialog')
    await expect(drawer).toHaveAttribute('aria-modal', 'true')

    // A run-bearing line renders a RunTrace; a plain line shows the raw payload.
    // One of the two is always present.
    await expect(drawer.locator('.tool-row, .lg-detail__raw').first()).toBeVisible()

    // Focus is trapped: Tab keeps the active element inside the drawer.
    await page.keyboard.press('Tab')
    const active = await page.evaluate(() => {
      const d = document.querySelector('.lg-detail')
      return !!(d && document.activeElement && d.contains(document.activeElement))
    })
    expect(active).toBe(true)

    await page.keyboard.press('Escape')
    await expect(page.locator('.lg-detail')).toHaveCount(0)
  })

  test('flag on: a non-run line shows the raw payload fallback', async ({ page }) => {
    const rawLine = 'plain gateway line without tool calls'
    let tailCalls = 0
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
        const payload = frame.method === 'logs.tail'
          ? {
              lines: tailCalls === 0
                ? [{ level: 'INFO', message: rawLine, raw: rawLine }]
                : [],
              cursor: tailCalls + 1,
            }
          : {}
        if (frame.method === 'logs.tail') tailCalls += 1
        ws.send(JSON.stringify({ type: 'res', id: frame.id, ok: true, payload }))
      })
    })
    await page.addInitScript(([key]) => {
      window.localStorage.setItem(key as string, '1')
    }, [FLAG_KEY])
    await openLogs(page)

    await page.locator('.lg-line').first().click()
    const drawer = page.locator('.lg-detail')
    await expect(drawer).toBeVisible()
    await expect(drawer.locator('.tool-row')).toHaveCount(0)
    await expect(drawer.locator('.lg-detail__raw')).toHaveText(rawLine)

    await page.keyboard.press('Escape')
    await expect(page.locator('.lg-detail')).toHaveCount(0)
  })
})
