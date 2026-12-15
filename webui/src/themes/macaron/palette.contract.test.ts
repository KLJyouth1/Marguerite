import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'

// 2026-12-13 裁决：macaron（桌面端与 APP 共用的 --app-* 令牌族）不再有紫粉渐变。
// 桌面端是可选主题，但令牌族与 APP 同源——两边必须一起退役，否则就是跨端漂移。
const webuiRoot = fileURLToPath(new URL('../../..', import.meta.url))
const tokens = readFileSync(resolve(webuiRoot, 'src/themes/macaron/tokens.css'), 'utf8')
const world = readFileSync(resolve(webuiRoot, 'src/themes/macaron/world.css'), 'utf8')

const RETIRED_TOKENS = ['--app-lavender', '--app-iris-pink'] as const
const RETIRED_HEX = ['#c9b9e6', '#ecc9d8'] as const

const declaration = (name: string) => new RegExp(`${name}\\s*:`)
const valueOf = (name: string) => tokens.match(new RegExp(`${name}\\s*:\\s*([^;]+);`))?.[1]?.trim() ?? ''

describe('macaron 色板契约（无紫粉渐变）', () => {
  it('不再定义薰衣草与虹彩粉令牌', () => {
    for (const name of RETIRED_TOKENS) {
      expect(tokens, name).not.toMatch(declaration(name))
    }
  })

  it('屏底渐变与头像环不再引用已退役令牌', () => {
    const gradient = valueOf('--app-gradient')
    const ring = valueOf('--app-avatar-ring')
    expect(gradient).not.toBe('')
    expect(ring).not.toBe('')
    for (const name of RETIRED_TOKENS) {
      expect(gradient, name).not.toContain(name)
      expect(ring, name).not.toContain(name)
    }
  })

  it('令牌与世界层都不再出现薰衣草 / 虹彩粉色值', () => {
    for (const hex of RETIRED_HEX) {
      expect(tokens.toLowerCase(), hex).not.toContain(hex)
      expect(world.toLowerCase(), hex).not.toContain(hex)
    }
  })

  it('世界层不再消费已退役令牌', () => {
    for (const name of RETIRED_TOKENS) {
      expect(world, name).not.toContain(`var(${name})`)
    }
  })

  it('头像环首尾同色，conic 在 360° 处无接缝', () => {
    const ring = valueOf('--app-avatar-ring')
    const stops = ring
      .split(',')
      .map((stop) => stop.trim().replace(/\)+$/, ''))
      .filter((stop) => stop.startsWith('var('))
    expect(stops.length).toBeGreaterThanOrEqual(3)
    expect(stops[0]).toBe(stops[stops.length - 1])
  })
})
