import { expect, test, type Locator, type Page } from '@playwright/test'

test.use({ viewport: { width: 1600, height: 1000 } })

const PROJECT_ID = 'st_e2e_selection'
const E2E_GATEWAY_TOKEN = 'e2e-local-gateway-token'

interface FixtureState {
  project: Record<string, any>
  searches: string[]
  clipPosts: Record<string, unknown>[]
  dispositionPosts: Record<string, unknown>[]
  rpcMethods: string[]
}

function videoAsset(id: string, shotId: string, extra: Record<string, unknown> = {}) {
  return {
    id,
    kind: 'video',
    name: `${id}.mp4`,
    relPath: `${id}.mp4`,
    bytes: 2048,
    sha256: 'f'.repeat(64),
    durationSec: 5,
    createdAt: '2026-11-10T08:00:00.000Z',
    origin: 'generation',
    tags: [],
    text: 'ferry sea railing',
    lineage: { shotId, jobId: 'job_1', promptVersionId: 'pv_1' },
    ...extra,
  }
}

function buildProject(): Record<string, any> {
  return {
    schemaVersion: 1,
    id: PROJECT_ID,
    title: 'Ferry 10s (e2e)',
    revision: 1,
    createdAt: '2026-11-10T08:00:00.000Z',
    updatedAt: '2026-11-10T08:00:00.000Z',
    brief: { logline: 'A ferry crosses the strait.', genre: '', style: '', aspectRatio: '16:9', language: 'en' },
    scenes: [{ id: 'sc_1', index: 1, slug: 'scene-1', location: 'strait', timeOfDay: 'dusk', synopsis: '', shotIds: ['sh_1', 'sh_2'] }],
    shots: [
      { id: 'sh_1', sceneId: 'sc_1', index: 1, title: 'Ferry approach', durationSec: 5, action: 'ferry approaches', dialogue: '', audioNote: '', stage: { durationSec: 5, blocking: [{ actor: 'lead', position: 'center', facing: 'toward', distanceM: 1.5, action: 'board the ferry' }] }, promptVersions: [], status: 'generated', selectedClipAssetId: 'as_1' },
      { id: 'sh_2', sceneId: 'sc_1', index: 2, title: 'Wake trail', durationSec: 5, action: 'wake trail', dialogue: '', audioNote: '', stage: { durationSec: 5 }, promptVersions: [], status: 'generated' },
    ],
    assets: [
      videoAsset('as_1', 'sh_1', {
        review: { status: 'succeeded', toolVersion: 'rk-1.2.0', verdict: { code: 'PASS', reason: 'Duration and cuts within spec.' }, evidenceLine: 'probe 5.00s · 0 cuts' },
      }),
      videoAsset('as_2', 'sh_1', {
        text: 'ferry alternate take',
        review: { status: 'succeeded', verdict: { code: 'RETRY', reason: 'Camera drift above threshold.' } },
      }),
      videoAsset('as_3', 'sh_1', { durationSec: 8, text: 'ferry long take' }),
      videoAsset('as_4', 'sh_2', { text: 'wake trail behind ferry' }),
      {
        id: 'as_5', kind: 'image', name: 'as_5.png', relPath: 'as_5.png', bytes: 512,
        sha256: 'e'.repeat(64), createdAt: '2026-11-10T08:00:00.000Z', origin: 'frame',
        tags: [], text: 'first frame', lineage: { shotId: 'sh_1', sourceAssetId: 'as_1' },
      },
      videoAsset('as_6', 'sh_2', { text: 'harbor wide' }),
    ],
    jobs: [],
    canvas: { nodes: [], viewport: { x: 0, y: 0, zoom: 1 } },
    workflow: { nodes: [], edges: [] },
  }
}

const PNG_1PX = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
  'base64',
)

async function installStudioBackend(page: Page, options: { emptyLibrary?: boolean; skillsError?: boolean } = {}): Promise<FixtureState> {
  const state: FixtureState = {
    project: buildProject(),
    searches: [],
    clipPosts: [],
    dispositionPosts: [],
    rpcMethods: [],
  }
  if (options.emptyLibrary) state.project.assets = []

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
    body: JSON.stringify({ pending: [] }),
  }))

  await page.route('**/api/studio/**', async route => {
    const request = route.request()
    const url = new URL(request.url())
    const path = url.pathname
    const method = request.method()
    const json = (payload: unknown) => route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(payload),
    })

    if (path.endsWith('/api/studio/capabilities')) {
      return json({
        ok: true,
        video: {
          available: true,
          providerId: 'mock-provider',
          model: 'mock-video-1',
          limits: { aspectRatio: '16:9', nativeSize: '1280x720', clipSeconds: 10, durationAdvisory: true, aspectAdvisory: false, note: '' },
          quota: null,
          quotaError: '',
        },
      })
    }
    if (path.endsWith('/api/studio/projects') && method === 'GET') {
      return json({ ok: true, projects: [{ id: PROJECT_ID, title: state.project.title, revision: state.project.revision }] })
    }
    if (path.endsWith(`/api/studio/projects/${PROJECT_ID}`) && method === 'GET') {
      return json({ ok: true, project: state.project })
    }
    if (path.endsWith(`/api/studio/projects/${PROJECT_ID}`) && method === 'PUT') {
      const body = request.postDataJSON() as Record<string, unknown>
      delete body.baseRevision
      state.project = { ...body, revision: state.project.revision + 1 }
      return json({ ok: true, project: state.project })
    }
    if (/\/assets$/.test(path) && method === 'GET') {
      const q = (url.searchParams.get('q') || '').toLowerCase()
      state.searches.push(q)
      const items = (state.project.assets as Record<string, any>[])
        .filter(asset => !q || String(asset.text).toLowerCase().includes(q) || String(asset.name).toLowerCase().includes(q))
        .map(asset => ({ asset, score: 1, matchedFields: ['text'] }))
      return json({ ok: true, items })
    }
    if (path.endsWith('/selected-clip') && method === 'POST') {
      const body = request.postDataJSON() as { assetId?: string; clear?: boolean }
      state.clipPosts.push(body)
      const shotId = path.split('/shots/')[1].split('/')[0]
      const shot = (state.project.shots as Record<string, any>[]).find(item => item.id === shotId)
      if (body.clear) delete shot.selectedClipAssetId
      else shot.selectedClipAssetId = body.assetId
      state.project.revision += 1
      return json({ ok: true, shotId, selectedClipAssetId: body.clear ? null : body.assetId })
    }
    if (path.endsWith('/disposition') && method === 'POST') {
      const body = request.postDataJSON() as { action: string; targetSec?: number }
      state.dispositionPosts.push(body)
      const assetId = path.split('/assets/')[1].split('/')[0]
      const asset = (state.project.assets as Record<string, any>[]).find(item => item.id === assetId)
      asset.disposition = { action: body.action, targetSec: body.targetSec }
      state.project.revision += 1
      return json({ ok: true, asset })
    }
    if (path.includes('/api/studio/media/')) {
      if (path.endsWith('.png') || path.endsWith('/as_5')) {
        return route.fulfill({ status: 200, contentType: 'image/png', body: PNG_1PX })
      }
      return route.fulfill({ status: 200, contentType: 'video/mp4', body: Buffer.alloc(0) })
    }
    return json({ ok: true })
  })

  await page.routeWebSocket(/\/ws$/, ws => {
    ws.onMessage(raw => {
      let frame: { type?: string; id?: unknown; method?: string }
      try {
        frame = JSON.parse(String(raw))
      } catch {
        return
      }
      if (frame.type !== 'req' || frame.id === undefined) return
      state.rpcMethods.push(String(frame.method))
      if (frame.method === 'connect') {
        ws.send(JSON.stringify({
          protocol: 3,
          policy: { tick_interval_ms: 30_000 },
          auth: { principal: { isOwner: true } },
          features: { methods: [] },
        }))
        return
      }
      const payloads: Record<string, unknown> = {
        'agents.list': { agents: [] },
        'commands.list_for_surface': { commands: [] },
        'config.get': { squilla_router: { enabled: false, rollout_phase: 'observe', tiers: {} }, permissions: {}, skills: {} },
        'onboarding.status': { audioConfigured: false },
        'usage.status': { sessions: [] },
        'sessions.list': { sessions: [], has_more: false },
        'skills.list': {
          skills: [{ name: 'storyboard', description: 'Plan a shot sequence from a script.', status: 'ready', triggers: ['storyboard'] }],
        },
        'chat.history': { messages: [] },
      }
      if (frame.method === 'skills.list' && options.skillsError) {
        ws.send(JSON.stringify({
          type: 'res', id: frame.id, ok: false,
          error: { code: 'SKILLS_UNAVAILABLE', message: 'skills offline' },
        }))
        return
      }
      ws.send(JSON.stringify({
        type: 'res',
        id: frame.id,
        ok: true,
        payload: payloads[String(frame.method)] ?? {},
      }))
    })
    ws.send(JSON.stringify({ type: 'event', event: 'connect.challenge', payload: {} }))
  })
  return state
}

/**
 * Vite 自起场景没有 Rust 网关注入的 #Marguerite-data[data-ws-token]。真实产品
 * 由 rpc store 在挂载前把该 token 写入 sessionStorage；这里补同一引导，避免
 * 未拦截的 /api/design 请求带着空凭据打到开发代理。夹具仍校验 Bearer，鉴权不被跳过。
 */
async function installDesignBackend(page: Page): Promise<void> {
  await page.addInitScript(token => {
    if (!sessionStorage.getItem('marguerite.wsToken')) {
      sessionStorage.setItem('marguerite.wsToken', token)
    }
  }, E2E_GATEWAY_TOKEN)

  const docId = 'ds_e2e_selection'
  const now = '2026-12-05T08:00:00.000Z'
  const artboardFields: Array<[string, unknown]> = [
    ['name', '画板 1'],
    ['width', 1440],
    ['height', 900],
    ['x', 0],
    ['y', 0],
    ['background', 'bg'],
    ['order', 'a0'],
  ]
  let ops: Record<string, any>[] = artboardFields.map(([path, value], index) => ({
    id: `seed:ab:${path}`,
    actor: 'system',
    clock: index + 1,
    k: 'ab',
    aid: 'artboard:main',
    path,
    value,
  }))
  const actors: Record<string, Record<string, unknown>> = {}

  await page.route('**/api/design/**', async route => {
    const request = route.request()
    const authorization = request.headers().authorization || ''
    if (authorization !== `Bearer ${E2E_GATEWAY_TOKEN}`) {
      return route.fulfill({
        status: 401,
        contentType: 'application/json',
        body: JSON.stringify({ error: 'UNAUTHORIZED', message: 'missing e2e token' }),
      })
    }

    const url = new URL(request.url())
    const path = url.pathname
    const method = request.method()
    const json = (payload: unknown, status = 200) => route.fulfill({
      status,
      contentType: 'application/json',
      body: JSON.stringify(payload),
    })
    const meta = {
      schemaVersion: 1,
      id: docId,
      title: 'E2E Design',
      createdAt: now,
      updatedAt: now,
      rev: ops.length,
      lamport: ops.reduce((max, op) => Math.max(max, Number(op.clock) || 0), 0),
      actors,
    }

    if (path.endsWith('/api/design/docs') && method === 'GET') {
      return json({ ok: true, docs: [{ id: docId, title: meta.title, rev: meta.rev, updatedAt: now, actors: 1 }] })
    }
    if (path.endsWith(`/api/design/docs/${docId}`) && method === 'GET') {
      return json({ ok: true, doc: meta, ops })
    }
    if (path.endsWith(`/api/design/docs/${docId}/join`) && method === 'POST') {
      const body = request.postDataJSON() as Record<string, any>
      const actor = { ...body, status: 'active', joinedAt: Date.now(), updatedAt: Date.now() }
      actors[body.id] = actor
      return json({ ok: true, actor })
    }
    if (path.endsWith(`/api/design/docs/${docId}/ops`) && method === 'GET') {
      const since = Number(url.searchParams.get('since') || 0)
      // 真实接口是长轮询；夹具短暂等待，避免空结果忙循环，同时不引入测试断言 sleep。
      if (since >= ops.length && Number(url.searchParams.get('wait') || 0) > 0) {
        await new Promise(resolve => setTimeout(resolve, 200))
      }
      const currentSince = Number(url.searchParams.get('since') || 0)
      return json({
        ok: true,
        ops: ops.slice(currentSince),
        since: currentSince,
        next: ops.length,
        rev: ops.length,
        serverTime: Date.now(),
      })
    }
    if (path.endsWith(`/api/design/docs/${docId}/ops`) && method === 'POST') {
      const body = request.postDataJSON() as { actor?: string; ops?: Record<string, any>[] }
      const accepted = body.ops || []
      ops = [...ops, ...accepted]
      return json({ ok: true, accepted, rev: ops.length })
    }
    if (path.endsWith(`/api/design/docs/${docId}/presence`) && method === 'GET') {
      return json({ ok: true, serverTime: Date.now(), presence: [], actors: Object.values(actors), rev: ops.length })
    }
    if (path.endsWith(`/api/design/docs/${docId}/presence`) && method === 'POST') {
      const body = request.postDataJSON() as Record<string, unknown>
      return json({
        ok: true,
        presence: { ...body, status: 'active', at: Date.now(), serverTime: Date.now() },
        serverTime: Date.now(),
      })
    }
    if (path.endsWith(`/api/design/docs/${docId}/versions`) && method === 'GET') {
      return json({ ok: true, versions: [] })
    }
    return json({ ok: false, error: `unhandled design fixture: ${method} ${path}` }, 404)
  })
}

async function openStudio(page: Page) {
  await page.goto('/control/studio')
  // 2026-11-25 改版后制片台画布优先：底表默认收起，资产库要走灵动岛开关打开。
  await expect(page.getByTestId('studio-island-assets')).toBeVisible()
  await page.getByTestId('studio-island-assets').click()
  await expect(page.getByTestId('studio-assets')).toBeVisible()
}

async function boxOf(locator: Locator) {
  const box = await locator.boundingBox()
  expect(box).not.toBeNull()
  return box!
}

function expectInside(inner: { x: number; y: number; width: number; height: number }, outer: { x: number; y: number; width: number; height: number }) {
  expect(inner.y).toBeGreaterThanOrEqual(outer.y - 1)
  expect(inner.y + inner.height).toBeLessThanOrEqual(outer.y + outer.height + 1)
}

test.describe('Studio selection and asset library', () => {
  test('grid renders every asset with clip/verdict badges and a reachable clip action', async ({ page }) => {
    const state = await installStudioBackend(page)
    await openStudio(page)

    const cards = page.getByTestId('studio-asset-card')
    await expect(cards).toHaveCount(6)

    const body = page.locator('.assets__body')
    const bodyBox = await boxOf(body)
    const firstRow = cards.nth(0)
    expectInside(await boxOf(firstRow), bodyBox)
    await expect(firstRow.locator('.asset__name')).toBeVisible()

    const clipBadge = page.getByTestId('studio-asset-clip-badge')
    await expect(clipBadge).toHaveCount(1)
    await expect(clipBadge).toHaveText('clip')
    await expect(cards.filter({ has: page.getByTestId('studio-asset-clip-badge') })).toHaveCount(1)

    const verdicts = page.getByTestId('studio-asset-verdict')
    await expect(verdicts).toHaveCount(2)
    await expect(verdicts.filter({ hasText: 'PASS' })).toBeVisible()
    await expect(verdicts.filter({ hasText: 'RETRY' })).toBeVisible()

    await expect(page.getByTestId('studio-assets')).toHaveScreenshot('studio-selection-grid.png', { animations: 'disabled' })

    await cards.nth(1).click()
    const footer = page.locator('.assets__detail')
    await expect(footer).toBeVisible()
    const clipToggle = page.getByTestId('studio-clip-toggle')
    await expect(clipToggle).toBeVisible()
    await expect(clipToggle).toHaveText('Set as clip')
    expectInside(await boxOf(clipToggle), await boxOf(footer))

    await expect(page.getByTestId('studio-assets')).toHaveScreenshot('studio-selection-detail.png', { animations: 'disabled' })

    await clipToggle.click()
    await expect.poll(() => state.clipPosts.length).toBe(1)
    expect(state.clipPosts[0]).toEqual({ assetId: 'as_2' })
    await expect(clipToggle).toHaveText('Clear clip')
    await expect(cards.nth(1).getByTestId('studio-asset-clip-badge')).toBeVisible()
    await expect(cards.nth(0).getByTestId('studio-asset-clip-badge')).toHaveCount(0)
  })

  test('search no-match is distinct from an empty library; clearing restores the grid', async ({ page }) => {
    const state = await installStudioBackend(page)
    await openStudio(page)
    await expect(page.getByTestId('studio-asset-card')).toHaveCount(6)

    const search = page.getByTestId('studio-asset-search')
    await search.fill('zzz-no-match')
    const empty = page.getByTestId('studio-assets-empty')
    await expect(empty).toBeVisible()
    await expect(empty).toContainText('No matches')
    await expect(empty).not.toContainText('No assets yet')
    await expect(page.getByTestId('studio-asset-card')).toHaveCount(0)
    await expect(page.getByTestId('studio-assets-load-case')).toHaveCount(0)

    await search.fill('ferry')
    await expect(page.getByTestId('studio-asset-card')).toHaveCount(4)
    await expect(page.locator('.asset__hit').first()).toContainText('matched:')
    expect(state.searches).toContain('ferry')

    await search.fill('')
    await expect(page.getByTestId('studio-asset-card')).toHaveCount(6)
    await expect(page.getByTestId('studio-assets-empty')).toHaveCount(0)
  })

  test('empty library offers guidance with a reachable acceptance-case action', async ({ page }) => {
    await installStudioBackend(page, { emptyLibrary: true })
    await openStudio(page)

    const empty = page.getByTestId('studio-assets-empty')
    await expect(empty).toBeVisible()
    await expect(empty).toContainText('No assets yet')
    const guide = page.getByTestId('studio-assets-load-case')
    await expect(guide).toBeVisible()
    await expect(guide).toBeEnabled()
    await expect(guide).toHaveText('Load 10s acceptance case')
    expectInside(await boxOf(guide), await boxOf(page.locator('.assets__body')))
  })

  test('duration mismatch exposes reachable disposition actions and records the verdict', async ({ page }) => {
    const state = await installStudioBackend(page)
    await openStudio(page)

    await page.getByTestId('studio-asset-card').nth(2).click()
    const mismatch = page.getByTestId('studio-disposition')
    await expect(mismatch).toBeVisible()
    await expect(mismatch).toContainText('spec 5 s')
    await expect(mismatch).toContainText('+3 s')

    const footer = page.locator('.assets__detail')
    for (const id of ['studio-dispose-crop', 'studio-dispose-accept', 'studio-dispose-rerun']) {
      const button = page.getByTestId(id)
      await expect(button).toBeVisible()
      await button.scrollIntoViewIfNeeded()
      expectInside(await boxOf(button), await boxOf(footer))
    }

    await page.getByTestId('studio-dispose-accept').click()
    await expect.poll(() => state.dispositionPosts.length).toBe(1)
    expect(state.dispositionPosts[0]).toMatchObject({ action: 'accept' })
    await expect(page.locator('.detail__disp')).toContainText('disposition recorded: accept')
    await expect(page.getByTestId('studio-dispose-accept')).toHaveCount(0)
  })
})

test.describe('LibTV-inspired Studio workflows', () => {
  test('workflow dialog restores focus and opens the prompt inspector', async ({ page }) => {
    const errors: string[] = []
    page.on('console', message => {
      if (message.type() === 'error') errors.push(message.text())
    })
    const state = await installStudioBackend(page)
    await openStudio(page)

    // 2026-11-25 改版后工作流面板挂在灵动岛开关上（旧 `studio-fold-workflow` 已下线）。
    await page.getByTestId('studio-island-workflow').click()
    const opener = page.getByTestId('studio-workflow-open')
    await opener.click()
    await expect(page.getByRole('dialog', { name: 'Workflow graph' })).toBeVisible()
    await page.getByTestId('studio-workflow-plan-all').click()
    await expect.poll(() => (state.project.workflow as { edges: unknown[] }).edges.length).toBe(16)
    const edgeButtons = page.locator('[data-testid^="studio-workflow-edge-"]')
    await expect(edgeButtons).toHaveCount(8)
    await page.getByTestId('studio-workflow-edge-0').focus()
    await page.keyboard.press('Enter')
    await expect(edgeButtons).toHaveCount(7)
    await expect(page.getByTestId('studio-workflow-edge-0')).toBeFocused()
    await page.keyboard.press('Space')
    await expect(edgeButtons).toHaveCount(6)

    await page.keyboard.press('Escape')
    await expect(page.getByRole('dialog', { name: 'Workflow graph' })).toHaveCount(0)
    await expect(opener).toBeFocused()

    await opener.click()
    await page.getByTestId('studio-workflow-node-prompt').click()
    await expect(page.getByRole('dialog', { name: 'Workflow graph' })).toHaveCount(0)
    await expect(page.getByTestId('studio-tab-prompt')).toHaveClass(/is-active/)
    await expect(page.getByTestId('studio-tab-prompt')).toBeVisible()
    expect(errors).toEqual([])
  })

  test('Copilot discovers a skill and inserts its instruction without sending chat', async ({ page }) => {
    const errors: string[] = []
    page.on('console', message => {
      if (message.type() === 'error') errors.push(message.text())
    })
    const state = await installStudioBackend(page)
    await openStudio(page)
    await page.getByTestId('studio-toggle-copilot').click()
    expect(state.rpcMethods).not.toContain('skills.list')
    await page.getByTestId('studio-skills-toggle').click()

    const skill = page.getByTestId('studio-skill-storyboard')
    await expect(skill).toBeVisible()
    await page.getByTestId('studio-skill-search').fill('shot sequence')
    await expect(skill).toBeVisible()
    await skill.click()
    await expect(page.locator('.copilot__input')).toHaveValue(/Use skill storyboard: Plan a shot sequence from a script\./)
    await expect(page.locator('.copilot__input')).toBeFocused()
    expect(state.rpcMethods).toContain('skills.list')
    expect(state.rpcMethods).not.toContain('chat.send')
    expect(errors).toEqual([])
  })

  test('Copilot shows a recoverable error when skill discovery fails', async ({ page }) => {
    const errors: string[] = []
    page.on('console', message => {
      if (message.type() === 'error') errors.push(message.text())
    })
    await installStudioBackend(page, { skillsError: true })
    await openStudio(page)
    await page.getByTestId('studio-toggle-copilot').click()
    await page.getByTestId('studio-skills-toggle').click()

    const alert = page.getByTestId('studio-skills-error')
    await expect(alert).toBeVisible()
    await expect(alert).toContainText('skills offline')
    await expect(page.getByTestId('studio-skills-retry')).toBeVisible()
    expect(errors.length).toBeGreaterThan(0)
  })

  test('stage blocking edits update the 2D projection and submit real parameters', async ({ page }) => {
    const errors: string[] = []
    page.on('console', message => {
      if (message.type() === 'error') errors.push(message.text())
    })
    const state = await installStudioBackend(page)
    await openStudio(page)
    await page.getByTestId('studio-toggle-inspector').click()
    await page.getByTestId('studio-tab-stage').click()

    await expect(page.getByTestId('studio-stage-map-boundary')).toContainText('2D top-down schematic · not a 3D viewport')
    const blocking = page.locator('[data-stage-map-blocking="blocking:0"]')
    const before = await blocking.getAttribute('transform')
    await page.locator('.blocking select').first().selectOption('right_third')
    await expect.poll(() => blocking.getAttribute('transform')).not.toBe(before)
    await expect.poll(() => (state.project.shots[0].stage.blocking[0] as Record<string, unknown>).position).toBe('right_third')
    expect(errors).toEqual([])
  })

  test('Studio image opens as one authenticated persistent Design reference', async ({ page }) => {
    const errors: string[] = []
    const designOpsBodies: string[] = []
    let mediaAuthorization = ''
    page.on('console', message => {
      if (message.type() === 'error') errors.push(message.text())
    })
    page.on('request', request => {
      const url = request.url()
      if (request.method() === 'POST' && /\/api\/design\/docs\/[^/]+\/ops$/.test(new URL(url).pathname)) {
        designOpsBodies.push(request.postData() || '')
      }
      if (url.includes('/api/studio/media/') && url.endsWith('/as_5')) {
        mediaAuthorization = request.headers().authorization || ''
      }
    })
    await page.route('**/api/health', route => route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ status: 'ok', engine: 'rust' }),
    }))
    await installDesignBackend(page)
    await installStudioBackend(page)
    await openStudio(page)
    await page.getByTestId('studio-asset-card').nth(4).click()

    const navigated = page.waitForURL(/\/control\/design\?project=st_e2e_selection&asset=as_5/)
    await page.getByTestId('studio-open-in-design').click()
    await navigated
    await expect(page).toHaveURL(/\/control\/design$/)
    const layer = page.locator('[data-layer-id="ref:studio:st_e2e_selection:as_5"]')
    await expect(layer).toBeVisible()
    await expect(page.locator('.tree .row__name', { hasText: 'as_5.png' })).toHaveCount(1)
    await expect.poll(() => layer.locator('img').evaluate((image: HTMLImageElement) => image.naturalWidth)).toBe(1)
    await expect.poll(() => designOpsBodies.length).toBeGreaterThan(0)
    expect(designOpsBodies.join('\n')).toContain('studio://st_e2e_selection/as_5')
    expect(designOpsBodies.join('\n')).not.toContain('token=')
    expect(mediaAuthorization).toMatch(/^Bearer /)

    await page.reload()
    await expect(page.locator('.tree .row__name', { hasText: 'as_5.png' })).toHaveCount(1)
    await expect(layer).toBeVisible()
    expect(errors).toEqual([])
  })
})
