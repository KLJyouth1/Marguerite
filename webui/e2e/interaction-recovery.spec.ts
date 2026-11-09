import { expect, test, type Page } from '@playwright/test'

const authToken = process.env.MARGUERITE_TEST_WS_TOKEN || ''

test.beforeEach(async ({ page }) => {
  if (!authToken) return
  await page.addInitScript((token) => {
    sessionStorage.setItem('marguerite.wsToken', token)
    localStorage.setItem('marguerite-boot-orchestra-seen', '1')
    localStorage.setItem('marguerite-boot-splash-seen', '1')
  }, authToken)
})

type RpcHandler = (method: string, params: Record<string, unknown>) => unknown

async function mockRpc(page: Page, handler: RpcHandler) {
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
          ws.send(JSON.stringify({ protocol: 3, policy: { tick_interval_ms: 30000 } }))
          return
        }
        const payload = handler(String(frame.method), frame.params || {})
        if (payload instanceof Error) {
          ws.send(JSON.stringify({
            type: 'res', id: frame.id, ok: false,
            error: { code: 'TEMPORARY_OUTAGE', message: payload.message, retryable: true },
          }))
          return
        }
        const shellPayloads: Record<string, unknown> = {
          'agents.list': { agents: [] },
          'commands.list_for_surface': { commands: [] },
          'config.get': { permissions: {}, skills: {} },
          'sessions.list': { sessions: [], has_more: false },
          'usage.status': { sessions: [] },
        }
        ws.send(JSON.stringify({
          type: 'res', id: frame.id, ok: true,
          payload: payload ?? shellPayloads[String(frame.method)] ?? {},
        }))
      } catch {}
    })
  })
}

test('graph supports keyboard selection and confirms project deletion', async ({ page }) => {
  let deleteCalls = 0
  await mockRpc(page, (method) => {
    if (method === 'kb.graph.view') {
      return {
        nodes: [{ id: 'Alpha', degree: 2 }, { id: 'Beta', degree: 1 }],
        edges: [{ from: 'Alpha', to: 'Beta', kind: 'uses', weight: 1 }],
        entity_count: 2,
        edge_count: 1,
      }
    }
    if (method === 'kb.graph.related') return { related: ['Beta'] }
    if (method === 'graph.project.list') return { items: [{ key: 'p1', project: 'D:/demo', nodes: 1, edges: 0 }], total: 1 }
    if (method === 'graph.project.view') return { ok: true, project: 'D:/demo', nodes: [{ id: 'Alpha', kind: 'file' }], edges: [] }
    if (method === 'graph.project.delete') { deleteCalls += 1; return { ok: true } }
    return undefined
  })
  await page.goto('/control/graph', { waitUntil: 'domcontentloaded' })
  const node = page.locator('.graph-node').first()
  await node.focus()
  await page.keyboard.press('Enter')
  await expect(page.locator('.graph-detail__name')).toHaveText('Alpha')
  await page.locator('.graph-detail__tag').first().focus()
  await page.keyboard.press('Enter')
  await expect(page.locator('.graph-detail__name')).toHaveText('Beta')

  await page.locator('.graph-project__saved-row button').first().click()
  await expect(page.locator('.graph-project__graph')).toBeVisible()
  await page.locator('.graph-project__row button').nth(2).click()
  const dialog = page.getByRole('dialog', { name: /confirm delete|确认删除/i })
  await expect(dialog).toBeVisible()
  await expect(dialog).toContainText('D:/demo')
  await dialog.locator('.modal__footer button').first().click()
  await expect(page.locator('.graph-project__graph')).toBeVisible()
  expect(deleteCalls).toBe(0)
  await page.screenshot({ path: test.info().outputPath('graph-after-cancel.png') })
})

test('knowledge retries a failed list and paginates 25 pages', async ({ page }) => {
  let attempts = 0
  const pages = Array.from({ length: 25 }, (_, index) => ({ id: `p${index + 1}`, title: `Page ${index + 1}`, tags: [] }))
  await mockRpc(page, (method) => {
    if (method === 'pages.list') {
      attempts += 1
      return attempts === 1 ? new Error('temporary outage') : { pages }
    }
    return undefined
  })
  await page.goto('/control/knowledge')
  await page.locator('.error-state__retry').click()
  const allSection = page.locator('section.kb-card').last()
  await expect(allSection.locator('li')).toHaveCount(20)
  expect(attempts).toBe(2)
  await allSection.getByRole('button', { name: /load more|加载更多/i }).click()
  await expect(allSection.locator('li')).toHaveCount(25)
  await expect(allSection.getByRole('button', { name: /load more|加载更多/i })).toHaveCount(0)
  await page.screenshot({ path: test.info().outputPath('knowledge-after-pagination.png') })
})
