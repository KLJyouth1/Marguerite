import { describe, expect, it } from 'vitest'
import {
  browserUrlFromWorkbenchItem,
  createBrowserWorkbenchItem,
  normalizeBrowserUrl,
} from './browserItems'

describe('browser Workbench items', () => {
  it('accepts only credential-free HTTP(S) entry URLs', () => {
    expect(normalizeBrowserUrl('https://example.com/path')).toBe('https://example.com/path')
    expect(normalizeBrowserUrl('file:///etc/passwd')).toBe('')
    expect(normalizeBrowserUrl('javascript:alert(1)')).toBe('')
    expect(normalizeBrowserUrl('https://example.com/\u0000')).toBe('')
    expect(normalizeBrowserUrl('https://user:secret@example.com/')).toBe(
      'https://example.com/',
    )
  })

  it('accepts the blank start page without accepting other about: URLs', () => {
    expect(normalizeBrowserUrl(' about:blank ')).toBe('about:blank')
    expect(normalizeBrowserUrl('ABOUT:BLANK')).toBe('about:blank')
    expect(normalizeBrowserUrl('about:config')).toBe('')
    const item = createBrowserWorkbenchItem({
      scopeId: 'agent:main:webchat:1',
      url: 'about:blank',
    })
    expect(item?.payload.initialUrl).toBe('about:blank')
    expect(item?.title).toBe('about:blank')
  })

  it('keeps raw URLs out of item identity', () => {
    const item = createBrowserWorkbenchItem({
      scopeId: 'agent:main:webchat:1',
      url: 'https://example.com/private?q=secret',
    })
    expect(item?.id).not.toContain('example.com')
    // 2026-10-24：面板改由 DOM 渲染的 CDP 镜像承载（壳没有原生表面命令，
    // 走 native 的结果是面板打不开），这里锁住宿主类型不回退。
    expect(item?.hostKind).toBe('dom')
    expect(item && browserUrlFromWorkbenchItem(item)).toBe(
      'https://example.com/private?q=secret',
    )
  })
})
