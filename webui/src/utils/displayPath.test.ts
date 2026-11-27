import { describe, expect, it } from 'vitest'
import { formatPathForDisplay, pathBasename } from './displayPath'

describe('formatPathForDisplay', () => {
  it('collapses a Windows home directory to ~', () => {
    expect(formatPathForDisplay('C:\\Users\\Alice\\Documents\\Work\\project\\src\\main.ts'))
      .toBe('~\\Documents\\…\\src\\main.ts')
  })

  it('collapses Unix and macOS home directories to ~', () => {
    expect(formatPathForDisplay('/home/alice/work/project/src/main.ts'))
      .toBe('~/work/…/src/main.ts')
    expect(formatPathForDisplay('/Users/bob/Documents/private/proj/file.ts'))
      .toBe('~/Documents/…/proj/file.ts')
  })

  it('keeps short home-relative paths intact', () => {
    expect(formatPathForDisplay('/Users/bob/proj/file.ts')).toBe('~/proj/file.ts')
  })

  it('keeps the drive letter for non-home Windows paths', () => {
    expect(formatPathForDisplay('D:\\code\\app\\src\\main.ts')).toBe('D:\\…\\src\\main.ts')
  })

  it('elides the middle when a path has more than three segments', () => {
    expect(formatPathForDisplay('/opt/app/src/components/deep/main.ts'))
      .toBe('/opt/…/deep/main.ts')
  })

  it('hard-truncates a still-too-long result with a trailing ellipsis', () => {
    const long = `/opt/${'a'.repeat(60)}/main.ts`
    const display = formatPathForDisplay(long)
    expect(display.endsWith('…')).toBe(true)
    expect(display.length).toBeLessThanOrEqual(48)
  })

  it('honours custom maxSegments and maxChars', () => {
    expect(formatPathForDisplay('/opt/app/src/deep/main.ts', { maxSegments: 2 }))
      .toBe('/opt/…/deep/main.ts')
    expect(formatPathForDisplay('/opt/app/src/deep/main.ts', { maxChars: 12 }).length)
      .toBeLessThanOrEqual(12)
  })

  it('returns a single-segment path unchanged', () => {
    expect(formatPathForDisplay('README.md')).toBe('README.md')
  })

  it('returns an empty string unchanged', () => {
    expect(formatPathForDisplay('')).toBe('')
  })

  it('returns a non-path string unchanged', () => {
    expect(formatPathForDisplay('Unable to open file')).toBe('Unable to open file')
  })
})

describe('pathBasename', () => {
  it('reads only the last segment on Windows and POSIX paths', () => {
    expect(pathBasename('D:\\Downloads\\Marguerite')).toBe('Marguerite')
    expect(pathBasename('/home/alice/work/project')).toBe('project')
    expect(pathBasename('C:\\Users\\Alice\\Documents\\Work\\')).toBe('Work')
  })

  it('keeps a bare name and tolerates empty input', () => {
    expect(pathBasename('Marguerite')).toBe('Marguerite')
    expect(pathBasename('')).toBe('')
  })
})
