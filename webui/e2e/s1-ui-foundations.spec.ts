import { expect, test } from '@playwright/test'
import type { TestInfo } from '@playwright/test'

async function openFixture(page: import('@playwright/test').Page, theme: 'light' | 'dark' = 'light') {
  await page.addInitScript((id) => localStorage.setItem('marguerite-theme', id), theme)
  await page.goto('/ui-fixture.html')
  await expect(page.getByTestId('ui-fixture')).toBeVisible()
}

function screenshotPath(testInfo: TestInfo, name: string): string {
  return testInfo.outputPath(name)
}

test.describe('S1 UI foundation fixture', () => {
  test('seven explicit states include success and preserve permission/offline distinction', async ({ page }, testInfo) => {
    await openFixture(page)
    const states = ['loading', 'empty', 'success', 'error', 'disabled', 'permission', 'offline']
    for (const state of states) {
      await expect(page.locator(`[data-fixture-state="${state}"] [data-state="${state}"]`)).toBeVisible()
    }
    await expect(page.locator('[data-state="permission"]')).toContainText('403')
    await expect(page.locator('[data-state="offline"]')).toContainText('Gateway unreachable')
    await expect(page.locator('[data-state="loading"]')).toHaveAttribute('aria-busy', 'true')
    await page.screenshot({ path: screenshotPath(testInfo, 'states-light.png'), fullPage: true })
  })

  test('keyboard Tab, Enter and Space activate buttons and type into a focused field', async ({ page }, testInfo) => {
    await openFixture(page)
    await page.locator('body').click({ position: { x: 1, y: 1 } })
    await page.keyboard.press('Tab')

    const normal = page.getByRole('button', { name: 'Normal', exact: true })
    await expect(normal).toBeFocused()
    expect(await normal.evaluate((el) => el.matches(':focus-visible'))).toBe(true)
    expect(await normal.evaluate((el) => getComputedStyle(el).boxShadow)).not.toBe('none')

    await page.keyboard.press('Enter')
    await expect(page.getByTestId('click-count')).toHaveText('1')
    await page.keyboard.press('Space')
    await expect(page.getByTestId('click-count')).toHaveText('2')

    for (let i = 0; i < 3; i += 1) await page.keyboard.press('Tab')
    const field = page.getByLabel('Brief field')
    await expect(field).toBeFocused()
    expect(await field.evaluate((el) => el.matches(':focus-visible'))).toBe(true)
    expect(await field.evaluate((el) => getComputedStyle(el).boxShadow)).not.toBe('none')
    await page.keyboard.press('End')
    await page.keyboard.type('!')
    await expect(field).toHaveValue('Readable field value!')

    const visited: string[] = []
    for (let i = 0; i < 6; i += 1) {
      await page.keyboard.press('Tab')
      visited.push(await page.evaluate(() => document.activeElement?.textContent?.trim() ?? ''))
    }
    expect(visited.some((text) => text === 'Disabled')).toBe(false)
    expect(visited.some((text) => text === 'Loading')).toBe(false)
    await page.screenshot({ path: screenshotPath(testInfo, 'keyboard-light.png'), fullPage: false })
  })

  test('persisted reduced mode removes shell blur and uses an opaque solid background', async ({ page }, testInfo) => {
    await page.addInitScript(() => localStorage.setItem('marguerite.surfaceEffects', 'reduced'))
    await openFixture(page, 'dark')
    const probe = page.getByTestId('shell-probe')

    await expect(page.locator('html')).toHaveAttribute('data-surface-effects', 'reduced')
    const style = await probe.evaluate((el) => {
      const computed = getComputedStyle(el)
      return {
        backdropFilter: computed.backdropFilter,
        webkitBackdropFilter: computed.webkitBackdropFilter,
        backgroundColor: computed.backgroundColor,
      }
    })
    expect(style.backdropFilter).toBe('none')
    expect(style.backgroundColor).toMatch(/^rgb\(/)
    await page.screenshot({ path: screenshotPath(testInfo, 'shell-reduced-dark.png'), fullPage: false })
  })

  test('reduced motion applies the existing one-iteration 0.01ms kill switch', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' })
    await openFixture(page)
    const duration = await page.locator('.loading-spinner').evaluate((el) => getComputedStyle(el).animationDuration)
    const iterations = await page.locator('.loading-spinner').evaluate((el) => getComputedStyle(el).animationIterationCount)

    expect(Number.parseFloat(duration)).toBeCloseTo(0.00001, 8)
    expect(iterations).toBe('1')
  })

  test('fixture has no page-level horizontal overflow at 960x640 and 390px', async ({ page }, testInfo) => {
    await openFixture(page)
    for (const viewport of [{ width: 960, height: 640 }, { width: 390, height: 844 }]) {
      await page.setViewportSize(viewport)
      const dimensions = await page.evaluate(() => ({
        scrollWidth: document.documentElement.scrollWidth,
        clientWidth: document.documentElement.clientWidth,
      }))
      expect(dimensions.scrollWidth, JSON.stringify({ viewport, dimensions })).toBeLessThanOrEqual(dimensions.clientWidth)
      await page.screenshot({
        path: screenshotPath(testInfo, `fixture-${viewport.width}.png`),
        fullPage: true,
      })
    }
  })

  test('CDP prefers-reduced-transparency switches shell to solid', async ({ page }, testInfo) => {
    await openFixture(page)
    const client = await page.context().newCDPSession(page)
    try {
      await client.send('Emulation.setEmulatedMedia', {
        features: [{ name: 'prefers-reduced-transparency', value: 'reduce' }],
      })
    } catch (error) {
      test.skip(true, `NOT_RUN: CDP prefers-reduced-transparency unsupported: ${String(error)}`)
    }

    await expect.poll(() => page.getByTestId('shell-probe').evaluate((el) => getComputedStyle(el).backdropFilter)).toBe('none')
    const background = await page.getByTestId('shell-probe').evaluate((el) => getComputedStyle(el).backgroundColor)
    expect(background).toMatch(/^rgb\(/)
    await page.screenshot({ path: screenshotPath(testInfo, 'reduced-transparency-light.png'), fullPage: false })
  })
})
