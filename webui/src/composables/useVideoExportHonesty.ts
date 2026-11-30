// useVideoExportHonesty.ts — 视频导出诚实收尾（闭环检查 C-V-03 的修复）
//
// 问题（见 marguerite-review-2026-11-30/working/closed-loop.md §C-V-03）：
// VideoCanvas.queueExport() 把 exportState 置为 'queued' 后只 emit('export-requested')，
// 而 ModesView.onVideoExport 只记一条请求 + 让娃娃走 working→done，
// 从不调用画布暴露的 markExportFailed / setExportStatus / markExportReady。
// 结果：导出按钮点完，画布永远停在 "Status: queued"，娃娃却闪 done——
// 界面在暗示"导出完成了"，实际上一个字节都没导出。
//
// 本文件是新增的宿主侧收尾函数（不改 VideoCanvas.vue / ModesView.vue 的既有副本）：
// 没有导出器接线的今天，唯一诚实的结果就是 failed + 写清原因；
// 将来真有导出器时，宿主改调 markExportReady(fileName)，本函数原地退役。
// 绝不返回 'ready'，绝不编造文件名。

export interface VideoExportCanvasHandle {
  /** 画布暴露的失败收尾（VideoCanvas.vue defineExpose）。 */
  markExportFailed?: (error: string) => void
  /** 兜底：画布暴露的通用状态设置。 */
  setExportStatus?: (status: 'idle' | 'queued' | 'generating' | 'ready' | 'failed', fileName: string | null, error: string | null) => void
}

export interface VideoExportNotice {
  code: 'EXPORT_NOT_WIRED'
  message: string
}

export type VideoExportDollState = 'error' | 'ignored'

export interface VideoExportOutcome {
  /** 宿主应把娃娃置成的状态：有就绪镜头但无导出器 → 'error'；无就绪镜头 → 'ignored'。 */
  dollState: VideoExportDollState
  /** 宿主应展示的横幅（无就绪镜头时为 null，画布自己已报错）。 */
  notice: VideoExportNotice | null
}

export const EXPORT_NOT_WIRED_MESSAGE =
  '导出尚未接线：没有可用的导出器，就绪镜头未导出任何文件。'

/**
 * 处理一次 export-requested：把画布从永久 'queued' 收尾为诚实 'failed'。
 *
 * - readyShotIds 为空：画布 queueExport() 自己已置 failed，本函数什么都不做，
 *   返回 { dollState: 'ignored', notice: null }。
 * - 否则：调 canvas.markExportFailed（无此方法时退到 setExportStatus('failed', null, …)），
 *   返回 { dollState: 'error', notice: { code: 'EXPORT_NOT_WIRED', message } }。
 * - canvas 为 null / 未暴露任一收尾方法：不抛错，只返回同样的 outcome，
 *   让宿主至少能把娃娃与横幅写对（画布状态缺口记在 notice 里，由宿主展示）。
 */
export function resolveVideoExport(
  canvas: VideoExportCanvasHandle | null | undefined,
  readyShotIds: readonly string[],
): VideoExportOutcome {
  if (readyShotIds.length === 0) {
    return { dollState: 'ignored', notice: null }
  }
  const message = `${EXPORT_NOT_WIRED_MESSAGE}（${readyShotIds.length} 个就绪镜头）`
  if (canvas?.markExportFailed) {
    canvas.markExportFailed(message)
  } else if (canvas?.setExportStatus) {
    canvas.setExportStatus('failed', null, message)
  }
  return { dollState: 'error', notice: { code: 'EXPORT_NOT_WIRED', message } }
}
