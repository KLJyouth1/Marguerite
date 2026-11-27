/**
 * 分数索引（fractional index）：图层排序键。
 *
 * 排序键就是字符串本身，`(order, id)` 是最终比较键。这样「拖动重排」只改一个字符串，
 * 不会触发兄弟节点批量重编号，也就能安全地并发（LWW 决定谁赢，输的一方不会丢图层）。
 *
 * **必须与 `pyengine/src/opensquilla/gateway/design.py` 的 `_mid/order_after` 逐字一致**，
 * 否则服务端给智能体分配的 order 与前端算出来的会打架（顺序会跳）。两侧都有测试钉住。
 */

export const ORDER_DIGITS = '0123456789abcdefghijklmnopqrstuvwxyz'

function normalize(key: string | null | undefined): string | null {
  return key === '' || key === undefined ? null : key
}

/** 返回严格位于 `a` 与 `b` 之间的键；`b=null` 表示"排到最后（最上层）"。 */
export function mid(a: string | null, b: string | null): string {
  const left = normalize(a)
  const right = normalize(b)
  if (left !== null && right !== null && left >= right) {
    throw new Error(`order 区间非法：${left} >= ${right}`)
  }
  if (left === null && right === null) return ORDER_DIGITS[18]
  if (left === null) {
    const ib = ORDER_DIGITS.indexOf(right![0])
    if (ib < 0) throw new Error(`order 含非法字符：${right}`)
    if (ib === 0) return ORDER_DIGITS[0] + mid(null, right!.slice(1) || null)
    return ORDER_DIGITS[Math.floor(ib / 2)]
  }
  if (right === null) {
    const ia = ORDER_DIGITS.indexOf(left[left.length - 1])
    if (ia < 0) throw new Error(`order 含非法字符：${left}`)
    if (ia === ORDER_DIGITS.length - 1) return left + ORDER_DIGITS[18]
    return left.slice(0, -1) + ORDER_DIGITS[ia + 1]
  }
  let n = 0
  while (n < left.length && n < right.length && left[n] === right[n]) n += 1
  if (n > 0) return right.slice(0, n) + mid(left.slice(n) || null, right.slice(n) || null)
  const da = ORDER_DIGITS.indexOf(left[0])
  const db = ORDER_DIGITS.indexOf(right[0])
  if (da < 0 || db < 0) throw new Error(`order 含非法字符：${left} / ${right}`)
  if (db - da > 1) return ORDER_DIGITS[Math.round((da + db) / 2)]
  if (right.length > 1) return right[0]
  return ORDER_DIGITS[da] + mid(left.slice(1) || null, null)
}

/** 排在 `key` 之后（更上层）的新键；`key=null` 表示当前没有兄弟。 */
export function keyAfter(key: string | null | undefined): string {
  return mid(normalize(key), null)
}

/** 两个相邻键之间的新键（拖拽重排到两者之间时用）。 */
export function keyBetween(a: string | null | undefined, b: string | null | undefined): string {
  return mid(normalize(a), normalize(b))
}
