// @vitest-environment happy-dom
//
// DollCompanion.video.test.ts — v3 状态视频层自检（桌宠动态头像）。
//
// 覆盖：默认不开视频（其余调用点行为不变）、开启后的片源与零控件、
// 状态变化只换「不可见槽」的 src、交叉淡化单一真源、
// 加载失败 / 自动播放被拒时如实回落 SVG、减少动效下不自动播放、
// 15 个状态的片在仓库里真实存在。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { existsSync } from 'node:fs'
import { resolve } from 'node:path'
import { mount } from '@vue/test-utils'
import DollCompanion from './DollCompanion.vue'
import type { DollState } from './DollCompanion.vue'
import { MALLOW_VIDEO_BASE, MALLOW_VIDEO_CROSSFADE_MS, mallowVideoUrl } from './mallowVideo'

const clip = (name: string): string => `${MALLOW_VIDEO_BASE}${name}.mp4`

const ALL_STATES: DollState[] = [
  'idle', 'listening', 'thinking', 'working', 'done', 'error', 'celebrating',
  'looking', 'puzzled', 'dozing', 'petted', 'proud', 'shy', 'greeting', 'attentive',
]

/** 钉住 prefers-reduced-motion；必须在 mount 之前调（组件在 setup 阶段同步读一次）。 */
function stubReducedMotion(matches: boolean): void {
  const mql = {
    matches,
    media: '(prefers-reduced-motion: reduce)',
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
    dispatchEvent: vi.fn(),
  } as unknown as MediaQueryList
  vi.stubGlobal('matchMedia', vi.fn(() => mql))
  window.matchMedia = vi.fn(() => mql) as unknown as typeof window.matchMedia
}

async function flush(): Promise<void> {
  for (let i = 0; i < 6; i += 1) await Promise.resolve()
  await new Promise((done) => setTimeout(done, 0))
}

function videosOf(wrapper: ReturnType<typeof mount>): HTMLVideoElement[] {
  return wrapper.findAll('video').map((v) => v.element as HTMLVideoElement)
}

function activeVideo(wrapper: ReturnType<typeof mount>): HTMLVideoElement {
  const found = videosOf(wrapper).filter((v) => v.classList.contains('is-active'))
  expect(found).toHaveLength(1)
  return found[0]
}

function srcOf(el: HTMLVideoElement): string {
  return el.getAttribute('src') ?? ''
}

describe('DollCompanion — 状态视频层', () => {
  beforeEach(() => {
    stubReducedMotion(false)
    window.localStorage.clear()
  })

  afterEach(() => {
    vi.unstubAllGlobals()
    vi.restoreAllMocks()
    document.body.innerHTML = ''
  })

  it('默认不开视频：仍是纯 SVG，一个 <video> 都不渲染', () => {
    const wrapper = mount(DollCompanion, { props: { state: 'working' } })
    expect(wrapper.findAll('video')).toHaveLength(0)
    expect(wrapper.find('.doll-video-stack').exists()).toBe(false)
    expect(wrapper.classes()).not.toContain('doll--video')
  })

  it('开启后按状态渲染对应片：只有一段可见，零播放控件', () => {
    const wrapper = mount(DollCompanion, { props: { state: 'working', video: true } })
    expect(wrapper.classes()).toContain('doll--video')
    const videos = videosOf(wrapper)
    expect(videos).toHaveLength(2)
    expect(srcOf(activeVideo(wrapper))).toBe(clip('working-w'))

    for (const el of videos) {
      // 动态头像：没有任何播放 / 暂停 / 进度 / 切段控件。
      expect(el.hasAttribute('controls')).toBe(false)
      expect(el.muted).toBe(true)
      expect(el.loop).toBe(true)
      expect(el.getAttribute('playsinline')).not.toBeNull()
      expect(el.getAttribute('preload')).toBe('auto')
      expect(el.hasAttribute('autoplay')).toBe(true)
      expect(el.getAttribute('aria-hidden')).toBe('true')
    }
    // 娃娃内部不出现任何可点的控件。
    expect(wrapper.findAll('button')).toHaveLength(0)
  })

  it('片源基址是相对路径：经网关 <base href="/control/"> 解析后落在 /control/assets 下', () => {
    // 真机回归（2026-12-15）：绝对路径 /assets/… 在网关上是 308，<video> 报
    // NotSupportedError，桌宠静默回落 SVG —— 单测全绿但真机没播起来。
    expect(MALLOW_VIDEO_BASE.startsWith('/')).toBe(false)
    const resolved = new URL(`${MALLOW_VIDEO_BASE}idle-w.mp4`, 'http://localhost:18790/control/')
    expect(resolved.pathname).toBe('/control/assets/mallow/states-v3/idle-w.mp4')
  })

  it('状态变化只换「不可见槽」的 src：可见槽的 src 不被改写（不闪黑）', async () => {
    const wrapper = mount(DollCompanion, { props: { state: 'idle', video: true } })
    const firstVisible = activeVideo(wrapper)
    expect(srcOf(firstVisible)).toBe(clip('idle-w'))

    await wrapper.setProps({ state: 'thinking' })
    await flush()
    const secondVisible = activeVideo(wrapper)
    expect(secondVisible).not.toBe(firstVisible)
    expect(srcOf(secondVisible)).toBe(clip('thinking-w'))
    // 刚才还在可见的那一个，src 仍是旧片——它是被淡出的，不是被换源的。
    expect(srcOf(firstVisible)).toBe(clip('idle-w'))

    await wrapper.setProps({ state: 'done' })
    await flush()
    const thirdVisible = activeVideo(wrapper)
    expect(thirdVisible).toBe(firstVisible)
    expect(srcOf(thirdVisible)).toBe(clip('done-w'))
    expect(srcOf(secondVisible)).toBe(clip('thinking-w'))
  })

  it('交叉淡化时长只有一个真源：CSS 读 JS 常量注入的变量，不写第二个数', async () => {
    const src = (await import('./DollCompanion.vue?raw')).default as string
    const rule = src.match(/\.doll-video\s*\{[\s\S]*?\n\}/)?.[0] ?? ''
    expect(rule).toContain('transition: opacity var(--doll-video-crossfade)')
    expect(rule).not.toContain('var(--dur-base)')

    const wrapper = mount(DollCompanion, { props: { state: 'idle', video: true } })
    const el = wrapper.element as HTMLElement
    expect(el.style.getPropertyValue('--doll-video-crossfade')).toBe(`${MALLOW_VIDEO_CROSSFADE_MS}ms`)
  })

  it('视频加载失败时如实回落 SVG：不留空盒子、不留 video', async () => {
    const wrapper = mount(DollCompanion, { props: { state: 'idle', video: true } })
    expect(wrapper.findAll('video')).toHaveLength(2)
    await wrapper.findAll('video')[0].trigger('error')
    await flush()
    expect(wrapper.findAll('video')).toHaveLength(0)
    expect(wrapper.classes()).not.toContain('doll--video')
    expect(wrapper.find('.doll-svg').exists()).toBe(true)
  })

  it('自动播放被拒绝时如实回落 SVG：不把界面呈现为「视频在播」', async () => {
    const play = vi
      .spyOn(window.HTMLVideoElement.prototype, 'play')
      .mockRejectedValue(new Error('NotAllowedError'))
    const wrapper = mount(DollCompanion, { props: { state: 'idle', video: true } })
    await flush()
    expect(play).toHaveBeenCalled()
    expect(wrapper.findAll('video')).toHaveLength(0)
    expect(wrapper.classes()).not.toContain('doll--video')
  })

  it('减少动效下不自动循环播放：无 autoplay，且不调用 play()', async () => {
    stubReducedMotion(true)
    const play = vi.spyOn(window.HTMLVideoElement.prototype, 'play')
    const pause = vi.spyOn(window.HTMLVideoElement.prototype, 'pause')
    const wrapper = mount(DollCompanion, { props: { state: 'idle', video: true } })
    await flush()
    // 仍然按真实状态给形象（不是退回「无状态」）。
    expect(wrapper.findAll('video')).toHaveLength(2)
    expect(srcOf(activeVideo(wrapper))).toBe(clip('idle-w'))
    for (const el of videosOf(wrapper)) {
      expect(el.hasAttribute('autoplay')).toBe(false)
    }
    expect(play).not.toHaveBeenCalled()
    expect(pause).toHaveBeenCalled()
  })

  it('应用内「减少动效」开关同样生效：OS 偏好为 full 时也能停掉自动播放', async () => {
    stubReducedMotion(false)
    const { useMotionPreference } = await import('@/composables/useMotionPreference')
    const play = vi.spyOn(window.HTMLVideoElement.prototype, 'play')
    const pause = vi.spyOn(window.HTMLVideoElement.prototype, 'pause')
    const motion = useMotionPreference()
    motion.setReduced(true)
    try {
      const wrapper = mount(DollCompanion, { props: { state: 'idle', video: true } })
      await flush()
      expect(wrapper.attributes('data-reduced-motion')).toBe('true')
      for (const el of videosOf(wrapper)) expect(el.hasAttribute('autoplay')).toBe(false)
      expect(play).not.toHaveBeenCalled()
      expect(pause).toHaveBeenCalled()
      // 运行中切回 full 要实时恢复（watch 同时同步播放与眨眼计时）。
      motion.setReduced(false)
      await flush()
      expect(wrapper.attributes('data-reduced-motion')).toBe('false')
      expect(play).toHaveBeenCalled()
    } finally {
      motion.setReduced(false)
    }
  })

  it('15 个状态 × 两种性别的片在仓库里真实存在', () => {
    const publicDir = resolve(process.cwd(), 'public')
    for (const state of ALL_STATES) {
      for (const gender of ['w', 'm'] as const) {
        const url = mallowVideoUrl(state, gender)
        expect(url, `${state}/${gender} 必须映射得到片`).not.toBeNull()
        const file = resolve(publicDir, (url as string).replace(/^\//, ''))
        expect(existsSync(file), `${url} 必须真实存在于仓库`).toBe(true)
      }
    }
  })
})
