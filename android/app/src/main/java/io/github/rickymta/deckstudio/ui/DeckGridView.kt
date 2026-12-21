package io.github.rickymta.deckstudio.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.RectF
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import io.github.rickymta.deckstudio.protocol.ButtonView
import io.github.rickymta.deckstudio.protocol.FaceView
import io.github.rickymta.deckstudio.protocol.Layout

class DeckGridView(context: Context) : View(context) {
    /** (buttonId, pageId of the layout the finger touched). */
    var onButtonPress: (String, String?) -> Unit = { _, _ -> }
    var onButtonRelease: (String, String?) -> Unit = { _, _ -> }
    var onButtonCancel: (String, String?) -> Unit = { _, _ -> }

    /** Where `image` faces come from; a miss asks the agent and redraws when the icon lands. */
    var icons: IconCache<Bitmap>? = null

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
            onButtonPress(it, layout?.pageId)
        },
        onRelease = {
            pressed -= it
            invalidate()
            onButtonRelease(it, layout?.pageId)
        },
        onCancel = {
            pressed -= it
            invalidate()
            onButtonCancel(it, layout?.pageId)
        },
    ).also { it.modeOf = ::modeOf }

    fun setLayout(m: Layout) {
        // Other page or other buttons: touches on the old one are cancelled (not released, which
        // would run the action) and still carry the old pageId because `layout` is replaced after.
        if (LayoutChange.requiresCancel(layout, m)) tracker.cancelAllForLayoutChange()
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

    private val border = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val bitmapPaint = Paint(Paint.FILTER_BITMAP_FLAG)
    private val dst = RectF()

    private fun drawButton(canvas: Canvas, g: GridGeometry, b: ButtonView) {
        if (b.slot < 0 || b.slot >= layout!!.rows * layout!!.cols) return
        val box = g.box(b.slot)
        rect.set(box.left, box.top, box.right, box.bottom)
        val alpha = if (b.unavailable) UNAVAILABLE_ALPHA else 255
        val bg = parseColor(b.bg, Color.DKGRAY)
        fill.color = if (b.id in pressed) lighten(bg) else bg
        fill.alpha = alpha
        canvas.drawRoundRect(rect, radius, radius, fill)

        val face = b.face
        val bmp = (face as? FaceView.Image)?.let { icons?.get(it.hash) }
        val plan = FaceRenderer.plan(face, bmp != null, b.label)
        val fg = parseColor(b.fg, Color.WHITE)
        val side = minOf(rect.width(), rect.height())
        val labelSize = if (plan.labelAtBottom) 12f * density else 20f * density
        val labelH = if (plan.labelAtBottom && plan.label.isNotEmpty()) labelSize * 1.4f else 0f

        if (bmp != null) {
            val s = (minOf(rect.width(), rect.height() - labelH) * 0.7f).coerceAtLeast(0f)
            val cx = rect.centerX()
            val cy = rect.top + (rect.height() - labelH) / 2
            dst.set(cx - s / 2, cy - s / 2, cx + s / 2, cy + s / 2)
            bitmapPaint.alpha = alpha
            canvas.drawBitmap(bmp, null, dst, bitmapPaint)
        } else if (plan.glyph != null) {
            text.color = fg
            text.alpha = alpha
            text.typeface = Typeface.DEFAULT
            text.textSize = FaceRenderer.glyphSize(side)
            val avail = rect.width() - 2 * gap
            val w = text.measureText(plan.glyph)
            if (w > avail && w > 0f) text.textSize = text.textSize * avail / w
            val cy = rect.top + (rect.height() - labelH) / 2 // above the label, like the image
            val baseline = cy - (text.ascent() + text.descent()) / 2
            canvas.drawText(plan.glyph, rect.centerX(), baseline, text)
        }

        if (plan.label.isNotEmpty()) {
            text.color = fg
            text.alpha = alpha
            text.typeface = Typeface.DEFAULT
            var size = labelSize
            text.textSize = size
            val avail = rect.width() - 2 * gap
            val w = text.measureText(plan.label)
            if (w > avail && w > 0f) {
                size = (size * avail / w).coerceAtLeast(8f * density)
                text.textSize = size
            }
            val baseline = if (plan.labelAtBottom) rect.bottom - gap - text.descent()
            else rect.centerY() - (text.ascent() + text.descent()) / 2
            canvas.drawText(plan.label, rect.centerX(), baseline, text)
        }

        if (b.on) {
            border.color = Color.WHITE
            border.alpha = alpha
            border.strokeWidth = 3f * density
            val inset = border.strokeWidth / 2
            dst.set(rect.left + inset, rect.top + inset, rect.right - inset, rect.bottom - inset)
            canvas.drawRoundRect(dst, radius, radius, border)
        }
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

    private companion object {
        const val UNAVAILABLE_ALPHA = 90
    }
}
