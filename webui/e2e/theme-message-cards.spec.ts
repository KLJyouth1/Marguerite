import { test, expect } from '@playwright/test'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

// 主题消息件的运行时守卫（确定性夹具，不连网关）。
//
// 判据：
//   · 结构件 `.msg-user-bubble` / `.assistant-activity` 的圆角 === `--radius-card`
//   · 消息内容件 `pre` / `.turn-summary` / `.receipt` / `.stl`
//     的圆角 === 契约 `radiusMsg`（且浏览器里 `--radius-msg` 解析值一致）
//   · 控件 `.rs-toggle`（右侧「展开面板」浮条，RightSidebar.vue:432-443）左角
//     === `--radius-control`、右角 === 0（贴边）。它不是消息卡，2026-11-12 修正。
//   · 12 个主题的消息件圆角去重后 ≥6 档（防止退回恒定值）
//
// 夹具：`/fixture.html?theme=<id>`，静态 DOM + 真实样式表，无会话/无 RPC。

const THEMES = [
  'light',
  'dark',
  'arctic',
  'ink',
  'terminal',
  'crt-green',
  'ember',
  'liquid-glass',
  'marguerite-night',
  'miami',
  'synthwave',
  'vapor',
] as const

const contract = JSON.parse(
  readFileSync(fileURLToPath(new URL('../src/themes/differentiation.json', import.meta.url)), 'utf8'),
) as {
  themes: Record<string, { radiusMsg?: number }>
}

const FRAME_ELEMENTS = ['.msg-user-bubble', '.assistant-activity'] as const
const CONTENT_ELEMENTS = ['pre', '.turn-summary', '.receipt', '.stl'] as const
const CONTROL_ELEMENTS = ['.rs-toggle'] as const

async function readRadii(page: import('@playwright/test').Page, theme: string) {
  await page.goto(`/fixture.html?theme=${theme}`)
  await page.waitForSelector('.chat.chat-surface-v2 .receipt')
  return page.evaluate(
    ({ frames, contents, controls }) => {
      const root = getComputedStyle(document.documentElement)
      const px = (sel: string, corner: 'left' | 'right' = 'left') => {
        const el = document.querySelector(sel)
        if (!el) return null
        const cs = getComputedStyle(el)
        return Number.parseFloat(
          corner === 'left' ? cs.borderTopLeftRadius : cs.borderTopRightRadius,
        )
      }
      return {
        theme: document.documentElement.getAttribute('data-theme'),
        cardToken: root.getPropertyValue('--radius-card').trim(),
        msgToken: root.getPropertyValue('--radius-msg').trim(),
        controlToken: root.getPropertyValue('--radius-control').trim(),
        frame: Object.fromEntries(frames.map((s) => [s, px(s)])),
        content: Object.fromEntries(contents.map((s) => [s, px(s)])),
        control: Object.fromEntries(controls.map((s) => [s, px(s)])),
        controlRight: Object.fromEntries(controls.map((s) => [s, px(s, 'right')])),
      }
    },
    {
      frames: [...FRAME_ELEMENTS],
      contents: [...CONTENT_ELEMENTS],
      controls: [...CONTROL_ELEMENTS],
    },
  )
}

test.describe('theme message cards (fixture)', () => {
  for (const theme of THEMES) {
    test(`${theme}: 结构件随 card、内容件随 msg、浮条随 control`, async ({ page }) => {
      const expectedMsg = contract.themes[theme]?.radiusMsg
      expect(typeof expectedMsg, `differentiation.json → themes.${theme}.radiusMsg`).toBe('number')

      const r = await readRadii(page, theme)
      expect(r.theme).toBe(theme)

      const card = Number.parseFloat(r.cardToken)
      expect(card, `${theme} --radius-card`).toBeGreaterThanOrEqual(0)

      for (const [sel, value] of Object.entries(r.frame)) {
        expect(value, `${theme} ${sel} 应等于 --radius-card (${card}px)`).toBe(card)
      }

      expect(Number.parseFloat(r.msgToken), `${theme} --radius-msg`).toBe(expectedMsg)
      for (const [sel, value] of Object.entries(r.content)) {
        expect(value, `${theme} ${sel} 应等于 --radius-msg (${expectedMsg}px)`).toBe(expectedMsg)
      }

      const control = Number.parseFloat(r.controlToken)
      expect(control, `${theme} --radius-control`).toBeGreaterThanOrEqual(0)
      for (const [sel, value] of Object.entries(r.control)) {
        expect(value, `${theme} ${sel} 左角应等于 --radius-control (${control}px)`).toBe(control)
      }
      for (const [sel, value] of Object.entries(r.controlRight)) {
        expect(value, `${theme} ${sel} 右角应贴边为 0px`).toBe(0)
      }
    })
  }

  test('12 主题消息件圆角去重后 ≥6 档', async ({ page }) => {
    const values = new Set<number>()
    const rows: Record<string, number | null> = {}
    for (const theme of THEMES) {
      const r = await readRadii(page, theme)
      const v = r.content['.receipt']
      rows[theme] = typeof v === 'number' ? v : null
      if (typeof v === 'number') values.add(v)
    }
    console.log('[theme-message-cards]', JSON.stringify(rows))
    expect(values.size, `去重后 ${JSON.stringify(Array.from(values).sort((a, b) => a - b))}`).toBeGreaterThanOrEqual(6)
  })
})
