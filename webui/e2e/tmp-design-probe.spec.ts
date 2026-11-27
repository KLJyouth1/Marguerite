import { expect, test } from '@playwright/test'

test.use({ viewport: { width: 1600, height: 1000 } })

test('probe design page requests', async ({ page }) => {
  const log: string[] = []
  page.on('response', response => {
    if (response.url().includes('/api/')) {
      log.push(`${response.status()} ${response.request().method()} ${response.url()}`)
    }
  })
  await page.route('**/api/system/update', route => route.fulfill({ status: 200, contentType: 'application/json', body: '{}' }))
  await page.goto('/control/design?project=st_probe&asset=as_1')
  await page.waitForTimeout(8000)
  console.log('PROBE_API=' + JSON.stringify([...new Set(log)], null, 1))
  console.log('PROBE_URL=' + page.url())
  expect(true).toBe(true)
})