import { test, expect, type Page } from '@playwright/test'

const CONTROL_URL = '/control/'

/**
 * Rewrite selected JSON-RPC responses in flight.
 *
 * `rewrite` returns a replacement response object or `null` to let the real
 * gateway response through. This keeps the page on the real WS transport while
 * simulating a backend failure for exactly one method.
 */
async function rewriteRpc(
  page: Page,
  method: string,
  rewrite: (frame: Record<string, unknown>) => Record<string, unknown> | null,
) {
  await page.routeWebSocket(/\/ws$/, ws => {
    const server = ws.connectToServer()
    const requestIds = new Set<string>()
    ws.onMessage(message => {
      try {
        const frame = JSON.parse(String(message))
        if (frame?.type === 'req' && frame.method === method) requestIds.add(String(frame.id))
      } catch {}
      server.send(message)
    })
    server.onMessage(message => {
      try {
        const frame = JSON.parse(String(message))
        if (frame?.type === 'res' && requestIds.has(String(frame.id))) {
          requestIds.delete(String(frame.id))
          const replacement = rewrite(frame)
          if (replacement) {
            ws.send(JSON.stringify(replacement))
            return
          }
        }
      } catch {}
      ws.send(message)
    })
  })
}

const seededSession = {
  key: 'agent:main:webchat:e2e-delete-failure',
  title: 'E2E delete failure session',
  updated_at: 1_760_000_000_000,
  message_count: 1,
  agent_id: 'main',
}

test.describe('Silent failure regressions', () => {
  test('miniapp scaffold backend 500 raises a readable danger toast', async ({ page }) => {
    await rewriteRpc(page, 'miniapp.scaffold', frame => ({
      ...frame,
      ok: false,
      error: { code: 'INTERNAL', message: 'backend exploded: HTTP 500' },
    }))
    await page.goto(CONTROL_URL + 'miniapp')
    await page.waitForSelector('[data-testid="miniapp-brief"]', { timeout: 10000 })

    await page.locator('[data-testid="miniapp-brief"]').fill('生成一个待办清单')
    await page.locator('.control-stage__actions .btn--primary').first().click()

    const toast = page.getByTestId('toast').filter({ hasText: 'backend exploded: HTTP 500' })
    await expect(toast).toBeVisible()
    await expect(toast).toHaveClass(/toast--danger/)
    // 文案必须带可读原因（不是只有一句“失败”）。
    await expect(toast).toContainText('backend exploded: HTTP 500')
  })

  test('session delete failure is surfaced instead of silently swallowed', async ({ page }) => {
    await page.routeWebSocket(/\/ws$/, ws => {
      const server = ws.connectToServer()
      const listIds = new Set<string>()
      const deleteIds = new Set<string>()
      ws.onMessage(message => {
        try {
          const frame = JSON.parse(String(message))
          if (frame?.type === 'req') {
            if (frame.method === 'sessions.list') listIds.add(String(frame.id))
            if (frame.method === 'sessions.delete') deleteIds.add(String(frame.id))
          }
        } catch {}
        server.send(message)
      })
      server.onMessage(message => {
        try {
          const frame = JSON.parse(String(message))
          if (frame?.type === 'res' && listIds.has(String(frame.id))) {
            listIds.delete(String(frame.id))
            frame.ok = true
            delete frame.error
            frame.payload = { sessions: [seededSession] }
            ws.send(JSON.stringify(frame))
            return
          }
          if (frame?.type === 'res' && deleteIds.has(String(frame.id))) {
            deleteIds.delete(String(frame.id))
            // 传输成功、业务失败：这正是旧代码 console.warn 后静默返回的分支。
            frame.ok = true
            delete frame.error
            frame.payload = { ok: false, error: 'database is locked by another process' }
            ws.send(JSON.stringify(frame))
            return
          }
        } catch {}
        ws.send(message)
      })
    })

    await page.goto(CONTROL_URL + 'sessions')
    await page.waitForSelector('.sessions-stage', { timeout: 10000 })

    const row = page.locator('.hub-row').first()
    await expect(row).toBeVisible({ timeout: 10000 })
    await row.getByRole('button', { name: /Delete session/i }).click()
    await page.locator('.modal__primary').click()

    const toast = page.getByTestId('toast').filter({ hasText: 'database is locked by another process' })
    await expect(toast).toBeVisible()
    await expect(toast).toHaveClass(/toast--danger/)
    await expect(toast).toContainText('database is locked by another process')
    // 列表不能被“乐观删除”：失败后行仍在。
    await expect(page.locator('.hub-row')).toContainText('E2E delete failure session')
  })
})
