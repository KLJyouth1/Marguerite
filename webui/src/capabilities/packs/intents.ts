import { CAPABILITY_PACKS } from './registry'
import type { CapabilityPack } from './schema'

export interface PackIntentMatch {
  packId: string
  action: string
  /** 0..1 置信度（短语命中权重远高于关键词）。 */
  confidence: number
  /** 命中的原文片段（解释记录里逐条列出）。 */
  matched: string[]
  /** 命中的包（已解析，避免调用方再查表）。 */
  pack: CapabilityPack
}

const PHRASE_WEIGHT = 0.5
const KEYWORD_WEIGHT = 0.1
const BASE = 0.35

function normalize(text: string): string {
  return text.toLowerCase().replace(/\s+/g, ' ')
}

/**
 * 按一句话判断该选哪个能力包。
 *
 * 只做「意图 → 包」的粗选：短语命中优先，关键词兜底；同一包内命中多个动作时，
 * 短语更长、命中更多的动作胜出。返回 null 表示这句话没有明确领域信号 ——
 * 此时**保持**会话已选中的包（不因为一句闲聊把能力集换掉）。
 */
export function detectPackIntent(text: string): PackIntentMatch | null {
  const haystack = normalize(text)
  if (!haystack.trim()) return null

  let best: PackIntentMatch | null = null
  for (const pack of CAPABILITY_PACKS) {
    for (const intent of pack.intents) {
      const matched: string[] = []
      let score = BASE
      for (const phrase of intent.phrases) {
        const needle = normalize(phrase)
        if (needle && haystack.includes(needle)) {
          matched.push(phrase)
          score += PHRASE_WEIGHT
        }
      }
      for (const keyword of intent.keywords) {
        const needle = normalize(keyword)
        if (needle && haystack.includes(needle)) {
          matched.push(keyword)
          score += KEYWORD_WEIGHT
        }
      }
      // Base alone (no hit) is not a signal.
      if (matched.length === 0) continue
      const confidence = Math.min(0.99, score)
      const candidate: PackIntentMatch = {
        packId: pack.id,
        action: intent.action,
        confidence,
        matched,
        pack,
      }
      if (
        !best
        || candidate.confidence > best.confidence + 0.04
        || (
          Math.abs(candidate.confidence - best.confidence) <= 0.04
          && candidate.matched.join('').length > best.matched.join('').length
        )
      ) {
        best = candidate
      }
    }
  }
  return best
}

/** 自动打开面板/自动粘住的门槛（低于它只记录候选，不打扰）。 */
export const AUTO_SELECT_CONFIDENCE = 0.8
/** 已粘住的包被替换所需的最低门槛（必须显著更强，才认为任务类型真的变了）。 */
export const SWITCH_CONFIDENCE = 0.9
/** 替换所需的领先幅度。 */
export const SWITCH_MARGIN = 0.15

/**
 * 会话级「粘住」判定：同一会话里能力集不每轮重选。
 *
 * 返回 `keep` 时，调用方**不得**修改已选中的包 —— 这是保护前缀缓存的关键：
 * 每轮换能力集会改变注入的工具集与系统段，使缓存前缀每轮失效。
 */
export function decideStickySelection(input: {
  currentPackId: string | null
  candidate: PackIntentMatch | null
}): { action: 'keep' | 'switch' | 'select' | 'none'; reason: string } {
  const { currentPackId, candidate } = input
  if (!candidate) {
    return currentPackId
      ? { action: 'keep', reason: 'no-signal' }
      : { action: 'none', reason: 'no-signal' }
  }
  if (!currentPackId) {
    return candidate.confidence >= AUTO_SELECT_CONFIDENCE
      ? { action: 'select', reason: 'session-start' }
      : { action: 'none', reason: 'low-confidence' }
  }
  if (candidate.packId === currentPackId) {
    return { action: 'keep', reason: 'same-pack' }
  }
  if (
    candidate.confidence >= SWITCH_CONFIDENCE
    && candidate.confidence >= AUTO_SELECT_CONFIDENCE + SWITCH_MARGIN
  ) {
    return { action: 'switch', reason: 'intent-change' }
  }
  return { action: 'keep', reason: 'pinned' }
}
