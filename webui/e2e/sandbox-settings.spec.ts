import { expect, test } from '@playwright/test'

// 旧版本只有 10 条 toBeVisible：面板渲染成空壳（标题/副标题为空、模式键没有文案、
// 规则列表一行都没有、配额输入框空值）也照样全绿。这里改为钉真实文案 + 跨视图一致性：
// 概览行上的「规则数 · 配额 GiB」摘要必须与文件详情里真实渲染的行数/输入框值相符。
test('Web Settings opens the Sandbox overview and file-safety details', async ({ page }) => {
  await page.goto('/control/')
  await page.waitForSelector('.status-band__chip--conn', { timeout: 10_000 })

  await page.locator('.sidebar-fn-item[data-icon="settings"]').click()
  const settings = page.getByRole('dialog', { name: 'Settings' })
  await expect(settings).toBeVisible()

  const sandboxTab = settings.getByRole('tab', { name: 'Sandbox', exact: true })
  await expect(sandboxTab).toBeVisible()
  await sandboxTab.click()
  await expect(page).toHaveURL(/\/settings\/sandbox$/)
  await expect(sandboxTab).toHaveAttribute('aria-selected', 'true')

  // 面板自己的标题/副标题（SandboxSettingsPanel 的 header，不是对话框标题）。
  await expect(page.locator('#sandbox-settings-title')).toHaveText('Sandbox')
  await expect(page.locator('.sandbox-settings__header p')).toHaveText(
    'Configure Safe mode file, command, network, runtime, and LAN token behavior.',
  )
  // 能力状态必须是三个真实状态之一，空字符串/未知文案都不算通过。
  await expect(page.locator('.sandbox-settings__status')).toHaveText(
    /^(Loading|Safe available|Safe unavailable)$/,
  )

  const overview = page.getByTestId('sandbox-overview')
  await expect(overview).toBeVisible()
  await expect(overview.locator('#sandbox-mode-title')).toHaveText('Default access mode')

  // 两个模式键都要有真实文案，且**恰好一个**处于选中态（都选/都没选都是缺陷）。
  const safeMode = page.getByTestId('sandbox-safe-mode')
  const fullMode = page.getByTestId('sandbox-full-mode')
  await expect(safeMode).toHaveText('Safe')
  await expect(fullMode).toHaveText('Full Access')
  await expect(page.getByTestId('sandbox-default-mode').locator('button.is-selected')).toHaveCount(1)

  // 概览行的摘要来自真实策略：`${规则数} · ${配额} GiB`。先取下来，进详情后对账。
  const filesRow = page.getByTestId('sandbox-open-files')
  await expect(filesRow.locator('strong')).toHaveText('File safety')
  const summary = ((await filesRow.locator('small').textContent()) || '').trim()
  expect(summary).toMatch(/^\d+ · \d+(?:\.\d+)? GiB$/)
  const [ruleCountText, quotaText] = summary.replace(' GiB', '').split(' · ')
  const ruleCount = Number(ruleCountText)
  expect(Number.isInteger(ruleCount)).toBe(true)

  await filesRow.click()
  const detail = page.getByTestId('sandbox-detail')
  await expect(detail).toBeVisible()
  await expect(detail.locator('h4')).toHaveText('File safety')
  await expect(detail.locator('.sandbox-detail-control')).toHaveText('Reads allowed')
  await expect(page.getByTestId('sandbox-detail-back')).toContainText('Back')

  // 规则列表：行数必须等于概览摘要报出的数量，内建规则必须给出真实路径与来源标签。
  const rules = page.getByTestId('builtin-file-rules')
  await expect(rules).toBeVisible()
  await expect(rules.locator('.sandbox-rule')).toHaveCount(ruleCount)
  const builtinRules = rules.locator('.sandbox-rule:not(.sandbox-rule--editable)')
  for (const path of await builtinRules.locator('code').allTextContents()) {
    expect(path.trim().length).toBeGreaterThan(0)
  }
  await expect(builtinRules.locator('span', { hasText: /^Built in$/ })).toHaveCount(
    await builtinRules.count(),
  )

  // 配额输入框必须真的带着概览摘要里那个数值，而不是空框。
  const quota = page.getByTestId('sandbox-backup-quota')
  await expect(quota).toHaveValue(quotaText)
  await expect(quota).toHaveAttribute('type', 'number')
  await expect(page.locator('.sandbox-warning')).toContainText('Without a backup')

  await page.getByTestId('sandbox-detail-back').click()
  await expect(overview).toBeVisible()
  await expect(detail).toHaveCount(0)
  // 返回概览后模式选择没有被重置成「都没选」。
  await expect(page.getByTestId('sandbox-default-mode').locator('button.is-selected')).toHaveCount(1)
})
