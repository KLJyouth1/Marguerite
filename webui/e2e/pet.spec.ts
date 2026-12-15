import { test, expect, type Locator } from '@playwright/test'

// Mallow 桌宠双端握手（/control/pet 页面 + /control/mallow-pet 悬浮窗）。
//
// 产品契约（2026-12-15 起，见 MallowPetWindow.vue / DollCompanion.vue 头注）：
// 桌宠形象由 v3 状态视频接管 —— MallowPetWindow 给 DollCompanion 显式传 `video`，
// 舞台以「状态 × 性别」的循环状态片为主形象：
//   · 舞台挂载 `.doll-video-stack`，里面是两台叠放的双缓冲 `<video>`（交叉淡化用），
//     任意时刻**恰好一台**带 `.is-active`（opacity 1）在播；片源是相对路径
//     `assets/mallow/states-v3/<clip>-<gender>.mp4`（正午待机 = idle-w.mp4）；
//   · 娃娃是动态头像：`loop` / `muted` / `playsinline` / `autoplay`，**无 controls**，
//     不提供播放 / 暂停 / 切段控件；
//   · SVG 渲染器 `svg.doll-svg` 仍保留在 DOM 里作兜底（片源放不出来时回落），
//     但视频接管时 `display:none`（同一位置只留一个形象）；无 canvas（不做 3D）；
//   · 状态来自本地真实状态机 useMallowPet（没有真实 Agent 事件就是 idle 待机，
//     绝不凭空表演 working）；状态文案 MALLOW_PET_STATE_LABELS 为中文常量；
//   · 点娃娃 = 真实摸摸头：petted 短暂态 1.5s 后回落（养成 recordPat），
//     状态片随之切到 petted-squint-smile-w.mp4 再切回 idle-w.mp4；
//   · 右键菜单：开聊天 / 勿扰 / 隐藏；**不再有换装（mode）单选项** ——
//     状态视频只有「状态 × 性别」两个维度，没有 mode 变体，mode 项点了也不会有
//     任何可见变化，已随视频接管移除。悬浮窗根背景透明。
//
// 确定性：娃娃初始态依赖真实本地时钟（早 6–10 greeting / 深夜 23–5 dozing）。
// 这里用 page.clock.install 把时钟钉在正午 12:00 —— 既不 greeting 也不 dozing，
// 初始态恒为 idle；petted 回落用 clock.fastForward 推进，避免与真实计时竞速。
//
// 前置条件：统一网关（marguerite gateway）已启动并托管 webui/dist。Mallow 本地优先，
// 不依赖 pet.* RPC，故无需后端桌宠方法。
const CONTROL_URL = '/control/'
const NOON = new Date('2026-12-03T12:00:00')
const VIDEO_DIR = 'assets/mallow/states-v3/'

function stackOf(win: Locator): Locator {
  return win.locator('.doll-video-stack')
}

/** 当前在播的那一台（双缓冲里恰好一台带 is-active）。 */
function activeVideoOf(win: Locator): Locator {
  return win.locator('video.doll-video.is-active')
}

/** 等状态视频层真挂上、在播的那台把片源落定（不给「视频还没加载」留假绿窗口）。 */
async function expectVideoStage(win: Locator): Promise<void> {
  await expect(stackOf(win)).toHaveCount(1, { timeout: 15000 })
  await expect(stackOf(win)).toBeVisible()
  await expect(activeVideoOf(win)).toHaveCount(1, { timeout: 15000 })
  await expect
    .poll(async () => activeVideoOf(win).evaluate((el) => (el as HTMLVideoElement).readyState), {
      timeout: 15000,
    })
    .toBeGreaterThanOrEqual(2)
}

test.describe('Mallow 桌宠页面握手（/control/pet）', () => {
  test.beforeEach(async ({ page }) => {
    await page.clock.install({ time: NOON })
    await page.goto(CONTROL_URL + 'pet')
    const win = page.getByTestId('mallow-pet-window')
    await expect(win).toBeVisible({ timeout: 15000 })
    await expectVideoStage(win)
  })

  test('Mallow 娃娃由状态视频呈现（循环无控件；SVG 兜底仍在且几何非空）', async ({ page }) => {
    const win = page.getByTestId('mallow-pet-window')
    const doll = win.locator('.doll')
    await expect(doll).toHaveClass(/doll--video/)
    await expect(doll).toHaveAttribute('data-state', /./)
    await expect(doll).toHaveAttribute('data-mode', /./)

    // 视频接管时 SVG 隐藏但仍在 DOM 里作兜底：viewBox 200×200、几何非空壳
    const svg = win.locator('svg.doll-svg')
    await expect(svg).toHaveCount(1)
    await expect(svg).toBeHidden()
    await expect(svg).toHaveAttribute('viewBox', '0 0 200 200')
    const shapes = await svg.evaluate(
      (el) => el.querySelectorAll('path, ellipse, circle, rect').length,
    )
    expect(shapes, 'SVG 兜底几何不得为空壳').toBeGreaterThan(10)

    // 双缓冲两台叠放，恰好一台在播；片源是相对路径（经 base 解析到 /control/assets/…）
    await expect(win.locator('video.doll-video')).toHaveCount(2)
    const active = activeVideoOf(win)
    await expect(active).toHaveCount(1)
    await expect(active).toHaveAttribute('src', `${VIDEO_DIR}idle-w.mp4`)
    const video = active
    // 娃娃是动态头像：循环、静音、内联播放、无任何播放控件
    expect(await video.evaluate((el) => (el as HTMLVideoElement).loop)).toBe(true)
    expect(await video.evaluate((el) => (el as HTMLVideoElement).muted)).toBe(true)
    expect(await video.evaluate((el) => (el as HTMLVideoElement).controls)).toBe(false)
    await expect(video).toHaveAttribute('playsinline', /.*/)
    await expect.poll(async () => video.evaluate((el) => (el as HTMLVideoElement).paused)).toBe(false)
    const box = await video.boundingBox()
    expect(box && box.width > 0 && box.height > 0).toBeTruthy()
  })

  test('舞台恰好一台渲染器：状态视频层 + 无 canvas（产品决定不做 3D）', async ({ page }) => {
    const win = page.getByTestId('mallow-pet-window')
    await expect(stackOf(win)).toHaveCount(1)
    await expect(activeVideoOf(win)).toHaveCount(1)
    // 设计稿 §1.2：不做 Live2D/VRM/3D —— 舞台上不得出现 canvas 渲染器
    expect(await win.locator('canvas').count()).toBe(0)
    const box = await stackOf(win).boundingBox()
    expect(box && box.width > 0 && box.height > 0).toBeTruthy()
  })

  test('状态文字来自真实状态机（正午=待机，观察口真实接线，不是死代码）', async ({ page }) => {
    const win = page.getByTestId('mallow-pet-window')
    // 正午无真实 Agent 事件 → 诚实待机，绝不凭空 working
    await expect(win).toHaveAttribute('data-state', 'idle')
    const status = page.getByTestId('mallow-pet-status')
    await expect(status).toBeVisible()
    await expect(status).toHaveText(/Mallow：待机/)
    await expect(win.locator('.doll')).toHaveAttribute('data-state', 'idle')
    // 待机态对应 idle 片，不是别的状态的片
    await expect(activeVideoOf(win)).toHaveAttribute('src', `${VIDEO_DIR}idle-w.mp4`)
  })

  test('视口缩放后娃娃仍完整成形', async ({ page }) => {
    const win = page.getByTestId('mallow-pet-window')
    const before = await stackOf(win).boundingBox()
    expect(before && before.width > 0 && before.height > 0).toBeTruthy()

    await page.setViewportSize({ width: 900, height: 700 })
    await expect(stackOf(win)).toBeVisible()
    const after = await stackOf(win).boundingBox()
    expect(after && after.width > 0 && after.height > 0).toBeTruthy()
    // 矢量兜底契约不变：viewBox 恒定 200×200，不随视口变形
    await expect(win.locator('svg.doll-svg')).toHaveAttribute('viewBox', '0 0 200 200')
  })

  test('点娃娃 → 真实摸摸头 petted 态进出（局部反应已接线，不是死代码）', async ({ page }) => {
    const win = page.getByTestId('mallow-pet-window')
    await expect(win).not.toHaveAttribute('data-state', 'petted')

    await page.getByTestId('mallow-pet-drag').click()
    await expect(win).toHaveAttribute('data-state', 'petted')
    await expect(win).toHaveClass(/pet-window--petted/)
    // 状态片随真实状态切换：petted 有自己的片
    await expect(activeVideoOf(win)).toHaveAttribute('src', `${VIDEO_DIR}petted-squint-smile-w.mp4`)

    // petted 是短暂表达态：MALLOW_PET_PAT_MS(1.5s) 后回落到进入前的真实态（idle）
    await page.clock.fastForward(2000)
    await expect(win).toHaveAttribute('data-state', 'idle')
    await expect(activeVideoOf(win)).toHaveAttribute('src', `${VIDEO_DIR}idle-w.mp4`)
    // 反应切换不得破坏渲染器
    await expect(stackOf(win)).toBeVisible()
  })

  test('摸摸头无错误横幅，养成徽章在场（真实事件接线）', async ({ page }) => {
    const win = page.getByTestId('mallow-pet-window')
    await page.getByTestId('mallow-pet-drag').click()
    await expect(win).toHaveAttribute('data-state', 'petted')
    // 摸摸头不是错误：error 提示面不得出现
    await expect(page.getByTestId('mallow-pet-error-hint')).toHaveCount(0)
    // 养成徽章（MallowGrowthBadge）真实挂载在角落
    await expect(page.getByTestId('mallow-pet-growth').first()).toBeVisible()
    await page.clock.fastForward(2000)
    await expect(win).toHaveAttribute('data-state', 'idle')
  })
})

test.describe('Mallow 悬浮窗握手（/control/mallow-pet）', () => {
  test.beforeEach(async ({ page }) => {
    // 桌面平台：注入 MargueriteDesktop 使 /mallow-pet 路由可达（与 Tauri 壳加载一致）
    await page.addInitScript(() => {
      ;(window as unknown as Record<string, unknown>).MargueriteDesktop = true
    })
    await page.clock.install({ time: NOON })
    await page.goto(CONTROL_URL + 'mallow-pet')
    // 悬浮窗刻意隐藏整个应用外壳：握手判据取「娃娃窗口 + 状态视频层已在播」，
    // 它比连接芯片更贴近这条路由的真实前置（Mallow 本地优先，不依赖 WS/RPC）。
    const win = page.getByTestId('mallow-pet-window')
    await expect(win).toBeVisible({ timeout: 15000 })
    await expectVideoStage(win)
  })

  test('透明舞台 + 独立状态视频层挂载（循环无控件，无 canvas）', async ({ page }) => {
    const win = page.getByTestId('mallow-pet-window')
    await expect(win).toBeVisible()
    // 悬浮窗视觉前提：窗口根背景透明（真实 Tauri 窗口透明由装饰关闭 + html/body 透明决定）
    const winBg = await win.evaluate((el) => getComputedStyle(el).backgroundColor)
    expect(winBg).toMatch(/^(rgba\(0, 0, 0, 0\)|transparent)$/)

    await expect(stackOf(win)).toHaveCount(1)
    await expect(activeVideoOf(win)).toHaveCount(1)
    expect(await win.locator('canvas').count()).toBe(0)
    const active = activeVideoOf(win)
    expect(await active.evaluate((el) => (el as HTMLVideoElement).controls)).toBe(false)
    expect(await active.evaluate((el) => (el as HTMLVideoElement).loop)).toBe(true)
    const box = await active.boundingBox()
    expect(box && box.width > 0 && box.height > 0).toBeTruthy()
  })

  test('右键菜单 → 开聊天/勿扰/隐藏（换装项已随状态视频移除）', async ({ page }) => {
    const win = page.getByTestId('mallow-pet-window')
    await win.click({ button: 'right' })
    const menu = page.getByTestId('mallow-pet-menu')
    await expect(menu).toBeVisible()
    await expect(page.getByTestId('mallow-pet-menu-open-chat')).toBeVisible()
    await expect(page.getByTestId('mallow-pet-menu-dnd')).toBeVisible()
    await expect(page.getByTestId('mallow-pet-menu-hide')).toBeVisible()
    // 状态视频没有 mode 变体：四档换装项不得再出现（可点却无响应的控件是缺陷）
    await expect(page.locator('[data-testid^="mallow-pet-menu-mode-"]')).toHaveCount(0)

    // 勿扰是真实交互：点一次 → data-dnd=true，菜单保持打开（可再点一次关掉）
    await expect(win).toHaveAttribute('data-dnd', 'false')
    await page.getByTestId('mallow-pet-menu-dnd').click()
    await expect(win).toHaveAttribute('data-dnd', 'true')
    await page.getByTestId('mallow-pet-menu-dnd').click()
    await expect(win).toHaveAttribute('data-dnd', 'false')
  })

  test('单击娃娃 → 摸摸头 petted 往返（好感反应真实接线）', async ({ page }) => {
    const win = page.getByTestId('mallow-pet-window')
    await expect(win).toHaveAttribute('data-state', 'idle')
    await page.getByTestId('mallow-pet-drag').click()
    await expect(win).toHaveAttribute('data-state', 'petted')
    await page.clock.fastForward(2000)
    await expect(win).toHaveAttribute('data-state', 'idle')
  })

  test('状态胶囊随状态机渲染（真实文案，正午待机）', async ({ page }) => {
    const status = page.getByTestId('mallow-pet-status')
    await expect(status).toBeVisible()
    await expect(status).toHaveText(/Mallow：待机/)
    await expect(page.getByTestId('mallow-pet-window')).toHaveAttribute('data-state', 'idle')
    await expect(page.getByTestId('mallow-pet-window').locator('.doll')).toHaveAttribute('data-state', 'idle')
  })
})
