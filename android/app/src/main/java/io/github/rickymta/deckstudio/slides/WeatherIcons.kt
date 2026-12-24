package io.github.rickymta.deckstudio.slides

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import kotlin.math.cos
import kotlin.math.sin

enum class WxIcon { CLEAR, PARTLY, CLOUDY, FOG, DRIZZLE, RAIN, SNOW, STORM }

/** WMO weather code mapping and tiny vector icons (no image assets). */
object WeatherIcons {
    fun forCode(code: Int): WxIcon = when (code) {
        0 -> WxIcon.CLEAR
        1, 2 -> WxIcon.PARTLY
        3 -> WxIcon.CLOUDY
        45, 48 -> WxIcon.FOG
        in 51..57 -> WxIcon.DRIZZLE
        in 61..67, in 80..82 -> WxIcon.RAIN
        in 71..77, 85, 86 -> WxIcon.SNOW
        in 95..99 -> WxIcon.STORM
        else -> WxIcon.CLOUDY
    }

    fun label(icon: WxIcon): String = when (icon) {
        WxIcon.CLEAR -> "Clear"
        WxIcon.PARTLY -> "Partly cloudy"
        WxIcon.CLOUDY -> "Cloudy"
        WxIcon.FOG -> "Fog"
        WxIcon.DRIZZLE -> "Drizzle"
        WxIcon.RAIN -> "Rain"
        WxIcon.SNOW -> "Snow"
        WxIcon.STORM -> "Thunderstorm"
    }

    private const val SUN = 0xFFF5B942.toInt()
    private const val MOON = 0xFFCFD6E6.toInt()
    private const val CLOUD = 0xFFAEB7C9.toInt()
    private const val RAIN_C = 0xFF22D3EE.toInt()
    private const val SNOW_C = 0xFFE8ECF4.toInt()
    private const val BOLT = 0xFFF5B942.toInt()

    private val path = Path()
    private val cut = Path()
    private val oval = RectF()

    /** Draws [icon] inside [bounds]; [paint] is reused (colour, style and stroke are set here). Allocation-free. */
    fun draw(c: Canvas, icon: WxIcon, isDay: Boolean, bounds: RectF, paint: Paint) {
        val w = bounds.width()
        val h = bounds.height()
        val s = minOf(w, h)
        val cx = bounds.centerX()
        val cy = bounds.centerY()
        paint.strokeCap = Paint.Cap.ROUND
        paint.strokeJoin = Paint.Join.ROUND
        paint.strokeWidth = s * 0.07f
        when (icon) {
            WxIcon.CLEAR -> sunOrMoon(c, cx, cy, s * 0.5f, isDay, paint)
            WxIcon.PARTLY -> {
                sunOrMoon(c, cx - s * 0.14f, cy - s * 0.16f, s * 0.36f, isDay, paint)
                cloud(c, cx + s * 0.06f, cy + s * 0.12f, s * 0.78f, paint)
            }
            WxIcon.CLOUDY -> cloud(c, cx, cy, s * 0.9f, paint)
            WxIcon.FOG -> {
                cloud(c, cx, cy - s * 0.12f, s * 0.8f, paint)
                paint.style = Paint.Style.STROKE
                paint.color = CLOUD
                for (i in 0..1) {
                    val y = cy + s * (0.26f + 0.16f * i)
                    c.drawLine(cx - s * 0.34f, y, cx + s * 0.34f, y, paint)
                }
            }
            WxIcon.DRIZZLE -> {
                cloud(c, cx, cy - s * 0.12f, s * 0.8f, paint)
                drops(c, cx, cy + s * 0.34f, s, 3, 0.1f, paint)
            }
            WxIcon.RAIN -> {
                cloud(c, cx, cy - s * 0.12f, s * 0.8f, paint)
                drops(c, cx, cy + s * 0.3f, s, 3, 0.2f, paint)
            }
            WxIcon.SNOW -> {
                cloud(c, cx, cy - s * 0.12f, s * 0.8f, paint)
                paint.style = Paint.Style.STROKE
                paint.color = SNOW_C
                for (i in -1..1) flake(c, cx + i * s * 0.25f, cy + s * 0.36f, s * 0.07f, paint)
            }
            WxIcon.STORM -> {
                cloud(c, cx, cy - s * 0.12f, s * 0.8f, paint)
                paint.style = Paint.Style.FILL
                paint.color = BOLT
                path.rewind()
                path.moveTo(cx + s * 0.06f, cy + s * 0.12f)
                path.lineTo(cx - s * 0.12f, cy + s * 0.38f)
                path.lineTo(cx, cy + s * 0.38f)
                path.lineTo(cx - s * 0.06f, cy + s * 0.58f)
                path.lineTo(cx + s * 0.16f, cy + s * 0.3f)
                path.lineTo(cx + s * 0.04f, cy + s * 0.3f)
                path.close()
                c.drawPath(path, paint)
            }
        }
    }

    private fun sunOrMoon(c: Canvas, cx: Float, cy: Float, size: Float, isDay: Boolean, paint: Paint) {
        if (isDay) {
            paint.style = Paint.Style.FILL
            paint.color = SUN
            c.drawCircle(cx, cy, size * 0.26f, paint)
            paint.style = Paint.Style.STROKE
            val old = paint.strokeWidth
            paint.strokeWidth = size * 0.09f
            for (i in 0 until 8) {
                val a = i * Math.PI.toFloat() / 4f
                val ca = cos(a)
                val sa = sin(a)
                c.drawLine(cx + ca * size * 0.36f, cy + sa * size * 0.36f, cx + ca * size * 0.48f, cy + sa * size * 0.48f, paint)
            }
            paint.strokeWidth = old
        } else {
            // crescent: a disc with another cut out of it, whatever is behind
            paint.style = Paint.Style.FILL
            paint.color = MOON
            path.rewind()
            path.addCircle(cx, cy, size * 0.3f, Path.Direction.CW)
            cut.rewind()
            cut.addCircle(cx + size * 0.14f, cy - size * 0.1f, size * 0.26f, Path.Direction.CW)
            path.op(cut, Path.Op.DIFFERENCE)
            c.drawPath(path, paint)
        }
    }

    private fun cloud(c: Canvas, cx: Float, cy: Float, size: Float, paint: Paint) {
        paint.style = Paint.Style.FILL
        paint.color = CLOUD
        val r = size * 0.22f
        c.drawCircle(cx - size * 0.2f, cy + size * 0.06f, r * 0.8f, paint)
        c.drawCircle(cx + size * 0.02f, cy - size * 0.06f, r * 1.1f, paint)
        c.drawCircle(cx + size * 0.24f, cy + size * 0.06f, r * 0.85f, paint)
        oval.set(cx - size * 0.38f, cy + size * 0.02f, cx + size * 0.38f, cy + size * 0.26f)
        c.drawRoundRect(oval, size * 0.12f, size * 0.12f, paint)
    }

    private fun drops(c: Canvas, cx: Float, y: Float, s: Float, n: Int, len: Float, paint: Paint) {
        paint.style = Paint.Style.STROKE
        paint.color = RAIN_C
        for (i in 0 until n) {
            val x = cx + (i - (n - 1) / 2f) * s * 0.24f
            c.drawLine(x + s * 0.03f, y, x - s * 0.03f, y + s * len, paint)
        }
    }

    private fun flake(c: Canvas, x: Float, y: Float, r: Float, paint: Paint) {
        val old = paint.strokeWidth
        paint.strokeWidth = old * 0.7f
        for (i in 0 until 3) {
            val a = i * Math.PI.toFloat() / 3f
            val dx = cos(a) * r
            val dy = sin(a) * r
            c.drawLine(x - dx, y - dy, x + dx, y + dy, paint)
        }
        paint.strokeWidth = old
    }
}
