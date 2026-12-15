// @vitest-environment happy-dom
// 状态视频动态头像 · AgentAvatar
//
// 锁三件事（都是设计交接里写死的硬约束）：
//   ① 它是**只读仪表**：零控件、零可聚焦元素，video 不带 controls；
//   ② 双缓冲交叉淡入：新视频 play() 成功 + 首帧就绪后才 is-live，旧视频转 is-out；
//   ③ 三档降级（失败 / 低性能 / reduced-motion）统一退回「静帧 + 状态环」。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, ref, type App } from 'vue'

import i18n from '@/i18n'
import AgentAvatar from './AgentAvatar.vue'
import { AGENT_AVATAR_UNAVAILABLE_KEY, type AgentAvatarState } from './avatarStates'

/** happy-dom 的 IntersectionObserver 时序不确定；用无操作实现把判定留在测试手里。 */
class NoopIntersectionObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
  takeRecords() {
    return []
  }
}

let app: App | null = null
let host: HTMLElement | null = null

function stubMatchMedia(reducedMotion: boolean) {
  vi.spyOn(window, 'matchMedia').mockImplementation(
    (query: string) =>
      ({
        matches: reducedMotion,
        media: query,
        onchange: null,
        addEventListener: () => {},
        removeEventListener: () => {},
        addListener: () => {},
        removeListener: () => {},
        dispatchEvent: () => false,
      }) as unknown as MediaQueryList,
  )
}

function stubCores(cores: number | undefined) {
  Object.defineProperty(navigator, 'hardwareConcurrency', {
    value: cores,
    configurable: true,
  })
}

function mountAvatar(props: {
  state?: AgentAvatarState
  size?: 'xs' | 'sm' | 'md' | 'hero'
  motion?: 'auto' | 'still'
}) {
  host = document.createElement('div')
  document.body.appendChild(host)
  app = createApp({ render: () => h(AgentAvatar, props) })
  app.use(i18n)
  app.mount(host)
  return host
}

/** 让 play() 的 then/catch 微任务跑完。 */
async function flush() {
  await nextTick()
  await Promise.resolve()
  await Promise.resolve()
}

function videosOf(root: HTMLElement): HTMLVideoElement[] {
  return [...root.querySelectorAll('video')] as HTMLVideoElement[]
}

beforeEach(() => {
  vi.stubGlobal('IntersectionObserver', NoopIntersectionObserver)
  stubCores(8)
  stubMatchMedia(false)
  window.localStorage.clear()
})

afterEach(() => {
  app?.unmount()
  host?.remove()
  app = null
  host = null
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('AgentAvatar is a read-only instrument', () => {
  it('exposes no controls and no focusable element', async () => {
    const root = mountAvatar({ state: 'working' })
    await nextTick()

    const avatar = root.querySelector('.av')!
    expect(avatar.getAttribute('role')).toBe('img')
    expect(avatar.getAttribute('aria-label')).toBe('Agent status: Working')

    expect(
      root.querySelectorAll(
        'button, a[href], input, select, textarea, [tabindex]:not([tabindex="-1"])',
      ),
    ).toHaveLength(0)

    const videos = videosOf(root)
    expect(videos).toHaveLength(2)
    for (const video of videos) {
      expect(video.hasAttribute('controls')).toBe(false)
      expect(video.muted).toBe(true)
      expect(video.loop).toBe(true)
      expect(video.getAttribute('aria-hidden')).toBe('true')
    }
  })

  it('keeps the poster until the first frame of a real video is ready', async () => {
    const root = mountAvatar({ state: 'idle' })
    await nextTick()

    const poster = root.querySelector('.av__poster') as HTMLImageElement
    expect(poster.getAttribute('src')).toContain('media/avatar/idle.poster.jpg')
    expect(poster.classList.contains('is-hidden')).toBe(false)

    const videos = videosOf(root)
    const loading = videos.find((video) => video.getAttribute('src')?.includes('idle.mp4'))
    expect(loading, 'a video slot must carry the idle source').toBeTruthy()
    // 未 canplay 之前不淡入 —— 这是「永不黑帧」的关键。
    expect(loading!.classList.contains('is-live')).toBe(false)

    loading!.dispatchEvent(new Event('canplay'))
    await flush()

    expect(loading!.classList.contains('is-live')).toBe(true)
    expect(poster.classList.contains('is-hidden')).toBe(true)
  })

  it('cross-fades on state change: new slot fades in, old slot fades out', async () => {
    const state = ref<AgentAvatarState>('idle')
    host = document.createElement('div')
    document.body.appendChild(host)
    app = createApp({ render: () => h(AgentAvatar, { state: state.value }) })
    app.use(i18n)
    app.mount(host)
    await nextTick()

    const videos = videosOf(host)
    const first = videos.find((video) => video.getAttribute('src')?.includes('idle.mp4'))!
    first.dispatchEvent(new Event('canplay'))
    await flush()
    expect(first.classList.contains('is-live')).toBe(true)

    state.value = 'working'
    await nextTick()

    const second = videos.find((video) => video !== first)!
    expect(second.getAttribute('src')).toContain('media/avatar/working.mp4')
    // 换片瞬间旧视频仍在画（is-live），新视频尚未淡入。
    expect(first.classList.contains('is-live')).toBe(true)
    expect(second.classList.contains('is-live')).toBe(false)

    second.dispatchEvent(new Event('canplay'))
    await flush()

    expect(second.classList.contains('is-live')).toBe(true)
    expect(first.classList.contains('is-live')).toBe(false)
    expect(first.classList.contains('is-out')).toBe(true)
  })
})

describe('AgentAvatar degradation tiers', () => {
  it('mounts no <video> at all in still mode (the shell keeps one decode host)', async () => {
    const root = mountAvatar({ state: 'working', motion: 'still' })
    await nextTick()

    expect(root.querySelectorAll('video')).toHaveLength(0)
    const avatar = root.querySelector('.av')!
    expect(avatar.getAttribute('data-avatar-motion')).toBe('still')
    const poster = root.querySelector('.av__poster') as HTMLImageElement
    expect(poster.getAttribute('src')).toContain('media/avatar/working.poster.jpg')
    expect(poster.classList.contains('is-hidden')).toBe(false)
    // 状态环仍然按状态着色：静帧不等于「没有状态」。
    expect(avatar.getAttribute('aria-label')).toBe('Agent status: Working')
  })

  it('mounts the double buffer only in auto mode', async () => {
    const root = mountAvatar({ state: 'working' })
    await nextTick()
    expect(root.querySelectorAll('video')).toHaveLength(2)
  })
  it('falls back to a still frame + status ring after two load failures', async () => {
    const root = mountAvatar({ state: 'working' })
    await nextTick()
    const avatar = root.querySelector('.av')!
    const [firstVideo] = videosOf(root)

    firstVideo.dispatchEvent(new Event('error'))
    await nextTick()
    expect(avatar.classList.contains('is-failed')).toBe(false)

    firstVideo.dispatchEvent(new Event('error'))
    await nextTick()

    expect(avatar.classList.contains('is-failed')).toBe(true)
    expect(root.querySelector('.av__poster')!.classList.contains('is-hidden')).toBe(false)
    expect(window.localStorage.getItem(AGENT_AVATAR_UNAVAILABLE_KEY)).toBe('1')
  })

  it('stops playing on a low-performance device (≤4 cores) but keeps the ring', async () => {
    stubCores(4)
    const root = mountAvatar({ state: 'working' })
    await nextTick()

    for (const video of videosOf(root)) {
      expect(video.getAttribute('src')).toBeNull()
    }
    const avatar = root.querySelector('.av')!
    expect(avatar.classList.contains('is-running')).toBe(false)
    expect(avatar.classList.contains('is-breathing')).toBe(false)
    // 静帧可读：状态环仍在。
    expect(avatar.getAttribute('aria-label')).toBe('Agent status: Working')
  })

  it('never plays under prefers-reduced-motion', async () => {
    stubMatchMedia(true)
    const root = mountAvatar({ state: 'thinking' })
    await nextTick()

    for (const video of videosOf(root)) {
      expect(video.getAttribute('src')).toBeNull()
    }
    const avatar = root.querySelector('.av')!
    expect(avatar.classList.contains('is-breathing')).toBe(false)
    expect(root.querySelector('.av__poster')!.classList.contains('is-hidden')).toBe(false)
  })

  it('honours the session-level unavailable marker without retrying the stream', async () => {
    window.localStorage.setItem(AGENT_AVATAR_UNAVAILABLE_KEY, '1')
    const root = mountAvatar({ state: 'idle' })
    await nextTick()

    for (const video of videosOf(root)) {
      expect(video.getAttribute('src')).toBeNull()
    }
    expect(root.querySelector('.av')!.classList.contains('is-failed')).toBe(true)
  })
})
