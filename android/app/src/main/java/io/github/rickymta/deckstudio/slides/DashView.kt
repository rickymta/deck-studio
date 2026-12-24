package io.github.rickymta.deckstudio.slides

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import android.view.View
import kotlin.math.max
import kotlin.math.min

/**
 * Shared drawing kit of the widgets. Everything is sized from the view itself (u() = dp x scale of
 * a 200 x 100 dp reference cell), nothing is a fixed pixel. Draws only when invalidated by new data.
 */
abstract class DashView(context: Context) : View(context) {
    private val density = resources.displayMetrics.density
    private var sc = 1f
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val rect = RectF()
    private val lightFace: Typeface = Typeface.create("sans-serif-light", Typeface.NORMAL)
    private val line = Path()
    private val area = Path()

    protected fun u(v: Float): Float = DashTheme.dp(v, density) * sc

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        sc = DashTheme.scale(w, h, density)
    }

    protected fun card(c: Canvas, l: Float, t: Float, r: Float, b: Float, fill: Int = DashTheme.CARD, radiusDp: Float = DashTheme.CARD_RADIUS_DP, border: Boolean = true) {
        rect.set(l, t, r, b)
        val rad = u(radiusDp)
        paint.style = Paint.Style.FILL
        paint.color = fill
        c.drawRoundRect(rect, rad, rad, paint)
        if (border) {
            paint.style = Paint.Style.STROKE
            paint.strokeWidth = max(1f, u(1f))
            paint.color = DashTheme.LINE
            c.drawRoundRect(rect, rad, rad, paint)
        }
    }

    /** Draws [s] with baseline [y]; shrinks the text to fit [maxW] when given. Returns the drawn width. */
    protected fun text(c: Canvas, s: String, x: Float, y: Float, sizeDp: Float, color: Int, bold: Boolean = false, align: Paint.Align = Paint.Align.LEFT, light: Boolean = false, maxW: Float = -1f): Float {
        paint.style = Paint.Style.FILL
        paint.color = color
        paint.typeface = when {
            bold -> Typeface.DEFAULT_BOLD
            light -> lightFace
            else -> Typeface.DEFAULT
        }
        paint.textAlign = align
        var size = u(sizeDp)
        paint.textSize = size
        var w = paint.measureText(s)
        if (maxW > 0f && w > maxW) {
            size = max(u(6f), size * maxW / w)
            paint.textSize = size
            w = paint.measureText(s)
        }
        c.drawText(s, x, y, paint)
        return w
    }

    /** [s] cut with an ellipsis so it fits [maxW] at [sizeDp]; call outside onDraw (may allocate). */
    protected fun fit(s: String, sizeDp: Float, maxW: Float, bold: Boolean = false): String {
        if (maxW <= 0f) return ""
        paint.typeface = if (bold) Typeface.DEFAULT_BOLD else Typeface.DEFAULT
        paint.textSize = u(sizeDp)
        val n = paint.breakText(s, true, maxW, null)
        return if (n >= s.length) s else s.substring(0, (n - 1).coerceAtLeast(0)) + "…"
    }

    protected fun seg(c: Canvas, x1: Float, y1: Float, x2: Float, y2: Float, color: Int, strokeDp: Float) {
        paint.style = Paint.Style.STROKE
        paint.strokeCap = Paint.Cap.ROUND
        paint.strokeWidth = max(1f, u(strokeDp))
        paint.color = color
        c.drawLine(x1, y1, x2, y2, paint)
        paint.strokeCap = Paint.Cap.BUTT
    }

    protected fun outline(c: Canvas, l: Float, t: Float, r: Float, b: Float, color: Int, radiusDp: Float, strokeDp: Float, fill: Int = 0) {
        rect.set(l, t, r, b)
        val rad = u(radiusDp)
        if (fill != 0) {
            paint.style = Paint.Style.FILL
            paint.color = fill
            c.drawRoundRect(rect, rad, rad, paint)
        }
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = max(1f, u(strokeDp))
        paint.color = color
        c.drawRoundRect(rect, rad, rad, paint)
    }

    protected fun weatherIcon(c: Canvas, icon: WxIcon, isDay: Boolean, l: Float, t: Float, r: Float, b: Float) {
        rect.set(l, t, r, b)
        WeatherIcons.draw(c, icon, isDay, rect, paint)
        paint.strokeCap = Paint.Cap.BUTT
    }

    protected fun measure(s: String, sizeDp: Float, bold: Boolean = false, light: Boolean = false): Float {
        paint.typeface = when {
            bold -> Typeface.DEFAULT_BOLD
            light -> lightFace
            else -> Typeface.DEFAULT
        }
        paint.textSize = u(sizeDp)
        return paint.measureText(s)
    }

    /** Rounded progress bar; [frac] null draws only the track. */
    protected fun bar(c: Canvas, l: Float, t: Float, r: Float, b: Float, frac: Float?, color: Int) {
        rect.set(l, t, r, b)
        val rad = (b - t) / 2f
        paint.style = Paint.Style.FILL
        paint.color = DashTheme.LINE
        c.drawRoundRect(rect, rad, rad, paint)
        if (frac != null && !frac.isNaN()) {
            rect.set(l, t, l + (r - l) * frac.coerceIn(0f, 1f), b)
            paint.color = color
            c.drawRoundRect(rect, rad, rad, paint)
        }
    }

    /** 270 degree gauge ring starting at the lower left; [frac] null draws only the track. */
    protected fun ring(c: Canvas, cx: Float, cy: Float, radius: Float, strokeDp: Float, frac: Float?, color: Int) {
        rect.set(cx - radius, cy - radius, cx + radius, cy + radius)
        paint.style = Paint.Style.STROKE
        paint.strokeCap = Paint.Cap.ROUND
        paint.strokeWidth = u(strokeDp)
        paint.color = DashTheme.LINE
        c.drawArc(rect, 135f, 270f, false, paint)
        if (frac != null && !frac.isNaN() && frac > 0f) {
            paint.color = color
            c.drawArc(rect, 135f, 270f * frac.coerceIn(0f, 1f), false, paint)
        }
        paint.strokeCap = Paint.Cap.BUTT
    }

    /**
     * Line chart (optionally with a soft area) of [s] in the box; NaN breaks the line. The points
     * are evenly spaced unless [xs] places them, 0 at the left edge and 1 at the right.
     */
    protected fun spark(c: Canvas, s: FloatArray, l: Float, t: Float, r: Float, b: Float, color: Int, lo: Float, hi: Float, fill: Boolean, strokeDp: Float = 1.5f, xs: FloatArray? = null) {
        val n = s.size
        if (n < 2 || hi <= lo) return
        paint.strokeWidth = max(1f, u(strokeDp))
        paint.strokeJoin = Paint.Join.ROUND
        var segStart = -1
        var lastX = 0f
        var firstX = 0f
        for (i in 0..n) {
            val ok = i < n && !s[i].isNaN()
            if (ok) {
                val x = l + (r - l) * (if (xs != null) xs[i] else i / (n - 1f))
                val y = b - (b - t) * ((s[i] - lo) / (hi - lo)).coerceIn(0f, 1f)
                if (segStart < 0) {
                    segStart = i; firstX = x
                    line.rewind(); line.moveTo(x, y)
                } else {
                    line.lineTo(x, y)
                }
                lastX = x
            } else if (segStart >= 0) {
                if (fill) {
                    area.set(line)
                    area.lineTo(lastX, b); area.lineTo(firstX, b); area.close()
                    paint.style = Paint.Style.FILL
                    paint.color = (color and 0x00FFFFFF) or 0x33000000
                    c.drawPath(area, paint)
                }
                paint.style = Paint.Style.STROKE
                paint.color = color
                c.drawPath(line, paint)
                segStart = -1
            }
        }
    }

    protected fun maxOf(vararg series: FloatArray): Float {
        var m = 0f
        for (s in series) for (v in s) if (!v.isNaN()) m = max(m, v)
        return m
    }

    protected fun minOfOrNaN(s: FloatArray): Float {
        var m = Float.NaN
        for (v in s) if (!v.isNaN()) m = if (m.isNaN()) v else min(m, v)
        return m
    }

    protected fun maxOfOrNaN(s: FloatArray): Float {
        var m = Float.NaN
        for (v in s) if (!v.isNaN()) m = if (m.isNaN()) v else max(m, v)
        return m
    }

    /** Vertical centre helper: baseline for text of [sizeDp] centred on [cy]. */
    protected fun baseline(cy: Float, sizeDp: Float): Float = cy + u(sizeDp) * 0.35f
}
