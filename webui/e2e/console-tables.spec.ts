import { test, expect, type Page } from '@playwright/test'

const LIVE = process.env.OPENSQUILLA_E2E_LIVE === '1'
const CONTROL_URL = '/control/'

async function openControl(page: Page, path = '') {
  await page.goto(CONTROL_URL + path)
  await page.waitForSelector('.status-band__chip--conn', { timeout: 10000 })
}

test.describe('Consolidated console result views', () => {
  test('Community skills registry renders result tiles when search returns results', async ({ page }) => {
    test.skip(!LIVE, 'Live gateway test; set OPENSQUILLA_E2E_LIVE=1 to run.')
    await openControl(page, 'skills')
    await page.getByRole('tab', { name: 'Community' }).click()
    // 注册面板里有两个提交键（Search / Install GitHub URL），按容器 + 精确名取搜索键。
    await page.locator('.sk-registry__head').getByRole('button', { name: 'Search', exact: true }).click()
    const results = page.locator('.sk-registry__results .sk-tile-grid')
    const hint = page.locator('.sk-registry__hint')
    await expect(results.or(hint).first()).toBeVisible()
    test.skip((await results.count()) === 0, 'No community skills matched; seed a result to exercise registry tiles.')

    // 旧断言止于「网格可见 + 第一个 tile 可见」：搜索仍在转圈、或 tile 是空壳
    // （没有名字、没有安装入口）都算通过。这里要求结果态真的落定且每张 tile 有真实内容。
    await expect(page.locator('.sk-registry__loading')).toHaveCount(0)
    await expect(hint).toHaveCount(0)
    const tiles = results.locator('.sk-tile')
    const tileCount = await tiles.count()
    expect(tileCount).toBeGreaterThan(0)
    const names = await tiles.locator('.sk-tile__name').allTextContents()
    expect(names).toHaveLength(tileCount)
    for (const name of names) {
      expect(name.trim().length).toBeGreaterThan(0)
    }
    // 每张注册结果 tile 都带一个真实动作键（未安装=Add，已安装=禁用的 Installed）。
    await expect(tiles.locator('.sk-tile__action button')).toHaveCount(tileCount)
  })

  test('Cron run history renders the shared DataTable when a job has runs', async ({ page }) => {
    test.skip(!LIVE, 'Live gateway test; set OPENSQUILLA_E2E_LIVE=1 to run.')
    await openControl(page, 'cron')
    const firstName = page.locator('[data-cron-row] .cron-card__name, [data-cron-row] .cron-link').first()
    test.skip((await firstName.count()) === 0, 'No cron jobs on this gateway; seed one to exercise run history.')
    await firstName.click()

    // 点开的是这个 job 的运行历史详情，而不是「页面上某处有张表」。
    const detail = page.locator('.cron-detail')
    await expect(detail).toBeVisible()
    await expect(detail.locator('.cron-detail__eyebrow')).toHaveText('Run history')
    await expect(detail.locator('.cron-detail__name')).not.toBeEmpty()

    const runsTable = page.locator('.cron-runs-table .data-table')
    const noRuns = page.getByText('No run history yet.')
    await expect(runsTable.or(noRuns).first()).toBeVisible()
    test.skip((await runsTable.count()) === 0, 'The selected cron job has no runs; seed one to exercise the DataTable.')
    await expect(runsTable).toBeVisible()

    // 旧断言止于 toBeVisible：DataTable 的空态行（.empty-row）与骨架行（.skeleton-row）
    // 都在同一张表里，表可见但一行真实数据都没有时照样全绿。
    const headerLabels = await runsTable.locator('thead .th-label').allTextContents()
    expect(headerLabels.slice(0, 5)).toEqual(['Time', 'Status', 'Duration', 'Delivery', 'Reply'])
    await expect(runsTable.locator('tbody tr.empty-row')).toHaveCount(0)
    await expect(runsTable.locator('tbody tr.skeleton-row')).toHaveCount(0)

    const rows = runsTable.locator('tbody tr')
    const rowCount = await rows.count()
    expect(rowCount).toBeGreaterThan(0)
    // 每行六列齐全，状态格必须是真实色调（ok / err）而不是空占位。
    await expect(rows.locator('td')).toHaveCount(rowCount * 6)
    const statusCells = rows.locator('td .status')
    await expect(statusCells).toHaveCount(rowCount)
    for (const className of await statusCells.evaluateAll(els => els.map(el => el.className))) {
      expect(className).toMatch(/\bstatus--(ok|err)\b/)
    }
    for (const label of await statusCells.allTextContents()) {
      expect(label.trim().length).toBeGreaterThan(0)
    }
  })
})
