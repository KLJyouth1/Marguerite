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
  await page.route('**/api/approvals', route => route.fulfill({ status: 200, contentType: 'application/json', body: '{"pending":[]}' }))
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
        const shellPayloads: Record<string, unknown> = {
          'agents.list': { agents: [] },
          'commands.list_for_surface': { commands: [] },
          'config.get': { permissions: {}, skills: {} },
          'sessions.list': { sessions: [], has_more: false },
          'usage.status': { sessions: [] },
        }
        ws.send(JSON.stringify({ type: 'res', id: frame.id, ok: true, payload: payload ?? shellPayloads[String(frame.method)] ?? {} }))
      } catch {}
    })
  })
}

test('mcp explains why probe and plugin calls are disabled', async ({ page }) => {
  await mockRpc(page, (method) => {
    if (method === 'mcp.servers.list') return { ok: true, servers: [] }
    if (method === 'plugins.mcp.list') return { plugins: [] }
    return undefined
  })
  await page.goto('/control/mcp', { waitUntil: 'domcontentloaded' })
  await expect(page.getByRole('button', { name: 'Probe all' }).first()).toHaveAttribute('title', /add one above/i)
  await expect(page.getByRole('button', { name: 'plugins.mcp.call', exact: true })).toHaveAttribute('title', /name is required/i)
})

test('rules and knowledge explain required-field disabled states', async ({ page }) => {
  await mockRpc(page, (method) => {
    if (method === 'rules.list') return { ok: true, rules: [], activeChars: 0 }
    if (method === 'pages.list') return { pages: [] }
    return undefined
  })
  await page.goto('/control/rules', { waitUntil: 'domcontentloaded' })
  await page.locator('.control-stage__actions button').nth(1).click()
  await expect(page.locator('.rules-actions .btn--primary')).toHaveAttribute('title', /name is required/i)
  await page.goto('/control/knowledge', { waitUntil: 'domcontentloaded' })
  await expect(page.locator('section.kb-card').first().getByRole('button')).toHaveAttribute('title', /name is required/i)
  await expect(page.locator('section.kb-card').nth(1).getByRole('button')).toHaveAttribute('title', /query/i)
})

test('ops explains host prerequisite on disabled controls', async ({ page }) => {
  await mockRpc(page, (method) => method === 'ops.list_hosts' ? { kind: 'hosts', data: [] } : undefined)
  await page.goto('/control/ops', { waitUntil: 'domcontentloaded' })
  await expect(page.getByPlaceholder('/home')).toHaveAttribute('title', /select.*host/i)
  await expect(page.getByRole('button', { name: 'List', exact: true })).toHaveAttribute('title', /select.*host/i)
})

async function mountLargeEditor(page: Page) {
  const entries = Array.from({ length: 120 }, (_, index) => ({
    path: `D:/demo/file-${index + 1}.txt`,
    name: `file-${index + 1}.txt`,
    kind: 'file',
  }))
  await mockRpc(page, (method) => {
    if (method === 'sandbox.path.list') return { entries }
    if (method === 'workspace.file.read') return { ok: true, path: 'D:/demo/file-1.txt', content: 'clean content' }
    return undefined
  })
  await page.goto('/control/editor?path=D%3A%2Fdemo%2Ffile-1.txt&root=D%3A%2Fdemo', { waitUntil: 'domcontentloaded' })
  await expect(page.locator('.editor-area')).toBeVisible()
}

test('editor explains disabled states and renders 120 tree entries in batches', async ({ page }) => {
  await mountLargeEditor(page)
  await expect(page.locator('.editor-tree__item')).toHaveCount(50)
  await expect(page.locator('.control-stage__actions .btn--primary')).toHaveAttribute('title', /no changes/i)
  await expect(page.locator('.editor-tree__toolbar button')).toHaveAttribute('title', /workspace root/i)
  await expect(page.getByRole('button', { name: 'codeintel.search', exact: true })).toHaveAttribute('title', /query/i)
  const tree = page.locator('.editor-tree')
  await tree.getByRole('button', { name: /load more/i }).click()
  await expect(page.locator('.editor-tree__item')).toHaveCount(100)
  await tree.getByRole('button', { name: /load more/i }).click()
  await expect(page.locator('.editor-tree__item')).toHaveCount(120)
  await expect(tree.getByRole('button', { name: /load more/i })).toHaveCount(0)
  await page.screenshot({ path: test.info().outputPath('editor-after-120-entries.png') })
})

test('editor close control is keyboard operable and preserves a cancelled dirty tab', async ({ page }) => {
  await mountLargeEditor(page)
  await page.locator('.editor-area').fill('dirty keyboard content')
  let dialogMessage = ''
  page.once('dialog', async (dialog) => {
    dialogMessage = dialog.message()
    await dialog.dismiss()
  })
  const close = page.getByRole('button', { name: 'Close tab', exact: true })
  await close.focus()
  await page.keyboard.press('Enter')
  expect(dialogMessage).toContain('file-1.txt')
  await expect(page.locator('.editor-tab')).toHaveCount(1)
  await expect(page.locator('.editor-area')).toHaveValue('dirty keyboard content')
})
