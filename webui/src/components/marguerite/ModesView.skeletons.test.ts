// @vitest-environment happy-dom
/**
 * ModesView.skeletons.test.ts — 四模式主区骨架差异化与「切换不丢状态」实测（Task 1.3）。
 *
 * 三条判据，每条都读真实 DOM / 真实计数，不做推断：
 *  1. 四个模式的骨架四元组（区域序列 / 栏数 / 主操作位置 / 首屏主对象）两两不同；
 *  2. 把全部文字清空、把 --mode-accent 归一之后，四元组仍然两两不同 —— 骨架差异
 *     不依赖模式名与强调色；
 *  3. 三工作区各切三次再返回：草稿、排队输入、输出、面板状态全部恢复，
 *     子工作区不重挂载（setup 只跑一次）、生成链路不重跑（runCalls 不变）。
 */
import { describe, expect, it, vi, beforeEach } from 'vitest'
import { mount } from '@vue/test-utils'
import { nextTick, ref } from 'vue'
import { createPinia } from 'pinia'
import i18n from '@/i18n'
import zhHans from '@/locales/zh-Hans.json'
import ModesView from './ModesView.vue'
import type { PackRunResult } from '../../capabilities/packs/store'

/* ── 可控假 packs store：记录 run 调用次数，证明切换不会重复启动任务 ── */
const fakeRunner = {
  runCalls: 0,
  selectPack() {},
  setParam() {},
  async run(): Promise<PackRunResult> {
    fakeRunner.runCalls += 1
    return {
      ok: false,
      code: 'PACK_NOT_WIRED',
      packId: 'image-design',
      action: 'design',
      files: [],
      preview: { kind: 'none' },
    }
  },
}

vi.mock('../../capabilities/packs/store', () => ({
  useCapabilityPacks: () => fakeRunner,
}))

/* ── 子组件存根：各自数一次 setup（= 一次挂载） ─────────────────────────── */
const mountCounts = { VideoCanvas: 0, CodingWorkspace: 0, OfficeStudio: 0, SkillGarden: 0 }
const stubNodes = ref([
  { id: 'shot-1', kind: 'shot', prompt: 'Wide shot.', status: 'draft' },
])

const stubs = {
  DollCompanion: {
    name: 'DollCompanion',
    template: '<div data-testid="doll" :data-state="state" :data-mode="mode" />',
    props: ['state', 'mode', 'size'],
  },
  VideoCanvas: {
    name: 'VideoCanvas',
    props: ['initialNodes', 'initialLinks'],
    emits: ['regenerate-requested', 'request-generation', 'export-requested', 'project-changed'],
    setup() {
      mountCounts.VideoCanvas += 1
      return { nodes: stubNodes, markNodeGenerating() {}, markNodeReady() {}, markNodeFailed() {} }
    },
    template: '<div data-testid="video-canvas" />',
  },
  CodingWorkspace: {
    name: 'CodingWorkspace',
    emits: ['run-requested', 'project-switch'],
    setup() {
      mountCounts.CodingWorkspace += 1
      return {}
    },
    template: '<div data-testid="coding-workspace" />',
  },
  OfficeStudio: {
    name: 'OfficeStudio',
    emits: ['exported', 'office-pack-requested', 'doc-type-change'],
    setup() {
      mountCounts.OfficeStudio += 1
      return {}
    },
    template: '<div data-testid="office-studio" />',
  },
  SkillGarden: {
    name: 'SkillGarden',
    props: ['mode'],
    setup() {
      mountCounts.SkillGarden += 1
      return {}
    },
    template: '<section data-testid="modes-garden" :data-mode="mode" />',
  },
}

function mountModes(props: Record<string, unknown> = {}) {
  return mount(ModesView, {
    props,
    global: { plugins: [i18n, createPinia()], stubs },
  })
}

type Fingerprint = {
  regions: string[]
  columns: string | undefined
  primaryAction: string | undefined
  primaryRegion: string | undefined
  mainObject: string | undefined
}

/** 只读结构：区域序列（DOM 顺序）+ 栏数 + 主操作位置/区域 + 首屏主对象。 */
function fingerprint(wrapper: ReturnType<typeof mountModes>): Fingerprint {
  const shell = wrapper.find('.mode-shell')
  expect(shell.exists()).toBe(true)
  const regions = Array.from(shell.element.querySelectorAll('[data-region]'))
    .map(el => el.getAttribute('data-region') ?? '')
  return {
    regions,
    columns: shell.attributes('data-columns'),
    primaryAction: shell.attributes('data-primary-action'),
    primaryRegion: shell.attributes('data-primary-region'),
    mainObject: shell.attributes('data-main-object'),
  }
}

function key(fp: Fingerprint): string {
  return JSON.stringify(fp)
}

beforeEach(() => {
  i18n.global.setLocaleMessage('zh-Hans', zhHans)
  i18n.global.locale.value = 'zh-Hans'
  window.localStorage.clear()
  mountCounts.VideoCanvas = 0
  mountCounts.CodingWorkspace = 0
  mountCounts.OfficeStudio = 0
  mountCounts.SkillGarden = 0
  fakeRunner.runCalls = 0
})

describe('四模式主区骨架差异化（Task 1.3.1 / 1.3.2）', () => {
  const MODES = ['video', 'coding', 'office', 'home'] as const

  it('四个骨架的区域序列、栏数、主操作位置、首屏主对象两两不同', () => {
    const prints = MODES.map(mode => fingerprint(mountModes({ initialMode: mode })))
    const keys = prints.map(key)
    expect(new Set(keys).size).toBe(4)
    expect(new Set(prints.map(p => p.columns)).size).toBe(4)
    expect(new Set(prints.map(p => p.primaryAction)).size).toBe(4)
    expect(new Set(prints.map(p => p.mainObject)).size).toBe(4)
    expect(prints.map(p => p.columns)).toEqual(['2', '3', '1', '0'])
  })

  it('主操作区域与首屏主对象在 DOM 里真实存在（Home 例外：主操作就是模式卡网格本身）', () => {
    for (const mode of MODES) {
      const w = mountModes({ initialMode: mode })
      const fp = fingerprint(w)
      const regionNames = new Set(fp.regions)
      expect(regionNames.has(fp.primaryRegion ?? '')).toBe(true)
      expect(regionNames.has(fp.mainObject ?? '')).toBe(true)
      if (mode !== 'home') expect(fp.primaryRegion).not.toBe(fp.mainObject)
    }
  })

  it('隐藏模式名与 --mode-accent 后四元组仍然两两不同', () => {
    const prints = MODES.map((mode) => {
      const w = mountModes({ initialMode: mode })
      // 归一：清空全部文字节点，抹掉内联 --mode-accent，隐藏模式切换按钮与状态行。
      const root = w.element as HTMLElement
      const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT)
      const texts: Text[] = []
      while (walker.nextNode()) texts.push(walker.currentNode as Text)
      texts.forEach(node => { node.data = '' })
      root.removeAttribute('style')
      root.querySelectorAll('[data-testid^="mode-switch-"], [data-testid="modes-status"]')
        .forEach(el => el.remove())
      return fingerprint(w)
    })
    expect(new Set(prints.map(key)).size).toBe(4)
    expect(new Set(prints.map(p => p.columns)).size).toBe(4)
  })

  it('非当前模式的工作区不在 DOM 里（失活骨架离开文档，实例仍被缓存）', async () => {
    const w = mountModes({ initialMode: 'video' })
    expect(w.find('[data-testid="video-canvas"]').exists()).toBe(true)
    expect(w.find('[data-testid="coding-workspace"]').exists()).toBe(false)
    await w.find('[data-testid="mode-switch-coding"]').trigger('click')
    expect(w.find('[data-testid="coding-workspace"]').exists()).toBe(true)
    expect(w.find('[data-testid="video-canvas"]').exists()).toBe(false)
    expect(mountCounts.VideoCanvas).toBe(1)
    expect(mountCounts.CodingWorkspace).toBe(1)
  })
})

describe('模式切换不丢状态（Task 1.3.3）', () => {
  const WORKSPACES = ['video', 'coding', 'office'] as const

  async function switchTo(w: ReturnType<typeof mountModes>, mode: string) {
    await w.find(`[data-testid="mode-switch-${mode}"]`).trigger('click')
    await nextTick()
  }

  it('三工作区各切三次后返回：草稿 / 排队输入 / 输出 / 面板状态全部恢复，且没有重复启动任务', async () => {
    const w = mountModes({ initialMode: 'video' })
    const drafts: Record<string, string> = { video: 'video 草稿', coding: 'coding 草稿', office: 'office 草稿' }

    // 每个工作区先留下自己的输入：一条排队输入（显式停止后原样留着）+ 一份草稿。
    for (const mode of WORKSPACES) {
      await switchTo(w, mode)
      ;(w.vm as unknown as { dollState: string }).dollState = 'working'
      await nextTick()
      await w.find('[data-testid="composer-input"]').setValue(`${mode} 排队`)
      await w.find('[data-testid="composer-queue-send"]').trigger('click')
      await nextTick()
      expect(w.findAll('[data-testid="composer-queue-item"]')).toHaveLength(1)
      // 显式停止不是完成：队列原样留着，不冲刷。
      ;(w.vm as unknown as { stopWorking: () => void }).stopWorking()
      await nextTick()
      expect(w.findAll('[data-testid="composer-queue-item"]')).toHaveLength(1)
      await w.find('[data-testid="composer-input"]').setValue(drafts[mode])
      await nextTick()
    }
    // 面板状态：展开请求面板（三级披露），切走再回来必须仍是展开的。
    await w.find('[data-testid="modes-status"]').trigger('click')
    expect(w.find('[data-testid="mode-task-list"]').exists()).toBe(true)

    const runsBefore = fakeRunner.runCalls

    // 三轮往返：video → coding → office → video ……
    for (let round = 0; round < 3; round += 1) {
      for (const mode of [...WORKSPACES, 'video'] as const) {
        await switchTo(w, mode)
      }
    }

    // 读数：每个工作区回来后自己的草稿与排队输入原样恢复
    for (const mode of WORKSPACES) {
      await switchTo(w, mode)
      const input = w.find('[data-testid="composer-input"]')
      expect((input.element as HTMLTextAreaElement).value).toBe(drafts[mode])
      expect(w.findAll('[data-testid="composer-queue-item"]')).toHaveLength(1)
      expect(w.find('[data-testid="composer-queue-item"]').text()).toBe(`${mode} 排队`)
    }

    // 面板状态：请求面板仍处于展开（三级披露的开关跟着返回）
    expect(w.find('[data-testid="mode-task-list"]').exists()).toBe(true)

    // 没有重复启动任务：子工作区各只挂载一次，生成链路一次都没被重跑
    expect(mountCounts.VideoCanvas).toBe(1)
    expect(mountCounts.CodingWorkspace).toBe(1)
    expect(mountCounts.OfficeStudio).toBe(1)
    expect(fakeRunner.runCalls).toBe(runsBefore)
  })

  it('排队输入在该模式回到 idle 时按顺序各发一次，不重复', async () => {
    const w = mountModes({ initialMode: 'coding' })
    ;(w.vm as unknown as { dollState: string }).dollState = 'working'
    await nextTick()
    await w.find('[data-testid="composer-input"]').setValue('第一条')
    await w.find('[data-testid="composer-queue-send"]').trigger('click')
    await w.find('[data-testid="composer-input"]').setValue('第二条')
    await w.find('[data-testid="composer-queue-send"]').trigger('click')
    await nextTick()
    expect(w.findAll('[data-testid="composer-queue-item"]')).toHaveLength(2)
    expect(w.findAll('[data-testid="msg-user"]')).toHaveLength(0)

    ;(w.vm as unknown as { dollState: string }).dollState = 'idle'
    await nextTick()
    await Promise.resolve()
    await nextTick()

    expect(w.findAll('[data-testid="composer-queue-item"]')).toHaveLength(0)
    const bubbles = w.findAll('[data-testid="msg-user"]')
    expect(bubbles).toHaveLength(2)
    expect(bubbles[0].text()).toContain('第一条')
    expect(bubbles[1].text()).toContain('第二条')
    // 队列内容不丢：切走再回来仍是空的（已经发过），不重复发送
    await switchTo(w, 'office')
    await switchTo(w, 'coding')
    expect(w.findAll('[data-testid="msg-user"]')).toHaveLength(2)
    expect(w.findAll('[data-testid="composer-queue-item"]')).toHaveLength(0)
  })

  it('草稿按模式隔离：切到别的模式不会看到上一个模式的输入', async () => {
    const w = mountModes({ initialMode: 'video' })
    await w.find('[data-testid="composer-input"]').setValue('video 草稿')
    await switchTo(w, 'office')
    expect((w.find('[data-testid="composer-input"]').element as HTMLTextAreaElement).value).toBe('')
    await w.find('[data-testid="composer-input"]').setValue('office 草稿')
    await switchTo(w, 'video')
    expect((w.find('[data-testid="composer-input"]').element as HTMLTextAreaElement).value).toBe('video 草稿')
  })
})
