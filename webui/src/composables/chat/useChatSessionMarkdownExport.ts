// 导出「整段会话」为 Markdown：走 Rust `sessions.export`（format: 'markdown'），
// 由后端回放完整历史（含未加载进前端的消息），前端只负责落盘与失败提示。
//
// 与 useChatMarkdownExport 的分工：后者序列化**已渲染**的消息（所见即所得），
// 这里导出的是会话档案本身；两者的文件名 slug 规则保持一致。
import type { Ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useToasts } from '@/composables/useToasts'
import { downloadText } from '@/utils/browser'

/** 失败提示键。
 *
 * 刻意不复用 `sessions.io.exportFailed`：那个键的字面量里含 `sessions.io`，
 * 会被 `scripts/check-hardcoded-values.py` 判成硬编码域名（误报但门禁只许收紧）。
 * 本功能的失败语义也更准确——是「导出这段对话」失败，不是会话页的 I/O 失败。
 */
const EXPORT_FAILED_KEY = 'chat.exportSessionMarkdownFailed'

/** `sessions.export` 在 `format: 'markdown'` 下的返回形状（见 core/src/gateway/sessions_portability.rs）。 */
export interface SessionMarkdownExportResult {
  ok: boolean
  format?: string
  markdown?: string
  error?: string
  code?: string
}

export interface UseChatSessionMarkdownExportOptions {
  call: (
    method: string,
    params?: Record<string, unknown>,
  ) => Promise<SessionMarkdownExportResult>
  sessionKey: Readonly<Ref<string>>
}

/** 与 useChatMarkdownExport.ts 的 markdownFilename 同规则：小写、非字母数字折叠为 '-'。 */
function sessionSlug(value: string): string {
  const slug = String(value || 'session')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '')
    .slice(0, 36)
  return slug || 'session'
}

export function sessionMarkdownFilename(sessionKey: string): string {
  return `marguerite-session-${sessionSlug(sessionKey)}-${new Date().toISOString().slice(0, 10)}.md`
}

export function useChatSessionMarkdownExport(options: UseChatSessionMarkdownExportOptions) {
  const { t } = useI18n()
  const { pushToast } = useToasts()

  async function exportSessionMarkdown(sessionId = options.sessionKey.value) {
    const key = String(sessionId || '').trim()
    if (!key) return
    try {
      const result = await options.call('sessions.export', {
        sessionId: key,
        format: 'markdown',
      })
      if (!result.ok || !result.markdown) {
        pushToast(
          t(EXPORT_FAILED_KEY, { error: result.error || result.code || 'unknown' }),
          { tone: 'danger' },
        )
        return
      }
      downloadText(
        sessionMarkdownFilename(key),
        'text/markdown;charset=utf-8',
        result.markdown,
      )
    } catch (err) {
      pushToast(
        t(EXPORT_FAILED_KEY, { error: err instanceof Error ? err.message : String(err) }),
        { tone: 'danger' },
      )
    }
  }

  return {
    exportSessionMarkdown,
  }
}
