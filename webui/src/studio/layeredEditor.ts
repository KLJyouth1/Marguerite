/**
 * 分层图像编辑器契约（前端）。
 *
 * `core/src/tools/layered.rs` 同一契约的 TS 镜像：编辑器（层面板/标注画布）在提交
 * 重建前先做同样的 spec 校验（缺框拒绝、框合法性、id 唯一），并把三条诚实披露
 * 常驻在界面上。像素管线在 `scripts/psd_layerize.py`；预览与导出必须走同一管线
 * （PRD F5：不允许 UI 侧另写渲染规则）。
 */

/** 像素坐标框（右/下边界为开区间）。 */
export interface BoxPx {
  x0: number
  y0: number
  y1: number
  x1: number
}

/** 描边（宽/色）。 */
export interface StrokeSpec {
  widthPx: number
  color: string
}

/** 投影（dx/dy/blur/opacity）。 */
export interface ShadowSpec {
  dxPx: number
  dyPx: number
  blurPx: number
  opacity: number
}

/** 上下渐变端点色。 */
export interface GradientSpec {
  topColor: string
  bottomColor: string
}

/** 文字层 spec：内容 + 框 + 字体 + 颜色/特效（PRD F2）。 */
export interface TextLayerSpec {
  id: string
  content: string
  boxPx: BoxPx
  /** 本机字库路径；缺省由拟合器在系统字库内选择，选完写回 manifest。 */
  fontFile?: string
  fontSizePx?: number
  /** `"auto"` 表示 box 内采样（90 分位对比像素取中位数）。 */
  color: string
  stroke?: StrokeSpec
  shadow?: ShadowSpec
  gradient?: GradientSpec
}

/** 主体层 spec：框裁出可移动/隐藏/删除（PRD F3）。 */
export interface SubjectSpec {
  id: string
  boxPx: BoxPx
}

/** 分层重建 spec（PRD F1）：输入 = 原图 + spec。 */
export interface LayeredSpec {
  /** 原图路径；原图永不覆盖，一切产物都是派生新资产。 */
  sourceImage: string
  texts: TextLayerSpec[]
  subjects?: SubjectSpec[]
  /** 遮挡框双扣：既从背景遮罩扣回，也按羽化 veil 扣文字层 alpha（PRD F4）。 */
  occluders?: BoxPx[]
  /** inpaint 遮罩膨胀半径（PRD 缺省 3px，范围 2–3）。 */
  inpaintRadiusPx?: number
}

/** 诚实披露（PRD F5 规则 4）：UI 必须常驻可见的三条限制。 */
export const DISCLOSURES = [
  '文字层为栅格+语义重渲染，非 PS 原生文字层',
  '字体为拟合非识别',
  '纹理背景可能有涂抹感',
] as const

/** 缺文字框拒绝提示（手工画布标注是 P0 底线，OCR 仅辅助，PRD F6）。 */
export const MISSING_TEXT_BOX_HINT =
  '请先在画布上标注文字框（手工标注是底线，OCR 候选仅作辅助建议，须人工确认）'

export type SpecIssueKind = 'missing-text-box' | 'bad-box' | 'duplicate-text-id'

export interface SpecIssue {
  kind: SpecIssueKind
  /** 涉及的层 id 或遮挡框序号。 */
  target: string
}

function boxIsSane(box: BoxPx): boolean {
  return box.x0 < box.x1 && box.y0 < box.y1
}

/** 提交重建前的硬校验：缺框拒绝、框合法性、id 唯一（AC-10，0 背景误抹）。 */
export function validateLayeredSpec(spec: LayeredSpec): SpecIssue[] {
  const issues: SpecIssue[] = []
  if (spec.texts.length === 0) {
    issues.push({ kind: 'missing-text-box', target: 'texts' })
  }
  const seen = new Set<string>()
  for (const text of spec.texts) {
    if (seen.has(text.id)) issues.push({ kind: 'duplicate-text-id', target: text.id })
    seen.add(text.id)
    if (!boxIsSane(text.boxPx)) issues.push({ kind: 'bad-box', target: text.id })
  }
  for (const subject of spec.subjects ?? []) {
    if (!boxIsSane(subject.boxPx)) issues.push({ kind: 'bad-box', target: subject.id })
  }
  ;(spec.occluders ?? []).forEach((box, idx) => {
    if (!boxIsSane(box)) issues.push({ kind: 'bad-box', target: `occluder:${idx}` })
  })
  return issues
}

/** 改稿质量读数（psd_layerize 自测口径），随单交付的证据行来源。 */
export interface QualityMetrics {
  /** 文字区残影分（box 内与中值滤波自身差异 >40 的像素占比）。 */
  residualScore: number
  /** mask 外环线性面拟合 rmse（纹理背景退回 inpaint 时如实携带，不粉饰）。 */
  bgFitRmse: number
  /** 遮挡区 background diff（必须 0.00）。 */
  occluderBgDiff: number
}

/** 质量门禁阈值（PRD §1.3）：残影 < 0.001。 */
export const RESIDUAL_GATE = 0.001

/** 质量门禁（AC-03/AC-06）：残影 < 0.001 且遮挡区背景 diff = 0.00。 */
export function metricsPassGate(metrics: QualityMetrics): boolean {
  return metrics.residualScore < RESIDUAL_GATE && metrics.occluderBgDiff <= 0
}

/** 交付证据行（PRD §1.3「每单改稿附证据行」）。 */
export function evidenceLine(metrics: QualityMetrics, backgroundSha256: string): string {
  const residual = metrics.residualScore.toFixed(4)
  const rmse = metrics.bgFitRmse.toFixed(3)
  const occ = metrics.occluderBgDiff.toFixed(2)
  return `layered evidence: residual=${residual} bg_fit_rmse=${rmse} occluder_bg_diff=${occ} bg_sha=${backgroundSha256}`
}

/** 背景字节级不变门禁（AC-04）：仅改 text 层重跑，背景层 sha256 必须逐字节相等。 */
export function backgroundUnchanged(before: string, after: string): boolean {
  return before === after
}
