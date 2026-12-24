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
import io.github.rickymta.deckstudio.protocol.State
import io.github.rickymta.deckstudio.slides.DashTheme

open class DeckGridView(context: Context) : View(context), DeckHandle {
    /** (buttonId, pageId of the layout the finger touched). */
    var onButtonPress: (String, String?) -> Unit = { _, _ -> }
    var onButtonRelease: (String, String?) -> Unit = { _, _ -> }
    var onButtonCancel: (String, String?) -> Unit = { _, _ -> }

    /** (buttonId, pageId of the current layout, value 0-100); already throttled to 20 Hz. */
    var onSetLevel: (String, String?, Int) -> Unit = { _, _, _ -> }

    /** Where `image` faces come from; a miss asks the agent and redraws when the icon lands. */
    var icons: IconCache<Bitmap>? = null

    private val density = resources.displayMetrics.density
    private val gap = 8f * density

    /** Like the cards of the other widgets, but less on small buttons. */
    private var radius = 0f
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val text = Paint(Paint.ANTI_ALIAS_FLAG).apply { textAlign = Paint.Align.CENTER }
    private val rect = RectF()

    private var layout: Layout? = null
    private var geometry: GridGeometry? = null

    /** False until the agent sent a layout. */
    protected val hasLayout: Boolean get() = layout != null

    private val pressed = HashSet<String>()
    private val clock: () -> Long = { android.os.SystemClock.elapsedRealtime() }

    private val tracker = TouchTracker(
        onPress = {
            pressed += it
            if (modeOf(it) == "confirm") postInvalidateOnAnimation()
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
            now = clock,
        onConfirmReady = { performHapticFeedback(HapticFeedbackConstants.LONG_PRESS) },
    ).also { it.modeOf = ::modeOf }

    private val slider: SliderController = SliderController(
        now = clock,
        send = { id, v ->
            setButtonLevel(id, v)
            onSetLevel(id, layout?.pageId, v)
        },
        onChange = {
            invalidate()
            if (slider.isOpen()) scheduleTick()
        },
        touchSlop = android.view.ViewConfiguration.get(context).scaledTouchSlop.toFloat(),
    )
    private var tickScheduled = false
    private val tick = Runnable {
        tickScheduled = false
        slider.tick()
        if (slider.isOpen()) scheduleTick()
    }

    private fun scheduleTick() {
        if (tickScheduled) return
        tickScheduled = true
        postDelayed(tick, TICK_MS)
    }

    private fun setButtonLevel(id: String, v: Int) {
        val l = layout ?: return
        layout = l.copy(buttons = l.buttons.map { if (it.id == id) it.copy(level = v) else it })
    }

    /** Applies the agent's `state`; ids not in the layout are ignored. */
    override fun applyState(m: State) {
        val l = layout ?: return
        layout = StateMerge.apply(l, m, slider::acceptRemote)
        val open = slider.openId
        if (open != null) {
            val s = m.buttons.firstOrNull { it.id == open }
            if (s != null) {
                if (s.unavailable) slider.close() else s.level?.let { slider.remoteLevel(open, it) }
            }
        }
        invalidate()
    }

    override fun setLayout(m: Layout) {
        slider.layoutChanged() // flush the last value (old pageId, layout not replaced yet), then close
        // Other page or other buttons: touches on the old one are cancelled (not released, which
        // would run the action) and still carry the old pageId because `layout` is replaced after.
        if (LayoutChange.requiresCancel(layout, m)) tracker.cancelAllForLayoutChange()
        // A level the finger owns (dragging or just released) is not overwritten by the new layout.
        val old = layout
        layout = if (old == null) m else m.copy(buttons = m.buttons.map { b ->
            val prev = old.buttons.firstOrNull { it.id == b.id }
            if (prev != null && !slider.acceptRemote(b.id)) b.copy(level = prev.level) else b
        })
        rebuildGeometry()
        invalidate()
    }

    override fun cancelAll() {
        tracker.cancelAll()
        slider.cancelTouch()
    }

    /** "tap" | "hold" | "confirm" | "slider" for a button of the current layout; null if unknown. */
    fun modeOf(buttonId: String): String? = layout?.buttons?.firstOrNull { it.id == buttonId }?.mode

    /** A touch became a swipe: send `cancel` for held non-hold buttons instead of releasing. */
    override fun cancelForSwipe() = tracker.cancelForSwipe()

    /** True while a `mode=hold` button is held (swipes must be blocked). */
    override fun holdingBlocksSwipe(): Boolean = tracker.holdingBlocksSwipe(::modeOf) || slider.dragging()

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        tracker.cancelAll()
        slider.close()
        rebuildGeometry()
    }

    private fun rebuildGeometry() {
        val l = layout
        geometry = if (l == null || width == 0 || height == 0 || l.rows <= 0 || l.cols <= 0) null
        else GridGeometry(l.rows, l.cols, width.toFloat(), height.toFloat(), gap)
        val cell = geometry?.box(0) ?: return
        radius = minOf(DashTheme.CARD_RADIUS_DP * density, minOf(cell.right - cell.left, cell.bottom - cell.top) * 0.22f)
    }

    private fun buttonAt(x: Float, y: Float): ButtonView? {
        val slot = geometry?.slotAt(x, y) ?: return null
        return layout?.buttons?.firstOrNull { it.slot == slot }
    }

    @Suppress("ClickableViewAccessibility") // not a click target; press/release are the semantics
    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                tracker.cancelAll() // drop anything left over from a lost UP
                slider.cancelTouch()
                downAt(event, 0)
            }
            MotionEvent.ACTION_POINTER_DOWN -> downAt(event, event.actionIndex)
            MotionEvent.ACTION_MOVE -> for (i in 0 until event.pointerCount) {
                slider.move(event.getPointerId(i), event.getX(i), event.getY(i))
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                val id = event.getPointerId(event.actionIndex)
                slider.up(id)
                tracker.up(id)
            }
            MotionEvent.ACTION_CANCEL -> {
                tracker.cancelAll()
                slider.cancelTouch()
            }
        }
        return true
    }

    private fun downAt(event: MotionEvent, index: Int) {
        val pid = event.getPointerId(index)
        val x = event.getX(index)
        val y = event.getY(index)
        // An open slider owns every touch: inside its row it sets the value, outside it closes
        // and that touch presses nothing.
        if (slider.down(pid, x, y) == SliderController.Down.CONSUMED) return
        val b = buttonAt(x, y)
        when (TouchRouting.routeDown(b)) {
            TouchRouting.Route.NONE -> tracker.down(pid, null)
            TouchRouting.Route.SLIDER -> {
                val g = geometry ?: return
                slider.open(b!!.id, g.rowBox(b.slot), b.level ?: 0, pid, x) // a tap only opens
                performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY)
            }
            TouchRouting.Route.PRESS -> tracker.down(pid, b!!.id)
        }
    }

    override fun onDetachedFromWindow() {
        tracker.cancelAll()
        slider.close()
        removeCallbacks(tick)
        tickScheduled = false
        super.onDetachedFromWindow()
    }

    override fun onDraw(canvas: Canvas) {
        val g = geometry ?: return
        val l = layout ?: return
        for (b in l.buttons) drawButton(canvas, g, b)
        if (tracker.confirming()) {
            tracker.tick()
            for (b in l.buttons) if (b.mode == "confirm" && b.id in pressed) drawConfirmRing(canvas, g, b)
            if (tracker.confirmAnimating()) postInvalidateOnAnimation() // a full ring is static
        }
        slider.openId?.let { id -> l.buttons.firstOrNull { it.id == id }?.let { drawSliderOverlay(canvas, it) } }
    }

    private fun drawSliderOverlay(canvas: Canvas, b: ButtonView) {
        val r = slider.row ?: return
        rect.set(r.left, r.top, r.right, r.bottom)
        val bg = parseColor(b.bg, Color.DKGRAY)
        fill.alpha = 255
        fill.color = bg
        canvas.drawRoundRect(rect, radius, radius, fill)
        val level = slider.level
        val barRight = rect.left + rect.width() * level / 100f
        dst.set(rect.left, rect.top, barRight, rect.bottom)
        canvas.save()
        canvas.clipRect(dst)
        fill.color = lighten(lighten(bg))
        canvas.drawRoundRect(rect, radius, radius, fill)
        canvas.restore()
        val fg = parseColor(b.fg, Color.WHITE)
        text.color = fg
        text.alpha = 255
        text.typeface = Typeface.DEFAULT_BOLD
        text.textSize = minOf(rect.height() * 0.45f, 56f * density)
        canvas.drawText(FaceRenderer.levelText(level), rect.centerX(), rect.centerY() - (text.ascent() + text.descent()) / 2, text)
        text.typeface = Typeface.DEFAULT
        text.textSize = 12f * density
        canvas.drawText(b.label, rect.centerX(), rect.top + gap + text.textSize, text)
        border.color = Color.WHITE
        border.alpha = 255
        border.strokeWidth = 3f * density
        val inset = border.strokeWidth / 2
        dst.set(rect.left + inset, rect.top + inset, rect.right - inset, rect.bottom - inset)
        canvas.drawRoundRect(dst, radius, radius, border)
    }

    private val ring = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeCap = Paint.Cap.ROUND }

    /** Arc 0→360° around the cell while a confirm button is held; the accent turns white when full. */
    private fun drawConfirmRing(canvas: Canvas, g: GridGeometry, b: ButtonView) {
        if (b.slot < 0 || b.slot >= layout!!.rows * layout!!.cols) return
        val box = g.box(b.slot)
        val p = tracker.confirmProgress(b.id)
        ring.strokeWidth = 4f * density
        val inset = ring.strokeWidth
        dst.set(box.left + inset, box.top + inset, box.right - inset, box.bottom - inset)
        ring.color = DashTheme.TEXT
        ring.alpha = 70
        canvas.drawRoundRect(dst, radius, radius, ring)
        ring.color = if (p >= 1f) DashTheme.TEXT else DashTheme.WARN
        ring.alpha = 255
        canvas.drawArc(dst, -90f, 360f * p, false, ring)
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

        if (b.mode == "slider") drawLevelBar(canvas, b, alpha, fg)

        if (b.on) {
            border.color = Color.WHITE
            border.alpha = alpha
            border.strokeWidth = 3f * density
            val inset = border.strokeWidth / 2
            dst.set(rect.left + inset, rect.top + inset, rect.right - inset, rect.bottom - inset)
            canvas.drawRoundRect(dst, radius, radius, border)
        }
    }

    /** Thin level bar at the bottom of a slider button plus its percentage in the top right. */
    private fun drawLevelBar(canvas: Canvas, b: ButtonView, alpha: Int, fg: Int) {
        val level = (b.level ?: 0).coerceIn(0, 100)
        val h = 4f * density
        val left = rect.left + gap
        val right = rect.right - gap
        val top = rect.bottom - gap / 2 - h
        fill.color = fg
        fill.alpha = alpha / 3
        dst.set(left, top, right, top + h)
        canvas.drawRoundRect(dst, h / 2, h / 2, fill)
        fill.alpha = alpha
        dst.set(left, top, left + (right - left) * level / 100f, top + h)
        canvas.drawRoundRect(dst, h / 2, h / 2, fill)
        text.color = fg
        text.alpha = alpha
        text.typeface = Typeface.DEFAULT
        text.textSize = 11f * density
        text.textAlign = Paint.Align.RIGHT
        canvas.drawText(FaceRenderer.levelText(level), rect.right - gap, rect.top + gap + text.textSize, text)
        text.textAlign = Paint.Align.CENTER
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
        const val TICK_MS = 50L
    }
}
