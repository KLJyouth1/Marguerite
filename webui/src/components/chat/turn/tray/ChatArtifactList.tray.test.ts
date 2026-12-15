// @vitest-environment happy-dom
//
// 产物摘要条（设计稿 §4.4 / R2 / REQ-CHAT-04 / REQ-NAV-05 / REQ-NAV-06）。
//
// 锁的是三条不能被「顺手优化掉」的规则：
//   1. 对话流最多铺 4 枚；超出的部分必须**仍然可达**——所以只在任务面板里
//      真的查得到它们时才折叠；
//   2. 没有真实目的地（宿主没接任务面板）时既不给入口、也不折叠：
//      一个点了没反应的按钮 + 一批被藏起来却无处可查的产物，是两个缺陷；
//   3. 入口上的 N 是本轮产物总数（不是可见数），且点击只发一个意图事件。
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import i18n from '@/i18n'
import type { ArtifactPayload } from '@/types/rpc'
import ChatArtifactList from './ChatArtifactList.vue'

function artifact(index: number): ArtifactPayload {
  return {
    id: `art-${index}`,
    name: `report-${index}.md`,
    mime: 'text/markdown',
    size: 1024 + index,
    download_url: `/api/v1/artifacts/art-${index}`,
  }
}

async function settle() {
  for (let index = 0; index < 8; index += 1) {
    await Promise.resolve()
    await nextTick()
  }
}

async function mountList(props: Record<string, unknown>) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const pinia = createPinia()
  setActivePinia(pinia)
  const app = createApp(ChatArtifactList, {
    sessionKey: 'agent:main:webchat:tray',
    authToken: 'secret',
    onDownload: vi.fn(),
    onOpen: vi.fn(),
    onOpenTaskPanel: vi.fn(),
    ...props,
  })
  app.use(pinia)
  app.use(i18n)
  app.mount(el)
  await settle()
  return { app, el }
}

function chipCount(el: HTMLElement): number {
  return el.querySelectorAll('.msg-artifact-chip').length
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  document.body.innerHTML = ''
})

describe('ChatArtifactList —— 产物摘要条限流', () => {
  it('任务面板查得到全部产物时：只铺 4 枚 + 给「全部 N 项」入口', async () => {
    const artifacts = [1, 2, 3, 4, 5, 6].map(artifact)
    const onOpenTaskPanel = vi.fn()
    const { app, el } = await mountList({
      artifacts,
      navigationArtifacts: artifacts,
      taskPanelAvailable: true,
      onOpenTaskPanel,
    })

    expect(chipCount(el)).toBe(4)
    const entry = el.querySelector<HTMLButtonElement>('[data-testid="artifact-tray-all"]')
    expect(entry).not.toBeNull()
    // N 是本轮产物总数，不是可见数 —— 说「全部 4 项」会把被折叠的两项说没了。
    expect(entry?.textContent?.trim()).toBe('All 6 items · View in task panel')

    entry?.click()
    await settle()
    expect(onOpenTaskPanel).toHaveBeenCalledTimes(1)
    app.unmount()
  })

  it('宿主没接任务面板：全量铺开，不给死入口', async () => {
    const artifacts = [1, 2, 3, 4, 5, 6].map(artifact)
    const { app, el } = await mountList({
      artifacts,
      navigationArtifacts: artifacts,
      taskPanelAvailable: false,
    })

    expect(chipCount(el)).toBe(6)
    expect(el.querySelector('[data-testid="artifact-tray-all"]')).toBeNull()
    app.unmount()
  })

  it('任务面板查不到其中一项：不折叠（被藏起来就不可达了）', async () => {
    const artifacts = [1, 2, 3, 4, 5, 6].map(artifact)
    const { app, el } = await mountList({
      artifacts,
      // 索引里缺第 6 项 —— 证明不了它在面板里，就当它不在。
      navigationArtifacts: artifacts.slice(0, 5),
      taskPanelAvailable: true,
    })

    expect(chipCount(el)).toBe(6)
    expect(el.querySelector('[data-testid="artifact-tray-all"]')).toBeNull()
    app.unmount()
  })

  it('没有会话索引（navigationArtifacts 缺省）时同样不折叠', async () => {
    const artifacts = [1, 2, 3, 4, 5].map(artifact)
    const { app, el } = await mountList({
      artifacts,
      taskPanelAvailable: true,
    })

    expect(chipCount(el)).toBe(5)
    expect(el.querySelector('[data-testid="artifact-tray-all"]')).toBeNull()
    app.unmount()
  })

  it('不超过上限时不出现入口（没有可去的地方就不给按钮）', async () => {
    const artifacts = [1, 2, 3, 4].map(artifact)
    const { app, el } = await mountList({
      artifacts,
      navigationArtifacts: artifacts,
      taskPanelAvailable: true,
    })

    expect(chipCount(el)).toBe(4)
    expect(el.querySelector('[data-testid="artifact-tray-all"]')).toBeNull()
    app.unmount()
  })

  it('上限可被宿主改写（单一真源在组件默认值，调用方只覆盖）', async () => {
    const artifacts = [1, 2, 3, 4, 5, 6].map(artifact)
    const { app, el } = await mountList({
      artifacts,
      navigationArtifacts: artifacts,
      taskPanelAvailable: true,
      maxVisible: 2,
    })

    expect(chipCount(el)).toBe(2)
    expect(el.querySelector('[data-testid="artifact-tray-all"]')?.textContent?.trim())
      .toBe('All 6 items · View in task panel')
    app.unmount()
  })
})
