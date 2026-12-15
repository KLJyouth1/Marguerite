/**
 * useComposerBridge — 三模式 Composer 的统一模型通道桥接（P0-8 / 设计 §6.3）。
 *
 * 纪律（不可退让）：
 *  - **有通道才真发真收，无通道诚实空态**：绝不伪造 assistant 回复、不演
 *    thinking/working/done 状态机（A-02 闭环审计结论）。
 *  - **不写死必然失败的地址**：relay HTTP 主干（T04）需上游 key + 预算 + nginx
 *    /api/ 反代，本批尚未配置；因此本 bridge 的主路径是「桌面在线同源网关 RPC
 *    chat.send」——用 rpcStore.isConnected + supportsMethod 做能力探测，探测
 *    不到就诚实空态。relay 云主干留待 T04 拍板配置后接入（见 dispatchToModel
 *    的 relay 分支占位，默认关闭，绝不假装可用）。
 *  - **密钥不上站**：本文件不含任何 provider key / base_url。
 *
 * 三模式（video/code/office）共用本通道，仅 system prompt 提示词不同；提示词
 * 只作为请求的 mode 语义标签下发，不伪造任何执行结果。
 */
import { computed, type Ref } from 'vue'
import { useRpcStore } from '@/stores/rpc'
import type { ModeId } from '@/components/marguerite/tokens'

/** 通道状态：online=可真发；offline=无可用通道（诚实空态）。 */
export type ComposerChannelState = 'online' | 'offline'

export interface ComposerDispatchResult {
  /** 是否真的把请求交给了某个后端（false=诚实空态，消息只在本地）。 */
  sent: boolean
  /** 通道来源，用于界面如实标注；offline 时为 'none'。 */
  channel: 'gateway-rpc' | 'none'
  /** 后端回执摘要（若网关同步返回了可读内容）。绝不自行编造。 */
  receipt?: string
  /** 诚实空态原因（offline 时给出，供 UI 展示）。 */
  reason?: string
}

export interface ComposerBridge {
  channelState: Ref<ComposerChannelState>
  /** 当前通道是否可用（响应式）。 */
  isOnline: () => boolean
  /**
   * 把一条 composer 消息送往模型通道。三模式共用，仅 mode 语义不同。
   * 有通道：走网关 chat.send，拿真实回执；无通道：返回 sent=false + 诚实原因。
   */
  dispatchToModel: (text: string, mode: ModeId, model?: string) => Promise<ComposerDispatchResult>
}

/** 各模式下发给网关的 system 语义标签（不是回复内容，不伪造任何结果）。 */
const MODE_PROMPTS: Record<ModeId, string> = {
  video: 'video-workspace',
  coding: 'coding-workspace',
  office: 'office-workspace',
  home: 'general',
}

/**
 * 创建 composer→模型通道桥接。必须在组件 setup 内调用（使用 useRpcStore）。
 */
export function useComposerBridge(): ComposerBridge {
  const rpc = useRpcStore()

  /**
   * 能力探测：只有「RPC 已连接」且「网关声明支持 chat.send」才算有通道。
   * supportsMethod 来自网关 initialize 的 methods 列表（真实能力，不猜）。
   */
  const channelState = computed<ComposerChannelState>(() =>
    rpc.isConnected && rpc.supportsMethod('chat.send') ? 'online' : 'offline',
  )

  function isOnline(): boolean {
    return channelState.value === 'online'
  }

  async function dispatchToModel(
    text: string,
    mode: ModeId,
    model?: string,
  ): Promise<ComposerDispatchResult> {
    if (!isOnline()) {
      // 诚实空态：不发送、不伪造回复。reason 供 UI 显示，文案由组件 i18n 决定。
      return {
        sent: false,
        channel: 'none',
        reason: rpc.isConnected
          ? 'gateway-method-unavailable'
          : 'gateway-offline',
      }
    }

    // 云端 relay 主干（T04）：上游 key/预算/反代未配置前**不启用**。
    // 这里刻意不提供 fetch 到必然 503 的地址假装可用；配置就绪后由 T04 打开。
    // const RELAY_ENABLED = false; // T04 拍板 + 配置后接 /api/v1/relay/chat/completions

    try {
      // 桌面在线：同源网关 RPC chat.send（真实方法）。写型调用 queue:false，
      // 断线立即失败而非排队重放，避免重复副作用。
      const receipt = await rpc.call<unknown>(
        'chat.send',
        {
          text,
          mode: MODE_PROMPTS[mode] ?? 'general',
          ...(model ? { model } : {}),
        },
        { queue: false },
      )
      // 只如实呈现网关同步回执中**确实存在**的文本；没有就标注"已送达，等待网关事件"。
      // 绝不自行生成 assistant 回复内容。
      const summary = extractReceipt(receipt)
      return {
        sent: true,
        channel: 'gateway-rpc',
        receipt: summary ?? 'delivered-awaiting-gateway-events',
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error)
      console.warn('[composer] chat.send 失败，按未送达上报', error)
      return {
        sent: false,
        channel: 'none',
        reason: `gateway-error: ${message}`,
      }
    }
  }

  return { channelState, isOnline, dispatchToModel }
}

/**
 * 从网关回执中挑出可读摘要。只读取真实字段，缺失即返回 undefined。
 * 不猜、不拼、不生成。
 */
function extractReceipt(receipt: unknown): string | undefined {
  if (receipt == null) return undefined
  if (typeof receipt === 'string') return receipt.slice(0, 400)
  if (typeof receipt === 'object') {
    const obj = receipt as Record<string, unknown>
    for (const key of ['taskId', 'task_id', 'id', 'accepted', 'message', 'reply']) {
      const value = obj[key]
      if (typeof value === 'string' && value.trim()) return value.slice(0, 400)
      if (typeof value === 'boolean') return String(value)
    }
  }
  return undefined
}
