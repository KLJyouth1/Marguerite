/** 展示用的数字格式化：token 一律按 1 位小数的 k/M 缩写，比率一律按百分数。 */

export function formatTokens(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return '0'
  if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(1)}M`
  if (value >= 1000) return `${(value / 1000).toFixed(1)}k`
  return String(Math.round(value))
}

export function formatPercent(ratio: number, digits = 1): string {
  if (!Number.isFinite(ratio) || ratio <= 0) return '0%'
  return `${(Math.min(1, ratio) * 100).toFixed(digits)}%`
}

export function formatTokenRange(range: { min: number; max: number }): string {
  return `${formatTokens(range.min)} – ${formatTokens(range.max)}`
}
