import { readFileSync } from 'node:fs'
import { test, expect } from '@playwright/test'

const CONTROL_URL = '/control/'
const LIVE = process.env.OPENSQUILLA_E2E_LIVE === '1'

/**
 * 无真实网关时给「最近任务」台账喂一份稳定会话列表：命令面板的 Recent tasks
 * 与左栏会话台账都读 sessions.list。
 *
 * `methods` / `extraPayloads` 让调用方声明额外能力与方法响应，避免每条用例
 * 复制一整套 WS 握手桩。
 */
async function mockSessionLedger(
  page: import('@playwright/test').Page,
  options: { methods?: string[]; extraPayloads?: Record<string, unknown> } = {},
) {
  await page.route('**/api/approvals', route => route.fulfill({ json: { pending: [] } }))
  await page.routeWebSocket(/\/ws$/, ws => {
    const response = (id: string, payload: unknown) => ws.send(JSON.stringify({ type: 'res', id, ok: true, payload }))
    ws.send(JSON.stringify({ type: 'event', event: 'connect.challenge', payload: {} }))
    ws.onMessage(message => {
      const frame = JSON.parse(String(message))
      if (frame.type !== 'req') return
      if (frame.method === 'connect') {
        ws.send(JSON.stringify({ protocol: 3, policy: { tick_interval_ms: 600000 }, features: { methods: options.methods ?? [] } }))
        return
      }
      const payloads: Record<string, unknown> = {
        'agents.list': { agents: [] },
        'chat.history': { messages: [], has_more: false },
        'commands.list_for_surface': { commands: [] },
        'config.get': { squilla_router: { enabled: false }, permissions: {}, skills: {} },
        'sessions.list': {
          sessions: [
            { key: 'agent:main:webchat:session-alpha', title: 'Quarterly plan', updatedAt: 300 },
            { key: 'agent:main:webchat:session-beta', title: 'Release checklist', updatedAt: 200 },
            { key: 'agent:main:webchat:session-gamma', title: 'Bug triage', updatedAt: 100 },
          ].map(({ key, title, updatedAt }) => ({
            key, title, sessionKind: 'chat', surface: 'webchat', conversationKind: 'direct',
            effectiveAgentId: 'main', updatedAt, messageCount: 3, status: 'ok', runStatus: 'idle',
          })),
          has_more: false,
        },
        'sessions.messages.subscribe': { subscribed: true, replay_complete: true, current_stream_seq: 0, run_status: 'idle' },
        'usage.status': { sessions: [] },
        ...options.extraPayloads,
      }
      response(frame.id, payloads[frame.method] ?? {})
    })
  })
}

test.describe('Orchestration submission isolation', () => {
  const sessionA = 'agent:main:webchat:orchestration-a'
  const sessionB = 'agent:main:webchat:orchestration-b'

  for (const scenario of ['unchanged', 'edited', 'switched', 'failed', 'unsupported'] as const) {
    test(`delayed orchestration preserves the correct draft: ${scenario}`, async ({ page }) => {
      const requests: Array<{ message: string; sessionKey: string; form: string }> = []
      let finish: ((ok: boolean) => void) | undefined
      let ordinarySends = 0
      await page.addInitScript(() => {
        localStorage.setItem('marguerite.chat.orchestration.v1', JSON.stringify({
          form: 'subagent', agents: ['coder'], teams: [], swarmOn: false,
          swarmSize: 3, modeKey: 'standard_doit', capabilities: [], confirmed: false,
        }))
      })
      await page.route('**/api/approvals', route => route.fulfill({ json: { pending: [] } }))
      await page.routeWebSocket(/\/ws$/, ws => {
        const response = (id: string, payload: unknown) => ws.send(JSON.stringify({ type: 'res', id, ok: true, payload }))
        ws.send(JSON.stringify({ type: 'event', event: 'connect.challenge', payload: {} }))
        ws.onMessage(message => {
          const frame = JSON.parse(String(message))
          if (frame.type !== 'req') return
          if (frame.method === 'connect') {
            ws.send(JSON.stringify({ protocol: 3, policy: { tick_interval_ms: 600000 }, features: { methods: scenario === 'unsupported' ? [] : ['orchestrate.run'] } }))
            return
          }
          if (frame.method === 'orchestrate.run') {
            requests.push(frame.params)
            finish = ok => response(frame.id, { ok, taskId: 'isolated-task', error: ok ? undefined : 'verification blocked' })
            return
          }
          if (frame.method === 'chat.send') ordinarySends += 1
          const payloads: Record<string, unknown> = {
            'agents.list': { agents: [] },
            'chat.history': { messages: [], has_more: false },
            'commands.list_for_surface': { commands: [] },
            'config.get': { squilla_router: { enabled: false }, permissions: {}, skills: {} },
            'sessions.list': {
              sessions: [sessionA, sessionB].map((key, index) => ({
                key, title: `Orchestration ${index ? 'B' : 'A'}`, sessionKind: 'chat', surface: 'webchat',
                conversationKind: 'direct', effectiveAgentId: 'main', updatedAt: 200 - index,
                messageCount: 0, status: 'ok', runStatus: 'idle',
              })), has_more: false,
            },
            'sessions.messages.subscribe': { subscribed: true, replay_complete: true, current_stream_seq: 0, run_status: 'idle' },
            'usage.status': { sessions: [] },
          }
          response(frame.id, payloads[frame.method] ?? {})
        })
      })
      if (scenario === 'edited') await page.clock.install()
      await page.goto(`${CONTROL_URL}chat?session=${encodeURIComponent(sessionA)}`)
      const draft = page.locator('.chat-textarea')
      const send = page.locator('.chat-send-btn[aria-label="Send"]')
      await expect(draft).toBeVisible()
      await draft.fill('original orchestration request')
      await expect(send).toBeEnabled()
      await send.click()
      if (scenario === 'unsupported') {
        await expect(page.getByText('This gateway does not support orchestration.', { exact: false })).toBeVisible()
        await draft.press('Enter')
        await expect(send).toBeEnabled()
        await expect(draft).toHaveValue('original orchestration request')
        expect(requests).toHaveLength(0)
        expect(ordinarySends).toBe(0)
        return
      }
      await expect.poll(() => requests.length).toBe(1)
      expect(requests[0]).toMatchObject({ sessionKey: sessionA, message: 'original orchestration request', form: 'subagent' })
      await expect(send).toBeDisabled()
      await draft.press('Enter')
      expect(requests).toHaveLength(1)
      expect(ordinarySends).toBe(0)

      if (scenario === 'edited') {
        await draft.fill('new draft while the original runs')
        await page.clock.fastForward(121000)
        await expect(send).toBeDisabled()
      }
      if (scenario === 'switched') {
        await page.locator('.sidebar-history-row[data-family="chats"]')
          .filter({ hasText: 'Orchestration B' }).locator('.sidebar-history-item').click()
        await expect.poll(() => new URL(page.url()).searchParams.get('session')).toBe(sessionB)
        await draft.fill('draft belonging to B')
        await expect(send).toBeEnabled()
      }
      if (!finish) throw new Error('orchestration RPC was not captured')
      finish(scenario !== 'failed')
      if (scenario === 'switched') {
        await page.locator('.sidebar-history-row[data-family="chats"]')
          .filter({ hasText: 'Orchestration A' }).locator('.sidebar-history-item').click()
        await expect.poll(() => new URL(page.url()).searchParams.get('session')).toBe(sessionA)
        await expect(draft).toHaveValue('original orchestration request')
        await expect(send).toBeEnabled()
        await page.locator('.sidebar-history-row[data-family="chats"]')
          .filter({ hasText: 'Orchestration B' }).locator('.sidebar-history-item').click()
        await expect.poll(() => new URL(page.url()).searchParams.get('session')).toBe(sessionB)
        await expect(draft).toHaveValue('draft belonging to B')
      } else {
        if (scenario !== 'unchanged') await expect(send).toBeEnabled()
        await expect(draft).toHaveValue(scenario === 'unchanged' ? '' : scenario === 'edited'
          ? 'new draft while the original runs' : 'original orchestration request')
      }
      if (scenario === 'failed') await expect(page.getByText('Orchestration submit failed: verification blocked')).toBeVisible()
      expect(requests).toHaveLength(1)
      expect(ordinarySends).toBe(0)
    })
  }
})

test.describe('Chat Page', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto(CONTROL_URL)
    // Wait for WebSocket connection
    await page.waitForSelector('.status-band__chip--conn', { timeout: 10000 })
  })

  test('team picker Escape restores keyboard focus without clearing the draft or selection', async ({ page }) => {
    await page.setViewportSize({ width: 1100, height: 760 })
    await page.getByRole('button', { name: 'New task', exact: true }).click()
    const draft = page.locator('.chat-textarea')
    await draft.fill('Keep this local draft')
    // 紧凑编排把 team 入口收进「编排模式」叠层：簇未展开时按钮在 DOM 里但不可见。
    const cluster = page.getByTestId('composer-mode-cluster')
    await expect(cluster).toHaveAttribute('aria-expanded', 'false')
    await cluster.click()
    await expect(cluster).toHaveAttribute('aria-expanded', 'true')
    const trigger = page.getByTestId('chat-orchestration-btn-team')
    await trigger.click()
    const team = page.locator('.orch-team').first()
    await page.keyboard.press('Tab')
    await expect(team).toBeFocused()
    await page.keyboard.press('Space')
    await expect(team).toHaveAttribute('aria-pressed', 'true')
    await page.keyboard.press('Escape')
    await expect(page.locator('.orch-team')).toHaveCount(0)
    await expect(trigger).toBeFocused()
    await expect(trigger).toHaveAttribute('aria-expanded', 'false')
    await expect(draft).toHaveValue('Keep this local draft')
    await page.keyboard.press('Enter')
    await expect(team).toHaveAttribute('aria-pressed', 'true')
    await page.keyboard.press('Escape')
    await expect(trigger).toBeFocused()
    await expect(page.locator('.orch-team')).toHaveCount(0)
    await expect(draft).toHaveValue('Keep this local draft')
  })

  test('shows the shipped delivery contract without changing team selection', async ({ page }) => {
    await page.setViewportSize({ width: 1100, height: 760 })
    // 交付合同由网关 teams.contracts.list 下发；本机代理的后端没有浏览器凭据，
    // 该方法整块缺席。这里下发仓库里已发货的那份 JSON
    // （core/src/agent/contracts/delivery_squad.json），断言仍对着唯一真源内容。
    const shippedContracts = JSON.parse(
      readFileSync(new URL('../../core/src/agent/contracts/delivery_squad.json', import.meta.url), 'utf8'),
    )
    await mockSessionLedger(page, {
      methods: ['teams.contracts.list'],
      extraPayloads: { 'teams.contracts.list': { ok: true, items: shippedContracts } },
    })
    await page.goto(`${CONTROL_URL}chat/new?agent=main`)
    const cluster = page.getByTestId('composer-mode-cluster')
    await cluster.click()
    await expect(cluster).toHaveAttribute('aria-expanded', 'true')
    const trigger = page.getByTestId('chat-orchestration-btn-team')
    await trigger.click()

    const details = page.getByTestId('team-contract-details-delivery_squad')
    await expect(details).toBeVisible()
    await expect(page.locator('.orch-team').filter({ hasText: '产品研发·全栈交付团' }))
      .toContainText('贴着客户真实环境把产品从需求做到可用交付')
    await details.click()

    const sheet = page.locator('.tool-sheet')
    await expect(sheet).toContainText('编排完成门禁（CompletionGate 离线核验）+ lead 综合裁决')
    await expect(sheet).toContainText('成员声明的交付文件在磁盘真实存在且可读')
    await expect(sheet).toContainText('以验收标准为准绳设计并执行测试')
    await expect(sheet).toContainText('不把未执行的用例写成通过')
    await expect(sheet).toContainText('可复现测试命令')
    await expect(sheet).toContainText('每条结论带证据')
    await expect(sheet).toContainText('Human decisions')
    await expect(sheet.locator('.team-contract-detail__mode')).toHaveCSS('margin-top', '4px')
    await expect(sheet.locator('.team-contract-detail h5').first()).toHaveCSS('margin-top', '12px')
    await expect(sheet.locator('.team-contract-detail__hint').first()).toHaveCSS('margin-top', '4px')
    await expect(trigger).toHaveAttribute('aria-haspopup', 'dialog')

    await page.keyboard.press('Escape')
    await expect(sheet).toHaveCount(0)
    await expect(page.locator('.orch-popover')).toBeVisible()
    await expect(trigger).toHaveAttribute('aria-expanded', 'true')
    await expect(details).toBeFocused()
    const team = page.locator('.orch-team').filter({ hasText: '产品研发·全栈交付团' })
    await team.click()
    await expect(team).toHaveAttribute('aria-pressed', 'true')
    await team.click()
    await expect(team).toHaveAttribute('aria-pressed', 'false')
  })

  test('page loads with correct title', async ({ page }) => {
    await expect(page).toHaveTitle(/Marguerite/)
  })

  test('workspace rail shows three destinations plus one New task action', async ({ page }) => {
    // Task 1.4：首屏目的地 = 模式首页/Projects/Assets + CTA，footer Settings
    // 是第 5 个；四个模式 tab 属于独立工作区轴。Market 不再占首屏 pinned 位。
    const rail = page.locator('.workspace-rail')
    await expect(rail.locator('.workspace-rail__nav').first().getByRole('button')).toHaveText([
      'Home', 'Projects', 'Assets',
    ])
    await expect(rail.locator('.workspace-rail__cta')).toHaveCount(1)
    await expect(rail.locator('.workspace-rail__nav')).toHaveCount(1)
    await expect(page.locator('.sidebar-core')).toHaveCount(0)
    await expect(page.locator('.sidebar-nav-group-toggle')).toHaveCount(0)

    // 完整索引收进「全部工具」（默认折叠），展开后恢复 Work flat + 五分组。
    await page.getByTestId('workspace-all-tools').click()
    await expect(page.locator('[data-tools-group="Work"]')).toBeVisible()
    await expect(page.locator('[data-tools-path="/skills"]')).toBeVisible()
    await expect(page.locator('[data-tools-path="/cron"]')).toHaveCount(1)
    await expect(page.locator('[data-tools-path="/usage"]')).toHaveCount(1)
    await expect(page.locator('[data-tools-path="/market"]')).toHaveCount(1)

    // Chat stays the dedicated New-chat action. Long-lived Agent management and
    // the old Build disclosure are intentionally absent from the primary rail.
    await expect(page.locator('[data-tools-path="/chat"]')).toHaveCount(0)
    await expect(page.locator('[data-tools-path="/agents"]')).toHaveCount(0)
    await expect(page.locator('.sidebar-nav-group-toggle')).toHaveCount(0)
  })

  test('command palette opens on recent tasks, not on a list of destinations', async ({ page }) => {
    await mockSessionLedger(page)
    await page.reload()
    // 等到会话台账真的落到左栏，再断言「最近任务」的静止态。
    await expect(page.locator('.sidebar-history-list')).toBeVisible()
    await page.locator('.sidebar-cmd-btn').click()
    const palette = page.getByRole('dialog', { name: 'Search and go to' })
    await expect(palette).toBeVisible()

    // Untyped state answers "which task?" — the button promises task search, so
    // destinations must not be the resting content.
    await expect(palette.locator('.cmdp-group-label')).toHaveText(['Recent tasks'])
    await expect(palette.locator('.cmdp-option__label')).toHaveText([
      'Quarterly plan',
      'Release checklist',
      'Bug triage',
    ])
    for (const name of ['Overview', 'Skills & Channels', 'Cron']) {
      await expect(palette.getByRole('option', { name, exact: true })).toHaveCount(0)
    }
  })

  test('command palette keeps the Skills & Channels hub together in Work', async ({ page }) => {
    await page.locator('.sidebar-cmd-btn').click()
    const palette = page.getByRole('dialog', { name: 'Search and go to' })
    await expect(palette).toBeVisible()

    // Destinations surface by name rather than by default, so the grouping
    // contract is asserted against a query that matches the whole hub.
    await palette.getByRole('combobox').fill('channels')
    // 每行现在带类型标签（如 "Skills & Channels Work"），按行主标题断言而不是整行可访问名。
    for (const name of ['Skills & Channels', 'Channels']) {
      await expect(palette.getByRole('option', { name: new RegExp(`^${name} `) })).toBeVisible()
    }
    const labels = await palette.locator('.cmdp-option__label').allTextContents()
    expect(labels.indexOf('Channels')).toBe(labels.indexOf('Skills & Channels') + 1)
    await expect(palette.getByRole('option', { name: 'Agents', exact: true })).toHaveCount(0)
    await expect(palette.locator('.cmdp-group-label', { hasText: /^Build$/ })).toHaveCount(0)
    await expect(palette.locator('.cmdp-group-label', { hasText: /^Work$/ })).toBeVisible()

    // Usage and Logs stay reachable from their own band despite being off the rail.
    await palette.getByRole('combobox').fill('usage')
    await expect(palette.locator('.cmdp-group-label', { hasText: /^Work$/ })).toBeVisible()
    await expect(palette.getByRole('option', { name: /^View usage\b/ })).toBeVisible()

    await palette.getByRole('combobox').fill('logs')
    await expect(palette.locator('.cmdp-group-label', { hasText: /^Overview$/ })).toBeVisible()
    await expect(palette.getByRole('option', { name: /^Logs\b/ })).toBeVisible()
  })

  test('Overview and Skills & Channels own disjoint route families', async ({ page }) => {
    // 左栏常驻位收进「全部工具」，分组归属改由页面内的 hub 导航承载。
    const overviewHub = page.getByRole('navigation', { name: 'View usage' })
    const skillsChannelsHub = page.getByRole('navigation', { name: 'Skills & Channels' })
    for (const [path, tab] of [['overview', 'Overview'], ['usage', 'Usage']] as const) {
      await page.goto(CONTROL_URL + path)
      await expect(overviewHub.getByRole('link', { name: tab, exact: true })).toHaveAttribute('aria-current', 'page')
      await expect(skillsChannelsHub).toHaveCount(0)
    }
    // Logs 直接挂在 Overview 家族下（面包屑回链），不属于 Skills & Channels。
    await page.goto(CONTROL_URL + 'logs')
    await expect(
      page.getByRole('navigation', { name: 'Breadcrumb' }).getByRole('link', { name: 'Overview', exact: true }),
    ).toHaveAttribute('href', /\/overview$/)
    await expect(skillsChannelsHub).toHaveCount(0)
    for (const [path, tab] of [['skills', 'Skills'], ['channels', 'Channels']] as const) {
      await page.goto(CONTROL_URL + path)
      await expect(skillsChannelsHub.getByRole('link', { name: tab, exact: true })).toHaveAttribute('aria-current', 'page')
      await expect(overviewHub).toHaveCount(0)
    }
  })

  test('Skills and Channels use canonical route links through history and reload', async ({ page }) => {
    await page.goto(CONTROL_URL + 'skills')
    let hub = page.getByRole('navigation', { name: 'Skills & Channels' })
    const skills = hub.getByRole('link', { name: 'Skills', exact: true })
    const channels = hub.getByRole('link', { name: 'Channels', exact: true })

    await expect(skills).toHaveAttribute('aria-current', 'page')
    await expect(channels).not.toHaveAttribute('aria-current', 'page')
    await channels.click()
    await expect(page).toHaveURL(/\/channels$/)
    await expect(channels).toHaveAttribute('aria-current', 'page')

    await page.goBack()
    await expect(page).toHaveURL(/\/skills$/)
    await expect(skills).toHaveAttribute('aria-current', 'page')

    await page.reload()
    hub = page.getByRole('navigation', { name: 'Skills & Channels' })
    await expect(hub.getByRole('link', { name: 'Skills', exact: true }))
      .toHaveAttribute('aria-current', 'page')
  })

  test('Overview exposes only Overview and Usage while keeping Logs directly reachable', async ({ page }) => {
    await page.goto(CONTROL_URL + 'overview')
    const hub = page.getByRole('navigation', { name: 'View usage' })
    const status = hub.getByRole('link', { name: 'Overview', exact: true })
    const usage = hub.getByRole('link', { name: 'Usage', exact: true })

    await expect(hub.getByRole('link')).toHaveCount(2)
    await expect(status).toHaveAttribute('aria-current', 'page')
    await expect(hub.getByRole('link', { name: 'Logs', exact: true })).toHaveCount(0)
    await usage.click()
    await expect(page).toHaveURL(/\/usage$/)
    await expect(usage).toHaveAttribute('aria-current', 'page')

    await page.goBack()
    await expect(page).toHaveURL(/\/overview$/)
    await expect(status).toHaveAttribute('aria-current', 'page')

    await page.goto(CONTROL_URL + 'logs')
    await expect(page).toHaveURL(/\/logs$/)
    await expect(page.getByRole('heading', { name: 'Logs', level: 1 })).toBeVisible()
  })

  test('can navigate between views', async ({ page }) => {
    // 首屏三条主路由直接可点；Market 在「全部工具」的 Settings 分组。
    const rail = page.locator('.workspace-rail')
    for (const [path, url] of [
      ['/sessions', /\/sessions/],
      ['/task', /\/task/],
      ['/artifacts', /\/artifacts/],
    ] as const) {
      await rail.locator(`[data-workspace-item="${path}"]`).click()
      await expect(page).toHaveURL(url)
    }

    await page.getByTestId('workspace-all-tools').click()
    await page.locator('[data-tools-path="/market"]').click()
    await expect(page).toHaveURL(/\/market/)

    // New task is instant (no modal): the single Office CTA drops straight to
    // a draft. Non-icon mode no longer renders a duplicate App pinned row.
    await page.getByTestId('workspace-mode-office').click()
    await expect(page).toHaveURL(/\/task/)
    await rail.getByRole('button', { name: 'New task', exact: true }).click()
    await expect(page.getByRole('dialog', { name: 'New chat' })).toHaveCount(0)
    await expect(page).toHaveURL(/\/chat\/new\?agent=[a-z0-9_-]+$/i)

    // 路由与深链没有删：旧目的地仍可按 URL 直达。
    for (const path of ['overview', 'skills', 'cron']) {
      await page.goto(CONTROL_URL + path)
      await expect(page).toHaveURL(new RegExp(`/${path}$`))
    }
  })

  test('sidebar conversation list is free of raw identifiers', async ({ page }) => {
    // The family filter chips were retired with the Recents-only sidebar.
    await expect(page.locator('.sidebar-filter-chip')).toHaveCount(0)

    // 无数据时左栏台账整体不渲染，这里喂一份稳定会话让列表真的出现。
    await mockSessionLedger(page)
    await page.reload()
    const history = page.locator('.sidebar-history-list')
    await expect(history).toBeVisible()
    await expect(history.locator('.sidebar-history-row')).toHaveCount(3)
    await expect(history).toContainText('Quarterly plan')
    await expect(history).toContainText('Release checklist')
    await expect(history).toContainText('Bug triage')

    const sidebarText = await page.locator('.sidebar').innerText()
    expect(sidebarText).not.toMatch(/agent:[a-z0-9_-]+:[a-z0-9_-]+:/i)
    expect(sidebarText).not.toMatch(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/i)

    // Contract-gap chips stay hidden unless the debug feature flag is on.
    await expect(page.locator('.sidebar-history-gap')).toHaveCount(0)
  })

  for (const width of [1440, 1100]) {
    test(`theme menu picks a mode at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 })
      const html = page.locator('html')
      await page.evaluate(() => localStorage.setItem('marguerite-theme', 'light'))
      await page.reload()
      await expect(html).toHaveAttribute('data-theme', 'light')

      const overflow = page.getByTestId('topbar-overflow-trigger')
      if (width === 1100) {
        await expect(page.locator('.topbar')).toHaveClass(/topbar--compact/)
      } else {
        await expect(page.locator('.topbar')).toHaveClass(/topbar--full/)
      }
      // 语言/主题/音乐在所有档位都收进「更多」：先展开菜单，再操作主题。
      await overflow.click()
      const themeButton = page.getByRole('button', { name: 'Theme', exact: true })
      await themeButton.click()
      const menu = page.getByRole('menu', { name: 'Theme', exact: true })
      await expect(menu).toBeVisible()
      await expect(menu.getByRole('menuitemradio', { name: 'Light' })).toHaveAttribute('aria-checked', 'true')
      await menu.getByRole('menuitemradio', { name: 'Dark' }).click()
      await expect(html).toHaveAttribute('data-theme', 'dark')
      await expect(menu).toHaveCount(0)
      await expect(themeButton).toBeFocused()

      await themeButton.click()
      await page.keyboard.press('Escape')
      await expect(menu).toHaveCount(0)
      await expect(themeButton).toBeFocused()
      await expect(html).toHaveAttribute('data-theme', 'dark')
      if (width === 1100) {
        await expect(overflow).toHaveAttribute('aria-expanded', 'true')
        await page.keyboard.press('Escape')
        await expect(overflow).toHaveAttribute('aria-expanded', 'false')
        await expect(overflow).toBeFocused()
        await overflow.click()
        await expect(menu).toHaveCount(0)
        await page.getByRole('heading', { name: 'New task', level: 1 }).click()
        await expect(overflow).toHaveAttribute('aria-expanded', 'false')
      }
    })
  }

  for (const channel of ['internal', 'public']) {
    test(`desktop titlebar reserves its measured width (${channel})`, async ({ page }, testInfo) => {
      await page.setViewportSize({ width: 1440, height: 900 })
      await page.addInitScript(({ channel }) => {
        Reflect.set(window, '__TAURI__', {
          window: { getCurrentWindow: () => ({ isMaximized: async () => false }) },
        })
        Reflect.set(window, 'MargueriteDesktop', {
          getAppVersionInfo: () => new Promise(resolve => {
            Reflect.set(window, 'resolveTestBuildChannel', () => resolve({ buildChannel: channel }))
          }),
        })
      }, { channel })
      await page.reload()
      const controls = page.locator('.title-bar-controls')
      await expect(controls).toBeVisible()
      await page.waitForFunction(() => typeof Reflect.get(window, 'resolveTestBuildChannel') === 'function')
      await page.evaluate(() => Reflect.get(window, 'resolveTestBuildChannel')())
      await expect(page.getByTestId('titlebar-edition-badge')).toHaveCount(channel === 'internal' ? 1 : 0)

      // 语言/主题在所有档位都收进「更多」：先展开菜单，横条上只留状态与通知。
      const overflow = page.getByTestId('topbar-overflow-trigger')
      await overflow.click()
      await expect(overflow).toHaveAttribute('aria-expanded', 'true')

      for (const locale of ['en', 'zh-Hans']) {
        if (locale !== 'en') {
          await page.getByTestId('language-switcher-trigger').click()
          await page.getByTestId(`language-option-${locale}`).click()
        }
        await expect.poll(() => page.locator('.topbar-right').evaluate(el => {
          const controls = document.querySelector('.title-bar-controls')!
          return parseFloat(getComputedStyle(el).paddingInlineEnd) - Math.ceil(controls.getBoundingClientRect().width)
        })).toBe(4)
        const themeButton = page.getByRole('button', { name: locale === 'en' ? 'Theme' : '主题', exact: true })
        await expect.poll(async () => {
          const buttonBox = await themeButton.boundingBox()
          const controlsBox = await controls.boundingBox()
          return buttonBox && controlsBox ? controlsBox.x - buttonBox.x - buttonBox.width : -1
        }).toBeGreaterThanOrEqual(0)
        await themeButton.click()
        const menu = page.locator('.theme-menu[role="menu"]').filter({ has: page.locator('.theme-menu__item--more') })
        await expect(menu).toBeVisible()
        await page.screenshot({ path: testInfo.outputPath(`titlebar-${locale}.png`) })
        await page.keyboard.press('Escape')
        await expect(menu).toHaveCount(0)
        await expect(themeButton).toBeFocused()
      }
      await page.setViewportSize({ width: 1100, height: 760 })
      await overflow.click()
      await expect(overflow).toHaveAttribute('aria-expanded', 'true')
    })
  }

  test('chat composer exposes a labelled input and a content-gated send control', async ({ page }) => {
    // 本机代理后端没有浏览器凭据时 WS 停在 reconnecting，发送键按契约保持禁用；
    // 本条要验的是「空输入禁用 / 有内容才可发」，先把连接钉成就绪态。
    await mockSessionLedger(page)
    await page.goto(CONTROL_URL + 'chat')
    await page.waitForSelector('.status-band__chip--conn', { timeout: 10000 })

    const composer = page.locator('.chat-composer')
    await expect(composer).toBeVisible()

    // 旧断言只有两条 toBeVisible：一个空壳输入区（没有占位文案、发送键永远禁用）
    // 同样全绿。这里钉真实可访问名、真实占位文案，以及「空输入禁用 / 有内容才可发送」。
    const textarea = composer.locator('.chat-textarea')
    await expect(textarea).toHaveAttribute('aria-label', 'Message to send')
    // 裸 /chat 是空会话台面（chat.placeholder）；草稿路由 /chat/new 才用落地文案。
    await expect(textarea).toHaveAttribute('placeholder', 'Send a message...')
    await expect(textarea).toBeEditable()

    // 发送/停止键共用 .chat-send-btn（v-if/v-else 互斥渲染），按 aria-label 取发送键，
    // 避免流式态下误命中停止键。
    const send = composer.locator('.chat-send-btn[aria-label="Send"]')
    await expect(send).toBeVisible()
    await expect(send).toBeDisabled()
    await textarea.fill('e2e composer probe')
    await expect(textarea).toHaveValue('e2e composer probe')
    await expect(send).toBeEnabled()

    // 草稿路由仍用落地文案（ChatView isNewChatLanding），与空会话台面区分。
    await page.goto(CONTROL_URL + 'chat/new?agent=main')
    await expect(page.locator('.chat-textarea')).toHaveAttribute('placeholder', 'Assign a task or ask anything')
  })

  test('connection status shows a unified readiness label', async ({ page }) => {
    const connPill = page.locator('.topbar .status-band__chip--conn')
    await expect(connPill).toBeVisible()

    // 连接态在根节点 data-connection 与圆点 .is-<state> 上；chip 的类名是静态的
    // `status-band__chip--conn`，不再承载 readiness 值（旧断言读它必然全红）。
    const band = page.locator('.topbar [data-testid="topbar-status-band"]')
    const state = await band.getAttribute('data-connection')
    expect(['ready', 'connecting', 'preview_only', 'not_ready', 'disconnected']).toContain(state)
    await expect(connPill.locator('.status-band__dot')).toHaveClass(new RegExp(`(^|\\s)is-${state}(\\s|$)`))
    const labels: Record<string, string> = {
      ready: 'Connected',
      connecting: 'Connecting',
      preview_only: 'Preview backend',
      not_ready: 'Not ready',
      disconnected: 'Disconnected',
    }
    await expect(connPill.locator('.status-band__label')).toHaveText(labels[state as string])
  })

  test('no console errors on load', async ({ page }) => {
    const errors: string[] = []
    page.on('console', msg => {
      if (msg.type() === 'error') {
        errors.push(msg.text())
      }
    })

    // 开发机上 18790 常驻真实网关，Vite 代理会把页面的 /api 探针转过去；本页没有
    // 浏览器凭据，浏览器据此把每次探测记成 401 资源错误（宿主鉴权状态，非页面缺陷）。
    // 把探针钉成确定响应（顺序：后注册的路由优先），让「干净装载无 console error」
    // 在任何环境都可复现，同时任何真实页面错误仍然判红。
    await mockSessionLedger(page)
    await page.route('**/api/**', route => route.fulfill({ json: {} }))
    await page.route('**/api/approvals', route => route.fulfill({ json: { pending: [] } }))
    await page.route('**/api/health', route => route.fulfill({ json: { status: 'ok', engine: 'rust' } }))

    await page.goto(CONTROL_URL)
    await page.waitForLoadState('networkidle')

    // Filter out non-critical errors
    const criticalErrors = errors.filter(e =>
      !e.includes('Source map') &&
      !e.includes('favicon') &&
      !e.includes('net::ERR_BLOCKED_BY_CLIENT')
    )

    expect(criticalErrors).toHaveLength(0)
  })
})

test.describe('Chat Interaction', () => {
  test.beforeEach(async ({ page }) => {
    await page.goto(CONTROL_URL + 'chat')
    await page.waitForSelector('.status-band__chip--conn', { timeout: 10000 })
  })

  test('can type in chat input', async ({ page }) => {
    const textarea = page.locator('.chat-textarea')
    await textarea.fill('Hello, this is a test message')
    await expect(textarea).toHaveValue('Hello, this is a test message')
  })

  test('sidebar toggle works on mobile viewport', async ({ page }) => {
    await page.setViewportSize({ width: 375, height: 667 })

    // Mobile collapses the sidebar to an overlay; the topbar toggle reopens it.
    const sidebar = page.locator('.sidebar')
    await expect(sidebar).not.toHaveClass(/docked/)

    await page.click('.topbar-toggle')
    await expect(sidebar).toHaveClass(/docked/)

    await page.click('.sidebar-brand .sidebar-dock-toggle')
    await expect(sidebar).not.toHaveClass(/docked/)
  })
})

test.describe('Visual Regression', () => {
  // Live runs seed real sessions into the sidebar, so the pixel baselines
  // only hold against a clean instance (the default, non-live suite).
  test.skip(LIVE, 'Visual baselines assume a clean sidebar; skipped in live runs.')

  // Live data and wall-clock content are masked so the baseline pins the
  // chrome: sidebar core/footer, composer, and chat surface.
  const dynamicRegions = (page: import('@playwright/test').Page) => [
    page.locator('.sidebar-history'),
    page.locator('.empty-state__greeting'),
  ]

  test('chat page screenshot matches baseline', async ({ page }) => {
    await page.goto(CONTROL_URL + 'chat')
    await page.waitForSelector('.status-band__chip--conn', { timeout: 10000 })
    await page.waitForTimeout(500) // Let animations settle

    await expect(page).toHaveScreenshot('chat-page.png', {
      maxDiffPixels: 100,
      mask: dynamicRegions(page),
    })
  })

  test('dark mode screenshot', async ({ page }) => {
    await page.goto(CONTROL_URL + 'chat')
    await page.waitForSelector('.status-band__chip--conn', { timeout: 10000 })

    // Force dark theme
    await page.evaluate(() => {
      document.documentElement.setAttribute('data-theme', 'dark')
      localStorage.setItem('marguerite-theme', 'dark')
    })
    await page.waitForTimeout(300)

    await expect(page).toHaveScreenshot('chat-page-dark.png', {
      maxDiffPixels: 100,
      mask: dynamicRegions(page),
    })
  })
})
