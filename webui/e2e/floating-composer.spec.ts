import { expect, test, type Page } from '@playwright/test'

const CONTROL_URL = '/control/'
const SESSION_A = 'agent:main:webchat:e2e-floating-a'
const SESSION_B = 'agent:main:webchat:e2e-floating-b'

type RpcFrame = {
  id?: string | number
  method?: string
  params?: Record<string, unknown>
  type?: string
}

function response(id: string | number | undefined, payload: unknown) {
  return JSON.stringify({ type: 'res', id, ok: true, payload })
}

function historyFor(sessionKey: string) {
  const label = sessionKey === SESSION_B ? 'Session B' : 'Session A'
  return Array.from({ length: 48 }, (_, index) => ({
    role: index % 2 === 0 ? 'user' : 'assistant',
    text: `${label} message ${index + 1}. ${'Synthetic conversation detail. '.repeat(8)}`,
    message_id: `${sessionKey.split(':').at(-1)}-${index + 1}`,
    timestamp: `2026-07-22T10:${String(index).padStart(2, '0')}:00Z`,
  }))
}

async function installMockGateway(page: Page) {
  await page.route('**/api/system/update', route => route.fulfill({
    status: 200,
    contentType: 'application/json',
    body: JSON.stringify({}),
  }))
  await page.route('**/api/elevated-mode', route => route.fulfill({
    status: 200,
    contentType: 'application/json',
    body: JSON.stringify({ enabled: false }),
  }))
  await page.route('**/api/approvals', route => route.fulfill({
    status: 200,
    contentType: 'application/json',
    body: JSON.stringify({ pending: [], mode: 'prompt', allowPatterns: [], denyPatterns: [] }),
  }))

  await page.routeWebSocket(/\/ws$/, ws => {
    ws.send(JSON.stringify({ type: 'event', event: 'connect.challenge', payload: {} }))
    ws.onMessage(message => {
      let frame: RpcFrame
      try {
        frame = JSON.parse(String(message)) as RpcFrame
      } catch {
        return
      }
      if (frame.type !== 'req') return
      const method = String(frame.method || '')

      if (method === 'connect') {
        ws.send(JSON.stringify({
          protocol: 3,
          policy: { tick_interval_ms: 30000 },
          auth: {
            runModePolicy: {
              allowedRunModes: ['safe', 'full'],
              defaultRunMode: 'full',
            },
          },
        }))
        return
      }

      if (method === 'chat.history') {
        const key = String(frame.params?.key || frame.params?.sessionKey || SESSION_A)
        ws.send(response(frame.id, {
          messages: historyFor(key),
          has_more: false,
          canonical_complete: true,
        }))
        return
      }

      if (method === 'sessions.messages.subscribe') {
        ws.send(response(frame.id, {
          subscribed: true,
          replay_complete: true,
          current_stream_seq: 0,
          run_status: 'idle',
          active_task: null,
        }))
        return
      }

      if (method === 'sandbox.run_mode.preference.get') {
        ws.send(response(frame.id, { runMode: 'full', source: 'config' }))
        return
      }

      const payloads: Record<string, unknown> = {
        'agents.list': { agents: [] },
        'commands.list_for_surface': { commands: [] },
        'config.get': {
          squilla_router: { enabled: false, rollout_phase: 'observe', tiers: {} },
          permissions: {},
          skills: {},
        },
        'onboarding.status': { audioConfigured: false },
        'sandbox.capability.status': { available: false },
        'sessions.list': {
          sessions: [
            {
              key: SESSION_B,
              title: 'Floating Session B',
              sessionKind: 'chat',
              surface: 'webchat',
              conversationKind: 'direct',
              effectiveAgentId: 'main',
              updatedAt: 200,
              messageCount: 48,
              status: 'ok',
              runStatus: 'idle',
            },
            {
              key: SESSION_A,
              title: 'Floating Session A',
              sessionKind: 'chat',
              surface: 'webchat',
              conversationKind: 'direct',
              effectiveAgentId: 'main',
              updatedAt: 100,
              messageCount: 48,
              status: 'ok',
              runStatus: 'idle',
            },
          ],
          has_more: false,
        },
        'sessions.messages.unsubscribe': { subscribed: false },
        'usage.status': { sessions: [] },
      }
      ws.send(response(frame.id, payloads[method] ?? {}))
    })
  })
}

async function openChat(page: Page, sessionKey = SESSION_A, enabled = true) {
  await page.addInitScript((preference: boolean) => {
    localStorage.setItem('marguerite.composerFx', JSON.stringify({ enabled: preference }))
  }, enabled)
  await installMockGateway(page)
  await page.goto(CONTROL_URL + 'chat?session=' + encodeURIComponent(sessionKey))
  // 芯片自 0716efd7 起为 .status-band__chip--conn；就绪态由根 .status-band 的 data-connection 表达。
  await expect(page.locator('.status-band[data-connection="ready"] .status-band__chip--conn')).toBeVisible({ timeout: 10000 })
  await expect(page.getByText('Session A message 48.', { exact: false })).toBeVisible()
  await expect.poll(() => page.locator('.chat-thread').evaluate(el => (
    el.scrollHeight > el.clientHeight
  ))).toBe(true)
}

async function scrollGap(page: Page) {
  return page.locator('.chat-thread').evaluate(el => (
    el.scrollHeight - el.scrollTop - el.clientHeight
  ))
}

/**
 * 「输入区在文档流里」的实测契约（悬浮 composer 已删除）。
 *
 * 旧契约断言 `.chat--composer-floating` + `.chat-composer--docked` 两套类名：
 * `chat-view.css` 把 dock 定义为 absolute，`chat-surface-v2.css` 再用
 * `!important` 改回 relative —— 名字和行为对不上。布局线已清掉这两套分支，
 * 现在只有一种形态，因此这里锁新契约：
 *
 *   1. dock 是 `position: relative` 的普通流内元素，且与 thread 底边**零缝隙**
 *      （`dock.top − thread.bottom = 0`）：既不覆盖正文，也不留空档；
 *   2. 向上滚动收起为单行（三段式卡片改版后收起态隐藏卡内 meta 行、只留文本域
 *      胶囊：1440×900 实测 56px，thread 高度 557 → 723），向下滚动恢复；
 *      thread 的增量必须精确等于输入区让出的高度；
 *   3. 三档视口（1440×900 / 1280×800 / 1024×768）内容列恒为 704px，
 *      1440 下左起点 449.3px，收起/恢复都不得牵动。
 */
type ComposerGeometry = {
  dockPosition: string
  dockTop: number
  threadBottom: number
  gap: number
  composerHeight: number
  threadHeight: number
  columnLeft: number
  columnWidth: number
}

async function composerGeometry(page: Page): Promise<ComposerGeometry> {
  return page.evaluate(() => {
    const dock = document.querySelector<HTMLElement>('.chat-composer-dock')!
    const thread = document.querySelector<HTMLElement>('.chat-thread')!
    const composer = document.querySelector<HTMLElement>('.chat-composer')!
    const column = document.querySelector<HTMLElement>('.chat-input-panel')!
    const dockRect = dock.getBoundingClientRect()
    const threadRect = thread.getBoundingClientRect()
    const composerRect = composer.getBoundingClientRect()
    const columnRect = column.getBoundingClientRect()
    return {
      dockPosition: getComputedStyle(dock).position,
      dockTop: dockRect.top,
      threadBottom: threadRect.bottom,
      gap: dockRect.top - threadRect.bottom,
      composerHeight: composerRect.height,
      threadHeight: threadRect.height,
      columnLeft: columnRect.left,
      columnWidth: columnRect.width,
    }
  })
}

/** 不变量：dock 在流内、不压正文、也不悬空。 */
async function expectInFlow(page: Page) {
  const geometry = await composerGeometry(page)
  expect(geometry.dockPosition, 'dock 必须在文档流内').toBe('relative')
  expect(Math.abs(geometry.gap), 'dock.top 必须等于 thread.bottom').toBeLessThanOrEqual(0.5)
  return geometry
}

/**
 * 收起/恢复带高度过渡：类名先变、高度后到位。连续两次读数一致才算稳定，
 * 避免把过渡中间帧当成最终几何（实测恢复瞬间会读到 158.28 vs 197.39）。
 */
async function settleComposer(page: Page): Promise<ComposerGeometry> {
  let previous = Number.NaN
  for (let attempt = 0; attempt < 60; attempt += 1) {
    const current = await composerGeometry(page)
    if (Math.abs(current.composerHeight - previous) < 0.05) return current
    previous = current.composerHeight
    await page.waitForTimeout(50)
  }
  return composerGeometry(page)
}

const CONTENT_COLUMN_WIDTH = 704
const VIEWPORTS = [
  { width: 1440, height: 900 },
  { width: 1280, height: 800 },
  { width: 1024, height: 768 },
]

for (const viewport of VIEWPORTS) {
  test.describe(`in-flow composer at ${viewport.width}×${viewport.height}`, () => {
    test.use({ viewport })

    test('sits in the document flow and retracts to a single row on scroll', async ({ page }) => {
      await openChat(page)
      const chat = page.locator('.chat')
      const thread = page.locator('.chat-thread')

      await thread.evaluate(el => { el.scrollTop = el.scrollHeight })
      await expect.poll(() => scrollGap(page)).toBeLessThan(2)

      const expanded = await settleComposer(page)
      expect(expanded.dockPosition, 'dock 必须在文档流内').toBe('relative')
      expect(Math.abs(expanded.gap), 'dock.top 必须等于 thread.bottom').toBeLessThanOrEqual(0.5)
      expect(expanded.columnWidth, '内容列宽度不得被收起功能牵动')
        .toBeCloseTo(CONTENT_COLUMN_WIDTH, 0)
      if (viewport.width === 1440) {
        expect(expanded.columnLeft, '1440 下内容列左起点').toBeCloseTo(449.3, 0)
        // 无真实 auto_1m 状态时不渲染占位行，thread 才拿得到完整高度。
        expect(expanded.threadHeight, '1440 展开态 thread 高度').toBeCloseTo(557, 0)
        // 类 iOS 改版把「编排 / 团队 / 蜂群 / 能力 / 记忆」等常驻入口收进 ⌘「能力托盘」
        // 浮层，托盘默认 visibility:hidden（保留布局、不可点击，见 .chat-composer-tray）。
        // 交付团快捷键就在托盘内的「编排」分组里，且紧凑态下该分组默认 display:none。
        // 因此必须先开托盘、再展开「编排」，才能验证它仍是 30px 图标形态
        // （能力不减、只减常驻按钮）；验证后逐级收起，避免影响后续收起态读数。
        const trayToggle = page.getByTestId('composer-capability-tray')
        await trayToggle.click()
        await expect(trayToggle).toHaveAttribute('aria-expanded', 'true')
        const modeClusterTrigger = page.getByTestId('composer-mode-cluster')
        await expect(modeClusterTrigger, '打开能力托盘后编排入口必须可见').toBeVisible()
        await modeClusterTrigger.click()
        await expect(modeClusterTrigger).toHaveAttribute('aria-expanded', 'true')
        const deliverySquad = page.getByTestId('chat-delivery-squad')
        await expect(deliverySquad, '展开编排浮层后交付团快捷键必须可见').toBeVisible()
        const deliverySquadBox = await deliverySquad.boundingBox()
        expect(deliverySquadBox?.width, '交付团快捷键不得撑宽工具条').toBeCloseTo(30, 0)
        await expect(
          deliverySquad.locator('.icon').first(),
          '紧凑快捷键必须保留可见图标',
        ).toBeVisible()
        await expect(
          deliverySquad.locator('.chat-delivery-squad__label'),
          '紧凑快捷键必须隐藏换行文字',
        ).toBeHidden()
        await modeClusterTrigger.click()
        await expect(modeClusterTrigger).toHaveAttribute('aria-expanded', 'false')
        await trayToggle.click()
        await expect(trayToggle).toHaveAttribute('aria-expanded', 'false')
        // canCollapse() 要求焦点不在输入区其它控件上（打开过浮层后焦点落在按钮）。
        // 页面初始态本来就是焦点在 textarea 上，这里把它还原成用户「正在输入」的
        // 常态，否则下面的滚轮收起会被正确判定为「不收起」而假红。
        await page.locator('.chat-textarea').focus()
      }

      await thread.hover({ position: { x: 120, y: 120 } })
      await page.mouse.wheel(0, -400)
      await expect(chat).toHaveClass(/chat--composer-collapsed/)

      const collapsed = await settleComposer(page)
      expect(collapsed.dockPosition).toBe('relative')
      expect(Math.abs(collapsed.gap)).toBeLessThanOrEqual(0.5)
      expect(collapsed.columnWidth, '收起后内容列宽度不变')
        .toBeCloseTo(expanded.columnWidth, 1)
      expect(collapsed.columnLeft, '收起后内容列左起点不变')
        .toBeCloseTo(expanded.columnLeft, 1)
      if (viewport.width === 1440) {
        // 同一布局基线下，收起态由不变量推导：557 + (222 - 56) = 723；
        // 下方「thread 增量必须精确等于输入区让出的高度」会反向校验本推导。
        expect(collapsed.composerHeight, '1440 收起态单行高度').toBeCloseTo(56, 0)
        expect(collapsed.threadHeight, '1440 收起态 thread 高度').toBeCloseTo(723, 0)
      } else {
        // 收起态 = 单行编辑区胶囊（跨三档视口恒为 56px）：三段式卡片改版把
        // 卡内 meta 行（上下文压力 + 缓存）在收起态 display:none，只留文本域一行；
        // 旧基线 124px 含 meta 行，随该改版失效（见 ChatComposer.vue 折叠态注释）。
        expect(collapsed.composerHeight, '收起后必须是单行高度').toBeCloseTo(56, 0)
      }
      expect(collapsed.composerHeight, '收起必须变矮').toBeLessThan(expanded.composerHeight)
      expect(
        collapsed.threadHeight - expanded.threadHeight,
        'thread 的增量必须精确等于输入区让出的高度',
      ).toBeCloseTo(expanded.composerHeight - collapsed.composerHeight, 1)

      await page.mouse.wheel(0, 40)
      await expect(chat).not.toHaveClass(/chat--composer-collapsed/)

      const restored = await settleComposer(page)
      expect(restored.dockPosition).toBe('relative')
      expect(Math.abs(restored.gap)).toBeLessThanOrEqual(0.5)
      expect(restored.composerHeight, '向下滚动后恢复原高度')
        .toBeCloseTo(expanded.composerHeight, 1)
      expect(restored.threadHeight, '向下滚动后 thread 恢复原高度')
        .toBeCloseTo(expanded.threadHeight, 1)
      expect(restored.columnLeft).toBeCloseTo(expanded.columnLeft, 1)
      expect(restored.columnWidth).toBeCloseTo(expanded.columnWidth, 1)
    })
  })
}

test('floating composer reacts only to user scroll and resets across sessions', async ({ page }) => {
  await openChat(page)
  const chat = page.locator('.chat')
  const thread = page.locator('.chat-thread')

  // 旧写法断言「悬浮形态存在」；新契约是「只有一种流内形态」。
  await expect(page.locator('.chat-composer-dock')).toHaveCSS('position', 'relative')
  await thread.evaluate(el => { el.scrollTop = el.scrollHeight })
  await expect.poll(() => scrollGap(page)).toBeLessThan(2)
  await expectInFlow(page)

  await thread.hover({ position: { x: 120, y: 120 } })
  await page.mouse.wheel(0, -400)
  await expect(chat).toHaveClass(/chat--composer-collapsed/)

  await page.mouse.wheel(0, 40)
  await expect(chat).not.toHaveClass(/chat--composer-collapsed/)

  // A large programmatic move (history prepend/anchor/minimap shape) only
  // synchronizes the baseline and must not retract the composer.
  await thread.evaluate(el => { el.scrollTop = 0 })
  await expect(chat).not.toHaveClass(/chat--composer-collapsed/)

  const latest = page.locator('.chat-jump-latest')
  await expect(latest).toBeVisible()
  await latest.click()
  await expect(chat).not.toHaveClass(/chat--composer-collapsed/)
  await expect.poll(() => scrollGap(page)).toBeLessThan(2)

  const textarea = page.locator('.chat-textarea')
  await textarea.fill(Array.from({ length: 20 }, (_, i) => `draft line ${i + 1}`).join('\n'))
  await expectInFlow(page)

  await thread.hover({ position: { x: 120, y: 120 } })
  await page.mouse.wheel(0, -400)
  await expect(chat).toHaveClass(/chat--composer-collapsed/)

  await page
    .locator('.sidebar-history-row[data-family="chats"]')
    .filter({ hasText: 'Floating Session B' })
    .locator('.sidebar-history-item')
    .click()
  await expect.poll(() => new URL(page.url()).searchParams.get('session')).toBe(SESSION_B)
  await expect(page.getByText('Session B message 48.', { exact: false })).toBeVisible()
  await expect(chat).not.toHaveClass(/chat--composer-collapsed/)
})

test('disabled retraction preference still renders the same in-flow dock', async ({ page }) => {
  await openChat(page, SESSION_A, false)
  const chat = page.locator('.chat')
  const composer = page.locator('.chat-composer')
  const thread = page.locator('.chat-thread')

  // 悬浮/停靠两套类名都已删除：只剩流内形态，偏好只控制「滚动收起」。
  await expect(chat).not.toHaveClass(/chat--composer-floating/)
  await expect(composer).not.toHaveClass(/chat-composer--floating/)
  await expect(composer).not.toHaveClass(/chat-composer--docked/)

  await thread.evaluate(el => { el.scrollTop = el.scrollHeight })
  await expect.poll(() => scrollGap(page)).toBeLessThan(2)
  const expanded = await expectInFlow(page)

  await thread.hover({ position: { x: 120, y: 120 } })
  await page.mouse.wheel(0, -400)
  await expect.poll(() => scrollGap(page)).toBeGreaterThan(100)
  await expect(chat).not.toHaveClass(/chat--composer-collapsed/)

  const afterScroll = await expectInFlow(page)
  expect(afterScroll.composerHeight, '关闭收起偏好后高度不变')
    .toBeCloseTo(expanded.composerHeight, 1)
})

test.describe('mobile and reduced motion', () => {
  test.use({ viewport: { width: 390, height: 844 }, reducedMotion: 'reduce' })

  test('keeps the mobile dock legible, bounded, and motion-reduced', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' })
    await openChat(page)
    expect(await page.evaluate(() => matchMedia('(prefers-reduced-motion: reduce)').matches))
      .toBe(true)
    await expectInFlow(page)

    const durations = await page.evaluate(() => [
      '.chat-composer',
      '.chat-collapse-region',
      '.chat-input-panel',
      '.chat-textarea',
    ].map(selector => getComputedStyle(document.querySelector<HTMLElement>(selector)!).transitionDuration))
    expect(durations).toEqual(['0s', '0s', '0s', '0s'])

    // Leave the live edge while keeping the composer expanded (a programmatic
    // move only synchronizes the baseline; it never retracts the composer).
    await page.locator('.chat-thread').evaluate(el => {
      el.scrollTop = Math.max(0, el.scrollHeight - el.clientHeight - 320)
    })
    await expect(page.locator('.chat-jump-latest')).toBeVisible()

    const mobileGeometry = await page.evaluate(() => {
      const dock = document.querySelector<HTMLElement>('.chat-composer-dock')!
      const thread = document.querySelector<HTMLElement>('.chat-thread')!
      const disclaimer = document.querySelector<HTMLElement>('.chat-ai-disclaimer')!
      const tabbar = document.querySelector<HTMLElement>('.mobile-tabbar')!
      return {
        gap: dock.getBoundingClientRect().top - thread.getBoundingClientRect().bottom,
        dockBottom: dock.getBoundingClientRect().bottom,
        disclaimerBottom: disclaimer.getBoundingClientRect().bottom,
        disclaimerInsideDock: dock.contains(disclaimer),
        tabbarTop: tabbar.getBoundingClientRect().top,
      }
    })
    // 旧断言要求免责声明自带不透明底（防「透明确认条压在正文上」）；
    // 现在免责声明在 dock 内部、dock 与 thread 零缝隙，正文永远到不了它下面。
    expect(mobileGeometry.disclaimerInsideDock, '免责声明必须在输入区内').toBe(true)
    expect(Math.abs(mobileGeometry.gap), 'dock 与 thread 必须零缝隙').toBeLessThanOrEqual(0.5)
    expect(mobileGeometry.dockBottom).toBeLessThanOrEqual(mobileGeometry.tabbarTop + 1)
    expect(mobileGeometry.disclaimerBottom).toBeLessThanOrEqual(mobileGeometry.tabbarTop + 1)
  })
})
