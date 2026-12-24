package io.github.rickymta.deckstudio.panel

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.view.MotionEvent
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.DashView

/** Base of every drawn widget: redraws when one of its [kinds] of data changes, draws the shared card. */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
abstract class WidgetView(context: Context, val def: WidgetDef, val data: PanelData) : DashView(context) {
    /** Invalidate on these. */
    protected open val kinds: Set<PanelData.Kind> = emptySet()

    private val card = WidgetCard(resources.displayMetrics.density)
    private var stopListening: (() -> Unit)? = null

    /** Card fill + 1 dp border, radius 20 dp. */
    protected fun drawCard(c: Canvas) = card.draw(c, width, height)

    /** Uppercase, letter-spaced, bold, top-left. */
    protected fun label(c: Canvas, text: String, color: Int) = card.label(c, text, color, width, height)

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        stopListening = data.listen(kinds) { invalidate() }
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
}
