/**
 * useVideoGeneration.ts — VideoCanvas 真实生成链路（host 侧）。
 *
 * 链路：VideoCanvas 事件 → 这里选包 image-design → useCapabilityPacks().run()
 * → 成功且登记了图片文件才调 canvas.markNodeReady，否则调 markNodeFailed
 * 并把原因写进 notice（ModesView 以「生成服务未就绪」横幅展示）。
 *
 * 诚实红线（与 VideoCanvas.vue / store.ts 的约定一致）：
 * - `run()` 今天对 image-design 一定返回 PACK_NOT_WIRED（registry.ts 里
 *   image-design 仍是 `declared`，store.ts:261-284 直接短路，不碰 RPC）；
 *   即使将来包变 wired，`packs.execute` 内核 RPC 未接入时也会回退
 *   PACK_RPC_PENDING（store.ts:350-364）。两种情况这里都按失败处理，
 *   节点标 failed、横幅写清缺什么——绝不把「发出了请求」说成「已生成」。
 * - `result.ok === true` 但 `files` 为空时也按失败处理（NO_FILES）：没有
 *   登记产物就不配叫 ready，不给假进度、不给假文件。
 * - 只有 shot / scene / character 三种节点走图像生成；script / audio /
 *   edit 暂无执行器，直接 NO_EXECUTOR 失败，不借图像包冒充文本/音频生成。
 * - 空提示词不发调用（EMPTY_PROMPT）。
 * - 同一节点在途时重复请求直接忽略（'ignored'），不等第二次 run。
 *
 * 本文件不认识任何 provider、不存密钥、不调网络：唯一出口就是传进来的
 * runner（生产上是 useCapabilityPacks()，测试里注入假 runner）。
 * Provider 选择与 packs.execute image 分支的实现见
 * docs/design/video-generation-wiring-2026-11-30.md §4。
 */
import { ref, type Ref } from 'vue'
import type { PackRunResult } from '../../capabilities/packs/store'

export type VideoNodeKind = 'script' | 'character' | 'scene' | 'shot' | 'audio' | 'edit'

export interface GenerationRequest {
  nodeId: string
  kind: VideoNodeKind
  prompt: string
}

/** VideoCanvas 通过 defineExpose 交给 host 的最小操作面。 */
export interface VideoCanvasHandle {
  nodes: Array<{ id: string; kind: VideoNodeKind; prompt: string; status: string }>
  /** 角色卡（turnarounds 三视图 + 锁定态），用于提示词级角色一致性后缀。 */
  character?: { locked: boolean; turnarounds: Record<string, string | null> }
  markNodeGenerating(id: string): void
  markNodeReady(id: string, assets: string[]): void
  markNodeFailed(id: string): void
}

/** useCapabilityPacks() 返回值里本链路实际用到的子集（便于测试注入）。 */
export interface PacksRunner {
  selectPack(packId: string, sessionKey?: string): void
  setParam(key: string, value: string | number): void
  run(options?: { sessionKey?: string; projectPath?: string }): Promise<PackRunResult>
}

export type GenerationOutcome = 'ready' | 'failed' | 'ignored' | 'no-executor'

export interface GenerationNotice {
  /** 原样透传的错误码（PACK_NOT_WIRED / PACK_RPC_PENDING / NO_FILES …）。 */
  code: string
  /** 给用户看的原因：缺什么、生成了什么（答案：什么都没生成）。 */
  message: string
  nodeId: string
  at: number
}

/** 能走图像生成的节点类型；其余类型见 NO_EXECUTOR。 */
const IMAGE_KINDS: readonly VideoNodeKind[] = ['shot', 'scene', 'character']
const IMAGE_PACK_ID = 'image-design'
const IMAGE_SIZE = '1024x1024'

function messageFor(code: string, fallbackError?: string): string {
  switch (code) {
    case 'PACK_NOT_WIRED':
      return '生成服务未就绪：图像包 image-design 尚未接线（缺图像 provider 路由与 packs.execute 的 image 动作分支）。节点已标为失败，未生成任何图片。'
    case 'PACK_RPC_PENDING':
      return '生成服务未就绪：packs.execute 内核 RPC 尚未接入。节点已标为失败，未生成任何图片。'
    case 'NO_FILES':
      return '生成服务返回成功，但未登记任何图片文件：按失败处理，节点未标为就绪。'
    case 'EMPTY_PROMPT':
      return '提示词为空：先在右侧检查器里给该节点写提示词，再点生成。'
    case 'NO_EXECUTOR':
      return '该节点类型暂无生成执行器：只有镜头 / 场景 / 角色节点能走图像生成，脚本、音频与剪辑的执行器尚未接线。节点已标为失败，未生成任何内容。'
    case 'RUN_THREW':
      return `生成调用异常：${fallbackError ?? '未知错误'}。未生成任何图片。`
    default:
      return fallbackError
        ? `生成失败：${fallbackError}。未生成任何图片。`
        : '生成失败，未产出图片。'
  }
}

export function useVideoGeneration(deps: {
  /** 读当前 canvas 实例（template ref 可能为 null，例如切走了视频模式）。 */
  canvas: () => VideoCanvasHandle | null | undefined
  /** 生产上传 useCapabilityPacks()，测试注入假 runner。 */
  runner: () => PacksRunner
  sessionKey?: string
}): {
  notice: Ref<GenerationNotice | null>
  lastOutcome: Ref<GenerationOutcome | null>
  requestGeneration: (req: GenerationRequest) => Promise<GenerationOutcome>
  regenerateNode: (nodeId: string) => Promise<GenerationOutcome>
  dismissNotice: () => void
  isGenerating: (nodeId: string) => boolean
} {
  const notice = ref<GenerationNotice | null>(null)
  const lastOutcome = ref<GenerationOutcome | null>(null)
  const inFlight = new Set<string>()

  function fail(
    canvas: VideoCanvasHandle,
    nodeId: string,
    code: string,
    error?: string,
  ): GenerationOutcome {
    canvas.markNodeFailed(nodeId)
    notice.value = { code, message: messageFor(code, error), nodeId, at: Date.now() }
    lastOutcome.value = code === 'NO_EXECUTOR' ? 'no-executor' : 'failed'
    return lastOutcome.value
  }

  /** 角色一致性后缀：角色卡三视图有值时追加进提示词（只改提示词，不伪造图片）。 */
  function characterSuffix(): string {
    const character = deps.canvas()?.character
    if (!character) return ''
    const parts = (['front', 'side', 'back'] as const)
      .map((slot) => {
        const label = character.turnarounds[slot]
        return label ? `${slot}=${label}` : null
      })
      .filter((part): part is string => part !== null)
    if (parts.length === 0) return ''
    return ` [角色一致：${parts.join('；')}${character.locked ? '；已锁定' : ''}]`
  }

  async function requestGeneration(req: GenerationRequest): Promise<GenerationOutcome> {
    const canvas = deps.canvas()
    if (!canvas) return 'ignored'
    if (inFlight.has(req.nodeId)) return 'ignored'

    if (!IMAGE_KINDS.includes(req.kind)) {
      return fail(canvas, req.nodeId, 'NO_EXECUTOR')
    }
    const prompt = req.prompt.trim()
    if (!prompt) {
      return fail(canvas, req.nodeId, 'EMPTY_PROMPT')
    }

    inFlight.add(req.nodeId)
    canvas.markNodeGenerating(req.nodeId)
    try {
      const runner = deps.runner()
      runner.selectPack(IMAGE_PACK_ID, deps.sessionKey ?? '')
      runner.setParam('prompt', prompt + characterSuffix())
      runner.setParam('size', IMAGE_SIZE)
      const result = await runner.run({ sessionKey: deps.sessionKey ?? '' })

      if (result.ok && result.files.length > 0) {
        canvas.markNodeReady(
          req.nodeId,
          result.files.map((file) => file.name),
        )
        notice.value = null
        lastOutcome.value = 'ready'
        return 'ready'
      }
      const code = result.ok ? 'NO_FILES' : result.code || 'GENERATE_FAILED'
      return fail(canvas, req.nodeId, code, result.error)
    } catch (error: unknown) {
      const message = error instanceof Error ? error.message : String(error)
      return fail(canvas, req.nodeId, 'RUN_THREW', message)
    } finally {
      inFlight.delete(req.nodeId)
    }
  }

  /**
   * 单镜头重生成：regenerate-requested 只带 nodeId，提示词与类型从
   * canvas 当前节点上读（regenerateShot 已把该节点重置为 draft 并清空
   * 其 assets；其他节点一律不动）。找不到节点时直接忽略，不发调用。
   */
  async function regenerateNode(nodeId: string): Promise<GenerationOutcome> {
    const node = deps.canvas()?.nodes.find((item) => item.id === nodeId)
    if (!node) return 'ignored'
    return requestGeneration({ nodeId, kind: node.kind, prompt: node.prompt })
  }

  function dismissNotice(): void {
    notice.value = null
  }

  function isGenerating(nodeId: string): boolean {
    return inFlight.has(nodeId)
  }

  return { notice, lastOutcome, requestGeneration, regenerateNode, dismissNotice, isGenerating }
}
