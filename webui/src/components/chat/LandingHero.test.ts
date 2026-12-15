// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest'
import { createApp, h, nextTick, type App } from 'vue'
import i18n from '@/i18n'
import LandingHero from './LandingHero.vue'

const apps: App<Element>[] = []

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

async function mountHero() {
  const host = document.createElement('div')
  document.body.appendChild(host)
  // 仍然按旧契约传入 model slot：断言它**不再被渲染**（去重后模型只在输入框有一处）。
  const app = createApp({
    render: () => h(LandingHero, {}, { model: () => h('button', { class: 'slot-model' }, 'model') }),
  })
  app.use(i18n)
  app.mount(host)
  apps.push(app)
  await nextTick()
  return host
}

describe('LandingHero', () => {
  it('只渲染问候与副标题两行，不再叠上下文胶囊', async () => {
    const host = await mountHero()

    expect(host.querySelector('.landing-hero__title')?.textContent)
      .toBe(i18n.global.t('chat.landingHero.title'))
    expect(host.querySelector('.landing-hero__subtitle')?.textContent)
      .toBe(i18n.global.t('chat.landingHero.subtitle'))
    expect(host.querySelector('.landing-hero__context')).toBeNull()
  })

  it('不再重复项目/分支/模型：这三项在上下文条与输入框里各只有一处真源', async () => {
    const host = await mountHero()

    expect(host.querySelector('[data-testid="landing-project"]')).toBeNull()
    expect(host.querySelector('[data-testid="landing-branch"]')).toBeNull()
    expect(host.querySelector('.slot-model')).toBeNull()
  })

  it('落地态只输出标题与副标题两个节点，不留空容器或额外包裹', async () => {
    const host = await mountHero()
    const root = host.querySelector('.landing-hero')

    expect(root?.children.length).toBe(2)
    expect(root?.firstElementChild?.tagName).toBe('H1')
    expect(root?.lastElementChild?.tagName).toBe('P')
  })
})
