// 多选消息的批量动作（从 ChatView.vue 抽出，行为不变）。
//
// 分享横幅上的四个入口（复制 / 导出 Markdown / 重跑本轮 / 引用）与「复制最后一条
// 助手回复」都只做一件事：从已渲染消息里挑出用户选中的那批，然后走**既有**动作
// （剪贴板、Markdown 构建器、regenerate 路径）。这里不新增任何导出/分享实现，
// 也不改任何 i18n 键；只是把这些纯选择逻辑从装配层搬到一个独立单元。
import { computed, type Ref } from 'vue'
import { useI18n } from 'vue-i18n'
import type { ChatRenderedMessage } from '@/types/chat'
import {
  buildChatMarkdown,
} from '@/composables/chat/useChatMarkdownExport'
import { chatMessageKey, isShareableChatMessage } from '@/utils/chat/messageIdentity'
import { copyTextWithFallback, downloadText } from '@/utils/browser'

export interface ChatShareSelectionDeps {
  renderedMessages: Readonly<Ref<ChatRenderedMessage[]>>
  selectedShareMessageIds: Readonly<Ref<Set<string>>>
  currentChatTitle: Readonly<Ref<string>>
  aiGeneratedLabel: Readonly<Ref<string>>
  pushToast: (message: string, options?: { tone?: 'ok' | 'info' | 'warn' | 'danger', duration?: number }) => void
  /** 「下一步建议」的落点：只把提示词放进输入框，不替用户发送。 */
  prefillComposer: (prompt: string) => void
  /** 批量重跑复用既有 regenerate 路径（延后读取：动作定义早于装配完成）。 */
  regenerateMessage: (message: ChatRenderedMessage) => unknown
  /** 复制单条消息复用既有 copyMessage 路径（同上，延后读取）。 */
  copyMessage: (message: ChatRenderedMessage) => unknown
  /** 退出多选：分享控制器在更晚处装配，故以 thunk 形式接入。 */
  endShareMode: () => void
}

export function useChatShareSelection(deps: ChatShareSelectionDeps) {
  const { t } = useI18n()
  const {
    renderedMessages,
    selectedShareMessageIds,
    currentChatTitle,
    aiGeneratedLabel,
    pushToast,
    prefillComposer,
    regenerateMessage,
    copyMessage,
    endShareMode,
  } = deps

  const shareableMessageCount = computed(() => renderedMessages.value.filter(isShareableChatMessage).length)
  const selectedShareCount = computed(() => selectedShareMessageIds.value.size)
  const selectedShareMessages = computed(() =>
    renderedMessages.value.filter((message, index) =>
      isShareableChatMessage(message) && selectedShareMessageIds.value.has(chatMessageKey(message, index)),
    ),
  )

  /** 引用一条消息：把摘录作为 Markdown 引用块追加进输入框，发送权仍归用户。 */
  function quoteMessage(message: ChatRenderedMessage) {
    const text = (message.text || '').trim()
    if (!text) return
    const excerpt = text.length > 1200 ? `${text.slice(0, 1200)}…` : text
    const quoted = excerpt.split('\n').map(line => `> ${line}`).join('\n')
    prefillComposer(`${quoted}\n\n`)
  }

  /** 批量复制：逐条保留角色与时间，正文按原样拼接。 */
  async function copySelectedMessages() {
    const selected = selectedShareMessages.value
    if (!selected.length) return
    const body = selected
      .map(message => {
        const role = message.roleLabel || message.displayRole || message.role
        const stamp = message.timeStr ? ` · ${message.timeStr}` : ''
        return `${role}${stamp}\n${message.text || ''}`.trim()
      })
      .join('\n\n')
    try {
      await copyTextWithFallback(body)
      pushToast(t('chat.copied'), { tone: 'ok' })
    } catch {
      pushToast(t('chat.toast.copyFailed'), { tone: 'danger' })
    }
  }

  /** 批量导出：复用会话 Markdown 构建器，只把选中的消息写进文件。 */
  function exportSelectedMessages() {
    const selected = selectedShareMessages.value
    if (!selected.length) return
    const markdown = buildChatMarkdown({
      title: currentChatTitle.value,
      exportedAt: new Date().toISOString(),
      messages: selected,
      aiGeneratedLabel: aiGeneratedLabel.value,
    })
    downloadText(
      `Marguerite-chat-selected-${new Date().toISOString().slice(0, 10)}.md`,
      'text/markdown;charset=utf-8',
      markdown,
    )
  }

  /** 批量重跑：以选中的最后一条助手消息为锚，走既有 regenerate 路径。 */
  function rerunSelectedTurn() {
    const anchor = [...selectedShareMessages.value]
      .reverse()
      .find(message => message.displayRole === 'assistant')
    if (!anchor) {
      pushToast(t('chat.shareSelectAssistant'), { tone: 'info' })
      return
    }
    endShareMode()
    regenerateMessage(anchor)
  }

  function copyLastAssistantReply() {
    const last = [...renderedMessages.value]
      .reverse()
      .find(message => message.displayRole === 'assistant' && !message.stopNotice)
    if (last) void copyMessage(last)
  }

  return {
    shareableMessageCount,
    selectedShareCount,
    selectedShareMessages,
    quoteMessage,
    copySelectedMessages,
    exportSelectedMessages,
    rerunSelectedTurn,
    copyLastAssistantReply,
  }
}
