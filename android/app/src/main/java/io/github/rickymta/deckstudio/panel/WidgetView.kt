package io.github.rickymta.deckstudio.panel

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.text.format.DateFormat
import android.view.MotionEvent
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.DashTheme
import io.github.rickymta.deckstudio.slides.DashView
import java.util.Locale
import kotlin.math.max
import kotlin.math.min

/**
 * Base of every drawn widget: draws the shared card and redraws when one of its [kinds] of data
 * changes, in three steps: [refresh] reads the data, [arrange] fits it to the size, onDraw draws.
 */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
abstract class WidgetView(context: Context, val def: WidgetDef, val data: PanelData) : DashView(context) {
    /** Invalidate on these. */
    protected open val kinds: Set<PanelData.Kind> = emptySet()

    private val card = WidgetCard(resources.displayMetrics.density)
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private var stopListening: (() -> Unit)? = null

    /** Card fill + 1 dp border, radius 20 dp. */
    protected fun drawCard(c: Canvas) = card.draw(c, width, height)

    /** Uppercase, letter-spaced, bold, top-left. */
    protected fun label(c: Canvas, text: String, color: Int) = card.label(c, text, color, width, height)

    /** [text] cut to what fits as this widget's label; call in [arrange]. */
    protected fun fitLabel(text: String): String = card.fitLabel(text, width, height)

    /** [text] cut to [room] as a label for [labelAt]; call in [arrange]. */
    protected fun fitLabel(text: String, room: Float): String = card.fitLabel(text, width, height, room)

    /** A label from [fitLabel] elsewhere than at the top left, its line starting at [top]. */
    protected fun labelAt(c: Canvas, fitted: String, color: Int, x: Float, top: Float, align: Paint.Align = Paint.Align.LEFT) =
        card.labelAt(c, fitted, color, x, top, width, height, align)

    protected fun labelWidth(fitted: String): Float = card.labelWidth(fitted, width, height)

    /** Height of a label's line. */
    protected val labelLine: Float get() = card.labelLine(width, height)

    /** Keeps what is drawn next inside the card, up to the canvas' restore. */
    protected fun clipCard(c: Canvas) = card.clip(c, width, height)

    /** Space between the card's edge and its content. */
    protected val pad: Float get() = card.pad(width, height)

    /** Where the content below the label starts. */
    protected val belowLabel: Float get() = card.labelBottom(width, height)

    /** Space at the sides of a widget that has no card. */
    protected val barePad: Float get() = clampDp(min(width, height) * 0.03f, 4f, 10f)

    protected val density: Float = resources.displayMetrics.density

    /** [px] kept between two sizes in dp. */
    protected fun clampDp(px: Float, minDp: Float, maxDp: Float): Float = px.coerceIn(minDp * density, maxDp * density)

    /** How the phone's language writes the parts in [skeleton], for [TimeText.date]. */
    protected fun datePattern(skeleton: String): String = DateFormat.getBestDateTimePattern(Locale.getDefault(), skeleton)

    /** A text size in pixels as the size [text], [fit] and [measure] take. */
    protected fun size(px: Float): Float = px / u(1f)

    /**
     * Reads [data] into what this widget shows; false when nothing visible changed. Runs when the
     * widget is attached and on every change of its [kinds], so not necessarily with a size.
     */
    protected open fun refresh(): Boolean = true

    /** Computes texts that depend on the size, and geometry; runs outside onDraw, and only with a size. */
    protected open fun arrange() = Unit

    /** After a change of [data] or of the widget itself. */
    protected fun update() {
        if (!refresh()) return
        if (width > 0 && height > 0) arrange()
        invalidate()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        if (w > 0 && h > 0) arrange()
    }

    protected fun dot(c: Canvas, cx: Float, cy: Float, radius: Float, color: Int) {
        fill.color = color
        c.drawCircle(cx, cy, radius, fill)
    }

    /** Hairline between two parts of a card, right of and below [x], [y]. */
    protected fun divider(c: Canvas, x: Float, y: Float, width: Float = 0f, height: Float = 0f) {
        val thin = max(1f, density)
        fill.color = DashTheme.LINE
        c.drawRect(x, y, x + max(width, thin), y + max(height, thin), fill)
    }

    /** Muted text in the middle of a widget that has nothing to show. */
    protected fun empty(c: Canvas, text: String) {
        val size = size(clampDp(min(width, height) * 0.07f, 9f, 15f))
        val cy = (belowLabel + height - pad) / 2
        text(c, text, width / 2f, baseline(cy, size), size, DashTheme.MUTED, align = Paint.Align.CENTER, maxW = width - 2 * pad)
    }

    /** A big light number with its small muted units, from [x], centred on [cy]; shrinks to [maxW]. */
    protected fun bigValue(c: Canvas, parts: List<WidgetText.Part>, x: Float, cy: Float, sizePx: Float, maxW: Float, color: Int = DashTheme.TEXT) {
        val full = size(sizePx)
        val total = valueWidth(parts, sizePx)
        val size = if (total > maxW && total > 0f) full * maxW / total else full
        val y = baseline(cy, size)
        var at = x
        for (i in parts.indices) {
            val p = parts[i]
            if (p.unit) {
                text(c, p.text, at + u(size) * UNIT_BEFORE, y, size * UNIT_SIZE, DashTheme.MUTED)
            } else {
                text(c, p.text, at, y, size, color, light = true)
            }
            at += partWidth(p, size, last = false)
        }
    }

    /** How wide [bigValue] draws [parts] at its full size. */
    protected fun valueWidth(parts: List<WidgetText.Part>, sizePx: Float): Float {
        val size = size(sizePx)
        var total = 0f
        for (i in parts.indices) total += partWidth(parts[i], size, last = i == parts.lastIndex)
        return total
    }

    private fun partWidth(p: WidgetText.Part, size: Float, last: Boolean): Float = when {
        !p.unit -> measure(p.text, size, light = true)
        else -> measure(p.text, size * UNIT_SIZE) + u(size) * (UNIT_BEFORE + if (last) 0f else UNIT_AFTER)
    }

    /**
     * The phone's battery ([level] in percent, and whether it charges), [width] wide and centred on
     * [cy]. Drawn in a 46 x 24 box.
     */
    protected fun battery(c: Canvas, left: Float, cy: Float, width: Float, level: Pair<Int, Boolean>?) {
        val k = width / BATTERY_W
        c.save()
        c.translate(left, cy - 12 * k)
        c.scale(k, k)
        val unit = size(1f) // the canvas is scaled: one unit of the box
        outline(c, 1f, 1f, 40f, 23f, DashTheme.MUTED, 6 * unit, 1.6f * unit)
        seg(c, 43f, 9f, 43f, 15f, DashTheme.MUTED, 3 * unit)
        val pct = level?.first ?: 0
        val charging = level?.second == true
        if (pct > 0) {
            val color = if (WidgetText.batteryLow(pct, charging)) DashTheme.TEMP_HOT else DashTheme.CPU
            card(c, 4f, 4f, 4f + 0.33f * pct, 20f, color, 3 * unit, border = false)
        }
        if (charging) {
            bolt.style = Paint.Style.FILL
            bolt.color = DashTheme.TEXT
            c.drawPath(BOLT, bolt)
            bolt.style = Paint.Style.STROKE
            bolt.color = DashTheme.BG
            c.drawPath(BOLT, bolt)
        }
        c.restore()
    }

    private val bolt by lazy {
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            strokeWidth = 1.4f
            strokeJoin = Paint.Join.ROUND
        }
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        stopListening = data.listen(kinds, ::update)
        update() // it may have missed changes
    }

    override fun onDetachedFromWindow() {
        stopListening?.invoke()
        stopListening = null
        super.onDetachedFromWindow()
    }

    /**
     * Takes the touch even when the widget does nothing with it: if a finger resting here were left
     * unclaimed, the pager would own the gesture and a second finger could not press a deck button.
     * Swipes still work, the pager watches every touch before it gets here.
     */
    @SuppressLint("ClickableViewAccessibility") // not a click target
    override fun onTouchEvent(event: MotionEvent): Boolean = true

    protected companion object {
        /** Height of a line of text against its size. */
        const val LINE = 1.25f

        // Units of a big value, against the size of its digits.
        private const val UNIT_SIZE = 0.42f
        private const val UNIT_BEFORE = 0.05f
        private const val UNIT_AFTER = 0.126f

        private const val BATTERY_W = 46f
        private val BOLT = Path().apply {
            moveTo(22f, 3.5f)
            lineTo(13.5f, 13f)
            lineTo(19f, 13f)
            lineTo(17.5f, 20.5f)
            lineTo(26f, 11f)
            lineTo(20.5f, 11f)
            close()
        }
    }
}
