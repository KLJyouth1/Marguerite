/**
 * 守卫：对话式剪辑只能以「聊天内面板」存在，不得新增页面 / 路由。
 *
 * 这条测试不锁死路由总数（其他功能可以正常加路由），而是锁死「剪辑」这一族的
 * 存在形态：router 里不得出现剪辑路由；views 里不得出现剪辑视图文件；
 * 它必须由 ChatView 内联渲染，而不是跳到独立页面。
 */
import { describe, expect, it } from 'vitest'
import { readFileSync, readdirSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { join } from 'node:path'

const routerDir = fileURLToPath(new URL('../../router/', import.meta.url))
const viewsDir = fileURLToPath(new URL('../../views/', import.meta.url))
const chatView = fileURLToPath(new URL('../../views/ChatView.vue', import.meta.url))

describe('media-edit stays inside chat', () => {
  it('router 不出现剪辑路由', () => {
    const sources = readdirSync(routerDir)
      .filter(name => name.endsWith('.ts') && !name.endsWith('.test.ts'))
      .map(name => readFileSync(join(routerDir, name), 'utf8'))
    const matches = sources.flatMap(source => source.match(/media-edit|mediaEdit|MediaEdit/g) ?? [])
    expect(matches).toEqual([])
  })

  it('views 不新增剪辑视图文件', () => {
    const offenders = readdirSync(viewsDir)
      .filter(name => /media-edit|MediaEdit/i.test(name))
    expect(offenders).toEqual([])
  })

  it('ChatView 内联渲染面板而不是跳路由', () => {
    const source = readFileSync(chatView, 'utf8')
    expect(source).toContain("from '@/features/media-edit/MediaEditPanel.vue'")
    expect(source).toContain('<MediaEditPanel')
    expect(source).not.toMatch(/router\.push\([^)]*media-edit/i)
  })
})
