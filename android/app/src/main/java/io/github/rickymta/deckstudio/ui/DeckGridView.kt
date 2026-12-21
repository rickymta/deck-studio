package io.github.rickymta.deckstudio.ui

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import io.github.rickymta.deckstudio.protocol.ButtonView
import io.github.rickymta.deckstudio.protocol.Layout

class DeckGridView(context: Context) : View(context) {
    var onButtonPress: (String) -> Unit = {}
    var onButtonRelease: (String) -> Unit = {}
    var onButtonCancel: (String) -> Unit = {}

    private val density = resources.displayMetrics.density
    private val gap = 8f * density
    private val radius = 12f * density
    private val dotsInset = 18f * density
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val text = Paint(Paint.ANTI_ALIAS_FLAG).apply { textAlign = Paint.Align.CENTER }
    private val rect = RectF()

    private var layout: Layout? = null
    private var geometry: GridGeometry? = null
    private val pressed = HashSet<String>()

    private val tracker = TouchTracker(
        onPress = {
            pressed += it
            performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
            invalidate()
            onButtonPress(it)
        },
        onRelease = {
            pressed -= it
            invalidate()
            onButtonRelease(it)
        },
        onCancel = {
            pressed -= it
            invalidate()
            onButtonCancel(it)
        },
    ).also { it.modeOf = ::modeOf }

    fun setLayout(m: Layout) {
        tracker.cancelAll()
        layout = m
        rebuildGeometry()
        invalidate()
    }

    fun cancelAll() = tracker.cancelAll()

    /** "tap" | "hold" for a button of the current layout; null if unknown. */
    fun modeOf(buttonId: String): String? = layout?.buttons?.firstOrNull { it.id == buttonId }?.mode

    /** A touch became a swipe: send `cancel` for held non-hold buttons instead of releasing. */
    fun cancelForSwipe() = tracker.cancelForSwipe()

    /** True while a `mode=hold` button is held (swipes must be blocked). */
    fun holdingHold(): Boolean = tracker.holdingHold(::modeOf)

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        tracker.cancelAll()
        rebuildGeometry()
    }

    private fun rebuildGeometry() {
        val l = layout
        geometry = if (l == null || width == 0 || height == 0 || l.rows <= 0 || l.cols <= 0) null
        else GridGeometry(l.rows, l.cols, width.toFloat(), height - dotsInset, gap) // bottom strip stays free for the page dots
    }

    private fun buttonAt(x: Float, y: Float): String? {
        val slot = geometry?.slotAt(x, y) ?: return null
        return layout?.buttons?.firstOrNull { it.slot == slot }?.id
    }

    @Suppress("ClickableViewAccessibility") // not a click target; press/release are the semantics
    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                tracker.cancelAll() // drop anything left over from a lost UP
                downAt(event, 0)
            }
            MotionEvent.ACTION_POINTER_DOWN -> downAt(event, event.actionIndex)
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP ->
                tracker.up(event.getPointerId(event.actionIndex))
            MotionEvent.ACTION_CANCEL -> tracker.cancelAll()
        }
        return true
    }

    private fun downAt(event: MotionEvent, index: Int) {
        tracker.down(event.getPointerId(index), buttonAt(event.getX(index), event.getY(index)))
    }

    override fun onDetachedFromWindow() {
        tracker.cancelAll()
        super.onDetachedFromWindow()
    }

    override fun onDraw(canvas: Canvas) {
        val g = geometry ?: return
        val l = layout ?: return
        for (b in l.buttons) drawButton(canvas, g, b)
    }

    private fun drawButton(canvas: Canvas, g: GridGeometry, b: ButtonView) {
        if (b.slot < 0 || b.slot >= layout!!.rows * layout!!.cols) return
        val box = g.box(b.slot)
        rect.set(box.left, box.top, box.right, box.bottom)
        val bg = parseColor(b.bg, Color.DKGRAY)
        fill.color = if (b.id in pressed) lighten(bg) else bg
        canvas.drawRoundRect(rect, radius, radius, fill)

        text.color = parseColor(b.fg, Color.WHITE)
        var size = 20f * density
        text.textSize = size
        val avail = rect.width() - 2 * gap
        val w = text.measureText(b.label)
        if (w > avail && w > 0f) {
            size = (size * avail / w).coerceAtLeast(8f * density)
            text.textSize = size
        }
        val baseline = rect.centerY() - (text.ascent() + text.descent()) / 2
        canvas.drawText(b.label, rect.centerX(), baseline, text)
    }

    private fun parseColor(s: String, fallback: Int): Int =
        try {
            Color.parseColor(s)
        } catch (_: IllegalArgumentException) {
            fallback
        }

    private fun lighten(c: Int): Int {
        fun up(v: Int) = v + (255 - v) * 35 / 100
        return Color.rgb(up(Color.red(c)), up(Color.green(c)), up(Color.blue(c)))
    }
}
