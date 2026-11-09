import { expect, test } from '@playwright/test'
import path from 'node:path'

const authToken = process.env.MARGUERITE_TEST_WS_TOKEN || ''

test.beforeEach(async ({ page }) => {
  if (!authToken) return
  await page.addInitScript((token) => {
    sessionStorage.setItem('marguerite.wsToken', token)
    localStorage.setItem('marguerite-boot-orchestra-seen', '1')
    localStorage.setItem('marguerite-boot-splash-seen', '1')
  }, authToken)
})

async function leaveAndReturn(page: import('@playwright/test').Page) {
  const returnUrl = page.url()
  await Promise.all([
    page.waitForURL(/\/control\/sessions$/),
    page.locator('a[href*="/sessions"]').first().click(),
  ])
  await page.goBack({ waitUntil: 'domcontentloaded' })
  await expect(page).toHaveURL(returnUrl)
}

test('rules keep an unsubmitted draft when leaving and returning', async ({ page }) => {
  const content = 'unsaved rule draft interaction-state'
  await page.goto('/control/rules')
  await page.locator('.control-stage__actions button').nth(1).click()
  await page.locator('#rule-name').fill('interaction-state-rule')
  await page.locator('#rule-content').fill(content)
  await leaveAndReturn(page)
  await expect(page.locator('#rule-content')).toHaveValue(content)
})

test('knowledge keeps its new-page draft when leaving and returning', async ({ page }) => {
  await page.goto('/control/knowledge')
  const card = page.locator('section.kb-card').first()
  await card.locator('input').nth(0).fill('interaction-state-page')
  await card.locator('textarea').fill('unsaved knowledge draft')
  await leaveAndReturn(page)
  await expect(page.locator('section.kb-card').first().locator('input').nth(0)).toHaveValue('interaction-state-page')
  await expect(page.locator('section.kb-card').first().locator('textarea')).toHaveValue('unsaved knowledge draft')
})

test('editor asks before closing a dirty tab and keeps it after cancellation', async ({ page }) => {
  const root = path.resolve(process.cwd(), '..')
  const file = path.join(process.cwd(), 'package.json')
  await page.goto(`/control/editor?${new URLSearchParams({ path: file, root })}`, { waitUntil: 'domcontentloaded' })
  await expect(page.locator('.editor-area')).toBeVisible()
  await page.locator('.editor-area').fill('UNSAVED_INTERACTION_STATE')
  let dialogMessage = ''
  page.once('dialog', async (dialog) => {
    dialogMessage = dialog.message()
    await dialog.dismiss()
  })
  await page.locator('.editor-tab__close').click()
  expect(dialogMessage).toContain('package.json')
  await expect(page.locator('.editor-tab')).toHaveCount(1)
  await expect(page.locator('.editor-area')).toHaveValue('UNSAVED_INTERACTION_STATE')
})

test('editor restores dirty tab content after leaving and returning', async ({ page }) => {
  const root = path.resolve(process.cwd(), '..')
  const file = path.join(process.cwd(), 'package.json')
  await page.goto(`/control/editor?${new URLSearchParams({ path: file, root })}`, { waitUntil: 'domcontentloaded' })
  await expect(page.locator('.editor-area')).toBeVisible()
  await page.locator('.editor-area').fill('UNSAVED_INTERACTION_STATE_ROUTE')
  await leaveAndReturn(page)
  await expect(page.locator('.editor-area')).toHaveValue('UNSAVED_INTERACTION_STATE_ROUTE')
})

test('sessions keep search and filter across a refresh', async ({ page }) => {
  await page.goto('/control/sessions')
  await page.locator('.hub-search__input').fill('interaction-state-filter')
  await page.locator('.hub-filter').nth(2).click()
  await page.reload()
  await expect(page.locator('.hub-search__input')).toHaveValue('interaction-state-filter')
  await expect(page.locator('.hub-filter').nth(2)).toHaveAttribute('aria-pressed', 'true')
})

test('mcp keeps its server form when leaving and returning', async ({ page }) => {
  await page.goto('/control/mcp')
  await page.locator('.control-stage__actions button').nth(1).click()
  await page.locator('.mcp-form input').nth(0).fill('interaction-state-server')
  await page.locator('.mcp-form input').nth(2).fill('not-a-real-command')
  await leaveAndReturn(page)
  await expect(page.locator('.mcp-form')).toBeVisible()
  await expect(page.locator('.mcp-form input').nth(0)).toHaveValue('interaction-state-server')
  await expect(page.locator('.mcp-form input').nth(2)).toHaveValue('not-a-real-command')
})

test('mcp keeps env only in the live view and never restores it from browser storage', async ({ page }) => {
  await page.goto('/control/mcp')
  await page.locator('.control-stage__actions button').nth(1).click()
  await page.locator('.mcp-form input').nth(0).fill('interaction-state-server')
  await page.locator('.mcp-form input').nth(2).fill('not-a-real-command')
  await page.locator('.mcp-form textarea').nth(1).fill('SECRET=must-not-enter-storage')
  await leaveAndReturn(page)
  await expect(page.locator('.mcp-form textarea').nth(1)).toHaveValue('SECRET=must-not-enter-storage')
  await page.reload()
  await expect(page.locator('.mcp-form input').nth(0)).toHaveValue('interaction-state-server')
  await expect(page.locator('.mcp-form textarea').nth(1)).toHaveValue('')
  const stored = await page.evaluate(() => sessionStorage.getItem('marguerite.mcp.workspace') || '')
  expect(stored).not.toContain('must-not-enter-storage')
})
