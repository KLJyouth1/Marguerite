/**
 * 语义动作 → CRDT op（纯函数）。
 *
 * 拆出来的原因：撤销栈需要**成对**的（正向 op, 逆 op），而且逆 op 的旧值必须在
 * 动手之前抓到。把这件事收在一处，属性面板、图层面板、快捷键、文本编辑都调同一份，
 * 不会出现"某个入口忘了记逆 op 导致撤销失灵"。
 */
import type { LayerRecord, PendingOp } from './types'

export interface OpPair {
  forward: PendingOp[]
  inverse: PendingOp[]
}

export function setPair(lid: string, path: string, value: unknown, previous: unknown): OpPair {
  return {
    forward: [{ k: 'set', lid, path, value }],
    inverse: [{ k: 'set', lid, path, value: previous }],
  }
}

export function insertPair(layer: LayerRecord): OpPair {
  return {
    forward: [{ k: 'ins', layer }],
    inverse: [{ k: 'del', lid: layer.id }],
  }
}

/** 删除：逆 op 用**删除前的完整快照**重插，撤销回来的是当时的样子。 */
export function deletePair(layer: LayerRecord): OpPair {
  const snapshot: LayerRecord = { ...layer }
  return {
    forward: [{ k: 'del', lid: layer.id }],
    inverse: [{ k: 'ins', layer: snapshot }],
  }
}

export function movePair(lid: string, parent: string, order: string, previousParent: string, previousOrder: string): OpPair {
  return {
    forward: [{ k: 'mv', lid, parent, order }],
    inverse: [{ k: 'mv', lid, parent: previousParent, order: previousOrder }],
  }
}

export function tokenPair(path: string, value: unknown, previous: unknown): OpPair {
  return {
    forward: [{ k: 'tok', path, value }],
    inverse: [{ k: 'tok', path, value: previous }],
  }
}

/**
 * 文本编辑的增量 op。
 *
 * 只可能是「删掉中间一段 + 插一段」：用最长公共前后缀求出来，这样两个人分别改
 * 首尾时互不干扰；整段替换（智能体 `setText`）才退化为全删全插。
 */
export function textDiffPair(
  lid: string,
  previousText: string,
  previousIds: readonly string[],
  nextText: string,
  actor: string,
  seed: string,
): OpPair {
  if (previousText === nextText) return { forward: [], inverse: [] }
  const limit = Math.min(previousText.length, nextText.length)
  let prefix = 0
  while (prefix < limit && previousText[prefix] === nextText[prefix]) prefix += 1
  let suffix = 0
  while (
    suffix < limit - prefix &&
    previousText[previousText.length - 1 - suffix] === nextText[nextText.length - 1 - suffix]
  ) {
    suffix += 1
  }
  const removedIds = previousIds.slice(prefix, previousIds.length - suffix)
  const inserted = Array.from(nextText.slice(prefix, nextText.length - suffix))
  const after = prefix > 0 ? previousIds[prefix - 1] ?? null : null
  const newIds = inserted.map((_, index) => `${actor}#${seed}${index.toString(36)}`)

  const forward: PendingOp[] = []
  const inverse: PendingOp[] = []
  if (removedIds.length > 0) {
    forward.push({ k: 'tdel', lid, ids: [...removedIds], deleted: true })
    inverse.push({ k: 'tdel', lid, ids: [...removedIds], deleted: false })
  }
  if (inserted.length > 0) {
    forward.push({ k: 'tins', lid, after, ids: newIds, chars: inserted })
    inverse.unshift({ k: 'tdel', lid, ids: [...newIds], deleted: true })
  }
  return { forward, inverse }
}

/** 把多组 OpPair 合成一条撤销记录。 */
export function mergePairs(pairs: readonly OpPair[], label: string): { label: string; forward: PendingOp[]; inverse: PendingOp[] } {
  return {
    label,
    forward: pairs.flatMap((pair) => pair.forward),
    inverse: pairs.flatMap((pair) => pair.inverse).reverse(),
  }
}
