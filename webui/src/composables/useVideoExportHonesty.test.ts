// useVideoExportHonesty.test.ts — 闭环检查 C-V-03 修复的自检。
// 断言：导出无接线时画布必须离开 'queued'、娃娃必须是 error、绝不出现 ready/文件名。
import { describe, expect, it, vi } from 'vitest'
import {
  EXPORT_NOT_WIRED_MESSAGE,
  resolveVideoExport,
  type VideoExportCanvasHandle,
} from './useVideoExportHonesty'

describe('resolveVideoExport', () => {
  it('无就绪镜头时什么都不做：画布自己已报错，宿主忽略', () => {
    const canvas: VideoExportCanvasHandle = {
      markExportFailed: vi.fn(),
      setExportStatus: vi.fn(),
    }
    const outcome = resolveVideoExport(canvas, [])
    expect(outcome).toEqual({ dollState: 'ignored', notice: null })
    expect(canvas.markExportFailed).not.toHaveBeenCalled()
    expect(canvas.setExportStatus).not.toHaveBeenCalled()
  })

  it('有就绪镜头时调 markExportFailed，娃娃 error，横幅带 EXPORT_NOT_WIRED', () => {
    const canvas: VideoExportCanvasHandle = { markExportFailed: vi.fn() }
    const outcome = resolveVideoExport(canvas, ['shot-1', 'shot-2'])
    expect(canvas.markExportFailed).toHaveBeenCalledTimes(1)
    const message = (canvas.markExportFailed as ReturnType<typeof vi.fn>).mock.calls[0][0] as string
    expect(message).toContain('2 个就绪镜头')
    expect(message).toContain(EXPORT_NOT_WIRED_MESSAGE)
    expect(outcome.dollState).toBe('error')
    expect(outcome.notice?.code).toBe('EXPORT_NOT_WIRED')
    expect(outcome.notice?.message).toBe(message)
  })

  it('没有 markExportFailed 时退到 setExportStatus("failed", null, …)', () => {
    const canvas: VideoExportCanvasHandle = { setExportStatus: vi.fn() }
    const outcome = resolveVideoExport(canvas, ['shot-1'])
    expect(canvas.setExportStatus).toHaveBeenCalledWith(
      'failed',
      null,
      expect.stringContaining(EXPORT_NOT_WIRED_MESSAGE),
    )
    expect(outcome.dollState).toBe('error')
  })

  it('canvas 为 null 时不抛错，仍返回 error outcome（宿主至少能把娃娃与横幅写对）', () => {
    const outcome = resolveVideoExport(null, ['shot-1'])
    expect(outcome.dollState).toBe('error')
    expect(outcome.notice?.code).toBe('EXPORT_NOT_WIRED')
  })

  it('canvas 未暴露任一收尾方法时不抛错', () => {
    const outcome = resolveVideoExport({}, ['shot-1'])
    expect(outcome.dollState).toBe('error')
    expect(outcome.notice).not.toBeNull()
  })

  it('永远不返回 ready、不编造文件名', () => {
    const canvas: VideoExportCanvasHandle = { markExportFailed: vi.fn() }
    const outcome = resolveVideoExport(canvas, ['shot-1'])
    expect(outcome.dollState).not.toBe('ready')
    expect(JSON.stringify(outcome)).not.toMatch(/\.mp4|\.mov|\.webm/)
  })
})
