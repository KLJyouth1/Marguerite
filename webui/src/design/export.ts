/**
 * 导出：PNG（Canvas2D 重绘）+ 设计令牌 JSON。
 *
 * 为什么不截 DOM：设计稿要能导到 2x/3x，截 DOM 在高倍率下会把文字渲染成模糊位图；
 * Canvas2D 重绘能给出干净的矢量结果。代价是**字体度量与 DOM 有细微差异**
 * （换行点可能差一行），这一点写在交付说明里，不假装一致。
 */
import type { DesignTokens, MaterializedDoc, MaterializedLayer } from './types'
import { releaseLayerMedia, resolveLayerMedia } from './media'

const CSS_VAR_CACHE = new Map<string, string>()

/** 下载触发后延迟回收 blob URL 的时间（ms），给浏览器留出取走文件的窗口。 */
const BLOB_URL_REVOKE_DELAY_MS = 4000

function readCssVar(name: string): string {
  const cached = CSS_VAR_CACHE.get(name)
  if (cached) return cached
  let value = ''
  try {
    value = getComputedStyle(document.documentElement).getPropertyValue(`--${name}`).trim()
  } catch {
    console.warn('[F10] swallowed error at webui/src/design/export.ts:18')
    value = ''
  }
  CSS_VAR_CACHE.set(name, value)
  return value
}

/** 语义色名 → 真实颜色。设计稿里存的是令牌名，导出时才落到具体色值。 */
export function resolveColor(name: string | undefined, tokens: DesignTokens): string {
  if (!name) return 'transparent'
  const value = String(name).trim()
  if (!value || value === 'transparent' || value === 'none') return 'transparent'
  if (/^(#|rgb|hsl|oklch|color\()/i.test(value)) return value
  if (value.startsWith('var(')) return value
  const mapped = tokens.color[value]
  if (mapped && mapped !== value) return resolveColor(mapped, tokens)
  return readCssVar(value) || 'transparent'
}

function roundRectPath(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, radius: number) {
  const r = Math.max(0, Math.min(radius, Math.min(w, h) / 2))
  ctx.beginPath()
  if (r <= 0.01) {
    ctx.rect(x, y, w, h)
    return
  }
  ctx.moveTo(x + r, y)
  ctx.lineTo(x + w - r, y)
  ctx.arcTo(x + w, y, x + w, y + r, r)
  ctx.lineTo(x + w, y + h - r)
  ctx.arcTo(x + w, y + h, x + w - r, y + h, r)
  ctx.lineTo(x + r, y + h)
  ctx.arcTo(x, y + h, x, y + h - r, r)
  ctx.lineTo(x, y + r)
  ctx.arcTo(x, y, x + r, y, r)
  ctx.closePath()
}

const CJK = /[\u3000-\u9fff\uff00-\uffef]/

/** 按词（拉丁）/按字（中日韩）折行，尽量不把英文单词劈开。 */
export function wrapText(ctx: CanvasRenderingContext2D, text: string, maxWidth: number): string[] {
  const lines: string[] = []
  for (const paragraph of text.split('\n')) {
    if (paragraph === '') {
      lines.push('')
      continue
    }
    const tokens: string[] = []
    let buffer = ''
    for (const char of paragraph) {
      if (CJK.test(char) || char === ' ') {
        if (buffer) {
          tokens.push(buffer)
          buffer = ''
        }
        tokens.push(char)
      } else {
        buffer += char
      }
    }
    if (buffer) tokens.push(buffer)

    let line = ''
    for (const token of tokens) {
      const candidate = line + token
      if (line && ctx.measureText(candidate).width > maxWidth) {
        lines.push(line)
        line = token === ' ' ? '' : token
      } else {
        line = candidate
      }
    }
    lines.push(line)
  }
  return lines
}

export interface PngExportResult {
  blob: Blob
  width: number
  height: number
  skippedImages: number
}

async function loadImage(url: string): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    const image = new Image()
    image.crossOrigin = 'anonymous'
    image.onload = () => resolve(image)
    image.onerror = () => resolve(null)
    image.src = url
  })
}

async function drawLayer(
  ctx: CanvasRenderingContext2D,
  layer: MaterializedLayer,
  doc: MaterializedDoc,
  offset: { x: number; y: number },
  counter: { skipped: number },
): Promise<void> {
  if (!layer.visible) return
  const x = offset.x + layer.x
  const y = offset.y + layer.y
  const cx = x + layer.width / 2
  const cy = y + layer.height / 2
  ctx.save()
  if (layer.rotation) {
    ctx.translate(cx, cy)
    ctx.rotate((layer.rotation * Math.PI) / 180)
    ctx.translate(-cx, -cy)
  }
  ctx.globalAlpha = Math.max(0, Math.min(1, layer.opacity))
  const fill = resolveColor(layer.fill, doc.tokens)
  const stroke = resolveColor(layer.stroke, doc.tokens)

  if (layer.kind === 'group') {
    for (const childId of layer.childIds) {
      const child = doc.layers.get(childId)
      if (child) await drawLayer(ctx, child, doc, { x, y }, counter)
    }
    ctx.restore()
    return
  }

  if (layer.kind === 'text') {
    const font = layer.font ?? { size: 16, weight: 400, lineHeight: 1.4 }
    const family = font.family || readCssVar('font-sans') || 'sans-serif'
    ctx.font = `${font.weight} ${font.size}px ${family}, "Noto Sans SC", system-ui, sans-serif`
    ctx.textBaseline = 'top'
    ctx.fillStyle = resolveColor(font.color || 'text', doc.tokens)
    if (font.letterSpacing) {
      // Canvas2D 的 letterSpacing 在部分内核缺失，逐字绘制兜底。
      let cursorX = x
      for (const char of layer.text) {
        ctx.fillText(char, cursorX, y)
        cursorX += ctx.measureText(char).width + font.letterSpacing
      }
    } else {
      const lines = wrapText(ctx, layer.text, layer.width)
      lines.forEach((line, index) => {
        ctx.fillText(line, x, y + index * font.size * font.lineHeight)
      })
    }
  } else if (layer.kind === 'ellipse') {
    ctx.beginPath()
    ctx.ellipse(cx, cy, layer.width / 2, layer.height / 2, 0, 0, Math.PI * 2)
    if (fill !== 'transparent') {
      ctx.fillStyle = fill
      ctx.fill()
    }
    if (stroke !== 'transparent' && layer.strokeWidth > 0) {
      ctx.strokeStyle = stroke
      ctx.lineWidth = layer.strokeWidth
      ctx.stroke()
    }
  } else if (layer.kind === 'line') {
    ctx.beginPath()
    ctx.moveTo(x, cy)
    ctx.lineTo(x + layer.width, cy)
    ctx.strokeStyle = fill === 'transparent' ? resolveColor('text', doc.tokens) : fill
    ctx.lineWidth = Math.max(1, layer.strokeWidth || 1)
    ctx.stroke()
  } else if (layer.kind === 'image' && layer.imageUrl) {
    let resolved = ''
    try {
      resolved = await resolveLayerMedia(layer.imageUrl)
      const image = await loadImage(resolved)
      if (image) {
        ctx.save()
        roundRectPath(ctx, x, y, layer.width, layer.height, layer.radius)
        ctx.clip()
        ctx.drawImage(image, x, y, layer.width, layer.height)
        ctx.restore()
      } else {
        counter.skipped += 1
      }
    } catch (error) {
      console.error('[design-export] image load failed', layer.imageUrl, error)
      counter.skipped += 1
    } finally {
      releaseLayerMedia(resolved)
    }
  } else {
    roundRectPath(ctx, x, y, layer.width, layer.height, layer.radius)
    if (fill !== 'transparent') {
      ctx.fillStyle = fill
      ctx.fill()
    }
    if (stroke !== 'transparent' && layer.strokeWidth > 0) {
      ctx.strokeStyle = stroke
      ctx.lineWidth = layer.strokeWidth
      ctx.stroke()
    }
  }
  ctx.restore()
}

/** 把一块画板重绘成 PNG（`scale=2` 即导出 2x）。 */
export async function renderArtboardPng(
  doc: MaterializedDoc,
  artboardId: string,
  options: { scale?: number; transparent?: boolean } = {},
): Promise<PngExportResult> {
  const artboard = doc.artboards.find((item) => item.id === artboardId) ?? doc.artboards[0]
  if (!artboard) throw new Error('没有画板可导出')
  const scale = Math.max(1, Math.min(4, options.scale ?? 2))
  const canvas = document.createElement('canvas')
  canvas.width = Math.round(artboard.width * scale)
  canvas.height = Math.round(artboard.height * scale)
  const ctx = canvas.getContext('2d')
  if (!ctx) throw new Error('浏览器不支持 Canvas2D')
  ctx.scale(scale, scale)
  if (!options.transparent) {
    ctx.fillStyle = resolveColor(artboard.background, doc.tokens)
    ctx.fillRect(0, 0, artboard.width, artboard.height)
  }
  const counter = { skipped: 0 }
  const ids = doc.children.get(artboard.id) ?? []
  for (const id of ids) {
    const layer = doc.layers.get(id)
    if (layer) await drawLayer(ctx, layer, doc, { x: 0, y: 0 }, counter)
  }
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'))
  if (!blob) throw new Error('PNG 编码失败')
  return { blob, width: canvas.width, height: canvas.height, skippedImages: counter.skipped }
}

export function downloadBlob(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob)
  const link = document.createElement('a')
  link.href = url
  link.download = filename
  document.body.appendChild(link)
  link.click()
  link.remove()
  setTimeout(() => URL.revokeObjectURL(url), BLOB_URL_REVOKE_DELAY_MS)
}

export function tokensJson(doc: MaterializedDoc, docId: string): string {
  return JSON.stringify(
    {
      $schema: 'marguerite.design.tokens/v1',
      docId,
      generatedAt: new Date().toISOString(),
      tokens: doc.tokens,
    },
    null,
    2,
  )
}

export function safeFilename(title: string, extension: string): string {
  const cleaned = title.replace(/[\\/:*?"<>|\s]+/g, '-').replace(/^-+|-+$/g, '') || 'design'
  return `${cleaned}.${extension}`
}
