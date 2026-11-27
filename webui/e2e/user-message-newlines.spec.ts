import { expect, test, type Page } from '@playwright/test'

const CONTROL_URL = '/control/'
const SESSION_KEY = 'agent:main:webchat:e2e-user-newlines'

async function seedMultilineUserHistory(page: Page) {
  await page.route('**/api/approvals', route => route.fulfill({
    status: 200,
    contentType: 'application/json',
    body: JSON.stringify({ pending: [] }),
  }))

  await page.routeWebSocket(/\/ws$/, ws => {
    ws.send(JSON.stringify({ type: 'event', event: 'connect.challenge', payload: {} }))
    ws.onMessage(message => {
      try {
        const frame = JSON.parse(String(message))
        if (frame?.type !== 'req') return
        if (frame.method === 'connect') {
          ws.send(JSON.stringify({
            protocol: 3,
            policy: { tick_interval_ms: 30000 },
          }))
          return
        }

        const payloads: Record<string, unknown> = {
          'agents.list': { agents: [] },
          'chat.history': {
            messages: [
              {
                role: 'user',
                text: '你好~\n我测试一下换行功能~\n你好~\n我测试一下换行功能~',
                id: 'msg-user-newlines',
                timestamp: Math.floor(Date.now() / 1000) - 60,
              },
              {
                role: 'system',
                text: '连接提示第一行\n连接提示第二行',
                id: 'msg-system-newlines',
                timestamp: Math.floor(Date.now() / 1000) - 45,
              },
              {
                role: 'error',
                text: '错误详情第一行\n错误详情第二行',
                id: 'msg-error-newlines',
                timestamp: Math.floor(Date.now() / 1000) - 30,
              },
            ],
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
      } catch {}
    })
  })
}

test('user message bubbles preserve authored line breaks', async ({ page }) => {
  await seedMultilineUserHistory(page)
  await page.goto(CONTROL_URL + 'chat?session=' + encodeURIComponent(SESSION_KEY))
  await page.waitForSelector('.status-band__chip--conn', { timeout: 10000 })

  const bubble = page.locator('.msg-user-bubble').first()
  // Playwright 的 toContainText 对期望值与实际文本**两侧**都做空白归一化
  // （playwright expect.js serializeExpectedTextValues normalizeWhiteSpace:true），
  // 期望串里的 '\n' 会被折叠成空格——旧断言实际只校验了「字还在」，换行被压扁也绿。
  // 改用 innerText 原始比对：pre-wrap 下真实渲染的换行在 innerText 里就是 '\n'。
  await expect(bubble).toBeVisible()
  await expect.poll(() => bubble.innerText()).toContain('你好~\n我测试一下换行功能~\n你好~')
  await expect(bubble).toHaveCSS('white-space', 'pre-wrap')
})

test('system and error message text preserve authored line breaks', async ({ page }) => {
  await seedMultilineUserHistory(page)
  await page.goto(CONTROL_URL + 'chat?session=' + encodeURIComponent(SESSION_KEY))
  await page.waitForSelector('.status-band__chip--conn', { timeout: 10000 })

  const systemText = page.locator('.msg-system__text').first()
  // 同上：toContainText 会归一化 '\n'，必须用 innerText 才能钉住真实换行。
  await expect(systemText).toBeVisible()
  await expect.poll(() => systemText.innerText()).toContain('连接提示第一行\n连接提示第二行')
  await expect(systemText).toHaveCSS('white-space', 'pre-wrap')

  // 0.2.23（0716efd7）把错误态原文从 `.msg-error-card__text` 改名为
  // `.msg-error-card__raw`（仍在 `<details>` 内，`white-space: pre-wrap` 保留换行）。
  const errorText = page.locator('.msg-error-card__raw').first()
  await expect(errorText).toBeAttached()
  // <details> 收起时 Chromium 的 innerText 返回空串（未渲染即无文本），
  // textContent 仍保留源文本 '\n'——换行断言改读 textContent，内容与
  // pre-wrap 断言均不变（此前注释里「innerText 回退为 textContent」不成立）。
  await expect.poll(() => errorText.evaluate((el) => el.textContent ?? ''))
    .toContain('错误详情第一行\n错误详情第二行')
  await expect(errorText).toHaveCSS('white-space', 'pre-wrap')
})
