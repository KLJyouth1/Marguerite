import { expect, test, type Page } from '@playwright/test'

const authToken = process.env.MARGUERITE_TEST_WS_TOKEN || ''
const sessionKey = 'agent:main:webchat:desktop-float-e2e'

test.beforeEach(async ({ page }) => {
  await page.addInitScript((token) => {
    if (token) sessionStorage.setItem('marguerite.wsToken', token)
    localStorage.setItem('marguerite-boot-orchestra-seen', '1')
    localStorage.setItem('marguerite-boot-splash-seen', '1')
    window.MargueriteDesktop = {
      getGatewayStatus: async () => ({ running: true, port: 18911, url: 'http://127.0.0.1:18911' }),
      getOsLocale: async () => 'en-US',
    }
  }, authToken)
  await page.route('**/api/approvals', route => route.fulfill({ status: 200, contentType: 'application/json', body: '{"pending":[]}' }))
})

async function mockRpc(page: Page) {
  await page.routeWebSocket(/\/ws$/, ws => {
    ws.send(JSON.stringify({ type: 'event', event: 'connect.challenge', payload: {} }))
    ws.onMessage(message => {
      try {
        const frame = JSON.parse(String(message))
        if (frame?.type !== 'req') return
        if (frame.method === 'connect') {
          ws.send(JSON.stringify({ protocol: 3, policy: { tick_interval_ms: 30000 } }))
          return
        }
        if (frame.method === 'chat.send') {
          ws.send(JSON.stringify({ type: 'res', id: frame.id, ok: false, error: { code: 'TEMPORARY_OUTAGE', message: 'temporary outage', retryable: true } }))
          return
        }
        const payloads: Record<string, unknown> = {
          'agents.list': { agents: [] },
          'commands.list_for_surface': { commands: [] },
          'config.get': { permissions: {}, skills: {} },
          'sessions.list': { sessions: [{ key: sessionKey, title: 'Desktop task' }], has_more: false },
          'usage.status': { sessions: [] },
          'taskBall.createTask': { session: sessionKey },
          'chat.history': { messages: [], has_more: false },
        }
        ws.send(JSON.stringify({ type: 'res', id: frame.id, ok: true, payload: payloads[String(frame.method)] ?? {} }))
      } catch {}
    })
  })
}

test('conversation float explains the required title before creation', async ({ page }) => {
  await mockRpc(page)
  await page.goto('/control/conversation-float', { waitUntil: 'domcontentloaded' })
  await expect(page.getByTestId('conv-float-create-submit')).toBeDisabled()
  await expect(page.getByTestId('conv-float-create-submit')).toHaveAttribute('title', /title is required/i)
})

test('conversation float restores an unaccepted draft without a duplicate user bubble', async ({ page }) => {
  await mockRpc(page)
  await page.goto('/control/conversation-float', { waitUntil: 'domcontentloaded' })
  await page.getByTestId('conv-float-title').fill('Desktop task')
  await page.getByTestId('conv-float-prompt').fill('Initial request')
  await page.getByTestId('conv-float-create-submit').click()
  await expect(page.getByTestId('conv-float-thread')).toBeVisible()
  const text = 'Preserve this draft after a failed send'
  await page.getByTestId('conv-float-input').fill(text)
  await page.getByTestId('conv-float-send').click()
  await expect(page.getByTestId('conv-float-error')).toContainText('temporary outage')
  await expect(page.getByTestId('conv-float-input')).toHaveValue(text)
  await expect(page.getByTestId('conv-float-thread')).not.toContainText(text)
  await page.screenshot({ path: test.info().outputPath('conversation-float-send-failure-recovery.png') })
})
