// 守卫：编队页源码不得再出现 mock 数据源或硬编码假成员/假数字。
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'

const ROOT = fileURLToPath(new URL('./', import.meta.url))

function walk(dir: string, out: string[] = []): string[] {
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry)
    if (statSync(full).isDirectory()) {
      walk(full, out)
    } else if (!/\.(test|spec)\.(ts|tsx)$/.test(entry)) {
      out.push(full)
    }
  }
  return out
}

const sources = walk(ROOT).filter((file) => /\.(ts|vue)$/.test(file))
const relativeFiles = sources.map((file) => relative(ROOT, file).replace(/\\/g, '/'))

const FORBIDDEN: Array<{ pattern: RegExp; reason: string }> = [
  { pattern: /demoRun/i, reason: 'mock 数据源必须删除' },
  { pattern: /\bmock\b/i, reason: '不得保留 mock 分支/数据源' },
  { pattern: /\bagent-\d+\b/, reason: '不得硬编码假成员名' },
  { pattern: /\b\d{1,2}\.\dk\b/, reason: '不得硬编码假 token 数字' },
  { pattern: /42\s*%/, reason: '不得硬编码假百分比' },
  { pattern: /Math\.random/, reason: '编队页不得生成随机演示数据' },
  { pattern: /\bif\s*\(\s*mock/, reason: '不得保留 if (mock) 分支' },
]

describe('formation 源码守卫', () => {
  it('至少扫描到实际源码文件', () => {
    expect(sources.length).toBeGreaterThanOrEqual(10)
  })

  it('不含 mock 数据源、假成员名或假数字', () => {
    const violations: string[] = []
    for (const file of sources) {
      const rel = relative(ROOT, file).replace(/\\/g, '/')
      const body = readFileSync(file, 'utf8')
      for (const rule of FORBIDDEN) {
        if (rule.pattern.test(body)) violations.push(`${rel}: ${rule.reason}`)
      }
    }
    expect(violations).toEqual([])
  })

  it('真实 RPC 名称存在，且没有旧的本地编译器入口', () => {
    const api = readFileSync(join(ROOT, 'api.ts'), 'utf8')
    expect(api).toContain("'formation.compile'")
    expect(api).toContain("'formation.run'")
    expect(relativeFiles).not.toContain('compiler.ts')
    expect(relativeFiles).not.toContain('demoRun.ts')
  })
})
