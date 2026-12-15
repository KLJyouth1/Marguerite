// 启动体验契约（2026-12-16 收口）。
//
// 三条用户可见的失败曾同时存在：
//   1. 启动覆盖层等满 10s（BOOT_ORCHESTRA_MIN_MS），网关早已就绪也进不去；
//   2. 静态首屏画假的滑行进度条 + 5 行「ok 子系统」日志；
//   3. 覆盖层日志直接写出 `:18790`，把内部端口当产品文案。
//
// 这些都属于「看起来在加载」而不是「真的在加载」，所以用源码契约钉死。

import { readFileSync } from 'node:fs'

import { describe, expect, it } from 'vitest'

import * as boot from './bootSequence'

function read(relative: string): string {
  return readFileSync(new URL(relative, import.meta.url), 'utf8')
}

describe('boot presentation contract', () => {
  it('never shows a hard-coded gateway port or fake staged progress', () => {
    const source = read('./bootSequence.ts')
    expect(source).not.toContain(':18790')
    expect(source).not.toContain('BOOT_LOG')
    expect(source).not.toContain('BOOT_ORCHESTRA_MIN_MS')
    expect('BOOT_LOG' in boot).toBe(false)
    expect('BOOT_ORCHESTRA_MIN_MS' in boot).toBe(false)
  })

  it('keeps only the readiness hard cap', () => {
    expect(boot.BOOT_ORCHESTRA_MAX_MS).toBe(30_000)
  })

  it('dismisses the orchestra on readiness without a minimum hold', () => {
    const source = read('./BootOrchestra.vue')
    expect(source).not.toContain('minElapsed')
    expect(source).not.toContain('BOOT_ORCHESTRA_MIN_MS')
    // Already-ready mounts skip the overlay entirely instead of flashing it.
    expect(source).toContain('if (gateway.isReady.value)')
    expect(source).toContain('if (isReady) dismiss()')
  })

  it('paints no fake progress bar or ok-log in the static splash', () => {
    const html = read('../../../index.html')
    expect(html).not.toContain('mq-boot-bar')
    expect(html).not.toContain('mq-boot-log')
  })

  it('keeps the shell splash free of a fake indeterminate bar', () => {
    const html = read('../../../public/splash.html')
    expect(html).not.toContain('class="bar"')
    expect(html).not.toContain('@keyframes slide')
  })

  it('keeps the offline shell free of the hard-coded gateway port', () => {
    const html = read('../../../public/offline.html')
    expect(html).not.toContain('127.0.0.1:18790')
  })
})
