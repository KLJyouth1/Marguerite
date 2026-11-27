import { test, expect, type Page } from '@playwright/test'

// 真浏览器里的字号/行高证据。jsdom（happy-dom）没有层叠与布局，量不出
// 「th 实际渲染成 11px」「一行是不是 34px 高」，所以这两条只能在这里量。
// 量的是**真实样式表**：/control/usage 会加载 UsageView.vue 的全局 <style>，
// 断言对象是同一批 `.usage-table` / `.control-stat` 规则。
// 数据来自网关，离线跑时表体可能为空 —— 空的时候注入一份与组件同结构的
// 表格挂到页面里，量的仍是同一套 CSS；有真实行时直接量真实行，不注入。

const CONTROL_URL = '/control/'

async function openUsage(page: Page) {
  await page.goto(CONTROL_URL + 'usage')
  await page.waitForSelector('.status-band__chip--conn', { timeout: 15000 })
  // 不用固定 sleep：等用量页自己的内容（KPI 卡 / 表容器）出现，说明该路由的
  // chunk 与其 <style> 已落地；量测点一定晚于它。
  await page.waitForSelector('.control-stat, .usage-table-wrap, .usage-table', { timeout: 15000 })
}

/** 表体为空时补一份同结构表格，保证断言不依赖网关数据。 */
async function ensureUsageTable(page: Page) {
  const headers = await page.locator('.usage-table thead th').count()
  if (headers > 0) return false
  await page.evaluate(() => {
    const host = document.querySelector('.usage-stage, .usage-content, main') ?? document.body
    const wrap = document.createElement('div')
    wrap.className = 'usage-table-wrap'
    wrap.dataset.fixture = 'usage-table-typography'
    wrap.innerHTML = `
      <table class="usage-table">
        <thead><tr>
          <th scope="col">Session</th><th scope="col">Last active</th><th scope="col">Cost</th>
        </tr></thead>
        <tbody><tr>
          <td>Weekly release triage</td><td>2m ago</td><td>$0.42</td>
        </tr></tbody>
      </table>`
    host.appendChild(wrap)
  })
  return true
}

test.describe('Usage table typography (real browser)', () => {
  test('表头 11px / 0.02em，表体 13px，行高 34', async ({ page }) => {
    await openUsage(page)
    const injected = await ensureUsageTable(page)

    const head = page.locator('.usage-table thead th').first()
    const body = page.locator('.usage-table tbody td').first()
    await expect(head).toBeVisible()
    await expect(body).toBeVisible()

    const th = await head.evaluate(el => {
      const cs = getComputedStyle(el)
      return {
        fontSize: cs.fontSize,
        letterSpacing: cs.letterSpacing,
        height: el.getBoundingClientRect().height,
      }
    })
    const td = await body.evaluate(el => {
      const cs = getComputedStyle(el)
      return { fontSize: cs.fontSize, height: el.parentElement!.getBoundingClientRect().height }
    })

    // 表头：11px、字距 .02em（11 × 0.02 = 0.22px）。区间只容忍浏览器把
    // 0.22px 序列化时的浮点写法，不是为了让断言变绿而放宽。
    expect(th.fontSize).toBe('11px')
    const tracking = parseFloat(th.letterSpacing)
    expect(tracking).toBeGreaterThanOrEqual(0.2)
    expect(tracking).toBeLessThanOrEqual(0.25)

    // 表体：13px，行高 34（th 固定 32）。
    expect(td.fontSize).toBe('13px')
    expect(td.height).toBeGreaterThanOrEqual(33)
    expect(td.height).toBeLessThanOrEqual(35)

    // 表头与表体必须差 ≥2px —— 只靠颜色区分的旧状态就落在这条上。
    expect(parseFloat(td.fontSize) - parseFloat(th.fontSize)).toBeGreaterThanOrEqual(2)

    if (injected) test.info().annotations.push({ type: 'fixture', description: '表体为空：注入同结构表格，量同一套 CSS' })
  })
})

test.describe('KPI stat card typography (real browser)', () => {
  test('260px 窄卡里 1.84M 不换行（值 32 / 标签 11）', async ({ page }) => {
    await openUsage(page)

    const value = page.locator('.control-stat__value:not(.control-stat__value--mono)').first()
    await expect(value).toBeVisible()

    const label = page.locator('.control-stat__label').first()
    const metrics = await value.evaluate(el => {
      const card = el.closest('.control-stat') as HTMLElement | null
      if (card) card.style.width = '260px'
      el.textContent = '1.84M'
      const cs = getComputedStyle(el)
      return {
        fontSize: cs.fontSize,
        height: el.getBoundingClientRect().height,
        scrollW: el.scrollWidth,
        clientW: el.clientWidth,
      }
    })
    const labelSize = await label.evaluate(el => getComputedStyle(el).fontSize)

    expect(metrics.fontSize).toBe('32px')
    expect(labelSize).toBe('11px')
    // 单行 = 32 × 1.18 ≈ 38px；换行会翻到 ~76px。用高度判不换行，
    // 而不是断言某个字符宽度（字体回退会让字符宽不稳定）。
    expect(metrics.height).toBeLessThanOrEqual(50)
    expect(metrics.scrollW).toBeLessThanOrEqual(metrics.clientW + 1)
  })
})
