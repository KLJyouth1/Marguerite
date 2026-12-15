package app.marguerite.phone.ocr

import android.graphics.Bitmap
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * 文档扫描（A2 · 自带实现，不依赖 Play Services）。
 *
 * ML Kit 的 Document Scanner API 是 Play Services 侧的动态模块，做不到完全离线，所以这里
 * 用 bundled OCR 之外的另一条路：**亮度阈值找纸面 → 四向极值定四角 → 透视校正 → 对比度拉平**。
 * 全部算在本机 IntArray 上（几何与像素映射都是纯函数，可离线单测），图片字节不出设备。
 *
 * 已知边界：只对「浅色纸张压在较暗背景上」这类最常见的拍纸场景可靠；找不到可信四边形时
 * [detect] 返回 null，调用方必须如实降级（按原图存单并说明），不许假装扫过。
 */
object DocumentScan {

    data class P(val x: Float, val y: Float)

    /** 纸面四角，顺序固定为 左上 / 右上 / 右下 / 左下。 */
    data class Quad(val tl: P, val tr: P, val br: P, val bl: P) {
        val points: List<P> get() = listOf(tl, tr, br, bl)
    }

    private const val ALPHA = 0xFF shl 24
    private const val CHANNEL = 0xFF

    fun pack(r: Int, g: Int, b: Int): Int = ALPHA or (r shl 16) or (g shl 8) or b

    private fun luminance(color: Int): Int =
        (((color shr 16) and CHANNEL) * 299 + ((color shr 8) and CHANNEL) * 587 + (color and CHANNEL) * 114) / 1000

    /** 找纸面四角。找不到可信四边形（亮区太小 / 太大 / 四角退化）时返回 null。 */
    fun detect(pixels: IntArray, width: Int, height: Int): Quad? {
        if (width < 8 || height < 8 || pixels.size < width * height) return null
        val (small, sw, sh) = downscale(pixels, width, height, 320)
        val gray = IntArray(sw * sh) { luminance(small[it]) }
        val threshold = otsu(gray)
        val mask = BooleanArray(sw * sh) { gray[it] > threshold }
        val ratio = mask.count { it }.toDouble() / (sw * sh)
        if (ratio < 0.12 || ratio > 0.97) return null

        var minSum = Int.MAX_VALUE
        var maxSum = Int.MIN_VALUE
        var minDiff = Int.MAX_VALUE
        var maxDiff = Int.MIN_VALUE
        var tl: P? = null
        var br: P? = null
        var bl: P? = null
        var tr: P? = null
        for (y in 0 until sh) {
            for (x in 0 until sw) {
                if (!mask[y * sw + x]) continue
                val sum = x + y
                val diff = x - y
                if (sum < minSum) { minSum = sum; tl = P(x.toFloat(), y.toFloat()) }
                if (sum > maxSum) { maxSum = sum; br = P(x.toFloat(), y.toFloat()) }
                if (diff < minDiff) { minDiff = diff; bl = P(x.toFloat(), y.toFloat()) }
                if (diff > maxDiff) { maxDiff = diff; tr = P(x.toFloat(), y.toFloat()) }
            }
        }
        if (tl == null || tr == null || br == null || bl == null) return null
        val scaleX = width.toFloat() / sw
        val scaleY = height.toFloat() / sh
        val quad = Quad(
            P(tl.x * scaleX, tl.y * scaleY),
            P(tr.x * scaleX, tr.y * scaleY),
            P(br.x * scaleX, br.y * scaleY),
            P(bl.x * scaleX, bl.y * scaleY),
        )
        if (!isUsable(quad, width, height)) return null
        return quad
    }

    /** 四边形必须占画面足够大、且四个角互不重合，否则视为误检。 */
    fun isUsable(quad: Quad, width: Int, height: Int): Boolean {
        val pts = quad.points
        if (pts.any { it.x.isNaN() || it.y.isNaN() }) return false
        val edges = pts.indices.map { dist(pts[it], pts[(it + 1) % pts.size]) }
        if (edges.any { it < 4f }) return false
        var area = 0.0
        for (i in pts.indices) {
            val a = pts[i]
            val b = pts[(i + 1) % pts.size]
            area += a.x.toDouble() * b.y.toDouble() - b.x.toDouble() * a.y.toDouble()
        }
        area = abs(area) / 2.0
        return area >= 0.12 * width.toDouble() * height.toDouble()
    }

    private fun dist(a: P, b: P): Float = kotlin.math.hypot((a.x - b.x).toDouble(), (a.y - b.y).toDouble()).toFloat()

    /** 四角沿各自指向四边形中心的方向内收；用于避开检测边缘的背景混合像素。 */
    fun inset(quad: Quad, pixels: Float): Quad {
        val cx = quad.points.sumOf { it.x.toDouble() }.toFloat() / 4f
        val cy = quad.points.sumOf { it.y.toDouble() }.toFloat() / 4f
        fun move(p: P): P {
            val dx = cx - p.x
            val dy = cy - p.y
            val length = kotlin.math.hypot(dx.toDouble(), dy.toDouble()).toFloat()
            if (length <= pixels || length < 1e-3f) return p
            return P(p.x + dx / length * pixels, p.y + dy / length * pixels)
        }
        return Quad(move(quad.tl), move(quad.tr), move(quad.br), move(quad.bl))
    }

    /** 校正后的目标尺寸：取上下边与左右边的较长者，保留纸张比例。 */
    fun targetSize(quad: Quad): Pair<Int, Int> {
        val width = max(dist(quad.tl, quad.tr), dist(quad.bl, quad.br)).roundToInt().coerceIn(16, 2400)
        val height = max(dist(quad.tl, quad.bl), dist(quad.tr, quad.br)).roundToInt().coerceIn(16, 2400)
        return width to height
    }

    /**
     * 透视校正：解 8 元方程组求 (u,v) → (x,y) 的单应矩阵，再对每个输出像素做双线性取样。
     * 采样坐标落在图外时夹到边缘，不留黑边。
     */
    fun rectify(pixels: IntArray, width: Int, height: Int, quad: Quad, outWidth: Int, outHeight: Int): IntArray {
        val dst = listOf(P(0f, 0f), P(outWidth.toFloat(), 0f), P(outWidth.toFloat(), outHeight.toFloat()), P(0f, outHeight.toFloat()))
        // detect() 的角是最外侧亮像素的中心；若把输出边缘直接映射到这里，双线性取样会
        // 混入纸外暗背景。向纸面中心收 1 个源像素，只裁掉不可靠的最外圈，不改变纸张内容。
        val sourceQuad = inset(quad, 1f)
        val coefficients = homography(dst, sourceQuad.points)
        val out = IntArray(outWidth * outHeight)
        for (v in 0 until outHeight) {
            for (u in 0 until outWidth) {
                val src = mapPoint(coefficients, u + 0.5f, v + 0.5f)
                out[v * outWidth + u] = sample(pixels, width, height, src.x, src.y)
            }
        }
        return out
    }

    /** 单应矩阵系数 [a,b,c,d,e,f,g,h]：x=(au+bv+c)/(gu+hv+1)，y=(du+ev+f)/(gu+hv+1)。 */
    fun homography(from: List<P>, to: List<P>): DoubleArray {
        val m = Array(8) { DoubleArray(9) }
        for (i in 0 until 4) {
            val u = from[i].x.toDouble()
            val v = from[i].y.toDouble()
            val x = to[i].x.toDouble()
            val y = to[i].y.toDouble()
            val row = i * 2
            m[row][0] = u; m[row][1] = v; m[row][2] = 1.0; m[row][6] = -u * x; m[row][7] = -v * x; m[row][8] = x
            m[row + 1][3] = u; m[row + 1][4] = v; m[row + 1][5] = 1.0; m[row + 1][6] = -u * y; m[row + 1][7] = -v * y; m[row + 1][8] = y
        }
        return solve(m)
    }

    private fun solve(m: Array<DoubleArray>): DoubleArray {
        val n = m.size
        for (col in 0 until n) {
            var pivot = col
            for (row in col + 1 until n) if (abs(m[row][col]) > abs(m[pivot][col])) pivot = row
            val swap = m[col]; m[col] = m[pivot]; m[pivot] = swap
            val head = m[col][col]
            if (abs(head) < 1e-12) continue
            for (j in col..n) m[col][j] /= head
            for (row in 0 until n) {
                if (row == col) continue
                val factor = m[row][col]
                if (factor == 0.0) continue
                for (j in col..n) m[row][j] -= factor * m[col][j]
            }
        }
        return DoubleArray(n) { m[it][n] }
    }

    fun mapPoint(coefficients: DoubleArray, u: Float, v: Float): P {
        val uu = u.toDouble()
        val vv = v.toDouble()
        val denominator = coefficients[6] * uu + coefficients[7] * vv + 1.0
        if (abs(denominator) < 1e-12) return P(0f, 0f)
        val x = (coefficients[0] * uu + coefficients[1] * vv + coefficients[2]) / denominator
        val y = (coefficients[3] * uu + coefficients[4] * vv + coefficients[5]) / denominator
        return P(x.toFloat(), y.toFloat())
    }

    private fun sample(pixels: IntArray, width: Int, height: Int, x: Float, y: Float): Int {
        val cx = x.coerceIn(0f, (width - 1).toFloat())
        val cy = y.coerceIn(0f, (height - 1).toFloat())
        val x0 = cx.toInt()
        val y0 = cy.toInt()
        val x1 = min(x0 + 1, width - 1)
        val y1 = min(y0 + 1, height - 1)
        val fx = cx - x0
        val fy = cy - y0
        val top = blend(pixels[y0 * width + x0], pixels[y0 * width + x1], fx)
        val bottom = blend(pixels[y1 * width + x0], pixels[y1 * width + x1], fx)
        return blend(top, bottom, fy)
    }

    private fun blend(a: Int, b: Int, t: Float): Int {
        if (t <= 0f) return a
        if (t >= 1f) return b
        val r = ((a shr 16 and CHANNEL) * (1f - t) + (b shr 16 and CHANNEL) * t).roundToInt()
        val g = ((a shr 8 and CHANNEL) * (1f - t) + (b shr 8 and CHANNEL) * t).roundToInt()
        val bl = ((a and CHANNEL) * (1f - t) + (b and CHANNEL) * t).roundToInt()
        return pack(r.coerceIn(0, CHANNEL), g.coerceIn(0, CHANNEL), bl.coerceIn(0, CHANNEL))
    }

    /** 对比度拉平：三通道各自按 2%–98% 分位做线性拉伸，让纸面更白、字更黑。 */
    fun enhance(pixels: IntArray): IntArray {
        if (pixels.isEmpty()) return pixels
        val histograms = Array(3) { IntArray(256) }
        for (color in pixels) {
            histograms[0][(color shr 16) and CHANNEL]++
            histograms[1][(color shr 8) and CHANNEL]++
            histograms[2][color and CHANNEL]++
        }
        val low = IntArray(3)
        val high = IntArray(3)
        for (c in 0 until 3) {
            low[c] = percentile(histograms[c], pixels.size, 0.02)
            high[c] = percentile(histograms[c], pixels.size, 0.98)
            if (high[c] <= low[c]) { low[c] = 0; high[c] = CHANNEL }
        }
        val out = IntArray(pixels.size)
        for (i in pixels.indices) {
            val color = pixels[i]
            val r = stretch((color shr 16) and CHANNEL, low[0], high[0])
            val g = stretch((color shr 8) and CHANNEL, low[1], high[1])
            val b = stretch(color and CHANNEL, low[2], high[2])
            out[i] = pack(r, g, b)
        }
        return out
    }

    private fun percentile(histogram: IntArray, total: Int, fraction: Double): Int {
        val target = (total * fraction).toInt()
        var seen = 0
        for (value in 0..CHANNEL) {
            seen += histogram[value]
            if (seen >= target) return value
        }
        return CHANNEL
    }

    private fun stretch(value: Int, low: Int, high: Int): Int =
        (((value - low).toDouble() / (high - low).toDouble()) * CHANNEL).roundToInt().coerceIn(0, CHANNEL)

    private fun downscale(pixels: IntArray, width: Int, height: Int, maxEdge: Int): Triple<IntArray, Int, Int> {
        val step = max(1, (max(width, height) + maxEdge - 1) / maxEdge)
        val sw = (width + step - 1) / step
        val sh = (height + step - 1) / step
        val out = IntArray(sw * sh)
        for (sy in 0 until sh) {
            for (sx in 0 until sw) {
                var r = 0
                var g = 0
                var b = 0
                var n = 0
                for (y in sy * step until min(height, (sy + 1) * step)) {
                    for (x in sx * step until min(width, (sx + 1) * step)) {
                        val color = pixels[y * width + x]
                        r += (color shr 16) and CHANNEL
                        g += (color shr 8) and CHANNEL
                        b += color and CHANNEL
                        n++
                    }
                }
                out[sy * sw + sx] = if (n == 0) 0 else pack(r / n, g / n, b / n)
            }
        }
        return Triple(out, sw, sh)
    }

    /** Otsu 阈值：把灰度直方图分成「纸」与「底」两类，类间方差最大处即阈值。 */
    fun otsu(gray: IntArray): Int {
        val histogram = IntArray(256)
        gray.forEach { histogram[it.coerceIn(0, CHANNEL)]++ }
        val total = gray.size
        var sumAll = 0.0
        for (i in 0..CHANNEL) sumAll += i.toDouble() * histogram[i]
        var sumBackground = 0.0
        var weightBackground = 0
        var best = 0.0
        var threshold = 0
        for (t in 0..CHANNEL) {
            weightBackground += histogram[t]
            if (weightBackground == 0) continue
            val weightForeground = total - weightBackground
            if (weightForeground == 0) break
            sumBackground += t.toDouble() * histogram[t]
            val meanBackground = sumBackground / weightBackground
            val meanForeground = (sumAll - sumBackground) / weightForeground
            val between = weightBackground.toDouble() * weightForeground.toDouble() * (meanBackground - meanForeground) * (meanBackground - meanForeground)
            if (between > best) { best = between; threshold = t }
        }
        return threshold
    }

    /** Bitmap 入口：检测 → 校正 → 增强。检测不到纸面时返回 null，调用方必须如实降级。 */
    fun scan(bitmap: Bitmap): Bitmap? {
        val width = bitmap.width
        val height = bitmap.height
        if (width < 8 || height < 8) return null
        val pixels = IntArray(width * height)
        bitmap.getPixels(pixels, 0, width, 0, 0, width, height)
        val quad = detect(pixels, width, height) ?: return null
        val (outWidth, outHeight) = targetSize(quad)
        val rectified = rectify(pixels, width, height, quad, outWidth, outHeight)
        return Bitmap.createBitmap(enhance(rectified), outWidth, outHeight, Bitmap.Config.ARGB_8888)
    }
}
