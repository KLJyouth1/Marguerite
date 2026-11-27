import { describe, expect, it } from 'vitest'
import {
  buildSpec,
  outlineToBlocks,
  outlineToSheets,
  outlineToSlides,
  parseOutline,
  toPackResult,
} from './office'

describe('office outline parsing', () => {
  it('maps # levels, bullets and paragraphs', () => {
    const lines = parseOutline('# 一、总览\n- 要点一\n## 1.1 细节\n普通正文')
    expect(lines).toEqual([
      { kind: 'h1', text: '一、总览' },
      { kind: 'bullet', text: '要点一' },
      { kind: 'h2', text: '1.1 细节' },
      { kind: 'paragraph', text: '普通正文' },
    ])
  })

  it('groups consecutive bullets into one list block for docx', () => {
    const blocks = outlineToBlocks('# 一\n- a\n- b\n正文') as Array<Record<string, unknown>>
    expect(blocks[0]).toEqual({ type: 'toc' })
    expect(blocks[1]).toEqual({ type: 'heading', level: 1, text: '一' })
    expect(blocks[2]).toEqual({ type: 'list', items: ['a', 'b'] })
    expect(blocks[3]).toEqual({ type: 'paragraph', text: '正文' })
  })

  it('builds cover + toc + one page per heading + end for pptx', () => {
    const slides = outlineToSlides('# 一\n- a\n- b\n# 二\n- c', {
      title: '标题',
      subtitle: '副标题',
    }) as Array<Record<string, unknown>>
    expect(slides[0]).toMatchObject({ layout: 'cover', title: '标题', subtitle: '副标题' })
    expect(slides[1]).toMatchObject({ layout: 'toc' })
    expect(slides.map(slide => slide.layout)).toEqual(['cover', 'toc', 'bullets', 'bullets', 'end'])
    expect(slides[2]).toMatchObject({ title: '一', layout: 'bullets' })
  })

  it('keeps leading prose on an overview page instead of dropping it', () => {
    const slides = outlineToSlides('先说明背景\n# 一\n- a', { title: 'T', subtitle: '' }) as Array<
      Record<string, unknown>
    >
    expect(slides[2]).toMatchObject({ layout: 'bullets', title: 'T' })
    expect(slides.length).toBe(5)
  })

  it('parses pipe-separated rows into a sheet with a header', () => {
    const sheets = outlineToSheets('月份 | 收入\n1月 | 120\n2月 | 150') as Array<Record<string, unknown>>
    expect(sheets[0]).toMatchObject({ name: '数据' })
    expect(sheets[0].columns).toEqual([
      { title: '月份', width: 16 },
      { title: '收入', width: 16 },
    ])
    expect(sheets[0].rows).toEqual([
      ['1月', '120'],
      ['2月', '150'],
    ])
  })

  it('falls back to a single-column list when there is no pipe', () => {
    const sheets = outlineToSheets('第一条\n第二条') as Array<Record<string, unknown>>
    expect(sheets[0].rows).toEqual([
      [1, '第一条'],
      [2, '第二条'],
    ])
  })
})

describe('office spec assembly', () => {
  const sample = {
    format: 'pptx' as const,
    template: 'formal-report',
    title: '样张标题',
    subtitle: '样张副标题',
    slides: [{ layout: 'cover', title: '样张标题' }],
  }

  it('keeps the sample content when no outline is given', () => {
    const spec = buildSpec('pptx', { template: 'formal-report', title: '我的标题' }, sample)
    expect(spec.title).toBe('我的标题')
    expect(spec.slides).toEqual(sample.slides)
    expect(spec.template).toBe('formal-report')
  })

  it('rebuilds slides from the outline and drops sample blocks', () => {
    const spec = buildSpec(
      'pptx',
      { template: 'product-launch', title: 'T', subtitle: 'S', outline: '# 一\n- a' },
      { ...sample, blocks: [{ type: 'toc' }] },
    )
    expect(spec.template).toBe('product-launch')
    expect(spec.blocks).toBeUndefined()
    expect((spec.slides as unknown[]).length).toBe(4)
  })

  it('never returns an empty title', () => {
    const spec = buildSpec('docx', { template: 'formal-report', outline: '# 一' }, null)
    expect(spec.title).toBe('未命名文档')
  })
})

describe('office result mapping', () => {
  it('summarises readouts into one line and keeps the download url', () => {
    const result = toPackResult(
      {
        ok: true,
        format: 'pptx',
        template: 'product-launch',
        path: 'C:/out/a.pptx',
        name: 'a.pptx',
        bytes: 2048,
        elapsedMs: 480,
        title: 'T',
        mime: 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
        folder: 'C:/out',
        metrics: { slides: 12 },
        warnings: ['字体回退'],
        downloadUrl: 'https://example.com/a.pptx',
        artifactId: 'art_1',
      },
      'pptx',
    )
    expect(result.ok).toBe(true)
    expect(result.summary).toContain('12 页')
    expect(result.summary).toContain('2.0 KB')
    expect(result.files[0]).toMatchObject({ name: 'a.pptx', artifactId: 'art_1' })
    expect(result.warnings).toEqual(['字体回退'])
    expect(result.office?.path).toBe('C:/out/a.pptx')
  })
})
