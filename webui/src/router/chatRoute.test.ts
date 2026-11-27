import { describe, expect, it } from 'vitest'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { isChatRouteLocation, isChatRoutePath, isStageRouteLocation } from './chatRoute'

/**
 * 网关托管前缀守卫。
 *
 * 2026-11-11 的缺陷：`App.vue` 用 `$route.path === '/chat'` 绝对全等判定对话布局，
 * 而 webui 由网关挂在 `/control/` 下 —— 拿不到剥离后的 path 时（深链还原 / 裸
 * location / e2e 夹具）`/control/chat` 判不中，`.topbar--chat` 时有时无。
 */
describe('chat route detection (gateway /control prefix)', () => {
  it('命中裸路径与网关托管路径（含尾斜杠）', () => {
    expect(isChatRoutePath('/chat')).toBe(true)
    expect(isChatRoutePath('/control/chat')).toBe(true)
    expect(isChatRoutePath('/control/chat/')).toBe(true)
    expect(isChatRoutePath('/chat/new')).toBe(true)
    expect(isChatRoutePath('/control/chat/new')).toBe(true)
  })

  it('不命中其它目的地', () => {
    expect(isChatRoutePath('/control/settings')).toBe(false)
    expect(isChatRoutePath('/settings/chat')).toBe(false)
    expect(isChatRoutePath('/control/sessions')).toBe(false)
    expect(isChatRoutePath('/control/chatter')).toBe(false)
    expect(isChatRoutePath('/')).toBe(false)
    expect(isChatRoutePath('')).toBe(false)
  })

  it('路由 name 优先：挂什么前缀、什么 path 都命中', () => {
    expect(isChatRouteLocation({ name: 'chat', path: '/control/chat' })).toBe(true)
    expect(isChatRouteLocation({ name: 'chat-new', path: '/control/chat/new' })).toBe(true)
    expect(isChatRouteLocation({ name: 'chat', path: '/chat' })).toBe(true)
    expect(isChatRouteLocation({ name: 'settings', path: '/control/settings' })).toBe(false)
    expect(isChatRouteLocation({ name: 'usage', path: '/control/usage' })).toBe(false)
  })

  it('name 缺失时回退到规范化路径', () => {
    expect(isChatRouteLocation({ name: null, path: '/control/chat' })).toBe(true)
    expect(isChatRouteLocation({ name: undefined, path: '/chat' })).toBe(true)
    expect(isChatRouteLocation({ name: null, path: '/control/settings' })).toBe(false)
    expect(isChatRouteLocation({})).toBe(false)
  })
})

describe('App.vue 不再用绝对 path 全等判对话布局', () => {
  it('isChatRoute 走 isChatRouteLocation，而不是 $route.path 全等', () => {
    const shell = readFileSync(resolve(process.cwd(), 'src/App.vue'), 'utf8')
    // 仅仅删掉旧断言不够：必须证明它换成了与挂载前缀无关的判定。
    expect(shell).toMatch(/const isChatRoute = computed\(\(\) => isChatRouteLocation\(\$route\)\)/)
    expect(shell).not.toContain("$route.path === '/chat' || $route.path === '/chat/new'")
  })

  it('currentSessionIsVisible 也走同一判据（同类缺陷的第三处）', () => {
    const shell = readFileSync(resolve(process.cwd(), 'src/App.vue'), 'utf8')
    const fn = shell.match(/function currentSessionIsVisible\(\)[\s\S]*?\n\}/)?.[0] ?? ''
    expect(fn, '找不到 currentSessionIsVisible').not.toBe('')
    expect(fn).toContain('isChatRouteLocation($route)')
    expect(fn).not.toContain("$route.path === '/chat'")
  })
})

describe('router/index.ts 的对话路由判定同样走 isChatRouteLocation', () => {
  const source = readFileSync(resolve(process.cwd(), 'src/router/index.ts'), 'utf8')

  it('不再自建 isChatRoutePath 副本，改为复用 helper', () => {
    expect(source).toContain("import { isChatRouteLocation } from './chatRoute'")
    expect(source).not.toMatch(/function isChatRoutePath/)
    expect(source).toContain('isChatRouteLocation(to) && !isChatRouteLocation(from)')
    expect(source).toContain('!isChatRouteLocation(to)')
  })

  it('两个正反例：/control/chat 命中、/settings/chat 不命中', () => {
    expect(isChatRouteLocation({ name: null, path: '/control/chat' })).toBe(true)
    expect(isChatRouteLocation({ name: null, path: '/settings/chat' })).toBe(false)
  })
})

/**
 * 满幅工作区守卫：制片台画布不该吃阅读页那圈边距（1440×900 下左右各约 65px）。
 * 判据与对话布局同源，同样不能拿绝对 path 全等比。
 */
describe('stage route detection (full-bleed workspaces)', () => {
  it('只认路由表登记的制片台；裸路径与网关托管路径都命中', () => {
    expect(isStageRouteLocation({ name: 'studio', path: '/control/studio' })).toBe(true)
    expect(isStageRouteLocation({ name: null, path: '/studio' })).toBe(true)
    expect(isStageRouteLocation({ name: undefined, path: '/control/studio/' })).toBe(true)
  })

  it('不把其它目的地当成满幅工作区', () => {
    expect(isStageRouteLocation({ name: 'design', path: '/design' })).toBe(false)
    expect(isStageRouteLocation({ name: 'chat', path: '/control/chat' })).toBe(false)
    expect(isStageRouteLocation({ name: null, path: '/settings/studio' })).toBe(false)
    expect(isStageRouteLocation({ name: null, path: '/control/studiox' })).toBe(false)
    expect(isStageRouteLocation({})).toBe(false)
  })

  it('App.vue 的内容区按同一判据挂上 content--stage', () => {
    const shell = readFileSync(resolve(process.cwd(), 'src/App.vue'), 'utf8')
    expect(shell).toMatch(/const isStageRoute = computed\(\(\) => isStageRouteLocation\(\$route\)\)/)
    expect(shell).toContain(`'content--stage': isStageRoute`)
  })
})
