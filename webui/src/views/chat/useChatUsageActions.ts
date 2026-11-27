// 会话用量计量 / 上下文压缩动作（从 ChatView.vue 抽出，行为不变）。
//
// 三个入口共用同一条「说话就真的改」纪律：
//   · 手动压缩 `context.compact`：失败必须让人看见（否则按钮闪一下就恢复，像什么都没发生）；
//   · `context.rollback`：回滚到最近一次预压缩快照；
//   · 输入框窗口胶囊：写入会话级 contextWindow，再用 usage.status 复读确认。
// 底部计量条只读 `session.event.usage` 的实时累加（每次真实 LLM 调用一条），
// 轮次按本会话已完成的回答数计 —— 不再用 `usage.status` 拼「假仪表」，
// 原因见下方 sessionUsage 的注释（Rust 台账按 usage_events.session 过滤，
// 绝大多数事件落库时 session 为空串，任何会话查出来都是 0）。
import { computed, ref, watch, type Ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { patchReasoningSettings } from '@/composables/useSessions'
import { transcriptCompactionState } from '@/composables/chat/chatViewUtils'
import type { ChatCompactStatus } from '@/composables/chat/useChatCompaction'
import type { ChatUsageAccumulator } from '@/composables/chat/useChatUsageWidget'
import { cacheHitRate } from '@/composables/usage/useUsageTotals'
import type { ChatMaintenanceEvent, ChatMessage } from '@/types/chat'
import type { Message } from './chat-view.types'

export interface ChatUsageActionsDeps {
  rpc: { call: <T = unknown>(method: string, params?: Record<string, unknown>) => Promise<T> }
  sessionKey: Readonly<Ref<string>>
  messages: Readonly<Ref<Message[]>>
  usageAccum: () => ChatUsageAccumulator
  compactInFlight: Ref<boolean>
  compactStatus: Readonly<Ref<ChatCompactStatus>>
  isCompactInFlightForCurrentSession: () => boolean
  setCompactInFlight: (active: boolean, key?: string) => void
  loadCurrentSessionUsage: () => Promise<unknown>
  isDraftRoute: () => boolean
  pushToast: (message: string, options?: { tone?: 'ok' | 'info' | 'warn' | 'danger', duration?: number }) => void
}

export function useChatUsageActions(deps: ChatUsageActionsDeps) {
  const { t } = useI18n()
  const {
    rpc,
    sessionKey,
    messages,
    usageAccum,
    compactInFlight,
    compactStatus,
    isCompactInFlightForCurrentSession,
    setCompactInFlight,
    loadCurrentSessionUsage,
    isDraftRoute,
    pushToast,
  } = deps

  // 手动压缩（B2）：调用 context.compact（LLM 语义摘要优先、确定性回退）。
  // 服务端推送 session.event.compaction started/completed 事件由事件处理器接管 UI 行；
  // 网络失败无事件时手动释放 in-flight，避免按钮永久禁用。
  async function requestManualCompact() {
    if (compactInFlight.value || !sessionKey.value) return
    if (isCompactInFlightForCurrentSession()) return
    compactInFlight.value = true
    setCompactInFlight(true, sessionKey.value)
    try {
      await rpc.call<{ compacted?: boolean; mode?: string }>('context.compact', {
        sessionKey: sessionKey.value,
      })
    } catch (e) {
      setCompactInFlight(false)
      // 用户点了“压缩上下文”就必须知道没成功：否则按钮闪一下就恢复，像什么都没发生。
      pushToast(
        `上下文压缩失败：${e instanceof Error ? e.message : String(e)}。请稍后重试；当前对话未受影响。`,
        { tone: 'danger' },
      )
    } finally {
      compactInFlight.value = false
    }
  }

  /** `context.rollback`：回滚到最近一次预压缩快照（`/compact undo`）。 */
  async function requestContextRollback() {
    if (!sessionKey.value) return
    try {
      const res = await rpc.call<{ rolled_back?: boolean; message?: string; error?: string }>('context.rollback', {
        sessionKey: sessionKey.value,
      })
      if (res?.rolled_back !== true) {
        pushToast(`上下文回滚失败：${res?.error || res?.message || '无可用快照'}`, { tone: 'danger' })
        return
      }
      pushToast('已回滚到最近一次预压缩快照，请重新加载对话查看结果。', { tone: 'ok' })
    } catch (e) {
      pushToast(`上下文回滚失败：${e instanceof Error ? e.message : String(e)}`, { tone: 'danger' })
    }
  }

  // Standalone compaction has no assistant turn to own it. Anchor its lifecycle
  // in the transcript at first observation and update that same row by id, so a
  // later user turn cannot make the maintenance boundary drift down the page.
  watch(compactStatus, (status) => {
    const compactionId = String(status.compactionId || '').trim()
    if (!status.visible || !compactionId) return
    const maintenance: ChatMaintenanceEvent = {
      kind: 'context_compaction',
      compactionId,
      source: status.source || 'manual',
      state: transcriptCompactionState(status.status),
      durability: status.durability || '',
      ...(status.detail ? { detail: status.detail } : {}),
    }
    const index = messages.value.findIndex(message => (
      message.role === 'maintenance'
      && message.maintenance?.kind === 'context_compaction'
      && message.maintenance.compactionId === compactionId
    ))
    if (index >= 0) {
      const previous = messages.value[index]!
      messages.value.splice(index, 1, { ...previous, maintenance })
      return
    }
    messages.value.push({
      role: 'maintenance',
      text: '',
      ts: Date.now(),
      clientId: `live-maintenance:context-compaction:${compactionId}`,
      maintenance,
    })
  }, { flush: 'sync' })

  /** 输入框窗口胶囊：写入会话级 contextWindow，再用 usage.status 复读确认。 */
  const contextWindowBusy = ref(false)
  async function activateContextWindow(tokens: number) {
    const key = sessionKey.value
    // 草稿 key 尚未落库：后端没有这个会话，写入只会报「会话不存在」。
    // 首条消息落库（路由切到 ?session=）后入口才可用。
    if (!key || isDraftRoute() || !Number.isFinite(tokens) || tokens <= 0 || contextWindowBusy.value) return
    contextWindowBusy.value = true
    try {
      await patchReasoningSettings(key, { contextWindow: Math.floor(tokens) })
      await loadCurrentSessionUsage()
      const label = tokens >= 1_000_000
        ? `${Math.round(tokens / 100_000) / 10}M`
        : `${Math.round(tokens / 1000)}k`
      pushToast(t('chat.contextMeter.activateDone', { window: label }), { tone: 'ok' })
    } catch (err) {
      pushToast(t('chat.contextMeter.activateFailed', {
        error: err instanceof Error ? err.message : String(err),
      }), { tone: 'danger' })
    } finally {
      contextWindowBusy.value = false
    }
  }

  /**
   * 底部计量条：token 来自 `session.event.usage` 帧的实时累加（每次真实 LLM 调用
   * 一条），轮次按本会话已完成的回答数计。
   *
   * 为什么不再用 `usage.status`：Rust 台账按 `usage_events.session` 过滤，而绝大多数
   * 事件写入时 session 是空串（实测 10434 行中 6982 行 session=''），任何会话查出来
   * 都是 0；`cache.status` 的 prefix 计数在默认路径上也全为 0。两个 0 拼在一起就是
   * 用户看到的「假仪表」。缓存命中率只在真的观测到 cached>0 时才显示。
   */
  const sessionUsage = computed(() => {
    const accum = usageAccum()
    const input = Number(accum.input || 0)
    const output = Number(accum.output || 0)
    const cached = Number(accum.cacheRead || 0)
    const turns = (messages.value as ChatMessage[]).filter(
      (m) => m.role === 'assistant' && String(m.text || '').trim().length > 0,
    ).length
    return {
      input,
      output,
      cached,
      turns,
      total: input + output,
      // 与用量页同源：复用 `cacheHitRate`，避免两处各自算一遍分子分母。
      //
      // 【2026-11-08 修】原公式写死 `cached / (input + cached)`，那是**旧台账**语义
      // （当时 prompt_tokens 只记 miss）。DeepSeek/OpenAI 的 prompt_tokens 已包含
      // cache_read，写死旧公式会把真实 97% 显示成 49%（实测同轮 prompt=59908 /
      // cache=58240 → 97.2% 被算成 49.3%）。判据与推导见 useUsageTotals.cacheHitRate。
      //
      // ⚠️【2026-10-29】这个百分比是**服务商侧前缀缓存**的命中率（usage 帧里 provider 回报的
      // cache_read）。智能中枢那张「三层语义缓存」卡片走的是 `cache.status`，量的是**本地**
      // T0/T1/T2 命中 —— 两套完全不同的东西。真机审计把两者当成"同一指标两个数字"报了
      // 一条口径不一致，其实不是 bug。处置是**把文案改名**（页脚 →「服务商缓存命中」），
      // 而不是把数字对齐：强行统一等于伪造一个两个子系统都没有的值。
      cacheHitPct: cacheHitRate(input, cached),
    }
  })

  return {
    requestManualCompact,
    requestContextRollback,
    contextWindowBusy,
    activateContextWindow,
    sessionUsage,
  }
}
