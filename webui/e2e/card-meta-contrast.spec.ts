import { test, expect, type Page } from '@playwright/test'

// 卡内 11px 元信息防回归（判据见 themes/liquid-glass/world.css §3g）。
//
// 为什么只能用真浏览器：卡面玻璃是 92% 暗纱 **之上** 再叠 12% 白 tint + 角部折射
// 高光，最终亮度只有合成后才成立 —— jsdom 不做合成，公式也算不出来。这里直接
// 截像素：取采样区域的众数颜色当"实际背景"，再和 `--text-dim` 算 WCAG 对比度。
//
// 判据：卡内 11px + `--text-dim` 的文字必须落在 ≥92% 的实底条上（`.card-meta-bar`）。
// 同一夹具里同时放一段**裸放**的同款文字作反向锚点：它必须仍 < 4.5（卡面玻璃
// 对本档实测 3.20:1）。若哪天这条反向锚点变绿，说明有人抬了卡面 alpha —— 用户
// 明确要求按 §3g 走实底条、不许抬 alpha，请连同判据一起评审，而不是悄悄放宽。

const CONTROL = '/control/'
const THEME_KEY = 'marguerite-theme'
type Rgb = [number, number, number]

async function bootGlassOnWhiteWallpaper(page: Page) {
  await page.addInitScript((k) => localStorage.setItem(k, 'liquid-glass'), THEME_KEY)
  await page.goto(CONTROL + 'chat')
  await page.waitForSelector('.status-band__chip--conn', { timeout: 20000 })
  // world.css 是懒加载的：等 `.content` 真的带上 blur（= 主题世界层已落地），
  // 不用固定 sleep 赌时序。
  await page.waitForFunction(
    () => {
      const el = document.getElementById('content')
      return !!el && getComputedStyle(el).backdropFilter.includes('blur')
    },
    undefined,
    { timeout: 20000 },
  )
  // 纯白壁纸 = 最坏档（玻璃背后的东西越亮，暗纱越吃亏）。
  await page.addStyleTag({
    content: 'html,body{background:#fff!important}.glass-backdrop{display:none!important}',
  })
}

async function injectCardFixture(page: Page) {
  await page.evaluate(() => {
    const host = document.getElementById('content')!
    const card = document.createElement('div')
    card.className = 'card'
    card.dataset.fixture = 'card-meta-contrast'
    // 固定在内容区中部：1280 宽的视口下无论 `position:fixed` 的包含块是视口还是
    // `.content`（backdrop-filter 会造一个），落点都在内容区内、不压侧栏。
    card.style.cssText = [
      'position:fixed',
      'left:520px',
      'top:120px',
      'width:280px',
      'z-index:9',
    ].join(';')

    const bare = document.createElement('div')
    bare.className = 'fixture-bare'
    bare.style.cssText = 'font-size:11px;color:var(--text-dim);padding:4px 8px'
    bare.textContent = 'meta bare'

    const veiled = document.createElement('div')
    veiled.className = 'card-meta-bar fixture-veiled'
    veiled.style.cssText = 'font-size:11px;color:var(--text-dim)'
    veiled.textContent = 'meta'

    card.append(bare, veiled)
    host.appendChild(card)
  })
  await expect(page.locator('[data-fixture="card-meta-contrast"]')).toBeVisible()
}

/** 在算好的位置截 28×8 —— 右端留白处，避开文字字形。 */
async function captureBackgroundClip(page: Page, selector: string) {
  const box = await page.locator(selector).boundingBox()
  if (!box) throw new Error(`fixture not laid out: ${selector}`)
  expect(box.width).toBeGreaterThan(80)
  return page.screenshot({
    clip: {
      x: box.x + box.width - 36,
      y: box.y + box.height / 2 - 4,
      width: 28,
      height: 8,
    },
  })
}

/** CSP 只在应用页面生效，解码挪到空白页（data: URL + canvas 读像素）。 */
async function decodePixels(page: Page, png: Buffer) {
  await page.goto('about:blank')
  const pixels = await page.evaluate(async (b64) => {
    const img = new Image()
    img.src = 'data:image/png;base64,' + b64
    await img.decode()
    const canvas = document.createElement('canvas')
    canvas.width = img.width
    canvas.height = img.height
    const ctx = canvas.getContext('2d')!
    ctx.drawImage(img, 0, 0)
    const { data } = ctx.getImageData(0, 0, canvas.width, canvas.height)
    const out: [number, number, number][] = []
    for (let i = 0; i < data.length; i += 4) out.push([data[i], data[i + 1], data[i + 2]])
    return out
  }, png.toString('base64'))
  return modeColor(pixels)
}

/** 众数颜色（量化到 4 级），跳过抗锯齿边缘与 1px 描边。 */
function modeColor(pixels: Rgb[]): Rgb {
  const buckets = new Map<string, { sample: Rgb; n: number }>()
  for (const p of pixels) {
    const key = `${p[0] >> 2},${p[1] >> 2},${p[2] >> 2}`
    const bucket = buckets.get(key)
    if (bucket) bucket.n += 1
    else buckets.set(key, { sample: p, n: 1 })
  }
  let best: { sample: Rgb; n: number } = { sample: [0, 0, 0], n: -1 }
  for (const bucket of buckets.values()) if (bucket.n > best.n) best = bucket
  return best.sample
}

function parseRgb(color: string): Rgb {
  const m = color.match(/rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)/)
  if (!m) throw new Error(`Unexpected computed color: ${color}`)
  return [Number(m[1]), Number(m[2]), Number(m[3])]
}

function channel(v: number) {
  const s = v / 255
  return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4
}

function luminance([r, g, b]: Rgb) {
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

function contrast(a: Rgb, b: Rgb) {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x)
  return (hi + 0.05) / (lo + 0.05)
}

test.describe('Card meta contrast (liquid glass, worst case)', () => {
  test('卡内 11px --text-dim 必须落在实底条上', async ({ page }) => {
    await bootGlassOnWhiteWallpaper(page)

    const dim = parseRgb(
      await page.evaluate(() => {
        const el = document.createElement('span')
        el.style.color = 'var(--text-dim)'
        document.body.appendChild(el)
        const color = getComputedStyle(el).color
        el.remove()
        return color
      }),
    )

    await injectCardFixture(page)
    // 先截两张再用空白页解码（解码会导航走，不能在两次采样之间发生）。
    const veiledPng = await captureBackgroundClip(page, '.fixture-veiled')
    const barePng = await captureBackgroundClip(page, '.fixture-bare')

    const veiledBg = await decodePixels(page, veiledPng)
    const veiled = contrast(dim, veiledBg)
    const bareBg = await decodePixels(page, barePng)
    const bare = contrast(dim, bareBg)

    const readings = {
      'text-dim': dim,
      'card-meta-bar(92%)': veiledBg,
      'card glass (bare)': bareBg,
      contrast: { veiled: Number(veiled.toFixed(2)), bare: Number(bare.toFixed(2)) },
    }
    console.log('CARD_META[worst-case white wallpaper]=' + JSON.stringify(readings))
    test.info().annotations.push({ type: 'measurement', description: JSON.stringify(readings) })

    // 判据：垫实底条后过 AA（此前白底实测 2.92，抬卡面 alpha 治不好）。
    expect(veiled, '卡内 11px --text-dim 垫实底条后必须 ≥ 4.5:1').toBeGreaterThanOrEqual(4.5)

    // 反向锚点：裸放仍是 2.92 左右 —— 证明这条规则不是空转（见文件头注释）。
    expect(bare, '裸放的 11px --text-dim 必须仍不达标（判据锚点，变绿说明有人抬了卡面 alpha）').toBeLessThan(4.5)
  })
})
