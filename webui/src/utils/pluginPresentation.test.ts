import { describe, expect, it } from 'vitest'
import {
  hasPresentation,
  presentationSummary,
  presentationTitle,
  safeBrandColor,
  type PluginPresentationData,
} from './pluginPresentation'

describe('safeBrandColor', () => {
  it('accepts #RRGGBB and trims surrounding whitespace', () => {
    expect(safeBrandColor('#aB3dEf')).toBe('#aB3dEf')
    expect(safeBrandColor('  #112233  ')).toBe('#112233')
  })

  it('rejects anything that could break out of a CSS declaration', () => {
    for (const bad of [
      'red',
      'url(javascript:alert(1))',
      '#12345',
      '#1234567',
      '#123456; color: red',
      '#12345g',
      '',
      null,
      undefined,
    ]) {
      expect(safeBrandColor(bad)).toBeNull()
    }
  })
})

describe('presentationTitle / presentationSummary', () => {
  it('falls back to the manifest name when display_name is absent or blank', () => {
    expect(presentationTitle(null, 'demo')).toBe('demo')
    expect(presentationTitle({ display_name: '   ' }, 'demo')).toBe('demo')
    expect(presentationTitle({ display_name: ' 演示插件 ' }, 'demo')).toBe('演示插件')
  })

  it('summary prefers short, then long, then manifest description', () => {
    expect(
      presentationSummary(
        { short_description: '短', long_description: '长' },
        '清单描述',
      ),
    ).toBe('短')
    expect(presentationSummary({ long_description: '长' }, '清单描述')).toBe('长')
    expect(presentationSummary({}, ' 清单描述 ')).toBe('清单描述')
    expect(presentationSummary(null, undefined)).toBe('')
  })
})

describe('hasPresentation', () => {
  const base: PluginPresentationData = { display_name: '演示' }

  it('is false for missing or entirely empty presentation', () => {
    expect(hasPresentation(null)).toBe(false)
    expect(hasPresentation({})).toBe(false)
    expect(hasPresentation({ display_name: '  ', category: '' })).toBe(false)
  })

  it('is true when any single renderable field is present', () => {
    expect(hasPresentation(base)).toBe(true)
    expect(hasPresentation({ category: '工具' })).toBe(true)
    expect(hasPresentation({ developer_name: 'Nexustar' })).toBe(true)
    expect(hasPresentation({ brand_color: '#abcdef' })).toBe(true)
  })

  it('does not count an invalid brand color as renderable', () => {
    expect(hasPresentation({ brand_color: 'red' })).toBe(false)
  })
})
