import { test, expect, type Page } from '@playwright/test'

/**
 * 外壳视口矩阵守卫（2026-11-02）。
 *
 * 拦截「窗口一矮就裁切」这一类回归：
 *   · 1024×550 / 1280×600 / 1440×900 三档；
 *   · 外壳浮层（右槽浮条、底栏、顶栏）不得越出视口；
 *   · 右槽两枚浮条不得互压，也不得压住底栏；
 *   · 底栏快捷键提示与关闭按钮不得互压；
 *   · 1024 左栏必须是可键盘展开的图标轨；
 *   · 1024 右槽必须走模态抽屉，1280/1440 并排；
 *   · 聊天路由的模型信息只出现一次（顶栏状态带不得重复渲染模型 chip）；
 *   · 外壳文本不得低于 11px，底栏/浮条主按钮不得小于 28px。
 *
 * 运行前提与其它 e2e 相同：一个回环网关在 `OPENSQUILLA_WEBUI_BASE_URL`。
 * 隔离网关需要 token 时，设 `OPENSQUILLA_WEBUI_TOKEN`。
 */

const BASE = process.env.OPENSQUILLA_WEBUI_BASE_URL || 'http://127.0.0.1:18791'
const TOKEN = process.env.OPENSQUILLA_WEBUI_TOKEN || ''

const VIEWPORTS = [
  { width: 1024, height: 550, iconRail: true, rightModal: true, topbarFull: false },
  { width: 1280, height: 600, iconRail: false, rightModal: false, topbarFull: false },
  { width: 1440, height: 900, iconRail: false, rightModal: false, topbarFull: true },
] as const

async function openShell(page: Page): Promise<void> {
  const path = TOKEN
    ? `/control/?token=${encodeURIComponent(TOKEN)}`
    : '/control/'
  await page.goto(path, { waitUntil: 'domcontentloaded' })
  await page.waitForSelector('.topbar', { timeout: 20_000 })
  await page.waitForSelector('[data-testid="dock-host"]', { timeout: 20_000 })
  // ChatView 是懒加载 chunk：右槽浮条在路由挂载后才出现。
  await page.waitForSelector('.rs-toggle, .rs-panel', { timeout: 20_000 })
  // 侧栏有 200ms 入位动画；等它的实测宽度稳定下来再做几何断言。
  await page.waitForFunction(() => {
    const sidebar = document.querySelector<HTMLElement>('.sidebar')
    return !!sidebar && sidebar.getBoundingClientRect().width > 0
  }, { timeout: 20_000 })
  await page.waitForTimeout(300)
}

interface Rect {
  left: number
  top: number
  right: number
  bottom: number
  width: number
  height: number
}

function overlaps(a: Rect | null, b: Rect | null, gap = 0): boolean {
  if (!a || !b) return false
  return !(
    a.right + gap <= b.left
    || a.left >= b.right + gap
    || a.bottom + gap <= b.top
    || a.top >= b.bottom + gap
  )
}

async function shellRects(page: Page) {
  return page.evaluate(() => {
    const read = (selector: string) => {
      const el = document.querySelector<HTMLElement>(selector)
      if (!el) return null
      const box = el.getBoundingClientRect()
      const style = getComputedStyle(el)
      const visible = box.width > 0
        && box.height > 0
        && style.display !== 'none'
        && style.visibility !== 'hidden'
        && Number(style.opacity) > 0
      return visible
        ? { left: box.left, top: box.top, right: box.right, bottom: box.bottom, width: box.width, height: box.height }
        : null
    }
    return {
      topbar: read('.topbar'),
      dock: read('[data-testid="dock-host"]'),
      dockHint: read('[data-testid="dock-hint"]'),
      dockClose: read('[data-testid="dock-close"]'),
      rail: read('.rs-toggle'),
      addRail: read('.wam--rail'),
      lineDock: read('.ld'),
      viewport: { width: window.innerWidth, height: window.innerHeight },
      horizontalScroll: document.documentElement.scrollWidth > window.innerWidth + 1,
    }
  })
}

test.describe('外壳视口矩阵：不裁切 / 不重叠 / 可操作', () => {
  for (const viewport of VIEWPORTS) {
    test(`${viewport.width}×${viewport.height} 外壳几何与交互`, async ({ page }) => {
      await page.setViewportSize({ width: viewport.width, height: viewport.height })
      await openShell(page)

      const rects = await shellRects(page)
      expect(rects.horizontalScroll, '不得出现横向滚动条').toBe(false)

      for (const [name, rect] of Object.entries({
        topbar: rects.topbar,
        dock: rects.dock,
        rail: rects.rail,
        addRail: rects.addRail,
      })) {
        if (!rect) continue
        expect(rect.left, `${name} 左缘越界`).toBeGreaterThanOrEqual(-0.5)
        expect(rect.top, `${name} 顶缘越界`).toBeGreaterThanOrEqual(-0.5)
        expect(rect.right, `${name} 右缘越界`).toBeLessThanOrEqual(rects.viewport.width + 0.5)
        expect(rect.bottom, `${name} 底缘越界`).toBeLessThanOrEqual(rects.viewport.height + 0.5)
      }

      // 右槽两枚浮条（展开面板 / 新增面板）互不重叠；也不压住底栏。
      expect(overlaps(rects.rail, rects.addRail), '右槽两枚浮条互压').toBe(false)
      expect(overlaps(rects.rail, rects.dock), '展开面板浮条压住底栏').toBe(false)
      expect(overlaps(rects.addRail, rects.dock), '新增面板浮条压住底栏').toBe(false)
      // 1024×550 实测：右槽浮条曾压住 LineDock 尾部（“Off — send starts a plain chat tur”）。
      expect(overlaps(rects.rail, rects.lineDock), '展开面板浮条压住 LineDock').toBe(false)
      expect(overlaps(rects.addRail, rects.lineDock), '新增面板浮条压住 LineDock').toBe(false)

      // 底栏头部：快捷键提示与关闭按钮互不重叠。
      expect(overlaps(rects.dockHint, rects.dockClose), '底栏提示与关闭按钮互压').toBe(false)

      // 顶栏优先级折叠：聊天路由不重复渲染模型 chip；「更多」在所有档位常驻
      // （语言/主题/音乐统一收进溢出菜单，横条不再摊开九枚操作胶囊）。
      // 模型信息全应用只出现一次，且唯一入口是输入框右簇的模型选择器：
      // 顶栏状态带与只读回显胶囊都不允许再出现第二个模型显示位。
      await expect(page.locator('[data-testid="status-band-model"]')).toHaveCount(0)
      await expect(page.locator('.model-indicator')).toHaveCount(0)
      await expect(page.locator('.model-picker__trigger')).toHaveCount(1)
      await expect(page.locator('.model-picker__trigger')).toBeVisible()
      const overflow = page.locator('[data-testid="topbar-overflow-trigger"]')
      await expect(overflow).toBeVisible()
      await expect(page.locator('[data-testid="language-switcher-trigger"]')).toBeHidden()

      // 左栏：1024 自动图标轨；键盘可展开/再收起。
      const sidebar = page.locator('.sidebar')
      const railToggle = page.locator('[data-icon="icon-rail"]')
      expect(await sidebar.getAttribute('aria-label')).toBeTruthy()
      if (viewport.iconRail) {
        await expect(sidebar).toHaveClass(/sidebar--icons/)
        await expect.poll(async () => Math.round((await sidebar.boundingBox())!.width)).toBe(64)

        await railToggle.focus()
        await expect(railToggle).toHaveAttribute('aria-pressed', 'true')
        await page.keyboard.press('Enter')
        await expect.poll(async () => {
          const box = await sidebar.boundingBox()
          return box ? Math.round(box.width) : 0
        }).toBeGreaterThan(200)
        // 再按一次回到图标轨。
        await railToggle.focus()
        await page.keyboard.press('Enter')
        await expect(sidebar).toHaveClass(/sidebar--icons/)
      } else {
        await expect(sidebar).not.toHaveClass(/sidebar--icons/)
        expect((await sidebar.boundingBox())!.width).toBeGreaterThanOrEqual(240)
      }

      // 右槽：1024 模态抽屉（有遮罩）；1280/1440 并排。
      const rail = page.locator('.rs-toggle')
      if (await rail.count()) {
        await rail.click()
        await page.waitForTimeout(250)
        const panel = page.locator('.rs-panel')
        await expect(panel).toBeVisible()
        const panelBox = await panel.boundingBox()
        expect(panelBox).not.toBeNull()
        expect(panelBox!.x).toBeGreaterThanOrEqual(-0.5)
        expect(panelBox!.y).toBeGreaterThanOrEqual(-0.5)
        expect(panelBox!.x + panelBox!.width).toBeLessThanOrEqual(viewport.width + 0.5)
        expect(panelBox!.y + panelBox!.height).toBeLessThanOrEqual(viewport.height + 0.5)

        if (viewport.rightModal) {
          await expect(panel).toHaveClass(/rs-panel--modal/)
          await expect(panel).toHaveAttribute('aria-modal', 'true')
          await expect(page.locator('[data-testid="rs-scrim"]')).toHaveCount(1)
          await page.keyboard.press('Escape')
          await expect(panel).toHaveCount(0)
        } else {
          await expect(panel).not.toHaveClass(/rs-panel--modal/)
          await expect(page.locator('[data-testid="rs-scrim"]')).toHaveCount(0)
          await page.locator('.rs-panel .rs-icon-btn').last().click()
          await expect(panel).toHaveCount(0)
        }
      }

      // 文本截断契约：外壳与 LineDock 里任何可见叶子文本一旦溢出，必须显式省略号
      // 或允许换行，不允许「悄悄切字」。LineDock 已由聊天面改为 flex-wrap +
      // white-space: normal，正式纳入本守卫。
      const silentCuts = await page.evaluate(() => {
        const roots = ['.topbar', '.sidebar', '.dock-host', '.rs-toggle', '.wam--rail', '.cmd-deck', '.rs-panel', '.ld']
        const seen = new Set<Element>()
        const out: Array<{ text: string; cls: string; overflow: string; whiteSpace: string }> = []
        for (const selector of roots) {
          const root = document.querySelector(selector)
          if (!root) continue
          for (const el of root.querySelectorAll('*')) {
            if (seen.has(el)) continue
            seen.add(el)
            const box = el.getBoundingClientRect()
            const style = getComputedStyle(el)
            if (box.width <= 0 || box.height <= 0) continue
            if (style.display === 'none' || style.visibility === 'hidden') continue
            if (el.children.length > 0) continue
            const text = (el.textContent || '').trim()
            if (!text) continue
            const overflows = el.scrollWidth > el.clientWidth + 1
            if (!overflows) continue
            const hasEllipsis = style.textOverflow === 'ellipsis'
            const wraps = style.whiteSpace === 'normal' || style.whiteSpace === 'pre-wrap'
            const parent = el.parentElement
            const parentClips = !!parent
              && parent.scrollWidth > parent.clientWidth + 1
              && getComputedStyle(parent).overflow !== 'visible'
            if (!hasEllipsis && !wraps && parentClips) {
              out.push({
                text: text.slice(0, 24),
                cls: String(el.className).slice(0, 48),
                overflow: style.overflow,
                whiteSpace: style.whiteSpace,
              })
            }
          }
        }
        return out
      })
      expect(silentCuts, `文本被静默截断：${JSON.stringify(silentCuts)}`).toEqual([])

      // 外壳字号下限：可见叶子文本不得 <11px。
      const tiny = await page.evaluate(() => {
        const roots = ['.sidebar', '.topbar', '.dock-host', '.rs-toggle', '.wam--rail', '.cmd-deck']
        const seen = new Set<Element>()
        const out: Array<{ text: string; size: number }> = []
        for (const selector of roots) {
          const root = document.querySelector(selector)
          if (!root) continue
          for (const el of root.querySelectorAll('*')) {
            if (seen.has(el)) continue
            seen.add(el)
            const box = el.getBoundingClientRect()
            const style = getComputedStyle(el)
            if (box.width <= 0 || box.height <= 0) continue
            if (style.display === 'none' || style.visibility === 'hidden') continue
            if (el.children.length > 0) continue
            const text = (el.textContent || '').trim()
            if (!text) continue
            const size = Number.parseFloat(style.fontSize)
            if (Number.isFinite(size) && size > 0 && size < 11) {
              out.push({ text: text.slice(0, 24), size })
            }
          }
        }
        return out
      })
      expect(tiny, `外壳文本 <11px：${JSON.stringify(tiny)}`).toEqual([])

      // 竖排标签不得被按钮高度裁掉（英文 "Add panel" 曾是 86px 高的受害者）。
      const clippedRails = await page.evaluate(() => {
        const out: Array<{ cls: string; scroll: number; client: number }> = []
        for (const selector of ['.rs-toggle', '.wam--rail .wam__trigger']) {
          const el = document.querySelector<HTMLElement>(selector)
          if (!el) continue
          if (el.scrollHeight > el.clientHeight + 1) {
            out.push({ cls: el.className, scroll: el.scrollHeight, client: el.clientHeight })
          }
        }
        return out
      })
      expect(clippedRails, `竖排标签被裁：${JSON.stringify(clippedRails)}`).toEqual([])

      // 底栏 / 浮条主按钮：视觉尺寸 ≥28px（侧栏行内按钮另有 4px 透明热区扩展）。
      const small = await page.evaluate(() => {
        const out: Array<{ cls: string; w: number; h: number }> = []
        for (const selector of [
          '[data-testid="dock-toggle"]',
          '[data-testid="dock-close"]',
          '.rs-toggle',
          '.wam--rail .wam__trigger',
          '.rs-panel .rs-icon-btn',
        ]) {
          const el = document.querySelector<HTMLElement>(selector)
          if (!el) continue
          const box = el.getBoundingClientRect()
          if (box.width <= 0 || box.height <= 0) continue
          if (box.width < 28 || box.height < 28) {
            out.push({ cls: el.className, w: Math.round(box.width), h: Math.round(box.height) })
          }
        }
        return out
      })
      expect(small, `主按钮小于 28px：${JSON.stringify(small)}`).toEqual([])

      // 底栏空态可读（不是空白）：零任务时给「未开始」，有任务时给运行计数。
      const idle = page.locator('[data-testid="dock-idle"]')
      const running = page.locator('[data-testid="dock-running"]')
      if (await idle.count()) {
        await expect(idle).toContainText(/not started|未开始/i)
      } else {
        await expect(running).toBeVisible()
      }

      // 最后拍一张该档位的全屏证据（失败时会保留 trace / screenshot）。
      await page.screenshot({
        path: `test-results/shell-${viewport.width}x${viewport.height}.png`,
        fullPage: false,
      })
    })
  }

  test.describe('上下两向：底部上拉 / 顶部下拉', () => {
    for (const viewport of VIEWPORTS) {
      test(`${viewport.width}×${viewport.height} 打开/关闭不越界、不压顶栏底栏右槽、焦点归还`, async ({ page }) => {
        await page.setViewportSize({ width: viewport.width, height: viewport.height })
        await openShell(page)

        async function rects() {
          return page.evaluate(() => {
            const read = (selector: string) => {
              const el = document.querySelector<HTMLElement>(selector)
              if (!el) return null
              const box = el.getBoundingClientRect()
              const style = getComputedStyle(el)
              const visible = box.width > 0
                && box.height > 0
                && style.display !== 'none'
                && style.visibility !== 'hidden'
                && Number(style.opacity) > 0
              return visible
                ? { left: box.left, top: box.top, right: box.right, bottom: box.bottom, width: box.width, height: box.height }
                : null
            }
            return {
              topbar: read('.topbar'),
              dock: read('[data-testid="dock-host"]'),
              bottomSheet: read('[data-testid="bottom-sheet"]'),
              topDrop: read('[data-testid="top-drop-panel"]'),
              rightPanel: read('.rs-panel'),
              viewport: { width: window.innerWidth, height: window.innerHeight },
              horizontalScroll: document.documentElement.scrollWidth > window.innerWidth + 1,
            }
          })
        }

        function expectInside(rect: Rect, name: string) {
          expect(rect.left, `${name} 左缘越界`).toBeGreaterThanOrEqual(-0.5)
          expect(rect.top, `${name} 顶缘越界`).toBeGreaterThanOrEqual(-0.5)
          expect(rect.right, `${name} 右缘越界`).toBeLessThanOrEqual(viewport.width + 0.5)
          expect(rect.bottom, `${name} 底缘越界`).toBeLessThanOrEqual(viewport.height + 0.5)
        }

        // 1) 可见入口：底栏「上拉」按钮 → 大面板；关闭后焦点回到该按钮。
        const pullUp = page.locator('[data-testid="dock-pullup"]')
        await expect(pullUp).toBeVisible()
        await pullUp.click()
        await page.waitForTimeout(350)
        const bottomOpen = await rects()
        expect(bottomOpen.horizontalScroll, '上拉面板打开后不得有横向滚动').toBe(false)
        expect(bottomOpen.bottomSheet, '上拉面板必须可见').not.toBeNull()
        expect(await page.locator('[data-testid="bottom-sheet"]').getAttribute('aria-modal')).toBe('true')
        expectInside(bottomOpen.bottomSheet!, '上拉面板')
        if (bottomOpen.topbar) {
          expect(overlaps(bottomOpen.bottomSheet, bottomOpen.topbar, 0), '上拉面板压住顶栏').toBe(false)
        }
        if (bottomOpen.dock) {
          expect(overlaps(bottomOpen.bottomSheet, bottomOpen.dock, 0), '上拉面板压住底栏').toBe(false)
        }
        expect(bottomOpen.rightPanel, '上拉面板打开时右槽必须退场').toBeNull()

        await page.locator('[data-testid="bottom-sheet-close"]').click()
        await page.waitForTimeout(300)
        await expect(page.locator('[data-testid="bottom-sheet"]')).toHaveCount(0)
        await expect(pullUp).toBeFocused()

        // 2) 互斥：右槽打开时用 Ctrl+Shift+J 打开上拉面板，右槽必须关闭；
        //    再按 Esc 关闭上拉，焦点回到底栏入口。
        const rail = page.locator('.rs-toggle')
        if (await rail.count()) {
          await rail.click()
          await page.waitForTimeout(250)
          await expect(page.locator('.rs-panel')).toBeVisible()
        }
        await page.keyboard.press('Control+Shift+J')
        await page.waitForTimeout(350)
        const mutual = await rects()
        expect(mutual.horizontalScroll, '上拉面板与右槽互斥后不得横向滚动').toBe(false)
        expect(mutual.bottomSheet, 'Ctrl+Shift+J 必须打开上拉面板').not.toBeNull()
        expect(mutual.rightPanel, '上拉面板打开时右槽必须关闭').toBeNull()
        expectInside(mutual.bottomSheet!, '上拉面板（互斥）')
        await page.keyboard.press('Escape')
        await page.waitForTimeout(300)
        await expect(page.locator('[data-testid="bottom-sheet"]')).toHaveCount(0)
        await expect(pullUp).toBeFocused()

        // 3) 顶部下拉：可见入口打开 → 不压顶栏/底栏/右槽；Esc 关闭并归还焦点。
        const topTrigger = page.locator('[data-testid="topbar-dropdown-trigger"]')
        await expect(topTrigger).toBeVisible()
        await topTrigger.click()
        await page.waitForTimeout(350)
        const top = await rects()
        expect(top.horizontalScroll, '顶部下拉打开后不得有横向滚动').toBe(false)
        expect(top.topDrop, '顶部下拉必须可见').not.toBeNull()
        await expect(page.locator('[data-testid="top-drop-panel"]')).not.toHaveAttribute('aria-modal', 'true')
        expectInside(top.topDrop!, '顶部下拉')
        if (top.topbar) {
          expect(overlaps(top.topDrop, top.topbar, 0), '顶部下拉压住顶栏').toBe(false)
        }
        if (top.dock) {
          expect(overlaps(top.topDrop, top.dock, 0), '顶部下拉压住底栏').toBe(false)
        }
        expect(top.rightPanel, '顶部下拉打开时右槽必须退场').toBeNull()

        await page.keyboard.press('Escape')
        await page.waitForTimeout(300)
        await expect(page.locator('[data-testid="top-drop-panel"]')).toHaveCount(0)
        await expect(topTrigger).toBeFocused()

        await page.screenshot({
          path: `test-results/shell-panels-${viewport.width}x${viewport.height}.png`,
          fullPage: false,
        })
      })
    }
  })

  test('marguerite-night 右下角背景安全区：背景被压暗且在前景之下', async ({ page }) => {
    await page.addInitScript(() => {
      try { localStorage.setItem('marguerite-theme', 'marguerite-night') } catch {}
    })
    await page.setViewportSize({ width: 1024, height: 550 })
    await openShell(page)
    const skip = page.getByRole('button', { name: /skip/i })
    if (await skip.count()) await skip.click().catch(() => {})
    await page.waitForSelector('.marguerite-ridge__safety', { timeout: 20_000 })

    const safety = await page.evaluate(() => {
      const el = document.querySelector<HTMLElement>('.marguerite-ridge__safety')!
      const host = document.querySelector<HTMLElement>('.marguerite-ridge')!
      const box = el.getBoundingClientRect()
      return {
        rect: { left: box.left, top: box.top, right: box.right, bottom: box.bottom, width: box.width, height: box.height },
        viewport: { width: innerWidth, height: innerHeight },
        pointerEvents: getComputedStyle(el).pointerEvents,
        backgroundImage: getComputedStyle(el).backgroundImage,
        hostZ: getComputedStyle(host).zIndex,
      }
    })
    // 右下角安全区尺寸与位置：只覆盖角落，不碰中心主体。
    expect(safety.rect.width).toBeGreaterThan(0)
    expect(safety.rect.height).toBeGreaterThan(0)
    expect(safety.rect.left).toBeGreaterThanOrEqual(safety.viewport.width / 2)
    expect(safety.rect.top).toBeGreaterThanOrEqual(safety.viewport.height / 3)
    expect(safety.rect.right).toBeLessThanOrEqual(safety.viewport.width + 0.5)
    expect(safety.rect.bottom).toBeLessThanOrEqual(safety.viewport.height + 0.5)
    // 它是背景层（host z=-1），不会盖住任何前景控件；且不接收指针事件。
    expect(safety.hostZ).toBe('-1')
    expect(safety.pointerEvents).toBe('none')
    expect(safety.backgroundImage).toContain('radial-gradient')
  })
})
