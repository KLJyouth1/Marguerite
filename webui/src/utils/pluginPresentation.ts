/** 插件清单 `presentation` 段的前端投影（与 core/src/plugins/manifest.rs 同字段）。 */
export interface PluginPresentationData {
  display_name?: string | null
  short_description?: string | null
  long_description?: string | null
  developer_name?: string | null
  category?: string | null
  brand_color?: string | null
  brand_color_dark?: string | null
  logo?: string | null
}

/** 只接受 #RRGGBB。品牌色来自磁盘清单，放任任意字符串进 style 等于开 CSS 注入口。 */
export const HEX_COLOR = /^#[0-9a-fA-F]{6}$/

export function safeBrandColor(input?: string | null): string | null {
  const value = input?.trim() ?? ''
  return HEX_COLOR.test(value) ? value : null
}

export function presentationTitle(
  p: PluginPresentationData | null | undefined,
  fallback: string,
): string {
  return p?.display_name?.trim() || fallback
}

export function presentationSummary(
  p: PluginPresentationData | null | undefined,
  fallback?: string | null,
): string {
  return (
    p?.short_description?.trim() ||
    p?.long_description?.trim() ||
    fallback?.trim() ||
    ''
  )
}

/** 有任一可展示信息才渲染整段，避免给没写 presentation 的清单加一个空标题。 */
export function hasPresentation(
  p: PluginPresentationData | null | undefined,
): boolean {
  if (!p) return false
  return Boolean(
    p.display_name?.trim() ||
      p.short_description?.trim() ||
      p.long_description?.trim() ||
      p.category?.trim() ||
      p.developer_name?.trim() ||
      safeBrandColor(p.brand_color),
  )
}
