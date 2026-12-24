package io.github.rickymta.deckstudio.panel

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import io.github.rickymta.deckstudio.slides.DashTheme
import kotlin.math.max
import kotlin.math.min

/** The card and its label, drawn the same by every widget. Real dp, not scaled with the widget. */
class WidgetCard(private val density: Float) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val labelPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Typeface.DEFAULT_BOLD
        letterSpacing = 0.14f
    }
    private val rect = RectF()
    private val inside = Path()

    /** Space between the card's edge and its content. */
    fun pad(width: Int, height: Int): Float = (min(width, height) * 0.07f).coerceIn(7f * density, 18f * density)

    /** Card fill with a 1 dp border inside the bounds. */
    fun draw(c: Canvas, width: Int, height: Int) {
        val stroke = max(1f, density)
        val radius = DashTheme.CARD_RADIUS_DP * density
        rect.set(stroke / 2, stroke / 2, width - stroke / 2, height - stroke / 2)
        paint.style = Paint.Style.FILL
        paint.color = DashTheme.CARD
        c.drawRoundRect(rect, radius, radius, paint)
        paint.style = Paint.Style.STROKE
        paint.strokeWidth = stroke
        paint.color = DashTheme.LINE
        c.drawRoundRect(rect, radius, radius, paint)
    }

    /** Keeps what is drawn next inside the card's border, up to the canvas' restore. */
    fun clip(c: Canvas, width: Int, height: Int) {
        val border = max(1f, density)
        val radius = DashTheme.CARD_RADIUS_DP * density - border
        rect.set(border, border, width - border, height - border)
        inside.rewind()
        inside.addRoundRect(rect, radius, radius, Path.Direction.CW)
        c.clipPath(inside)
    }

    private fun labelSize(width: Int, height: Int) = (min(width, height) * 0.072f).coerceIn(8f * density, 13f * density)

    /** Lower edge of the label's line. */
    fun labelBottom(width: Int, height: Int): Float = pad(width, height) + labelLine(width, height)

    /** Height of the label's line. */
    fun labelLine(width: Int, height: Int): Float = labelSize(width, height) * 1.25f

    /** Width of a label from [fitLabel]. */
    fun labelWidth(fitted: String, width: Int, height: Int): Float {
        labelPaint.textSize = labelSize(width, height)
        return labelPaint.measureText(fitted)
    }

    /** [text] as a label, cut with an ellipsis where it would leave [room]; may allocate. */
    fun fitLabel(text: String, width: Int, height: Int, room: Float = width - 2 * pad(width, height)): String {
        val s = text.uppercase()
        labelPaint.textSize = labelSize(width, height)
        val n = labelPaint.breakText(s, true, room, null)
        return if (n >= s.length) s else s.take((n - 1).coerceAtLeast(0)).trimEnd() + "…"
    }

    /** Uppercase bold label at the top left; shrinks rather than leaving the card. */
    fun label(c: Canvas, text: String, color: Int, width: Int, height: Int) {
        val pad = pad(width, height)
        val s = text.uppercase()
        labelPaint.color = color
        labelPaint.textSize = labelSize(width, height)
        val room = width - 2 * pad
        val w = labelPaint.measureText(s)
        if (w > room && room > 0f) labelPaint.textSize *= room / w
        c.drawText(s, pad, pad - labelPaint.ascent(), labelPaint)
    }

    /** A label from [fitLabel] anywhere in the card, its line starting at [top]. */
    fun labelAt(c: Canvas, fitted: String, color: Int, x: Float, top: Float, width: Int, height: Int, align: Paint.Align) {
        labelPaint.color = color
        labelPaint.textSize = labelSize(width, height)
        labelPaint.textAlign = align
        c.drawText(fitted, x, top - labelPaint.ascent(), labelPaint)
        labelPaint.textAlign = Paint.Align.LEFT
    }
}
