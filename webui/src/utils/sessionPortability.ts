/**
 * 会话 JSON 可移植性边界：后端 `sessions.export/import` 返回的是可移植子集，
 * 不是完整 SQLite 备份。缺失字段必须显示为未恢复，不能因 ok:true 就宣称无损。
 */
export interface SessionPortabilityMetadata {
  portability?: unknown
  fullFidelity?: unknown
  notRestoredFields?: unknown
  stateRestore?: unknown
  stateRestoreNotice?: unknown
  sensitiveContentWarning?: unknown
}

export const EXPECTED_SESSION_UNRESTORED_FIELDS = [
  'agentId',
  'archivedAt',
  'deletedAt',
  'updatedAt',
  'turnId',
  'startedAt',
  'clientMessageId',
  'attachments',
  'state',
  'turnAttempts',
] as const

export function unrestoredFieldList(metadata: SessionPortabilityMetadata): string[] {
  const reported = Array.isArray(metadata.notRestoredFields)
    ? metadata.notRestoredFields.filter((field): field is string => typeof field === 'string')
    : []
  // 旧网关没有该字段时不能编造“已全部恢复”：展示已知的当前子集边界。
  return reported.length > 0 ? [...new Set(reported)] : [...EXPECTED_SESSION_UNRESTORED_FIELDS]
}

export function sessionExportBoundary(metadata: SessionPortabilityMetadata): {
  subset: boolean
  sensitiveWarning: string | null
} {
  return {
    subset: metadata.portability === 'subset' || metadata.fullFidelity === false,
    sensitiveWarning:
      typeof metadata.sensitiveContentWarning === 'string' && metadata.sensitiveContentWarning.trim()
        ? metadata.sensitiveContentWarning
        : null,
  }
}

export function sessionImportWasPartial(result: {
  partial?: unknown
  skipped?: unknown
  omittedMessages?: unknown
  imported?: unknown
}): boolean {
  if (result.partial === true) return true
  if (Array.isArray(result.skipped) && result.skipped.length > 0) return true
  if (typeof result.omittedMessages === 'number' && result.omittedMessages > 0) return true
  return false
}
