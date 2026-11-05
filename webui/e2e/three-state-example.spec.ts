import { expect, test } from '@playwright/test'

// 仅显式运行三态判据样例，避免故意失败的用例进入常规套件。
const example = process.env.E2E_THREE_STATE_DEMO === '1' ? test : test.skip

example('setup aborts before the first real assertion', async ({ page }) => {
  await page.goto('http://127.0.0.1:1/control/', { waitUntil: 'load' })
})

example('a real assertion runs and fails', () => {
  expect(1 + 1).toBe(3)
})

example('a real assertion runs and passes', () => {
  expect(1 + 1).toBe(2)
})
