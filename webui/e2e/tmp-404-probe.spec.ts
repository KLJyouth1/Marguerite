import { expect, test } from '@playwright/test'

test.use({ viewport: { width: 1600, height: 1000 } })

test('probe non-2xx on studio', async ({ page }) => {
  const bad: string[] = []
  page.on('response', response => {
    if (response.status() >= 400) bad.push(`${response.status()} ${response.url()}`)
  })
  page.on('console', message => {
    if (message.type() === 'error') bad.push(`CONSOLE ${message.text()}`)
  })
  await page.goto('/control/studio')
  await page.waitForTimeout(6000)
  await page.getByTestId('studio-toggle-inspector').click()
  await page.getByTestId('studio-tab-stage').click()
  await page.waitForTimeout(4000)
  console.log('PROBE_BAD=' + JSON.stringify([...new Set(bad)], null, 1))
  expect(true).toBe(true)
})